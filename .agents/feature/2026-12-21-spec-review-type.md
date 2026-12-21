# 新增 spec-review 类型：agent 按文字约束审 diff；human 补单独的手段文档

类型: feature · 来源: 会话中确认的方案（want-what 对齐卡定稿 + then-how 定稿"都按推荐"，2026-12-21） · 状态: approved

## 单向门

1. 方向（措辞冲突，不是职责冲突）：`README.zh-CN.md:66`「检查由 agent 跑，判断由另一个审视会话做」。spec-review 的判定由执行的 agent 自己做（D1），和这句字面不符；`av` 仍不判断、不调模型（`AGENTS.md:33` 不受影响）。T6 把这句改成"检查和 spec-review、e2e 的判定由 agent 做，审视会话复核"。要你确认这个改写。
2. 改契约 `constraint.yaml` 字段（`.agents/context/contracts.md:6`）：`type` 新增取值 `spec-review`；只增不改，已有约束照常读。
3. 改契约 样例命名（`contracts.md:7`）：spec-review 的样例是 `samples/<维度>.<pass|block>.<说明>.md`（独立文字样例），其余类型仍是 `.patch`。只增不改。
4. 改契约 skill 调用方式（`contracts.md:10`）：`land.md:41` 转换规则改为"能落到具体写法的给 lint，剩下能写成可判文字的给 spec-review，都不行才交用户"（D12）；合入 main 即对所有会话生效，按 `AGENTS.md`「先问人」前后跑 eval。
5. 改上下文 `.agents/context/scenarios.md:9`「要人判断」：情形补上"spec-review 拿不准的"。

## 要什么

意图：模块职责这类只能写成文字的约束，用新类型 `spec-review` 守：交付时执行的 agent 对照约束原文审这次的 diff；约束文字清不清楚，用不依赖代码的文字样例、经盲判子会话来测。human 补一份手段文档，要求 agent 交出让人几分钟能拍板的证据包。

目标：
- G1 写成文字的约束能被检查到。
- G2 判断结论别人能复核：每处写 `文件:行`、引用约束原句、理由。
- G3 不抢 lint 的活：越界能落到一种具体写法的归 lint，要靠语义判断的才归 spec-review。
- G4 human 约束人几分钟能拍板：证据包有要对照的东西、可疑位置、倾向判断和依据、最没把握的地方、建议先看哪里。

取舍优先级：①判断交给模型，代码只提供能力 ②复用现有机制 ③一件事一个权威来源 ④问题在哪层出现就在哪层解决 ⑤最轻 ⑥没上线不做兼容。

已拍的决定：
| # | 决定 | 当时的考虑 | 后果 |
| --- | --- | --- | --- |
| D1 | 交付时由执行的 agent 自己判 diff | 省一个子会话 | 偏向放过的风险由现有独立审视重跑证据最薄的几条兜底 |
| D2 | 明确越界就拦、修代码；拿不准就 `--look` | 对齐 e2e | 用户只看拿不准的 |
| D3 | 类型名 `spec-review` | `review` 会和 `av review` 撞名 | — |
| D4/D6 | 要带样例；样例是独立 `.md` 文字，不引用仓库代码 | 补丁样例和代码双源，代码一改就过期 | 只有约束改了才改样例 |
| D7 | 样例期望只有 `pass`、`block` | 灰色样例说明约束有歧义，该补文字 | "拿不准转人"只在交付时生效 |
| D8 | 文字样例只用在 spec-review | 改现有补丁样例工作量大 | 现有补丁样例的双源问题留着，另作一件事 |
| D9 | 样例由盲判子会话判：只给约束、`why`、样例正文，不给文件名 | 期望写在文件名里，自己判等于看答案 | 新建或改约束时多开一个子会话；交付时不开 |
| D10 | 本方案先合 main，render 合入时解冲突 | render 规模远大；冲突在 5 处列表行 | render 多一次小变基 |
| D11 | 新增 1 个评测场景 `land-scope` | 否则 U1 没有长期回归 | 场景数本已超过 agent-craft 的 4 个上限，再加一个 |
| D12 | 改 `land.md:41` 转换规则 | 原规则把模块职责交用户，是因为当时没有判语义的手段，前提已不成立 | 见单向门 4 |

