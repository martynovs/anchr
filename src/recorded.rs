//! Recorded proof adapters: proofs that no test runner reports.
//!
//! Each adapter finds the declaration directly under a `r[verify <id>]` marker in its own comment
//! form and reports a recorded link:
//! - `quint`: `//` above a Quint `val` (`val`, `pure val`, `temporal val`)
//! - `typespec`: `//` above a TypeSpec `op` or `model` (decorators allowed between)
//! - `mjs`: `//` above a brace block (`{` alone on its line)
//! - `tla`: `\*` above a TLA+ definition (`Name ==` / `Name(...) ==`) and in a `.cfg` header
//! - `shell`: `#` above a shell case line opening with a word listed in `case-words`

use tree_sitter::{Node, Parser};

use crate::finding::Finding;
use crate::id;
use crate::link::{Link, verify_marker};
use crate::typescript::links::{comment_markers as js_comment_markers, has_blank_line};

/// Scans a Quint file for `// r[verify <id>]` above a `val` declaration.
pub fn scan_quint(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    scan_c_style(file, text, "quint", "a Quint `val`", |code| {
        quint_val_name(code).map(|name| format!("val {name}"))
    })
}

/// Scans an `.mjs` file for `// r[verify <id>]` above a brace block (`{` alone on its line),
/// parsed with `tree-sitter-typescript`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-typescript` grammar fails to load.
pub fn scan_mjs(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        .expect("tree-sitter-typescript grammar loads");
    let Some(tree) = parser.parse(text, None) else {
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
        let markers = js_comment_markers(node, source, raw_lines);
        if markers.is_empty() {
            return;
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
        if valid.is_empty() {
            return;
        }
        let mut prev_end_row = node.end_position().row;
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a `{` block", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = next.end_position().row;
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
                let shown: String = raw_lines
                    .get(start_row)
                    .copied()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(60)
                    .collect();
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, not a `{{` block"),
                    findings,
                );
            }
            return;
        }
        if has_blank_line(raw_lines, prev_end_row, raw_lines.len()) {
            flush(file, &mut valid, "a blank line, not a `{` block", findings);
        } else {
            flush(
                file,
                &mut valid,
                "the end of the file, not a `{` block",
                findings,
            );
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_mjs(child, file, source, raw_lines, links, findings);
    }
}

