//! The report as one static HTML page next to the run record: what was recorded, as it was
//! recorded, in one column so that it reads in a narrow window. Pictures and texts are linked from
//! the `evidence/` directory beside it, which keeps the page small enough for the agent to work on:
//! what to put first, how to sort what nobody verified and which lines prove a step are judgments it
//! makes on the page afterwards. No JavaScript.

use crate::evidence::{self, name, Kind, FRAME, LISTED};
use crate::report::{self, head_body, Change, Item, Report};
use crate::run::{Outcome, Step};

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
article h3{display:flex;gap:0 10px;align-items:baseline}article h3 .no{flex:none;width:38px}article h3 b{flex:1;min-width:0}
.vd{font-size:12.5px;font-weight:600;color:var(--warn);white-space:nowrap}.vd.box{background:var(--warnb);border-radius:5px;padding:0 7px}
.note,.claim,.steps,.doubt,.sub{margin-left:48px}.sub{font-size:12.5px;color:var(--mut)}.sub.auto{margin:6px 0 0}.note{color:var(--fg)}.note b{margin-right:8px;color:var(--warn);font-size:12.5px}
.steps{margin-top:6px}.steps>li{position:relative;padding:2px 0 6px 22px}.steps>li.strip,.steps>li.bare{padding-left:0}
.steps>li[data-n]::before{content:attr(data-n);position:absolute;left:0;top:5px;width:16px;height:16px;border-radius:50%;background:var(--soft);color:var(--mut);font:600 11px/16px var(--mono);text-align:center}
.steps p{font-size:14.5px}.ev{font-size:12.5px;color:var(--mut);display:flex;flex-wrap:wrap;gap:0 10px;align-items:baseline}.ev.none,.miss{color:var(--warn)}
.badge{font-weight:600;color:var(--warn);background:var(--warnb);border-radius:5px;padding:0 7px}
pre{font:12.5px/1.55 var(--mono);background:var(--soft);border-left:2px solid var(--line);padding:4px 10px;margin-top:2px;white-space:pre-wrap;color:var(--mut)}
pre.x{padding-left:0;color:var(--fg);white-space:normal}pre.x .l{display:block;white-space:pre-wrap;padding-left:4.4em;text-indent:-4.4em}
pre.x .ln{display:inline-block;width:3.4em;text-indent:0;text-align:right;margin-right:1em;opacity:.55}
pre.x .gap{height:0;border-top:1px dashed var(--line);margin:3px 0 3px 4.4em;padding:0}
.files{font:12.5px/1.6 var(--mono);background:var(--soft);border-left:2px solid var(--line);padding:4px 10px;margin-top:2px}.files div{display:flex;gap:12px}.files span{margin-left:auto;color:var(--mut);white-space:nowrap}
.strip{display:flex;flex-wrap:wrap;gap:12px 14px;align-items:flex-start}figure{position:relative;max-width:100%}
.pic{display:block;border:1px solid var(--line);border-radius:6px;overflow:hidden;background:var(--soft);max-width:100%;position:relative}
.pic img{display:block;width:100%;height:100%;object-fit:cover;object-position:top}.pic.free img{width:auto;height:auto;max-width:100%;max-height:380px}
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
.asks li{grid-template-columns:1fr auto}.asks .k{grid-column:1/-1}.note,.claim,.steps,.doubt,.sub{margin-left:0}article h3{flex-wrap:wrap}article h3 .no{width:34px}article h3 b{flex-basis:calc(100% - 44px)}article h3 .vd{margin-left:44px}article h3 .vd+.vd{margin-left:0}
.rules>li{grid-template-columns:44px 1fr}.rules>li>*{grid-column:2}.rules>li>.w{grid-column:1}.strip.solo figure.narrow{display:block}}
"#;

/// Pictures of a directory that are shown; the rest are folded.
const IMAGES_SHOWN: usize = 4;

/// How the agent that works on the page writes what `av` leaves to it. The page is the record as
/// it was made; what to put first and which lines prove a step is a judgment, made afterwards.
const GUIDE: &str = r##"<!--
这份网页由 av end 照登记的原样生成，交付前由 agent 处理：做到什么效果见 skill，这里只给写法。
直接改这个文件。原样另存了一份在同目录的 report.recorded.html：那一份不改，改坏了从它拷回来重来，核对时拿它对照。
登记过的条目一项不少、原话不改，「没留证据」不去掉；标题是 av end --title 定的，这里也不改。原文里的 < > & 写成 &lt; &gt; &amp;。
要指到网页里的某一项，链接写它的 id（照正文里的写）：临时测试 #T3，没验证的 #g2，约束是它那一项的 id。

