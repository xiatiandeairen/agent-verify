//! The full acceptance report as one HTML file next to the run record, and the
//! comparison of this run's evidence with the evidence the user approved last time.
//! Differences are marked by libraries: `image-compare` (hybrid SSIM/RMS map) for
//! images, `similar` for text. The program marks; it does not conclude.

use crate::accept::{sid, AcceptRun, Existing, Level, Res, Review, Temp, TempRes, Verdict};
use similar::{ChangeTag, TextDiff};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvState {
    /// Byte for byte the approved one.
    Same,
    Differ,
    /// Nothing approved under this name (first time, or a new machine).
    NoRef,
    /// Approved last time, not attached this time.
    Missing,
}

#[derive(Debug, Clone)]
pub struct EvFile {
    pub id: String,
    pub file: String,
    pub state: EvState,
    /// Difference map, relative to the run directory (images of equal size).
    pub diff_image: Option<String>,
    /// image-compare's hybrid similarity, 1.0 = identical.
    pub score: Option<f64>,
    pub note: Option<String>,
}

const IMAGE_EXT: [&str; 3] = ["png", "jpg", "jpeg"];

fn is_image(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

/// Compare every evidence file with the approved one of the same name. The approved
/// files are copied into the run (`approved-ref/`), so the report keeps showing what
/// it was compared with after the reference moves on.
pub fn compare_evidence(run_dir: &Path, approved: &Path, run: &AcceptRun) -> Vec<EvFile> {
    let mut out = Vec::new();
    for (id, files) in &run.evidence {
        let s = sid(id);
        let ref_dir = approved.join(&s);
        let mut refs: Vec<String> = std::fs::read_dir(&ref_dir)
            .map(|r| {
                r.flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        refs.sort();
        for f in &refs {
            if let Ok(b) = std::fs::read(ref_dir.join(f)) {
                let p = run_dir.join("approved-ref").join(&s).join(f);
                let _ = std::fs::create_dir_all(p.parent().unwrap());
                let _ = std::fs::write(p, b);
            }
        }
        for f in files {
            let cur = run_dir.join("evidence").join(&s).join(f);
            let rf = run_dir.join("approved-ref").join(&s).join(f);
            let mut e = EvFile {
                id: id.clone(),
                file: f.clone(),
                state: EvState::NoRef,
                diff_image: None,
                score: None,
                note: None,
            };
            if refs.contains(f) {
                let (a, b) = (
                    std::fs::read(&cur).unwrap_or_default(),
                    std::fs::read(&rf).unwrap_or_default(),
                );
                if a == b {
                    e.state = EvState::Same;
                } else {
                    e.state = EvState::Differ;
                    if is_image(f) {
                        mark_image(run_dir, &s, f, &a, &b, &mut e);
                    }
                }
            }
            out.push(e);
        }
        for f in refs.iter().filter(|f| !files.contains(f)) {
            out.push(EvFile {
                id: id.clone(),
                file: f.clone(),
                state: EvState::Missing,
                diff_image: None,
                score: None,
                note: None,
            });
        }
    }
    out
}

fn mark_image(run_dir: &Path, s: &str, f: &str, now: &[u8], approved: &[u8], e: &mut EvFile) {
    let (a, b) = match (
        image::load_from_memory(now),
        image::load_from_memory(approved),
    ) {
        (Ok(a), Ok(b)) => (a.to_rgb8(), b.to_rgb8()),
        _ => {
            e.note = Some("图片解不开，只按字节比：不同".into());
            return;
        }
    };
    if a.dimensions() != b.dimensions() {
        e.note = Some(format!(
            "尺寸不同：这次 {}×{}，上次认可 {}×{}",
            a.width(),
            a.height(),
            b.width(),
            b.height()
        ));
        return;
    }
    match image_compare::rgb_hybrid_compare(&a, &b) {
        Ok(sim) => {
            let rel = format!("diff/{s}/{f}.diff.png");
            let p = run_dir.join(&rel);
            let _ = std::fs::create_dir_all(p.parent().unwrap());
            if sim
                .image
                .to_color_map()
                .save_with_format(&p, image::ImageFormat::Png)
                .is_ok()
            {
                e.diff_image = Some(rel);
            }
            e.score = Some(sim.score);
        }
        Err(err) => e.note = Some(format!("比不了：{err}")),
    }
}

// ---------- rendering ----------

pub struct Page<'a> {
    pub run: &'a AcceptRun,
    pub verdicts: &'a [Verdict],
    pub prev: Option<&'a AcceptRun>,
    pub base: Option<&'a AcceptRun>,
    /// The baseline's constraint snapshot, for the per-file diffs of 考题改动.
    pub base_snapshot: Option<&'a Path>,
    pub run_dir: &'a Path,
    pub evidence: &'a [EvFile],
    pub summary: &'a str,
}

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

const KEEP_LOG: usize = 20_000;

fn read_log(run_dir: &Path, rel: &str) -> String {
    let mut t = std::fs::read_to_string(run_dir.join(rel)).unwrap_or_default();
    if t.len() > KEEP_LOG {
        let mut cut = KEEP_LOG;
        while !t.is_char_boundary(cut) {
            cut -= 1;
        }
        t.truncate(cut);
        t.push_str("\n…（截断，全文见日志文件）");
    }
    t
}

fn text_diff(old: &str, new: &str) -> String {
    let mut o = String::from("<pre class=\"diff\">");
    for ch in TextDiff::from_lines(old, new).iter_all_changes() {
        let (cls, sign) = match ch.tag() {
            ChangeTag::Delete => ("del", "-"),
            ChangeTag::Insert => ("ins", "+"),
            ChangeTag::Equal => ("eq", " "),
        };
        let line = ch.to_string_lossy();
        o.push_str(&format!(
            "<span class=\"{cls}\">{sign} {}</span>",
            esc(line.trim_end_matches('\n'))
        ));
        o.push('\n');
    }
    o.push_str("</pre>");
    o
}

fn level_class(l: Level) -> &'static str {
    match l {
        Level::NotRun => "notrun",
        Level::Met => "met",
        Level::Look => "look",
        Level::NotMet => "notmet",
    }
}

fn review_word(i: &crate::accept::Item) -> &'static str {
    match &i.review {
        None if crate::accept::COSTLY.contains(&i.verify.as_str()) && !i.selected => {
            "没选，这次不复核"
        }
        None => "—",
        Some(Review::Reused) => "沿用",
        Some(Review::Proved) => "重新证明：通过",
        Some(Review::Failed { .. }) => "重新证明：没通过",
        Some(Review::Invalid { .. }) => "证明跑不了",
        Some(Review::Deferred { .. }) => "推迟：现在的代码不打样例就过不了",
        Some(Review::Unapplied { .. }) => "样例打不上现在的代码",
        Some(Review::Unproven) => "未证明（existing）",
        Some(Review::Human) => "人看，不证明",
    }
}

