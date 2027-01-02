<div align="center">

# agent-verify

**让 AI agent 拿出证据证明做完了：项目必须守住的约束各配一个检查，每次交付前逐条验证。**

agent 逐条跑约束，经 `av` 命令行登记每条的结果和证据；<br>
独立审视签字后，你拿到一屏简报，而不是一句"做完了，相信我"。

[![Release](https://img.shields.io/github/v/release/xiatiandeairen/agent-verify?color=2b7bb9)](https://github.com/xiatiandeairen/agent-verify/releases)
[![Rust](https://img.shields.io/badge/rust-CLI-orange?logo=rust)](cli/)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-d97757)](skill/SKILL.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#许可证)

[English](README.md) · 简体中文

[快速开始](#快速开始) · [用法](#用法) · [原理](#原理) · [常见问题](#常见问题)

</div>

<br>

```console
$ av end 1224-01 --title "网页端能存下 1000 条待办"
可信｜网页端能存下 1000 条待办
等你定 1 件｜没验证 1 处｜10 条约束：过 3、跑不了 1、跳过 6｜证据不全 1 项

等你定 1 件
1. 跑不了：iOS 和 Android 界面上输入标题点 Add：这一条出现在列表末尾…（todo/add-at-end）
   环境不满足：这次演示没有借模拟器。
   建议合入前借一台补跑

没验证 1 处
- iOS、Android 真机上存 1000 条；现在靠：只有网页端的自动测试

说法和证据 1 项
T1 网页端存 1000 条后重新读取，一条不少、顺序不变
   - 读回 1000 条，顺序和存入时一致 → reload-1000.txt
   - 手机浏览器上滚动不卡 → 没留证据

长期约束 10 条
机器自动判的都过：static 2、test 1
跳过 6 条
- Apple 界面层（apple/Shared/）只负责展示和把用户操作转给…（arch/ui-no-list-rules）：这次没有改动代码
- 列表里一条未完成的 milk，在 iOS、macOS、网页…（todo/done-strikethrough）：这次没有改动代码
- iOS 端依次添加两条、只点第一条的 Done、重启 App…（todo/done-survives-restart）：这次没有改动代码
- iOS 上第一次打开 App（数据已清空）…（todo/first-use）：这次没有改动代码
- iOS 列表里 milk、eggs 都未完成，点 milk 那一行的 Done…（ui/row-done-intent）：这次没有改动代码
- iOS 列表里 milk 已完成、eggs 和一条长标题未完成，浅色和深色下…（ui/row-done-look）：这次没有改动代码

审视：可信
  约束和临时测试覆盖了这次执行；重跑 arch/logic-no-ui，结果一致；滚动不卡只有一句话，没有证据

网页：file://…/runs/1224-01/report.html
```

<sub>在 `examples/multi-sample` 上真实运行 `av` 的输出。三条便宜的检查和 1000 条那步真的跑了且都过；"滚动不卡"故意没留证据，给你看报告怎么显示；要设备的约束登记为跳过或跑不了；审视那段是为这个样例手写的。这是 `av` 照登记出的原样；网页版交付前由 agent 再处理：把等你定的事放到最前面，每一步下面摘出证明它的那几行。</sub>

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
| 约束只在聊天记录或提示词里，过后就忘 | 一条约束一个目录，放在仓库里：要求、为什么、怎么查、什么时候跳过、更新或删除；由 `av` 存取，agent 不用懂文件格式 |
| 检查悄悄失效，该拦的拦不住 | 新增或修改约束时，用应拦的和应过的样例测检查本身：`static` 留独立的小文件；`test`、`render`、`device-flow` 留一份"改坏什么"的清单，在副本里照着改；`spec-review`、`e2e`、`human` 由不知道答案的 agent 来判 |
| agent 什么都没跑就说"都好了" | 每条现存约束都登记了结果、独立审视也写入了，`av end` 才出报告 |
| 跳过和改约束没人注意到 | 跳过必须写理由；约束的新增、修改、删除由 git 算出，和 agent 的说明一起列在报告里 |
| 要读完整个会话才知道能不能信 | `av` 照登记的原样出报告：终端里是文字版，网页版单栏排版，窄窗口里也读得了。交付前 agent 处理网页：等你定的事和为什么是这个结论放在最前面，没验证的按你要做什么分开，每一步下面是证明它的那几行原文。登记过的一项不少，没留证据的一眼看得出来 |

边界：`av` 只是登记簿，不跑检查、不判断结果、不调用模型；检查和 `spec-review`、`e2e` 的判定由 agent 做，另一个审视会话复核。约束从哪来、方案好不好、CI 怎么排，都不在范围内。

## 特性

- **约束跟着代码走。** 一条约束就是一个普通目录，里面是要求、它自己的检查脚本和样例，和它守护的代码在同一个 PR 里评审。
- **照着提问写约束。** `av set` 按类型问该答的，答错了当场说怎么改；修改只写要改的项，别的行原样不动。
- **七种检查手段。** `static`、`test`、`render`、`device-flow`、`spec-review`、`e2e`、`human`；skill 告诉 agent 每种什么时候用、好的检查长什么样、用什么工具（[`skill/references/means/`](skill/references/means/common.md)）。
- **现成的约束。** [模板库](skill/library/README.md)里是很多项目都要守的几件事：模块依赖和写下的表一致（Tuist、Cargo、SwiftPM、Gradle、TypeScript）、模块职责、对外接口、状态定义、敏感内容不进日志和别的出口（脚本支持 Swift、Objective-C）、skill 和命令行工具一致。agent 挑合适的提议，你同意后复制进项目，之后随你改。
- **不开 App 就能看页面。** `render` 在 iOS 项目的单元测试里画出真实页面：一张图、每个视图实际用的字体和颜色、点一下之后变了什么（[`means/render.md`](skill/references/means/render.md)）。
- **对着设计做界面。** 另一个 skill `/agent-verify-ui`，只有你能启动：agent 照着设计改，边改边看真实画面，交付时每处差别都有交代（[`skill-ui/SKILL.md`](skill-ui/SKILL.md)）。
- **小改动成本低。** 便宜的（`static`、`test`）一次批量跑完；贵的只跑这次改动碰到的，其余登记跳过，理由你看得到。
- **"复现不了"不算完。** 接口报错、过期、断网这类正常操作到不了的状态，agent 在临时副本里造出来再验，并写明哪段是模拟的。
- **没有"失败"这种结果。** 检查失败就修代码再跑；进报告的只有过、跳过、跑不了（环境不满足或检查本身有错）、要你看。
- **内置独立审视。** 另一个只读会话回放登记、证据和约束改动，挑几条便宜的检查自己重跑；没有它的结论，执行不能结束。
- **说法旁边就是证据。** agent 一步一条写看到了什么，旁边放证明它的截图或日志。没有证据照样能登记，报告里显示"没留证据"，空文件也标出来。`av` 把图放在对应的步骤下面、每个文件给出链接；日志里哪几行证明这一步是判断，所以由 agent 事后带着行号摘进网页，审视的 agent 核对网页和登记的是否一致。证据够不够由审视的 agent 判，撑不起说法的标在那一项旁边。网页引用旁边 `evidence/` 里的文件，要发给别人时连这个目录一起发。

## 快速开始

```bash
brew install xiatiandeairen/tap/agent-verify      # macOS；把 av 装到 PATH，不用装 Rust
```

然后在 Claude Code 里：

```text
/plugin install agent-verify --marketplace xiatiandeairen/agent-verify
```

装好后在你的项目里说一条约束（"网页端的列表逻辑不许碰 DOM，定成约束"），或者要求交付前验证（"交付前验证一下"）。第一次它会先接入：盘出项目的承诺、写好编译和测试的入口；之后每次交付都以 `av end` 的简报为准。

你说中文，进度行和两份报告就是中文；说英文就是英文。

想先在现成的项目上看一眼：克隆仓库，`cd examples/multi-sample && av start`。

## 安装

### 环境要求

- macOS 可以直接装编好的 `av`；其他系统用 Rust 工具链编译。项目不用 `git` 也行，只是报告里没有代码版本和约束改动，并会写明原因
- 能读 skill、能跑 shell 命令的写代码 agent；skill 和它的场景评测针对 Claude Code
- 你自己的检查要用的工具（lint、测试框架、模拟器）。`av` 本身一个都不需要。

### `av` 命令

macOS 上装编好的，Apple 芯片和 Intel 通用：

```bash
brew install xiatiandeairen/tap/agent-verify
```

其他系统用 Rust 编译，在克隆下来的仓库里 `cargo install --path cli`，或者直接从 GitHub 装：

```bash
cargo install --git https://github.com/xiatiandeairen/agent-verify
```

想编译某个发布版，而不是最新提交，加上 `--tag v<版本>`。`av` 和 skill 要来自同一个版本，更新时两样一起更新。

### skill

在 Claude Code 里装成插件，两个 skill 都带上：

```text
/plugin install agent-verify --marketplace xiatiandeairen/agent-verify
```

需要 Claude Code 2.1.275 或更新。更早的版本先 `/plugin marketplace add xiatiandeairen/agent-verify`，再 `/plugin install agent-verify@agent-verify`。没装 `av` 时，插件会告诉 agent 怎么装。

或者从克隆的仓库软链，跟着工作区走：

```bash
mkdir -p ~/.claude/skills
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
ln -s "$PWD/skill-ui" ~/.claude/skills/agent-verify-ui   # 可选
```

skill（`skill/`）是 Markdown 加几个脚本：[`SKILL.md`](skill/SKILL.md)，每一步一个文件：接入（[`onboard.md`](skill/references/onboard.md)）、定去处（[`decide.md`](skill/references/decide.md)）、写约束和检查（[`write.md`](skill/references/write.md)）、跑和登记（[`run.md`](skill/references/run.md)）、审视和报告（[`report.md`](skill/references/report.md)），每种检查手段一个文件（[`means/`](skill/references/means/common.md)）；以及批量脚本 [`scripts/required.py`](skill/scripts/required.py)（只用 Python 标准库），一次跑完全部 `static`、`test` 约束；还有[模板库](skill/library/README.md)，里面的检查可能要用到所在项目的工具（`ast-grep`、构建工具或 `npx`）。它不安装 `av`。Claude Code 以外的 agent，把它指向 `skill/SKILL.md` 即可，例如在 `AGENTS.md` 里引用。

`skill-ui/` 是一个 Markdown 文件，用来照着设计新做或修改一个页面。它不会自己启动，要输入 `/agent-verify-ui`。装了 agent-verify 时用它的 `render` 看画面，没装就看运行中的 App。

## 用法

这些命令由 agent 调用；你主要读最后的简报。

```bash
av list                                       # 全部约束；--json 给批量脚本用
av projects                                   # 跑过验证的全部项目和最近的结果；--json 给别的程序用
av set <约束> [--type <类型>]                  # 看一条约束；新建时看要回答什么。加 --fill 从标准输入保存
av sample <约束> [--block|--pass "<说明>"]     # 看样例和怎么跑，或加一个应拦、应过的样例
av remove <约束>                              # 删掉一条约束

av start [--lang en]                          # 新的执行编号；必跑的给一条批量命令，可选的逐条列出要做什么；--lang en：给你看的用英文
python3 -I <skill>/scripts/required.py --root . --run <编号>   # 编译、测试和全部必跑约束一次跑完，逐条给结论
av record <编号> <约束>... --pass|--skip|--look|--error …       # 登记结果：过、跳过、要用户看、跑不了
av record <编号> --temp "<验了什么、结果>"      # 只这次有意义的临时测试
  … --step "<看到了什么>" [证据路径]              # 跟在上面两种后面，一步一条；没有证据就不写路径
av record <编号> --gap "<没验证什么>" "<现在靠什么>"   # 这次没验证到的
av record <编号> --change <约束> "<为什么>"     # 这次改了或删了某条约束
av review <编号> <可信|部分可信|不可信> "<说明>" # 审视结论；--doubt <哪一项> "<哪里对不上>" 逐项指出
av end <编号> --title "<这次做成了什么>"        # 核对完整性，出文字报告和网页，网页再由 agent 处理
```

每个命令的输出都写了下一步，完整写法见 `av --help`。`av` 从当前目录往上找 `.agents/verify/`；`--root <目录>` 可以指到别处。同一条约束再登记一次会覆盖之前的结果，报告里写明登记了几次。

### 一条约束

一条约束一个目录：`.agents/verify/constraints/<领域>/<名字>/`，路径就是 id。平时用 `av set` 看和改：

```console
$ av set todo/open-count
todo/open-count（test）

要求：网页端的未完成计数（web/todo.mjs 的 openCount）：等于未完成的条数，已完成的不算，全部完成时是 0
为什么：REQUIREMENTS.md 的 R6：列表上方的 "N items" 直接显示这个数，用户靠它知道还剩几件事
测试：av_todo_open_count_skips_done_items
该更新：REQUIREMENTS.md 的 R6 改了计数口径

没写的：
该删除（可选）：出现什么改动，说明不用再守它
拦不住的（必答）：哪些违反发现不了，一行一条，每条以「- 」开头；没找到的，写查过哪些改法
…
```

每种类型要回答的不一样，`av set <约束> --type <类型>` 会列出来：

| | `static` | `test` | `render` | `device-flow` | `spec-review` | `e2e` | `human` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 要求、为什么 | 必答 | 必答 | 必答 | 必答 | 必答 | 必答 | 必答 |
| 检查命令 | 可选 | — | 可选 | 可选 | — | — | — |
| 测试 | — | 必答 | — | — | — | — | — |
| 造场景 | — | — | 必答 | 可选 | — | 可选 | 可选 |
| 可跳过 | — | — | 可选 | 可选 | 必答 | 可选 | 可选 |
| 该更新、该删除 | 可选 | 可选 | 可选 | 可选 | 可选 | 可选 | 可选 |
| 拦不住的 | 必答 | 必答 | 必答 | 必答 | 必答 | 必答 | 必答 |
| 现存违规 | 可选 | — | — | — | — | — | — |

以前存下、没写"拦不住的"的约束照常能跑，下次用 `av set` 修改时才要补上。

评审 PR 时看到的是 `constraint.yaml`：上面各行依次对应 `constraint`、`why`、`command`、`tests`、`setup`、`skip_when`、`update_when`、`remove_when`、`gaps`、`existing`，类型是 `type`。不写检查命令时，跑约束自己目录里的 `check.sh`：退出码 0 表示过、1 表示拦、其余表示检查本身出错。`render` 不写检查命令就没有脚本，由 agent 看渲染出来的图和数据判。项目怎么编译和测试写在 `.agents/verify/tests.sh`，打印 `record=<路径> format=<xcresult|junit|cargo-text>`，批量脚本读这份记录核对点名的测试。

#### 从旧版迁移

`av start`、`av list` 会列出每一处不符合现在格式的地方，用 `av set <约束> --fill` 改，不用手改文件。没写过"拦不住的"，改的时候一起补上，否则存不了：

- `static`、`test` 每次都跑，不再接受 `skip_when`：写 `可跳过：`（空）删掉。
- `spec-review`、`e2e`、`human` 不再接受 `command`：写 `检查命令：`（空）删掉。
- 旧的 `test` 约束带 `command`：把它点名的测试改名成 `av_…`，写进"测试"，删掉命令和检查脚本，项目里加一个 `.agents/verify/tests.sh`（例子见 `examples/multi-sample/.agents/verify/tests.sh`）。
- 更早的十种类型：`lint`、`compile`、`script` 改成 `static`（`av set <约束> --type static` 会列出还要答什么），`unit`、`integration`、`white-box` 改成 `test`。
- `ui-test` 改名为 `device-flow`，旧名会报错：同样用 `av set <约束> --type device-flow`。
- 旧样例照样能读；新样例命名是 `<block|pass>.<说明>`。

### 输出

`av start` 把约束分成必跑和可选（`examples/multi-sample` 上的真实执行，可选只留一条）：

```console
$ av start
执行 1222-01｜代码 a2c7a64 + 未提交改动｜8 条约束
进度，换阶段时原样发给用户，后面接一句正在做什么：
  ✓ 开始 ▸ 必跑 0/3 · 可选 0/5 · 临时测试 · 审视 · 交付

必跑 3 条：static 2、test 1（名单共 1 个测试）
  一次跑完：python3 -I <skill>/scripts/required.py --root '…/examples/multi-sample' --run 1222-01（<skill> 换成 agent-verify skill 的目录）

可选 5 条：每条都要登记，不能不管。先对照这次改动看：
  …

arch/ui-no-list-rules（spec-review）
  要求：Apple 界面层（apple/Shared/）只负责展示和把用户操作转给 TodoStore：…
  为什么：列表规则四端各写一份，靠 Core 的单元测试保证一致；界面层另写一份就绕开了这些测试，四端会悄悄分叉
  可跳过：这次改动没碰 apple/Shared/
  该更新：列表规则不再由 TodoStore 提供，或界面层换了位置
  照做：拿要求逐句对照这次的 diff，判每句有没有被违反；证据是逐句的判断和依据
  登记：av record 1222-01 arch/ui-no-list-rules <四选一>
  …
```

没登记完就想结束，会被拒绝：

```console
$ av end 1222-01
还有 8 条约束没登记结果，没有结束：
  apple/core-no-force-unwrap
  arch/logic-no-ui
  …
做完一条登记一条；每条的内容看 av set <约束>，登记写法看 av record --help
```

结束后的简报就是本页顶部的样例。

### 退出码

| 命令 | 退出码 | 含义 | 下一步 |
| --- | --- | --- | --- |
| `start` | 0 | 开始了 | 必跑的跑那条批量命令，可选的逐条判断 |
| `start` | 3 | 约束文件格式不对（列出全部问题），什么也没建 | 修好约束文件再 `start` |
| `list`、`set`、`sample`、`remove` | 0 | 列出、保存或删掉了 | 照输出里的下一步 |
| `list`、`set`、`sample`、`remove` | 3 | 格式或答案不对，什么也没改 | 照输出改好再来 |
| `record`、`review` | 0 | 记下了 | 继续 |
| `record`、`review` | 3 | 不收，什么也没记（编号不存在或已结束、理由为空、`--look` 没带 `--advice`、约束不存在、证据路径不存在等） | 改好参数再登记 |
| `end` | 0 | 结束了，没有要你看或跑不了的 | 按简报向用户交付 |
| `end` | 2 | 结束了，有要你看或跑不了的 | 按简报向用户交付，由用户定列出的项 |
| `end` | 3 | 没结束：有约束没登记、没有审视结论，或约束文件格式不对 | 补登记或审视，再 `end` |

## 原理

```mermaid
flowchart LR
    R[".agents/verify/<br/>一条约束一个目录"] --> S["av start<br/>执行编号 + 必跑、可选两组"]
    S --> B["必跑 static、test：<br/>required.py 一次跑完，<br/>拦下的修代码再整批重跑"]
    S --> E{"可选的每条：<br/>该删除 → 该更新 → 可跳过"}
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

- 约束放在项目仓库里，是唯一可信来源。执行记录放在仓库外：`~/.local/state/agent-verify/<项目>/runs/<编号>/`（或 `$XDG_STATE_HOME` 下），里面是 `run.json`、只追加的 `log.jsonl`、`evidence/`、`report.txt`、`report.html`，以及 `report.recorded.html`（`av` 出的原样，agent 处理之前的那份）。同一仓库的各个 worktree 共用一个项目目录；没有 git 时按项目路径区分。
- 报告里的"约束改动"由 git 算出：`.agents/verify/` 和默认分支（`origin/HEAD`，退到 `main` 或 `master`）分叉点之间的差异，含未提交的改动；要求变了就列出原来和现在的写法；每条附 agent 用 `--change` 写的原因，没有就写"没写"。对比不了时（没有 git、取不到默认分支、git 出错），报告写"没法对比"和原因。
- 审视是另一个只读会话，回答三个问题（约束和临时测试选得对不对、过程是否站得住、证据和登记对不对得上），并自己重跑最便宜的几条检查。一次小实验里，它把埋下的两个问题（假登记的"过"、被改松的检查）都指出了（各试 1 次）。

## 它会运行什么

- `av` 读 `.agents/verify/`；`av set`、`sample`、`remove` 在里面写入或删除约束，`remove` 直接删，不管有没有提交。它把执行记录写进它的状态目录；在 git 仓库里还会运行只读的 `git` 命令（`rev-parse`、`status`、`merge-base`、`diff`、`remote get-url`），运行时去掉你的 `GIT_*` 环境变量。它不上报任何数据，自己不发网络请求。
- 检查由 agent 跑，不由 `av` 跑：项目的测试入口、每条约束的检查命令，加上它"造场景"里写的准备（构建、借模拟器、在临时副本里改输入）。要知道一条约束到底跑什么，看 `av set <约束>` 和它的检查脚本。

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
<summary><b>输出是什么语言？</b></summary>

给你看的（进度行、文字报告和网页）有中文和英文，agent 按你说的语言选。只给 agent 看的仍是中文：skill、`av --help`、`av` 打印的提示和下一步；设计文档也是。约束文件和你传进去的文字（理由、建议、说明）用什么语言都行。
</details>

<details>
<summary><b>要装样例项目的 iOS、Android 工具链吗？</b></summary>

只有跑它的设备类约束（`render`、`device-flow`、`e2e`）才要。`examples/multi-sample` 里的 `static`、`test` 约束需要 `node` 和 `ast-grep`；`av` 本身不需要别的。
</details>

## 参与贡献

欢迎提 issue 和 pull request。提交改动前：

- 在 `cli/` 里 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都要通过。
- 用刚编出的 `av`，按 [`skill/references/run.md`](skill/references/run.md) 和 [`report.md`](skill/references/report.md) 对本仓库执行一次验证：`cli/target/debug/av --root . start`。`av end` 退出码要是 0 或 2，审视结论是"可信"。
- 改了 `skill/` 的，在 [`evals/evals.json`](evals/evals.json) 的相关场景上对比改前改后的行为；维护者用外部的 skill 评测运行器跑。
- 职责范围和硬约束见 [`AGENTS.md`](AGENTS.md)。

版本号怎么定、怎么发布见 [RELEASING.md](RELEASING.md)。

## 许可证

可任选 [Apache License, Version 2.0](LICENSE-APACHE) 或 [MIT license](LICENSE-MIT)。
