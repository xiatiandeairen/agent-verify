# agent-verify

两个 skill 加命令行 `av`（`cli/`，Rust）。`skill/` 和 `av`：把用户定的约束落成检查放进项目仓库的 `.agents/verify/constraints/<领域>/<名字>/`，交付前由 agent 逐条执行；`av` 存取约束、登记结果和证据，经独立审视后出报告。`skill-ui/`：用户主动调用，对着设计把一个页面做对。

## 职责范围

把用户要长期守住的约束变成可执行的检查、让每次执行留下可核查的记录，归这里；约束本身对不对、结论对不对，不由 `av` 判断。对着设计实现界面、每处差别都有交代，归 `skill-ui/`；它看画面用 `render`，没装 `skill/` 时用真 App，不硬依赖。

- 负责：
  - 约束的描述格式，以及把用户定下的决定或原则展开成要求、落成约束
  - 各种验证手段什么时候用、怎么落地的说明（`skill/references/means/`）
  - 很多项目都要守的要求，做成可以复制进项目的约束模板（`skill/library/`）；复制出去就归那个项目，这里不跟踪
  - 执行登记、独立审视结论的写入和报告
- 不负责：
  - 从对话里归纳用户的裁决：归 tidy-memory
  - 原则对不对：归用户
  - 方案好不好、设计好不好看：归出方案的那一步和用户
  - 跑检查、判断结论对不对：归执行的 agent 和独立审视的子会话
  - CI 和定期全跑：归使用者
  - 文档、skill 和 agent 干活的规矩：不收成约束，除非项目交付的产品本身就是 skill 或文档

## 完成标准

两项都过才算完成：

1. 在 `cli/` 里 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都过；仓库根 `python3 -I -m unittest discover skill/scripts/tests` 过。
2. 按 [skill/references/run.md](skill/references/run.md) 和 [report.md](skill/references/report.md) 对本仓库执行一次验证，`av end` 退出码 0 或 2，审视结论是"可信"。约束在本仓库的 `.agents/verify/`。
   - 用本仓库编出的 `av`，按路径调用，不用装在本机的：`cli/target/debug/av --root . start`。
   - 上一项的命令作为临时测试登记：`av record <id> --temp "cargo test、clippy、fmt、脚本测试都过" --evidence <日志>`。
   - 改了 `examples/multi-sample` 的设备相关部分时，另对 multi-sample 执行一次，跑它的 `render`、`device-flow`、`e2e` 约束（各要几分钟，机器接电源、不休眠）。

## 硬约束

- `av` 只登记、不判断：它做的检查只有"有没有"（每条约束都登记了、跳过有理由、要你看有建议、审视已写入）和约束文件的格式，不判断结果对不对、跳过合不合理。不调用模型；可以联网（用户 2026-11-24 定）。无检查，靠代码评审。
- 约束怎么存、每种类型要回答什么，只由 `av` 的输出告诉 agent；`skill/` 只讲意图和效果，不写字段名和存放路径，否则改一次格式要改两处。无检查，靠评审。
- 项目 key 决定执行记录放在哪个目录：同一仓库的各个 worktree 是同一个 key，不同仓库不同；不在 git 仓库里就按项目路径取 key。`av` 不要求项目用 git：没有 git 时整条流程照样走完，报告写明查不到什么（由 `cli/tests` 里的项目 key 测试兜底）。
- `av` 的每个命令、每条校验，各有一个应通过和一个应报错的用例（`cli/tests/`）；新增或改一项时两边都补（由 `cargo test` 兜底）。
- `skill/` 下的命令、参数、退出码和 `av --help` 一致（由约束 `skill/matches-help` 兜底）；两个 skill 的链接和文件名完整（由约束 `skill/links-intact` 兜底）；手段文件只有四节（由约束 `skill/means-structure` 兜底）。

## 先问人

- 改 `skill/` 前后：用 `PATH=$PWD/cli/target/debug:$PATH skill-eval skill --before HEAD --only <场景id>...` 跑至少 2 条相关场景，对比改前改后的行为（场景在 `evals/evals.json`；`accept`、`write`、`onboard`、`no-onboard`、`scene` 会真跑 av，要先编好 `cli/`，单次 1～3 分钟、0.5～1.5 美元；用法见 `skill-eval --help`）；`skill/` 经软链装到 `~/.claude/skills/agent-verify`，合入 main 即对所有会话生效。
- 改 `skill-ui/` 前后：同样用 `skill-eval skill-ui --before HEAD` 对比，场景在 `skill-ui/evals/evals.json`；它的软链是 `~/.claude/skills/agent-verify-ui`。
- 改对外契约：契约面和改之前要做什么见 `.agents/context/contracts.md`。
- 动用户项目里已有的约束（含旧格式的），或 XDG 目录里的执行记录。

## 做什么读什么

| 任务 | 读 |
| --- | --- |
| 改约束格式、每种类型要回答什么 | `cli/src/constraints.rs`（读和校验）、`cli/src/edit.rs`（存和样例） |
| 改执行登记或报告 | `skill/references/run.md`（登记）、`skill/references/report.md`（审视和报告）、`cli/src/` |
| 改 skill 的行为 | `skill/SKILL.md` 和它链接的附属文件 |
| 某种验证手段什么时候用、用什么工具、踩过的坑 | `skill/references/means/` |
| 改必跑约束的批量执行（读测试记录、错误代号） | `skill/scripts/required.py`、`skill/scripts/tests/`、`skill/references/run.md` 的「必跑」 |
| 改约束模板 | `skill/library/README.md`、`skill/scripts/tests/test_library.py`（由约束 `skill/library-checks` 兜底） |
| 改离线渲染（出图、读数值、点击） | `skill/references/render/`；改了 `RenderKit.swift` 同步到 `examples/multi-sample/apple/RenderTests/`（由约束 `skill/render-kit` 兜底） |
| 改对着设计做界面的流程 | `skill-ui/SKILL.md`、`skill-ui/evals/evals.json` |
| 改样例项目 | `examples/multi-sample/.agents/verify/` |
| 修 bug、出方案、加机制、改架构；试过又撤掉、决定不做某事（加一行，没有这个文件就问用户要不要建） | `.agents/context/decisions.md` |
| 改对外命令、输出、数据格式，或判断一处改动算不算契约变化 | `.agents/context/contracts.md` |
| 改本仓库自己的约束 | `.agents/verify/`，按 [skill/references/decide.md](skill/references/decide.md) 和 [write.md](skill/references/write.md) |

## 坑

- 样例补丁的路径相对 git 仓库根（`examples/multi-sample/...`），上下文行取自当时的代码：改了被测代码，别的约束的样例可能打不上；更新那条约束时按现在的代码重新生成样例，补丁的上下文避开别的约束会改的行。
