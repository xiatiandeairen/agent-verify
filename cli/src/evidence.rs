//! What stands under a step: the lines that were pointed at, a picture and its size, the files of
//! a directory. The report shows it and `av record` echoes it, both from here, so the agent sees at
//! once what the reader will get. Shown as recorded; whether it proves the step is not judged here.

use crate::run::Step;
use std::path::Path;

/// Lines shown under one step. A screen in a terminal browser holds about twice as many.
pub const SHOWN_LINES: usize = 12;
/// Lines shown from the end of a text nobody pointed into: the result is at the bottom of a log.
pub const TAIL_LINES: usize = 3;
/// Characters of one line that are shown: about two lines of the page.
pub const LINE_MAX: usize = 180;
/// The box a picture is fitted into, in CSS pixels; it is never enlarged.
pub const FRAME: (u32, u32) = (800, 380);
/// A picture taller than this times its width is a long page: only its top is shown.
const LONG: (u32, u32) = (23, 10);
const LONG_WIDTH: u32 = 420;
/// Files of a directory that are listed.
pub const LISTED: usize = 12;

const IMAGE_EXT: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
/// Text a browser renders: a link says more than its source.
const PAGE_EXT: [&str; 2] = ["html", "htm"];

pub fn ext(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_image(rel: &str) -> bool {
    IMAGE_EXT.contains(&ext(rel).as_str())
}

pub fn is_page(rel: &str) -> bool {
    PAGE_EXT.contains(&ext(rel).as_str())
}

/// Written by the agent rather than printed by a command.
pub fn is_summary(rel: &str) -> bool {
    ext(rel) == "md"
}

/// Without the control sequences a terminal leaves in a log: colours and cursor moves (`ESC [ … m`),
/// window titles (`ESC ] … BEL`), character sets (`ESC ( B`). Only whole sequences on one line go;
/// anything else stays as it is, so that the lines keep their numbers.
pub fn plain(text: &str) -> String {
    let mut o = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\u{1b}') {
        o.push_str(&rest[..at]);
        let seq = &rest[at..];
        let body = &seq[1..];
        let len = match body.chars().next() {
            Some('[') => {
                let tail = &body[1..];
                let args = tail
                    .find(|c: char| !(' '..='?').contains(&c))
                    .unwrap_or(tail.len());
                let end = tail[args..].chars().next();
                end.filter(|c| ('@'..='~').contains(c))
                    .map(|c| 2 + args + c.len_utf8())
            }
            Some(']') => {
                let line = body.split('\n').next().unwrap_or_default();
                let bel = line.find('\u{7}').map(|n| 1 + n + 1);
                bel.or_else(|| line.find("\u{1b}\\").map(|n| 1 + n + 2))
            }
            Some('(' | ')') => body[1..].chars().next().map(|c| 2 + c.len_utf8()),
            _ => None,
        };
        match len {
            Some(n) => rest = &seq[n..],
            None => {
                o.push('\u{1b}');
                rest = body;
            }
        }
    }
    o + rest
}

/// The text of a file, or None when it is not text. A stray byte does not make a log binary.
pub fn text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok().filter(|b| !b.contains(&0))?;
    Some(plain(&String::from_utf8_lossy(&bytes)))
}

/// `5-6,40` as inclusive ranges; None when it is not written that way.
pub fn ranges(spec: &str) -> Option<Vec<(usize, usize)>> {
    let one = |part: &str| -> Option<(usize, usize)> {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        (digits(a) && digits(b)).then(|| Some((a.parse().ok()?, b.parse().ok()?)))?
    };
    let all: Option<Vec<_>> = spec.split(',').map(one).collect();
    all.filter(|v| !v.is_empty())
}

/// An evidence argument as a path and the lines pointed at: `a.log:5-6`. A path that exists as it
/// is written is taken whole; else what follows the last colon is the lines, well written or not,
/// unless it reads like the rest of a file name.
pub fn pointed(arg: &str) -> (String, Option<String>) {
    if Path::new(arg).exists() {
        return (arg.to_string(), None);
    }
    match arg.rsplit_once(':') {
        Some((path, lines))
            if !path.is_empty() && !lines.contains(['.', '/']) && Path::new(path).exists() =>
        {
            (path.to_string(), Some(lines.to_string()))
        }
        _ => (arg.to_string(), None),
    }
}

