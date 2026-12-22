---
name: agent-verify
description: 把用户要长期守的约束落成项目里的检查，交付前逐条执行、用 av 登记结果和证据并出报告。用于：做完需求、修完 bug 或重构后，交付前的验证；接入项目。
---

# agent-verify

约束是项目要长期守住的一条要求，一条一个目录：`.agents/verify/constraints/<领域>/<名字>/`。
检查由你跑，`av` 只登记、不判断。开始前先跑 `av --help`：命令、登记写法、退出码都以它为准。

## 场景

| 场景 | 读 |
|---|---|
| 交付前验证：做完需求、修完 bug 或重构 | [verify.md](references/verify.md) |
| 接入项目：项目还没有 `.agents/verify/`，或用户要把项目现有要求整体转成约束 | [onboard.md](references/onboard.md) |

- 两个场景写约束时都读 [constraint.md](references/constraint.md)。
- 选手段、写检查时读手段文件：[common](references/means/common.md)（所有手段共用）、[static](references/means/static.md)、[test](references/means/test.md)、[ui-test](references/means/ui-test.md)、[e2e](references/means/e2e.md)、[spec-review](references/means/spec-review.md)、[human](references/means/human.md)。
- `static`、`test` 由 [scripts/required.py](scripts/required.py) 一次跑完、逐条给结论（见 verify.md「必跑」）。

## 自己改

约束 → 样例 → 检查：样例是约束的例子，检查照样例实现；有分歧时下游迁就上游，上游有错先问用户。

| 情形 | 改 | 保持原样 |
|---|---|---|
| 检查跑失败 | 代码，改到通过 | 约束、样例、检查 |
| 样例和检查对不上 | 检查 | 约束、样例 |
| 检查不稳定（同样的代码结果不一样） | 检查，当场修稳 | 约束、样例 |
| 约束满足 `update_when` | 约束 → 按新约束重出受影响的样例 → 改检查 → 全部样例重测（`test`、`ui-test` 重做变异验证） | — |
| 约束满足 `remove_when` | 删掉约束目录 | — |
| 代码变了，样例跑不起来（旧的补丁样例打不上） | 按 constraint.md「样例」的效果重出这几个样例 | 样例的期望 |

改了或删了约束：用 `av record <id> --change` 登记改了什么、为什么。

## 先问用户

什么时候问：

- 你认为约束挡路、过时，或检查误报：用户定之前，约束保持原样。用户确认误报：先补一个复现它的 `clean.pass` 样例（`test`、`ui-test` 补进变异验证），再改检查，再全部重测。
- 样例的期望和约束原文对不上：问用户以哪个为准。
- 检查修不稳，或每次都很贵而它守的行为很少被破坏：选项是降级成别的手段，或移除。
- 各文档「先问用户」一节列出的情形。

怎么问：

- 每件写清：具体情形、选项和各自的代价、推荐哪个、卡住了什么；用户回一个字就能定。
- 攒成一批问；没被卡住的工作照常做。
- 用户定过的同类取舍：下次直接沿用。
- 要记进 memory：先提议，用户同意再记。

## 边界

agent-verify 只回答一个问题：已经定下、要长期守的要求，代码守住了没有。

- 只验，不定：要求本身对不对（方案好不好、需求该不该做、原则对不对）归出方案的一步和用户。
- 只收长期的：一次性的取舍（"这次先不做 X"）留在对话里；从对话里归纳用户的裁决归 next-time。
- 只守产品：约束守的是项目交付的东西；给 agent 看的文档和干活规矩不收，项目交付的产品本身就是 skill 或文档时照收。
- 只在交付时跑：定期全跑、CI 由使用者定。
