//! `anchr preview`: renders a self-contained HTML report with full GFM Markdown (via
//! `pulldown-cmark`), state badges, and test links.

use std::collections::BTreeMap;
use std::fmt::Write;

use pulldown_cmark::{Options, Parser, html as cmark_html};

use crate::config::Forge;
use crate::evaluate::{Counts, Entry, State};
use crate::pages::{Marker, closes, opens, parse_marker};

/// Renders a standalone HTML document for `entries` and the Markdown pages `(file, text)`.
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
pub fn html(
    entries: &[Entry],
    pages: &[(String, String)],
    forge: Option<&Forge>,
    branch: Option<&str>,
) -> String {
    let counts = Counts::of(entries);
    let by_id: BTreeMap<&str, &Entry> = entries
        .iter()
        .map(|e| (e.requirement.id.as_str(), e))
        .collect();
    let total = counts.satisfied
        + counts.failed
        + counts.no_evidence
        + counts.not_evaluated
        + counts.recorded
        + counts.unlinked;

    let mut out = String::new();
    out.push_str(HTML_HEAD);
    let _ = write!(
        out,
        "<header><div class=\"brand\">anchr preview</div><div class=\"summary\">\
         <button class=\"pill active\" onclick=\"filterState('all',this)\">all {total}</button>"
    );
    for (state, count) in [
        (State::Satisfied, counts.satisfied),
        (State::Recorded, counts.recorded),
        (State::Failed, counts.failed),
        (State::NoEvidence, counts.no_evidence),
        (State::NotEvaluated, counts.not_evaluated),
        (State::Unlinked, counts.unlinked),
    ] {
        let _ = write!(
            out,
            "<button class=\"pill\" onclick=\"filterState('{state}',this)\">\
             <span class=\"dot {state}\"></span>{state} {count}</button>"
        );
    }
    out.push_str("</div></header><main>");

    for (file, text) in pages {
        let _ = write!(
            out,
            "<section class=\"page\"><div class=\"page-file\">{}</div>",
            escape_html(file)
        );
        let transformed = replace_requirements(text, &by_id, false, forge, branch);
        render_markdown(&mut out, &transformed);
        out.push_str("</section>");
    }

    out.push_str("</main>");
    out.push_str(HTML_FOOT);
    out
}

/// Replaces requirement markers and their paragraphs in Markdown with styled HTML cards.
/// When `inject_style` is true (for mdBook), prepends a `<style>` block once if any requirement
/// matched.
pub fn replace_requirements(
    markdown: &str,
    by_id: &BTreeMap<&str, &Entry>,
    inject_style: bool,
    forge: Option<&Forge>,
    branch: Option<&str>,
) -> String {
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
            if inject_style && !injected {
                out.push_str("<style>");
                out.push_str(CARD_CSS);
                out.push_str("</style>\n\n");
                injected = true;
            }
            render_requirement_card(&mut out, entry, &para.join(" "), forge, branch);
            out.push_str("\n\n");
            continue;
        }

        out.push_str(raw);
        out.push('\n');
        i += 1;
    }
    out
}

fn render_markdown(out: &mut String, markdown: &str) {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let parser = Parser::new_ext(markdown, options);
    cmark_html::push_html(out, parser);
}

