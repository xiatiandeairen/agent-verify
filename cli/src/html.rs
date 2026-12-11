//! The report as one HTML page next to the run record: the same content as
//! `report.txt`, with evidence linked (images shown inline).

use crate::report::Report;
use crate::run::Outcome;

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// A relative path as a URL: percent-encode everything but unreserved characters and `/`.
pub fn url(rel: &str) -> String {
    let mut o = String::new();
    for b in rel.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

const CSS: &str = r#"
:root{--bg:#fff;--fg:#1d1d1f;--muted:#6e6e73;--line:#e5e5ea;--pass:#1a7f37;--look:#b26a00;--error:#c62828;--card:#f6f6f8}
@media (prefers-color-scheme:dark){:root{--bg:#1c1c1e;--fg:#f2f2f7;--muted:#a1a1a6;--line:#3a3a3c;--pass:#3fb950;--look:#d29922;--error:#f85149;--card:#242426}}
body{background:var(--bg);color:var(--fg);font:15px/1.55 -apple-system,BlinkMacSystemFont,"PingFang SC",sans-serif;max-width:1100px;margin:0 auto;padding:16px}
h1{font-size:20px;margin:8px 0}h2{font-size:17px;margin:24px 0 8px;border-bottom:1px solid var(--line);padding-bottom:4px}
.meta,.note{color:var(--muted);font-size:13px}
.card{background:var(--card);border-radius:8px;padding:8px 12px;margin:8px 0;overflow-wrap:anywhere}
.pass{color:var(--pass)}.look{color:var(--look)}.error{color:var(--error)}
img{max-width:100%;border:1px solid var(--line);display:block;margin:4px 0}
ul{margin:4px 0;padding-left:20px}
"#;

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

fn evidence(rel: &[String]) -> String {
    let mut o = String::new();
    for r in rel {
        let is_image = r
            .rsplit_once('.')
            .is_some_and(|(_, e)| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()));
        o.push_str(&format!(
            "<div class=\"note\">证据：<a href=\"{}\">{}</a></div>",
            url(r),
            esc(r)
        ));
        if is_image {
            o.push_str(&format!("<img src=\"{}\" alt=\"{}\">", url(r), esc(r)));
        }
    }
    o
}

pub fn render(r: &Report) -> String {
    let f = &r.run.file;
    let mut o = String::from("<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    o.push_str(&format!(
        "<title>执行 {}</title><style>{CSS}</style></head><body>",
        esc(&f.id)
    ));
    let mut lines = r.text.lines();
    o.push_str(&format!("<h1>{}</h1>", esc(lines.next().unwrap_or(""))));
    o.push_str(&format!(
        "<p class=\"meta\">开始 {} · 结束 {} · 项目 {}</p>",
        esc(&f.started),
        esc(f.ended.as_ref().map_or("", |e| e.at.as_str())),
        esc(&f.root)
    ));
    if let Some(rv) = &r.state.review {
        o.push_str(&format!(
            "<h2>审视</h2><div class=\"card\">{}{}</div>",
            esc(rv.text.trim()),
            evidence(&rv.evidence)
        ));
    }

    let look = r.of(Outcome::Look);
    let error = r.of(Outcome::Error);
    o.push_str(&format!(
        "<h2>要你决定（{}）</h2>",
        look.len() + error.len()
    ));
    for (rules, class, word) in [(&look, "look", "要你看"), (&error, "error", "跑不了")] {
        for rule in rules.iter() {
            let last = &r.state.results[&rule.id];
            o.push_str(&format!(
                "<div class=\"card\"><b>{}</b> <span class=\"{class}\">{word}</span><div>{}</div><div class=\"note\">{}</div>{}</div>",
                esc(&rule.id),
                esc(last.text.trim()),
                esc(&rule.rule),
                evidence(&last.evidence)
            ));
        }
    }

    let pass = r.of(Outcome::Pass);
    let skip = r.of(Outcome::Skip);
    o.push_str(&format!(
        "<h2>过 {}｜跳过 {}｜要你看 {}｜跑不了 {}</h2><ul>",
        pass.len(),
        skip.len(),
        look.len(),
        error.len()
    ));
    for rule in &skip {
        o.push_str(&format!(
            "<li>跳过 <b>{}</b>：{}</li>",
            esc(&rule.id),
            esc(r.state.results[&rule.id].text.trim())
        ));
    }
    for rule in &pass {
        let last = &r.state.results[&rule.id];
        o.push_str(&format!(
            "<li><span class=\"pass\">过</span> <b>{}</b>{}</li>",
            esc(&rule.id),
            evidence(&last.evidence)
        ));
    }
    o.push_str("</ul>");

    o.push_str(&format!("<h2>临时测试（{}）</h2>", r.state.temps.len()));
    for t in &r.state.temps {
        o.push_str(&format!(
            "<div class=\"card\">{}{}</div>",
            esc(t.text.trim()),
            evidence(&t.evidence)
        ));
    }

    match &r.changes.base {
        Some(b) => o.push_str(&format!("<h2>规则改动（相对 {}）</h2><ul>", esc(b))),
        None => o.push_str("<h2>规则改动：取不到默认分支</h2><ul>"),
    }
    for (id, what, notes) in r.change_rows() {
        let notes = notes
            .map(|n| {
                n.iter()
                    .map(|t| esc(t.trim()))
                    .collect::<Vec<_>>()
                    .join("<br>")
            })
            .unwrap_or_else(|| "（无）".into());
        o.push_str(&format!(
            "<li><b>{}</b> {}<div class=\"note\">agent 说明：{}</div></li>",
            esc(id),
            esc(&what),
            notes
        ));
    }
    o.push_str("</ul>");

    let many = r.recorded_many();
    if !many.is_empty() {
        o.push_str("<h2>中途多次登记</h2><ul>");
        for (id, n) in many {
            o.push_str(&format!("<li>{} {n} 次</li>", esc(id)));
        }
        o.push_str("</ul>");
    }
    o.push_str("</body></html>\n");
    o
}