fn evidence_block(p: &Page, id: &str) -> String {
    let mine: Vec<&EvFile> = p.evidence.iter().filter(|e| e.id == id).collect();
    if mine.is_empty() {
        return String::new();
    }
    let s = sid(id);
    let mut o = format!("<div class=\"evidence\" id=\"ev-{}\">", esc(&s));
    for e in mine {
        let cur = format!("evidence/{s}/{}", e.file);
        let rf = format!("approved-ref/{s}/{}", e.file);
        let state = match e.state {
            EvState::Same => "和上次认可的相同".to_string(),
            EvState::Differ => match e.score {
                Some(x) => format!("和上次认可的不同（相似度 {x:.3}）"),
                None => "和上次认可的不同".to_string(),
            },
            EvState::NoRef => "没有参照：这台机器上没有认可过的证据，从头看一次".to_string(),
            EvState::Missing => "上次认可有、这次没附".to_string(),
        };
        o.push_str(&format!(
            "<h4>{} <span class=\"tag\">{}</span></h4>",
            esc(&e.file),
            esc(&state)
        ));
        if let Some(n) = &e.note {
            o.push_str(&format!("<p class=\"note\">{}</p>", esc(n)));
        }
        let have_cur = e.state != EvState::Missing;
        let have_ref = matches!(e.state, EvState::Same | EvState::Differ | EvState::Missing);
        if is_image(&e.file) {
            o.push_str("<div class=\"side\">");
            if have_cur {
                o.push_str(&format!(
                    "<figure><img src=\"{}\" alt=\"\"><figcaption>这次</figcaption></figure>",
                    url(&cur)
                ));
            }
            if have_ref {
                o.push_str(&format!(
                    "<figure><img src=\"{}\" alt=\"\"><figcaption>上次认可</figcaption></figure>",
                    url(&rf)
                ));
            }
            if let Some(d) = &e.diff_image {
                o.push_str(&format!(
                    "<figure><img src=\"{}\" alt=\"\"><figcaption>差异（黑色相同；红色结构不同，绿、蓝色颜色不同）</figcaption></figure>",
                    url(d)
                ));
            }
            o.push_str("</div>");
        } else {
            let read = |rel: &str| {
                std::fs::read(p.run_dir.join(rel))
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
            };
            match (
                have_cur.then(|| read(&cur)).flatten(),
                have_ref.then(|| read(&rf)).flatten(),
            ) {
                (Some(a), Some(b)) if e.state == EvState::Differ => {
                    o.push_str("<p class=\"note\">逐行对比：- 上次认可，+ 这次</p>");
                    o.push_str(&text_diff(&b, &a));
                }
                (Some(a), _) => o.push_str(&format!("<pre>{}</pre>", esc(&a))),
                (None, Some(b)) => o.push_str(&format!("<pre>{}</pre>", esc(&b))),
                _ => o.push_str(&format!("<p><a href=\"{}\">打开文件</a></p>", url(&cur))),
            }
        }
    }
    o.push_str(&format!(
        "<p class=\"approve\">认可这份证据、作为下次的参照：在终端运行 <code>av accept approve {}</code></p>",
        esc(id)
    ));
    o.push_str("</div>");
    o
}