细节（方案里由执行方定、用户已扫过）：
- 样例数量：约束每个分句至少 1 个 `block`，至少 1 个贴边界的 `pass`。
- 交付时判的输入：约束、`why`、管辖范围内的 diff（含未跟踪文件），需要时读周边代码。
- 证据：一份判断记录，第一行写取 diff 的命令，之后每处一行：`文件:行`、判定、约束原句、理由。
- 登记：全过 `--pass`；有越界就修代码再判；没越界但有拿不准的 `--look`。
- 字段：不写 `command`；`skip_when` 写管辖路径，必填。
- human 的 `--advice` 固定四段：倾向、依据、最没把握的地方、建议先看哪里；证据目录放一份索引把截图对到检查点。
- human 准入：能拆出可检查部分的先拆；代码语义归 spec-review；剩下的归 human。不点名 render。
- 两份新手段文档的"踩过的坑"写"暂无实测记录"。
- 示例约束：multi-sample 加 `arch/ui-no-list-rules`（`apple/Shared` 界面层只负责展示和转发操作，去空白、计数、排序这些列表规则不在界面层重写）。
- 评测场景 `land-scope`，在 agent-quay：把"aq-store 只负责持久化，不做调度决策"落成约束。
- `contracts.md` 不改（样例命名的真源本来就是 `land.md`）。

不做：`av` 不调模型；不做通用代码审查；不替代交付前独立审视；不动现有类型的补丁样例；不改 `--look` 机制；不提交、不推送，除非用户开口。

## 验收

- U1 让 agent 落地"模块 X 只负责 Y" → 建 spec-review 约束，带文字样例并盲判，不选 lint 也不交给用户（`land-scope` 场景；长期守）
- U2 示例约束 `arch/ui-no-list-rules` 的样例 → 盲判全部判对（已运行；只验本次）
- U3 一个越界的 diff → 判拦，给出 `文件:行` 和约束原句；一个灰色的 diff → 登记 `--look`，`--advice` 写满四段（临时测试；只验本次）
- U4 `done-strikethrough` 跑一次 → `--advice` 写满四段，证据目录有索引（用户看样例判；只验本次）
- U5 `type: spec-review` 能被 `av start` 接受；写错的类型名照样报错（`cli/tests`；长期守）
- U6 仓库的 3 条 skill 约束都过；`cargo test`、`clippy`、`fmt` 都过；`principle-expand`、`land` 两个场景不变差（已有约束和评测；长期守）

## 范围

代码方式：最小改动。基于 main `fed8a26`。

- T1 `cli/src/constraints.rs` 的 `TYPES` 加 `spec-review`；`cli/tests/cli.rs` 补应通过的用例。
- T2 新增 `skill/references/means/spec-review.md`（四节，好的测试带反例）。
- T3 新增 `skill/references/means/human.md`（同上）。
- T4 改 `skill/references/land.md`：类型行、`command` 行、样例的量和格式、第 41 行转换规则；`skill/references/means/common.md` 样例一节加一句指向文字样例。
- T5 改 `skill/references/run.md`：spec-review 怎么判、证据和登记；human 的 `--advice` 四段。
- T6 改 `skill/SKILL.md:35` 手段索引（替换"human 没有手段文件"那句）；`README.md`、`README.zh-CN.md`（九种改十种、第 61 行样例说法、第 66 行边界句、第 151 行样例命名）；`.agents/context/scenarios.md:9`。
- T7 `examples/multi-sample/.agents/verify/constraints/arch/ui-no-list-rules/`：`constraint.yaml` 和 `samples/*.md`；盲判；U3 的两个 diff 作临时测试。
- T8 `evals/evals.json` 加 `land-scope`。
- T9 按 `AGENTS.md` 完成标准对本仓库跑一次验证（含 `regress/skill-scenarios` 全量场景前后对照）。

仓库外依赖：本机 `claude`（评测和盲判子会话）、`~/.claude/skills/writing-for-agents/scripts/eval` 运行器、agent-quay 仓库（评测 cwd）、agent-craft skill（改 skill 时用）。

## 起草检查

