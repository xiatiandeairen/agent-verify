//! The report as one static HTML page next to the run record, in the order a reader decides in:
//! what needs them and what nobody verified, each claim next to its evidence, whether a constraint
//! got looser, the review. No JavaScript; images and logs are in the file, so it can be shared alone.

use crate::report::{self, Item, Report};
use crate::run::Outcome;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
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
:root{color-scheme:light dark;--bg:light-dark(#fff,#10141c);--ink:light-dark(#141a26,#e8ecf4);--mut:light-dark(#5b6577,#97a2b6);--line:light-dark(#dde2ea,#2a3242);--soft:light-dark(#f2f5f9,#181e29);
--ok:light-dark(#0b7a4b,#53cf98);--okb:light-dark(#dff4e9,#12352a);--warn:light-dark(#a34b00,#ffb066);--warnb:light-dark(#ffefdc,#3b2712);--bad:light-dark(#b3261e,#ff9d94);--new:light-dark(#1f4fd8,#8fb0ff);--newb:light-dark(#e3ebff,#1b2950);
--mono:ui-monospace,Menlo,Consolas,monospace}
*{box-sizing:border-box;min-width:0}html{scroll-padding-top:12px}
body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.55 -apple-system,"PingFang SC","Microsoft YaHei",sans-serif;overflow-wrap:anywhere}
a{color:var(--new)}p{margin:0}h1,h2,h3{margin:0;line-height:1.35}ul{margin:0;padding:0;list-style:none}
.in{max-width:1240px;margin:auto;padding:0 clamp(16px,3vw,40px)}main{padding-bottom:44px!important}
header{border-bottom:1px solid var(--line);padding:16px 0 12px}.top{display:flex;flex-wrap:wrap;gap:4px 14px;align-items:baseline}h1{font-size:22px;flex:1 1 420px}.meta{font-size:13px;color:var(--mut)}
.v{font-weight:700;font-size:16px;color:var(--warn)}.v.ok{color:var(--ok)}.v.bad{color:var(--bad)}.v::before{content:"";display:inline-block;width:9px;height:9px;border-radius:50%;background:currentColor;margin-right:7px;vertical-align:1px}
nav{display:flex;flex-wrap:wrap;margin-top:4px;font-size:14.5px}nav a{color:var(--mut);text-decoration:none}nav a:hover{text-decoration:underline}nav a+a::before{content:"·";margin:0 10px}nav .now{color:var(--ink);font-weight:600}
section{padding-top:22px}.h{display:flex;flex-wrap:wrap;gap:2px 12px;align-items:baseline;margin-bottom:10px}h2{font-size:19px}.h p{color:var(--mut);font-size:14.5px}
.two{display:grid;grid-template-columns:1fr 1fr;gap:28px}.two>:only-child{grid-column:1/-1}
.asks{display:grid;gap:10px}.ask{border:2px solid var(--warn);border-radius:10px;padding:12px 16px;display:grid;gap:8px}
.gaps{display:grid;gap:8px;grid-template-columns:repeat(auto-fit,minmax(min(330px,100%),1fr))}.gaps li{background:var(--warnb);border-radius:8px;padding:9px 14px}.gaps b{display:block}
.head{display:flex;flex-wrap:wrap;gap:4px 10px;align-items:center}h3{font-size:15.5px;flex:1 1 200px}h3 span{font-weight:400;font-size:14.5px}
.tag{font-size:13px;font-weight:600;border-radius:6px;padding:1px 9px;white-space:nowrap;color:var(--mut)}.tag.ok{background:var(--okb);color:var(--ok)}.tag.w{background:var(--warnb);color:var(--warn)}
.grid{columns:2;column-gap:14px}.item{border:1px solid var(--line);border-radius:12px;overflow:hidden;break-inside:avoid;margin-bottom:14px}.item.wide{column-span:all;margin-top:14px}.item.wide:first-child{margin-top:0}.item .head .meta{flex-basis:100%}.item>.head{padding:9px 16px;background:var(--soft)}.body{padding:12px 16px;display:grid;gap:10px}
.steps{display:flex;flex-wrap:wrap;gap:14px 20px;align-items:flex-start}.st{flex:0 1 auto;display:flex;flex-direction:column;gap:6px;max-width:100%}.st>b{font-size:14.5px;max-width:300px}.st.text{flex:1 1 300px}.st.text>b{max-width:none}.st.none{flex:0 1 220px}
.pic{border:1px solid var(--line);border-radius:8px;overflow:hidden;width:fit-content;max-width:100%}.pic img{display:block;max-width:100%;max-height:440px;width:auto;height:auto}.pic .x{display:none}.ask .pic img{max-height:300px}
.pic:target{position:fixed;inset:0;z-index:9;width:auto;border:0;border-radius:0;background:#000c;overflow:auto;padding:44px 16px 16px;text-align:center}.pic:target img{max-height:none;margin:auto}.pic:target .x{display:block;position:fixed;top:10px;right:18px;color:#fff;font-weight:600}
pre{background:#141a26;color:#dbe3f2;border-radius:8px;padding:10px 14px;font:13px/1.6 var(--mono);white-space:pre-wrap;margin:0}.st small{color:var(--mut);font-size:13px}
.miss{min-height:72px;border:2px dashed var(--warn);border-radius:8px;display:grid;place-items:center;text-align:center;color:var(--warn);font-weight:600;padding:8px 12px;font-size:14px}
.doubt{background:var(--warnb);color:var(--warn);border-radius:8px;padding:7px 12px;font-weight:600}.files{font-size:13.5px;display:flex;flex-wrap:wrap;gap:2px 14px}
.ck{display:grid;gap:5px;grid-template-columns:repeat(auto-fit,minmax(min(400px,100%),1fr))}.ck li{padding-left:22px;position:relative}.ck li::before{content:"✓";position:absolute;left:2px;color:var(--ok);font-weight:700}.ck small{display:block;color:var(--mut);font:12.5px/1.5 var(--mono)}.ck .none{color:var(--warn);font-weight:600;font-family:inherit}
.map{display:grid;grid-template-columns:repeat(auto-fill,minmax(215px,1fr));gap:8px}.map li{border-radius:8px;padding:7px 11px;background:var(--soft);font:600 13px/1.4 var(--mono)}.map small{display:block;font:13px/1.4 -apple-system,"PingFang SC",sans-serif}.map .n{background:var(--newb);color:var(--new)}.map .w{background:var(--warnb);color:var(--warn)}
.list{display:grid;gap:8px;margin-top:12px}.list li{border:1px solid var(--line);border-radius:8px;padding:8px 14px}.list .was{display:grid;grid-template-columns:1fr 1fr;gap:6px 18px;margin:4px 0}.list .was p{background:var(--soft);border-radius:6px;padding:6px 10px}.list .none{color:var(--warn)}
.review{display:grid;gap:8px;max-width:78ch}summary{cursor:pointer;color:var(--new);font-size:13.5px}details>pre,details>.steps{margin-top:8px}#logs details+details{margin-top:6px}
@media(max-width:760px){.grid{columns:1}.two,.list .was{grid-template-columns:1fr}.st.none{flex-basis:100%}}
"#;

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Images up to this size are embedded as data URIs, so the page stands alone.
const EMBED_IMAGE_MAX: u64 = 5 * 1024 * 1024;
/// Text files up to this size are kept whole at the end of the page.
const INLINE_TEXT_MAX: u64 = 200 * 1024;
/// Images shown for a claim without steps; the rest are folded.
const IMAGES_SHOWN: usize = 4;
/// How much of a log stands next to its claim: all of a short one, else both ends. The command is
/// at the top of a log, the result at the bottom.
const EXCERPT: (usize, usize) = (3, 9);
/// Characters of one line in an excerpt: a file can be a single line.
const LINE_MAX: usize = 300;

fn ext(rel: &str) -> String {
    rel.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_image(rel: &str) -> bool {
    IMAGE_EXT.contains(&ext(rel).as_str())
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

fn excerpt(text: &str) -> String {
    let cut = |l: &str| match l.char_indices().nth(LINE_MAX) {
        Some((at, _)) => format!("{}…", &l[..at]),
        None => l.to_string(),
    };
    let all: Vec<String> = text.trim_end().lines().map(cut).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let (first, last) = EXCERPT;
    // Folding a line or two would save nothing.
    if all.len() <= first + last + 2 {
        return all.join("\n");
    }
    // Rules, blank lines and lone brackets would take the place of lines that say something.
    let said: Vec<&str> = all
        .iter()
        .copied()
        .filter(|l| l.chars().any(char::is_alphanumeric))
        .collect();
    let (head, tail) = if said.len() <= first + last {
        (&said[..], &said[..0])
    } else {
        (&said[..first], &said[said.len() - last..])
    };
    format!(
        "{}\n……节选，另有 {} 行……\n{}",
        head.join("\n"),
        all.len() - head.len() - tail.len(),
        tail.join("\n")
    )
    .trim_end()
    .to_string()
}

/// Without the colour codes a terminal leaves in a log.
fn plain(text: &str) -> String {
    let mut o = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, code)) = rest.split_once("\u{1b}[") {
        o.push_str(before);
        let end = code.find(|c: char| ('@'..='~').contains(&c));
        rest = end.map_or("", |at| &code[at + 1..]);
    }
    o + rest
}

/// Builds the page and remembers each log it named: the same text is kept once, however many
/// records carry a copy of it.
struct Page<'a> {
    r: &'a Report,
    /// Hash of the text to its number.
    seen: BTreeMap<Vec<u8>, usize>,
    /// The logs in the order they were named: file name and text.
    logs: Vec<(String, String)>,
    images: usize,
}

impl Page<'_> {
    /// The number of a text file kept in the page and its text; None for anything else.
    fn log(&mut self, rel: &str) -> Option<(usize, String)> {
        let path = self.r.run.dir.join(rel);
        let size = std::fs::metadata(&path).ok()?.len();
        if size > INLINE_TEXT_MAX {
            return None;
        }
        let bytes = std::fs::read(&path).ok().filter(|b| !b.contains(&0))?;
        let text = plain(&String::from_utf8(bytes).ok()?);
        let key = Sha1::digest(text.as_bytes()).to_vec();
        let logs = &mut self.logs;
        let n = *self.seen.entry(key).or_insert_with(|| {
            logs.push((name(rel).to_string(), text.clone()));
            logs.len()
        });
        Some((n, text))
    }

    /// A link to the text kept at the end of the page, or to the file itself, which is then said
    /// not to come along with the page.
    fn link(&mut self, rel: &str) -> String {
        let label = report::file_note(&self.r.run.dir, rel);
        let (to, label) = match self.log(rel) {
            Some((n, _)) => (format!("#f{n}"), label),
            None => {
                let size = std::fs::metadata(self.r.run.dir.join(rel)).map_or(0, |m| m.len());
                let limit = if is_image(rel) {
                    EMBED_IMAGE_MAX
                } else {
                    INLINE_TEXT_MAX
                };
                let why = if size > limit {
                    "太大"
                } else {
                    "不是文本"
                };
                (url(rel), format!("{label}（{why}，没放进网页）"))
            }
        };
        format!("<a href=\"{to}\">{}</a>", esc(&label))
    }

    /// Whether it can be shown as a picture that comes along with the page.
    fn is_picture(&self, rel: &str) -> bool {
        let path = self.r.run.dir.join(rel);
        let fits = std::fs::metadata(path).is_ok_and(|m| m.len() <= EMBED_IMAGE_MAX);
        is_image(rel) && fits && !report::is_blank(&self.r.run.dir, rel)
    }

    /// Whole and scaled down; a click shows it full size without leaving the page.
    fn image(&mut self, rel: &str) -> String {
        self.images += 1;
        let path = self.r.run.dir.join(rel);
        let mime = match ext(rel).as_str() {
            "jpg" => "jpeg".to_string(),
            e => e.to_string(),
        };
        let bytes = std::fs::read(&path).unwrap_or_default();
        let src = format!("data:image/{mime};base64,{}", base64(&bytes));
        format!(
            "<div class=\"pic\" id=\"p{n}\"><a href=\"#p{n}\"><img alt=\"{}\" src=\"{src}\"></a><a class=\"x\" href=\"#_\">关闭</a></div>",
            esc(name(rel)),
            n = self.images
        )
    }

    fn miss(&self, title: &str, why: &str) -> String {
        let title = match title {
            "" => String::new(),
            t => format!("<b>{}</b>", esc(t)),
        };
        format!(
            "<div class=\"st none\">{title}<div class=\"miss\">{}</div></div>",
            esc(why)
        )
    }

    /// What was seen, above the evidence that shows it.
    fn cell(&mut self, title: &str, rel: &str) -> String {
        if report::is_blank(&self.r.run.dir, rel) {
            return self.miss(title, &report::file_note(&self.r.run.dir, rel));
        }
        let all = files(&self.r.run.dir, &[rel.to_string()]);
        let (images, others): (Vec<&String>, Vec<&String>) =
            all.iter().partition(|f| self.is_picture(f));
        let mut o = String::new();
        for f in &images {
            o += &self.image(f);
        }
        if let ([], [one]) = (&images[..], &others[..]) {
            if let Some((_, text)) = self.log(one) {
                let link = self.link(one);
                return format!(
                    "<div class=\"st text\"><b>{}</b><pre>{}</pre><small>{link}</small></div>",
                    esc(title),
                    esc(&excerpt(&text))
                );
            }
        }
        for f in &others {
            o += &format!("<small>{}</small>", self.link(f));
        }
        format!("<div class=\"st\"><b>{}</b>{o}</div>", esc(title))
    }

    /// The evidence of one claim, and what the reviewer holds against it. `optional`: nothing is
    /// missing when there is none.
    fn proof(&mut self, i: &Item, optional: bool) -> String {
        let mut o = String::new();
        for d in &i.doubts {
            o += &format!("<p class=\"doubt\">审视：对不上，{}</p>", lines(d));
        }
        let mut cells = String::new();
        for s in i.steps {
            cells += &match &s.evidence {
                Some(e) => self.cell(&s.text, e),
                None => self.miss(&s.text, "没留证据"),
            };
        }
        if i.steps.is_empty() && i.evidence.is_empty() && !optional {
            cells += &self.miss("", "没留证据");
        }
        let dir = &self.r.run.dir;
        let (blank, rest): (Vec<String>, Vec<String>) = i
            .evidence
            .iter()
            .cloned()
            .partition(|e| report::is_blank(dir, e));
        for e in &blank {
            cells += &self.miss("", &report::file_note(&self.r.run.dir, e));
        }
        let all = files(&self.r.run.dir, &rest);
        let (images, others): (Vec<&String>, Vec<&String>) =
            all.iter().partition(|f| self.is_picture(f));
        for f in images.iter().take(IMAGES_SHOWN) {
            cells += &self.cell(name(f), f);
        }
        // With nothing else to look at, the one log speaks for the claim.
        let alone = i.steps.is_empty() && images.is_empty() && others.len() == 1;
        if alone {
            cells += &self.cell("", others[0]).replace("<b></b>", "");
        }
        if !cells.is_empty() {
            o += &format!("<div class=\"steps\">{cells}</div>");
        }
        if images.len() > IMAGES_SHOWN {
            let more: String = images[IMAGES_SHOWN..]
                .iter()
                .map(|f| self.cell(name(f), f))
                .collect();
            o += &format!(
                "<details><summary>另外 {} 张图</summary><div class=\"steps\">{more}</div></details>",
                images.len() - IMAGES_SHOWN
            );
        }
        if !alone && !others.is_empty() {
            o += &self.links(&others);
        }
        o
    }

    fn links(&mut self, rels: &[&String]) -> String {
        let mut links: Vec<String> = Vec::new();
        let mut to = std::collections::BTreeSet::new();
        for f in rels {
            let link = self.link(f);
            // The same text under another name is the same evidence.
            if to.insert(link.split('>').next().unwrap_or_default().to_string()) {
                links.push(link);
            }
        }
        format!("<div class=\"files\">{}</div>", links.join(""))
    }

    /// The whole claim; what is enough to recognise it stands out.
    fn title(&self, i: &Item) -> String {
        let text = i.text.trim();
        let Some(c) = i.constraint else {
            return format!("{} {}", i.id, lines(text));
        };
        let short = report::shorten(&c.constraint);
        let (head, rest) = text.split_at(match short.strip_suffix('…') {
            Some(cut) if text.starts_with(cut) => cut.len(),
            _ => text.len(),
        });
        match rest {
            "" => lines(head),
            rest => format!(
                "{}<span>{}</span>",
                esc(head),
                esc(rest).replace('\n', "<br>")
            ),
        }
    }

    fn asks(&mut self) -> String {
        let asks = self.r.asks();
        if asks.is_empty() {
            return String::new();
        }
        let mut o = String::from("<div id=\"ask\"><div class=\"h\"><h2>要你定</h2><p>定了告诉 agent</p></div><div class=\"asks\">");
        for i in &asks {
            let last = &self.r.state.results[&i.id];
            let title = self.title(i);
            let advice: String = report::sentences(&last.text, "")
                .lines()
                .map(|l| format!("<p>{}</p>", esc(l)))
                .collect();
            o += &format!(
                "<article class=\"ask\"><div class=\"head\"><h3>{}</h3><span class=\"tag w\">{}</span></div><div>{advice}</div>{}<p class=\"meta\">{}</p></article>",
                title,
                last.outcome.word(),
                self.proof(i, last.outcome == Outcome::Error),
                esc(&i.id)
            );
        }
        o + "</div></div>"
    }

    fn gaps(&self) -> String {
        let gaps = &self.r.state.gaps;
        if gaps.is_empty() {
            return String::new();
        }
        let all: String = gaps
            .iter()
            .map(|(what, instead)| {
                format!("<li><b>{}</b>现在靠：{}</li>", lines(what), lines(instead))
            })
            .collect();
        format!("<div id=\"gap\"><div class=\"h\"><h2>没验证的，能接受吗？</h2><p>不能接受的，让 agent 补验</p></div><ul class=\"gaps\">{all}</ul></div>")
    }

    fn claims(&mut self) -> String {
        let claims = self.r.claims();
        if claims.is_empty() {
            return String::new();
        }
        let mut o = String::from("<section id=\"did\"><div class=\"h\"><h2>说法和证据对得上吗？</h2><p>虚线格：没留证据，或证据是空的</p></div><div class=\"grid\">");
        // Temporary tests in the order they were told. Constraints by height, so that a short card
        // does not leave a hole beside a tall one.
        let mut sized: Vec<(usize, &Item)> = claims
            .iter()
            .map(|i| {
                let steps = i.steps.iter().filter_map(|s| s.evidence.clone());
                let all: Vec<String> = steps.chain(i.evidence.iter().cloned()).collect();
                let images = files(&self.r.run.dir, &all)
                    .iter()
                    .filter(|f| is_image(f))
                    .count();
                let height = match (i.steps.len().max(images) > 2, images) {
                    (true, _) => 2,
                    (false, 0) => 0,
                    _ => 1,
                };
                (height, i)
            })
            .collect();
        sized.sort_by_key(|(height, i)| i.constraint.map(|_| *height));
        for (height, i) in sized {
            let kind = match i.constraint {
                Some(c) => format!("<p class=\"meta\">{} · {}</p>", esc(&c.kind), esc(&c.id)),
                None => String::new(),
            };
            let thin = if self.r.thin(i) {
                "<span class=\"tag w\">证据不全</span>"
            } else {
                ""
            };
            o += &format!(
                "<article class=\"item{}\"><div class=\"head\"><h3>{}</h3>{thin}{kind}</div><div class=\"body\">{}</div></article>",
                if height == 2 { " wide" } else { "" },
                self.title(i),
                self.proof(i, false)
            );
        }
        o + "</div></section>"
    }

    fn automatic(&mut self) -> String {
        let auto = self.r.automatic();
        if auto.is_empty() {
            return String::new();
        }
        let mut o = format!("<section id=\"auto\"><div class=\"h\"><h2>机器自动判的 {} 条，都过</h2><p>检查脚本或点名的测试说了算</p></div><ul class=\"ck\">", auto.len());
        let mut evidence: Vec<String> = Vec::new();
        for i in &auto {
            let Some(c) = i.constraint else { continue };
            let by = match &c.tests[..] {
                [] => String::new(),
                [one] => format!("<small>{}</small>", esc(one)),
                all => format!(
                    "<details><summary>{} 个测试</summary><small>{}</small></details>",
                    all.len(),
                    all.iter().map(|t| esc(t)).collect::<Vec<_>>().join("<br>")
                ),
            };
            let blank: Vec<String> = i
                .evidence
                .iter()
                .filter(|e| report::is_blank(&self.r.run.dir, e))
                .map(|e| report::file_note(&self.r.run.dir, e))
                .collect();
            let none = match (i.evidence.is_empty(), blank.is_empty()) {
                (true, _) => "<small class=\"none\">没留证据</small>".to_string(),
                (_, false) => format!("<small class=\"none\">{}</small>", esc(&blank.join("、"))),
                _ => String::new(),
            };
            let doubts: String = i
                .doubts
                .iter()
                .map(|d| format!("<p class=\"doubt\">审视：对不上，{}</p>", lines(d)))
                .collect();
            let shown = match i.steps.is_empty() {
                true => {
                    evidence.extend(i.evidence.iter().cloned());
                    none + &doubts
                }
                false => self.proof(i, true),
            };
            o += &format!(
                "<li>{}{by}{shown}</li>",
                esc(&report::name(&c.constraint, &c.id))
            );
        }
        let mut all = files(&self.r.run.dir, &evidence);
        all.retain(|e| !report::is_blank(&self.r.run.dir, e));
        let links = self.links(&all.iter().collect::<Vec<_>>());
        o + "</ul>" + &links + "</section>"
    }

    fn rules(&mut self) -> String {
        let r = self.r;
        let rows = r.change_rows();
        let compared = r.changes.base.is_ok();
        let base = match &r.changes.base {
            Ok(b) => format!(
                "蓝色是新增，橙色是新增或改了却没写原因，灰色照旧；相对 {}",
                esc(b)
            ),
            Err(why) => format!("没法对比（{}），只列 agent 说明", esc(why)),
        };
        let mut o = format!("<section id=\"rule\"><div class=\"h\"><h2>长期约束，有没有被改松？</h2><p>{base}</p></div><ul class=\"map\">");
        let ids = r.constraints.iter().map(|c| c.id.as_str());
        let gone = rows.iter().filter(|w| w.kind == "删除").map(|w| w.id);
        for id in ids.chain(gone) {
            let row = rows.iter().find(|w| w.id == id && compared);
            let mut say: Vec<String> = Vec::new();
            if let Some(last) = r.state.results.get(id) {
                say.push(last.outcome.word().into());
                if last.count > 1 {
                    say.push(format!("登记了 {} 次", last.count));
                }
            }
            let mut class = "";
            if let Some(w) = row {
                say.push(w.kind.into());
                class = if w.kind == "新增" { "n" } else { "" };
                if w.notes.is_none() {
                    say.push("没写原因".into());
                    class = "w";
                }
            }
            o += &format!(
                "<li class=\"{class}\">{}<small>{}</small></li>",
                esc(id),
                esc(&say.join(" · "))
            );
        }
        o += "</ul>";
        let notes = report::change_notes(r);
        let skipped = r.of(Outcome::Skip);
        if notes.is_empty() && skipped.is_empty() {
            return o + "</section>";
        }
        o += "<ul class=\"list\">";
        for n in &notes {
            let was = n.requirement.as_ref().map_or(String::new(), |(was, is)| {
                format!(
                    "<div class=\"was\"><p><b>原</b> {}</p><p><b>现</b> {}</p></div>",
                    lines(was),
                    lines(is)
                )
            });
            let what = n
                .what
                .as_ref()
                .map_or(String::new(), |w| format!("<p>{}</p>", esc(w)));
            let why = match &n.why {
                Some(w) => format!("<p>原因：{}</p>", esc(w)),
                None => "<p class=\"none\">没写原因</p>".into(),
            };
            let diffs: String = n
                .ids
                .iter()
                .filter_map(|id| Some((id, r.changes.diffs.get(id)?)))
                .map(|(id, d)| {
                    format!(
                        "<details><summary>{} 的文件改动</summary><pre>{}</pre></details>",
                        esc(id),
                        esc(d.trim_end())
                    )
                })
                .collect();
            o += &format!(
                "<li><b>{} {}</b>{was}{what}{why}{diffs}</li>",
                esc(&n.kind),
                esc(&n.name)
            );
        }
        for c in &skipped {
            o += &format!(
                "<li><b>跳过 {}</b><p>理由：{}</p>{}</li>",
                esc(&report::name(&c.constraint, &c.id)),
                lines(&r.state.results[&c.id].text),
                self.proof(&r.item(c), true)
            );
        }
        o + "</ul></section>"
    }
}

pub fn render(r: &Report) -> String {
    let f = &r.run.file;
    let review = r.state.review.as_ref().expect("review checked before");
    let title = esc(&r.title());
    let mut page = Page {
        r,
        seen: BTreeMap::new(),
        logs: Vec::new(),
        images: 0,
    };
    let class = match review.verdict.as_str() {
        "可信" => " ok",
        "不可信" => " bad",
        _ => "",
    };
    let nav: String = r
        .counts()
        .iter()
        .map(|(to, text)| {
            let class = if *to == "ask" { " class=\"now\"" } else { "" };
            format!("<a{class} href=\"#{to}\">{}</a>", esc(text))
        })
        .collect();
    let code = f.ended.as_ref().map_or(&f.code, |e| &e.code).show();
    let mut o = format!(
        "<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{CSS}</style></head><body><header id=\"top\"><div class=\"in\"><div class=\"top\"><span class=\"v{class}\">{}</span><h1>{title}</h1><span class=\"meta\">{} · 执行 {} · {}</span></div><nav>{nav}</nav></div></header><main class=\"in\">",
        esc(&review.verdict),
        esc(&r.project),
        esc(&f.id),
        esc(&code)
    );
    let first = page.asks() + &page.gaps();
    if !first.is_empty() {
        o += &format!("<section class=\"two\">{first}</section>");
    }
    o += &page.claims();
    o += &page.automatic();
    o += &page.rules();

    let shown = files(&r.run.dir, &review.evidence);
    let (pictures, texts): (Vec<&String>, Vec<&String>) =
        shown.iter().partition(|f| page.is_picture(f));
    let mut proof = String::new();
    for i in &pictures {
        proof += &page.image(i);
    }
    if !texts.is_empty() {
        proof += &page.links(&texts);
    }
    for d in r.stray_doubts() {
        proof += &format!(
            "<p class=\"doubt\">对不上 {}：{}</p>",
            esc(&d.on),
            lines(&d.text)
        );
    }
    o += &format!(
        "<section id=\"review\"><div class=\"h\"><h2>审视：{}</h2><p>审的 agent 没参与改动</p></div><div class=\"review\">{}{proof}</div></section>",
        esc(&review.verdict),
        paragraphs(&review.text)
    );

    if !page.logs.is_empty() {
        o += "<section id=\"logs\"><div class=\"h\"><h2>日志全文</h2><p>同一份只放一遍</p></div>";
        for (n, (name, text)) in page.logs.iter().enumerate() {
            // The id is inside: following a link opens the fold.
            o += &format!(
                "<details><summary>{}</summary><pre id=\"f{}\">{}</pre></details>",
                esc(name),
                n + 1,
                esc(text.trim_end())
            );
        }
        o += "</section>";
    }
    o + "</main></body></html>\n"
}
