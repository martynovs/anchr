//! The command line: `check`, `evidence`, `report` and `baseline`.
//!
//! Exit codes: 0 when nothing is wrong, 1 when the run found something wrong (findings, a failed
//! or `no-evidence` requirement), 2 when it could not run (usage, config, an unreadable file).

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::baseline;
use crate::config::{Config, expand};
use crate::evaluate::{Counts, State};
use crate::finding::Finding;
use crate::junit::Junit;
use crate::mdbook;
use crate::preview;
use crate::project::Project;
use crate::report;

#[derive(Parser)]
#[command(
    name = "anchr",
    version,
    about = "Links requirements in Markdown pages to the tests that prove them"
)]
struct Cli {
    /// The config file; its directory is the project root.
    #[arg(long, global = true, default_value = "anchr.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read the pages, the sources and the baseline; fail on anything wrong with them.
    Check,
    /// Add the states from JUnit files; fail on a failed or no-evidence requirement.
    Evidence {
        /// The JUnit files of the run, else the config's `junit` globs.
        #[arg(long, num_args = 1.., action = clap::ArgAction::Append)]
        junit: Vec<PathBuf>,
    },
    /// Count the requirements by state and list those that are not satisfied.
    Report {
        /// Print JSON.
        #[arg(long)]
        json: bool,
        /// The JUnit files of the run, else the config's `junit` globs that match; with none,
        /// every link is not evaluated.
        #[arg(long, num_args = 1.., action = clap::ArgAction::Append)]
        junit: Vec<PathBuf>,
    },
    /// Write the baseline: every requirement with no link yet.
    Baseline,
    /// Render a standalone HTML preview with status badges and test links.
    Preview {
        /// Write the HTML to this file instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
        /// The JUnit files of the run, else the config's `junit` globs that match.
        #[arg(long, num_args = 1.., action = clap::ArgAction::Append)]
        junit: Vec<PathBuf>,
        /// Override `[forge].branch` for source file links.
        #[arg(long)]
        branch: Option<String>,
    },
    /// Run as an mdBook preprocessor (`[preprocessor.anchr] command = "anchr mdbook"`).
    Mdbook {
        /// Optional JUnit file, directory, or glob overriding config (repeatable).
        #[arg(long, action = clap::ArgAction::Append)]
        junit: Vec<PathBuf>,
        /// Override `[forge].branch` for source file links.
        #[arg(long)]
        branch: Option<String>,
        /// Optional mdBook subcommand (`supports <renderer>`).
        #[command(subcommand)]
        action: Option<MdbookAction>,
    },
}

#[derive(Subcommand)]
enum MdbookAction {
    /// Report whether the given mdBook renderer is supported (`html`).
    Supports { renderer: String },
}

/// Runs `anchr` with `args` (the program name first) and returns its exit code.
pub fn run<I, T>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let usage_error = e.use_stderr();
            drop(if usage_error {
                write!(err, "{e}")
            } else {
                write!(out, "{e}")
            });
            return if usage_error { 2 } else { 0 };
        }
    };
    match execute(&cli, out) {
        Ok(code) => code,
        Err(message) => {
            drop(writeln!(err, "anchr: error: {message}"));
            2
        }
    }
}

fn execute(cli: &Cli, out: &mut dyn Write) -> Result<u8, String> {
    match &cli.command {
        Command::Mdbook {
            junit,
            branch,
            action,
        } => run_mdbook(action.as_ref(), &cli.config, junit, branch.as_deref(), out),
        command => {
            let (config, root) = Config::load(&cli.config)?;
            let project = Project::load(&config, &root)?;
            match command {
                Command::Check => Ok(print_findings(out, &project.check())),
                Command::Evidence { junit } => evidence(out, &project, &config, &root, junit),
                Command::Report { json, junit } => {
                    let junit = read_junit(&root, &config, junit, false)?;
                    let entries = project.evaluate(junit.as_ref());
                    let text = if *json {
                        report::json(&entries) + "\n"
                    } else {
                        report::text(&entries)
                    };
                    drop(write!(out, "{text}"));
                    Ok(0)
                }
                Command::Baseline => write_baseline(out, &project),
                Command::Preview {
                    out: path,
                    junit,
                    branch,
                } => write_preview(
                    out,
                    &project,
                    &config,
                    &root,
                    junit,
                    branch.as_deref(),
                    path.as_deref(),
                ),
                Command::Mdbook { .. } => Ok(0),
            }
        }
    }
}

fn write_preview(
    out: &mut dyn Write,
    project: &Project,
    config: &Config,
    root: &Path,
    junit: &[PathBuf],
    branch: Option<&str>,
    path: Option<&Path>,
) -> Result<u8, String> {
    let junit = read_junit(root, config, junit, false)?;
    let entries = project.evaluate(junit.as_ref());
    let rendered = preview::html(&entries, &project.pages, config.forge.as_ref(), branch);
    if let Some(target) = path {
        if let Some(dir) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        fs::write(target, &rendered)
            .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        drop(writeln!(out, "preview: wrote {}", target.display()));
    } else {
        drop(write!(out, "{rendered}"));
    }
    Ok(0)
}

