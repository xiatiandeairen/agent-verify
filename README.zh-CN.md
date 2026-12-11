<div align="center">

# agent-verify

**把项目必须守住的规则各配一个检查，每次交付前由写代码的 agent 逐条验证。**

agent 逐条跑规则，经 `av` 命令行登记每条的结果和证据；<br>
独立审视签字后，你拿到一屏简报，而不是一句"做完了，相信我"。

[![Version](https://img.shields.io/badge/version-0.1.0-2b7bb9)](cli/Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-CLI-orange?logo=rust)](cli/)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-d97757)](skill/SKILL.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#许可证)

[English](README.md) · 简体中文

[快速开始](#快速开始) · [用法](#用法) · [原理](#原理) · [常见问题](#常见问题) · [设计依据](docs/design.md)

</div>

<br>

```console
$ av end 1211-03 --html
可信｜要你决定 1｜过 3 跳过 3 跑不了 1｜临时测试 1｜规则改动 0

要你决定
  todo/add-at-end 跑不了：环境不满足：这次演示没有借模拟器

跳过
  todo/done-strikethrough：这次没有改动代码，没碰 apple/、android/
  todo/done-survives-restart：这次没有改动代码，没碰 apple/、android/
  todo/first-use：这次没有改动代码，没碰 apple/、android/

审视（可信）：规则和临时测试覆盖了这次执行；跳过理由和空改动一致；重跑 arch/logic-no-ui，结果一致
…/runs/1211-03/report.html
```

<sub>在 `examples/multi-sample` 上真实运行 `av` 的输出。三条便宜的检查真的跑了且都过；要设备的规则登记为跳过或跑不了；审视这一行是为这个样例手写的。</sub>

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

你把一个需求或 bug 交给写代码的 agent，它回来说"做完了"。有时确实做完了；有时它忘了你上周定的决定、悄悄改松了已经定下的东西，或者根本没跑那个能发现问题的测试。只写成文字让 agent 自查的规则靠不住：一次回放实验里 11 组只改对 2 组（见[设计依据](docs/design.md)）。agent-verify 把每条规则落成放在仓库里的检查，并让每次执行都留下你能核查的记录：

| 问题 | agent-verify 怎么做 |
| --- | --- |
| 规则只在聊天记录或提示词里，过后就忘 | 一条规则一个目录，放在仓库里（`.agents/verify/constraints/<领域>/<名字>/`）：规则、为什么、怎么查、什么时候跳过、更新或移除 |
| 检查悄悄失效，该拦的拦不住 | 每条规则带样例补丁，测检查本身；新增或修改规则时 agent 用样例测一遍 |
| agent 什么都没跑就说"都好了" | 每条现存规则都登记了结果、独立审视也写入了，`av end` 才出报告 |
| 跳过和改规则没人注意到 | 跳过必须写理由；规则的新增、修改、删除由 git 算出，和 agent 的说明一起列在报告里 |
| 要读完整个会话才知道能不能信 | 一屏文字简报：第一行是结论，下面只列要你决定的项，各附证据和建议；`--html` 出完整网页 |

边界：`av` 只是登记簿，不跑检查、不判断结果、不调用模型；检查由 agent 跑，判断由另一个审视会话做。规则从哪来、方案好不好、CI 怎么排，都不在范围内。

## 特性

- **规则跟着代码走。** 一条规则就是一个普通目录，里面是 `rule.yaml`、它自己的检查脚本和样例，和它守护的代码在同一个 PR 里评审。
- **九种检查手段。** `lint`、`compile`、`unit`、`integration`、`white-box`、`ui-test`、`e2e`、`script`、`human`；skill 告诉 agent 每种什么时候用、好的检查长什么样、用什么工具（[`skill/means/`](skill/means/common.md)）。
- **小改动成本低。** agent 只跑这次改动碰到的规则，其余登记跳过，理由你看得到。
- **没有"失败"这种结果。** 检查失败就修代码再跑；进报告的只有过、跳过、跑不了（环境不满足或检查本身有错）、要你看。
- **内置独立审视。** 另一个只读会话回放登记、证据和规则改动，挑几条便宜的检查自己重跑；没有它的结论，执行不能结束。
- **证据留存。** 用 `--evidence` 交的日志和截图会复制进执行记录，网页报告直接内嵌。

## 快速开始

```bash
git clone https://github.com/xiatiandeairen/agent-verify
cd agent-verify
cargo install --path cli                          # 把 av 装到 PATH
ln -s "$PWD/skill" ~/.claude/skills/agent-verify  # 给 Claude Code 装上 skill
```

然后在你的项目里用 Claude Code，说一条规则（"网页端的列表逻辑不许碰 DOM，定成规则"），或者要求交付前验证（"交付前验证一下"）。第一次它会建好 `.agents/verify/`，之后每次交付都以 `av end` 的简报收尾。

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

skill（`skill/`）只有 Markdown：[`SKILL.md`](skill/SKILL.md)，加上怎么落地规则（[`land.md`](skill/land.md)）、怎么执行、审视和交付（[`run.md`](skill/run.md)），以及每种检查手段一个文件（[`means/`](skill/means/common.md)）。它自己不运行任何东西，也不安装 `av`；找不到 `av` 时，它让 agent 请你运行 `cargo install --path cli`。Claude Code 以外的 agent，把它指向 `skill/SKILL.md` 即可，例如在 `AGENTS.md` 里引用。

## 用法

这些命令由 agent 调用；你主要读最后的简报。

```bash
av start                                                  # 新的执行编号 + 每条规则的手段、命令和条件
av record <编号> <规则> --pass --evidence check.log        # 过，附日志作证据
av record <编号> <规则>... --skip "<理由>"                 # 跳过；多条可以共用一个理由
av record <编号> <规则> --look --advice "<建议>"           # 要人看（human 规则，或 agent 判断不了的）
av record <编号> <规则> --error "<是什么、为什么>"          # 跑不了：环境不满足或检查本身有错
av record <编号> --temp "<验了什么、结果>"                 # 只这次有意义的临时测试，不是规则
av record <编号> --change <规则> "<改了什么、为什么>"       # agent 改了或删了某条规则
av review <编号> <可信|部分可信|不可信> "<说明>"            # 审视结论
av end <编号> [--html]                                    # 核对完整性，出简报
```

`av` 从当前目录往上找 `.agents/verify/`；`--root <目录>` 可以指到别处。同一条规则再登记一次会覆盖之前的结果，报告里写明登记了几次。

### 一条规则

一条规则一个目录，目录路径就是 id。`examples/multi-sample/.agents/verify/constraints/todo/open-count/rule.yaml`：

```yaml
rule: 网页端的未完成计数（web/todo.mjs 的 openCount）：等于未完成的条数，已完成的不算，全部完成时是 0
why: REQUIREMENTS.md 的 R6：列表上方的 "N items" 直接显示这个数，用户靠它知道还剩几件事
type: unit
command: sh .agents/verify/constraints/todo/open-count/check.sh
skip_when: 这次改动没碰 web/
update_when: REQUIREMENTS.md 的 R6 改了计数口径
```

`rule`、`why`、`type` 必填；`command`、`setup`、`skip_when`、`update_when`、`remove_when`、`gaps`、`existing` 可选。检查退出码 0 表示过、1 表示拦、其余表示检查本身出错。样例补丁放在 `samples/`，命名 `<维度>.<期望>.<说明>.patch`。完整格式见 [`skill/land.md`](skill/land.md)。

### 输出

`av start` 列出 agent 要逐条过的规则（`examples/multi-sample` 上的真实执行，只留两条）：

```console
$ av start
执行 1211-01｜代码 076fa4f｜7 条规则

arch/logic-no-ui（lint）
  command: sh .agents/verify/constraints/arch/logic-no-ui/check.sh
  skip_when: 这次改动没碰 apple/Core/、web/、android/src/
  update_when: 新增一端，或界面层换了位置

todo/add-at-end（ui-test）
  command: sh .agents/verify/constraints/todo/add-at-end/check.sh
  setup: 机器接电源、开盖不休眠；检查脚本自己构建两端 App、经 aq 同时借 iOS 模拟器和 Android 模拟器，单次约 200～330 秒
  …
```

没登记完就想结束，会被拒绝：

```console
$ av end 1211-01
还有 7 条规则没登记结果，没有结束：
  apple/core-no-force-unwrap
  arch/logic-no-ui
  …
```

结束后的简报就是本页顶部的样例。

### 退出码

| 命令 | 退出码 | 含义 | 下一步 |
| --- | --- | --- | --- |
| `start` | 0 | 开始了 | 按清单逐条判断 |
| `start` | 3 | 规则文件格式不对（列出全部问题），什么也没建 | 修好规则文件再 `start` |
| `record`、`review` | 0 | 记下了 | 继续 |
| `record`、`review` | 3 | 不收，什么也没记（编号不存在或已结束、理由为空、`--look` 没带 `--advice`、规则不存在、证据路径不存在等） | 改好参数再登记 |
| `end` | 0 | 结束了，没有要你看或跑不了的 | 把简报原样交给用户 |
| `end` | 2 | 结束了，有要你看或跑不了的 | 把简报原样交给用户，由用户定列出的项 |
| `end` | 3 | 没结束：有规则没登记、没有审视结论，或规则文件格式不对 | 补登记或审视，再 `end` |

## 原理

```mermaid
flowchart LR
    R[".agents/verify/<br/>一条规则一个目录"] --> S["av start<br/>执行编号 + 规则清单"]
    S --> E{"每条规则：<br/>remove_when → update_when → skip_when"}
    E -- 要跑 --> X["agent 跑检查，<br/>失败就修代码直到通过"]
    E -- 跳过 --> K["登记跳过和理由"]
    X --> REC["av record<br/>结果 + 证据"]
    K --> REC
    REC --> V["独立审视会话<br/>av review"]
    V --> END["av end"]
    END -- "3：有缺漏" --> REC
    END -- "0 / 2" --> U["简报交给用户"]
```

- 规则放在项目仓库里，是唯一可信来源。执行记录放在仓库外：`~/.local/state/agent-verify/<项目>/runs/<编号>/`（或 `$XDG_STATE_HOME` 下），里面是 `run.json`、只追加的 `log.jsonl`、`evidence/`、`report.txt`、`report.html`。同一仓库的各个 worktree 共用一个项目目录。
- 报告里的"规则改动"由 git 算出：`.agents/verify/` 和默认分支（`origin/HEAD`，退到 `main` 或 `master`）分叉点之间的差异，含未提交的改动；每条旁边是 agent 的 `--change` 说明，没有就写"（无）"。
- 审视是另一个只读会话，回答三个问题（规则和临时测试选得对不对、过程是否站得住、证据和登记对不对得上），并自己重跑最便宜的几条检查。一次小实验里，它把埋下的两个问题（假登记的"过"、被改松的检查）都指出了（各试 1 次，见[设计依据](docs/design.md)）。
- 设计、决定和理由见 [`docs/design.md`](docs/design.md)。

## 它会运行什么

- `av` 读 `.agents/verify/`，把执行记录写进它的状态目录，并运行只读的 `git` 命令（`rev-parse`、`status`、`merge-base`、`diff`、`remote get-url`），运行时去掉你的 `GIT_*` 环境变量、关掉 hook。它不上报任何数据，自己不发网络请求。
- 检查由 agent 跑，不由 `av` 跑：每条规则的 `command`，加上它的 `setup` 写的准备（构建、借模拟器）。要知道一条规则到底跑什么，读它的 `rule.yaml` 和检查脚本。

## 常见问题

<details>
<summary><b><code>av</code> 会帮我跑检查、判断过没过吗？</b></summary>

不会。它记下 agent 报的结果，缺东西时不让结束，然后出报告。可信度来自完整的登记、证据、看得见的规则改动和独立审视，而不是 `av` 做判断。
</details>

<details>
<summary><b>怎么防止 agent 登记一个假的"过"？</b></summary>

`av` 防不了。审视会话核对每个"过"有没有对得上的证据，并自己重跑几条便宜的检查。精心伪造的日志仍可能骗过它，这个风险写在[设计依据](docs/design.md)里。
</details>

<details>
<summary><b>为什么没有"失败"这种结果？</b></summary>

检查失败了，agent 就修代码再跑。反复修不过去又没有新思路，或者 agent 认为规则本身有问题，它会停下这一条交给你，而不是改松检查。
</details>

<details>
<summary><b>输出为什么是中文？</b></summary>

`av` 的提示、skill 和设计文档目前都用中文写。规则文件和你传进去的文字（理由、建议、说明）用什么语言都行。
</details>

<details>
<summary><b>要装样例项目的 iOS、Android 工具链吗？</b></summary>

只有跑它的设备类规则（`ui-test`、`e2e`）才要。`examples/multi-sample` 里的 `lint`、`unit` 规则需要 `node` 和 `ast-grep`；`av` 本身只需要 `git`。
</details>

## 参与贡献

欢迎提 issue 和 pull request。提交改动前：

- 在 `cli/` 里 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都要通过。
- 用刚编出的 `av`，按 [`skill/run.md`](skill/run.md) 对本仓库执行一次验证：`cli/target/debug/av --root . start`。`av end` 退出码要是 0 或 2，审视结论是"可信"。
- 改了 `skill/` 的，用 [`skill-evals/run.sh`](skill-evals/README.md) 在相关场景上对比改前改后的行为。
- 硬约束见 [`AGENTS.md`](AGENTS.md)，范围和决定见 [`docs/design.md`](docs/design.md)。

## 许可证

可任选 [Apache License, Version 2.0](LICENSE-APACHE) 或 [MIT license](LICENSE-MIT)。
