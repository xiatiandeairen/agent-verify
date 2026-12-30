//! `av projects`: every project that has records here, where it is, its last run and the latest
//! result of each constraint. Read from the records alone, so it works in any directory.

use crate::lang::Lang;
use crate::run::{Outcome, Run, RunFile};
use crate::xdg::{self, Project};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct Shown {
    key: String,
    /// The key without its hash.
    name: String,
    root: Option<String>,
    last: Option<LastRun>,
    results: Vec<Latest>,
    /// One line for each run whose records cannot be read; the results may miss what it held.
    unreadable: Vec<String>,
}

#[derive(Serialize)]
struct LastRun {
    id: String,
    title: Option<String>,
    started: String,
    ended: Option<String>,
    report: Option<String>,
}

#[derive(Serialize)]
struct Latest {
    constraint: String,
    outcome: Outcome,
    at: String,
    run: String,
}

/// When a recorded time was, comparable across time zones.
fn when(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(at).map_or(i64::MIN, |t| t.timestamp_millis())
}

fn dirs(d: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match std::fs::read_dir(d) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("{}：{e}", d.display())),
    };
    let mut all = entries
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{}：{e}", d.display()))?;
    all.retain(|p| p.is_dir());
    all.sort();
    Ok(all)
}

fn file_name(d: &Path) -> String {
    d.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

/// The same place in the main checkout: runs are often made in worktrees that are removed after.
fn in_main_checkout(root: &Path) -> Option<PathBuf> {
    let top = root.ancestors().find(|d| d.join(".git").exists())?;
    if top.join(".git").is_dir() {
        return Some(root.to_path_buf());
    }
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let common = PathBuf::from(xdg::git(top, &args).ok()?.trim());
    let main = common.parent().filter(|_| common.ends_with(".git"))?;
    // Joined piece by piece: an empty rest would leave a slash at the end.
    let mut there = main.to_path_buf();
    there.extend(root.strip_prefix(top).ok()?);
    there.is_dir().then_some(there)
}

/// Where the project is now, from where its runs were made, newest first. When none of them
/// exists, the last one is given as it was: that it is gone is for the reader to say.
fn place(key: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    if let Some(r) = roots.iter().find(|r| r.is_dir()) {
        return Some(in_main_checkout(r).unwrap_or_else(|| r.clone()));
    }
    // A removed worktree kept inside its repository still leads to it.
    let outer = roots.iter().find_map(|r| {
        let top = r.ancestors().find(|d| d.join(".git").exists())?;
        let same = Project::locate(top).is_ok_and(|p| p.key == key);
        same.then(|| in_main_checkout(top)).flatten()
    });
    outer.or_else(|| roots.first().cloned())
}

/// None when nothing ever ran there.
fn read(dir: &Path) -> Option<Shown> {
    let key = file_name(dir);
    let mut unreadable = vec![];
    let mut runs: Vec<Run> = vec![];
    for d in dirs(&dir.join("runs")).unwrap_or_else(|e| {
        unreadable.push(e);
        vec![]
    }) {
        // Claimed by a start that has not written it yet.
        if !d.join("run.json").exists() {
            continue;
        }
        match RunFile::read(&d) {
            Ok(file) => runs.push(Run { dir: d, file }),
            Err(e) => unreadable.push(e),
        }
    }
    if runs.is_empty() && unreadable.is_empty() {
        return None;
    }
    runs.sort_by_key(|r| std::cmp::Reverse(when(&r.file.started)));
    let mut results: BTreeMap<String, Latest> = BTreeMap::new();
    for r in &runs {
        let state = match r.written() {
            Ok(s) => s,
            Err(e) => {
                unreadable.push(e);
                continue;
            }
        };
        for (id, last) in state.results {
            if last.outcome == Outcome::Skip {
                continue;
            }
            results.entry(id.clone()).or_insert(Latest {
                constraint: id,
                outcome: last.outcome,
                at: last.at,
                run: r.file.id.clone(),
            });
        }
    }
    let roots: Vec<PathBuf> = runs.iter().map(|r| PathBuf::from(&r.file.root)).collect();
    let report = |r: &Run| {
        let p = r.dir.join("report.html");
        p.is_file().then(|| p.to_string_lossy().to_string())
    };
    Some(Shown {
        name: key.rsplit_once('-').map_or(&*key, |(n, _)| n).to_string(),
        root: place(&key, &roots).map(|p| p.to_string_lossy().to_string()),
        last: runs.first().map(|r| LastRun {
            id: r.file.id.clone(),
            title: r.file.title.clone(),
            started: r.file.started.clone(),
            ended: r.file.ended.as_ref().map(|e| e.at.clone()),
            report: report(r),
        }),
        results: results.into_values().collect(),
        unreadable,
        key,
    })
}

/// The projects, the one that ran last first.
fn all() -> Result<Vec<Shown>, String> {
    let mut v: Vec<Shown> = dirs(&xdg::state_home())?
        .iter()
        .filter_map(|d| read(d))
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.last.as_ref().map(|l| when(&l.started))));
    Ok(v)
}

pub fn json() -> Result<String, String> {
    serde_json::to_string_pretty(&all()?).map_err(|e| e.to_string())
}

pub fn text() -> Result<String, String> {
    let all = all()?;
    if all.is_empty() {
        return Ok("还没有项目跑过验证".into());
    }
    let mut lines = vec![];
    for p in &all {
        let count = |o: Outcome| p.results.iter().filter(|r| r.outcome == o).count();
        let results: Vec<String> = [Outcome::Pass, Outcome::Look, Outcome::Error]
            .into_iter()
            .filter(|o| count(*o) > 0)
            .map(|o| format!("{} {}", o.word(Lang::Zh), count(o)))
            .collect();
        let mut line = p.name.clone();
        if let Some(l) = &p.last {
            let day = l.started.split('T').next().unwrap_or_default();
            line += &format!("｜最近 {}（{day}）", l.id);
        }
        if !results.is_empty() {
            line += &format!("｜{}", results.join("、"));
        }
        if let Some(r) = &p.root {
            line += &format!("｜{r}");
        }
        lines.push(line);
        lines.extend(p.unreadable.iter().map(|e| format!("  读不了 {e}")));
    }
    Ok(lines.join("\n"))
}
