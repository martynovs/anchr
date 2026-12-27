//! `anchr mdbook`: mdBook preprocessor that turns requirement markers into styled HTML cards with
//! status badges and linked test/proof locations.
//!
//! Configure in `book.toml`:
//! ```toml
//! [preprocessor.anchr]
//! command = "anchr mdbook"
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::config::{Config, Forge};
use crate::evaluate::Entry;
use crate::preview::replace_requirements;
use crate::project::Project;

/// Processes an mdBook `[context, book]` JSON payload and returns the transformed `book` JSON.
pub fn process(
    input: &str,
    default_config: &Path,
    cli_junit: &[PathBuf],
    cli_branch: Option<&str>,
) -> Result<String, String> {
    let parsed: Value =
        serde_json::from_str(input).map_err(|e| format!("invalid mdBook JSON: {e}"))?;
    let pair = parsed
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or_else(|| "expected mdBook [context, book] JSON array".to_string())?;
    let context = pair.first().ok_or_else(|| "missing context".to_string())?;
    let mut book = pair
        .get(1)
        .ok_or_else(|| "missing book".to_string())?
        .clone();

    let config_path = resolve_config_path(context, default_config);
    let (config, root) = Config::load(&config_path)?;
    let project = Project::load(&config, &root)?;
    let junit_paths = if cli_junit.is_empty() {
        resolve_junit_paths(context, &root)
    } else {
        cli_junit.to_vec()
    };
    let junit = crate::cli::read_junit(&root, &config, &junit_paths, false)?;
    let entries = project.evaluate(junit.as_ref());
    let by_id: BTreeMap<&str, &Entry> = entries
        .iter()
        .map(|e| (e.requirement.id.as_str(), e))
        .collect();

    for key in ["sections", "items"] {
        if let Some(items) = book.get_mut(key).and_then(Value::as_array_mut) {
            transform_items(items, &by_id, config.forge.as_ref(), cli_branch);
        }
    }

    serde_json::to_string(&book).map_err(|e| format!("cannot serialise mdBook JSON: {e}"))
}

fn resolve_config_path(context: &Value, default_config: &Path) -> PathBuf {
    let path = context
        .pointer("/config/preprocessor/anchr/config")
        .and_then(Value::as_str)
        .map_or_else(|| default_config.to_path_buf(), PathBuf::from);
    match context.get("root").and_then(Value::as_str) {
        Some(root) if path.is_relative() => Path::new(root).join(path),
        _ => path,
    }
}

fn resolve_junit_paths(context: &Value, root: &Path) -> Vec<PathBuf> {
    context
        .pointer("/config/preprocessor/anchr/junit")
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|p| {
                    let path = PathBuf::from(p);
                    if path.is_relative() {
                        root.join(path)
                    } else {
                        path
                    }
                })
                .collect()
        })
}

fn transform_items(
    items: &mut [Value],
    by_id: &BTreeMap<&str, &Entry>,
    forge: Option<&Forge>,
    branch: Option<&str>,
) {
    for item in items {
        let Some(chapter) = item.get_mut("Chapter") else {
            continue;
        };
        if let Some(content) = chapter.get("content").and_then(Value::as_str) {
            chapter["content"] = Value::String(transform_markdown(content, by_id, forge, branch));
        }
        if let Some(sub) = chapter.get_mut("sub_items").and_then(Value::as_array_mut) {
            transform_items(sub, by_id, forge, branch);
        }
    }
}

/// Replaces requirement markers and their paragraphs in Markdown with styled HTML cards.
pub fn transform_markdown(
    markdown: &str,
    by_id: &BTreeMap<&str, &Entry>,
    forge: Option<&Forge>,
    branch: Option<&str>,
) -> String {
    replace_requirements(markdown, by_id, true, forge, branch)
}
