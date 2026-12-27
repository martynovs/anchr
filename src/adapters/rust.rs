//! Rust adapter: `r[verify <id>]` directly above a test fn, named as `cargo-nextest` names it,
//! parsed with `tree-sitter-rust`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tree_sitter::Node;

use super::{
    c_comment_markers, effective_end_row, first_line_preview, flush, has_blank_line, parse,
    report_trailing, validate_markers,
};
use crate::finding::Finding;
use crate::link::Link;

/// Where nextest files the tests of a Rust source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub binary: String,
    /// The modules from the target's root down to the file, as `mod` declarations nest them.
    pub modules: Vec<String>,
}

/// Reads the links of one Rust file, `file` relative to `root`. `attributes` are the paths of the
/// attributes that make a fn a test: `test`, `tokio::test`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-rust` grammar fails to load.
pub fn scan(
    root: &Path,
    file: &str,
    text: &str,
    attributes: &[String],
) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_rust::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut scanner = Scanner {
        root,
        file,
        source: text,
        raw_lines,
        attributes,
        links: Vec::new(),
        findings: Vec::new(),
        located: None,
    };
    scanner.walk(tree.root_node());
    scanner.findings.sort();
    (scanner.links, scanner.findings)
}

struct Scanner<'a> {
    root: &'a Path,
    file: &'a str,
    source: &'a str,
    raw_lines: Vec<&'a str>,
    attributes: &'a [String],
    links: Vec<Link>,
    findings: Vec<Finding>,
    located: Option<Result<Located, String>>,
}

impl Scanner<'_> {
    fn walk(&mut self, node: Node<'_>) {
        if matches!(node.kind(), "line_comment" | "block_comment") {
            self.visit_comment(node);
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.walk(child);
        }
    }

    fn visit_comment(&mut self, comment: Node<'_>) {
        let markers = c_comment_markers(comment, self.source, &self.raw_lines);
        let Some(mut valid) = validate_markers(markers, self.file, "test", &mut self.findings)
        else {
            return;
        };

        let mut attrs = Vec::new();
        let mut prev_end_row = effective_end_row(comment);
        let mut sibling = comment.next_sibling();

        while let Some(node) = sibling {
            let start_row = node.start_position().row;
            if has_blank_line(&self.raw_lines, prev_end_row, start_row) {
                flush(
                    self.file,
                    &mut valid,
                    "a blank line, not a test fn",
                    &mut self.findings,
                );
                return;
            }
            match node.kind() {
                "line_comment" | "block_comment" => {
                    prev_end_row = effective_end_row(node);
                    sibling = node.next_sibling();
                }
                "attribute_item" => {
                    if let Some(path) = attribute_path(node, self.source) {
                        attrs.push(path);
                    }
                    prev_end_row = effective_end_row(node);
                    sibling = node.next_sibling();
                }
                "function_item" => {
                    let name = node
                        .child_by_field_name("name")
                        .and_then(|n| n.utf8_text(self.source.as_bytes()).ok())
                        .unwrap_or("");
                    if attrs.iter().any(|a| self.attributes.contains(a)) {
                        self.link_fn(node, name, valid);
                    } else {
                        flush(
                            self.file,
                            &mut valid,
                            &format!("fn `{name}`, which has no test attribute"),
                            &mut self.findings,
                        );
                    }
                    return;
                }
                _ => {
                    let shown = first_line_preview(node, &self.raw_lines);
                    flush(
                        self.file,
                        &mut valid,
                        &format!("`{shown}`, not a test fn"),
                        &mut self.findings,
                    );
                    return;
                }
            }
        }

        report_trailing(
            self.file,
            &mut valid,
            prev_end_row,
            &self.raw_lines,
            "a test fn",
            &mut self.findings,
        );
    }

    fn link_fn(&mut self, fn_node: Node<'_>, fn_name: &str, markers: Vec<(String, usize)>) {
        let located = self
            .located
            .get_or_insert_with(|| locate(self.root, Path::new(self.file)))
            .clone();
        let inline_mods = enclosing_modules(fn_node, self.source);
        for (id, line) in markers {
            match &located {
                Ok(found) => {
                    let mut path = found.modules.clone();
                    path.extend(inline_mods.iter().cloned());
                    path.push(fn_name.to_string());
                    self.links.push(Link::test(
                        id,
                        self.file,
                        line,
                        &found.binary,
                        path.join("::"),
                    ));
                }
                Err(message) => {
                    self.findings
                        .push(Finding::new(self.file, line, message.clone()));
                }
            }
        }
    }
}

fn attribute_path(attr_item: Node<'_>, source: &str) -> Option<String> {
    let mut cursor = attr_item.walk();
    let attr = attr_item
        .children(&mut cursor)
        .find(|c| c.kind() == "attribute")?;
    let first = attr.named_child(0)?;
    match first.kind() {
        "identifier" | "scoped_identifier" => {
            first.utf8_text(source.as_bytes()).ok().map(str::to_string)
        }
        _ => None,
    }
}

fn enclosing_modules(node: Node<'_>, source: &str) -> Vec<String> {
    let mut mods = Vec::new();
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() == "mod_item"
            && let Some(name) = parent
                .child_by_field_name("name")
                .and_then(|n| n.utf8_text(source.as_bytes()).ok())
        {
            mods.push(name.to_string());
        }
        current = parent.parent();
    }
    mods.reverse();
    mods
}