要用户定的事，放进「等你定」那一节（id 是 ask；里面没有 asks 列表就新建，「没有要你看或跑不了的约束」那句删掉）：
  <ol class="asks"><li><span class="k">来源</span><div><b>要定什么</b><p>背景，一句话</p></div><a href="#T3">T3</a></li></ol>

为什么是这个结论，紧接在「等你定」那一节后面加一节，一条一个理由；结论没有保留、说不出理由的不加：
  <section id="why"><h2>为什么是部分可信</h2><ul class="why"><li>一条理由</li></ul></section>

没验证的按用户要做什么分开：在「没验证的」那一节（id 是 gaps）里每组一个小标题加一个列表，原有的每个 <li> 原样挪进去，没有的组不写：
  <h3 class="grp ask">等你定 <span>1</span></h3><ol class="rows">…</ol>
  <h3 class="grp open">现在没有检查守着 <span>6</span></h3><ol class="rows">…</ol>
  <h3 class="grp settled">已有着落 <span>3</span></h3><ol class="rows settled">…</ol>
  已有着落的，在它的标题 <b>…</b> 后面加 <span class="to">着落在哪</span>

一步下面摘证据的原文，放在那一步写着文件名的那一行（class 是 ev）后面，摘自这一步挂的那个文件；
行号照文件里的写，一行一个 span，不挨着的行之间放一个 gap：
  <pre class="x">
    <span class="l"><span class="ln">5</span>原文一行</span>
    <span class="l gap"></span>
    <span class="l"><span class="ln">9</span>原文一行</span>
  </pre>

一项要用户定，在它标题（h3）的末尾加：<span class="vd box">等你定</span>
处理完，把正文第二行末尾 id 是 state 的那一处改成：已由 agent 整理
-->
"##;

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

/// One thing under a claim: a step with what shows it, or a piece of evidence by itself.
struct Shown<'a> {
    /// The number of the step; None for evidence that belongs to no step.
    n: Option<usize>,
    text: &'a str,
    rel: Option<String>,
}

/// Builds the page. Pictures and texts stay where they were recorded, next to the page, and are
/// linked from it: the page is small enough to be read and worked on.
struct Page<'a> {
    r: &'a Report,
}

