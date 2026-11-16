---
name: agent-verify
description: 用例驱动的验证：接到需求或修 bug 要决定测什么、怎么测、怎么交验收时使用；也用于提交被 agent-verify 拦下、要改或删已登记用例、用模拟器跑端到端流程、给用户出验收报告时。
---

# agent-verify · 用例驱动的验证

项目的质量凭证是 `cases/*.yaml` 里登记的用例，每条用例由带 `case:` 标签的测试守护，并证明过自己在改动前的代码上会失败。单元测试分两类：守需求约定的登记为 `contract`，其余是临时测试，放 Scratch 目录，失败就删。

下面每条写成"情形：效果"。命令写法以 `agent-verify --help` 为准。

## 一个需求的流程

0. 开工前：`git config core.hooksPath` 不含 `agent-verify-hooks` 时，先在仓库里运行 `agent-verify hooks install`。
1. 列清单：用户在开工前看到一屏要测什么。
   - 每条要守的行为在 `cases/<领域>.yaml` 登记一条用例，`status: proposed`，写清 `intent`（守护什么行为）、`layer`、`requirement`。
   - 层级按 [layers.md](layers.md) 选；用户能观察到的结果标 `acceptance: true`，通常不超过 5 条。
   - 边界和错误情况由另一个 agent 补一遍，不由写实现的 agent 自己补。
   - 用户只确认 acceptance 用例；确认后改为 `active`。实现细节层的用例不打扰用户。
2. 先红：每条新用例在实现前证明能抓到问题。
   - 写好测试（标签见下），运行 `agent-verify red <编号>`，它在改动前的代码上必须失败。
   - 修 bug 时按原复现路径写测试；在改动前就通过的测试抓不到问题，换写法，不放宽断言。
   - 实现已经提交过时，用 `--base <修复前的提交>`。
   - 测新接口时，测试在旧代码上编译不过，只能得到弱证据。要强证据：先提交接口的空实现（签名在、行为不对），再用 `--base <空实现提交>` 红过。
   - "某样东西不能出现"这类要求，单独断言"不可见"在旧代码上也会通过。把它和会变化的正向断言放进同一流程（先断言出现，再操作，再断言消失），红过证明的是整条流程。
3. 实现：临时测试随手写在 Scratch 目录里，不挂标签，不登记。
4. 运行：`agent-verify run` 跑全部 active 用例，全绿才算完成；编译、模拟器、设备都经 aq 排队，不自己开模拟器。
5. 提交：hook 拦下的问题按提示修，不绕过（不用 `--no-verify`）。
6. 验收：用 `agent-verify report` 的简要版回复用户；用户要细节时加 `--detail`，给出 HTML 路径。写法见 [acceptance.md](acceptance.md)。

## 标签

- XCTest / Swift Testing：测试函数正上方 `// case: CASE-ORDER-7`，可写多个编号，用逗号分隔。
- 端到端流程：流程文件头部 `# case: CASE-ORDER-8`。
- 其他语言：测试文件里一行 `# case:` 或 `// case:`，用例里写 `cmd` 指明怎么运行。
- 登记表不写测试路径；测试挪位置、改名，只要标签还在就不用动登记表。

## 改已登记的用例

- 改断言、删测试、改 intent、改状态，都算改约定：提交信息加 `Case-Change: <编号> <理由>`，理由写需求怎么变了，并在合并前请独立 reviewer 确认。
- 不能为了让实现通过而改用例；测试失败先当作实现有错。
- 测试改过后要重新 `red`。
- 要跳过一条用例：改为 `status: quarantined` 并写 `until: YYYY-MM-DD`，到期前修好或删除。

## 端到端测试和驱动

真的去操作 App 的情形和步骤见 [e2e-driver.md](e2e-driver.md)。

## 提交被拦时

| 规则 | 意思 | 怎么处理 |
|---|---|---|
| SCHEMA | 登记表格式错 | 按提示补字段 |
| R1 | 测试没有标签 | 登记并加标签，或移进 Scratch |
| R2 | 标签编号未登记，或临时测试挂了标签 | 登记或改正编号 |
| R3 | active 用例缺有效的红过记录 | `agent-verify red <编号>` |
| R4 | 改了已登记用例没写理由 | 加 `Case-Change:` 行 |
| R5 | 跳过的测试没隔离，或隔离没写到期日 | 改为 quarantined 并写 until |
