//! Records on disk: intents, constraints, scopes, config.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const STATUSES: [&str; 4] = ["proposed", "active", "deprecating", "retired"];

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Parent {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub stage: String,
    pub means: String,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ScopeSpec {
    One(String),
    Many(Vec<String>),
    Except { except: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parents: Option<Vec<Parent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guards: Option<Vec<Guard>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Body {
    Intent(Intent),
    Constraint(Constraint),
}

#[derive(Debug, Clone)]
pub struct Record {
    pub id: String,
    /// Path relative to the repo root, for messages.
    pub file: String,
    pub abs: PathBuf,
    pub body: Body,
}

impl Record {
    pub fn status(&self) -> Option<&str> {
        match &self.body {
            Body::Intent(i) => i.status.as_deref(),
            Body::Constraint(c) => c.status.as_deref(),
        }
    }
    pub fn is_retired(&self) -> bool {
        self.status() == Some("retired")
    }
    pub fn parents(&self) -> &[Parent] {
        match &self.body {
            Body::Constraint(c) => c.parents.as_deref().unwrap_or(&[]),
            Body::Intent(_) => &[],
        }
    }
    pub fn source(&self) -> Option<&Source> {
        match &self.body {
            Body::Intent(i) => i.source.as_ref(),
            Body::Constraint(c) => c.source.as_ref(),
        }
    }
    pub fn replaced_by(&self) -> Option<&str> {
        match &self.body {
            Body::Intent(i) => i.replaced_by.as_deref(),
            Body::Constraint(c) => c.replaced_by.as_deref(),
        }
    }
    pub fn reviewed(&self) -> Option<&str> {
        match &self.body {
            Body::Intent(i) => i.reviewed.as_deref(),
            Body::Constraint(c) => c.reviewed.as_deref(),
        }
    }
    pub fn kind(&self) -> &'static str {
        match &self.body {
            Body::Intent(_) => "intent",
            Body::Constraint(_) => "constraint",
        }
    }
    /// One line that says what the record is.
    pub fn summary(&self) -> String {
        match &self.body {
            Body::Intent(i) => i.statement.clone().unwrap_or_default(),
            Body::Constraint(c) => format!(
                "{} → {}",
                c.when.clone().unwrap_or_default(),
                c.expect.clone().unwrap_or_default()
            ),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScopeDef {
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub includes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_stages")]
    pub stages: Vec<String>,
    #[serde(default = "default_means")]
    pub means: Vec<String>,
}

fn default_stages() -> Vec<String> {
    ["edit", "commit", "accept", "periodic", "release"].map(String::from).to_vec()
}
fn default_means() -> Vec<String> {
    ["build", "lint", "unit", "integration", "e2e", "llm", "manual"].map(String::from).to_vec()
}

impl Default for Config {
    fn default() -> Self {
        Config { stages: default_stages(), means: default_means() }
    }
}

/// A problem found while loading; reported by `check`.
#[derive(Debug, Clone)]
pub struct LoadError {
    pub file: String,
    pub msg: String,
}

pub struct Dataset {
    pub root: PathBuf,
    pub config: Config,
    pub records: BTreeMap<String, Record>,
    pub scopes: BTreeMap<String, (String, ScopeDef)>,
    pub load_errors: Vec<LoadError>,
}

pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn yaml_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yaml") | Some("yml")))
        .collect();
    out.sort();
    out
}

fn id_of(base: &Path, p: &Path) -> String {
    let r = p.strip_prefix(base).unwrap_or(p);
    let s = r.to_string_lossy().replace('\\', "/");
    s.trim_end_matches(".yaml").trim_end_matches(".yml").to_string()
}

impl Dataset {
    pub fn load(root: &Path) -> Dataset {
        let dir = root.join(".agents").join("verify");
        let mut load_errors = Vec::new();
        let config = {
            let p = dir.join("config.yaml");
            if p.exists() {
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| {
                    serde_yaml::from_str::<Config>(&t).map_err(|e| e.to_string())
                }) {
                    Ok(c) => c,
                    Err(e) => {
                        load_errors.push(LoadError { file: rel(root, &p), msg: format!("读不了：{e}") });
                        Config::default()
                    }
                }
            } else {
                Config::default()
            }
        };
        let mut records: BTreeMap<String, Record> = BTreeMap::new();
        for (sub, is_intent) in [("intents", true), ("constraints", false)] {
            let base = dir.join(sub);
            for p in yaml_files(&base) {
                let file = rel(root, &p);
                let id = id_of(&base, &p);
                let text = match std::fs::read_to_string(&p) {
                    Ok(t) => t,
                    Err(e) => {
                        load_errors.push(LoadError { file, msg: format!("读不了：{e}") });
                        continue;
                    }
                };
                let body = if is_intent {
                    serde_yaml::from_str::<Intent>(&text).map(Body::Intent)
                } else {
                    serde_yaml::from_str::<Constraint>(&text).map(Body::Constraint)
                };
                match body {
                    Ok(body) => {
                        if let Some(prev) = records.get(&id) {
                            load_errors.push(LoadError {
                                file: file.clone(),
                                msg: format!("编号 {id} 与 {} 重名", prev.file),
                            });
                            continue;
                        }
                        records.insert(id.clone(), Record { id, file, abs: p.clone(), body });
                    }
                    Err(e) => load_errors.push(LoadError { file, msg: format!("格式不对：{e}") }),
                }
            }
        }
        let mut scopes = BTreeMap::new();
        let sbase = dir.join("scopes");
        for p in yaml_files(&sbase) {
            let file = rel(root, &p);
            let name = id_of(&sbase, &p);
            match std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_yaml::from_str::<ScopeDef>(&t).map_err(|e| e.to_string()))
            {
                Ok(d) => {
                    scopes.insert(name, (file, d));
                }
                Err(e) => load_errors.push(LoadError { file, msg: format!("格式不对：{e}") }),
            }
        }
        Dataset { root: root.to_path_buf(), config, records, scopes, load_errors }
    }
}

pub fn write_record(rec: &Record) -> Result<(), String> {
    let text = match &rec.body {
        Body::Intent(i) => serde_yaml::to_string(i),
        Body::Constraint(c) => serde_yaml::to_string(c),
    }
    .map_err(|e| e.to_string())?;
    std::fs::write(&rec.abs, text).map_err(|e| e.to_string())
}
