//! Recorded proof adapters: proofs that no test runner reports, all parsed with `tree-sitter`.
//!
//! Each adapter finds the declaration directly under a `r[verify <id>]` marker in its own comment
//! form and reports a recorded link:
//! - `quint`: `//` above a Quint `val` (`val`, `pure val`, `temporal val`) via `tree-sitter-quint`
//! - `typespec`: `//` above a TypeSpec `op` or `model` (decorators allowed between) via `tree-sitter-typespec`
//! - `mjs`: `//` above a brace block (`{` alone on its line) via `tree-sitter-typescript`
//! - `tla`: `\*` above a TLA+ definition (`Name ==` / `Name(...) ==`) and in a `.cfg` header via `tree-sitter-tlaplus`
//! - `shell`: `#` above a shell case line opening with a word listed in `case-words` via `tree-sitter-bash`

use std::path::Path;

use tree_sitter::{Language, Node, Parser};

use crate::finding::Finding;
use crate::id;
use crate::link::{Link, verify_marker};
use crate::typescript::links::{comment_markers as js_comment_markers, has_blank_line};

fn parse(language: &Language, text: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(language)
        .expect("bundled tree-sitter grammar loads");
    parser.parse(text, None)
}

/// Scans a Quint file for `// r[verify <id>]` above a `val` declaration, parsed with
/// `tree-sitter-quint`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-quint` grammar fails to load.
pub fn scan_quint(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_quint::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut links = Vec::new();
    let mut findings = Vec::new();
    walk_quint(
        tree.root_node(),
        file,
        text,
        &raw_lines,
        &mut links,
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn walk_quint(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "documentation_comment") {
        let Some(mut valid) = collect_js_markers(node, file, source, raw_lines, findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(
                    file,
                    &mut valid,
                    "a blank line, not a Quint `val`",
                    findings,
                );
                return;
            }
            if matches!(next.kind(), "comment" | "documentation_comment") {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(name) = quint_val_name(next, source) {
                let label = format!("val {name}");
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "quint", &label));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a Quint `val`"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a Quint `val`",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_quint(child, file, source, raw_lines, links, findings);
    }
}

fn quint_val_name(node: Node<'_>, source: &str) -> Option<String> {
    if !matches!(node.kind(), "value_definition" | "operator_definition") {
        return None;
    }
    let mut has_val = node.kind() == "value_definition";
    let mut ident = None;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "val" {
            has_val = true;
        } else if child.kind() == "identifier" && ident.is_none() {
            ident = child.utf8_text(source.as_bytes()).ok().map(str::to_string);
        }
    }
    if has_val { ident } else { None }
}

