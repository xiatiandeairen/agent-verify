//! The report as one static HTML page next to the run record: summary band, what needs
//! you, the review, every constraint, temporary tests, constraint changes. No JavaScript; images are
//! embedded and text evidence inlined, so the single file can be opened or shared alone.

use crate::report::Report;
use crate::run::Outcome;
use std::path::Path;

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
:root{
  --bg:#f6f7f5; --panel:#ffffff; --fg:#1d2420; --muted:#5d6862; --line:#dfe4e0;
  --accent:#2f6f5e; --pass:#2f7d4f; --skip:#7a7f7c; --look:#a0661a; --err:#b23b3b;
  --pass-bg:#e6f2ea; --skip-bg:#eef0ee; --look-bg:#f8eedd; --err-bg:#f7e3e3;
  --mono: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  --sans: "Inter", -apple-system, "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif;
}
@media (prefers-color-scheme: dark){:root:not([data-theme="light"]){
  --bg:#141917; --panel:#1c2320; --fg:#e4ebe7; --muted:#9aa6a0; --line:#2c3531;
  --accent:#6fbfa6; --pass:#6cc58f; --skip:#9aa19d; --look:#e0aa5c; --err:#e98585;
  --pass-bg:#1f3428; --skip-bg:#252b28; --look-bg:#3a2e1b; --err-bg:#3d2222; color-scheme:dark}}
:root[data-theme="dark"]{
  --bg:#141917; --panel:#1c2320; --fg:#e4ebe7; --muted:#9aa6a0; --line:#2c3531;
  --accent:#6fbfa6; --pass:#6cc58f; --skip:#9aa19d; --look:#e0aa5c; --err:#e98585;
  --pass-bg:#1f3428; --skip-bg:#252b28; --look-bg:#3a2e1b; --err-bg:#3d2222; color-scheme:dark}
body{margin:0;background:var(--bg);color:var(--fg);font-family:var(--sans);line-height:1.55}
.wrap{max-width:960px;margin:0 auto;padding-block:28px 64px;padding-left:max(16px,env(safe-area-inset-left,0px));padding-right:max(16px,env(safe-area-inset-right,0px));display:grid;gap:28px}
h1{font-size:1.25rem;margin:0;text-wrap:balance}
h2{font-size:.8rem;letter-spacing:.08em;text-transform:uppercase;color:var(--muted);margin:0 0 10px}
.meta{color:var(--muted);font-size:.85rem;font-family:var(--mono)}
.summary{background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:18px 20px;display:grid;gap:12px}
.verdict{display:flex;flex-wrap:wrap;align-items:center;gap:10px}
.pill{display:inline-flex;align-items:center;gap:6px;border-radius:999px;padding:3px 10px;font-size:.8rem;font-weight:600;white-space:nowrap}
.pill.pass{background:var(--pass-bg);color:var(--pass)} .pill.skip{background:var(--skip-bg);color:var(--skip)}
.pill.look{background:var(--look-bg);color:var(--look)} .pill.err{background:var(--err-bg);color:var(--err)}
.pill.big{font-size:1rem;padding:4px 14px}
.counts{display:flex;flex-wrap:wrap;gap:8px}
.decide{display:grid;gap:12px}
.card{background:var(--panel);border:1px solid var(--line);border-left:4px solid var(--look);border-radius:8px;padding:14px 16px;display:grid;gap:10px;min-width:0}
.card.err{border-left-color:var(--err)}
.head{display:flex;flex-wrap:wrap;gap:8px;align-items:baseline}
.rid{font-family:var(--mono);font-size:.9rem;font-weight:600;overflow-wrap:anywhere}
.advice{background:var(--bg);border-radius:6px;padding:8px 10px;overflow-wrap:anywhere}
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:10px}
.shots figure{margin:0;display:grid;gap:4px}
.shots img{width:100%;border:1px solid var(--line);border-radius:6px;background:var(--panel)}
.shots figcaption{font-size:.75rem;color:var(--muted);overflow-wrap:anywhere}
.review{background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:16px 18px;display:grid;gap:10px}
.review p{margin:0}
table{width:100%;border-collapse:collapse;font-size:.9rem}
.tablebox{background:var(--panel);border:1px solid var(--line);border-radius:10px;overflow-x:auto}
th,td{text-align:left;padding:9px 12px;border-bottom:1px solid var(--line);vertical-align:top}
th{font-size:.75rem;color:var(--muted);font-weight:600;letter-spacing:.04em}
tr:last-child td{border-bottom:none}
td.type{font-family:var(--mono);color:var(--muted);font-size:.8rem;white-space:nowrap}
details summary{cursor:pointer;color:var(--accent);font-size:.82rem}
details summary:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
pre{font-family:var(--mono);font-size:.78rem;background:var(--bg);border-radius:6px;padding:10px;overflow-x:auto;margin:8px 0 0;white-space:pre}
.ctext{font-size:.85rem;color:var(--muted);margin-top:4px}
.changes{display:grid;gap:8px}
.change{background:var(--panel);border:1px solid var(--line);border-radius:8px;padding:10px 14px;display:grid;gap:4px}
.kind{font-size:.75rem;font-weight:600;border-radius:4px;padding:1px 6px;background:var(--skip-bg);color:var(--fg)}
.note{font-size:.88rem;overflow-wrap:anywhere} .note.none{color:var(--err)}
.empty{color:var(--muted);font-size:.88rem;margin:0}
"#;

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Images up to this size are embedded as data URIs, so the page stands alone.
const EMBED_IMAGE_MAX: u64 = 1024 * 1024;
/// Text files up to this size are inlined in `<details><pre>`.
const INLINE_TEXT_MAX: u64 = 200 * 1024;

fn ext(rel: &str) -> String {
    rel.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn name(rel: &str) -> &str {
    rel.strip_prefix("evidence/").unwrap_or(rel)
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

/// Evidence paths with directories expanded into their files, sorted.
fn files(dir: &Path, rels: &[String]) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let p = dir.join(rel);
        if p.is_dir() {
            let mut kids: Vec<String> = std::fs::read_dir(&p)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| format!("{rel}/{}", e.file_name().to_string_lossy()))
                        .collect()
                })
                .unwrap_or_default();
            kids.sort();
            for k in kids {
                walk(dir, &k, out);
            }
        } else {
            out.push(rel.to_string());
        }
    }
    let mut out = Vec::new();
    for r in rels {
        walk(dir, r, &mut out);
    }
    out
}

