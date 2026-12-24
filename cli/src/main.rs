//! av: the ledger of a verification run (.agents/verify/). Argument parsing only.

/// println! that does not panic when the reader goes away (e.g. `| head`).
macro_rules! out {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

use agent_verify::edit;
use agent_verify::run::{self, Ask, Doubt, Gap, Group, Outcome, Seen};
use agent_verify::xdg::Project;
use clap::error::ErrorKind;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "av",
    version,
    about = "写约束、登记验证结果：约束由 av 存取，检查由 agent 跑，av 登记结果和证据、缺登记不让结束、出报告。\n不跑检查，不做判断，只查有没有、格式对不对。",
    after_help = "约束：av list 看全部 → av set 看、新建或修改一条 → av sample 加样例证明检查有效；不用了 av remove\n\
                  验证：av start → 必跑约束一次跑完、可选约束逐条做，av record 登记 → av review → av end\n\
                  每个命令的输出都写了下一步；不带内容就是看，不会改东西。\n\
                  记录在 $XDG_STATE_HOME/agent-verify/<项目>/runs/<编号>/（默认 ~/.local/state）。\n\
                  退出码：0 成功；2 av end 出了报告、有要你看或跑不了的结果；3 参数、格式或前提不对，什么也没改、什么也没记"
)]
struct Cli {
    /// 项目根目录；默认从当前目录往上找 .agents/verify/；av set、av list 最多找到 git 仓库根，都没有就用当前目录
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
    /// 进度：一行，B1～B6 做到哪；record、review 之后也有，换阶段时原样发给用户
    /// 必跑（static、test）：一行条数，加一次跑完它们的批量命令
    /// 可选（render、device-flow、e2e、human、spec-review）：逐条列要求、可跳过和该更新的条件、怎么造场景、照做什么、登记命令
    ///
    /// 退出码：0 开始了；3 约束格式不对（列出全部问题）或前提不对，什么也没建
    #[command(verbatim_doc_comment)]
    Start,
    /// 看全部约束：类型、要求、该更新和该删除的条件。项目还没有约束时也能看。
    ///
    /// 退出码：0 输出了；3 有约束格式不对（列出全部问题；读得出来的照样列出）或前提不对
    #[command(verbatim_doc_comment)]
    List {
        /// 给程序读：JSON 数组，每条含全部内容（没写的为 null）；有约束格式不对时不输出
        #[arg(long)]
        json: bool,
    },
    /// 看、新建或修改一条约束。
    ///   av set <约束>                                看它现在的内容
    ///   av set <约束> --type <类型>                  看新建这种约束要回答什么，不保存
    ///   av set <约束> [--type <类型>] --fill <<'EOF'  从标准输入保存，一项一行：要求：…
    /// 新建要带 --type；修改只写要改的项，写空就是删掉那项，没写的项原样不动。
    ///
    /// 类型，按成本从低到高：
    ///   static       看源码或产物就能判的，写一个检查
    ///   test         程序的行为，写成项目自己的自动测试
    ///   render       一个页面画出来的样子和点它的结果，不启动 App 渲染出来看
    ///   device-flow  要在设备上走一段流程才看得到的，写成自动化脚本
    ///   spec-review  要靠理解才能判的，让 agent 照着文字审改动
    ///   e2e          整条流程，由 agent 真的走一遍
    ///   human        只有人能判的观感，由 agent 备好证据给用户看
    ///
    /// 退出码：0 看了或保存了；3 不收，什么也没改（一次列出全部要改的地方）
    #[command(verbatim_doc_comment)]
    Set {
        /// <领域>/<名字>
        #[arg(value_name = "约束")]
        id: String,
        /// 约束的类型
        #[arg(long = "type", value_name = "类型")]
        kind: Option<String>,
        /// 从标准输入读内容并保存
        #[arg(long)]
        fill: bool,
    },
    /// 看一条约束的样例和怎么跑，或加一个样例。样例用来证明检查分得清对错。
    ///   av sample <约束>
    ///   av sample <约束> --block "<说明>"            违反约束的，检查应该拦下
    ///   av sample <约束> --pass "<说明>"             没违反但看着像的，检查应该放过
    ///
    /// 退出码：0 看了或加了；3 不收，什么也没改（没有这条约束、说明为空、已经有这个样例）
    #[command(verbatim_doc_comment)]
    Sample {
        /// <领域>/<名字>
        #[arg(value_name = "约束")]
        id: String,
        /// 应拦的样例：说明它考什么
        #[arg(
            long,
            value_name = "说明",
            conflicts_with = "pass",
            allow_hyphen_values = true
        )]
        block: Option<String>,
        /// 应过的样例：说明它考什么
        #[arg(long, value_name = "说明", allow_hyphen_values = true)]
        pass: Option<String>,
    },
    /// 删掉一条约束，连同它的检查脚本和样例。
    ///
    /// 退出码：0 删了；3 没删（没有这条约束）
    #[command(verbatim_doc_comment)]
    Remove {
        /// <领域>/<名字>
        #[arg(value_name = "约束")]
        id: String,
    },
    /// 登记结果。结果四选一，可一次给多条约束同一个结果：
    ///   av record <编号> <约束>... --pass
    ///   av record <编号> <约束>... --skip "<理由>"
    ///   av record <编号> <约束>... --look --advice "<建议>"
    ///   av record <编号> <约束>... --error "<说明>"      跑不了：检查本身有错或环境不具备，代码没问题
    /// 另外三种登记（不带约束）：
    ///   av record <编号> --temp "<验了什么>"             临时测试，不是约束；要用户定的加 --ask "<要你定什么>"
    ///   av record <编号> --gap "<没验证什么>" "<现在靠什么>"  这次没验证到的，现在没有检查守着
    ///   av record <编号> --gap-ask "<没验证什么>" "<要你定什么>"  没验证，要用户定
    ///   av record <编号> --gap-settled "<没验证什么>" "<着落在哪>"  没验证，但已有着落（这次后来补验了、记给了哪个任务）
    ///   av record <编号> --change <约束> "<说明>"        改了或删了某条约束的说明；约束可以已经不在
    /// --temp 和三种没验证的，说明的第一行是短标题，报告里一行放得下；要多说的换行写在后面。
    /// 看画面、走流程、读代码得出的，一步一条写出看到了什么，旁边放证明它的那份证据：
    ///   … --step "<看到了什么>" [证据路径[:行号]]       可写多次，跟 --pass、--look、--error、--temp 用
    ///   文字证据指到证明这一步的那几行：a.log:5-6，几段用逗号隔开 a.log:5-6,40；报告只放这几行，最多 12 行
    ///   没指行的放结尾 3 行并写明；登记后会打印报告里这一步下面显示什么，对不上就重新登记
    ///   没有证据就不写路径，照样登记，报告里显示"没留证据"；拿不相干的文件顶上会误导用户
    /// 不属于某一步的证据用 --evidence <路径>（文件或目录，可写多次）。证据都复制进这次执行的记录。
    /// 同一条约束登记多次，以最后一次为准，报告里列出登记次数。
    ///
    /// 退出码：0 记下了；3 不收，什么也没记（没有这个编号或已结束、结果不是正好一个、理由/建议/说明/步骤为空、
    /// --look 没带 --advice、--ask 没跟 --temp、约束不存在、证据路径不存在、行号看不懂或超出文件、给目录或图片指行）
    #[command(verbatim_doc_comment)]
    Record(RecordArgs),
    /// 登记独立审视：结论三选一，另写说明（多次以最后一次为准）。
    ///   av review <编号> <可信|部分可信|不可信> "<说明>" [--evidence <路径>]...
    ///   … --doubt <约束或 T1、T2…> "<哪里对不上>"       证据撑不起说法的，逐项指出，可写多次；报告标在那一项旁边
    ///   … --because "<理由>"                            为什么是这个结论，一条一个理由，可写多次；报告放在第一屏
    ///
    /// 退出码：0 记下了；3 不收，什么也没记（没有这个编号或已结束、缺结论或结论不是三者之一、说明或理由为空、证据路径不存在、--doubt 指的那项不存在）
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
        /// 哪一项的证据撑不起说法：--doubt <约束或 T1、T2…> "<哪里对不上>"，可写多次
        #[arg(long, num_args = 2, value_names = ["哪一项", "哪里对不上"], allow_hyphen_values = true)]
        doubt: Vec<String>,
        /// 为什么是这个结论：--because "<理由>"，可写多次
        #[arg(long, value_name = "理由", allow_hyphen_values = true)]
        because: Vec<String>,
    },
    /// 结束执行、出报告：重读约束，现有的每条约束都要有结果（start 之后删掉的不要求），还要有审视结论。
    /// 报告打到 stdout，并存成 report.txt；同时存网页版 report.html（自带图片和日志，可单独打开；太大的文件不放进去，会写明），报告最后一行是它的链接。
    ///
    /// 第一行：<结论>｜<标题>
    /// 第二行，是 0 的不写：等你定几件｜没验证几处｜<N> 条约束：过 <a>、要你看 <b>、跑不了 <c>、跳过 <d>｜证据不全几项｜审视说对不上几项
    ///   证据不全：有一步没留证据、整项没留证据，或证据是空文件；只看有没有，不判断够不够
    /// 之后依次，没有的不写：等你定（要你看和跑不了的约束、标了 --ask 的临时测试、--gap-ask 登记的；
    ///   还有 --gap 登记的没有检查守着的，合成一行"接受或补验"）、
    ///   为什么是这个结论（审视的 --because）、没验证（等你定、现在没有检查守着、已有着落三组）、
    ///   说法和证据（每一步写证据的文件名和指到的行）、长期约束（机器自动判的、改动、跳过）、审视
    ///
    /// 退出码：0 结束了，没有要你看或跑不了的约束（等你定里仍可能有临时测试和没验证的，看报告）；2 结束了，有要你看或跑不了的约束；3 没结束（约束格式不对、有约束没登记、没有审视结论、没有这个编号或已结束）
    #[command(verbatim_doc_comment)]
    End {
        /// av start 给的编号
        #[arg(value_name = "编号")]
        id: String,
        /// 报告的标题：这次做成了什么；不写就用项目名
        #[arg(long, value_name = "这次做成了什么", allow_hyphen_values = true)]
        title: Option<String>,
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
    /// 这条临时测试要用户定什么，列进报告的等你定；只跟 --temp 用
    #[arg(long, value_name = "要你定什么", allow_hyphen_values = true)]
    ask: Option<String>,
    /// 约束改动说明：--change <约束> "<说明>"，可写多次
    #[arg(long, num_args = 2, value_names = ["约束", "说明"], allow_hyphen_values = true)]
    change: Option<Vec<String>>,
    /// 这次没验证到的：--gap "<没验证什么>" "<现在靠什么>"，可写多次
    #[arg(long, num_args = 2, value_names = ["没验证什么", "现在靠什么"], allow_hyphen_values = true)]
    gap: Option<Vec<String>>,
    /// 没验证、要用户定的：--gap-ask "<没验证什么>" "<要你定什么>"，可写多次
    #[arg(long, num_args = 2, value_names = ["没验证什么", "要你定什么"], allow_hyphen_values = true)]
    gap_ask: Option<Vec<String>>,
    /// 没验证、已有着落的：--gap-settled "<没验证什么>" "<着落在哪>"，可写多次
    #[arg(long, num_args = 2, value_names = ["没验证什么", "着落在哪"], allow_hyphen_values = true)]
    gap_settled: Option<Vec<String>>,
    /// 看到了什么，和证明它的文件或目录：--step "<看到了什么>" [证据路径[:行号]]，可写多次，写在约束后面
    #[arg(long, num_args = 1..=2, value_names = ["看到了什么", "证据路径[:行号]"], action = clap::ArgAction::Append)]
    step: Vec<String>,
    /// 证据文件或目录，可写多次
    #[arg(long, value_name = "路径")]
    evidence: Vec<PathBuf>,
}

