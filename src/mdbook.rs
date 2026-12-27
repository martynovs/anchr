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

use crate::config::Config;
use crate::evaluate::Entry;
use crate::pages::{Marker, closes, opens, parse_marker};
use crate::preview::{CARD_CSS, render_requirement_card};
use crate::project::Project;

/// Processes an mdBook `[context, book]` JSON payload and returns the transformed `book` JSON.
pub fn process(
    input: &str,
    default_config: &Path,
    cli_junit: &[PathBuf],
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
            transform_items(items, &by_id);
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

fn transform_items(items: &mut [Value], by_id: &BTreeMap<&str, &Entry>) {
    for item in items {
        let Some(chapter) = item.get_mut("Chapter") else {
            continue;
        };
        if let Some(content) = chapter.get("content").and_then(Value::as_str) {
            chapter["content"] = Value::String(transform_markdown(content, by_id));
        }
        if let Some(sub) = chapter.get_mut("sub_items").and_then(Value::as_array_mut) {
            transform_items(sub, by_id);
        }
    }
}

/// Replaces requirement markers and their paragraphs in Markdown with styled HTML cards.
pub fn transform_markdown(markdown: &str, by_id: &BTreeMap<&str, &Entry>) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut fence: Option<(char, usize)> = None;
    let mut injected = false;

    while let Some(&raw) = lines.get(i) {
        let trimmed = raw.trim();
        if let Some(open) = fence {
            if closes(trimmed, open) {
                fence = None;
            }
            out.push_str(raw);
            out.push('\n');
            i += 1;
            continue;
        }
        if let Some(open) = opens(trimmed) {
            fence = Some(open);
            out.push_str(raw);
            out.push('\n');
            i += 1;
            continue;
        }

        if let Some(marker) = parse_marker(trimmed)
            && let Some(entry) = by_id.get(marker.id())
        {
            i += 1;
            if matches!(marker, Marker::Heading(_))
                && lines.get(i).is_some_and(|l| l.trim().is_empty())
            {
                i += 1;
            }
            let mut para = Vec::new();
            while let Some(&p) = lines.get(i) {
                let pt = p.trim();
                if pt.is_empty() || pt.starts_with('#') || parse_marker(pt).is_some() {
                    break;
                }
                para.push(pt);
                i += 1;
            }
            if !injected {
                out.push_str("<style>");
                out.push_str(CARD_CSS);
                out.push_str("</style>\n\n");
                injected = true;
            }
            render_requirement_card(&mut out, entry, &para.join(" "));
            out.push_str("\n\n");
            continue;
        }

        out.push_str(raw);
        out.push('\n');
        i += 1;
    }
    out
}