/// Renders one requirement card as HTML (reused by both `anchr preview` and `anchr mdbook`).
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
pub fn render_requirement_card(
    out: &mut String,
    entry: &Entry,
    prose: &str,
    forge: Option<&Forge>,
    branch: Option<&str>,
) {
    let id = &entry.requirement.id;
    let state = entry.state;
    let escaped_id = escape_html(id);
    let mut prose_html = String::new();
    render_markdown(&mut prose_html, prose);
    let _ = write!(
        out,
        "<div class=\"anchr-req\" id=\"{escaped_id}\" data-state=\"{state}\">\
         <div class=\"anchr-req-head\">\
         <a class=\"anchr-req-id\" href=\"#{escaped_id}\">{escaped_id}</a>\
         <span class=\"anchr-badge {state}\">{state}</span>\
         </div>\
         <div class=\"anchr-req-text\">{prose_html}</div>"
    );
    if !entry.carried_by.is_empty() {
        let _ = write!(
            out,
            "<div class=\"anchr-carried\">carried by: {}</div>",
            escape_html(&entry.carried_by.join(", "))
        );
    }
    if !entry.links.is_empty() {
        out.push_str("<div class=\"anchr-links\">");
        for (link, link_state) in &entry.links {
            let location = format!("{}:{}", escape_html(&link.file), link.line);
            let _ = write!(
                out,
                "<div class=\"anchr-link\">\
                 <span class=\"anchr-badge {link_state}\">{link_state}</span>\
                 <span>{} {}</span>",
                escape_html(&link.binary),
                escape_html(&link.name),
            );
            if let Some(forge) = forge {
                let url = escape_html(&forge.file_url(&link.file, link.line, branch));
                let _ = write!(
                    out,
                    "<a class=\"anchr-file\" href=\"{url}\" target=\"_blank\" rel=\"noopener\">{location}</a>"
                );
            } else {
                let _ = write!(out, "<span class=\"anchr-file\">{location}</span>");
            }
            out.push_str("</div>");
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

/// Escapes HTML special characters.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Shared CSS for requirement cards (used by both `anchr preview` and `anchr mdbook`).
pub const CARD_CSS: &str = r".anchr-req{border:1px solid var(--quote-border,#30363d);border-left:3px solid #8b949e;border-radius:10px;background:var(--quote-bg,#161b22);padding:14px 18px;margin:14px 0;color:var(--fg,#e6edf3)}
.anchr-req[data-state='satisfied']{border-left-color:#3fb950}
.anchr-req[data-state='recorded']{border-left-color:#58a6ff}
.anchr-req[data-state='failed']{border-left-color:#f85149}
.anchr-req[data-state='no-evidence']{border-left-color:#d29922}
.anchr-req-head{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:8px}
.anchr-req-id{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;font-weight:600;color:inherit;text-decoration:none}
.anchr-req-text p{margin:0 0 6px;font-size:14px;line-height:1.6}
.anchr-req-text p:last-child{margin-bottom:0}
.anchr-badge{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:11px;padding:2px 9px;border-radius:999px;font-weight:600;letter-spacing:.01em}
.anchr-badge.satisfied{color:#3fb950;background:rgba(46,160,67,.16)}
.anchr-badge.recorded{color:#58a6ff;background:rgba(56,139,253,.16)}
.anchr-badge.failed{color:#f85149;background:rgba(248,81,73,.16)}
.anchr-badge.no-evidence{color:#d29922;background:rgba(210,153,34,.16)}
.anchr-badge.not-evaluated,.anchr-badge.unlinked{color:#8b949e;background:rgba(139,148,158,.16)}
.anchr-links{display:flex;flex-direction:column;gap:5px;padding-top:9px;margin-top:9px;border-top:1px solid var(--quote-border,rgba(48,54,61,.7));font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;color:var(--fg,#8b949e);opacity:.9}
.anchr-link{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.anchr-carried{margin-top:6px;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;opacity:.75}
.anchr-file{color:var(--links,#58a6ff);text-decoration:none}
.anchr-file:hover{text-decoration:underline}";

const HTML_HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>anchr preview</title>
<style>
body{margin:0;background:#0d1117;color:#e6edf3;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Helvetica,Arial,sans-serif;font-size:15px;line-height:1.6}
header{position:sticky;top:0;z-index:10;background:rgba(13,17,23,.94);backdrop-filter:blur(8px);border-bottom:1px solid #30363d;padding:12px 24px;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:12px}
.brand{font-weight:700;font-size:16px}
.summary{display:flex;flex-wrap:wrap;gap:6px}
.pill{display:inline-flex;align-items:center;gap:6px;padding:4px 10px;border-radius:999px;font-size:12px;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;border:1px solid #30363d;background:#161b22;color:#e6edf3;cursor:pointer}
.pill.active{border-color:#58a6ff}
.dot{width:8px;height:8px;border-radius:50%;display:inline-block}
.dot.satisfied{background:#3fb950}.dot.recorded{background:#58a6ff}.dot.failed{background:#f85149}.dot.no-evidence{background:#d29922}.dot.not-evaluated,.dot.unlinked{background:#8b949e}
main{max-width:920px;margin:0 auto;padding:24px}
.page-file{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;color:#8b949e;border-bottom:1px solid #30363d;padding-bottom:6px;margin:24px 0 12px}
h1,h2,h3,h4{color:#e6edf3;margin-top:24px;margin-bottom:12px}
h1,h2{border-bottom:1px solid #21262d;padding-bottom:6px}
a{color:#58a6ff}
blockquote{margin:12px 0;padding:4px 16px;color:#8b949e;border-left:3px solid #30363d}
blockquote p{margin:6px 0}
code{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:85%;background:rgba(110,118,129,.25);padding:2px 6px;border-radius:5px}
pre{background:#161b22;border:1px solid #30363d;border-radius:8px;padding:12px 16px;overflow-x:auto;font-size:13px}
pre code{background:transparent;padding:0;font-size:100%}
table{width:100%;border-collapse:collapse;margin:14px 0;font-size:14px}
th,td{border:1px solid #30363d;padding:8px 12px;text-align:left}
th{background:#161b22;font-weight:600}
tr:nth-child(even) td{background:rgba(22,27,34,.45)}
.anchr-req{border:1px solid #30363d;border-left:3px solid #8b949e;border-radius:8px;background:#161b22;padding:12px 16px;margin:12px 0;color:#e6edf3}
.anchr-req[data-state='satisfied']{border-left-color:#3fb950}
.anchr-req[data-state='recorded']{border-left-color:#58a6ff}
.anchr-req[data-state='failed']{border-left-color:#f85149}
.anchr-req[data-state='no-evidence']{border-left-color:#d29922}
.anchr-req-head{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:6px}
.anchr-req-id{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;font-weight:600;color:inherit;text-decoration:none}
.anchr-req-text p{margin:0 0 6px;font-size:14px;line-height:1.5}
.anchr-req-text p:last-child{margin-bottom:0}
.anchr-badge{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:11px;padding:2px 8px;border-radius:999px;font-weight:600}
.anchr-badge.satisfied{color:#3fb950;background:rgba(46,160,67,.15)}
.anchr-badge.recorded{color:#58a6ff;background:rgba(56,139,253,.15)}
.anchr-badge.failed{color:#f85149;background:rgba(248,81,73,.15)}
.anchr-badge.no-evidence{color:#d29922;background:rgba(210,153,34,.15)}
.anchr-badge.not-evaluated,.anchr-badge.unlinked{color:#8b949e;background:rgba(139,148,158,.15)}
.anchr-links{display:flex;flex-direction:column;gap:4px;padding-top:8px;margin-top:8px;border-top:1px solid rgba(48,54,61,.7);font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;color:#8b949e}
.anchr-link{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.anchr-file{color:#58a6ff}
</style>
</head>
<body>"#;

const HTML_FOOT: &str = r"<script>
function filterState(state,btn){
  document.querySelectorAll('.pill').forEach(p=>p.classList.remove('active'));
  btn.classList.add('active');
  document.querySelectorAll('.anchr-req').forEach(r=>{
    r.style.display=(state==='all'||r.dataset.state===state)?'':'none';
  });
}
</script>
</body>
</html>
";