/// The steps as they were written: each `--step` is one or two values, which the flat list in
/// [`RecordArgs`] cannot tell apart.
fn steps(m: &clap::ArgMatches) -> Vec<Seen> {
    m.subcommand_matches("record")
        .and_then(|m| m.get_occurrences::<String>("step"))
        .into_iter()
        .flatten()
        .filter_map(|mut one| {
            let text = one.next()?.clone();
            let (path, lines) = match one.next() {
                Some(arg) => {
                    let (path, lines) = agent_verify::evidence::pointed(arg);
                    (Some(PathBuf::from(path)), lines)
                }
                None => (None, None),
            };
            Some(Seen { text, path, lines })
        })
        .collect()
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
        a.gap.is_some() || a.gap_ask.is_some() || a.gap_settled.is_some(),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    if given != 1 {
        return Err(
            "结果要正好一个：--pass、--skip \"<理由>\"、--look --advice \"<建议>\"、--error \"<说明>\"、--temp \"<验了什么>\"、--change <约束> \"<说明>\"、--gap \"<没验证什么>\" \"<现在靠什么>\"（--gap、--gap-ask、--gap-settled 可以一起写）"
                .into(),
        );
    }
    if a.ask.is_some() && a.temp.is_none() {
        return Err("--ask 只跟 --temp 一起用：要用户看的约束用 --look --advice".into());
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
        Ask::Temp {
            text: t,
            ask: a.ask.clone(),
        }
    } else if a.gap.is_some() || a.gap_ask.is_some() || a.gap_settled.is_some() {
        no_constraints("--gap")?;
        let of = |values: &Option<Vec<String>>, group| -> Vec<Gap> {
            let pairs = values.as_deref().unwrap_or_default().chunks(2);
            pairs
                .map(|g| Gap {
                    text: g[0].clone(),
                    instead: g[1].clone(),
                    group,
                })
                .collect()
        };
        let mut gaps = of(&a.gap_ask, Group::Ask);
        gaps.extend(of(&a.gap, Group::Open));
        gaps.extend(of(&a.gap_settled, Group::Settled));
        Ask::Gaps(gaps)
    } else {
        no_constraints("--change")?;
        let c = a.change.clone().unwrap_or_default();
        Ask::Changes(c.chunks(2).map(|c| (c[0].clone(), c[1].clone())).collect())
    };
    Ok((a.id, ask, a.evidence))
}

