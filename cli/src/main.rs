//! av: prove that each constraint's check works, run the checks at delivery and report,
//! and show where every constraint stands (.agents/verify/).

/// println! that does not panic when the reader goes away (e.g. `| head`).
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "av",
    version,
    about = "用样例证明约束的检查有效，交付时跑检查出验收报告（.agents/verify/）"
)]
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
    /// 在项目副本上逐个打样例、跑检查、和期望比，整套连跑 3 次；全部符合就按指纹记下证明。
    /// 退出码：0 证明完成，1 没通过（基线不是过、样例不符、不稳定），2 未证明（existing 或 human），
    /// 3 格式或前提不对、没跑
    Prove {
        /// 约束名 <领域>/<名字>，即 .agents/verify/constraints/<领域>/<名字>.yaml
        constraint: String,
    },
    /// 验收：start 复核证明、跑检查；attach 附证据或提交 existing 判断；temp 记临时验证；
    /// finish 算结论、出报告；approve 把这次的证据存成下次的参照
    Accept {
        #[command(subcommand)]
        cmd: AcceptCmd,
    },
    /// 一屏状态（stdout），并重新生成浏览器首页（路径打到 stderr）；给了约束就只看这一条。
    /// 退出码：0 没有作废或未证明的；1 有证明作废、未证明或格式不对的；3 没有这条约束或前提不对
    Status {
        /// 约束名 <领域>/<名字>
        constraint: Option<String>,
    },
}

#[derive(Subcommand)]
enum AcceptCmd {
    /// 开始一轮验收：复核证明，全跑 lint/test/script，全过后跑选中的 ui-test/e2e，列出要取证的 human。
    /// 退出码：0 全过、可以继续；1 有拦（或证明没通过），停在便宜的检查；2 没有拦但有检查出错；3 参数或前提不对
    Start {
        /// 需求名：同一个名字每 start 一次算一轮
        req: String,
        /// 选中的 ui-test、e2e、human 约束，可写多次
        #[arg(long = "pick", value_name = "约束")]
        picks: Vec<String>,
        /// 选全部 ui-test、e2e（human 仍要用 --pick 点名）
        #[arg(long)]
        all: bool,
        /// 为什么选这些（选了就必填，进报告）
        #[arg(long)]
        reason: Option<String>,
    },
    /// 给选中的约束附证据（截图、日志等），或给带 existing 被拦的约束提交判断。退出码：0 记下了，3 不收
    Attach {
        /// 约束名 <领域>/<名字>
        constraint: String,
        /// 证据文件
        file: Option<PathBuf>,
        /// 带 existing 的约束：old 全是原有违规，new 有新增
        #[arg(long, value_parser = ["old", "new"], requires = "note", conflicts_with = "file")]
        existing: Option<String>,
        /// 判断的一句理由
        #[arg(long)]
        note: Option<String>,
    },
    /// 记一条临时验证：这次交付要验证、但不登记成约束的东西。
    ///
    /// 用法：
    ///   av accept temp "<验证什么>" -- <命令...>
    ///       在项目根目录跑命令，和检查一样清空环境变量、只传机器级变量（PATH、HOME 等）。
    ///       退出码 0 记为过，其余记为没过；存下输出。命令按参数原样传，要用管道、&& 等写成 -- sh -c '...'
    ///   av accept temp "<验证什么>" --evidence <文件>
    ///       存下证据文件（截图、日志等），归"要你看"。
    ///
    /// 只能在 start 之后、finish 之前用；同一轮可以记多条。finish 时任一临时验证没过，结论就是"没达到"。
    /// 命令在工作区里写了未被忽略的文件，finish 会因"start 之后工作区改了"拒绝出报告：
    /// 让命令把输出写到工作区外或被忽略的目录。
    ///
    /// 退出码：0 记下了；3 不收（没有进行中的验收、这轮已出报告、描述为空、命令和 --evidence 没给或都给了、证据不是文件）。
    /// 命令本身的成败不影响这里的退出码，进 finish 的结论。
    #[command(verbatim_doc_comment)]
    Temp {
        /// 验证什么，一句话（进报告）
        what: String,
        /// 要人看的证据文件
        #[arg(long, value_name = "文件")]
        evidence: Option<PathBuf>,
        /// 要跑的命令，写在 -- 后面
        #[arg(last = true, value_name = "命令")]
        command: Vec<String>,
    },
    /// 算结论、出报告：一屏摘要打到 stdout，网页完整版的位置打到 stderr。
    /// 退出码：0 全部达到；1 有没达到；2 没有没达到、有要你看；3 不出报告（缺证据、缺判断、start 后改了代码）
    Finish,
    /// 用户认可了报告里的证据：把这次的证据存成下次对比的参照。退出码：0 存好了，3 不收
    Approve {
        #[arg(required = true, num_args = 1.., value_name = "约束")]
        constraints: Vec<String>,
    },
}

