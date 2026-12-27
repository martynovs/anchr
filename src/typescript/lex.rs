//! A line-wise lexer for TypeScript/JavaScript source: comments, strings, and template literals.

/// One source line, split into code, a string-stripped skeleton for delimiter tracking, and its
/// comments.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Line {
    /// The code with comments removed (string literals preserved), trimmed.
    pub code: String,
    /// The code with comments and string/template contents removed, trimmed.
    pub skeleton: String,
    /// The text of each comment on the line, its leader stripped and trimmed.
    pub comments: Vec<String>,
}

enum State {
    Code,
    Block,
    DoubleStr,
    SingleStr,
    Template,
}

/// Splits `text` into lines of code, skeleton, and comments.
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
                    line.comments.push(rest.trim().to_string());
                    break;
                }
                ('/', Some('*')) => {
                    *state = State::Block;
                    i += 2;
                    continue;
                }
                ('"', _) => {
                    line.code.push('"');
                    line.skeleton.push('"');
                    *state = State::DoubleStr;
                }
                ('\'', _) => {
                    line.code.push('\'');
                    line.skeleton.push('\'');
                    *state = State::SingleStr;
                }
                ('`', _) => {
                    line.code.push('`');
                    line.skeleton.push('`');
                    *state = State::Template;
                }
                _ => {
                    line.code.push(c);
                    line.skeleton.push(c);
                }
            },
            State::DoubleStr => {
                line.code.push(c);
                match c {
                    '\\' => {
                        if let Some(escaped) = next {
                            line.code.push(escaped);
                        }
                        i += 2;
                        continue;
                    }
                    '"' => {
                        line.skeleton.push('"');
                        *state = State::Code;
                    }
                    _ => {}
                }
            }
            State::SingleStr => {
                line.code.push(c);
                match c {
                    '\\' => {
                        if let Some(escaped) = next {
                            line.code.push(escaped);
                        }
                        i += 2;
                        continue;
                    }
                    '\'' => {
                        line.skeleton.push('\'');
                        *state = State::Code;
                    }
                    _ => {}
                }
            }
            State::Template => {
                line.code.push(c);
                match c {
                    '\\' => {
                        if let Some(escaped) = next {
                            line.code.push(escaped);
                        }
                        i += 2;
                        continue;
                    }
                    '`' => {
                        line.skeleton.push('`');
                        *state = State::Code;
                    }
                    _ => {}
                }
            }
            State::Block => match (c, next) {
                ('*', Some('/')) => {
                    line.comments.push(clean_block(&block));
                    block.clear();
                    *state = State::Code;
                    i += 2;
                    continue;
                }
                _ => block.push(c),
            },
        }
        i += 1;
    }
    if matches!(state, State::Block) {
        line.comments.push(clean_block(&block));
    }
    // Single- and double-quoted JS/TS strings cannot span lines unless escaped with `\`.
    // Resetting here prevents an apostrophe or quote inside a regex literal (e.g. `/don't/`)
    // from poisoning subsequent lines.
    if matches!(state, State::DoubleStr | State::SingleStr) && !raw.ends_with('\\') {
        *state = State::Code;
    }
    line.code = line.code.trim().to_string();
    line.skeleton = line.skeleton.trim().to_string();
    line
}

fn clean_block(text: &str) -> String {
    text.trim().trim_start_matches('*').trim().to_string()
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
    fn line_and_block_comments_are_extracted() {
        assert_eq!(comments("// r[verify a.b]"), ["r[verify a.b]"]);
        assert_eq!(comments("/* r[verify a.b] */"), ["r[verify a.b]"]);
        let lines = lex("/*\n * r[verify a.b]\n */\ntest('x', () => {});");
        assert_eq!(lines[1].comments, ["r[verify a.b]"]);
        assert_eq!(lines[3].code, "test('x', () => {});");
    }

    #[test]
    fn strings_and_templates_hide_comments_and_delimiters_in_skeleton() {
        let line = one(r#"test("a (// r[verify x])", () => {});"#);
        assert!(line.comments.is_empty());
        assert_eq!(line.code, r#"test("a (// r[verify x])", () => {});"#);
        assert_eq!(line.skeleton, r#"test("", () => {});"#);
    }

    #[test]
    fn multiline_template_hides_markers() {
        let lines = lex("const s = `\n// r[verify a.b]\n`;\n");
        assert!(lines[1].comments.is_empty());
        assert_eq!(lines[1].skeleton, "");
    }

    #[test]
    fn quote_in_regex_literal_does_not_poison_following_lines() {
        let lines = lex("expect(s).toMatch(/don't/);\n// r[verify a.b]\ntest('ok', () => {});\n");
        assert_eq!(lines[1].comments, ["r[verify a.b]"]);
        assert_eq!(lines[2].code, "test('ok', () => {});");
    }
}