/// The project of `start`: the nearest directory up with `.agents/verify/`. `within` stops at
/// the git work tree and settles for it, so a first constraint never lands in an outer project.
fn find_root(start: &Path, within: bool) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(d) = cur {
        if d.join(".agents").join("verify").is_dir() || (within && d.join(".git").exists()) {
            return Some(d.to_path_buf());
        }
        cur = d.parent();
    }
    None
}

fn read_stdin() -> Result<String, String> {
    use std::io::{IsTerminal, Read};
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err("--fill 从标准输入读内容：av set … --fill <<'EOF'".into());
    }
    let mut text = String::new();
    stdin
        .read_to_string(&mut text)
        .map_err(|e| format!("标准输入读不了：{e}"))?;
    Ok(text)
}

fn refuse(e: String) -> ExitCode {
    eprintln!("{e}");
    ExitCode::from(3)
}

fn main() -> ExitCode {
    let parsed = Cli::command()
        .try_get_matches()
        .and_then(|m| Ok((Cli::from_arg_matches(&m)?, steps(&m))));
    let (cli, seen) = match parsed {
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
    // These two also work before the project has any constraint.
    let first = matches!(cli.cmd, Cmd::List { .. } | Cmd::Set { .. });
    // Without git nothing above says where a new project starts: it is here.
    let here = || first.then(|| cwd.clone());
    let root = cli.root.clone().or_else(|| find_root(&cwd, first));
    let Some(root) = root.or_else(here) else {
        return refuse("找不到 .agents/verify/：在项目里运行，或用 --root 指定".into());
    };
    if !first && !root.join(".agents").join("verify").is_dir() {
        return refuse(format!("{} 下没有 .agents/verify/", root.display()));
    }
    let mut p = match Project::locate(&root) {
        Ok(p) => p,
        Err(e) => return refuse(e),
    };
    p.bin = std::env::args().next().unwrap_or_else(|| "av".into());
    p.av = edit::word_for_shell(&p.bin);
    // Left out only when every command finds this project from here without it.
    let found = |within| find_root(&cwd, within).and_then(|d| d.canonicalize().ok());
    if [false, true]
        .iter()
        .any(|w| found(*w).as_ref() != Some(&p.root))
    {
        p.av += &format!(" --root {}", edit::quoted(&p.root));
    }
    let done = |r: Result<String, String>| match r {
        Ok(t) => {
            out!("{}", t.trim_end());
            ExitCode::SUCCESS
        }
        Err(e) => refuse(e),
    };
    match cli.cmd {
        Cmd::Start => done(run::start(&p)),
        Cmd::List { json: true } => done(run::list_json(&p)),
        Cmd::List { json: false } => {
            let (text, bad) = edit::list(&p);
            out!("{}", text.trim_end());
            let has = |d: &Path| d.join(".agents").join("verify").is_dir();
            if let Some(outer) = (cli.root.is_none() && !has(&p.root))
                .then(|| find_root(p.root.parent()?, false))
                .flatten()
            {
                out!(
                    "\n这里是单独的 git 仓库，外层项目已有约束；要用外层的就加 --root {}",
                    edit::quoted(&outer)
                );
            }
            bad.map_or(ExitCode::SUCCESS, refuse)
        }
        Cmd::Set { id, kind, fill } => {
            let form = match fill.then(read_stdin).transpose() {
                Ok(f) => f,
                Err(e) => return refuse(e),
            };
            done(edit::set(&p, &id, kind.as_deref(), form.as_deref()))
        }
        Cmd::Sample { id, block, pass } => done(match (block, pass) {
            (Some(t), _) => edit::add_sample(&p, &id, true, &t),
            (None, Some(t)) => edit::add_sample(&p, &id, false, &t),
            (None, None) => edit::show_samples(&p, &id),
        }),
        Cmd::Remove { id } => done(edit::remove(&p, &id)),
        Cmd::Record(a) => match ask(a) {
            Ok((id, ask, ev)) => done(run::record(&p, &id, ask, &ev, &seen)),
            Err(e) => refuse(e),
        },
        Cmd::Review {
            id,
            verdict,
            text,
            evidence,
            doubt,
            because,
        } => done(run::review(
            &p,
            &id,
            verdict.as_deref(),
            text.as_deref(),
            &evidence,
            doubt
                .chunks(2)
                .map(|d| Doubt {
                    on: d[0].clone(),
                    text: d[1].clone(),
                })
                .collect(),
            because,
        )),
        Cmd::End { id, title } => match agent_verify::report::end(&p, &id, title.as_deref()) {
            Ok(rep) => {
                out!("{}", rep.text.trim_end());
                ExitCode::from(if rep.needs_you { 2 } else { 0 })
            }
            Err(e) => refuse(e),
        },
    }
}
