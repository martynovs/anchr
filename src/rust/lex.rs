//! A line-wise lexer for Rust source: what is a comment and what is code.
//!
//! The adapter needs only to tell a comment from code and to count braces, so a string's or a
//! char's content is dropped and nothing else is tokenised.

/// One source line, split into its code and its comments.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Line {
    /// The code with comments removed and the content of strings and chars dropped, trimmed.
    pub code: String,
    /// The text of each comment on the line, its leader stripped and trimmed. A line inside a
    /// block comment holds one, empty or not.
    pub comments: Vec<String>,
}

enum State {
    Code,
    Block(usize),
    Str,
    Raw(usize),
}

/// Splits `text` into lines of code and comments.
pub fn lex(text: &str) -> Vec<Line> {
    let mut state = State::Code;
    text.lines().map(|raw| lex_line(raw, &mut state)).collect()
}

fn lex_line(raw: &str, state: &mut State) -> Line {
    let chars: Vec<char> = raw.chars().collect();
    let mut line = Line::default();
    let mut block = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match state {
            State::Code => match (c, next) {
                ('/', Some('/')) => {
                    let rest: String = chars[i + 2..].iter().collect();
                    let rest = rest.strip_prefix(['/', '!']).unwrap_or(&rest);
                    line.comments.push(rest.trim().to_string());
                    break;
                }
                ('/', Some('*')) => {
                    *state = State::Block(1);
                    i += 2;
                    continue;
                }
                ('"', _) => {
                    line.code.push('"');
                    *state = State::Str;
                }
                ('\'', _) => {
                    i = char_literal(&chars, i, &mut line.code);
                    continue;
                }
                ('r', _) if raw_prefix_ok(&chars, i) => {
                    if let Some((hashes, after)) = raw_open(&chars, i) {
                        line.code.push_str("r\"");
                        *state = State::Raw(hashes);
                        i = after;
                        continue;
                    }
                    line.code.push(c);
                }
                _ => line.code.push(c),
            },
            State::Str => match c {
                '\\' => {
                    i += 2;
                    continue;
                }
                '"' => {
                    line.code.push('"');
                    *state = State::Code;
                }
                _ => {}
            },
            State::Raw(hashes) => {
                let hashes = *hashes;
                if c == '"' && chars[i + 1..].iter().take_while(|h| **h == '#').count() >= hashes {
                    line.code.push('"');
                    *state = State::Code;
                    i += 1 + hashes;
                    continue;
                }
            }
            State::Block(depth) => match (c, next) {
                ('/', Some('*')) => {
                    *depth += 1;
                    block.push_str("/*");
                    i += 2;
                    continue;
                }
                ('*', Some('/')) => {
                    *depth -= 1;
                    i += 2;
                    if *depth == 0 {
                        line.comments.push(clean_block(&block));
                        block.clear();
                        *state = State::Code;
                    } else {
                        block.push_str("*/");
                    }
                    continue;
                }
                _ => block.push(c),
            },
        }
        i += 1;
    }
    if matches!(state, State::Block(_)) {
        line.comments.push(clean_block(&block));
    }
    line.code = line.code.trim().to_string();
    line
}