/// Images in a grid, text files inlined in `<details>`, anything else as a link.
fn evidence(r: &Report, rels: &[String]) -> String {
    let dir = &r.run.dir;
    let all = files(dir, rels);
    let (images, others): (Vec<&String>, Vec<&String>) = all
        .iter()
        .partition(|f| IMAGE_EXT.contains(&ext(f).as_str()));
    let mut o = String::new();
    if !images.is_empty() {
        o.push_str("<div class=\"shots\">");
        for f in images {
            let path = dir.join(f);
            let size = std::fs::metadata(&path)
                .map(|m| m.len())
                .unwrap_or(u64::MAX);
            let src = match std::fs::read(&path) {
                Ok(b) if size <= EMBED_IMAGE_MAX => {
                    let mime = match ext(f).as_str() {
                        "jpg" | "jpeg" => "image/jpeg".to_string(),
                        e => format!("image/{e}"),
                    };
                    format!("data:{mime};base64,{}", base64(&b))
                }
                _ => url(f),
            };
            o.push_str(&format!(
                "<figure><a href=\"{}\"><img alt=\"{n}\" src=\"{src}\"></a><figcaption>{n}</figcaption></figure>",
                url(f),
                n = esc(name(f))
            ));
        }
        o.push_str("</div>");
    }
    for f in others {
        let path = dir.join(f);
        let size = std::fs::metadata(&path)
            .map(|m| m.len())
            .unwrap_or(u64::MAX);
        let text = if size <= INLINE_TEXT_MAX {
            std::fs::read(&path)
                .ok()
                .filter(|b| !b.contains(&0))
                .and_then(|b| String::from_utf8(b).ok())
        } else {
            None
        };
        match text {
            Some(t) => o.push_str(&format!(
                "<details><summary>{}</summary><pre>{}</pre></details>",
                esc(name(f)),
                esc(t.trim_end())
            )),
            None => o.push_str(&format!(
                "<div class=\"meta\">证据：<a href=\"{}\">{}</a></div>",
                url(f),
                esc(name(f))
            )),
        }
    }
    o
}