/// Locates `file` (a path under `root`, relative to it) in its Cargo package's targets.
pub fn locate(root: &Path, file: &Path) -> Result<Located, String> {
    let (dir, manifest) = package_of(root, file)?;
    let relative = file.strip_prefix(&dir).map_err(|e| e.to_string())?;
    let package = root.join(&dir);
    let targets = targets(&package, &manifest);
    if let Some(target) = targets.iter().find(|t| t.root == relative) {
        return Ok(Located {
            binary: target.binary.clone(),
            modules: Vec::new(),
        });
    }
    let mut missing = None;
    for target in &targets {
        let Some(directory) = target.root.parent() else {
            continue;
        };
        let Ok(below) = relative.strip_prefix(directory) else {
            continue;
        };
        let modules = modules(below);
        let Some(first) = modules.first() else {
            continue;
        };
        if declares_mod(&package.join(&target.root), first) {
            return Ok(Located {
                binary: target.binary.clone(),
                modules,
            });
        }
        missing.get_or_insert_with(|| first.clone());
    }
    let name = manifest.package.map_or_default(|p| p.name);
    let module = missing.unwrap_or_else(|| file.display().to_string());
    Err(format!(
        "no target of package `{name}` declares `mod {module}`"
    ))
}

#[derive(Deserialize, Default)]
struct Manifest {
    package: Option<Package>,
    lib: Option<Entry>,
    #[serde(default)]
    bin: Vec<Entry>,
    #[serde(default)]
    test: Vec<Entry>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    autotests: Option<bool>,
    autobins: Option<bool>,
}

#[derive(Deserialize)]
struct Entry {
    name: Option<String>,
    path: Option<PathBuf>,
}

struct Target {
    binary: String,
    root: PathBuf,
}

fn package_of(root: &Path, file: &Path) -> Result<(PathBuf, Manifest), String> {
    let mut dir = file.parent();
    while let Some(candidate) = dir {
        let manifest = root.join(candidate).join("Cargo.toml");
        if let Ok(text) = fs::read_to_string(&manifest) {
            let parsed: Manifest =
                toml::from_str(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
            if parsed.package.is_some() {
                return Ok((candidate.to_path_buf(), parsed));
            }
        }
        dir = candidate.parent();
    }
    Err("no Cargo.toml with a [package] above this file".to_string())
}

fn targets(dir: &Path, manifest: &Manifest) -> Vec<Target> {
    let Some(package) = &manifest.package else {
        return Vec::new();
    };
    let name = &package.name;
    let mut found = Vec::new();
    let lib = manifest
        .lib
        .as_ref()
        .and_then(|l| l.path.clone())
        .unwrap_or_else(|| "src/lib.rs".into());
    if dir.join(&lib).is_file() {
        found.push(Target {
            binary: name.clone(),
            root: lib,
        });
    }
    let mut bins = Vec::new();
    for entry in &manifest.bin {
        let bin = entry.name.clone().unwrap_or_else(|| name.clone());
        let path = entry.path.clone().unwrap_or_else(|| {
            if &bin == name {
                "src/main.rs".into()
            } else {
                format!("src/bin/{bin}.rs").into()
            }
        });
        bins.push((bin, path));
    }
    if package.autobins != Some(false) {
        if dir.join("src/main.rs").is_file() {
            bins.push((name.clone(), "src/main.rs".into()));
        }
        bins.extend(discovered(dir, "src/bin"));
    }
    found.extend(unique(bins).into_iter().map(|(bin, root)| Target {
        binary: format!("{name}::bin/{bin}"),
        root,
    }));
    let mut tests: Vec<(String, PathBuf)> = manifest
        .test
        .iter()
        .filter_map(|e| {
            let test = e.name.clone()?;
            let path = e
                .path
                .clone()
                .unwrap_or_else(|| format!("tests/{test}.rs").into());
            Some((test, path))
        })
        .collect();
    if package.autotests != Some(false) {
        tests.extend(discovered(dir, "tests"));
    }
    found.extend(unique(tests).into_iter().map(|(test, root)| Target {
        binary: format!("{name}::{test}"),
        root,
    }));
    found
}

fn discovered(dir: &Path, base: &str) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir.join(base)) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_stem()?.to_str()?.to_string();
            let relative = Path::new(base).join(entry.file_name());
            if path.is_dir() {
                path.join("main.rs")
                    .is_file()
                    .then(|| (name, relative.join("main.rs")))
            } else {
                (path.extension()? == "rs").then_some((name, relative))
            }
        })
        .collect();
    found.sort();
    found
}

fn unique(targets: Vec<(String, PathBuf)>) -> Vec<(String, PathBuf)> {
    let mut seen = Vec::new();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for (name, path) in targets {
        if !seen.contains(&path) {
            seen.push(path.clone());
            out.push((name, path));
        }
    }
    out
}

fn modules(below: &Path) -> Vec<String> {
    let mut parts: Vec<String> = below
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    if let Some(last) = parts.last_mut()
        && let Some(stem) = last.strip_suffix(".rs")
    {
        *last = stem.to_string();
    }
    if parts.last().is_some_and(|p| p == "mod") {
        parts.pop();
    }
    parts
}

fn declares_mod(root_file: &Path, name: &str) -> bool {
    let Ok(text) = fs::read_to_string(root_file) else {
        return false;
    };
    parse(&tree_sitter_rust::LANGUAGE.into(), &text)
        .is_some_and(|tree| has_external_mod(tree.root_node(), &text, name))
}

fn has_external_mod(node: Node<'_>, source: &str, name: &str) -> bool {
    if node.kind() == "mod_item"
        && node.child_by_field_name("body").is_none()
        && node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(source.as_bytes()).ok())
            == Some(name)
    {
        return true;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if has_external_mod(child, source, name) {
            return true;
        }
    }
    false
}