impl Page<'_> {
    fn path(&self, rel: &str) -> std::path::PathBuf {
        self.r.run.dir.join(rel)
    }

    fn blank(&self, rel: &str) -> bool {
        report::is_blank(&self.r.run.dir, rel)
    }

    /// A link to a piece of evidence, under `label` where it has a name of its own.
    fn link(&self, rel: &str, label: Option<&str>) -> String {
        format!(
            "<a class=\"f\" href=\"{}\">{}</a>",
            url(rel),
            esc(label.unwrap_or(name(rel)))
        )
    }

    /// What stands under a step whose evidence is no picture: what it is and where to open it.
    fn block(&self, rel: &str, kind: &Kind) -> String {
        match kind {
            Kind::Dir(all) => {
                let mut rows = String::new();
                for f in all.iter().take(LISTED) {
                    let kid = format!("{rel}/{f}");
                    let facts =
                        evidence::facts(&self.path(&kid), &evidence::kind(&self.r.run.dir, &kid));
                    rows += &format!(
                        "<div>{}<span>{facts}</span></div>",
                        self.link(&kid, Some(f))
                    );
                }
                if all.len() > LISTED {
                    rows += &format!("<div>还有 {} 个</div>", all.len() - LISTED);
                }
                format!(
                    "<div class=\"ev\"><span class=\"f\">{}/</span><span>目录，{} 个文件</span></div><div class=\"files\">{rows}</div>",
                    esc(name(rel)),
                    all.len()
                )
            }
            Kind::Blank => format!(
                "<div class=\"ev none\">{}</div>",
                esc(&report::file_note(&self.r.run.dir, rel))
            ),
            Kind::Text(lines) => {
                let summary = match evidence::is_summary(rel) {
                    true => "<span class=\"badge\">整理的，不是原始输出</span>",
                    false => "",
                };
                format!(
                    "<div class=\"ev\">{}<span>共 {lines} 行</span>{summary}</div>",
                    self.link(rel, None)
                )
            }
            Kind::Link(what) => format!(
                "<div class=\"ev\">{}<span>{}，点开看</span></div>",
                self.link(rel, None),
                esc(what)
            ),
            // Pictures stand in a strip.
            Kind::Picture => String::new(),
        }
    }

    /// Pictures side by side, each with its step number on it and what was seen under it.
    fn strip(&self, group: &[&Shown]) -> String {
        let mut figures = String::new();
        for s in group {
            let rel = s.rel.as_deref().unwrap_or_default();
            let size = evidence::image_size(&self.path(rel));
            let (style, class, cut, facts, width) = match size {
                Some((w, h)) => {
                    let (sw, sh, long) = evidence::shown(w, h);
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
                None => (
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
                "<figure{narrow}{wide}>{badge}<a class=\"{class}\" href=\"{src}\"{style}><img alt=\"{alt}\" src=\"{src}\">{cut}</a><figcaption>{said}<span class=\"f\">{alt}{facts}</span></figcaption></figure>",
                src = url(rel),
                alt = esc(name(rel)),
                said = lines(s.text),
            );
        }
        let solo = if group.len() == 1 { " solo" } else { "" };
        format!("<li class=\"strip{solo}\">{figures}</li>")
    }

    /// The steps of a claim with what shows each, then the evidence that belongs to no step.
    /// `optional`: nothing is missing when there is none at all.
    fn steps(&self, steps: &[Step], loose: &[String], optional: bool) -> String {
        let mut all: Vec<Shown> = steps
            .iter()
            .enumerate()
            .map(|(n, s)| Shown {
                n: Some(n + 1),
                text: &s.text,
                rel: s.evidence.clone(),
            })
            .collect();
        all.extend(loose.iter().map(|e| Shown {
            n: None,
            text: "",
            rel: Some(e.clone()),
        }));
        if all.is_empty() {
            return match optional {
                true => String::new(),
                false => "<ol class=\"steps\"><li class=\"bare\"><div class=\"ev none\">没留证据</div></li></ol>".into(),
            };
        }
        let dir = &self.r.run.dir;
        let kinds: Vec<Option<Kind>> = all
            .iter()
            .map(|s| s.rel.as_deref().map(|rel| evidence::kind(dir, rel)))
            .collect();
        let picture = |k: &Option<Kind>| matches!(k, Some(Kind::Picture));
        let mut o = String::from("<ol class=\"steps\">");
        let mut at = 0;
        while at < all.len() {
            // Pictures in a row stand side by side.
            let end = at + kinds[at..].iter().take_while(|k| picture(k)).count();
            if end > at {
                o += &self.strip(&all[at..end].iter().collect::<Vec<_>>());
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
            let under = match (&s.rel, &kinds[at]) {
                (Some(rel), Some(kind)) => self.block(rel, kind),
                _ => "<div class=\"ev none\">没留证据</div>".into(),
            };
            o += &format!("<li{n}>{said}{under}</li>");
            // The pictures of a directory are worth seeing even when nobody pointed at one.
            if let (Some(rel), Some(Kind::Dir(files))) = (&s.rel, &kinds[at]) {
                let inside: Vec<Shown> = files
                    .iter()
                    .map(|f| format!("{rel}/{f}"))
                    .filter(|f| evidence::is_picture(dir, f))
                    .map(|f| Shown {
                        n: None,
                        text: "",
                        rel: Some(f),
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

    fn links(&self, rels: &[String]) -> String {
        let links: Vec<String> = rels.iter().map(|f| self.link(f, None)).collect();
        match links.is_empty() {
            true => String::new(),
            false => format!("<div class=\"links\">{}</div>", links.join("")),
        }
    }

    /// The constraints the user has to look at. What else is theirs to decide the agent adds.
    fn asks(&self) -> String {
        let rows = self.r.ask_rows();
        let mut o =
            String::from("<section id=\"ask\"><h2>等你定 <small>定了告诉 agent</small></h2>");
        if rows.is_empty() {
            return o + "<p class=\"empty\">没有要你看或跑不了的约束。</p></section>";
        }
        o += "<ol class=\"asks\">";
        for row in rows {
            // What is said in full further down is cut here, so that the decisions stay on one screen.
            let (to, clip) = match &row.at {
                None => (String::new(), ""),
                Some(at) => (
                    format!("<a href=\"#{}\">看依据</a>", esc(at)),
                    " class=\"clip\"",
                ),
            };
            o += &format!(
                "<li><span class=\"k\">{}</span><div><b>{}</b><p{clip}>{}</p></div>{to}</li>",
                row.word,
                esc(&row.what),
                esc(&report::one_line(&row.more))
            );
        }
        o + "</ol></section>"
    }

    /// What nobody verified, in the order recorded.
    fn gaps(&self) -> String {
        let gaps = &self.r.state.gaps;
        if gaps.is_empty() {
            return String::new();
        }
        let mut o = format!(
            "<section id=\"gaps\"><h2>没验证的 {} 处</h2><ol class=\"rows\">",
            gaps.len()
        );
        for (n, (what, instead)) in gaps.iter().enumerate() {
            let (head, body) = head_body(what);
            let body = match body {
                "" => String::new(),
                b => format!("<p>{}</p>", lines(b)),
            };
            o += &format!(
                "<li id=\"g{}\"><span class=\"no\">{}</span><div><b>{}</b>{body}<p class=\"now\"><span>现在靠</span>{}</p></div></li>",
                n + 1,
                n + 1,
                esc(head),
                lines(instead)
            );
        }
        o + "</ol></section>"
    }

    fn claims(&self) -> String {
        let claims = self.r.claims();
        if claims.is_empty() {
            return String::new();
        }
        let mut o = format!(
            "<section id=\"claims\"><h2>说法和证据 {} 项 <small>点文件名看全文，点图看原图</small></h2>",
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
                    (i.id.clone(), head.to_string(), body)
                }
            };
            let tag = match (i.tag(), self.r.thin(i)) {
                (Some(t), _) => format!("<span class=\"vd box\">{t}</span>"),
                (None, true) => "<span class=\"vd\">证据不全</span>".into(),
                (None, false) => String::new(),
            };
            let sub = match i.constraint {
                Some(c) => format!("<p class=\"sub\">{} · {}</p>", esc(&c.kind), esc(&c.id)),
                None => String::new(),
            };
            let note = match (last, i.tag()) {
                (Some(last), Some(_)) => {
                    let word = match last.outcome {
                        Outcome::Look => "建议",
                        _ => "说明",
                    };
                    format!("<p class=\"note\"><b>{word}</b>{}</p>", lines(&last.text))
                }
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
    fn rules(&self) -> String {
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

    fn review(&self) -> String {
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
    let page = Page { r };
    let class = match review.verdict.as_str() {
        "可信" => " ok",
        "不可信" => " bad",
        _ => "",
    };
    let gaps = page.gaps();
    let claims = page.claims();
    let jump = |at: &str, text: String, there: bool| match there {
        true => format!("<a href=\"#{at}\">{text}</a>"),
        false => String::new(),
    };
    let nav = [
        // No count: what the agent adds to it would not be in one.
        jump("ask", "等你定".into(), true),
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
    ]
    .concat();
    let sum: String = r
        .counts()
        .iter()
        .filter(|(to, _)| to != "ask")
        .map(|(to, text)| format!("<a href=\"#{}\">{}</a>", esc(to), esc(text)))
        .collect();
    let code = f.ended.as_ref().map_or(&f.code, |e| &e.code).show();
    let when = f.started.get(..16).unwrap_or(&f.started).replace('T', " ");
    let page = format!(
        "<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{CSS}</style></head><body><nav class=\"bar\" id=\"top\"><div class=\"in\"><span class=\"v{class}\">{}</span><b>{title}</b><span class=\"go\">{nav}</span></div></nav><main class=\"in\"><p class=\"sum\">{sum}</p><p class=\"meta\">{} · 执行 {} · {} · {} · <span id=\"state\">登记的原样，未整理</span></p>{}{gaps}{claims}{}{}</main></body></html>\n",
        esc(&review.verdict),
        esc(&r.project),
        esc(&f.id),
        esc(&code),
        esc(&when),
        page.asks(),
        page.rules(),
        page.review(),
    );
    format!("<!doctype html>\n{GUIDE}{}", spread(&page))
}

/// One entry a line, so that the page can be read in parts and edited by line. None of these
/// closes inside a `<pre>`, where a line break would show.
fn spread(page: &str) -> String {
    const ENDS: [&str; 11] = [
        "</style>",
        "</nav>",
        "</section>",
        "</article>",
        "</h2>",
        "</h3>",
        "</ol>",
        "</ul>",
        "</li>",
        "</figure>",
        "</tr>",
    ];
    let mut out = page.to_string();
    for end in ENDS {
        out = out.replace(end, &format!("{end}\n"));
    }
    out
}