/// Scans a TypeSpec file for `// r[verify <id>]` above an `op` or `model` declaration.
/// `@decorator` lines (including multiline decorator arguments) may sit between the marker and the
/// declaration.
pub fn scan_typespec(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let lexed = lex_js(text);
    let mut links = Vec::new();
    let mut findings = Vec::new();
    let mut pending: Vec<(String, usize)> = Vec::new();
    let mut open_decorator_parens: usize = 0;

    for (index, line) in lexed.iter().enumerate() {
        let number = index + 1;
        collect_markers(file, number, line, &mut pending, &mut findings);
        if line.code.is_empty() {
            if line.comments.is_empty() && open_decorator_parens == 0 {
                flush(
                    file,
                    &mut pending,
                    "a blank line, not a TypeSpec `op` or `model`",
                    &mut findings,
                );
            }
            continue;
        }
        if open_decorator_parens > 0 {
            open_decorator_parens = update_parens(open_decorator_parens, &line.skeleton);
            continue;
        }
        let rest = strip_typespec_decorators(&line.code, &mut open_decorator_parens);
        if rest.is_empty() || open_decorator_parens > 0 {
            continue;
        }
        if pending.is_empty() {
            continue;
        }
        if let Some(decl) = typespec_decl(rest) {
            for (id, marker_line) in std::mem::take(&mut pending) {
                links.push(Link::recorded(id, file, marker_line, "typespec", &decl));
            }
        } else {
            let shown: String = rest.chars().take(60).collect();
            flush(
                file,
                &mut pending,
                &format!("`{shown}`, not a TypeSpec `op` or `model`"),
                &mut findings,
            );
        }
    }
    flush(
        file,
        &mut pending,
        "the end of the file, not a TypeSpec `op` or `model`",
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

/// Scans a TLA+ `.tla` module or `.cfg` configuration file for `\* r[verify <id>]`.
///
/// In a `.cfg` file, markers in the configuration header (before any TLC directive) bind to the
/// configuration if the file holds at least one directive; markers directly above a directive bind
/// to that directive. In a `.tla` file, markers bind to a TLA+ definition (`Name ==` or
/// `Name(...) ==`).
pub fn scan_tla(file: &str, text: &str) -> (Vec<Link>, Vec<Finding>) {
    let is_cfg = std::path::Path::new(file)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cfg"));
    let lexed = lex_tla(text);
    let mut links = Vec::new();
    let mut findings = Vec::new();
    let mut pending: Vec<(String, usize)> = Vec::new();
    let mut header_pending: Vec<(String, usize)> = Vec::new();
    let mut seen_code = false;
    let mut seen_directive = false;

    for (index, line) in lexed.iter().enumerate() {
        let number = index + 1;
        for comment in &line.comments {
            if let Some(id) = verify_marker(comment) {
                if !line.code.is_empty() {
                    findings.push(Finding::new(
                        file,
                        number,
                        format!(
                            "`r[verify {id}]` must sit on a line of its own above the declaration"
                        ),
                    ));
                } else if !id::is_valid(id) {
                    findings.push(Finding::new(
                        file,
                        number,
                        format!("malformed requirement id `{id}` in `r[verify {id}]`"),
                    ));
                } else if is_cfg && !seen_code {
                    header_pending.push((id.to_string(), number));
                } else {
                    pending.push((id.to_string(), number));
                }
            }
        }

        if line.code.is_empty() {
            if line.comments.is_empty() {
                let what = if is_cfg {
                    "a blank line, not a TLA+ configuration directive"
                } else {
                    "a blank line, not a TLA+ definition"
                };
                flush(file, &mut pending, what, &mut findings);
            }
            continue;
        }

        seen_code = true;

        if is_cfg {
            if let Some(directive) = tla_cfg_directive(&line.code) {
                seen_directive = true;
                for (id, marker_line) in std::mem::take(&mut header_pending) {
                    links.push(Link::recorded(id, file, marker_line, "tla", "header"));
                }
                for (id, marker_line) in std::mem::take(&mut pending) {
                    links.push(Link::recorded(id, file, marker_line, "tla", &directive));
                }
            } else if !pending.is_empty() {
                let shown: String = line.code.chars().take(60).collect();
                flush(
                    file,
                    &mut pending,
                    &format!("`{shown}`, not a TLA+ configuration directive"),
                    &mut findings,
                );
            }
        } else if !pending.is_empty() {
            if let Some(name) = tla_def_name(&line.code) {
                for (id, marker_line) in std::mem::take(&mut pending) {
                    links.push(Link::recorded(id, file, marker_line, "tla", &name));
                }
            } else {
                let shown: String = line.code.chars().take(60).collect();
                flush(
                    file,
                    &mut pending,
                    &format!("`{shown}`, not a TLA+ definition"),
                    &mut findings,
                );
            }
        }
    }

    if is_cfg && !seen_directive {
        flush(
            file,
            &mut header_pending,
            "an empty TLA+ configuration",
            &mut findings,
        );
    }
    let eof_what = if is_cfg {
        "the end of the file, not a TLA+ configuration directive"
    } else {
        "the end of the file, not a TLA+ definition"
    };
    flush(file, &mut pending, eof_what, &mut findings);
    findings.sort();
    (links, findings)
}

/// Scans a shell script for `# r[verify <id>]` directly above a line opening with one of
/// `case_words`, parsed with `tree-sitter-bash`.
///
/// # Panics
///
/// Panics only if the bundled `tree-sitter-bash` grammar fails to load.
pub fn scan_shell(file: &str, text: &str, case_words: &[String]) -> (Vec<Link>, Vec<Finding>) {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .expect("tree-sitter-bash grammar loads");
    let Some(tree) = parser.parse(text, None) else {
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
        let mut prev_end_row = node.end_position().row;
        let mut sibling = node.next_sibling();
        while let Some(next) = sibling {
            let start_row = next.start_position().row;
            if has_blank_line(raw_lines, prev_end_row, start_row) {
                flush(file, &mut valid, "a blank line, not a shell case", findings);
                return;
            }
            if next.kind() == "comment" {
                prev_end_row = next.end_position().row;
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
                let shown: String = raw_lines
                    .get(start_row)
                    .copied()
                    .unwrap_or("")
                    .trim()
                    .chars()
                    .take(60)
                    .collect();
                flush(
                    file,
                    &mut valid,
                    &format!("`{shown}`, which does not open with a configured case word"),
                    findings,
                );
            }
            return;
        }
        if has_blank_line(raw_lines, prev_end_row, raw_lines.len()) {
            flush(file, &mut valid, "a blank line, not a shell case", findings);
        } else {
            flush(
                file,
                &mut valid,
                "the end of the file, not a shell case",
                findings,
            );
        }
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

fn scan_c_style(
    file: &str,
    text: &str,
    kind: &str,
    expected: &str,
    matcher: impl Fn(&str) -> Option<String>,
) -> (Vec<Link>, Vec<Finding>) {
    let lexed = lex_js(text);
    let mut links = Vec::new();
    let mut findings = Vec::new();
    let mut pending: Vec<(String, usize)> = Vec::new();

    for (index, line) in lexed.iter().enumerate() {
        let number = index + 1;
        collect_markers(file, number, line, &mut pending, &mut findings);
        if line.code.is_empty() {
            if line.comments.is_empty() {
                flush(
                    file,
                    &mut pending,
                    &format!("a blank line, not {expected}"),
                    &mut findings,
                );
            }
            continue;
        }
        if pending.is_empty() {
            continue;
        }
        if let Some(name) = matcher(&line.code) {
            for (id, marker_line) in std::mem::take(&mut pending) {
                links.push(Link::recorded(id, file, marker_line, kind, &name));
            }
        } else {
            let shown: String = line.code.chars().take(60).collect();
            flush(
                file,
                &mut pending,
                &format!("`{shown}`, not {expected}"),
                &mut findings,
            );
        }
    }
    flush(
        file,
        &mut pending,
        &format!("the end of the file, not {expected}"),
        &mut findings,
    );
    findings.sort();
    (links, findings)
}

fn collect_markers(
    file: &str,
    number: usize,
    line: &JsLine,
    pending: &mut Vec<(String, usize)>,
    findings: &mut Vec<Finding>,
) {
    for comment in &line.comments {
        if let Some(id) = verify_marker(comment) {
            if !line.code.is_empty() {
                findings.push(Finding::new(
                    file,
                    number,
                    format!("`r[verify {id}]` must sit on a line of its own above the declaration"),
                ));
            } else if !id::is_valid(id) {
                findings.push(Finding::new(
                    file,
                    number,
                    format!("malformed requirement id `{id}` in `r[verify {id}]`"),
                ));
            } else {
                pending.push((id.to_string(), number));
            }
        }
    }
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

fn update_parens(mut depth: usize, skeleton: &str) -> usize {
    for c in skeleton.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// Strips leading `@decorator` / `@decorator(...)` forms from a TypeSpec line, updating
/// `open_parens` if a decorator's argument list continues onto the next line.
fn strip_typespec_decorators<'a>(mut s: &'a str, open_parens: &mut usize) -> &'a str {
    loop {
        s = s.trim_start();
        let Some(after_at) = s.strip_prefix('@') else {
            return s;
        };
        let name_end = after_at
            .char_indices()
            .take_while(|&(_, c)| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            .last()
            .map_or(0, |(i, c)| i + c.len_utf8());
        s = after_at.get(name_end..).unwrap_or("").trim_start();
        if s.starts_with('(') {
            let mut depth = 0_usize;
            let mut in_str = false;
            let mut escaped = false;
            let mut end = None;
            for (i, c) in s.char_indices() {
                if in_str {
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        in_str = false;
                    }
                    continue;
                }
                match c {
                    '"' => in_str = true,
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(i + 1);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(idx) = end {
                s = s.get(idx..).unwrap_or("");
            } else {
                *open_parens = depth;
                return "";
            }
        }
    }
}

/// Extracts the identifier of a Quint `val` declaration (`val x`, `pure val x`, `temporal val x`).
fn quint_val_name(code: &str) -> Option<String> {
    let mut words = code.split_whitespace();
    let first = words.next()?;
    let name_token = match first {
        "val" => words.next()?,
        "pure" | "temporal" => {
            if words.next()? != "val" {
                return None;
            }
            words.next()?
        }
        _ => return None,
    };
    let name = take_ident(name_token)?;
    Some(name.to_string())
}

/// Extracts `op <name>` or `model <name>` from a TypeSpec declaration line.
fn typespec_decl(code: &str) -> Option<String> {
    let mut words = code.split_whitespace();
    let kw = words.next()?;
    if !matches!(kw, "op" | "model") {
        return None;
    }
    let name = take_ident(words.next()?)?;
    Some(format!("{kw} {name}"))
}

fn take_ident(s: &str) -> Option<&str> {
    let end = s
        .char_indices()
        .take_while(|&(i, c)| {
            if i == 0 {
                c.is_ascii_alphabetic() || c == '_'
            } else {
                c.is_ascii_alphanumeric() || c == '_'
            }
        })
        .last()
        .map(|(i, c)| i + c.len_utf8())?;
    s.get(..end)
}

/// Extracts the identifier of a TLA+ definition (`Name ==`, `Name(a, b) ==`, `LOCAL Name ==`).
fn tla_def_name(code: &str) -> Option<String> {
    let rest = code
        .strip_prefix("LOCAL")
        .filter(|r| r.starts_with(char::is_whitespace))
        .map_or(code, str::trim_start);
    let name = take_ident(rest)?;
    let mut after = rest.get(name.len()..)?.trim_start();
    if after.starts_with('(') {
        let mut depth = 0_usize;
        let mut close = None;
        for (i, c) in after.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i + 1);
                        break;
                    }
                }
                _ => {}
            }
        }
        after = after.get(close?..)?.trim_start();
    }
    after.starts_with("==").then(|| name.to_string())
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

#[derive(Default)]
struct SimpleLine {
    code: String,
    comments: Vec<String>,
}

/// Line-wise lexer for TLA+ (`\*` line comments, `(* ... *)` block comments, `"..."` strings).
fn lex_tla(text: &str) -> Vec<SimpleLine> {
    let mut in_block = false;
    text.lines()
        .map(|raw| {
            let chars: Vec<char> = raw.chars().collect();
            let mut line = SimpleLine::default();
            let mut block = String::new();
            let mut in_str = false;
            let mut i = 0;
            while let Some(&c) = chars.get(i) {
                let next = chars.get(i + 1).copied();
                if in_block {
                    if c == '*' && next == Some(')') {
                        line.comments
                            .push(block.trim().trim_start_matches('*').trim().to_string());
                        block.clear();
                        in_block = false;
                        i += 2;
                        continue;
                    }
                    block.push(c);
                } else if in_str {
                    line.code.push(c);
                    if c == '\\' {
                        if let Some(escaped) = next {
                            line.code.push(escaped);
                        }
                        i += 2;
                        continue;
                    }
                    if c == '"' {
                        in_str = false;
                    }
                } else {
                    match (c, next) {
                        ('\\', Some('*')) => {
                            let rest: String = chars.get(i + 2..).unwrap_or(&[]).iter().collect();
                            line.comments.push(rest.trim().to_string());
                            break;
                        }
                        ('(', Some('*')) => {
                            in_block = true;
                            i += 2;
                            continue;
                        }
                        ('"', _) => {
                            in_str = true;
                            line.code.push(c);
                        }
                        _ => line.code.push(c),
                    }
                }
                i += 1;
            }
            if in_block {
                line.comments
                    .push(block.trim().trim_start_matches('*').trim().to_string());
            }
            line.code = line.code.trim().to_string();
            line
        })
        .collect()
}

/// Line-wise lexer for C-style `//` and `/* ... */` comments (Quint and TypeSpec).
#[derive(Default)]
struct JsLine {
    code: String,
    skeleton: String,
    comments: Vec<String>,
}

fn lex_js(text: &str) -> Vec<JsLine> {
    let mut in_block = false;
    text.lines()
        .map(|raw| {
            let chars: Vec<char> = raw.chars().collect();
            let mut line = JsLine::default();
            let mut block = String::new();
            let mut in_str = false;
            let mut i = 0;
            while let Some(&c) = chars.get(i) {
                let next = chars.get(i + 1).copied();
                if in_block {
                    if c == '*' && next == Some('/') {
                        line.comments
                            .push(block.trim().trim_start_matches('*').trim().to_string());
                        block.clear();
                        in_block = false;
                        i += 2;
                        continue;
                    }
                    block.push(c);
                } else if in_str {
                    line.code.push(c);
                    if c == '\\' {
                        if let Some(escaped) = next {
                            line.code.push(escaped);
                        }
                        i += 2;
                        continue;
                    }
                    if c == '"' {
                        line.skeleton.push('"');
                        in_str = false;
                    }
                } else {
                    match (c, next) {
                        ('/', Some('/')) => {
                            let rest: String = chars.get(i + 2..).unwrap_or(&[]).iter().collect();
                            line.comments.push(rest.trim().to_string());
                            break;
                        }
                        ('/', Some('*')) => {
                            in_block = true;
                            i += 2;
                            continue;
                        }
                        ('"', _) => {
                            in_str = true;
                            line.code.push('"');
                            line.skeleton.push('"');
                        }
                        _ => {
                            line.code.push(c);
                            line.skeleton.push(c);
                        }
                    }
                }
                i += 1;
            }
            if in_block {
                line.comments
                    .push(block.trim().trim_start_matches('*').trim().to_string());
            }
            line.code = line.code.trim().to_string();
            line.skeleton = line.skeleton.trim().to_string();
            line
        })
        .collect()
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
/*
 * block comment
 * r[verify q.one]
 */
val inv_positive = balance >= 0 // trailing

/* inline block */ val x = "a \"b\" // r[verify q.in-str]"

// r[verify q.two]
pure val helper: int = 1

// r[verify q.three]
temporal val liveness = eventually(done)

// r[verify q.bad]
action step = true

// r[verify q.blank]

val after_blank = true
val inline = 1 // r[verify q.inline]
// r[verify Bad_Id]
val ok = true
"#;
        let (links, findings) = scan_quint("specs/bank.qnt", text);
        assert_eq!(
            pairs(links),
            [
                ("q.one".into(), "quint".into(), "val inv_positive".into()),
                ("q.two".into(), "quint".into(), "val helper".into()),
                ("q.three".into(), "quint".into(), "val liveness".into()),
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
  ("Creates an account")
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