fn lines(t: &str) -> String {
    esc(t.trim()).replace('\n', "<br>")
}

/// Blank lines start a new paragraph; single newlines stay as line breaks.
fn paragraphs(t: &str) -> String {
    let mut o = String::new();
    let mut para: Vec<&str> = Vec::new();
    for l in t.trim().lines().chain(std::iter::once("")) {
        if l.trim().is_empty() {
            if !para.is_empty() {
                o.push_str(&format!("<p>{}</p>", lines(&para.join("\n"))));
                para.clear();
            }
        } else {
            para.push(l);
        }
    }
    o
}

fn outcome_class(o: Outcome) -> &'static str {
    match o {
        Outcome::Pass => "pass",
        Outcome::Skip => "skip",
        Outcome::Look => "look",
        Outcome::Error => "err",
    }
}

fn verdict_class(v: &str) -> &'static str {
    match v {
        "可信" => "pass",
        "不可信" => "err",
        _ => "look",
    }
}

pub fn render(r: &Report) -> String {
    let f = &r.run.file;
    let review = r.state.review.as_ref().expect("review checked before");
    let look = r.of(Outcome::Look);
    let error = r.of(Outcome::Error);
    let rows = r.change_rows();
    let mut o = String::from("<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    o.push_str(&format!(
        "<title>验证报告 {}</title><style>{CSS}</style></head><body><div class=\"wrap\">",
        esc(&f.id)
    ));

    // 1. Summary band.
    let vc = verdict_class(&review.verdict);
    o.push_str(&format!(
        "<section class=\"summary\" id=\"summary\" aria-label=\"结论\"><div class=\"verdict\"><span class=\"pill {vc} big\">{}</span><h1>要你决定 {}</h1></div><div class=\"counts\">",
        esc(&review.verdict),
        look.len() + error.len()
    ));
    for (word, class, n) in [
        ("过", "pass", r.of(Outcome::Pass).len()),
        ("跳过", "skip", r.of(Outcome::Skip).len()),
        ("要你看", "look", look.len()),
        ("跑不了", "err", error.len()),
        ("临时测试", "skip", r.state.temps.len()),
        ("约束改动", "skip", rows.len()),
    ] {
        o.push_str(&format!("<span class=\"pill {class}\">{word} {n}</span>"));
    }
    let ended = f.ended.as_ref().map(|e| e.code.show()).unwrap_or_default();
    o.push_str(&format!(
        "</div><div class=\"meta\">执行 {} · {} 条约束都已登记 · 代码 {} → {}</div></section>",
        esc(&f.id),
        r.constraints.len(),
        esc(&f.code.show()),
        esc(&ended)
    ));

    // 2. What needs you.
    o.push_str(
        "<section id=\"decide\" aria-label=\"要你决定\"><h2>要你决定</h2><div class=\"decide\">",
    );
    if look.is_empty() && error.is_empty() {
        o.push_str("<p class=\"empty\">没有要你决定的</p>");
    }
    for (constraints, card, pill, word, label) in [
        (&look, "card", "look", "要你看", "建议："),
        (&error, "card err", "err", "跑不了", "说明："),
    ] {
        for constraint in constraints.iter() {
            let last = &r.state.results[&constraint.id];
            o.push_str(&format!(
                "<article class=\"{card}\"><div class=\"head\"><span class=\"pill {pill}\">{word}</span><span class=\"rid\">{}</span><span class=\"meta\">{}</span></div><div class=\"ctext\">{}</div><div class=\"advice\"><b>{label}</b>{}</div>{}</article>",
                esc(&constraint.id),
                esc(&constraint.kind),
                lines(&constraint.constraint),
                lines(&last.text),
                evidence(r, &last.evidence)
            ));
        }
    }
    o.push_str("</div></section>");

    // 3. Review.
    o.push_str(&format!(
        "<section class=\"review\" id=\"review\" aria-label=\"审视\"><h2>审视</h2><div class=\"verdict\"><span class=\"pill {vc}\">{}</span></div>{}{}</section>",
        esc(&review.verdict),
        paragraphs(&review.text),
        evidence(r, &review.evidence)
    ));

    // 4. Every constraint.
    o.push_str("<section id=\"constraints\" aria-label=\"全部约束\"><h2>全部约束</h2><div class=\"tablebox\"><table><thead><tr><th>约束</th><th>类型</th><th>结果</th><th>依据</th></tr></thead><tbody>");
    for constraint in &r.constraints {
        let last = &r.state.results[&constraint.id];
        let mut basis = match last.outcome {
            Outcome::Look | Outcome::Error => "见“要你决定”".to_string(),
            _ => lines(&last.text),
        };
        if last.count > 1 {
            if !basis.is_empty() {
                basis.push_str("<br>");
            }
            basis.push_str(&format!("中途登记 {} 次", last.count));
        }
        if !last.evidence.is_empty() && !matches!(last.outcome, Outcome::Look | Outcome::Error) {
            basis.push_str(&format!(
                "<details><summary>证据 {} 份</summary>{}</details>",
                last.evidence.len(),
                evidence(r, &last.evidence)
            ));
        }
        o.push_str(&format!(
            "<tr><td><span class=\"rid\">{}</span><div class=\"ctext\">{}</div></td><td class=\"type\">{}</td><td><span class=\"pill {}\">{}</span></td><td>{basis}</td></tr>",
            esc(&constraint.id),
            lines(&constraint.constraint),
            esc(&constraint.kind),
            outcome_class(last.outcome),
            last.outcome.word()
        ));
    }
    o.push_str("</tbody></table></div></section>");

    // 5. Temporary tests.
    o.push_str("<section id=\"temps\" aria-label=\"临时测试\"><h2>临时测试</h2>");
    if r.state.temps.is_empty() {
        o.push_str("<p class=\"empty\">没有</p>");
    } else {
        o.push_str("<div class=\"tablebox\"><table><tbody>");
        for t in &r.state.temps {
            let ev = if t.evidence.is_empty() {
                String::new()
            } else {
                format!(
                    "<details><summary>证据 {} 份</summary>{}</details>",
                    t.evidence.len(),
                    evidence(r, &t.evidence)
                )
            };
            o.push_str(&format!(
                "<tr><td>{}</td><td>{ev}</td></tr>",
                lines(&t.text)
            ));
        }
        o.push_str("</tbody></table></div>");
    }
    o.push_str("</section>");

    // 6. Constraint changes.
    let base = match &r.changes.base {
        Ok(b) => format!("相对 {}", esc(b)),
        Err(why) => format!("没法对比（{}），只列 agent 说明", esc(why)),
    };
    o.push_str(&format!(
        "<section id=\"changes\" aria-label=\"约束改动\"><h2>约束改动 · {base}</h2><div class=\"changes\">"
    ));
    if rows.is_empty() {
        o.push_str("<p class=\"empty\">没有</p>");
    }
    for row in &rows {
        let note = match row.notes {
            Some(n) => format!(
                "<div class=\"note\">agent 说明：{}</div>",
                n.iter().map(|t| lines(t)).collect::<Vec<_>>().join("<br>")
            ),
            None => "<div class=\"note none\">agent 说明：（无）</div>".into(),
        };
        let diff = r
            .changes
            .diffs
            .get(row.id)
            .map(|d| {
                format!(
                    "<details><summary>constraint.yaml 改动</summary><pre>{}</pre></details>",
                    esc(d.trim_end())
                )
            })
            .unwrap_or_default();
        o.push_str(&format!(
            "<div class=\"change\"><div class=\"head\"><span class=\"rid\">{}</span><span class=\"kind\">{}</span><span class=\"meta\">{}</span></div>{note}{diff}</div>",
            esc(row.id),
            row.kind,
            esc(&row.files.join("、"))
        ));
    }
    o.push_str("</div></section></div></body></html>\n");
    o
}