/// Why these lines cannot be pointed at in this file, if they cannot.
pub fn check_lines(path: &Path, spec: &str) -> Result<(), String> {
    let shown = path.display();
    let Some(ranges) = ranges(spec) else {
        return Err(format!(
            "行号 {spec} 看不懂：写成 {shown}:5-6，几段用逗号隔开 {shown}:5-6,40"
        ));
    };
    if path.is_dir() {
        return Err(format!("{shown} 是目录，不能指行：指到里面的文件"));
    }
    if is_image(&path.to_string_lossy()) {
        return Err(format!("{shown} 是图片，不能指行：去掉 :{spec}"));
    }
    if is_page(&path.to_string_lossy()) {
        return Err(format!(
            "{shown} 是网页，报告只给链接，不能指行：去掉 :{spec}"
        ));
    }
    let Some(text) = text(path) else {
        return Err(format!("{shown} 不是文本，不能指行：去掉 :{spec}"));
    };
    let total = text.lines().count();
    for (a, b) in ranges {
        if a == 0 || a > b || b > total {
            let part = if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            };
            return Err(format!(
                "{shown} 共 {total} 行，指不到 {part}：行号从 1 开始，起不大于止"
            ));
        }
    }
    Ok(())
}

/// The lines of a text that stand under a step.
pub struct Excerpt {
    /// Lines of the whole text.
    pub total: usize,
    /// Every line that is meant, by number from 1.
    pub picked: Vec<usize>,
    /// The first of them with their text, long lines cut.
    pub rows: Vec<(usize, String)>,
    /// False when nobody pointed: the rows are then the end of the text.
    pub pointed: bool,
}

impl Excerpt {
    /// How many of the lines that are meant do not fit.
    pub fn more(&self) -> usize {
        self.picked.len() - self.rows.len()
    }

    /// `第 5–6、40 行`.
    pub fn label(&self) -> String {
        let mut runs: Vec<String> = Vec::new();
        let mut at = 0;
        while at < self.picked.len() {
            let mut end = at;
            while end + 1 < self.picked.len() && self.picked[end + 1] == self.picked[end] + 1 {
                end += 1;
            }
            runs.push(match end == at {
                true => self.picked[at].to_string(),
                false => format!("{}–{}", self.picked[at], self.picked[end]),
            });
            at = end + 1;
        }
        format!("第 {} 行", runs.join("、"))
    }
}

pub fn cut(line: &str) -> String {
    match line.char_indices().nth(LINE_MAX) {
        Some((at, _)) => format!(
            "{} …（这行共 {} 个字符）",
            &line[..at],
            line.chars().count()
        ),
        None => line.to_string(),
    }
}

/// The lines `spec` points at, in the order of the text; without it the last lines that say
/// something. Numbers the text does not have are left out: the record was checked when it was made.
pub fn excerpt(text: &str, spec: Option<&str>) -> Excerpt {
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let wanted = spec.and_then(ranges);
    let picked: Vec<usize> = match &wanted {
        Some(ranges) => {
            let mut all: Vec<usize> = ranges
                .iter()
                .flat_map(|(a, b)| *a..=(*b).min(total))
                .filter(|n| *n >= 1)
                .collect();
            all.sort_unstable();
            all.dedup();
            all
        }
        None => {
            let said = (1..=total)
                .rev()
                .filter(|n| !lines[n - 1].trim().is_empty());
            let mut tail: Vec<usize> = said.take(TAIL_LINES).collect();
            tail.reverse();
            tail
        }
    };
    let rows = picked
        .iter()
        .take(SHOWN_LINES)
        .map(|n| (*n, cut(lines[n - 1])))
        .collect();
    Excerpt {
        total,
        picked,
        rows,
        pointed: wanted.is_some(),
    }
}