/// One file of the run as it is: an image, text, or a link. Used for 临时验证 evidence,
/// which has no approved reference to compare with.
fn file_view(run_dir: &Path, rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let mut o = format!("<h4>{}</h4>", esc(name));
    if is_image(name) {
        o.push_str(&format!("<div class=\"side\"><figure><img src=\"{}\" alt=\"\"><figcaption>这次</figcaption></figure></div>", url(rel)));
    } else {
        match std::fs::read(run_dir.join(rel))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            Some(t) => o.push_str(&format!("<pre>{}</pre>", esc(&t))),
            None => o.push_str(&format!("<p><a href=\"{}\">打开文件</a></p>", url(rel))),
        }
    }
    o
}

fn temp_res_class(r: TempRes) -> &'static str {
    match r {
        TempRes::Pass => "met",
        TempRes::Fail => "notmet",
        TempRes::Look => "look",
    }
}

/// A short card in 要你看 or 没达到 that points at the 临时验证 section.
fn temp_card(t: &Temp) -> String {
    format!(
        "<div class=\"card\"><h3>临时验证 {} <span class=\"tag\">{}</span></h3><p>{}</p><p><a href=\"#temp-{}\">详情见「临时验证」</a></p></div>",
        t.n,
        esc(&t.detail),
        esc(&t.what),
        t.n
    )
}

fn temp_block(run_dir: &Path, t: &Temp) -> String {
    let mut o = format!(
        "<div class=\"card\" id=\"temp-{}\"><h3>{}. {} <span class=\"{}\">{}</span></h3>",
        t.n,
        t.n,
        esc(&t.what),
        temp_res_class(t.res),
        esc(&t.detail)
    );
    if let Some(cmd) = &t.command {
        o.push_str(&format!(
            "<p><b>命令</b>：<code>{}</code><br><b>结果</b>：{}（{:.1} 秒）</p>",
            esc(cmd),
            esc(&t.detail),
            t.secs.unwrap_or(0.0)
        ));
        o.push_str(&format!(
            "<h4>输出片段</h4><pre>{}</pre>",
            esc(&t.snippet.join("\n"))
        ));
        if let Some(log) = &t.log {
            let full = read_log(run_dir, log);
            o.push_str(&format!(
                "<details><summary>完整输出</summary><pre>{}</pre></details>",
                esc(if full.trim().is_empty() {
                    "（无输出）"
                } else {
                    &full
                })
            ));
        }
    }
    if let Some(ev) = &t.evidence {
        o.push_str("<p><b>结果</b>：人看。临时验证不登记成约束，没有上次认可的证据可比。</p>");
        o.push_str(&file_view(run_dir, ev));
    }
    o.push_str("</div>");
    o
}

