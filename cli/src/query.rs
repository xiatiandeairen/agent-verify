//! `av find` and `av review`.

use crate::fp::{self, SourceState};
use crate::model::{write_record, Body, Dataset, Record};
use crate::scope::{describe, Resolver};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

pub fn ancestors(ds: &Dataset, id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut q: VecDeque<String> = VecDeque::from([id.to_string()]);
    while let Some(cur) = q.pop_front() {
        if let Some(r) = ds.records.get(&cur) {
            for p in r.parents() {
                if p.id != id && seen.insert(p.id.clone()) {
                    out.push(p.id.clone());
                    q.push_back(p.id.clone());
                }
            }
        }
    }
    out
}

pub fn descendants(ds: &Dataset, id: &str) -> Vec<String> {
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in ds.records.values() {
        for p in r.parents() {
            children.entry(p.id.as_str()).or_default().push(r.id.as_str());
        }
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut q: VecDeque<&str> = VecDeque::from([id]);
    while let Some(cur) = q.pop_front() {
        for c in children.get(cur).cloned().unwrap_or_default() {
            if c != id && seen.insert(c) {
                out.push(c.to_string());
                q.push_back(c);
            }
        }
    }
    out
}

#[derive(Serialize)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub file: String,
    pub summary: String,
    pub scope: Option<String>,
    pub why: Option<String>,
    pub guards: Vec<String>,
    pub ancestors: Vec<(String, String)>,
}

fn hit(ds: &Dataset, r: &Record) -> Hit {
    let (scope, why, guards) = match &r.body {
        Body::Constraint(c) => (
            Some(describe(c.scope.as_ref())),
            c.why.clone(),
            c.guards
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|g| match &g.reference {
                    Some(rf) => format!("{}·{} ({rf})", g.stage, g.means),
                    None => format!("{}·{}", g.stage, g.means),
                })
                .collect(),
        ),
        Body::Intent(_) => (None, None, vec![]),
    };
    Hit {
        id: r.id.clone(),
        kind: r.kind().into(),
        status: r.status().unwrap_or("?").into(),
        file: r.file.clone(),
        summary: r.summary(),
        scope,
        why,
        guards,
        ancestors: ancestors(ds, &r.id)
            .into_iter()
            .filter_map(|a| ds.records.get(&a).map(|x| (a.clone(), x.summary())))
            .collect(),
    }
}

#[derive(Serialize)]
pub struct FindResult {
    pub query: String,
    pub matched_as: String,
    pub hits: Vec<Hit>,
    pub descendants: Vec<(String, String)>,
}