fn clean_block(text: &str) -> String {
    text.trim()
        .trim_start_matches(['*', '!'])
        .trim()
        .to_string()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether the `r` at `i` can start a raw string: it does not end an identifier.
fn raw_prefix_ok(chars: &[char], i: usize) -> bool {
    match i.checked_sub(1).map(|p| chars[p]) {
        None => true,
        Some('b') => i < 2 || !is_ident(chars[i - 2]),
        Some(prev) => !is_ident(prev),
    }
}

/// The hash count and the index after the opening quote of a raw string starting at `i`.
fn raw_open(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
    (chars.get(i + 1 + hashes) == Some(&'"')).then_some((hashes, i + hashes + 2))
}

/// Empties a char literal starting at `i` into `code` and returns the index after it; a lifetime or
/// a label stays code.
fn char_literal(chars: &[char], i: usize, code: &mut String) -> usize {
    let end = match (chars.get(i + 1), chars.get(i + 2)) {
        (Some('\\'), _) => chars[i + 2..]
            .iter()
            .position(|c| *c == '\'')
            .map(|p| i + 2 + p),
        (Some(_), Some('\'')) => Some(i + 2),
        _ => None,
    };
    match end {
        Some(end) => {
            code.push_str("''");
            end + 1
        }
        None => {
            code.push('\'');
            i + 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Line {
        lex(text).remove(0)
    }

    fn comments(text: &str) -> Vec<String> {
        lex(text).into_iter().flat_map(|l| l.comments).collect()
    }

    #[test]
    fn line_comment_leaders_are_stripped() {
        assert_eq!(comments("// r[verify a.b]"), ["r[verify a.b]"]);
        assert_eq!(comments("/// r[verify a.b]"), ["r[verify a.b]"]);
        assert_eq!(comments("//! r[verify a.b]"), ["r[verify a.b]"]);
        assert_eq!(comments("//r[verify a.b]"), ["r[verify a.b]"]);
    }

    #[test]
    fn trailing_comment_leaves_the_code() {
        let line = one("let x = 1; // note");
        assert_eq!(line.code, "let x = 1;");
        assert_eq!(line.comments, ["note"]);
    }

    #[test]
    fn string_content_is_not_a_comment() {
        let line = one(r#"let s = "// r[verify a.b]";"#);
        assert_eq!(line.comments, Vec::<String>::new());
        assert!(line.code.starts_with("let s = \"") && line.code.ends_with("\";"));
        assert!(!line.code.contains("verify"));
    }

    #[test]
    fn escaped_quote_does_not_end_a_string() {
        let line = one(r#"let s = "a\" // b"; // c"#);
        assert_eq!(line.comments, ["c"]);
    }

    #[test]
    fn raw_string_content_is_not_a_comment() {
        assert!(comments("let s = r#\"// r[verify a]\"#;").is_empty());
        assert!(comments("let s = br##\"a\"# // r[verify a]\"##;").is_empty());
        assert_eq!(comments("let r = 1; // k"), ["k"]);
    }

    #[test]
    fn multi_line_string_hides_its_lines() {
        let lines = lex("let s = \"a\n// r[verify a]\nb\"; // end");
        assert_eq!(lines[1].comments, Vec::<String>::new());
        assert_eq!(lines[1].code, "");
        assert_eq!(lines[2].comments, ["end"]);
    }

    #[test]
    fn char_literal_is_not_a_string_or_a_brace() {
        let line = one("let q = '\"'; let b = '{'; let e = '\\''; // c");
        assert_eq!(line.comments, ["c"]);
        assert!(!line.code.contains('{'));
    }

    #[test]
    fn lifetime_stays_code() {
        assert_eq!(
            one("fn f<'a>(x: &'a str) {}").code,
            "fn f<'a>(x: &'a str) {}"
        );
    }

    #[test]
    fn block_comment_text_is_per_line() {
        let lines = lex("/*\n * r[verify a.b]\n */ fn x() {}");
        assert_eq!(lines[0].comments, [""]);
        assert_eq!(lines[1].comments, ["r[verify a.b]"]);
        assert_eq!(lines[2].comments, [""]);
        assert_eq!(lines[2].code, "fn x() {}");
        assert_eq!(comments("/* r[verify a.b] */"), ["r[verify a.b]"]);
        assert_eq!(comments("/** r[verify a.b] */"), ["r[verify a.b]"]);
    }

    #[test]
    fn block_comments_nest() {
        let lines = lex("/* a /* b */ c */ let x = 1; // d");
        assert_eq!(lines[0].code, "let x = 1;");
        assert_eq!(lines[0].comments, ["a /* b */ c", "d"]);
    }

    #[test]
    fn raw_string_may_start_a_line_or_follow_a_byte_prefix() {
        assert!(comments("r\"// r[verify a]\"").is_empty());
        assert!(comments("b\"x\"; br\"// r[verify a]\"").is_empty());
        assert_eq!(comments("let for_r = 1; // k"), ["k"]);
    }

    #[test]
    fn blank_line_has_no_comment() {
        assert_eq!(one("\n"), Line::default());
    }
}
