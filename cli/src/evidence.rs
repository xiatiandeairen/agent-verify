//! What a piece of evidence is, by how the page can show it: a picture and how large it stands, the
//! files of a directory, a text by its length, anything else as a link. Shown as recorded; which
//! lines of a text prove a step is for the agent to say when it works on the page.

use crate::lang::{say, Lang};
use std::path::Path;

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

/// Written by the agent rather than printed by a command.
pub fn is_summary(rel: &str) -> bool {
    ext(rel) == "md"
}

/// A piece of evidence by the name the reader knows it by.
pub fn name(rel: &str) -> &str {
    rel.strip_prefix("evidence/").unwrap_or(rel)
}

/// Whether it is shown as a picture.
pub fn is_picture(run: &Path, rel: &str) -> bool {
    is_image(rel) && !crate::report::is_blank(run, rel)
}

/// What a piece of evidence is, by how the page can show it.
pub enum Kind {
    /// A directory: its files, relative to it.
    Dir(Vec<String>),
    /// Nothing in it, or gone.
    Blank,
    Picture,
    /// A text and how many lines it has.
    Text(usize),
    /// Only a link, and what it is: a page, something that is no text.
    Link(String),
}

pub fn kind(run: &Path, rel: &str, lang: Lang) -> Kind {
    let path = run.join(rel);
    if path.is_dir() {
        return Kind::Dir(listing(&path));
    }
    if crate::report::is_blank(run, rel) {
        return Kind::Blank;
    }
    if is_image(rel) {
        return Kind::Picture;
    }
    if PAGE_EXT.contains(&ext(rel).as_str()) {
        return Kind::Link(lang.pick("网页", "web page").into());
    }
    let bytes = std::fs::read(&path).unwrap_or_default();
    match bytes.contains(&0) {
        true => Kind::Link(say!(
            lang,
            "不是文本，{}",
            "not text, {}",
            size(bytes.len() as u64, lang)
        )),
        false => Kind::Text(String::from_utf8_lossy(&bytes).lines().count()),
    }
}

/// Width and height of a PNG, read from its header.
pub fn image_size(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut head = [0u8; 24];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if !head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let be = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let size = (be(16), be(20));
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// How large a picture stands in the page, and whether only its top does: a long page, too tall
/// for the frame even at the width a long page gets.
pub fn shown(w: u32, h: u32) -> (u32, u32, bool) {
    let tall = h as u64 * LONG.1 as u64 > w as u64 * LONG.0 as u64;
    let width = w.min(LONG_WIDTH);
    if tall && h as u64 * width as u64 > FRAME.1 as u64 * w as u64 {
        return (width, FRAME.1, true);
    }
    let k = (FRAME.0 as f64 / w as f64)
        .min(FRAME.1 as f64 / h as f64)
        .min(1.0);
    let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
    (side(w), side(h), false)
}

/// `1.2 MB`, `34 KB`, `120 字节`.
pub fn size(bytes: u64, lang: Lang) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => say!(lang, "{b} 字节", "{b} bytes"),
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
pub fn facts(path: &Path, kind: &Kind, lang: Lang) -> String {
    let bytes = size(std::fs::metadata(path).map_or(0, |m| m.len()), lang);
    match kind {
        Kind::Blank => lang.pick("是空的", "empty").into(),
        Kind::Text(lines) => say!(lang, "{lines} 行 · {bytes}", "lines: {lines} · {bytes}"),
        _ => bytes,
    }
}
