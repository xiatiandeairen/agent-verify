//! The report as one static HTML page next to the run record, in the order a reader decides in:
//! what is theirs to decide and why the verdict is what it is, what nobody verified, each claim
//! with the lines and pictures that show it, the constraints, the review. One column, so that it
//! reads in a narrow window. No JavaScript; images and logs are in the file, so it can be shared alone.

use crate::evidence::{self, name, Kind, FRAME, LISTED};
use crate::report::{self, head_body, Change, Item, Report};
use crate::run::{Group, Outcome, Step};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::rc::Rc;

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
:root{color-scheme:light dark;--bg:light-dark(#fff,#10151c);--fg:light-dark(#1a2130,#e4e9f0);--mut:light-dark(#5f6b7d,#9aa6b6);--line:light-dark(#e3e7ee,#2a3441);--soft:light-dark(#f5f7fa,#19212b);
--ok:light-dark(#1a7f4f,#5cc18c);--warn:light-dark(#b4540a,#f0a55a);--warnb:light-dark(#fff1df,#3a2a15);--bad:light-dark(#b3261e,#ff9d94);--link:light-dark(#2a5bd0,#8fb1ff);--add:light-dark(#dff5e6,#173a26);--del:light-dark(#fde4e4,#40191c);
--mono:ui-monospace,"SF Mono",Menlo,Consolas,monospace}
*{box-sizing:border-box;margin:0;padding:0;min-width:0}html{scroll-padding-top:52px}
body{background:var(--bg);color:var(--fg);font:15px/1.6 -apple-system,"PingFang SC","Microsoft YaHei","Helvetica Neue",sans-serif;-webkit-text-size-adjust:100%;overflow-wrap:anywhere}
.in{max-width:980px;margin:auto;padding:0 28px}main{padding-bottom:60px}a{color:var(--link);text-decoration:none}ol,ul{list-style:none}
code,.f{font-family:var(--mono);font-size:.87em}small{font-weight:400;font-size:13.5px;color:var(--mut);margin-left:8px}
.bar{position:sticky;top:0;z-index:2;background:var(--bg);border-bottom:1px solid var(--line)}
.bar .in{display:flex;align-items:baseline;gap:12px;height:42px;line-height:42px;white-space:nowrap}
.bar b{font-size:17px;overflow:hidden;text-overflow:ellipsis;flex:0 1 auto}.bar .v,.bar .go{flex:none}.v{font-weight:700;color:var(--warn)}.v.ok{color:var(--ok)}.v.bad{color:var(--bad)}
.v::before{content:"";display:inline-block;width:9px;height:9px;border-radius:50%;background:currentColor;margin-right:7px}
.go{margin-left:auto;font-size:13.5px}.go a{color:var(--mut)}.go a+a::before{content:"·";margin:0 8px;color:var(--line)}
.sum{margin-top:12px}.sum a{color:inherit}.sum a+a::before{content:"·";margin:0 8px;color:var(--mut)}.meta{font-size:13px;color:var(--mut)}
section{margin-top:22px}h2{font-size:17px;margin-bottom:6px}h3{font-size:15px}.empty{font-size:14px;color:var(--mut)}
.asks li{display:grid;grid-template-columns:86px 1fr auto;gap:0 12px;padding:7px 0;border-top:1px solid var(--line);align-items:baseline}
.k{font-size:13px;font-weight:600;color:var(--warn)}.asks .clip{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden}.asks p,.rows p,.claim,.note{font-size:14px;color:var(--mut)}.asks a{font-size:13px}
.why li{padding-left:16px;position:relative;font-size:14px}.why li::before{content:"·";position:absolute;left:4px;color:var(--mut)}
.grp{font-size:13.5px;color:var(--mut);margin-top:14px;padding-bottom:3px;border-bottom:1px solid var(--line)}.grp span{font-weight:400}.grp.ask,.grp.open{color:var(--warn)}
.rows li{display:grid;grid-template-columns:30px 1fr;padding:7px 0;border-bottom:1px solid var(--line)}.rows li:last-child{border:0}
.no{font:600 13px/24px var(--mono);color:var(--mut)}.rows.settled b{font-weight:500}
.to{font-size:13px;color:var(--ok);margin-left:10px}.to::before{content:"→ "}
.now{font-size:14px;color:var(--fg)!important}.now>span,.doubt>span{font-size:12.5px;font-weight:600;color:var(--mut);margin-right:8px}
article{border-top:1px solid var(--line);padding:10px 0 12px}
article h3{display:grid;grid-template-columns:38px 1fr auto;gap:0 10px;align-items:baseline}
.vd{font-size:12.5px;font-weight:600;color:var(--warn);white-space:nowrap}.vd.box{background:var(--warnb);border-radius:5px;padding:0 7px}
.note,.claim,.steps,.doubt,.sub{margin-left:48px}.sub{font-size:12.5px;color:var(--mut)}.sub.auto{margin:6px 0 0}.note{color:var(--fg)}.note b{margin-right:8px;color:var(--warn);font-size:12.5px}
.steps{margin-top:6px}.steps>li{position:relative;padding:2px 0 6px 22px}.steps>li.strip,.steps>li.bare{padding-left:0}
.steps>li[data-n]::before{content:attr(data-n);position:absolute;left:0;top:5px;width:16px;height:16px;border-radius:50%;background:var(--soft);color:var(--mut);font:600 11px/16px var(--mono);text-align:center}
.steps p{font-size:14.5px}.ev{font-size:12.5px;color:var(--mut);display:flex;flex-wrap:wrap;gap:0 10px;align-items:baseline}.ev.none,.miss{color:var(--warn)}
.ev .at{color:var(--fg)}.ev .nop{font-style:italic}.badge{font-weight:600;color:var(--warn);background:var(--warnb);border-radius:5px;padding:0 7px}
pre{font:12.5px/1.55 var(--mono);background:var(--soft);border-left:2px solid var(--line);padding:4px 10px;margin-top:2px;white-space:pre-wrap;color:var(--mut)}
pre.x{padding-left:0;color:var(--fg)}pre.x .l{display:block;padding-left:4.4em;text-indent:-4.4em}
pre.x .ln{display:inline-block;width:3.4em;text-indent:0;text-align:right;margin-right:1em;opacity:.55}
pre.x .gap{height:0;border-top:1px dashed var(--line);margin:3px 0 3px 4.4em;padding:0}pre.x .more{color:var(--mut);padding-left:4.4em;text-indent:0}
.files{font:12.5px/1.6 var(--mono);background:var(--soft);border-left:2px solid var(--line);padding:4px 10px;margin-top:2px}.files div{display:flex;gap:12px}.files span{margin-left:auto;color:var(--mut);white-space:nowrap}
.strip{display:flex;flex-wrap:wrap;gap:12px 14px;align-items:flex-start}figure{position:relative;max-width:100%}
.pic{display:block;border:1px solid var(--line);border-radius:6px;overflow:hidden;background:var(--soft);max-width:100%;position:relative}
.pic img{display:block;width:100%;height:100%;object-fit:cover;object-position:top}.pic.free img{width:auto;height:auto;max-width:100%;max-height:380px}.pic .x{display:none}
.pic:target{position:fixed;inset:0;z-index:9;width:auto!important;aspect-ratio:auto!important;border:0;border-radius:0;background:#000c;overflow:auto;padding:44px 16px 16px;text-align:center}
.pic:target img{width:auto;height:auto;max-width:100%;max-height:none;margin:auto}.pic:target .cut{display:none}.pic:target .x{display:block;position:fixed;top:10px;right:18px;color:#fff;font-weight:600}
.sn{position:absolute;left:6px;top:6px;z-index:1;width:18px;height:18px;border-radius:50%;background:#1a2130;color:#fff;font:600 11px/18px var(--mono);text-align:center;box-shadow:0 0 0 1.5px #fff}
figcaption{font-size:13.5px;line-height:1.45;margin-top:5px}figcaption .f{display:block;font-size:11.5px;color:var(--mut)}
.cut{position:absolute;left:0;right:0;bottom:0;padding:26px 8px 5px;font-size:12px;color:#fff;background:linear-gradient(transparent,rgba(20,26,38,.85));text-align:center}
.strip.solo figure.narrow{display:flex;gap:16px;width:auto!important;align-items:flex-start}.strip.solo figure.narrow .pic{flex:none}.strip.solo figure.narrow figcaption{margin:0;max-width:46ch;font-size:14.5px}
.doubt{margin-top:4px;font-size:14px;background:var(--warnb);border-radius:6px;padding:5px 10px}.doubt>span{color:var(--warn)}
.rules>li{display:grid;grid-template-columns:44px minmax(0,250px) 84px 1fr;gap:0 8px;padding:5px 0;border-top:1px solid var(--line);font-size:14px;align-items:baseline}
.rules .w{font-size:12.5px;font-weight:600;color:var(--ok)}.rules .w.sk{color:var(--mut)}.rules .w.ask{color:var(--warn)}.rules .ty{font-size:12.5px;color:var(--mut)}
.rules .x4{grid-column:4}.rules .tag{font-size:13px;color:var(--link);margin-right:10px}.rules .tag.w2{color:var(--warn)}.rules .steps,.rules .doubt{margin-left:0}
.chg{margin-top:10px;background:var(--soft);border-radius:8px;padding:10px 14px}.chg p{font-size:14px;margin-top:3px}.chg .none{color:var(--warn)}
ins{text-decoration:none;background:var(--add)}del{text-decoration:none;background:var(--del)}
.rv{display:grid;gap:8px;max-width:80ch;font-size:14px}.rv .doubt{margin:0}.links{font-size:13px;display:flex;flex-wrap:wrap;gap:2px 14px;margin-top:6px}
summary{cursor:pointer;font:13px var(--mono);padding:3px 0;color:var(--link)}details pre{margin-bottom:8px}
@media(max-width:600px){.in{padding:0 14px}.bar{position:static}.bar .in{height:auto;flex-wrap:wrap;white-space:normal;line-height:1.6;padding-top:8px;padding-bottom:8px}.go{margin-left:0}html{scroll-padding-top:8px}
.asks li{grid-template-columns:1fr auto}.asks .k{grid-column:1/-1}.note,.claim,.steps,.doubt,.sub{margin-left:0}article h3{grid-template-columns:34px 1fr}.vd{grid-column:2;justify-self:start}
.rules>li{grid-template-columns:44px 1fr}.rules>li>*{grid-column:2}.rules>li>.w{grid-column:1}.strip.solo figure.narrow{display:block}}
"#;

/// Text files up to this size are kept whole at the end of the page.
const INLINE_TEXT_MAX: u64 = 200 * 1024;
/// Pictures of a directory that are shown; the rest are folded.
const IMAGES_SHOWN: usize = 4;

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

/// Two wordings of a requirement with what differs between them marked: where one got looser shows.
fn marked(was: &str, is: &str) -> (String, String) {
    let (a, b): (Vec<char>, Vec<char>) = (was.chars().collect(), is.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rest = a.len().min(b.len()) - head;
    let tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(rest)
        .take_while(|(x, y)| x == y)
        .count();
    let part = |c: &[char], tag: &str| {
        let s = |c: &[char]| esc(&c.iter().collect::<String>()).replace('\n', "<br>");
        let mid = &c[head..c.len() - tail];
        match mid.is_empty() {
            true => s(c),
            false => format!(
                "{}<{tag}>{}</{tag}>{}",
                s(&c[..head]),
                s(mid),
                s(&c[c.len() - tail..])
            ),
        }
    };
    (part(&a, "del"), part(&b, "ins"))
}

/// A text kept at the end of the page, under the first name it came by.
struct Log {
    name: String,
    text: String,
    /// Other names the same text was recorded under.
    also: Vec<String>,
}

/// One thing under a claim: a step with what shows it, or a piece of evidence by itself.
struct Shown<'a> {
    /// The number of the step; None for evidence that belongs to no step.
    n: Option<usize>,
    text: &'a str,
    rel: Option<String>,
    lines: Option<&'a str>,
}

/// Builds the page and remembers each text it named: the same text is kept once, however many
/// records carry a copy of it.
struct Page<'a> {
    r: &'a Report,
    /// Hash of the text to its number.
    seen: BTreeMap<Vec<u8>, usize>,
    logs: Vec<Log>,
    images: usize,
    /// What each piece of evidence is, read once however often the page names it.
    kinds: BTreeMap<String, Rc<Kind>>,
}

impl Page<'_> {
    fn path(&self, rel: &str) -> std::path::PathBuf {
        self.r.run.dir.join(rel)
    }

    fn blank(&self, rel: &str) -> bool {
        report::is_blank(&self.r.run.dir, rel)
    }

    fn kind(&mut self, rel: &str) -> Rc<Kind> {
        if let Some(known) = self.kinds.get(rel) {
            return known.clone();
        }
        let kind = Rc::new(evidence::kind(&self.r.run.dir, rel));
        self.kinds.insert(rel.to_string(), kind.clone());
        kind
    }

    /// The number of a text kept in the page; None when it is too large or not text.
    fn keep(&mut self, rel: &str, text: &str) -> Option<usize> {
        let size = std::fs::metadata(self.path(rel)).ok()?.len();
        if size > INLINE_TEXT_MAX {
            return None;
        }
        let key = Sha1::digest(text.as_bytes()).to_vec();
        let n = match self.seen.get(&key) {
            Some(n) => *n,
            None => {
                self.logs.push(Log {
                    name: name(rel).to_string(),
                    text: text.to_string(),
                    also: Vec::new(),
                });
                self.seen.insert(key, self.logs.len());
                self.logs.len()
            }
        };
        let log = &mut self.logs[n - 1];
        if log.name != name(rel) && !log.also.iter().any(|a| a == name(rel)) {
            log.also.push(name(rel).to_string());
        }
        Some(n)
    }

    /// Where a link to a piece of evidence leads and what it is called: the text kept at the end
    /// of the page, under the name it is kept by; or the file itself, which does not come along.
    fn target(&mut self, rel: &str, text: Option<&str>) -> (String, String) {
        match text.and_then(|t| self.keep(rel, t)) {
            Some(n) => (format!("#f{n}"), self.logs[n - 1].name.clone()),
            None => (url(rel), name(rel).to_string()),
        }
    }

    /// A link to a piece of evidence, under `label` where it has a name of its own.
    fn link(&mut self, rel: &str, label: Option<&str>) -> String {
        let kind = self.kind(rel);
        let text = match &*kind {
            Kind::Text(t) => Some(t.as_str()),
            _ => None,
        };
        let (to, name) = self.target(rel, text);
        format!(
            "<a class=\"f\" href=\"{to}\">{}</a>",
            esc(label.unwrap_or(&name))
        )
    }

    /// The lines of a text under its step: those pointed at, or its end.
    fn text_block(&mut self, rel: &str, lines: Option<&str>, text: &str) -> String {
        let e = evidence::excerpt(text, lines);
        let (to, name) = self.target(rel, Some(text));
        let link = format!("<a class=\"f\" href=\"{to}\">{}</a>", esc(&name));
        if e.rows.is_empty() {
            return format!(
                "<div class=\"ev none\">{link}<span>里一个字也没有，共 {} 行</span></div>",
                e.total
            );
        }
        let size = std::fs::metadata(self.path(rel)).map_or(0, |m| m.len());
        let at = match e.pointed {
            true => format!("<span class=\"at\">{}</span>", e.label()),
            false => format!(
                "<span class=\"nop\">没指到行，放结尾 {} 行</span>",
                e.rows.len()
            ),
        };
        let mut notes = format!("{at}<span>共 {} 行</span>", e.total);
        if evidence::is_summary(rel) {
            notes += "<span class=\"badge\">整理的，不是原始输出</span>";
        }
        if size > INLINE_TEXT_MAX {
            notes += &format!(
                "<span class=\"miss\">{}，全文没放进网页</span>",
                evidence::size(size)
            );
        }
        let mut rows = String::new();
        let mut prev = None;
        for (n, line) in &e.rows {
            if prev.is_some_and(|p| p + 1 != *n) {
                rows += "<span class=\"l gap\"></span>";
            }
            rows += &format!(
                "<span class=\"l\"><span class=\"ln\">{n}</span>{}</span>",
                esc(line)
            );
            prev = Some(*n);
        }
        if e.more() > 0 {
            rows += &format!(
                "<span class=\"l more\">指到的还有 {} 行，点文件名看</span>",
                e.more()
            );
        }
        format!("<div class=\"ev\">{link}{notes}</div><pre class=\"x\">{rows}</pre>")
    }

    /// What stands under a step whose evidence is no picture.
    fn block(&mut self, rel: &str, lines: Option<&str>, kind: &Kind) -> String {
        match kind {
            Kind::Dir(all) => {
                let mut rows = String::new();
                for f in all.iter().take(LISTED) {
                    let kid = format!("{rel}/{f}");
                    let facts = evidence::facts(&self.path(&kid), &self.kind(&kid));
                    // Under the name it has in this directory, whatever the text is kept by.
                    let link = self.link(&kid, Some(f));
                    rows += &format!("<div>{link}<span>{facts}</span></div>");
                }
                if all.len() > LISTED {
                    rows += &format!("<div>还有 {} 个</div>", all.len() - LISTED);
                }
                format!(
                    "<div class=\"ev\"><span class=\"f\">{}/</span><span class=\"nop\">指到的是目录，没指到文件</span><span>{} 个文件</span></div><div class=\"files\">{rows}</div>",
                    esc(name(rel)),
                    all.len()
                )
            }
            Kind::Blank => format!(
                "<div class=\"ev none\">{}</div>",
                esc(&report::file_note(&self.r.run.dir, rel))
            ),
            Kind::Text(text) => self.text_block(rel, lines, text),
            Kind::Link(what) => {
                let (to, name) = self.target(rel, None);
                format!(
                    "<div class=\"ev\"><a class=\"f\" href=\"{to}\">{}</a><span>{}，没放进网页，点开看</span></div>",
                    esc(&name),
                    esc(what)
                )
            }
            // Pictures stand in a strip; one that got here is shown as one.
            Kind::Picture => String::new(),
        }
    }

    /// Pictures side by side, each with its step number on it and what was seen under it.
    fn strip(&mut self, group: &[&Shown]) -> String {
        let sizes: Vec<Option<(u32, u32)>> = group
            .iter()
            .map(|s| evidence::image_size(&self.path(s.rel.as_deref().unwrap_or_default())))
            .collect();
        let mut figures = String::new();
        for ((s, size), shown) in group.iter().zip(&sizes).zip(evidence::fitted(&sizes)) {
            let rel = s.rel.as_deref().unwrap_or_default();
            self.images += 1;
            let mime = match evidence::ext(rel).as_str() {
                "jpg" => "jpeg".to_string(),
                e => e.to_string(),
            };
            let bytes = std::fs::read(self.path(rel)).unwrap_or_default();
            let src = format!("data:image/{mime};base64,{}", base64(&bytes));
            let (style, class, cut, facts, width) = match (size, shown) {
                (Some((w, h)), Some((sw, sh, long))) => {
                    let cut = match long {
                        true => {
                            format!("<span class=\"cut\">长图，只显示顶部 · 全图 {w}×{h}</span>")
                        }
                        false => String::new(),
                    };
                    (
                        format!(" style=\"width:{sw}px;aspect-ratio:{sw}/{sh}\""),
                        "pic",
                        cut,
                        format!(" · {w}×{h}"),
                        sw,
                    )
                }
                _ => (
                    String::new(),
                    "pic free",
                    String::new(),
                    String::new(),
                    FRAME.0,
                ),
            };
            let badge = match s.n {
                Some(n) => format!("<span class=\"sn\">{n}</span>"),
                None => String::new(),
            };
            let narrow = if width <= FRAME.1 {
                " class=\"narrow\""
            } else {
                ""
            };
            let wide = match size {
                Some(_) => format!(" style=\"width:{}px\"", width.max(150)),
                None => String::new(),
            };
            figures += &format!(
                "<figure{narrow}{wide}>{badge}<div class=\"{class}\" id=\"p{n}\"{style}><a href=\"#p{n}\"><img alt=\"{alt}\" src=\"{src}\"></a>{cut}<a class=\"x\" href=\"#_\">关闭</a></div><figcaption>{said}<span class=\"f\">{alt}{facts}</span></figcaption></figure>",
                n = self.images,
                alt = esc(name(rel)),
                said = lines(s.text),
            );
        }
        let solo = if group.len() == 1 { " solo" } else { "" };
        format!("<li class=\"strip{solo}\">{figures}</li>")
    }

    /// The steps of a claim with what shows each, then the evidence that belongs to no step.
    /// `optional`: nothing is missing when there is none at all.
    fn steps(&mut self, steps: &[Step], loose: &[String], optional: bool) -> String {
        let mut all: Vec<Shown> = steps
            .iter()
            .enumerate()
            .map(|(n, s)| Shown {
                n: Some(n + 1),
                text: &s.text,
                rel: s.evidence.clone(),
                lines: s.lines.as_deref(),
            })
            .collect();
        all.extend(loose.iter().map(|e| Shown {
            n: None,
            text: "",
            rel: Some(e.clone()),
            lines: None,
        }));
        if all.is_empty() {
            return match optional {
                true => String::new(),
                false => "<ol class=\"steps\"><li class=\"bare\"><div class=\"ev none\">没留证据</div></li></ol>".into(),
            };
        }
        let dir = self.r.run.dir.clone();
        let kinds: Vec<Option<Rc<Kind>>> = all
            .iter()
            .map(|s| s.rel.as_deref().map(|rel| self.kind(rel)))
            .collect();
        let picture = |k: &Option<Rc<Kind>>| matches!(k.as_deref(), Some(Kind::Picture));
        let mut o = String::from("<ol class=\"steps\">");
        let mut at = 0;
        while at < all.len() {
            // Pictures in a row stand side by side.
            let end = at + kinds[at..].iter().take_while(|k| picture(k)).count();
            if end > at {
                let group: Vec<&Shown> = all[at..end].iter().collect();
                o += &self.strip(&group);
                at = end;
                continue;
            }
            let s = &all[at];
            let said = match s.text {
                "" => String::new(),
                t => format!("<p>{}</p>", lines(t)),
            };
            let n = match s.n {
                Some(n) => format!(" data-n=\"{n}\""),
                None => " class=\"bare\"".into(),
            };
            let kind = kinds[at].as_deref();
            let folder = matches!(kind, Some(Kind::Dir(_)));
            let under = match (&s.rel, kind) {
                (Some(rel), Some(kind)) => self.block(rel, s.lines, kind),
                _ => "<div class=\"ev none\">没留证据</div>".into(),
            };
            o += &format!("<li{n}>{said}{under}</li>");
            // The pictures of a directory are worth seeing even when nobody pointed at one.
            if let Some(rel) = s.rel.as_deref().filter(|_| folder) {
                let inside: Vec<Shown> = evidence::listing(&self.path(rel))
                    .into_iter()
                    .map(|f| format!("{rel}/{f}"))
                    .filter(|f| evidence::is_picture(&dir, f))
                    .map(|f| Shown {
                        n: None,
                        text: "",
                        rel: Some(f),
                        lines: None,
                    })
                    .collect();
                let (first, rest) = inside.split_at(inside.len().min(IMAGES_SHOWN));
                if !first.is_empty() {
                    o += &self.strip(&first.iter().collect::<Vec<_>>());
                }
                if !rest.is_empty() {
                    o += &format!(
                        "<li class=\"bare\"><details><summary>另外 {} 张图</summary><ol class=\"steps\">{}</ol></details></li>",
                        rest.len(),
                        self.strip(&rest.iter().collect::<Vec<_>>())
                    );
                }
            }
            at += 1;
        }
        o + "</ol>"
    }

    fn doubts(&self, i: &Item) -> String {
        i.doubts
            .iter()
            .map(|d| {
                format!(
                    "<p class=\"doubt\"><span>审视：对不上</span>{}</p>",
                    lines(d)
                )
            })
            .collect()
    }

    fn links(&mut self, rels: &[String]) -> String {
        let mut links: Vec<String> = Vec::new();
        for f in rels {
            let link = self.link(f, None);
            // The same text under another name is the same evidence.
            if !links.contains(&link) {
                links.push(link);
            }
        }
        match links.is_empty() {
            true => String::new(),
            false => format!("<div class=\"links\">{}</div>", links.join("")),
        }
    }

    fn asks(&mut self) -> String {
        let rows = self.r.ask_rows();
        let mut o =
            String::from("<section id=\"ask\"><h2>等你定 <small>定了告诉 agent</small></h2>");
        if rows.is_empty() {
            return o + "<p class=\"empty\">没有等你定的。</p></section>";
        }
        o += "<ol class=\"asks\">";
        for row in rows {
            // What is said in full further down is cut here, so that the decisions stay on one screen.
            let (to, clip) = match &row.at {
                None => (String::new(), ""),
                Some(at) => (
                    format!("<a href=\"#{}\">{}</a>", esc(at), esc(&row.from.link())),
                    " class=\"clip\"",
                ),
            };
            o += &format!(
                "<li><span class=\"k\">{}</span><div><b>{}</b><p{clip}>{}</p></div>{to}</li>",
                row.from.word(),
                esc(&row.what),
                esc(&report::one_line(&row.more))
            );
        }
        o + "</ol></section>"
    }

    fn why(&self) -> String {
        let Some(review) = &self.r.state.review else {
            return String::new();
        };
        if review.because.is_empty() {
            return String::new();
        }
        let all: String = review
            .because
            .iter()
            .map(|b| format!("<li>{}</li>", lines(b)))
            .collect();
        format!(
            "<section id=\"why\"><h2>{}</h2><ul class=\"why\">{all}</ul></section>",
            esc(&report::why_title(&review.verdict))
        )
    }

    fn gaps(&self) -> String {
        let total = self.r.state.gaps.len();
        if total == 0 {
            return String::new();
        }
        let mut o = format!("<section id=\"gaps\"><h2>没验证的 {total} 处</h2>");
        for group in Group::ALL {
            let gaps = self.r.gaps(group);
            if gaps.is_empty() {
                continue;
            }
            let (class, hint) = match group {
                Group::Ask => ("ask", ""),
                Group::Open => ("open", "<small>不能接受的，让 agent 补验</small>"),
                Group::Settled => ("settled", ""),
            };
            o += &format!(
                "<h3 class=\"grp {class}\">{} <span>{}</span>{hint}</h3><ol class=\"rows {class}\">",
                group.title(),
                gaps.len()
            );
            for (n, g) in gaps {
                let (head, body) = head_body(&g.text);
                let body = match body {
                    "" => String::new(),
                    b => format!("<p>{}</p>", lines(b)),
                };
                let second = match group {
                    Group::Settled => (
                        format!("<span class=\"to\">{}</span>", lines(&g.instead)),
                        String::new(),
                    ),
                    _ => (
                        String::new(),
                        format!(
                            "<p class=\"now\"><span>{}</span>{}</p>",
                            group.second(),
                            lines(&g.instead)
                        ),
                    ),
                };
                o += &format!(
                    "<li id=\"g{n}\"><span class=\"no\">{n}</span><div><b>{}</b>{}{body}{}</div></li>",
                    esc(&head),
                    second.0,
                    second.1
                );
            }
            o += "</ol>";
        }
        o + "</section>"
    }

    fn claims(&mut self) -> String {
        let claims = self.r.claims();
        if claims.is_empty() {
            return String::new();
        }
        let mut o = format!(
            "<section id=\"claims\"><h2>说法和证据 {} 项 <small>每一步下面是登记时指到的那几行；点文件名看全文，点图看原图</small></h2>",
            claims.len()
        );
        for i in &claims {
            let last = i.constraint.map(|c| &self.r.state.results[&c.id]);
            let (label, title, body) = match i.constraint {
                Some(c) => {
                    let short = report::shorten(&c.constraint);
                    let whole = c.constraint.trim();
                    let body = if short.ends_with('…') { whole } else { "" };
                    ("约束".to_string(), short, body)
                }
                None => {
                    let (head, body) = head_body(i.text);
                    (i.id.clone(), head, body)
                }
            };
            let thin = self.r.thin(i);
            let tag = match (i.tag(), thin) {
                (Some(t), _) => format!("<span class=\"vd box\">{t}</span>"),
                (None, true) => "<span class=\"vd\">证据不全</span>".into(),
                (None, false) => String::new(),
            };
            let sub = match i.constraint {
                Some(c) => format!("<p class=\"sub\">{} · {}</p>", esc(&c.kind), esc(&c.id)),
                None => String::new(),
            };
            let note = match (last, i.ask) {
                (Some(last), _) if i.asked() => {
                    let word = if last.outcome == Outcome::Look {
                        "建议"
                    } else {
                        "说明"
                    };
                    format!("<p class=\"note\"><b>{word}</b>{}</p>", lines(&last.text))
                }
                (_, Some(ask)) => format!("<p class=\"note\"><b>等你定</b>{}</p>", lines(ask)),
                _ => String::new(),
            };
            let body = match body {
                "" => String::new(),
                b => format!("<p class=\"claim\">{}</p>", lines(b)),
            };
            let optional = i.outcome == Some(Outcome::Error);
            o += &format!(
                "<article id=\"{}\"><h3><span class=\"no\">{}</span><b>{}</b>{tag}</h3>{sub}{note}{body}{}{}</article>",
                esc(&i.anchor()),
                esc(&label),
                esc(&title),
                self.steps(i.steps, i.evidence, optional),
                self.doubts(i)
            );
        }
        o + "</section>"
    }

    /// Every constraint on a line: how it came out, whether it changed, then the changes in full.
    fn rules(&mut self) -> String {
        let r = self.r;
        let rows = r.change_rows();
        let compared = r.changes.base.is_ok();
        let changed = rows.iter().filter(|w| w.change.is_some()).count();
        let base = match &r.changes.base {
            Ok(b) if changed > 0 => format!("相对 {} 改了 {changed} 条", esc(b)),
            Ok(b) => format!("相对 {} 没有改动", esc(b)),
            Err(why) => format!("没法对比（{}），只列 agent 说明", esc(why)),
        };
        let mut o = format!(
            "<section id=\"rules\"><h2>长期约束 {} 条 <small>{base}</small></h2><ol class=\"rules\">",
            r.constraints.len()
        );
        let mut evidence: Vec<String> = Vec::new();
        let in_claims: Vec<String> = r.claims().iter().map(|i| i.id.clone()).collect();
        for c in &r.constraints {
            let last = &r.state.results[&c.id];
            let item = r.item(c);
            let class = match last.outcome {
                Outcome::Pass => "",
                Outcome::Skip => " sk",
                Outcome::Look | Outcome::Error => " ask",
            };
            let shown = in_claims.contains(&c.id);
            let mut tags = String::new();
            if let Some(w) = rows.iter().find(|w| w.id == c.id && compared) {
                tags += &format!("<span class=\"tag\">{}</span>", w.kind());
                if w.notes.is_none() {
                    tags += "<span class=\"tag w2\">没写原因</span>";
                }
            }
            if last.count > 1 {
                tags += &format!("<span class=\"tag\">登记了 {} 次</span>", last.count);
            }
            if shown && last.outcome != Outcome::Skip {
                tags += &format!(
                    "<a class=\"tag\" href=\"#{}\">说法和证据</a>",
                    esc(&item.anchor())
                );
            }
            let mut more = String::new();
            if !tags.is_empty() {
                more += &format!("<div class=\"x4\">{tags}</div>");
            }
            match &c.tests[..] {
                [] => {}
                all => {
                    more += &format!(
                        "<div class=\"x4\"><details><summary>{} 个测试</summary><p class=\"ty\">{}</p></details></div>",
                        all.len(),
                        all.iter().map(|t| esc(t)).collect::<Vec<_>>().join("<br>")
                    )
                }
            }
            if last.outcome == Outcome::Skip {
                more += &format!(
                    "<div class=\"x4\"><p class=\"now\"><span>理由</span>{}</p>{}</div>",
                    lines(&last.text),
                    self.steps(item.steps, item.evidence, true)
                );
            } else if shown {
            } else if last.outcome == Outcome::Error {
                more += &format!(
                    "<div class=\"x4\"><p class=\"now\"><span>说明</span>{}</p></div>",
                    lines(&last.text)
                );
            } else if item.steps.is_empty() {
                // Decided by a machine in one batch: its files are named once for all of them.
                let blank: Vec<String> = item
                    .evidence
                    .iter()
                    .filter(|e| self.blank(e))
                    .map(|e| report::file_note(&r.run.dir, e))
                    .collect();
                match (item.evidence.is_empty(), blank.is_empty()) {
                    (true, _) => more += "<div class=\"x4 miss\">没留证据</div>",
                    (_, false) => {
                        more += &format!("<div class=\"x4 miss\">{}</div>", esc(&blank.join("、")))
                    }
                    _ => {}
                }
                evidence.extend(item.evidence.iter().filter(|e| !self.blank(e)).cloned());
            } else {
                more += &format!(
                    "<div class=\"x4\">{}</div>",
                    self.steps(item.steps, item.evidence, true)
                );
            }
            if !shown {
                let doubts = self.doubts(&item);
                if !doubts.is_empty() {
                    more += &format!("<div class=\"x4\">{doubts}</div>");
                }
            }
            o += &format!(
                "<li><span class=\"w{class}\">{}</span><code>{}</code><span class=\"ty\">{}</span><p>{}</p>{more}</li>",
                last.outcome.word(),
                esc(&c.id),
                esc(&c.kind),
                esc(&report::shorten(&c.constraint))
            );
        }
        let gone = |w: &&report::ChangeRow| matches!(w.change, Some(Change::Removed));
        for w in rows.iter().filter(gone).filter(|_| compared) {
            let none = match w.notes {
                Some(_) => "",
                None => " <span class=\"tag w2\">没写原因</span>",
            };
            o += &format!(
                "<li><span class=\"w sk\">删除</span><code>{}</code><span class=\"ty\"></span><p><span class=\"tag\">已经不在</span>{none}</p></li>",
                esc(w.id)
            );
        }
        o += "</ol>";
        let mut files: Vec<String> = Vec::new();
        for e in &evidence {
            match self.path(e).is_dir() {
                true => files.extend(
                    evidence::listing(&self.path(e))
                        .into_iter()
                        .map(|f| format!("{e}/{f}")),
                ),
                false => files.push(e.clone()),
            }
        }
        files.retain(|f| !self.blank(f));
        let links = self.links(&files);
        if !links.is_empty() {
            o += &format!("<p class=\"sub auto\">机器自动判的那几条，证据在这里：</p>{links}");
        }
        for n in &report::change_notes(r) {
            let was = n.requirement.as_ref().map_or(String::new(), |(was, is)| {
                let (was, is) = marked(was.trim(), is.trim());
                format!(
                    "<p class=\"now\"><span>原</span>{was}</p><p class=\"now\"><span>现</span>{is}</p>"
                )
            });
            let what = n
                .what
                .as_ref()
                .map_or(String::new(), |w| format!("<p>{}</p>", esc(w)));
            let why = match &n.why {
                Some(w) => format!("<p class=\"now\"><span>原因</span>{}</p>", esc(w)),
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
                "<div class=\"chg\"><h3>{} {}</h3>{was}{what}{why}{diffs}</div>",
                esc(&n.kind),
                esc(&n.name)
            );
        }
        o + "</section>"
    }

    fn review(&mut self) -> String {
        let r = self.r;
        let review = r.state.review.as_ref().expect("review checked before");
        let mut proof = String::new();
        for d in &review.doubts {
            let known = r.claims().iter().find(|i| i.id == d.on).map(|i| i.anchor());
            let on = match known {
                Some(at) => format!("<a href=\"#{}\">{}</a>", esc(&at), esc(&d.on)),
                None => esc(&d.on),
            };
            proof += &format!(
                "<p class=\"doubt\"><span>对不上 {on}</span>{}</p>",
                lines(&d.text)
            );
        }
        let shown = self.steps(&[], &review.evidence, true);
        format!(
            "<section id=\"review\"><h2>审视：{} <small>审的 agent 没参与改动</small></h2><div class=\"rv\">{}{proof}</div>{shown}</section>",
            esc(&review.verdict),
            paragraphs(&review.text)
        )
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
        kinds: BTreeMap::new(),
    };
    let class = match review.verdict.as_str() {
        "可信" => " ok",
        "不可信" => " bad",
        _ => "",
    };
    // The sections first: which of them there are decides what the bar links to.
    let asks = page.asks();
    let why = page.why();
    let gaps = page.gaps();
    let claims = page.claims();
    let rules = page.rules();
    let review_html = page.review();
    let mut logs = String::new();
    if !page.logs.is_empty() {
        logs += "<section id=\"logs\"><h2>日志全文 <small>内容相同的只放一遍</small></h2>";
        for (n, log) in page.logs.iter().enumerate() {
            let also = match log.also.is_empty() {
                true => String::new(),
                false => format!("<small>同内容：{}</small>", esc(&log.also.join("、"))),
            };
            // The id is inside: following a link opens the fold.
            logs += &format!(
                "<details><summary>{} <small>{} 行</small>{also}</summary><pre id=\"f{}\">{}</pre></details>",
                esc(&log.name),
                log.text.lines().count(),
                n + 1,
                esc(log.text.trim_end())
            );
        }
        logs += "</section>";
    }
    let jump = |at: &str, text: String, there: bool| match there {
        true => format!("<a href=\"#{at}\">{text}</a>"),
        false => String::new(),
    };
    let asked = r.ask_rows().len();
    let nav = [
        jump("ask", format!("等你定 {asked}"), asked > 0),
        jump(
            "gaps",
            format!("没验证 {}", r.state.gaps.len()),
            !gaps.is_empty(),
        ),
        jump(
            "claims",
            format!("说法 {}", r.claims().len()),
            !claims.is_empty(),
        ),
        jump("rules", format!("约束 {}", r.constraints.len()), true),
        jump("review", "审视".into(), true),
        jump("logs", "日志".into(), !logs.is_empty()),
    ]
    .concat();
    let sum: String = r
        .counts()
        .iter()
        .map(|(to, text)| format!("<a href=\"#{}\">{}</a>", esc(to), esc(text)))
        .collect();
    let code = f.ended.as_ref().map_or(&f.code, |e| &e.code).show();
    let when = f.started.get(..16).unwrap_or(&f.started).replace('T', " ");
    format!(
        "<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{CSS}</style></head><body><nav class=\"bar\" id=\"top\"><div class=\"in\"><span class=\"v{class}\">{}</span><b>{title}</b><span class=\"go\">{nav}</span></div></nav><main class=\"in\"><p class=\"sum\">{sum}</p><p class=\"meta\">{} · 执行 {} · {} · {}</p>{asks}{why}{gaps}{claims}{rules}{review_html}{logs}</main></body></html>\n",
        esc(&review.verdict),
        esc(&r.project),
        esc(&f.id),
        esc(&code),
        esc(&when),
    )
}