pub const CSS: &str = r#"
:root{--bg:#fff;--fg:#1d1d1f;--muted:#6e6e73;--line:#e5e5ea;--met:#1a7f37;--notmet:#c62828;--look:#b26a00;--notrun:#8e8e93;--ins:#e6ffec;--del:#ffebe9;--card:#f6f6f8}
@media (prefers-color-scheme:dark){:root{--bg:#1c1c1e;--fg:#f2f2f7;--muted:#a1a1a6;--line:#3a3a3c;--met:#3fb950;--notmet:#f85149;--look:#d29922;--notrun:#8e8e93;--ins:#12361f;--del:#3d1518;--card:#242426}}
body{background:var(--bg);color:var(--fg);font:15px/1.55 -apple-system,BlinkMacSystemFont,"PingFang SC",sans-serif;max-width:1100px;margin:0 auto;padding:16px}
h1{font-size:22px;margin:8px 0}h2{font-size:18px;margin:28px 0 8px;border-bottom:1px solid var(--line);padding-bottom:4px}h3{font-size:16px;margin:16px 0 4px}h4{font-size:14px;margin:12px 0 4px}
.concl{font-size:18px;font-weight:600}.meta,.note{color:var(--muted);font-size:13px}
.card{background:var(--card);border-radius:8px;padding:10px 14px;margin:10px 0;overflow-wrap:anywhere}
.met{color:var(--met)}.notmet{color:var(--notmet)}.look{color:var(--look)}.notrun{color:var(--notrun)}
.tag{font-weight:normal;font-size:12px;color:var(--muted)}
table{border-collapse:collapse;width:100%;font-size:13px}td,th{border-bottom:1px solid var(--line);padding:6px;text-align:left;vertical-align:top}
pre{background:var(--card);padding:8px;overflow:auto;font-size:12px;white-space:pre-wrap;word-break:break-all}
.diff .ins{background:var(--ins);display:block}.diff .del{background:var(--del);display:block}.diff .eq{display:block}
.side{display:flex;gap:12px;flex-wrap:wrap}.side figure{margin:0;flex:1 1 240px;min-width:0}.side img{max-width:100%;border:1px solid var(--line)}
figcaption{font-size:12px;color:var(--muted)}code{font-size:13px}.approve{font-size:13px}
.summary{white-space:pre-wrap}
"#;

pub fn render(p: &Page) -> String {
    let run = p.run;
    let item = |id: &str| run.items.iter().find(|i| i.id == id);
    let mut o = String::new();
    o.push_str("<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    o.push_str(&format!(
        "<title>验收 {}</title><style>{CSS}</style></head><body>",
        esc(&run.req)
    ));
    let mut lines = p.summary.lines();
    o.push_str(&format!("<h1>{}</h1>", esc(lines.next().unwrap_or(""))));
    o.push_str(&format!(
        "<p class=\"concl\">{}</p>",
        esc(lines.next().unwrap_or(""))
    ));
    o.push_str(&format!("<p>{}</p>", esc(lines.next().unwrap_or(""))));
    o.push_str(&format!(
        "<p class=\"meta\">开始 {} · 出报告 {} · 运行记录 {}</p>",
        esc(&run.started),
        esc(run.finished.as_deref().unwrap_or("")),
        esc(&p.run_dir.join("run.json").to_string_lossy())
    ));
    // The report sits at <项目>/runs/accept/<工作区>/reqs/<需求>/<轮次>/; the home page at <项目>/.
    o.push_str("<p class=\"meta\"><a href=\"../../../../../../index.html\">← 状态首页</a></p>");
    o.push_str(&format!(
        "<details><summary>一屏摘要</summary><pre class=\"summary\">{}</pre></details>",
        esc(p.summary)
    ));

    // 要你看.
    let look: Vec<&Verdict> = p
        .verdicts
        .iter()
        .filter(|v| v.level == Level::Look)
        .collect();
    let temps_of = |r: TempRes| run.temps.iter().filter(move |t| t.res == r);
    let temp_look = temps_of(TempRes::Look).count();
    o.push_str(&format!(
        "<h2 class=\"look\">要你看（{}）</h2>",
        look.len() + temp_look
    ));
    if look.is_empty() && temp_look == 0 {
        o.push_str("<p>没有。</p>");
    }
    for v in &look {
        let Some(i) = item(&v.id) else { continue };
        o.push_str(&format!("<div class=\"card\"><h3>{}</h3>", esc(&i.id)));
        o.push_str(&format!("<p>{}</p>", esc(&v.reasons.join("；"))));
        if !i.when.is_empty() {
            o.push_str(&format!(
                "<p><b>情形</b>：{}<br><b>预期</b>：{}</p>",
                esc(&i.when),
                esc(&i.expect)
            ));
        }
        for e in &i.invalid {
            o.push_str(&format!("<p class=\"note\">{}</p>", esc(e)));
        }
        if let Some(
            Review::Invalid { lines } | Review::Unapplied { lines } | Review::Deferred { lines },
        ) = &i.review
        {
            o.push_str(&format!(
                "<h4>证明</h4><pre>{}</pre>",
                esc(&lines.join("\n"))
            ));
        }
        if let Some(c) = i.check.as_ref().filter(|c| c.res == Res::Error) {
            o.push_str(&format!(
                "<p>{}</p><pre>{}</pre>",
                esc(&c.detail),
                esc(&read_log(p.run_dir, &c.log))
            ));
        }
        o.push_str(&evidence_block(p, &i.id));
        o.push_str("</div>");
    }
    for t in temps_of(TempRes::Look) {
        o.push_str(&temp_card(t));
    }

    // 没达到.
    let unmet: Vec<&Verdict> = p
        .verdicts
        .iter()
        .filter(|v| v.level == Level::NotMet)
        .collect();
    let temp_fail = temps_of(TempRes::Fail).count();
    if !unmet.is_empty() || temp_fail > 0 {
        o.push_str(&format!(
            "<h2 class=\"notmet\">没达到（{}）</h2>",
            unmet.len() + temp_fail
        ));
        for v in &unmet {
            let Some(i) = item(&v.id) else { continue };
            o.push_str(&format!(
                "<div class=\"card\"><h3>{} <span class=\"tag\">{}</span></h3>",
                esc(&i.id),
                esc(&i.verify)
            ));
            o.push_str(&format!(
                "<p><b>情形</b>：{}<br><b>预期</b>：{}<br><b>为什么有这条</b>：{}</p>",
                esc(&i.when),
                esc(&i.expect),
                esc(&i.why)
            ));
            o.push_str(&format!(
                "<p>{}{}</p>",
                esc(&v.reasons.join("；")),
                if v.by_agent { "（agent 判的）" } else { "" }
            ));
            if let Some(Review::Failed { lines }) = &i.review {
                o.push_str(&format!(
                    "<h4>重新证明</h4><pre>{}</pre>",
                    esc(&lines.join("\n"))
                ));
            }
            if let Some(c) = i.check.as_ref().filter(|c| c.res != Res::Pass) {
                o.push_str(&format!(
                    "<h4>检查输出</h4><pre>{}</pre>",
                    esc(&read_log(p.run_dir, &c.log))
                ));
            }
            o.push_str("</div>");
        }
        for t in temps_of(TempRes::Fail) {
            o.push_str(&temp_card(t));
        }
    }

    // 临时验证.
    o.push_str(&format!("<h2>临时验证（{}）</h2>", run.temps.len()));
    if run.temps.is_empty() {
        o.push_str("<p>无。</p>");
    } else {
        o.push_str("<p class=\"note\">这次交付要验证、但不登记成约束的东西：命令在清空的环境变量下跑，退出码 0 算过，其余算没过；证据归要你看。</p>");
    }
    for t in &run.temps {
        o.push_str(&temp_block(p.run_dir, t));
    }

    // 清单.
    o.push_str(&format!(
        "<h2>清单（{} 条约束，这次需求 {} 条）</h2>",
        run.items.len(),
        run.this_req.len()
    ));
    o.push_str("<table><tr><th>约束</th><th>验证方式</th><th>这次需求</th><th>证明</th><th>检查</th><th>结论</th></tr>");
    for v in p.verdicts {
        let Some(i) = item(&v.id) else { continue };
        let check = match &i.check {
            None => "没跑".to_string(),
            Some(c) => {
                let log = read_log(p.run_dir, &c.log);
                format!(
                    "<details><summary>{}（{:.1} 秒）</summary><pre>{}</pre></details>",
                    esc(&c.detail),
                    c.secs,
                    esc(if log.trim().is_empty() {
                        "（无输出）"
                    } else {
                        &log
                    })
                )
            }
        };
        o.push_str(&format!(
            "<tr><td><b>{}</b><br><span class=\"note\">{} → {}</span></td><td>{}{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"{}\">{}{}</td></tr>",
            esc(&i.id),
            esc(&i.when),
            esc(&i.expect),
            esc(if i.verify.is_empty() { "?" } else { &i.verify }),
            if i.selected { "（选中）" } else { "" },
            if run.this_req.contains(&i.id) { "是" } else { "" },
            review_word(i),
            check,
            level_class(v.level),
            v.level.word(),
            if v.by_agent { "（agent 判的）" } else { "" }
        ));
    }
    o.push_str("</table>");

    // 贵的检查.
    o.push_str("<h2>贵的检查（按需选）</h2>");
    let pool: Vec<&crate::accept::Item> = run
        .items
        .iter()
        .filter(|i| crate::accept::COSTLY.contains(&i.verify.as_str()) || i.verify == "human")
        .collect();
    let picked: Vec<&str> = pool
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.id.as_str())
        .collect();
    let unpicked: Vec<&str> = pool
        .iter()
        .filter(|i| !i.selected)
        .map(|i| i.id.as_str())
        .collect();
    o.push_str(&format!(
        "<p><b>选了</b>（{}）：{}<br><b>为什么</b>：{}<br><b>没选</b>（{}）：{}</p>",
        picked.len(),
        esc(&picked.join("、")),
        esc(run.reason.as_deref().unwrap_or("—")),
        unpicked.len(),
        esc(&unpicked.join("、"))
    ));
    let other_ev: Vec<&String> = run
        .evidence
        .keys()
        .filter(|id| !look.iter().any(|v| &v.id == *id))
        .collect();
    for id in other_ev {
        o.push_str(&format!("<h3>{} 的证据</h3>", esc(id)));
        o.push_str(&evidence_block(p, id));
    }

    // 考题改动.
    let c = &run.changes;
    o.push_str("<h2>考题改动</h2>");
    o.push_str(&format!(
        "<p class=\"meta\">{}</p>",
        match &run.baseline {
            Some(b) => esc(&format!(
                "和上一次出报告的验收比：「{}」第 {} 轮",
                b.req, b.round
            )),
            None => "首次验收，没有上一次可比，全部算新增".to_string(),
        }
    ));
    let list = |name: &str, v: &[String]| {
        if v.is_empty() {
            String::new()
        } else {
            format!(
                "<p><b>{}</b>（{}）：{}</p>",
                name,
                v.len(),
                esc(&v.join("、"))
            )
        }
    };
    o.push_str(&list("约束新增", &c.added));
    o.push_str(&list("约束删了", &c.removed));
    o.push_str(&list("约束文字改了", &c.text));
    o.push_str(&list("gaps 改了", &c.gaps));
    o.push_str(&list("existing 改了", &c.existing));
    o.push_str(&list("样例新增", &c.samples_added));
    o.push_str(&list("样例改了", &c.samples_changed));
    o.push_str(&list("样例删了", &c.samples_removed));
    if !c.approvals.is_empty() {
        o.push_str("<h3>认可过的证据</h3><p class=\"note\">认可由 agent 执行，程序确认不了是用户本人说的\"行\"，所以每次认可都列在这里。</p><ul>");
        for a in &c.approvals {
            o.push_str(&format!(
                "<li><b>{}</b>：{} 认可，「{}」第 {} 轮的证据：{}</li>",
                esc(&a.id),
                esc(&a.at),
                esc(&a.req),
                a.round,
                esc(&a.files.join("、"))
            ));
        }
        o.push_str("</ul>");
    }
    if !run.judgements.is_empty() {
        o.push_str("<h3>agent 判断的项</h3><ul>");
        for (id, j) in &run.judgements {
            let w = match j.existing {
                Existing::Old => "全是原有违规",
                Existing::New => "有新增违规",
            };
            o.push_str(&format!(
                "<li><b>{}</b>：{}。理由：{}（agent 判的）</li>",
                esc(id),
                w,
                esc(&j.note)
            ));
        }
        o.push_str("</ul>");
    }
    if !c.files.is_empty() {
        o.push_str("<h3>逐个文件</h3>");
        for f in &c.files {
            let old = p
                .base_snapshot
                .and_then(|d| std::fs::read_to_string(d.join(f)).ok())
                .unwrap_or_default();
            let new =
                std::fs::read_to_string(p.run_dir.join("snapshot").join(f)).unwrap_or_default();
            o.push_str(&format!(
                "<details><summary>{}</summary>{}</details>",
                esc(f),
                text_diff(&old, &new)
            ));
        }
    }

    // 家底变化.
    o.push_str("<h2>家底变化</h2>");
    let now = &run.counts;
    o.push_str(&match p.base {
        Some(b) => format!(
            "<p>现存违规（带 existing 的约束）{} → {}，已知缺口（gaps）{} → {}</p>",
            b.counts.existing, now.existing, b.counts.gaps, now.gaps
        ),
        None => format!(
            "<p>现存违规（带 existing 的约束）{}，已知缺口（gaps）{}；没有上一份报告可比</p>",
            now.existing, now.gaps
        ),
    });
    if let Some(prev) = p.prev {
        o.push_str(&format!(
            "<p class=\"meta\">上一轮：「{}」第 {} 轮</p>",
            esc(&prev.req),
            prev.round
        ));
    }
    o.push_str("</body></html>\n");
    o
}
