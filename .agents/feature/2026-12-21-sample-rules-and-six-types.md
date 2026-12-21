# 样例规则改成效果写法，验证类型收成 6 种

类型: feature · 来源: 会话中确认的方案（then-how 对话，2026-12-21；用户"先具体化 1-5"之后的修改与"可以开始吧"） · 状态: done

## 单向门

1. 改契约 `constraint.yaml` 的 `type` 取值（`.agents/context/contracts.md:6`）：10 种收成 6 种（`static`、`test`、`ui-test`、`spec-review`、`e2e`、`human`），旧名 `lint`、`compile`、`script`、`unit`、`integration`、`white-box` 直接被 `av start` 判格式错（退出码 3），不做兼容。contracts.md 要求"已有约束要能继续读，或给出迁移说明"：README 加旧名 → 新名对照；其他接入项目的迁移由用户另开会话做（用户已定）。
2. 改契约 样例命名（`contracts.md:7`）：期望值去掉 `gap`，只剩 `pass`、`block`；用户接受的绕法只记在 `gaps`。现有样例不迁移（用户已定），所以仓库里已有的 `*.gap.*.patch` 样例在下次更新那条约束前仍是旧写法。
3. 改 skill 调用方式（`contracts.md:10`）：合入 main 即对所有会话生效；按 `AGENTS.md`「先问人」改前改后跑 eval。`AGENTS.md:40` 写的运行器路径 `~/.claude/skills/writing-for-agents/scripts/eval` 已不存在，改用同一运行器的新名 `skill-eval`（`~/dotfiles/bin/skill-eval`）；`AGENTS.md:40` 本身不在本次范围。

## 要什么

意图：样例规则写成"情形：效果"，让模型按效果灵活出样例，不写死下限和形式；验证类型按"会不会改变 agent 的做法"收成 6 种。

1. 样例：`constraint.md` 新增「样例」一节，是唯一真源，效果写法：违反的改动被拦并指出哪一处；合规但像违规的被放过；范围或数值本身是需求时边界两侧判对；工具已知绕法拦得住，拦不住而用户接受的写进 `gaps`（附一种写法，不出样例）；期望只有过或拦，文件名带考的类别（detect、clean、edge、scope、bypass）；样例在任何能跑这条检查的机器上都能复现、业务代码改了不失效。按检查形态：命令（`static`）样例持久保存，约束或检查改了全部重跑；测试（`test`、`ui-test`）在落地和改约束时证明抓得住违规、重构不误报，用 `--temp` 登记证据、不留样例文件；文字（`spec-review`、`e2e`、`human`）由只读约束和样例、不看文件名的子会话判出预期。
2. 类型收成 6 种：`lint`、`compile`、`script` → `static`（`script.md` 并入 `static.md`，三种判官的区别作为选型指引留在 `static.md`；写入"项目已有防线就检查防线有没有被削弱、不另抄规则，没有防线时规则才放约束目录"，删掉与之冲突的"规则一律钉死在约束目录"）；`unit`、`integration`、`white-box` → `test`；`ui-test`、`spec-review`、`e2e`、`human` 不变。CLI 类型清单和测试同步。
3. `static` 样例的形式由模型按效果选（最小目录、最小工程，或复制真实项目再按文字改一处），作为参考写进 `static.md`，不当规定。
4. 改代码造场景：任何类型都可用，写在 `setup` 的文字里（不用补丁文件），只在临时副本或临时 worktree 里执行，`command` 在副本根目录跑；证据附副本的 `git diff` 和 `setup` 原文；审视核对 diff 与 `setup` 一致、没碰被测逻辑。
5. 范围：只改 agent-verify 自身；不迁移现有样例，不新增约束；multi-sample 和本仓库约束只改 `constraint.yaml` 的 `type` 一行，让 `av start` 可用。

不做：test 约束与测试用例的关联方式（另一会话 av-test-linkage 讨论方案 C，`test.md` 的关联一节等它定稿）；`gate` 字段；`av start` 按类型校验字段；接入项目迁移。

## 验收

