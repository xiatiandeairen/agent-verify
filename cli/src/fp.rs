//! Fingerprints: what a record says, and what its source file says.

use crate::model::{Body, Dataset, Record, Source};
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn hash(s: &str) -> String {
    let d = Sha256::digest(s.as_bytes());
    d.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// Fingerprint of the meaning of a record: statement for an intent;
/// when, expect and scope for a constraint.
pub fn record_fp(r: &Record) -> String {
    match &r.body {
        Body::Intent(i) => hash(&format!("intent\n{}", i.statement.as_deref().unwrap_or("").trim())),
        Body::Constraint(c) => {
            let scope = match &c.scope {
                None => "all".to_string(),
                Some(s) => serde_json::to_string(s).unwrap_or_default(),
            };
            hash(&format!(
                "constraint\n{}\n{}\n{}",
                c.when.as_deref().unwrap_or("").trim(),
                c.expect.as_deref().unwrap_or("").trim(),
                scope
            ))
        }
    }
}

/// A file reference: `path`, `path:12`, `path:12-20`, each optionally with `#anchor`.
pub struct FileRef {
    pub path: String,
    pub lines: Option<(usize, usize)>,
}

pub fn parse_ref(r: &str) -> FileRef {
    let r = r.split('#').next().unwrap_or(r).trim();
    if let Some((p, l)) = r.rsplit_once(':') {
        let nums: Vec<&str> = l.split('-').collect();
        let parsed: Vec<Option<usize>> = nums.iter().map(|n| n.trim().parse().ok()).collect();
        if !parsed.is_empty() && parsed.len() <= 2 && parsed.iter().all(|n| n.is_some()) {
            let a = parsed[0].unwrap();
            let b = parsed.get(1).map(|x| x.unwrap()).unwrap_or(a);
            return FileRef { path: p.to_string(), lines: Some((a, b)) };
        }
    }
    FileRef { path: r.to_string(), lines: None }
}

/// A reference that looks like a path (has `/` or `.`) rather than an id such as `CASE-X-1`.
pub fn looks_like_path(r: &str) -> bool {
    let p = r.split('#').next().unwrap_or(r);
    p.contains('/') || p.contains('.')
}

pub enum SourceState {
    /// Outside the repo: only a hint for people.
    External,
    /// A repo file and the fingerprint of the referenced text.
    InRepo(String),
    /// Looks like a repo file but is not there.
    Missing(String),
}

/// `Scope:rest` → the scope's directory joined with `rest`, so a reference survives a
/// directory move once the scope file is updated. Other references are returned as is.
pub fn resolve_ref(ds: &Dataset, r: &str) -> String {
    if let Some((name, rest)) = r.split_once(':') {
        if let Some((_, def)) = ds.scopes.get(name) {
            if let Some(first) = def.paths.first() {
                let base = first.trim_end_matches("**").trim_end_matches('/');
                return format!("{base}/{}", rest.trim_start_matches('/'));
            }
        }
    }
    r.to_string()
}

pub fn source_state(ds: &Dataset, s: &Source) -> SourceState {
    let root: &Path = &ds.root;
    let reference = resolve_ref(ds, &s.reference);
    if !looks_like_path(&reference) {
        return SourceState::External;
    }
    let fr = parse_ref(&reference);
    let p = root.join(&fr.path);
    if !p.is_file() {
        // Free text with a dot (a sentence) is not a path either.
        if fr.path.contains(' ') || !fr.path.contains('/') && !fr.path.contains('.') {
            return SourceState::External;
        }
        if fr.path.chars().any(|c| !c.is_ascii()) {
            return SourceState::External;
        }
        return SourceState::Missing(fr.path);
    }
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    let body = match fr.lines {
        None => text,
        Some((a, b)) => text
            .lines()
            .skip(a.saturating_sub(1))
            .take(b.saturating_sub(a) + 1)
            .collect::<Vec<_>>()
            .join("\n"),
    };
    SourceState::InRepo(hash(body.trim()))
}
