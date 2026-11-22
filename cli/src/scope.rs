//! Turning scope names into path patterns and file sets.

use crate::model::{Dataset, ScopeSpec};
use globset::{GlobBuilder, GlobMatcher};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::path::Path;
use std::process::Command;

/// Files of the repo, relative to its root, ignored files left out.
pub fn list_files(root: &Path) -> Vec<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let mut v: Vec<String> = o
                .stdout
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).to_string())
                .filter(|s| root.join(s).is_file())
                .collect();
            v.sort();
            v.dedup();
            return v;
        }
    }
    let mut v: Vec<String> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| crate::model::rel(root, e.path()))
        .collect();
    v.sort();
    v
}

pub fn glob(p: &str) -> Result<GlobMatcher, String> {
    GlobBuilder::new(p)
        .literal_separator(true)
        .build()
        .map(|g| g.compile_matcher())
        .map_err(|e| format!("路径写法不对 {p}：{e}"))
}

/// Where a constraint (or a named scope) applies: all files, or files matching
/// any include pattern, minus files matching an exclude pattern.
#[derive(Clone, Debug)]
pub struct Area {
    pub all: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

impl Area {
    pub fn matcher(&self) -> Result<AreaMatcher, String> {
        Ok(AreaMatcher {
            all: self.all,
            include: self.include.iter().map(|p| glob(p)).collect::<Result<_, _>>()?,
            exclude: self.exclude.iter().map(|p| glob(p)).collect::<Result<_, _>>()?,
        })
    }
}

pub struct AreaMatcher {
    all: bool,
    include: Vec<GlobMatcher>,
    exclude: Vec<GlobMatcher>,
}

impl AreaMatcher {
    pub fn matches(&self, path: &str) -> bool {
        (self.all || self.include.iter().any(|g| g.is_match(path)))
            && !self.exclude.iter().any(|g| g.is_match(path))
    }
}

pub struct Resolver<'a> {
    pub ds: &'a Dataset,
    pub files: Vec<String>,
    patterns: HashMap<String, Result<Vec<String>, String>>,
    sets: HashMap<String, BTreeSet<usize>>,
    matchers: HashMap<String, Rc<AreaMatcher>>,
}

impl<'a> Resolver<'a> {
    pub fn new(ds: &'a Dataset) -> Self {
        let files = list_files(&ds.root);
        Resolver { ds, files, patterns: HashMap::new(), sets: HashMap::new(), matchers: HashMap::new() }
    }

    /// Patterns of a named scope, following `includes`. Err on unknown name or a cycle.
    pub fn patterns(&mut self, name: &str) -> Result<Vec<String>, String> {
        if let Some(r) = self.patterns.get(name) {
            return r.clone();
        }
        let r = self.walk(name, &mut Vec::new());
        self.patterns.insert(name.to_string(), r.clone());
        r
    }

    fn walk(&self, name: &str, stack: &mut Vec<String>) -> Result<Vec<String>, String> {
        if stack.iter().any(|s| s == name) {
            stack.push(name.to_string());
            return Err(format!("作用域 includes 成环：{}", stack.join(" → ")));
        }
        let Some((_, def)) = self.ds.scopes.get(name) else {
            return Err(format!("作用域 {name} 没有声明（scopes/{name}.yaml 不存在）"));
        };
        stack.push(name.to_string());
        let mut out = def.paths.clone();
        for inc in &def.includes {
            out.extend(self.walk(inc, stack)?);
        }
        stack.pop();
        Ok(out)
    }

    /// Patterns for one scope term: `Name` or `Name:sub/**`.
    pub fn term(&mut self, term: &str) -> Result<Vec<String>, String> {
        match term.split_once(':') {
            None => self.patterns(term),
            Some((name, sub)) => {
                let sub = sub.trim_start_matches('/');
                Ok(self
                    .patterns(name)?
                    .into_iter()
                    .map(|p| {
                        let base = p.trim_end_matches("**").trim_end_matches('/');
                        format!("{base}/{sub}")
                    })
                    .collect())
            }
        }
    }

    pub fn area(&mut self, spec: Option<&ScopeSpec>) -> Result<Area, String> {
        match spec {
            None => Ok(Area { all: true, include: vec![], exclude: vec![] }),
            Some(ScopeSpec::One(t)) if t == "all" => {
                Ok(Area { all: true, include: vec![], exclude: vec![] })
            }
            Some(ScopeSpec::One(t)) => {
                Ok(Area { all: false, include: self.term(t)?, exclude: vec![] })
            }
            Some(ScopeSpec::Many(ts)) => {
                let mut inc = Vec::new();
                for t in ts {
                    inc.extend(self.term(t)?);
                }
                Ok(Area { all: false, include: inc, exclude: vec![] })
            }
            Some(ScopeSpec::Except { except }) => {
                let mut exc = Vec::new();
                for t in except {
                    exc.extend(self.term(t)?);
                }
                Ok(Area { all: true, include: vec![], exclude: exc })
            }
        }
    }

    /// A compiled matcher for an area, shared between records with the same area.
    pub fn matcher(&mut self, area: &Area) -> Result<Rc<AreaMatcher>, String> {
        let key = format!("{area:?}");
        if let Some(m) = self.matchers.get(&key) {
            return Ok(m.clone());
        }
        let m = Rc::new(area.matcher()?);
        self.matchers.insert(key, m.clone());
        Ok(m)
    }

    /// Indexes into `files` covered by an area.
    pub fn file_set(&mut self, _label: &str, area: &Area) -> Result<BTreeSet<usize>, String> {
        let key = format!("{area:?}");
        if let Some(s) = self.sets.get(&key) {
            return Ok(s.clone());
        }
        let m = self.matcher(area)?;
        let s: BTreeSet<usize> =
            self.files.iter().enumerate().filter(|(_, f)| m.matches(f)).map(|(i, _)| i).collect();
        self.sets.insert(key, s.clone());
        Ok(s)
    }
}

pub fn describe(spec: Option<&ScopeSpec>) -> String {
    match spec {
        None => "不绑定代码位置".into(),
        Some(ScopeSpec::One(t)) if t == "all" => "全部代码".into(),
        Some(ScopeSpec::One(t)) => t.clone(),
        Some(ScopeSpec::Many(ts)) => ts.join(", "),
        Some(ScopeSpec::Except { except }) => format!("除 {} 以外", except.join(", ")),
    }
}