pub fn find(ds: &Dataset, q: &str, cwd: &Path) -> FindResult {
    // An id.
    if let Some(r) = ds.records.get(q) {
        return FindResult {
            query: q.into(),
            matched_as: "编号".into(),
            hits: vec![hit(ds, r)],
            descendants: descendants(ds, q)
                .into_iter()
                .filter_map(|d| ds.records.get(&d).map(|x| (d.clone(), x.summary())))
                .collect(),
        };
    }
    let mut res = Resolver::new(ds);
    let live = |r: &&Record| !r.is_retired() && matches!(r.body, Body::Constraint(_));

    // A scope name: constraints whose area overlaps it.
    if ds.scopes.contains_key(q) {
        let mut hits = Vec::new();
        if let Ok(pats) = res.patterns(q) {
            let area = crate::scope::Area { all: false, include: pats, exclude: vec![] };
            if let Ok(target) = res.file_set(&format!("scope:{q}"), &area) {
                for r in ds.records.values().filter(live) {
                    let Body::Constraint(c) = &r.body else { continue };
                    if c.scope.is_none() {
                        continue;
                    }
                    if let Ok(a) = res.area(c.scope.as_ref()) {
                        if let Ok(s) = res.file_set(&format!("rec:{}", r.id), &a) {
                            if !s.is_disjoint(&target) {
                                hits.push(hit(ds, r));
                            }
                        }
                    }
                }
            }
        }
        return FindResult { query: q.into(), matched_as: "作用域".into(), hits, descendants: vec![] };
    }

    // A path in the repo (it need not exist yet).
    if let Some(path) = as_repo_path(&ds.root, cwd, q) {
        let dir_prefix = format!("{}/", path.trim_end_matches('/'));
        let is_dir = ds.root.join(&path).is_dir();
        let mut hits = Vec::new();
        for r in ds.records.values().filter(live) {
            let Body::Constraint(c) = &r.body else { continue };
            if c.scope.is_none() {
                continue;
            }
            let Ok(area) = res.area(c.scope.as_ref()) else { continue };
            let Ok(m) = res.matcher(&area) else { continue };
            let hit_here = if is_dir {
                res.files.iter().any(|f| f.starts_with(&dir_prefix) && m.matches(f))
            } else {
                m.matches(&path)
            };
            if hit_here {
                hits.push(hit(ds, r));
            }
        }
        return FindResult { query: q.into(), matched_as: format!("路径 {path}"), hits, descendants: vec![] };
    }

    // Keywords: every word must appear.
    let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).collect();
    let hits = ds
        .records
        .values()
        .filter(|r| !r.is_retired())
        .filter(|r| {
            let text = format!("{} {} {}", r.id, r.summary(), match &r.body {
                Body::Constraint(c) => format!(
                    "{} {}",
                    c.why.clone().unwrap_or_default(),
                    c.guards.as_deref().unwrap_or(&[]).iter().filter_map(|g| g.reference.clone()).collect::<Vec<_>>().join(" ")
                ),
                Body::Intent(i) => i.source.as_ref().map(|s| s.reference.clone()).unwrap_or_default(),
            })
            .to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .map(|r| hit(ds, r))
        .collect();
    FindResult { query: q.into(), matched_as: "关键词".into(), hits, descendants: vec![] }
}

fn as_repo_path(root: &Path, cwd: &Path, q: &str) -> Option<String> {
    let looks = q.contains('/') || cwd.join(q).exists() || root.join(q).exists();
    if !looks {
        return None;
    }
    let root_c = root.canonicalize().ok()?;
    let p = if Path::new(q).is_absolute() { Path::new(q).to_path_buf() } else { cwd.join(q) };
    // Canonicalize what exists, keep the rest as written.
    let abs = match p.canonicalize() {
        Ok(c) => c,
        Err(_) => {
            let parent = p.parent().and_then(|x| x.canonicalize().ok());
            match (parent, p.file_name()) {
                (Some(par), Some(name)) => par.join(name),
                _ => p.clone(),
            }
        }
    };
    if let Ok(r) = abs.strip_prefix(&root_c) {
        return Some(r.to_string_lossy().replace('\\', "/"));
    }
    if !Path::new(q).is_absolute() {
        return Some(q.trim_start_matches("./").to_string());
    }
    None
}

pub fn print_find(r: &FindResult) {
    if r.hits.is_empty() {
        crate::out!("没有找到（按{}查：{}）", r.matched_as, r.query);
        return;
    }
    let (wide, scoped): (Vec<&Hit>, Vec<&Hit>) =
        r.hits.iter().partition(|h| h.scope.as_deref() == Some("全部代码") && r.matched_as.starts_with("路径"));
    crate::out!("按{}查到 {} 条：", r.matched_as, r.hits.len());
    for h in &scoped {
        crate::out!();
        crate::out!("{}  [{} · {}]  {}", h.id, h.kind, h.status, h.file);
        crate::out!("  {}", h.summary);
        if let Some(s) = &h.scope {
            crate::out!("  作用域：{s}");
        }
        if let Some(w) = &h.why {
            crate::out!("  为什么：{w}");
        }
        if !h.guards.is_empty() {
            crate::out!("  守护：{}", h.guards.join("；"));
        }
        for (a, s) in &h.ancestors {
            crate::out!("  ← {a}：{s}");
        }
    }
    if !wide.is_empty() {
        crate::out!();
        crate::out!("另有 {} 条作用于全部代码（各一行；细节用 av find <编号>）：", wide.len());
        for h in &wide {
            crate::out!("  {}：{}", h.id, h.summary);
        }
    }
    if !r.descendants.is_empty() {
        crate::out!();
        crate::out!("子孙 {} 条（这条一改，它们会变可疑）：", r.descendants.len());
        for (d, s) in &r.descendants {
            crate::out!("  → {d}：{s}");
        }
    }
}

/// Refresh fingerprints after a person or the skill confirmed the record still holds.
pub fn review(ds: &Dataset, id: &str, tree: bool) -> Result<Vec<String>, String> {
    if !ds.records.contains_key(id) {
        return Err(format!("没有这条记录：{id}"));
    }
    let mut ids = vec![id.to_string()];
    if tree {
        ids.extend(descendants(ds, id));
    }
    let current: BTreeMap<String, String> =
        ds.records.iter().map(|(k, r)| (k.clone(), fp::record_fp(r))).collect();
    let mut done = Vec::new();
    for i in ids {
        let mut r = ds.records[&i].clone();
        let own = fp::record_fp(&r);
        let src_fp = |s: &crate::model::Source| match fp::source_state(ds, s) {
            SourceState::InRepo(f) => Some(f),
            _ => None,
        };
        match &mut r.body {
            Body::Intent(it) => {
                if let Some(s) = it.source.as_mut() {
                    s.fp = src_fp(s);
                }
                it.reviewed = Some(own);
            }
            Body::Constraint(c) => {
                if let Some(ps) = c.parents.as_mut() {
                    for p in ps.iter_mut() {
                        p.fp = current.get(&p.id).cloned();
                    }
                }
                if let Some(s) = c.source.as_mut() {
                    s.fp = src_fp(s);
                }
                c.reviewed = Some(own);
            }
        }
        write_record(&r).map_err(|e| format!("{}：{e}", r.file))?;
        done.push(r.file.clone());
    }
    Ok(done)
}
