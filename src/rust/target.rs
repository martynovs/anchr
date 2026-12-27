//! Which Cargo target a Rust file belongs to, and so the binary id and module path nextest names a
//! test by: `<package>` for a library, `<package>::bin/<name>` for a binary, `<package>::<name>`
//! for an integration test target.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tree_sitter::{Node, Parser};

/// Where nextest files the tests of a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    pub binary: String,
    /// The modules from the target's root down to the file, as `mod` declarations nest them.
    pub modules: Vec<String>,
}

/// Locates `file` (a path under `root`, relative to it) in its package's targets.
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

/// The directory (relative to `root`) of the nearest manifest above `file` that holds a package,
/// and that manifest.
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

/// The library, the binaries and the integration tests of a package, in that order, each by the
/// root file Cargo compiles it from.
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

/// `<dir>/<base>/*.rs` named by file stem and `<dir>/<base>/*/main.rs` named by directory.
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

/// The module path of a file below its target's directory: `a/b.rs` and `a/b/mod.rs` are `a::b`.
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

/// Whether the file at `root_file` holds an external `mod <name>;` declaration in its AST.
fn declares_mod(root_file: &Path, name: &str) -> bool {
    let Ok(text) = fs::read_to_string(root_file) else {
        return false;
    };
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .expect("tree-sitter-rust grammar loads");
    parser
        .parse(&text, None)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn project(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, content) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, content).unwrap();
        }
        dir
    }

    fn at(dir: &TempDir, file: &str) -> Result<(String, String), String> {
        locate(dir.path(), Path::new(file)).map(|l| (l.binary, l.modules.join("::")))
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "matches `at(...)` return type in assertions"
    )]
    fn pair(binary: &str, modules: &str) -> Result<(String, String), String> {
        Ok((binary.to_string(), modules.to_string()))
    }

    const DECLARED: &str = "[package]\nname = \"p\"\nautotests = false\n\n[[test]]\nname = \"integration\"\npath = \"tests/main.rs\"\n";

    #[test]
    fn declared_test_target_owns_the_files_its_root_declares() {
        let dir = project(&[
            ("Cargo.toml", DECLARED),
            ("tests/main.rs", "mod probe;\nmod sub;\n"),
            ("tests/probe.rs", ""),
            ("tests/sub/mod.rs", "mod leaf;\n"),
            ("tests/sub/leaf.rs", ""),
        ]);
        assert_eq!(at(&dir, "tests/main.rs"), pair("p::integration", ""));
        assert_eq!(at(&dir, "tests/probe.rs"), pair("p::integration", "probe"));
        assert_eq!(at(&dir, "tests/sub/mod.rs"), pair("p::integration", "sub"));
        assert_eq!(
            at(&dir, "tests/sub/leaf.rs"),
            pair("p::integration", "sub::leaf")
        );
    }

    #[test]
    fn library_is_named_by_its_package_alone() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("src/lib.rs", "mod a;\n"),
            ("src/a.rs", "mod b;\n"),
            ("src/a/b.rs", ""),
        ]);
        assert_eq!(at(&dir, "src/lib.rs"), pair("p", ""));
        assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));
        assert_eq!(at(&dir, "src/a/b.rs"), pair("p", "a::b"));
    }

    #[test]
    fn binaries_are_named_bin_slash_name() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("src/main.rs", "mod x;\n"),
            ("src/x.rs", ""),
            ("src/bin/tool.rs", ""),
            ("src/bin/multi/main.rs", "mod y;\n"),
            ("src/bin/multi/y.rs", ""),
        ]);
        assert_eq!(at(&dir, "src/main.rs"), pair("p::bin/p", ""));
        assert_eq!(at(&dir, "src/x.rs"), pair("p::bin/p", "x"));
        assert_eq!(at(&dir, "src/bin/tool.rs"), pair("p::bin/tool", ""));
        assert_eq!(at(&dir, "src/bin/multi/y.rs"), pair("p::bin/multi", "y"));
    }

    #[test]
    fn library_wins_a_module_both_it_and_the_binary_declare() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("src/lib.rs", "mod a;\n"),
            ("src/main.rs", "mod a;\n"),
            ("src/a.rs", ""),
        ]);
        assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));
    }

    #[test]
    fn discovered_test_targets_are_named_by_file_or_directory() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("tests/one.rs", "mod helper;\n"),
            ("tests/helper.rs", ""),
            ("tests/two/main.rs", "mod deep;\n"),
            ("tests/two/deep.rs", ""),
        ]);
        assert_eq!(at(&dir, "tests/one.rs"), pair("p::one", ""));
        assert_eq!(at(&dir, "tests/two/main.rs"), pair("p::two", ""));
        assert_eq!(at(&dir, "tests/two/deep.rs"), pair("p::two", "deep"));
    }

    #[test]
    fn package_is_the_nearest_manifest_below_the_root() {
        let dir = project(&[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/x\"]\n"),
            ("crates/x/Cargo.toml", "[package]\nname = \"x\"\n"),
            ("crates/x/src/lib.rs", "mod m;\n"),
            ("crates/x/src/m.rs", ""),
        ]);
        assert_eq!(at(&dir, "crates/x/src/m.rs"), pair("x", "m"));
    }

    #[test]
    fn file_no_target_declares_is_refused() {
        let dir = project(&[
            ("Cargo.toml", DECLARED),
            ("tests/main.rs", "mod probe;\n"),
            ("tests/stray.rs", ""),
        ]);
        let err = at(&dir, "tests/stray.rs").unwrap_err();
        assert!(err.contains("stray") && err.contains("declares"), "{err}");
    }

    #[test]
    fn file_with_no_package_is_refused() {
        let dir = project(&[("src/lib.rs", "")]);
        assert!(at(&dir, "src/lib.rs").unwrap_err().contains("Cargo.toml"));
    }

    #[test]
    fn declared_library_and_binary_paths_are_followed() {
        let dir = project(&[
            (
                "Cargo.toml",
                "[package]\nname = \"p\"\nautobins = false\n\n[lib]\npath = \"src/core.rs\"\n\n[[bin]]\nname = \"p\"\n\n[[bin]]\nname = \"tool\"\npath = \"src/tool/main.rs\"\n",
            ),
            ("src/core.rs", "mod a;\n"),
            ("src/a.rs", ""),
            ("src/main.rs", ""),
            ("src/tool/main.rs", "mod b;\n"),
            ("src/tool/b.rs", ""),
            ("src/bin/ignored.rs", ""),
        ]);
        assert_eq!(at(&dir, "src/core.rs"), pair("p", ""));
        assert_eq!(at(&dir, "src/a.rs"), pair("p", "a"));
        assert_eq!(at(&dir, "src/main.rs"), pair("p::bin/p", ""));
        assert_eq!(at(&dir, "src/tool/b.rs"), pair("p::bin/tool", "b"));
        let _ = at(&dir, "src/bin/ignored.rs").unwrap_err();
    }

    #[test]
    fn declared_test_without_a_path_is_read_from_tests_and_discovery_can_be_off() {
        let dir = project(&[
            (
                "Cargo.toml",
                "[package]\nname = \"p\"\nautotests = false\n\n[[test]]\nname = \"named\"\n",
            ),
            ("tests/named.rs", "mod x;\n"),
            ("tests/x.rs", ""),
            ("tests/other.rs", ""),
        ]);
        assert_eq!(at(&dir, "tests/named.rs"), pair("p::named", ""));
        assert_eq!(at(&dir, "tests/x.rs"), pair("p::named", "x"));
        let _ = at(&dir, "tests/other.rs").unwrap_err();
    }

    #[test]
    fn discovery_skips_files_that_are_not_rust_and_directories_with_no_main() {
        let dir = project(&[
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            ("tests/one.rs", "mod helpers;\n"),
            ("tests/helpers/mod.rs", ""),
            ("tests/notes.txt", ""),
        ]);
        assert_eq!(at(&dir, "tests/helpers/mod.rs"), pair("p::one", "helpers"));
        let _ = at(&dir, "tests/notes.txt").unwrap_err();
    }

    #[test]
    fn mod_declaration_is_read_from_code_not_comments_or_strings() {
        let dir = project(&[
            ("Cargo.toml", DECLARED),
            ("tests/main.rs", "// mod probe;\nlet s = \"mod probe;\";\n"),
            ("tests/probe.rs", ""),
        ]);
        let _ = at(&dir, "tests/probe.rs").unwrap_err();
    }
}