fn run_mdbook(
    action: Option<&MdbookAction>,
    default_config: &Path,
    cli_junit: &[PathBuf],
    cli_branch: Option<&str>,
    out: &mut dyn Write,
) -> Result<u8, String> {
    if let Some(MdbookAction::Supports { renderer }) = action {
        return Ok(u8::from(renderer != "html"));
    }
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("cannot read stdin: {e}"))?;
    let output = mdbook::process(&input, default_config, cli_junit, cli_branch)?;
    drop(write!(out, "{output}"));
    Ok(0)
}

fn print_findings(out: &mut dyn Write, findings: &[Finding]) -> u8 {
    for finding in findings {
        drop(writeln!(out, "{finding}"));
    }
    u8::from(!findings.is_empty())
}

fn evidence(
    out: &mut dyn Write,
    project: &Project,
    config: &Config,
    root: &Path,
    files: &[PathBuf],
) -> Result<u8, String> {
    let junit = read_junit(root, config, files, true)?
        .ok_or("no JUnit file: pass --junit or name `junit` globs in the config")?;
    let entries = project.evaluate(Some(&junit));
    let mut findings: Vec<Finding> = junit
        .malformed
        .iter()
        .map(|file| Finding::new(file, 0, "not well-formed JUnit"))
        .collect();
    for entry in &entries {
        for (link, state) in &entry.links {
            if matches!(state, State::Failed | State::NoEvidence) {
                let message = format!("{}: {state}: {} {}", link.id, link.binary, link.name);
                findings.push(Finding::new(&link.file, link.line, message));
            }
        }
    }
    findings.sort();
    let code = print_findings(out, &findings);
    drop(writeln!(out, "{}", Counts::of(&entries)));
    Ok(code)
}

/// The JUnit of the run: the files/directories/globs given on the CLI, else the config's `junit`
/// globs. `None` when there is no file; with `required`, a glob that matches nothing is an error.
pub(crate) fn read_junit(
    root: &Path,
    config: &Config,
    files: &[PathBuf],
    required: bool,
) -> Result<Option<Junit>, String> {
    let paths: Vec<PathBuf> = if files.is_empty() {
        let mut found_paths: Vec<PathBuf> = match expand(root, &config.junit) {
            Ok(found) => found.iter().map(|f| root.join(f)).collect(),
            Err(e) if required && !config.junit.is_empty() => return Err(e),
            Err(_) => Vec::new(),
        };
        for source in &config.sources {
            if !source.junit.is_empty()
                && let Ok(found) = expand(root, &source.junit)
            {
                found_paths.extend(found.iter().map(|f| root.join(f)));
            }
        }
        found_paths.sort();
        found_paths.dedup();
        found_paths
    } else {
        resolve_junit_args(files)?
    };
    if paths.is_empty() {
        return Ok(None);
    }
    let mut junit = Junit::default();
    for path in &paths {
        let text =
            fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        junit.add(&path.display().to_string(), &text);
    }
    Ok(Some(junit))
}

fn resolve_junit_args(args: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for arg in args {
        let raw = arg.to_string_lossy();
        if arg.is_dir() {
            let before = out.len();
            collect_xml_files(arg, &mut out);
            if out.len() == before {
                return Err(format!("directory `{raw}` contains no `.xml` files"));
            }
        } else if raw.contains(['*', '?', '[']) {
            let matches = glob::glob(&raw).map_err(|e| format!("glob `{raw}`: {e}"))?;
            let before = out.len();
            for path in matches.flatten().filter(|p| p.is_file()) {
                out.push(path);
            }
            if out.len() == before {
                return Err(format!("glob `{raw}` matches no file"));
            }
        } else {
            out.push(arg.clone());
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn collect_xml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_xml_files(&path, out);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
            {
                out.push(path);
            }
        }
    }
}

fn write_baseline(out: &mut dyn Write, project: &Project) -> Result<u8, String> {
    let baseline_path = project
        .baseline_path
        .as_ref()
        .ok_or("no `baseline` path configured in anchr.toml")?;
    let ids: Vec<String> = project
        .evaluate(None)
        .into_iter()
        .filter(|e| e.cases.is_empty() && e.state == State::Unlinked)
        .map(|e| e.requirement.id)
        .collect();
    if let Some(dir) = baseline_path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    fs::write(baseline_path, baseline::render(&ids))
        .map_err(|e| format!("cannot write {}: {e}", baseline_path.display()))?;
    drop(writeln!(
        out,
        "baseline: {} requirements in {}",
        ids.len(),
        project.baseline.file
    ));
    Ok(0)
}