/// Scans an `.mjs` file for `// r[verify <id>]` above a brace block (`{` alone on its line),
/// parsed with `tree-sitter-typescript`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typescript` grammar fails to load.
pub fn scan_mjs(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut links = Vec::new();
    let mut findings = Vec::new();
    walk_mjs(
        tree.root_node(),
        file,
        text,
        &raw_lines,
        &mut links,
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn walk_mjs(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if node.kind() == "comment" {
        let Some(mut valid) = collect_js_markers(node, file, source, raw_lines, findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a `{` block", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if next.kind() == "statement_block"
                && raw_lines.get(start_row).is_some_and(|l| l.trim() == "{")
            {
                let name = format!("block:{}", start_row + 1);
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "mjs", &name));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a `{{` block"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a `{` block",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_mjs(child, file, source, raw_lines, links, findings);
    }
}

/// Scans a TypeSpec file for `// r[verify <id>]` above an `op` or `model` declaration, parsed with
/// `tree-sitter-typespec`. Decorators may sit between the marker and the declaration.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typespec` grammar fails to load.
pub fn scan_typespec(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_typespec::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut links = Vec::new();
    let mut findings = Vec::new();
    walk_typespec(
        tree.root_node(),
        file,
        text,
        &raw_lines,
        &mut links,
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn walk_typespec(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "single_line_comment" | "multi_line_comment") {
        let Some(mut valid) = collect_js_markers(node, file, source, raw_lines, findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(
                    file,
                    &mut valid,
                    "a blank line, not a TypeSpec `op` or `model`",
                    findings,
                );
                return;
            }
            if matches!(
                next.kind(),
                "single_line_comment" | "multi_line_comment" | "decorator" | "decorator_list"
            ) {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(decl) = typespec_decl(next, source) {
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "typespec", &decl));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a TypeSpec `op` or `model`"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a TypeSpec `op` or `model`",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_typespec(child, file, source, raw_lines, links, findings);
    }
}

fn typespec_decl(node: Node<'_>, source: &str) -> Option<String> {
    let kw = match node.kind() {
        "operation_statement" => "op",
        "model_statement" => "model",
        _ => return None,
    };
    let name = node
        .child_by_field_name("name")
        .or_else(|| {
            let mut cursor = node.walk();
            node.children(&mut cursor)
                .find(|c| c.kind() == "identifier")
        })
        .and_then(|n| n.utf8_text(source.as_bytes()).ok())?;
    Some(format!("{kw} {name}"))
}

/// Scans a TLA+ `.tla` module or `.cfg` configuration file for `\* r[verify <id>]`, parsed with
/// `tree-sitter-tlaplus`.
///
/// In a `.cfg` file, markers in the configuration header (before any TLC directive) bind to the
/// configuration if the file holds at least one directive; markers directly above a directive bind
/// to that directive. In a `.tla` file, markers bind to a TLA+ definition (`Name ==` or
/// `Name(...) ==`).
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-tlaplus` grammar fails to load.
pub fn scan_tla(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_tlaplus::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let is_cfg = Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"));
    let mut links = Vec::new();
    let mut findings = Vec::new();
    if is_cfg {
        scan_tla_cfg(
            tree.root_node(),
            file,
            text,
            &raw_lines,
            &mut links,
            &mut findings,
        );
    } else {
        walk_tla(
            tree.root_node(),
            file,
            text,
            &raw_lines,
            &mut links,
            &mut findings,
        );
    }
    findings.sort();
    (links, findings)
}

fn walk_tla(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "block_comment") {
        let Some(mut valid) = collect_tla_markers(node, file, source, raw_lines, findings) else {
            return;
        };
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(
                    file,
                    &mut valid,
                    "a blank line, not a TLA+ definition",
                    findings,
                );
                return;
            }
            if matches!(next.kind(), "comment" | "block_comment") {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(name) = tla_def_name(next, source) {
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "tla", &name));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a TLA+ definition"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a TLA+ definition",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_tla(child, file, source, raw_lines, links, findings);
    }
}

fn tla_def_name(node: Node<'_>, source: &str) -> Option<String> {
    let target = if node.kind() == "local_definition" {
        let mut cursor = node.walk();
        node.named_children(&mut cursor).next()?
    } else {
        node
    };
    if !matches!(
        target.kind(),
        "operator_definition" | "function_definition" | "module_definition"
    ) {
        return None;
    }
    target
        .child_by_field_name("name")?
        .utf8_text(source.as_bytes())
        .ok()
        .map(str::to_string)
}

/// Scans a TLC `.cfg` file using `tree-sitter-tlaplus` comment nodes and the non-comment lines
/// between them.
fn scan_tla_cfg(
    root: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    let mut comment_rows = vec![false; raw_lines.len()];
    let mut markers_by_row: Vec<(usize, String, usize)> = Vec::new();
    collect_cfg_comments(
        root,
        file,
        source,
        raw_lines,
        &mut comment_rows,
        &mut markers_by_row,
        findings,
    );

    let first_code_row = raw_lines
        .iter()
        .enumerate()
        .find(|&(row, line)| {
            !comment_rows.get(row).copied().unwrap_or(false) && !line.trim().is_empty()
        })
        .map(|(row, _)| row);

    let has_any_directive = raw_lines.iter().enumerate().any(|(row, line)| {
        !comment_rows.get(row).copied().unwrap_or(false) && tla_cfg_directive(line.trim()).is_some()
    });

    for (comment_end_row, id, marker_line) in markers_by_row {
        let marker_row = marker_line.saturating_sub(1);
        if first_code_row.is_none_or(|code_row| marker_row < code_row) {
            if has_any_directive {
                links.push(Link::recorded(id, file, marker_line, "tla", "header"));
            } else {
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!("`r[verify {id}]` is above an empty TLA+ configuration"),
                ));
            }
            continue;
        }
        // Non-header marker: scan following lines until a non-comment line or blank line.
        let mut row = comment_end_row + 1;
        let mut resolved = false;
        while let Some(line) = raw_lines.get(row) {
            if comment_rows.get(row).copied().unwrap_or(false) {
                row += 1;
                continue;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!(
                        "`r[verify {id}]` is above a blank line, not a TLA+ configuration directive"
                    ),
                ));
                resolved = true;
                break;
            }
            if let Some(directive) = tla_cfg_directive(trimmed) {
                links.push(Link::recorded(&id, file, marker_line, "tla", &directive));
            } else {
                let shown: String = trimmed.chars().take(60).collect();
                findings.push(Finding::new(
                    file,
                    marker_line,
                    format!(
                        "`r[verify {id}]` is above `{shown}`, not a TLA+ configuration directive"
                    ),
                ));
            }
            resolved = true;
            break;
        }
        if !resolved {
            findings.push(Finding::new(
                file,
                marker_line,
                format!("`r[verify {id}]` is above the end of the file, not a TLA+ configuration directive"),
            ));
        }
    }
}

fn collect_cfg_comments(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    comment_rows: &mut [bool],
    markers: &mut Vec<(usize, String, usize)>,
    findings: &mut Vec<Finding>,
) {
    if matches!(node.kind(), "comment" | "block_comment") {
        let start = node.start_position();
        let end = node.end_position();
        for row in start.row..=end.row {
            let own_line = raw_lines.get(row).is_some_and(|l| {
                let before_ok =
                    row > start.row || l.get(..start.column).unwrap_or("").trim().is_empty();
                let after_ok = row < end.row || l.get(end.column..).unwrap_or("").trim().is_empty();
                before_ok && after_ok
            });
            if own_line && let Some(slot) = comment_rows.get_mut(row) {
                *slot = true;
            }
        }
        if let Some(valid) = collect_tla_markers(node, file, source, raw_lines, findings) {
            for (id, line) in valid {
                markers.push((end.row, id, line));
            }
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_cfg_comments(
            child,
            file,
            source,
            raw_lines,
            comment_rows,
            markers,
            findings,
        );
    }
}

/// Scans a shell script for `# r[verify <id>]` directly above a line opening with one of
/// `case_words`, parsed with `tree-sitter-bash`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-bash` grammar fails to load.
pub fn scan_shell(file: &str, text: &str, case_words: &[String]) -> (Vec<Link>, Vec<Finding>) {
    let Some(tree) = parse(&tree_sitter_bash::LANGUAGE.into(), text) else {
        return (Vec::new(), Vec::new());
    };
    let raw_lines: Vec<&str> = text.lines().collect();
    let mut links = Vec::new();
    let mut findings = Vec::new();
    walk_shell(
        tree.root_node(),
        file,
        text,
        &raw_lines,
        case_words,
        &mut links,
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn walk_shell(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    case_words: &[String],
    links: &mut Vec<Link>,
    findings: &mut Vec<Finding>,
) {
    if node.kind() == "comment" {
        let Ok(comment_text) = node.utf8_text(source.as_bytes()) else {
            return;
        };
        let Some(id) = verify_marker(
            comment_text
                .strip_prefix('#')
                .unwrap_or(comment_text)
                .trim(),
        ) else {
            return;
        };
        let start = node.start_position();
        let line = start.row + 1;
        let own_line = raw_lines
            .get(start.row)
            .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
        if !own_line {
            findings.push(Finding::new(
                file,
                line,
                format!("`r[verify {id}]` must sit on a line of its own above the case"),
            ));
            return;
        }
        if !id::is_valid(id) {
            findings.push(Finding::new(
                file,
                line,
                format!("malformed requirement id `{id}` in `r[verify {id}]`"),
            ));
            return;
        }

        let mut valid = vec![(id.to_string(), line)];
        let mut prev_end_row = effective_end_row(node);
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a shell case", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = effective_end_row(next);
                sibling = next.next_sibling();
                continue;
            }
            if let Some(word) = shell_opening_word(next, source)
                && case_words.iter().any(|w| w == word)
            {
                let label: String = raw_lines
                    .get(start_row)
                    .copied()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(80)
                    .collect();
                for (id, marker_line) in valid {
                    links.push(Link::recorded(id, file, marker_line, "shell", &label));
                }
            } else {
                let shown = first_line_preview(next, raw_lines);
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, which does not open with a configured case word"),
                    findings,
                );
            }
            return;
        }
        report_trailing(
            file,
            &mut valid,
            prev_end_row,
            raw_lines,
            "a shell case",
            findings,
        );
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_shell(child, file, source, raw_lines, case_words, links, findings);
    }
}

fn shell_opening_word<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    match node.kind() {
        "command" => node
            .child_by_field_name("name")?
            .utf8_text(source.as_bytes())
            .ok(),
        "redirected_statement" | "pipeline" | "list" | "negated_command" => {
            shell_opening_word(node.named_child(0)?, source)
        }
        _ => None,
    }
}

fn collect_js_markers(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    findings: &mut Vec<Finding>,
) -> Option<Vec<(String, usize)>> {
    let markers = js_comment_markers(node, source, raw_lines);
    validate_markers(markers, file, findings)
}

fn collect_tla_markers(
    node: Node<'_>,
    file: &str,
    source: &str,
    raw_lines: &[&str],
    findings: &mut Vec<Finding>,
) -> Option<Vec<(String, usize)>> {
    let Ok(text) = node.utf8_text(source.as_bytes()) else {
        return None;
    };
    let start = node.start_position();
    let end = node.end_position();
    let mut markers = Vec::new();
    if let Some(rest) = text.strip_prefix("\\*") {
        if let Some(id) = verify_marker(rest.trim()) {
            let own_line = raw_lines
                .get(start.row)
                .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
            markers.push((id.to_string(), start.row + 1, own_line));
        }
    } else if let Some(inner) = text.strip_prefix("(*").and_then(|s| s.strip_suffix("*)")) {
        for (offset, raw) in inner.split('\n').enumerate() {
            let row = start.row + offset;
            let cleaned = raw.trim().trim_start_matches('*').trim();
            if let Some(id) = verify_marker(cleaned) {
                let before_ok = offset > 0
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(..start.column).unwrap_or("").trim().is_empty());
                let after_ok = row < end.row
                    || raw_lines
                        .get(row)
                        .is_some_and(|l| l.get(end.column..).unwrap_or("").trim().is_empty());
                markers.push((id.to_string(), row + 1, before_ok && after_ok));
            }
        }
    }
    validate_markers(markers, file, findings)
}

