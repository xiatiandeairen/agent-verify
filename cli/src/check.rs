//! `av check`: structure of the dataset, nothing about whether code obeys it.

use crate::fp::{self, SourceState};
use crate::model::{Body, Dataset, Record, STATUSES};
use crate::scope::Resolver;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Suspect,
    Unreviewed,
}

impl Level {
    pub fn word(&self) -> &'static str {
        match self {
            Level::Error => "错误",
            Level::Suspect => "可疑",
            Level::Unreviewed => "未审",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub level: Level,
    pub file: String,
    pub msg: String,
}

pub fn run(ds: &Dataset) -> (Vec<Issue>, usize) {
    let mut out = Vec::new();
    let mut push = |level, file: &str, msg: String| out.push(Issue { level, file: file.to_string(), msg });

    for e in &ds.load_errors {
        push(Level::Error, &e.file, e.msg.clone());
    }

    let mut res = Resolver::new(ds);

    // 3. scopes: declared, non-empty, no include cycles.
    let names: Vec<String> = ds.scopes.keys().cloned().collect();
    for name in &names {
        let file = ds.scopes[name].0.clone();
        let def = &ds.scopes[name].1;
        if def.paths.is_empty() && def.includes.is_empty() {
            push(Level::Error, &file, "作用域既没有 paths 也没有 includes".into());
            continue;
        }
        match res.patterns(name) {
            Err(e) => push(Level::Error, &file, e),
            Ok(pats) => {
                let area = crate::scope::Area { all: false, include: pats, exclude: vec![] };
                match res.file_set(&format!("scope:{name}"), &area) {
                    Err(e) => push(Level::Error, &file, e),
                    Ok(s) if s.is_empty() => push(
                        Level::Error,
                        &file,
                        format!("作用域已空：{} 匹配不到任何文件（目录搬了或删了？）", def.paths.join(", ")),
                    ),
                    Ok(_) => {}
                }
            }
        }
    }

    let recs: Vec<&Record> = ds.records.values().collect();
    let mut areas: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();

    for r in &recs {
        // 1. fields and enums.
        match r.status() {
            None => push(Level::Error, &r.file, "缺 status".into()),
            Some(s) if !STATUSES.contains(&s) => {
                push(Level::Error, &r.file, format!("status 取值不对：{s}（应为 {}）", STATUSES.join(" / ")))
            }
            _ => {}
        }
        match &r.body {
            Body::Intent(i) => {
                if i.statement.as_deref().unwrap_or("").trim().is_empty() {
                    push(Level::Error, &r.file, "意图缺 statement".into());
                }
                if i.source.is_none() {
                    push(Level::Error, &r.file, "意图缺 source（出处）".into());
                }
            }
            Body::Constraint(c) => {
                for (k, v) in [("when", &c.when), ("expect", &c.expect), ("why", &c.why)] {
                    if v.as_deref().unwrap_or("").trim().is_empty() {
                        push(Level::Error, &r.file, format!("约束缺 {k}"));
                    }
                }
                // 6. guards.
                let guards = c.guards.as_deref().unwrap_or(&[]);
                if r.status() == Some("active") && guards.is_empty() {
                    push(Level::Error, &r.file, "生效的约束没有守护（guards）".into());
                }
                for g in guards {
                    if !ds.config.stages.contains(&g.stage) {
                        push(Level::Error, &r.file, format!("守护的 stage 取值不对：{}", g.stage));
                    }
                    if !ds.config.means.contains(&g.means) {
                        push(Level::Error, &r.file, format!("守护的 means 取值不对：{}", g.means));
                    }
                    if let Some(rf) = &g.reference {
                        let rf = fp::resolve_ref(ds, rf);
                        if fp::looks_like_path(&rf) {
                            let p = fp::parse_ref(&rf).path;
                            if !ds.root.join(&p).exists() {
                                push(Level::Error, &r.file, format!("守护的 ref 指向的文件不存在：{p}"));
                            }
                        }
                    }
                }
                // 3. the constraint's own scope.
                match res.area(c.scope.as_ref()) {
                    Err(e) => push(Level::Error, &r.file, e),
                    Ok(area) => match res.file_set(&format!("rec:{}", r.id), &area) {
                        Err(e) => push(Level::Error, &r.file, e),
                        Ok(s) => {
                            if s.is_empty() && !r.is_retired() {
                                push(Level::Error, &r.file, "作用域匹配不到任何文件".into());
                            }
                            areas.insert(r.id.clone(), s);
                        }
                    },
                }
            }
        }
        // 2. references exist.
        for p in r.parents() {
            if !ds.records.contains_key(&p.id) {
                push(Level::Error, &r.file, format!("父节点不存在：{}", p.id));
            } else if p.id == r.id {
                push(Level::Error, &r.file, "父节点指向自己".into());
            }
        }
        if let Some(rb) = r.replaced_by() {
            if !ds.records.contains_key(rb) {
                push(Level::Error, &r.file, format!("replaced_by 指向的记录不存在：{rb}"));
            }
        }
    }

    // 2. no cycles in parents.
    for cyc in cycles(ds) {
        let file = ds.records[&cyc[0]].file.clone();
        push(Level::Error, &file, format!("父链成环：{}", cyc.join(" → ")));
    }

    // 4. a refinement stays inside its parent constraint.
    for r in &recs {
        let Body::Constraint(cc) = &r.body else { continue };
        if cc.scope.is_none() {
            continue;
        }
        let Some(child) = areas.get(&r.id) else { continue };
        for p in r.parents() {
            let Some(pr) = ds.records.get(&p.id) else { continue };
            let Body::Constraint(pc) = &pr.body else { continue };
            if pc.scope.is_none() {
                continue;
            }
            let Some(parent) = areas.get(&p.id) else { continue };
            let outside = child.difference(parent).count();
            if outside > 0 {
                let ex = child.difference(parent).next().map(|i| res.files[*i].clone()).unwrap_or_default();
                push(
                    Level::Error,
                    &r.file,
                    format!("作用域不是父约束 {} 的子集：有 {outside} 个文件在父约束范围外，例如 {ex}", p.id),
                );
            }
        }
    }

    // 5 and 7. suspect and unreviewed; retired records are not judged.
    for r in &recs {
        if r.is_retired() {
            continue;
        }
        for p in r.parents() {
            let Some(pr) = ds.records.get(&p.id) else { continue };
            if pr.is_retired() {
                push(Level::Suspect, &r.file, format!("父节点 {} 已废弃", p.id));
                continue;
            }
            match &p.fp {
                None => push(Level::Unreviewed, &r.file, format!("父节点 {} 还没确认过（缺 fp）", p.id)),
                Some(f) if *f != fp::record_fp(pr) => {
                    push(Level::Suspect, &r.file, format!("父节点 {} 改过，要重新确认这条是否还成立", p.id))
                }
                _ => {}
            }
        }
        if let Some(s) = r.source() {
            match fp::source_state(ds, s) {
                SourceState::External => {}
                SourceState::Missing(p) => {
                    push(Level::Suspect, &r.file, format!("出处文件不在了：{p}"))
                }
                SourceState::InRepo(now) => match &s.fp {
                    None => push(Level::Unreviewed, &r.file, format!("出处 {} 还没记指纹", s.reference)),
                    Some(f) if *f != now => {
                        push(Level::Suspect, &r.file, format!("出处 {} 的内容变了", s.reference))
                    }
                    _ => {}
                },
            }
        }
        match r.reviewed() {
            None => push(Level::Unreviewed, &r.file, "还没确认过（缺 reviewed）".into()),
            Some(f) if f != fp::record_fp(r) => {
                push(Level::Unreviewed, &r.file, "确认后又改过，要重新确认".into())
            }
            _ => {}
        }
    }

    out.sort_by(|a, b| (a.level, &a.file).cmp(&(b.level, &b.file)));
    (out, ds.records.len())
}

/// Cycles in the parent graph, each listed once.
fn cycles(ds: &Dataset) -> Vec<Vec<String>> {
    let mut found: Vec<Vec<String>> = Vec::new();
    let mut seen_sets: BTreeSet<BTreeSet<String>> = BTreeSet::new();
    let mut state: BTreeMap<String, u8> = BTreeMap::new();
    fn dfs(
        ds: &Dataset,
        id: &str,
        stack: &mut Vec<String>,
        state: &mut BTreeMap<String, u8>,
        found: &mut Vec<Vec<String>>,
        seen: &mut BTreeSet<BTreeSet<String>>,
    ) {
        state.insert(id.to_string(), 1);
        stack.push(id.to_string());
        if let Some(r) = ds.records.get(id) {
            for p in r.parents() {
                match state.get(&p.id).copied() {
                    Some(1) => {
                        let start = stack.iter().position(|s| *s == p.id).unwrap_or(0);
                        let mut cyc: Vec<String> = stack[start..].to_vec();
                        let set: BTreeSet<String> = cyc.iter().cloned().collect();
                        if seen.insert(set) {
                            cyc.push(p.id.clone());
                            found.push(cyc);
                        }
                    }
                    Some(_) => {}
                    None => {
                        if ds.records.contains_key(&p.id) {
                            dfs(ds, &p.id, stack, state, found, seen)
                        }
                    }
                }
            }
        }
        stack.pop();
        state.insert(id.to_string(), 2);
    }
    let ids: Vec<String> = ds.records.keys().cloned().collect();
    for id in ids {
        if !state.contains_key(&id) {
            dfs(ds, &id, &mut Vec::new(), &mut state, &mut found, &mut seen_sets);
        }
    }
    found
}
