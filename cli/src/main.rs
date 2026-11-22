//! av: keep a project's constraint dataset (.agents/verify/) structurally sound.

/// println! that does not panic when the reader goes away (e.g. `| head`).
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}
pub(crate) use out;

mod check;
mod fp;
mod model;
mod query;
mod scope;

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "av", version, about = "约束数据集（.agents/verify/）的检查、查找与确认")]
struct Cli {
    /// 含 .agents/verify/ 的目录；默认从当前目录往上找
    #[arg(long, global = true)]
    root: Option<PathBuf>,
    /// 输出 JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 结构检查。退出码：0 无问题，1 有错误，2 只有可疑或未审
    Check,
    /// 按路径、作用域名、编号或关键词查约束
    Find {
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
    },
    /// 确认后刷新指纹：父节点、出处和本条
    Review {
        id: String,
        /// 连同全部子孙一起确认
        #[arg(long)]
        tree: bool,
    },
}

fn find_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(d) = cur {
        if d.join(".agents").join("verify").is_dir() {
            return Some(d.to_path_buf());
        }
        cur = d.parent();
    }
    None
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root = match cli.root.clone().or_else(|| find_root(&cwd)) {
        Some(r) => r,
        None => {
            eprintln!("找不到 .agents/verify/：在项目里运行，或用 --root 指定");
            return ExitCode::from(3);
        }
    };
    if !root.join(".agents").join("verify").is_dir() {
        eprintln!("{} 下没有 .agents/verify/", root.display());
        return ExitCode::from(3);
    }
    let ds = model::Dataset::load(&root);
    match cli.cmd {
        Cmd::Check => {
            let (issues, n) = check::run(&ds);
            let count = |l| issues.iter().filter(|i| i.level == l).count();
            let (e, s, u) = (count(check::Level::Error), count(check::Level::Suspect), count(check::Level::Unreviewed));
            if cli.json {
                out!(
                    "{}",
                    serde_json::json!({"records": n, "scopes": ds.scopes.len(), "errors": e, "suspect": s, "unreviewed": u, "issues": issues})
                );
            } else {
                for i in &issues {
                    out!("{}  {}  {}", i.level.word(), i.file, i.msg);
                }
                out!(
                    "{} 条记录、{} 个作用域：错误 {e}，可疑 {s}，未审 {u}",
                    n,
                    ds.scopes.len()
                );
            }
            if e > 0 {
                ExitCode::from(1)
            } else if s + u > 0 {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            }
        }
        Cmd::Find { query } => {
            let q = query.join(" ");
            let r = query::find(&ds, &q, &cwd);
            if cli.json {
                out!("{}", serde_json::to_string(&r).unwrap_or_default());
            } else {
                query::print_find(&r);
            }
            if r.hits.is_empty() {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Cmd::Review { id, tree } => match query::review(&ds, &id, tree) {
            Ok(files) => {
                if cli.json {
                    out!("{}", serde_json::json!({"reviewed": files}));
                } else {
                    out!("已确认 {} 条：", files.len());
                    for f in files {
                        out!("  {f}");
                    }
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        },
    }
}