fn validate_markers(
    markers: Vec<(String, usize, bool)>,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<Vec<(String, usize)>> {
    if markers.is_empty() {
        return None;
    }
    let mut valid = Vec::new();
    for (id, line, own_line) in markers {
        if !own_line {
            findings.push(Finding::new(
                file,
                line,
                format!("`r[verify {id}]` must sit on a line of its own above the declaration"),
            ));
        } else if !id::is_valid(&id) {
            findings.push(Finding::new(
                file,
                line,
                format!("malformed requirement id `{id}` in `r[verify {id}]`"),
            ));
        } else {
            valid.push((id, line));
        }
    }
    (!valid.is_empty()).then_some(valid)
}

fn report_trailing(
    file: &str,
    valid: &mut Vec<(String, usize)>,
    prev_end_row: usize,
    raw_lines: &[&str],
    expected: &str,
    findings: &mut Vec<Finding>,
) {
    if has_blank_line(raw_lines, prev_end_row, raw_lines.len()) {
        flush(
            file,
            valid,
            &format!("a blank line, not {expected}"),
            findings,
        );
    } else {
        flush(
            file,
            valid,
            &format!("the end of the file, not {expected}"),
            findings,
        );
    }
}

fn effective_end_row(node: Node<'_>) -> usize {
    let start = node.start_position();
    let end = node.end_position();
    if end.row > start.row && end.column == 0 {
        end.row - 1
    } else {
        end.row
    }
}

fn first_line_preview(node: Node<'_>, raw_lines: &[&str]) -> String {
    raw_lines
        .get(node.start_position().row)
        .copied()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect()
}

fn flush(file: &str, pending: &mut Vec<(String, usize)>, what: &str, findings: &mut Vec<Finding>) {
    for (id, line) in std::mem::take(pending) {
        findings.push(Finding::new(
            file,
            line,
            format!("`r[verify {id}]` is above {what}"),
        ));
    }
}

const TLA_CFG_KEYWORDS: &[&str] = &[
    "SPECIFICATION",
    "INIT",
    "NEXT",
    "INVARIANT",
    "INVARIANTS",
    "PROPERTY",
    "PROPERTIES",
    "CONSTANT",
    "CONSTANTS",
    "CONSTRAINT",
    "CONSTRAINTS",
    "ACTION_CONSTRAINT",
    "ACTION_CONSTRAINTS",
    "SYMMETRY",
    "VIEW",
    "ALIAS",
    "CHECK_DEADLOCK",
    "POSTCONDITION",
];

fn tla_cfg_directive(code: &str) -> Option<String> {
    let first = code.split_whitespace().next()?;
    TLA_CFG_KEYWORDS
        .contains(&first)
        .then(|| code.chars().take(80).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(links: Vec<Link>) -> Vec<(String, String, String)> {
        links
            .into_iter()
            .map(|l| {
                assert!(l.recorded);
                (l.id, l.binary, l.name)
            })
            .collect()
    }

    #[test]
    fn quint_links_val_declarations_and_rejects_others() {
        let text = r#"
module bank {
  // r[verify q.one]
  val inv_positive = balance >= 0

  val x = "a \"b\" // r[verify q.in-str]"

  // r[verify q.two]
  pure val helper: int = 1

  // r[verify q.bad]
  action step = true

  // r[verify q.blank]

  val after_blank = true
  val inline = 1 // r[verify q.inline]
  // r[verify Bad_Id]
  val ok = true
}
"#;
        let (links, findings) = scan_quint("specs/bank.qnt", text);
        assert_eq!(
            pairs(links),
            [
                ("q.one".into(), "quint".into(), "val inv_positive".into()),
                ("q.two".into(), "quint".into(), "val helper".into()),
            ]
        );
        assert_eq!(findings.len(), 4, "{findings:?}");
    }

    #[test]
    fn typespec_links_op_and_model_through_decorators() {
        let text = r#"
// r[verify api.create]
@post
@doc(
  "Creates an account"
)
op createAccount(@body req: CreateReq): Account;

// r[verify api.account]
@doc("Account")
model Account {
  id: string;
}

// r[verify api.inline]
@get op getAccount(): Account;

// r[verify api.bad]
scalar Id extends string;
"#;
        let (links, findings) = scan_typespec("api/main.tsp", text);
        assert_eq!(
            pairs(links),
            [
                (
                    "api.create".into(),
                    "typespec".into(),
                    "op createAccount".into()
                ),
                (
                    "api.account".into(),
                    "typespec".into(),
                    "model Account".into()
                ),
                (
                    "api.inline".into(),
                    "typespec".into(),
                    "op getAccount".into()
                ),
            ]
        );
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].message.contains("scalar Id"),
            "{:?}",
            findings[0]
        );
    }

    #[test]
    fn mjs_links_brace_block_alone_on_its_line() {
        let text = r"
// r[verify mjs.one]
// intervening comment
{
  const x = 1;
}

// r[verify mjs.blank]

{
}

// r[verify mjs.bad]
if (true) {
}

// r[verify mjs.inline]
{ const y = 2; }

const z = 1; // r[verify mjs.same-line]
// r[verify Bad_Id]
{
}
// r[verify mjs.eof]
";
        let (links, findings) = scan_mjs("scripts/proof.mjs", text);
        assert_eq!(
            pairs(links),
            [("mjs.one".into(), "mjs".into(), "block:4".into())]
        );
        assert_eq!(findings.len(), 6, "{findings:?}");
    }

    #[test]
    fn tla_links_definitions_and_cfg_headers_and_directives() {
        let tla = r#"
---- MODULE Bank ----
(*
 * r[verify tla.inv]
 *)
TypeOK == balance \in Nat

(* single *)
S == "a \"b\" \* r[verify tla.in-str]"

\* r[verify tla.op]
Transfer(from, to, amt) == amt > 0

\* r[verify tla.local]
LOCAL Helper == TRUE

\* r[verify tla.blank]

AfterBlank == TRUE

\* r[verify tla.bad]
VARIABLES balance
Inline == TRUE \* r[verify tla.inline]
\* r[verify Bad_Id]
Ok == TRUE
\* r[verify tla.eof]
====
"#;
        let (links, findings) = scan_tla("specs/Bank.tla", tla);
        assert_eq!(
            pairs(links),
            [
                ("tla.inv".into(), "tla".into(), "TypeOK".into()),
                ("tla.op".into(), "tla".into(), "Transfer".into()),
                ("tla.local".into(), "tla".into(), "Helper".into()),
            ]
        );
        assert_eq!(findings.len(), 5, "{findings:?}");

        let cfg = r"
\* Configuration for Bank
\* r[verify tla.header]

SPECIFICATION Spec
\* r[verify tla.cfg-inv]
INVARIANT TypeOK
\* r[verify tla.cfg-bad]
NOT_A_DIRECTIVE
\* r[verify tla.cfg-blank]

INVARIANT Other
\* r[verify tla.cfg-eof]
";
        let (cfg_links, cfg_findings) = scan_tla("specs/Bank.cfg", cfg);
        assert_eq!(cfg_findings.len(), 3, "{cfg_findings:?}");
        assert_eq!(
            pairs(cfg_links),
            [
                ("tla.header".into(), "tla".into(), "header".into()),
                (
                    "tla.cfg-inv".into(),
                    "tla".into(),
                    "INVARIANT TypeOK".into()
                ),
            ]
        );

        let empty_cfg = "\\* r[verify tla.empty]\n";
        let (empty_links, empty_findings) = scan_tla("specs/Empty.cfg", empty_cfg);
        assert!(empty_links.is_empty());
        assert_eq!(empty_findings.len(), 1);
    }

    #[test]
    fn shell_links_case_lines_with_configured_words() {
        let text = r#"
#!/usr/bin/env bash
# r[verify sh.one]
# intervening comment
check_case "prints version" --version

# r[verify sh.two]
run_test "exits cleanly" | cat

# r[verify sh.blank]

check_case "after blank"

# r[verify sh.bad]
echo "not a case word"

# r[verify sh.assign]
x=1

check_case "inline" # r[verify sh.inline]
# r[verify Bad_Id]
check_case "bad id"

# r[verify sh.eof]
"#;
        let words = vec!["check_case".to_string(), "run_test".to_string()];
        let (links, findings) = scan_shell("scripts/smoke.sh", text, &words);
        assert_eq!(
            pairs(links),
            [
                (
                    "sh.one".into(),
                    "shell".into(),
                    "check_case \"prints version\" --version".into()
                ),
                (
                    "sh.two".into(),
                    "shell".into(),
                    "run_test \"exits cleanly\" | cat".into()
                ),
            ]
        );
        assert_eq!(findings.len(), 6, "{findings:?}");
    }

    #[test]
    fn shell_ignores_hash_inside_quotes() {
        let text = "echo \"# r[verify sh.ignored]\"\ncheck_case \"ok\"\n";
        let (links, findings) = scan_shell("scripts/a.sh", text, &["check_case".into()]);
        assert!(links.is_empty());
        assert!(findings.is_empty());
    }
}
