//! `anchr preview`: renders a self-contained HTML report with state badges and test links.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::evaluate::{Counts, Entry, State};

/// Renders a standalone HTML document for `entries` and the Markdown pages `(file, text)`.
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
pub fn html(entries: &[Entry], pages: &[(String, String)]) -> String {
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
            "<section class=\"page\"><h1 class=\"page-file\">{}</h1>",
            escape_html(file)
        );
        render_page_body(&mut out, text, &by_id);
        out.push_str("</section>");
    }

    out.push_str("</main>");
    out.push_str(HTML_FOOT);
    out
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
fn render_page_body(out: &mut String, text: &str, by_id: &BTreeMap<&str, &Entry>) {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut fence: Option<(char, usize)> = None;
    let mut in_code = false;

    while let Some(&raw) = lines.get(i) {
        let trimmed = raw.trim();
        if let Some(open) = fence {
            if crate::pages::closes(trimmed, open) {
                fence = None;
                if in_code {
                    out.push_str("</code></pre>");
                    in_code = false;
                }
            } else {
                out.push_str(&escape_html(raw));
                out.push('\n');
            }
            i += 1;
            continue;
        }
        if let Some(open) = crate::pages::opens(trimmed) {
            fence = Some(open);
            out.push_str("<pre><code>");
            in_code = true;
            i += 1;
            continue;
        }

        if let Some(marker) = crate::pages::parse_marker(trimmed)
            && let Some(entry) = by_id.get(marker.id())
        {
            i += 1;
            if matches!(marker, crate::pages::Marker::Heading(_))
                && lines.get(i).is_some_and(|l| l.trim().is_empty())
            {
                i += 1;
            }
            let mut para = Vec::new();
            while let Some(&p) = lines.get(i) {
                let pt = p.trim();
                if pt.is_empty() || pt.starts_with('#') || crate::pages::parse_marker(pt).is_some()
                {
                    break;
                }
                para.push(pt);
                i += 1;
            }
            render_requirement_card(out, entry, &para.join(" "));
            continue;
        }

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if let Some((level, title)) = parse_heading(trimmed) {
            let tag = level.clamp(2, 6);
            let _ = write!(out, "<h{tag}>{}</h{tag}>", escape_html(title));
            i += 1;
            continue;
        }

        let _ = write!(out, "<p>{}</p>", escape_html(trimmed));
        i += 1;
    }
    if in_code {
        out.push_str("</code></pre>");
    }
}

/// Renders one requirement card as HTML (reused by both `anchr preview` and `anchr mdbook`).
#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String via fmt::Write is infallible"
)]
pub fn render_requirement_card(out: &mut String, entry: &Entry, prose: &str) {
    let id = &entry.requirement.id;
    let state = entry.state;
    let escaped_id = escape_html(id);
    let _ = write!(
        out,
        "<div class=\"anchr-req\" id=\"{escaped_id}\" data-state=\"{state}\">\
         <div class=\"anchr-req-head\">\
         <a class=\"anchr-req-id\" href=\"#{escaped_id}\">{escaped_id}</a>\
         <span class=\"anchr-badge {state}\">{state}</span>\
         </div>\
         <p class=\"anchr-req-text\">{}</p>",
        escape_html(prose)
    );
    if !entry.links.is_empty() {
        out.push_str("<div class=\"anchr-links\">");
        for (link, link_state) in &entry.links {
            let _ = write!(
                out,
                "<div class=\"anchr-link\">\
                 <span class=\"anchr-badge {link_state}\">{link_state}</span>\
                 <span>{} {}</span>\
                 <span class=\"anchr-file\">{}:{}</span>\
                 </div>",
                escape_html(&link.binary),
                escape_html(&link.name),
                escape_html(&link.file),
                link.line
            );
        }
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let title = line.get(hashes..)?.strip_prefix(' ')?.trim();
    (!title.is_empty()).then_some((hashes, title))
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
pub const CARD_CSS: &str = r".anchr-req{border:1px solid #30363d;border-left:3px solid #8b949e;border-radius:8px;background:#161b22;padding:12px 16px;margin:12px 0;color:#e6edf3}
.anchr-req[data-state='satisfied']{border-left-color:#3fb950}
.anchr-req[data-state='recorded']{border-left-color:#58a6ff}
.anchr-req[data-state='failed']{border-left-color:#f85149}
.anchr-req[data-state='no-evidence']{border-left-color:#d29922}
.anchr-req-head{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:6px}
.anchr-req-id{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;font-weight:600;color:inherit;text-decoration:none}
.anchr-req-text{margin:0 0 6px;font-size:14px;line-height:1.5}
.anchr-badge{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:11px;padding:2px 8px;border-radius:999px;font-weight:600}
.anchr-badge.satisfied{color:#3fb950;background:rgba(46,160,67,.15)}
.anchr-badge.recorded{color:#58a6ff;background:rgba(56,139,253,.15)}
.anchr-badge.failed{color:#f85149;background:rgba(248,81,73,.15)}
.anchr-badge.no-evidence{color:#d29922;background:rgba(210,153,34,.15)}
.anchr-badge.not-evaluated,.anchr-badge.unlinked{color:#8b949e;background:rgba(139,148,158,.15)}
.anchr-links{display:flex;flex-direction:column;gap:4px;padding-top:8px;margin-top:8px;border-top:1px solid rgba(48,54,61,.7);font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;color:#8b949e}
.anchr-link{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.anchr-file{color:#58a6ff}";

const HTML_HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>anchr preview</title>
<style>
body{margin:0;background:#0d1117;color:#e6edf3;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Helvetica,Arial,sans-serif;font-size:15px;line-height:1.6}
header{position:sticky;top:0;background:rgba(13,17,23,.94);backdrop-filter:blur(8px);border-bottom:1px solid #30363d;padding:12px 24px;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:12px}
.brand{font-weight:700;font-size:16px}
.summary{display:flex;flex-wrap:wrap;gap:6px}
.pill{display:inline-flex;align-items:center;gap:6px;padding:4px 10px;border-radius:999px;font-size:12px;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;border:1px solid #30363d;background:#161b22;color:#e6edf3;cursor:pointer}
.pill.active{border-color:#58a6ff}
.dot{width:8px;height:8px;border-radius:50%;display:inline-block}
.dot.satisfied{background:#3fb950}.dot.recorded{background:#58a6ff}.dot.failed{background:#f85149}.dot.no-evidence{background:#d29922}.dot.not-evaluated,.dot.unlinked{background:#8b949e}
main{max-width:920px;margin:0 auto;padding:24px}
.page-file{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;color:#8b949e;border-bottom:1px solid #30363d;padding-bottom:6px;margin:24px 0 12px}
pre{background:#161b22;border:1px solid #30363d;border-radius:8px;padding:12px;overflow-x:auto;font-size:13px}
.anchr-req{border:1px solid #30363d;border-left:3px solid #8b949e;border-radius:8px;background:#161b22;padding:12px 16px;margin:12px 0;color:#e6edf3}
.anchr-req[data-state='satisfied']{border-left-color:#3fb950}
.anchr-req[data-state='recorded']{border-left-color:#58a6ff}
.anchr-req[data-state='failed']{border-left-color:#f85149}
.anchr-req[data-state='no-evidence']{border-left-color:#d29922}
.anchr-req-head{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:6px}
.anchr-req-id{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;font-weight:600;color:inherit;text-decoration:none}
.anchr-req-text{margin:0 0 6px;font-size:14px;line-height:1.5}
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