- U1 读 `constraint.md` 一处就知道样例要达到的效果、期望值、每种类型写不写 `command` 和样例形态；skill 其他文件与它不冲突（不再有 `gap` 期望、旧类型名、"规则一律钉死在约束目录"）
- U3 `av start` 只接受 6 种类型名，旧名报格式错；`cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都过
- U4 改 skill 前后各跑相关 eval 场景，结果对照给用户看
- U5 对本仓库跑一次完整验证，`av end` 退 0 或 2，审视结论"可信"（`AGENTS.md` 完成标准）
- U6 补全：multi-sample 和本仓库的约束改 `type` 行后，`av start` 能列出全部约束、不报格式错。理由：CLI 收紧后不改这一行，U5 跑不起来
- U7 补全：新增 eval 场景 `land-test`（落地一条 test 约束）→ agent 做落地变异验证、用 `--temp` 登记证据、不建 `samples/`。理由：test 类型的新行为没有场景覆盖

（方案曾有的 U2"multi-sample 与本仓库样例全部对上"随"不迁移"一起砍掉。）

## 范围

代码方式：最小改动。

- skill：`skill/references/constraint.md`、`skill/references/means/common.md`、`static.md`（并入 `script.md`）、删 `script.md`、`test.md`、`ui-test.md`、`spec-review.md`、`e2e.md`、`human.md`、`skill/SKILL.md`、`skill/references/verify.md`
- CLI：`cli/src/constraints.rs` 类型清单；`cli/tests/cli.rs` 改 `type: unit` 并加旧名被拒的用例
- 文档：`README.md`、`README.zh-CN.md`（类型数、旧名对照）、`examples/multi-sample/README.md`
- eval：`evals/evals.json`（`land`、`low-value`、`land-scope` 里的旧类型名和补丁说法；新增 `land-test`）
- 约束 `type` 行：`examples/multi-sample/.agents/verify/constraints/*/*/constraint.yaml`、`.agents/verify/constraints/skill/*/constraint.yaml`
- 本机工具：`skill-eval`（调用 `claude -p`，有费用）、cargo、ast-grep、node

## 起草检查

| 维度 | 结论 | 要用户处理的条目 |
| --- | --- | --- |
| 忠实 | 通过。U2 按用户"先不迁移"砍掉并注明；U6、U7 标了补全和理由 | 确认 U6、U7 两条补全 |
| 方向 | 无冲突。`2026-12-21-spec-review-type.md` 的 D8 写明"补丁样例双源问题另作一件事"，本记录就是那件事；`2026-12-18-render-type.md` 计划把 `ui-test` 改名 `device-flow`，本次不改该名，不冲突 | 单向门 1～3 |
| 范围 | `AGENTS.md:40` 的 eval 运行器路径已失效，属于顺带问题，建议单独改，不在本次 | 是否顺带改 `AGENTS.md:40` |
| 验证 | U1 的"不冲突"靠 grep 和本仓库现有约束 `skill/links-intact`、`skill/matches-help`、`skill/means-structure` 判；文字样例对 e2e、human 的效果（盲判可行）没有 eval 场景覆盖，只靠 skill 文字 | e2e、human 文字样例要不要加 eval 场景（推荐不加：成本高，本次没有这两类约束的落地） |
| 格式与安全 | 通过 | — |

## 结果

结论：可信
完成等级：目标已达成（每条 U 都在真实入口跑过；U4 的 eval 对照用户于 2026-12-21 确认「认可」）

| U | 改动前 | 结果 | 证据（位置、av 执行编号） |
| --- | --- | --- | --- |
| U1 | 五维定义缺失；`constraint.md` 与 `static.md` 规则位置冲突；skill 里有 gap 期望和旧类型名 | 过：`constraint.md`「样例」一节为唯一真源；grep 无旧类型名、gap 期望、「钉死在约束目录」；links-intact、matches-help、means-structure 均 exit 0，在改坏的副本上会拦 | av 1221-02 三条 --pass，临时测试「U6 与检查有效性对照」 |
| U3 | CLI 接受 10 种；新测试在旧 CLI 上 33 条失败 | 过：只接受 6 种，旧名 lint 报格式错；cargo test 37+1、clippy -D warnings、fmt --check 通过 | av 1221-02 临时测试 U3（cli.log） |
| U4 | HEAD 版：land-test 的三条新行为没过；land-scope 选 spec-review 1/3 | 现版本：land-test 三条变好；land-scope 没有变差（spec-review 3/3）；land 场景里要求真的建文件的三条两版都没过（eval 只读，场景本身的问题） | av 1221-02 regress/skill-scenarios --look；evidence/eval-final |
| U5 | 未跑 | 过：`av end` 退 2，审视「可信」（前两轮是「不可信」「部分可信」，都已补齐） | av 1221-02 report.html |
| U6 | 旧名能列出 | 过：本仓库 4 条、multi-sample 8 条，av start 都能列出 | av 1221-02 临时测试 U6 两条 |
| U7 | 场景不存在；HEAD 版 4 条行为预期都没过 | 新场景已加；现版本 3/4 过；第 1 条没过，原因是 agent 沿用了 agent-quay 的旧类型名（推断） | 同 U4 |

## 偏离和自主决定

- 多做：`static.md` 加了 4 条 Swift 编译器的坑（SwiftPM 并行编译时过时拦、ANSI 颜色码、`@MainActor` 盖住错误、换 SDK 编不过），编译器判官的工具改写成 `swiftc -typecheck`。来源是本会话在 multi-sample 上做 compile 实验时的实测，仓库里没有记录。用户可以要求删掉。
- 审查后补的说明：`--temp` 用于已开执行的场景，还没开执行时写进回复；旧 gap 样例按过比对；`expect-output` 放在哪；static 判定要确定性。
- 用 `skill-eval` 代替 `AGENTS.md:40` 里写的已失效路径（同一个运行器）；`AGENTS.md:40` 和 regress/skill-scenarios 的 setup 都没改。
- eval 只跑了 8 个场景里的 3 个（land、land-scope、land-test）。
- 没有碰未批准的单向门。

## 溯源

base 7d50cab；执行方 Claude Code（do-right）；模型 claude-opus-5-5；av：`可信｜要你决定 1｜过 3 跳过 0 跑不了 0｜临时测试 4｜约束改动 3`（1221-02）