fn prove(root: &Path, json: bool, constraint: &str) -> ExitCode {
    use std::io::Write;
    let dirs = agent_verify::xdg::Dirs::from_env();
    let rep = agent_verify::prove::prove(root, &dirs, constraint);
    if json {
        out!("{}", serde_json::to_string(&rep).unwrap_or_default());
    } else {
        let _ = write!(std::io::stdout(), "{}", agent_verify::prove::render(&rep));
        if let Some(f) = &rep.run_file {
            eprintln!("运行记录：{f}");
        }
    }
    ExitCode::from(rep.status.exit_code())
}

fn accept(root: &Path, json: bool, cmd: AcceptCmd) -> ExitCode {
    use agent_verify::accept as a;
    use std::io::Write;
    let dirs = agent_verify::xdg::Dirs::from_env();
    let pl = match a::Places::new(root, &dirs, &agent_verify::xdg::data_home()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(3);
        }
    };
    let done = |r: Result<String, String>| match r {
        Ok(t) => {
            out!("{t}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(3)
        }
    };
    match cmd {
        AcceptCmd::Start {
            req,
            picks,
            all,
            reason,
        } => match a::start(
            &pl,
            &a::StartArgs {
                req,
                picks,
                all,
                reason,
            },
        ) {
            Ok(o) => {
                if json {
                    out!("{}", serde_json::to_string(&o).unwrap_or_default());
                } else {
                    let _ = write!(std::io::stdout(), "{}", o.text);
                    eprintln!("运行记录：{}", o.run_dir);
                }
                ExitCode::from(o.status.exit_code())
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(3)
            }
        },
        AcceptCmd::Attach {
            constraint,
            file,
            existing,
            note,
        } => match (file, existing) {
            (Some(f), None) => done(a::attach_file(&pl, &constraint, &f)),
            (None, Some(x)) => {
                let x = if x == "old" {
                    a::Existing::Old
                } else {
                    a::Existing::New
                };
                done(a::judge(&pl, &constraint, x, note.as_deref().unwrap_or("")))
            }
            _ => done(Err(
                "写一个证据文件，或 --existing old|new --note \"<理由>\"".into(),
            )),
        },
        AcceptCmd::Temp {
            what,
            evidence,
            command,
        } => {
            let how = match (evidence, command.is_empty()) {
                (Some(f), true) => a::TempHow::Evidence(f),
                (None, false) => a::TempHow::Command(command),
                (Some(_), false) => {
                    return done(Err(
                        "命令和 --evidence 只能给一个：机器能判的写命令，要人看的给证据".into(),
                    ))
                }
                (None, true) => {
                    return done(Err(
                        "写要跑的命令（-- <命令...>），或给证据文件（--evidence <文件>）".into(),
                    ))
                }
            };
            match a::temp(&pl, &what, how) {
                Ok((t, text)) => {
                    if json {
                        out!("{}", serde_json::to_string(&t).unwrap_or_default());
                    } else {
                        out!("{text}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => done(Err(e)),
            }
        }
        AcceptCmd::Finish => match a::finish(&pl) {
            Ok(o) => {
                if json {
                    out!("{}", serde_json::to_string(&o).unwrap_or_default());
                } else {
                    let _ = write!(std::io::stdout(), "{}", o.summary);
                    eprintln!("完整版：{}", o.html);
                    if let Some(i) = &o.index {
                        eprintln!("首页：{i}");
                    }
                }
                ExitCode::from(o.status.exit_code())
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(3)
            }
        },
        AcceptCmd::Approve { constraints } => done(a::approve(&pl, &constraints)),
    }
}

fn status(root: &Path, json: bool, constraint: Option<String>) -> ExitCode {
    use agent_verify::status as st;
    use std::io::Write;
    let dirs = agent_verify::xdg::Dirs::from_env();
    let (s, index) = match st::refresh(root, &dirs) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(3);
        }
    };
    let code = match &constraint {
        None => {
            if json {
                out!("{}", serde_json::to_string(&s).unwrap_or_default());
            } else {
                let _ = write!(std::io::stdout(), "{}", st::render(&s));
            }
            s.exit_code()
        }
        Some(arg) => match st::one(&s, arg) {
            None => {
                eprintln!("没有约束 {arg}：.agents/verify/constraints/<领域>/<名字>.yaml");
                return ExitCode::from(3);
            }
            Some(c) => {
                if json {
                    out!("{}", serde_json::to_string(c).unwrap_or_default());
                } else {
                    let _ = write!(std::io::stdout(), "{}", st::render_one(c, s.window_days));
                }
                u8::from(c.proof.open())
            }
        },
    };
    eprintln!("首页：{index}");
    ExitCode::from(code)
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
        // Absolute from here on: checks and sample patches run in other directories.
        Some(r) => r.canonicalize().unwrap_or(r),
        None => {
            eprintln!("找不到 .agents/verify/：在项目里运行，或用 --root 指定");
            return ExitCode::from(3);
        }
    };
    if !root.join(".agents").join("verify").is_dir() {
        eprintln!("{} 下没有 .agents/verify/", root.display());
        return ExitCode::from(3);
    }
    match cli.cmd {
        Cmd::Prove { constraint } => prove(&root, cli.json, &constraint),
        Cmd::Accept { cmd } => accept(&root, cli.json, cmd),
        Cmd::Status { constraint } => status(&root, cli.json, constraint),
    }
}
