<div align="center">

# agent-verify

**把项目必须守住的约束各配一个检查，每次交付前由写代码的 agent 逐条验证。**

agent 逐条跑约束，经 `av` 命令行登记每条的结果和证据；<br>
独立审视签字后，你拿到一屏简报，而不是一句"做完了，相信我"。

[![Version](https://img.shields.io/badge/version-0.1.0-2b7bb9)](cli/Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-CLI-orange?logo=rust)](cli/)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-d97757)](skill/SKILL.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#许可证)

[English](README.md) · 简体中文

[快速开始](#快速开始) · [用法](#用法) · [原理](#原理) · [常见问题](#常见问题)

</div>

<br>

```console
$ av end 1211-03 --html
可信｜要你决定 1｜过 3 跳过 3 跑不了 1｜临时测试 1｜约束改动 0

要你决定
  todo/add-at-end 跑不了：环境不满足：这次演示没有借模拟器

跳过
  todo/done-strikethrough：这次没有改动代码，没碰 apple/、android/
  todo/done-survives-restart：这次没有改动代码，没碰 apple/、android/
  todo/first-use：这次没有改动代码，没碰 apple/、android/

审视（可信）：约束和临时测试覆盖了这次执行；跳过理由和空改动一致；重跑 arch/logic-no-ui，结果一致
…/runs/1211-03/report.html
```

<sub>在 `examples/multi-sample` 上真实运行 `av` 的输出。三条便宜的检查真的跑了且都过；要设备的约束登记为跳过或跑不了；审视这一行是为这个样例手写的。</sub>

## 目录

- [为什么用 agent-verify](#为什么用-agent-verify)
- [特性](#特性)
- [快速开始](#快速开始)
- [安装](#安装)
- [用法](#用法)
- [原理](#原理)
- [它会运行什么](#它会运行什么)
- [常见问题](#常见问题)
- [参与贡献](#参与贡献)
- [许可证](#许可证)

## 为什么用 agent-verify

你把一个需求或 bug 交给写代码的 agent，它回来说"做完了"。有时确实做完了；有时它忘了你上周定的决定、悄悄改松了已经定下的东西，或者根本没跑那个能发现问题的测试。只写成文字让 agent 自查的约束靠不住：一次回放实验里 11 组只改对 2 组。agent-verify 把每条约束落成放在仓库里的检查，并让每次执行都留下你能核查的记录：

| 问题 | agent-verify 怎么做 |
| --- | --- |
| 约束只在聊天记录或提示词里，过后就忘 | 一条约束一个目录，放在仓库里（`.agents/verify/constraints/<领域>/<名字>/`）：约束、为什么、怎么查、什么时候跳过、更新或移除 |
| 检查悄悄失效，该拦的拦不住 | 新增或修改约束时，用该拦的和该过的情形测检查本身：`static` 留样例，`spec-review`、`e2e`、`human` 用盲判的文字样例，`test`、`ui-test` 落地时做一次变异验证 |
| agent 什么都没跑就说"都好了" | 每条现存约束都登记了结果、独立审视也写入了，`av end` 才出报告 |
| 跳过和改约束没人注意到 | 跳过必须写理由；约束的新增、修改、删除由 git 算出，和 agent 的说明一起列在报告里 |
| 要读完整个会话才知道能不能信 | 一屏文字简报：第一行是结论，下面只列要你决定的项，各附证据和建议；`--html` 出完整网页 |

边界：`av` 只是登记簿，不跑检查、不判断结果、不调用模型；检查和 `spec-review`、`e2e` 的判定由 agent 做，另一个审视会话复核。约束从哪来、方案好不好、CI 怎么排，都不在范围内。

## 特性

- **约束跟着代码走。** 一条约束就是一个普通目录，里面是 `constraint.yaml`、它自己的检查脚本和样例，和它守护的代码在同一个 PR 里评审。
- **六种检查手段。** `static`、`test`、`ui-test`、`spec-review`、`e2e`、`human`；skill 告诉 agent 每种什么时候用、好的检查长什么样、用什么工具（[`skill/references/means/`](skill/references/means/common.md)）。
- **小改动成本低。** agent 只跑这次改动碰到的约束，其余登记跳过，理由你看得到。
- **没有"失败"这种结果。** 检查失败就修代码再跑；进报告的只有过、跳过、跑不了（环境不满足或检查本身有错）、要你看。
- **内置独立审视。** 另一个只读会话回放登记、证据和约束改动，挑几条便宜的检查自己重跑；没有它的结论，执行不能结束。
- **证据留存。** 用 `--evidence` 交的日志和截图会复制进执行记录，网页报告直接内嵌。

## 快速开始

```bash
git clone https://github.com/xiatiandeairen/agent-verify
cd agent-verify
cargo install --path cli                          # 把 av 装到 PATH
ln -s "$PWD/skill" ~/.claude/skills/agent-verify  # 给 Claude Code 装上 skill
```

然后在你的项目里用 Claude Code，说一条约束（"网页端的列表逻辑不许碰 DOM，定成约束"），或者要求交付前验证（"交付前验证一下"）。第一次它会建好 `.agents/verify/`，之后每次交付都以 `av end` 的简报收尾。

想先在现成的项目上看一眼：`cd examples/multi-sample && av start`。

## 安装

### 环境要求

- `git`，以及编译 `av` 用的 Rust 工具链
- 能读 skill、能跑 shell 命令的写代码 agent；skill 和它的场景评测针对 Claude Code
- 你自己的检查要用的工具（lint、测试框架、模拟器）。`av` 本身一个都不需要。

### `av` 命令

在克隆下来的仓库里：

```bash
cargo install --path cli
```

或者不克隆，直接从 GitHub 装：

```bash
cargo install --git https://github.com/xiatiandeairen/agent-verify
```

### skill

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
```

skill（`skill/`）是 Markdown 加一个脚本：[`SKILL.md`](skill/SKILL.md)，每个场景一个文件：交付前验证（[`verify.md`](skill/references/verify.md)）、接入项目（[`onboard.md`](skill/references/onboard.md)），怎么写约束（[`constraint.md`](skill/references/constraint.md)），每种检查手段一个文件（[`means/`](skill/references/means/common.md)）；以及批量脚本 [`scripts/required.py`](skill/scripts/required.py)（只用 Python 标准库），一次跑完全部 `static`、`test` 约束。它不安装 `av`。Claude Code 以外的 agent，把它指向 `skill/SKILL.md` 即可，例如在 `AGENTS.md` 里引用。

## 用法

这些命令由 agent 调用；你主要读最后的简报。

```bash
av start                                                  # 新的执行编号；必跑（static、test）给一条批量命令，可选的逐条列出
python3 -I <skill>/scripts/required.py --root . --out <目录> # 必跑约束一次跑完，逐条给结论
av list --json                                            # 只读：全部约束和字段（批量脚本用）
av record <编号> <约束> --pass --evidence check.log        # 过，附日志作证据
av record <编号> <约束>... --skip "<理由>"                 # 跳过（只有可选约束）；多条可以共用一个理由
av record <编号> <约束> --look --advice "<建议>"           # 要人看（human 约束、spec-review 拿不准的，或 agent 判断不了的）
av record <编号> <约束> --error "<是什么、为什么>"          # 跑不了：环境不满足或检查本身有错
av record <编号> --temp "<验了什么、结果>"                 # 只这次有意义的临时测试，不是约束
av record <编号> --change <约束> "<改了什么、为什么>"       # agent 改了或删了某条约束
av review <编号> <可信|部分可信|不可信> "<说明>"            # 审视结论
av end <编号> [--html]                                    # 核对完整性，出简报
```

`av` 从当前目录往上找 `.agents/verify/`；`--root <目录>` 可以指到别处。同一条约束再登记一次会覆盖之前的结果，报告里写明登记了几次。

### 一条约束

一条约束一个目录，目录路径就是 id。`examples/multi-sample/.agents/verify/constraints/todo/open-count/constraint.yaml`：

```yaml
constraint: 网页端的未完成计数（web/todo.mjs 的 openCount）：等于未完成的条数，已完成的不算，全部完成时是 0
why: REQUIREMENTS.md 的 R6：列表上方的 "N items" 直接显示这个数，用户靠它知道还剩几件事
type: test
tests:
  - av_todo_open_count_skips_done_items
update_when: REQUIREMENTS.md 的 R6 改了计数口径
```

`constraint`、`why`、`type` 必填；`command`、`setup`、`skip_when`、`update_when`、`remove_when`、`gaps`、`existing` 可选；`test` 必须写 `tests`（点名的测试名，须匹配 `^(test_)?av_[a-z0-9]+(_[a-z0-9]+)*$`），不写 `command`、`setup`，项目怎么跑测试写在 `.agents/verify/tests.sh`。检查退出码 0 表示过、1 表示拦、其余表示检查本身出错。样例放在 `samples/`，命名 `<类别>.<pass|block>.<说明>`；`skip_when` 只对 `ui-test`、`e2e`、`human`、`spec-review` 起作用，`spec-review` 必须写。

迁移：旧版有十种类型：`lint`、`compile`、`script` 改成 `static`，`unit`、`integration`、`white-box` 改成 `test`。旧的 `test` 约束带 `command`（一个跑测试并核对计数的脚本），现在 `av start` 判为格式错：把它点名的测试改名成 `av_…`，列进 `tests`，删掉 `command`、`setup` 和检查脚本；项目里加一个 `.agents/verify/tests.sh`，跑测试并打印 `record=<路径> format=<xcresult|junit|cargo-text>`（例子见 `examples/multi-sample/.agents/verify/tests.sh`）。改代码造场景不再用于 `test`。字段见 [`skill/references/constraint.md`](skill/references/constraint.md)，各手段的样例和写法见 [`skill/references/means/`](skill/references/means/common.md)。

### 输出

`av start` 把约束分成必跑和可选（`examples/multi-sample` 上的真实执行，可选只留一条）：

```console
$ av start
执行 1221-01｜代码 a2c7a64 + 未提交改动｜8 条约束

必跑 3 条：static 2、test 1（名单共 1 个测试）
  一次跑完：python3 -I <skill>/scripts/required.py --root …/examples/multi-sample --out <证据目录>

可选 5 条：逐条判 remove_when、update_when、skip_when

todo/add-at-end（ui-test）
  command: sh .agents/verify/constraints/todo/add-at-end/check.sh
  setup: 机器接电源、开盖不休眠；检查脚本自己构建两端 App、经 aq 同时借 iOS 模拟器和 Android 模拟器，单次约 200～330 秒
  …
```

没登记完就想结束，会被拒绝：

```console
$ av end 1211-01
还有 7 条约束没登记结果，没有结束：
  apple/core-no-force-unwrap
  arch/logic-no-ui
  …
```

结束后的简报就是本页顶部的样例。

### 退出码

| 命令 | 退出码 | 含义 | 下一步 |
| --- | --- | --- | --- |
| `start` | 0 | 开始了 | 必跑的跑那条批量命令，可选的逐条判断 |
| `start` | 3 | 约束文件格式不对（列出全部问题），什么也没建 | 修好约束文件再 `start` |
| `list` | 0 | 输出了全部约束的 JSON | 交给批量脚本 |
| `list` | 3 | 约束文件格式不对（同 `start`），不输出 JSON | 修好约束文件 |
| `record`、`review` | 0 | 记下了 | 继续 |
| `record`、`review` | 3 | 不收，什么也没记（编号不存在或已结束、理由为空、`--look` 没带 `--advice`、约束不存在、证据路径不存在等） | 改好参数再登记 |
| `end` | 0 | 结束了，没有要你看或跑不了的 | 把简报原样交给用户 |
| `end` | 2 | 结束了，有要你看或跑不了的 | 把简报原样交给用户，由用户定列出的项 |
| `end` | 3 | 没结束：有约束没登记、没有审视结论，或约束文件格式不对 | 补登记或审视，再 `end` |

## 原理

```mermaid
flowchart LR
    R[".agents/verify/<br/>一条约束一个目录"] --> S["av start<br/>执行编号 + 必跑、可选两组"]
    S --> B["必跑 static、test：<br/>required.py 一次跑完，<br/>拦下的修代码再整批重跑"]
    S --> E{"可选的每条：<br/>remove_when → update_when → skip_when"}
    B --> REC["av record<br/>结果 + 证据"]
    E -- 要跑 --> X["agent 跑检查，<br/>失败就修代码直到通过"]
    E -- 跳过 --> K["登记跳过和理由"]
    X --> REC
    K --> REC
    REC --> V["独立审视会话<br/>av review"]
    V --> END["av end"]
    END -- "3：有缺漏" --> REC
    END -- "0 / 2" --> U["简报交给用户"]
```

- 约束放在项目仓库里，是唯一可信来源。执行记录放在仓库外：`~/.local/state/agent-verify/<项目>/runs/<编号>/`（或 `$XDG_STATE_HOME` 下），里面是 `run.json`、只追加的 `log.jsonl`、`evidence/`、`report.txt`、`report.html`。同一仓库的各个 worktree 共用一个项目目录。
- 报告里的"约束改动"由 git 算出：`.agents/verify/` 和默认分支（`origin/HEAD`，退到 `main` 或 `master`）分叉点之间的差异，含未提交的改动；每条旁边是 agent 的 `--change` 说明，没有就写"（无）"。
- 审视是另一个只读会话，回答三个问题（约束和临时测试选得对不对、过程是否站得住、证据和登记对不对得上），并自己重跑最便宜的几条检查。一次小实验里，它把埋下的两个问题（假登记的"过"、被改松的检查）都指出了（各试 1 次）。

## 它会运行什么

- `av` 读 `.agents/verify/`，把执行记录写进它的状态目录，并运行只读的 `git` 命令（`rev-parse`、`status`、`merge-base`、`diff`、`remote get-url`），运行时去掉你的 `GIT_*` 环境变量、关掉 hook。它不上报任何数据，自己不发网络请求。
- 检查由 agent 跑，不由 `av` 跑：每条约束的 `command`，加上它的 `setup` 写的准备（构建、借模拟器）。要知道一条约束到底跑什么，读它的 `constraint.yaml` 和检查脚本。

## 常见问题

<details>
<summary><b><code>av</code> 会帮我跑检查、判断过没过吗？</b></summary>

不会。它记下 agent 报的结果，缺东西时不让结束，然后出报告。可信度来自完整的登记、证据、看得见的约束改动和独立审视，而不是 `av` 做判断。
</details>

<details>
<summary><b>怎么防止 agent 登记一个假的"过"？</b></summary>

`av` 防不了。审视会话核对每个"过"有没有对得上的证据，并自己重跑几条便宜的检查。精心伪造的日志仍可能骗过它。
</details>

<details>
<summary><b>为什么没有"失败"这种结果？</b></summary>

检查失败了，agent 就修代码再跑。反复修不过去又没有新思路，或者 agent 认为约束本身有问题，它会停下这一条交给你，而不是改松检查。
</details>

<details>
<summary><b>输出为什么是中文？</b></summary>

`av` 的提示、skill 和设计文档目前都用中文写。约束文件和你传进去的文字（理由、建议、说明）用什么语言都行。
</details>

<details>
<summary><b>要装样例项目的 iOS、Android 工具链吗？</b></summary>

只有跑它的设备类约束（`ui-test`、`e2e`）才要。`examples/multi-sample` 里的 `static`、`test` 约束需要 `node` 和 `ast-grep`；`av` 本身只需要 `git`。
</details>

## 参与贡献

欢迎提 issue 和 pull request。提交改动前：

- 在 `cli/` 里 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都要通过。
- 用刚编出的 `av`，按 [`skill/references/verify.md`](skill/references/verify.md) 对本仓库执行一次验证：`cli/target/debug/av --root . start`。`av end` 退出码要是 0 或 2，审视结论是"可信"。
- 改了 `skill/` 的，在 [`evals/evals.json`](evals/evals.json) 的相关场景上对比改前改后的行为；维护者用外部的 skill 评测运行器跑。
- 职责范围和硬约束见 [`AGENTS.md`](AGENTS.md)。

## 许可证

可任选 [Apache License, Version 2.0](LICENSE-APACHE) 或 [MIT license](LICENSE-MIT)。
