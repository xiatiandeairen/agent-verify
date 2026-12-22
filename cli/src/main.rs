//! av: the ledger of a verification run (.agents/verify/). Argument parsing only.

/// println! that does not panic when the reader goes away (e.g. `| head`).
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

use agent_verify::run::{self, Ask, Outcome};
use agent_verify::xdg::Project;
use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "av",
    version,
    about = "验证执行的台账：发执行编号、列约束、登记 agent 报的结果、缺登记不让结束、出报告。\n不跑检查，不做判断，只查有没有、格式对不对。",
    after_help = "流程：av start → 必跑约束一次跑完、可选约束逐条跑，av record 登记 → av review → av end\n\
                  记录在 $XDG_STATE_HOME/agent-verify/<项目>/runs/<编号>/（默认 ~/.local/state）。\n\
                  退出码：0 成功；2 av end 出了报告、有要你看或跑不了的结果；3 参数、格式或前提不对，什么也没记"
)]
struct Cli {
    /// 含 .agents/verify/ 的目录；默认从当前目录往上找
    #[arg(long, global = true, value_name = "目录")]
    root: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 开始一次执行：读全部约束，发编号 MMDD-NN，按必跑、可选分组列出。
    ///
    /// 第一行：执行 <编号>｜代码 <提交>[ + 未提交改动]｜<N> 条约束
    /// 必跑（static、test）：一行条数，加一次跑完它们的批量命令
    /// 可选（ui-test、e2e、human、spec-review）：逐条列 type 和 command、setup、skip_when、update_when、remove_when
    ///
    /// 退出码：0 开始了；3 约束格式不对（列出全部问题）或前提不对，什么也没建
    #[command(verbatim_doc_comment)]
    Start,
    /// 只读：按 start 的同一套规则读出全部约束，输出 JSON 数组，每条含全部字段（没写的为 null）。
    ///
    /// 退出码：0 输出了；3 约束格式不对（列出全部问题，不输出 JSON）或前提不对
    #[command(verbatim_doc_comment)]
    List {
        /// 输出 JSON（目前唯一的格式）
        #[arg(long, required = true)]
        json: bool,
    },
    /// 登记结果。结果四选一，可一次给多条约束同一个结果：
    ///   av record <编号> <约束>... --pass
    ///   av record <编号> <约束>... --skip "<理由>"
    ///   av record <编号> <约束>... --look --advice "<建议>"
    ///   av record <编号> <约束>... --error "<说明>"      跑不了：检查本身有错或环境不具备，代码没问题
    /// 另外两种登记（不带约束）：
    ///   av record <编号> --temp "<验了什么>"             临时测试，不是约束
    ///   av record <编号> --change <约束> "<说明>"        改了或删了某条约束的说明；约束可以已经不在
    /// 结果和 --temp 可带 --evidence <路径>（文件或目录，可写多次），复制进这次执行的记录。
    /// 同一条约束登记多次，以最后一次为准，报告里列出登记次数。
    ///
    /// 退出码：0 记下了；3 不收，什么也没记（没有这个编号或已结束、结果不是正好一个、理由/建议/说明为空、
    /// --look 没带 --advice、约束不存在、证据路径不存在）
    #[command(verbatim_doc_comment)]
    Record(RecordArgs),
    /// 登记独立审视：结论三选一，另写说明（多次以最后一次为准）。
    ///   av review <编号> <可信|部分可信|不可信> "<说明>" [--evidence <路径>]...
    ///
    /// 退出码：0 记下了；3 不收，什么也没记（没有这个编号或已结束、缺结论或结论不是三者之一、说明为空、证据路径不存在）
    #[command(verbatim_doc_comment)]
    Review {
        /// av start 给的编号
        #[arg(value_name = "编号")]
        id: String,
        /// 可信、部分可信、不可信
        #[arg(value_name = "结论", allow_hyphen_values = true)]
        verdict: Option<String>,
        /// 审视说明
        #[arg(value_name = "说明", allow_hyphen_values = true)]
        text: Option<String>,
        /// 证据文件或目录，可写多次
        #[arg(long, value_name = "路径")]
        evidence: Vec<PathBuf>,
    },
    /// 结束执行、出报告：重读约束，现有的每条约束都要有结果（start 之后删掉的不要求），还要有审视结论。
    /// 报告打到 stdout，并存成 report.txt；--html 另存 report.html（自带图片和日志，可单独打开），最后一行打出它的路径。
    ///
    /// 第一行：<结论>｜要你决定 <N>｜过 <a> 跳过 <b> 跑不了 <c>｜临时测试 <t>｜约束改动 <k>
    ///   N = 要你看 + 跑不了；k = 约束改动下列出的约束数
    /// 之后依次：要你决定（建议或说明）、跳过（理由）、约束改动（每条一行带说明）、审视（<结论>）：<说明>
    ///
    /// 退出码：0 结束了，没有要你看或跑不了的；2 结束了，有要你看或跑不了的；3 没结束（约束格式不对、有约束没登记、没有审视结论、没有这个编号或已结束）
    #[command(verbatim_doc_comment)]
    End {
        /// av start 给的编号
        #[arg(value_name = "编号")]
        id: String,
        /// 另存网页版 report.html
        #[arg(long)]
        html: bool,
    },
}