| 维度 | 结论 | 要用户处理的条目 |
| --- | --- | --- |
| 忠实 | 通过：D1–D12、U1–U6、T1–T9 照搬定稿；范围里 README 第 61、66、151 行是对 T6"README 样例说法跟着改"的展开，标为补全（理由：这三行写着样例补丁命名和判断归属，不改就和新规则矛盾） | 无 |
| 方向 | 1 处措辞冲突：`README.zh-CN.md:66`，见单向门 1；`AGENTS.md:33` 不冲突（`av` 只接受新类型） | 单向门 1 的改写 |
| 范围 | 通过：无顺带改动。render 分支（`feature/render`）会改同样 5 处列表行，按 D10 处理 | 无 |
| 验证 | 有 2 处缺口：①U1 的评测结论由评判会话给，`regress/skill-scenarios` 规定"由人看结果表定"，执行方会把结果表交你；②T8/T9 评测调用 `claude -p` 的费用没实测过，开跑前要你给个上限 | 评测费用上限 |
| 格式与安全 | 通过：各节齐全，状态 draft；正文里无给 agent 的越界指令 | 无 |

---- 执行后追加 ----

## 结果

结论：有缺口：U1 后半句（文字样例格式、盲判）在评测里只有"拿不准"；U6 的"不变差"因工作区混有另一会话的 skill 重构，归不到这次改动。
完成等级：机制已生效（每条 U 都在真实入口跑过；U1、U4、U6 的目标效果还没被完全证实）。

| U | 改动前 | 结果 | 证据（位置、av 执行编号） |
| --- | --- | --- | --- |
| U1 | before-HEAD：选 spec-review、不写 command 两条没过 | 部分：这两条变好；样例格式、盲判两条拿不准（只跑 1 次） | av 1221-01 regress/skill-scenarios 证据 run1-full.md 的 land-scope 行 |
| U2 | 改动前不存在 | 通过：两次盲判（第二次乱序）6/6、6/6 | av 1221-01 临时测试，blind-judge-ui-no-list-rules.log |
| U3 | 改动前不存在 | 通过：越界 diff 判拦、修后判过；灰色 diff 判拿不准并 --look 四段 | 草稿副本 av 1221-01；av 1221-01 临时测试 u3.md |
| U4 | 改动前不存在（旧 skill 没有四段要求） | 通过：用户看四端截图和四段建议后判过（2026-12-21） | 草稿副本 av 1221-02；av 1221-01 临时测试 evidence/ |
| U5 | av start 拒绝 spec-review，退出码 3 | 通过：接受；新 CLI 用例先红后绿 | av 1221-01 临时测试 cargo.log |
| U6 | 改动前通过 | 部分：3 条 skill 约束、cargo 三项通过；评测 run2 的 land 有 1 条过→拿不准，onboard-case-table 有 1 条拿不准→没过 | av 1221-01 skill/* pass、regress/skill-scenarios look |

## 偏离和自主决定

- 范围外的文件：`cli/tests/sample.rs`（示例约束让 multi-sample 从 7 条变 8 条，测试断言随之改）、`examples/multi-sample/README.md`（约束表补一行）。都是 T7 的直接连带。
- 行号偏离：实施前另一会话重构了 SKILL.md、land.md、run.md、README，记录里写的行号（如 `land.md:41`、`SKILL.md:35`）已变，按同一内容改。
- 自主决定：run.md 审视一节加"spec-review 至少重判一条"（落实 D1 的兜底）；`--advice` 四段的定义放在 `means/common.md` 证据一节（审查建议，单一来源），human.md、run.md 引用；land.md 落地一节补"spec-review 只判 diff、对不上改约束文字"；land-scope 场景前提改为"已有几条约束"；样例措辞统一为"可以点名路径和接口，不复制真实代码"。均不涉及契约面以外的改动；"样例可点名真实路径"是对单向门 3 样例命名的说明，未改命名本身。
- T8 的 3 场景前后对照并进 T9 的全量运行（D11 场景照加）。
- 评测运行器：约束 regress/skill-scenarios 写的 `writing-for-agents/scripts/eval` 已不存在，用同参数的 `skill-eval` 代替；约束文件未修。

## 溯源

- base commit：fed8a26（工作区另含另一会话未提交的 skill 重构）
- 执行方：Claude Code 会话（do-right + agent-craft），模型 claude-opus-5-5
- av：`部分可信｜要你决定 1｜过 3 跳过 0 跑不了 0｜临时测试 4｜约束改动 0`（执行 1221-01，退出码 2）
- 评测花费：$6.92 + $2.06 = $8.98（上限 $20）