/// Width and height of a PNG, GIF or JPEG, read from its header.
pub fn image_size(path: &Path) -> Option<(u32, u32)> {
    let b = std::fs::read(path).ok()?;
    let be = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
    };
    let be16 = |at: usize| -> Option<u32> {
        Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
    };
    let le16 = |at: usize| -> Option<u32> {
        Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
    };
    let size = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        (be(16)?, be(20)?)
    } else if b.starts_with(b"GIF8") {
        (le16(6)?, le16(8)?)
    } else if b.starts_with(&[0xff, 0xd8]) {
        // Segments until a start of frame: marker, length, then precision, height, width.
        let mut at = 2;
        loop {
            if *b.get(at)? != 0xff {
                return None;
            }
            let marker = *b.get(at + 1)?;
            let frame = (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker);
            if frame {
                break (be16(at + 7)?, be16(at + 5)?);
            }
            at += 2 + be16(at + 2)? as usize;
        }
    } else {
        return None;
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// Whether only the top of a picture is shown: it is a long page, too tall for the frame even at
/// the width a long page gets.
fn long(w: u32, h: u32) -> bool {
    let tall = h as u64 * LONG.1 as u64 > w as u64 * LONG.0 as u64;
    let width = w.min(LONG_WIDTH) as u64;
    tall && h as u64 * width > FRAME.1 as u64 * w as u64
}

/// By how much a picture that is shown whole is scaled to fit the frame; never up.
fn scale(w: u32, h: u32) -> f64 {
    (FRAME.0 as f64 / w as f64)
        .min(FRAME.1 as f64 / h as f64)
        .min(1.0)
}

/// How large pictures that stand side by side are shown, and of which only the top is. Pictures
/// of one width are scaled alike, by the tallest of them, so that what is in them stays one size.
pub fn fitted(sizes: &[Option<(u32, u32)>]) -> Vec<Option<(u32, u32, bool)>> {
    let mut by_width: std::collections::BTreeMap<u32, f64> = std::collections::BTreeMap::new();
    for (w, h) in sizes.iter().flatten().filter(|(w, h)| !long(*w, *h)) {
        let at = by_width.entry(*w).or_insert(1.0);
        *at = at.min(scale(*w, *h));
    }
    let one = |(w, h): (u32, u32)| match long(w, h) {
        true => (w.min(LONG_WIDTH), FRAME.1, true),
        false => {
            let k = by_width[&w];
            let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
            (side(w), side(h), false)
        }
    };
    sizes.iter().map(|s| s.map(one)).collect()
}

/// `1.2 MB`, `34 KB`, `120 字节`.
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} 字节"),
    }
}