#[derive(Args)]
struct RecordArgs {
    /// av start 给的编号
    #[arg(value_name = "编号")]
    id: String,
    /// 约束 <领域>/<名字>，可写多条
    #[arg(value_name = "约束")]
    constraints: Vec<String>,
    /// 过
    #[arg(long)]
    pass: bool,
    /// 跳过，带理由
    #[arg(long, value_name = "理由", allow_hyphen_values = true)]
    skip: Option<String>,
    /// 要你看，须同时给 --advice
    #[arg(long)]
    look: bool,
    /// --look 的建议
    #[arg(long, value_name = "建议", allow_hyphen_values = true)]
    advice: Option<String>,
    /// 跑不了，带说明
    #[arg(long, value_name = "说明", allow_hyphen_values = true)]
    error: Option<String>,
    /// 临时测试：验了什么
    #[arg(long, value_name = "验了什么", allow_hyphen_values = true)]
    temp: Option<String>,
    /// 约束改动说明：--change <约束> "<说明>"
    #[arg(long, num_args = 2, value_names = ["约束", "说明"], allow_hyphen_values = true)]
    change: Option<Vec<String>>,
    /// 证据文件或目录，可写多次
    #[arg(long, value_name = "路径")]
    evidence: Vec<PathBuf>,
}

/// Turn the flags into one thing to record, or say why not.
fn ask(a: RecordArgs) -> Result<(String, Ask, Vec<PathBuf>), String> {
    let given = [
        a.pass,
        a.skip.is_some(),
        a.look,
        a.error.is_some(),
        a.temp.is_some(),
        a.change.is_some(),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    if given != 1 {
        return Err(
            "结果要正好一个：--pass、--skip \"<理由>\"、--look --advice \"<建议>\"、--error \"<说明>\"、--temp \"<验了什么>\"、--change <约束> \"<说明>\""
                .into(),
        );
    }
    if a.advice.is_some() && !a.look {
        return Err("--advice 只跟 --look 一起用".into());
    }
    let result = |outcome, text: String| Ask::Result {
        constraints: a.constraints.clone(),
        outcome,
        text,
    };
    let no_constraints = |what: &str| -> Result<(), String> {
        if a.constraints.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{what} 不带约束：多写了 {}",
                a.constraints.join(" ")
            ))
        }
    };
    let ask = if a.pass {
        result(Outcome::Pass, String::new())
    } else if let Some(t) = a.skip.clone() {
        result(Outcome::Skip, t)
    } else if a.look {
        match a.advice.clone() {
            Some(t) => result(Outcome::Look, t),
            None => return Err("--look 要带 --advice \"<建议>\"".into()),
        }
    } else if let Some(t) = a.error.clone() {
        result(Outcome::Error, t)
    } else if let Some(t) = a.temp.clone() {
        no_constraints("--temp")?;
        Ask::Temp(t)
    } else {
        no_constraints("--change")?;
        let mut c = a.change.clone().unwrap_or_default().into_iter();
        Ask::Change {
            constraint: c.next().unwrap_or_default(),
            text: c.next().unwrap_or_default(),
        }
    };
    Ok((a.id, ask, a.evidence))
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

fn refuse(e: String) -> ExitCode {
    eprintln!("{e}");
    ExitCode::from(3)
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => ExitCode::SUCCESS,
                _ => ExitCode::from(3),
            };
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(root) = cli.root.clone().or_else(|| find_root(&cwd)) else {
        return refuse("找不到 .agents/verify/：在项目里运行，或用 --root 指定".into());
    };
    if !root.join(".agents").join("verify").is_dir() {
        return refuse(format!("{} 下没有 .agents/verify/", root.display()));
    }
    let p = match Project::locate(&root) {
        Ok(p) => p,
        Err(e) => return refuse(e),
    };
    let done = |r: Result<String, String>| match r {
        Ok(t) => {
            out!("{}", t.trim_end());
            ExitCode::SUCCESS
        }
        Err(e) => refuse(e),
    };
    match cli.cmd {
        Cmd::Start => done(run::start(&p)),
        Cmd::List { .. } => done(run::list_json(&p)),
        Cmd::Record(a) => match ask(a) {
            Ok((id, ask, ev)) => done(run::record(&p, &id, ask, &ev)),
            Err(e) => refuse(e),
        },
        Cmd::Review {
            id,
            verdict,
            text,
            evidence,
        } => done(run::review(
            &p,
            &id,
            verdict.as_deref(),
            text.as_deref(),
            &evidence,
        )),
        Cmd::End { id, html } => match agent_verify::report::end(&p, &id, html) {
            Ok((rep, html)) => {
                out!("{}", rep.text.trim_end());
                if let Some(h) = html {
                    out!("{h}");
                }
                ExitCode::from(if rep.needs_you { 2 } else { 0 })
            }
            Err(e) => refuse(e),
        },
    }
}
