//! The command line: `check`, `evidence`, `report` and `baseline`.
//!
//! Exit codes: 0 when nothing is wrong, 1 when the run found something wrong (findings, a failed
//! or `no-evidence` requirement), 2 when it could not run (usage, config, an unreadable file).

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::baseline;
use crate::config::{Config, expand};
use crate::evaluate::{Counts, State};
use crate::finding::Finding;
use crate::junit::Junit;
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
            let code = u8::from(e.use_stderr());
            let _ = if e.use_stderr() {
                write!(err, "{e}")
            } else {
                write!(out, "{e}")
            };
            return if code == 0 { 0 } else { 2 };
        }
    };
    match execute(&cli, out) {
        Ok(code) => code,
        Err(message) => {
            let _ = writeln!(err, "anchr: error: {message}");
            2
        }
    }
}

fn execute(cli: &Cli, out: &mut dyn Write) -> Result<u8, String> {
    let (config, root) = Config::load(&cli.config)?;
    let project = Project::load(&config, &root)?;
    match &cli.command {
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
            let _ = write!(out, "{text}");
            Ok(0)
        }
        Command::Baseline => write_baseline(out, &project),
    }
}

fn print_findings(out: &mut dyn Write, findings: &[Finding]) -> u8 {
    for finding in findings {
        let _ = writeln!(out, "{finding}");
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
    let _ = writeln!(out, "{}", Counts::of(&entries));
    Ok(code)
}

/// The JUnit of the run: the files given (a path as the shell resolves it), else the config's
/// `junit` globs. `None` when there is no file; with `required`, a glob that matches nothing is an
/// error.
fn read_junit(
    root: &Path,
    config: &Config,
    files: &[PathBuf],
    required: bool,
) -> Result<Option<Junit>, String> {
    let paths: Vec<PathBuf> = if files.is_empty() {
        match expand(root, &config.junit) {
            Ok(found) => found.iter().map(|f| root.join(f)).collect(),
            Err(e) if required && !config.junit.is_empty() => return Err(e),
            Err(_) => Vec::new(),
        }
    } else {
        files.to_vec()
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

fn write_baseline(out: &mut dyn Write, project: &Project) -> Result<u8, String> {
    let ids: Vec<String> = project
        .evaluate(None)
        .into_iter()
        .filter(|e| e.cases.is_empty() && e.state == State::Unlinked)
        .map(|e| e.requirement.id)
        .collect();
    if let Some(dir) = project.baseline_path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    fs::write(&project.baseline_path, baseline::render(&ids))
        .map_err(|e| format!("cannot write {}: {e}", project.baseline_path.display()))?;
    let _ = writeln!(
        out,
        "baseline: {} requirements in {}",
        ids.len(),
        project.baseline.file
    );
    Ok(0)
}