/// The files under a directory, sorted, relative to it.
pub fn listing(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let mut kids: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        kids.sort_by_key(|e| e.file_name());
        for k in kids {
            let name = format!("{prefix}{}", k.file_name().to_string_lossy());
            if k.path().is_dir() {
                walk(&k.path(), &format!("{name}/"), out);
            } else {
                out.push(name);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out
}

/// One listed file: that it is empty, its lines when it is text, and its size.
pub fn facts(path: &Path, kind: &Kind) -> String {
    let bytes = size(std::fs::metadata(path).map_or(0, |m| m.len()));
    match kind {
        Kind::Blank => "是空的".into(),
        Kind::Text(text) => format!("{} 行 · {bytes}", text.lines().count()),
        _ => bytes,
    }
}

/// A piece of evidence by the name the reader knows it by.
pub fn name(rel: &str) -> &str {
    rel.strip_prefix("evidence/").unwrap_or(rel)
}

/// Images up to this size are embedded in the page, so that it stands alone.
pub const EMBED_IMAGE_MAX: u64 = 5 * 1024 * 1024;

/// Whether it is shown as a picture that comes along with the page.
pub fn is_picture(run: &Path, rel: &str) -> bool {
    let fits = std::fs::metadata(run.join(rel)).is_ok_and(|m| m.len() <= EMBED_IMAGE_MAX);
    is_image(rel) && fits && !crate::report::is_blank(run, rel)
}

/// What a piece of evidence is, by how the report can show it. The report and the echo of
/// `av record` both go by this, so that they say the same.
pub enum Kind {
    /// A directory: its files, relative to it.
    Dir(Vec<String>),
    /// Nothing in it, or gone.
    Blank,
    /// A picture that comes along with the page.
    Picture,
    /// Only a link, and why: a page, a picture too large to embed, something that is no text.
    Link(String),
    Text(String),
}

pub fn kind(run: &Path, rel: &str) -> Kind {
    let path = run.join(rel);
    if path.is_dir() {
        return Kind::Dir(listing(&path));
    }
    if crate::report::is_blank(run, rel) {
        return Kind::Blank;
    }
    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
    if is_picture(run, rel) {
        return Kind::Picture;
    }
    if is_image(rel) {
        return Kind::Link(format!("图片 {}，太大", size(bytes)));
    }
    if is_page(rel) {
        return Kind::Link("网页".into());
    }
    match text(&path) {
        Some(t) => Kind::Text(t),
        None => Kind::Link(format!("不是文本，{}", size(bytes))),
    }
}

/// What the report will show under each step, for the agent to read right after recording them.
pub fn previews(run: &Path, steps: &[Step]) -> Vec<String> {
    let kinds: Vec<Option<Kind>> = steps
        .iter()
        .map(|s| s.evidence.as_deref().map(|rel| kind(run, rel)))
        .collect();
    let picture = |n: usize| matches!(kinds.get(n), Some(Some(Kind::Picture)));
    let mut out = Vec::new();
    let mut at = 0;
    while at < steps.len() {
        // Pictures in a row stand side by side and are sized together.
        let end = (at..steps.len())
            .find(|n| !picture(*n))
            .unwrap_or(steps.len());
        if end > at {
            let rels: Vec<&str> = steps[at..end]
                .iter()
                .map(|s| s.evidence.as_deref().unwrap_or_default())
                .collect();
            let sizes: Vec<_> = rels.iter().map(|r| image_size(&run.join(r))).collect();
            for ((rel, size), shown) in rels.iter().zip(&sizes).zip(fitted(&sizes)) {
                let name = name(rel);
                out.push(match (size, shown) {
                    (Some((w, h)), Some((sw, sh, long))) => {
                        let long = if long { "，长图只露顶部" } else { "" };
                        let pct = (sw as f64 / *w as f64 * 100.0).round();
                        format!("    {name} 原图 {w}×{h}，报告里显示 {sw}×{sh}（{pct}%{long}）")
                    }
                    _ => format!(
                        "    {name} 图片，读不出尺寸：报告里放进 {}×{} 的框",
                        FRAME.0, FRAME.1
                    ),
                });
            }
            at = end;
            continue;
        }
        let step = &steps[at];
        let name = name(step.evidence.as_deref().unwrap_or_default());
        out.push(match &kinds[at] {
            None => "    没留证据".into(),
            Some(Kind::Dir(files)) => format!(
                "    {name}/ 是目录（{} 个文件）：报告只列文件名，看不到内容；指到里面的文件",
                files.len()
            ),
            Some(Kind::Blank) => format!("    {name} 是空的"),
            Some(Kind::Link(what)) => format!("    {name} {what}：报告只给链接"),
            Some(Kind::Picture) => unreachable!("pictures are sized above"),
            Some(Kind::Text(text)) => {
                let e = excerpt(text, step.lines.as_deref());
                let head = match (e.rows.is_empty(), e.pointed) {
                    (true, _) => format!("{name} 里一个字也没有，共 {} 行", e.total),
                    (_, true) => format!("{name} {}，共 {} 行", e.label(), e.total),
                    (_, false) => format!(
                        "{name} 没指到行，放结尾 {} 行，共 {} 行（指行写成 路径:5-6）",
                        e.rows.len(),
                        e.total
                    ),
                };
                let mut o = format!("    {head}");
                for (n, line) in &e.rows {
                    o += &format!("\n    {n:>5} {line}");
                }
                if e.more() > 0 {
                    o += &format!("\n          指到的还有 {} 行，报告里不显示", e.more());
                }
                o
            }
        });
        at += 1;
    }
    out
}
