# static、test 由批量脚本一次跑完，test 约束改为点名测试名单

类型: feature · 来源: 会话中确认的方案（2026-12-21 定稿「agent-verify 的必跑约束批量执行，test 约束改为点名名单」，含之后确认的测试名字符规则） · 状态: approved

## 单向门

1. 改上下文：`.agents/context/scenarios.md:6`「交付前验证」一行写的是"每条约束都有通过、跳过、要人看或跑不了的结果"，入口是"`av start` → `av record` → `av review` → `av end`"；改后 static、test 由批量脚本一次跑完、不会有跳过，入口多一步 `required.py`。这一行要同步改写。
2. 改契约 `constraint.yaml` 字段（`.agents/context/contracts.md:6`）：新增 `tests`；test 必须写 `tests`、不许写 `command`、`setup`，旧写法在 `av start` 判为格式错（退出码 3），不做兼容。迁移说明写进 README；`examples/multi-sample` 那条 test 约束迁移；其他项目不动。
3. 改契约 `av` 子命令和输出（`contracts.md:5`）：新增只读命令 `av list --json`；`av start` 正常输出改成按"必跑 / 可选"分组；新增 6 种格式错（含测试名字符规则）。
4. 改契约 skill 调用方式（`contracts.md:9`）：`verify.md`「执行」改为必跑、可选两段，test 的写法和判定改由 `skill/scripts/required.py` 负责。

## 要什么

意图：static 和 test 每次交付都全跑，由 skill 自带的批量脚本一次跑完——static 逐个跑自己的 `command`；test 只跑一次项目测试命令，用这次产出的记录核对所有约束点名的测试。结果一张表，过的约束一次登记。ui-test、e2e、human、spec-review 照旧逐条判 `remove_when`、`update_when`、`skip_when`、逐条执行。

目标：
- G1 static、test 每次都有结果，agent 不挑。
- G2 只有贵的手段由 agent 判跑不跑。
- G3 test 约束只写"由哪些测试守着"，测试代码和命令归项目。
- G4 全部 test 约束只跑一次测试命令，用这次的记录核对。
- G5 名单里每个测试都执行了并且通过；缺了、跳过、预期失败、todo 都算拦。
- G6 出问题时一屏看出哪条、什么问题、在哪、下一步。
- G7 test 只收测试用例，不在 setup 里改代码造场景。

决定：
- S1 必跑（static、test）批量执行；可选（ui-test、e2e、human、spec-review）逐条执行。static、test 写了 `skip_when` 也不读。
- S2 test 约束格式：字段 `tests`，非空测试名列表，只给 test；test 不写 `command`、`setup`。测试名须匹配 `^(test_)?av_[a-z0-9]+(_[a-z0-9]+)*$`（由 `av start` 检查）；建议内容 `<约束名>_<场景>`，不检查。名单写函数名本身，匹配时去掉模块、类路径和末尾 `()`，与名单完全相等。
- S3 项目测试命令写在 `.agents/verify/tests.sh`：跑项目测试（至少覆盖全部 `av_` 测试），最后一行（多栈多行）打印 `record=<路径> format=<xcresult|junit|cargo-text>`。
- S4 每次都真跑：批量脚本每次跑 `tests.sh`、每条 static 的 `command`，只用这次产出的结果，不接收交来的记录。
- S5 支持：Xcode 工程和 Swift 包都用 `xcodebuild test`，读 xcresult（`xcrun xcresulttool get test-results tests` 导出）；cargo 读文本行 `test <名> ... ok / FAILED / ignored`；node 和其他 JUnit 读 JUnit XML。不用 `swift test` 的输出（产不出 xcresult；`--xunit-output` 把 `XCTSkip`、`withKnownIssue` 记成通过，实测）。
- S6 `av list --json`：只读，按 `av start` 同一套规则输出全部约束，每条全部字段，没写的给 `null`；格式错时与 `start` 相同报错、退 3，不输出半份 JSON；不加筛选参数。
- S7 测试改名或删除算改约束：同步改名单并 `av record --change`；审视核对名单里的测试在源码里还在、还在断言这条要求。

`av start` 输出：正常时一行汇总，"必跑 N 条：static a、test b（名单共 c 个测试）"加一次跑完的命令，"可选 M 条"下逐条列字段。失败一律退 3：找不到 `.agents/verify/`、不在 git 仓库、参数错、格式错（汇总"约束格式不对（N 处），没有开始："，每处一行 `<路径>：<问题>`）、建不了执行记录目录。新增格式错：test 缺 `tests`；test 写了 `command` 或 `setup`；`tests` 不是非空字符串列表；测试名不合规则；非 test 写了 `tests`；有 test 约束但缺 `.agents/verify/tests.sh`。约束目录不存在或为空不算失败。

批量脚本 `skill/scripts/required.py`：`python3 -I <skill>/scripts/required.py --root <项目> --out <证据目录> [--only <约束>...]`，只用 Python 标准库。错误三层（脚本 / 测试运行 / 约束），外层出问题内层不判。原因代号：`script-usage`、`run-failed`、`record-unreadable`、`static-block`、`static-broken`、`test-failed`、`test-missing`、`test-skipped`、`test-expected-failure`、`test-ambiguous`、`test-empty-list`；每条含约束 id、手段、结论、代号、位置、详情、下一步。同一条同时拦和出错按出错算；测试运行层出错时全部 test 约束合成一条，static 照常判。有拦或出错不给登记命令；全过时给 `av record <编号> $(cat <证据目录>/pass.txt) --pass --evidence <证据目录>`。退出码：0 全过；1 有拦无出错；2 有出错；3 脚本层出问题、什么都没判。证据目录：`run.log`、`results.tsv`（id、手段、结论、代号、位置、详情、下一步、`update_when`、`remove_when`）、`test.log`、测试记录（xcresult 只放导出的 JSON）、全过时的 `pass.txt`。

不做：不改其他项目里的约束；不做记录复用；不支持 SwiftPM `--xunit-output`；ui-test、e2e 不改。

## 验收

- U1 1000 条 test 约束 → `tests.sh` 执行 1 次，每条都有结论
- U2 每个原因代号的情形 → 对应的结论、代号、下一步、退出码
- U3 xcresult 里有 Skipped、Expected Failure → 拦，代号对
- U4 cargo 名单里的测试 0 条匹配 → `test-missing`
- U5 测试编译失败 → 只出一条 `run-failed`，static 照常出结果，退 2
- U6 `av` 的 6 种新增格式错各报一次；`list --json` 和 `start` 读出同一批约束
- U7 交付验证：agent 批量跑必跑约束、一次登记，只对可选约束逐条判断
- U8 multi-sample 的 test 约束按新写法通过；把被测逻辑改坏一处 → `test-failed`
- U9 同时有必跑和可选约束时，`av start` 分组列出、给出批量命令（补全：起草检查发现分组输出没有 U 覆盖，用户审批时同意补）

## 范围

代码方式：最小改动，按定稿逐文件改。

- `cli/src/constraints.rs`、`run.rs`、`main.rs`：`tests` 字段与新增格式错、`av start` 分组输出、`av list --json`、`--help`。
- `cli/tests/`：每种新增格式错、`list --json`、新 `start` 输出，各一个该过、一个该报错的用例。
- `skill/scripts/required.py`（新增）、`skill/scripts/tests/`（新增：xcresult、JUnit、cargo 三种真实记录样本，每个原因代号一个用例）。
- `skill/references/verify.md`、`constraint.md`、`means/test.md`、`means/common.md`、`means/static.md`、`skill/SKILL.md`。工作区里这 5 个 references 已有上一轮未提交改动（static、test 不跳过；test 不改代码造场景；删防线检查），本次在其上继续，与本定稿冲突处（"先找这次跑过的记录"一套）删掉。
- `examples/multi-sample`：test 约束迁移，补 `tests.sh`。
- `README.md`、`README.zh-CN.md`：`tests` 字段、迁移说明、流程图。
- `evals/evals.json`：`accept` 场景期望改为新流程。
- `.agents/context/scenarios.md`：同步「交付前验证」一行（单向门 1）。
- `AGENTS.md`：「完成标准」加"`python3 -I -m unittest discover skill/scripts/tests` 通过"，「做什么读什么」补 `skill/scripts/` 一行（补全：起草检查的范围缺口，用户审批时同意）。
- 仓库外依赖：本机 Xcode 27.3（xcresulttool）、Rust、Node、Python 3；评测运行器 `~/.claude/skills/writing-for-agents/scripts/eval`（会调用 `claude -p`）。

## 起草检查

| 维度 | 结论 | 要用户处理的条目 |
| --- | --- | --- |
| 忠实 | 通过。U1–U8 照搬定稿；测试名字符规则取自定稿之后用户确认的"由 av 检查"，已并入 S2 和 U6 | — |
| 方向 | 有单向门，无冲突。`av list --json` 只读、字符规则属于格式检查，都在 `AGENTS.md`「av 只登记、不判断」之内；批量脚本放 skill，判定不进 `av` | 单向门 1–4 |
| 范围 | 有缺口 | ① `AGENTS.md`「完成标准」只列 `cli/` 的 cargo 三项和一次 av 验证，没有批量脚本的测试；建议加一行"`python3 -I -m unittest discover skill/scripts/tests` 通过"（改上下文，属单向门）。② `AGENTS.md`「做什么读什么」没有 `skill/scripts/` 的条目，建议补一行 |
| 验证 | 有缺口 | ① 没有 U 覆盖 `av start` 的分组输出和"下一步"提示（U6 只覆盖格式错和与 `list` 一致）；建议补"有必跑和可选约束时，`av start` 分组列出、给出批量命令"。② U8 只验本次；U7 依赖 eval，评判有波动，由用户看结果表定。③ JUnit 只有 node、pytest 有真实样本，Gradle、Vitest、nextest 未覆盖（定稿已列为风险 R1） |
| 格式与安全 | 通过 | — |

---- 执行后追加 ----

## 结果

结论：有缺口：U7 没在真实入口跑过（评测里的 agent 是只读演练，前后两版都没真执行 av，"批量跑、一次登记"只在计划层面出现）。
完成等级：未完成（U7 之外的 U 都已在真实入口跑过）。

| U | 改动前 | 结果 | 证据（位置、av 执行编号） |
| --- | --- | --- | --- |
| U1 | 改动前不存在 | 过：1000 条约束，tests.sh 执行 1 次，1000 条都过 | `skill/scripts/tests/test_required.py` U1；av 1221-04 临时测试 |
| U2 | 改动前不存在 | 过：11 个代号各有用例（含审查后补的旧记录、多栈之一编译失败、should panic、xfail） | `test_required.py` U2Codes、ReviewFindings；1221-04 |
| U3 | 改动前不存在 | 过：真实 xcodebuild 的 xcresult，Skipped、disabled 判 test-skipped，withKnownIssue 判 test-expected-failure | 1221-04 临时测试 evidence u3 |
| U4 | 改动前不存在 | 过：真实 cargo test，名单 0 匹配判 test-missing，lib 内模块路径能对上 | 1221-04 临时测试 evidence u4 |
| U5 | 改动前不存在 | 过：真实 cargo 编译失败，4 条 test 合成一条 run-failed，退 2；static 照常判（单测 test_run_failed_is_one_entry_and_static_still_judged） | 1221-04 evidence u5；`test_required.py` |
| U6 | 旧 av 报"未知字段 tests"、没有 list | 过：6 种格式错各有该过和该报错用例，list --json 与 start 同一批 | `cli/tests/cli.rs` u6_*；cargo test 48 过 |
| U7 | before-HEAD 对照组 | 未在真实入口跑过：skill-eval（最终版 skill）accept、land-test 变好 2、变差 0，accept 现版按 required.py 规划，但未真执行 av | 1221-04 regress/skill-scenarios 证据（results.md 和回复原文） |
| U8 | 预测"未知字段 tests" | 过：multi-sample 原样 0 过；git 副本改坏 openCount → test-failed，退 1 | 1221-04 evidence u8-pass、u8-broken |
| U9 | 改动前不存在 | 过：start 分组列出并给批量命令；无必跑时不给批量行 | `cli.rs` u9_*；1221-04 本仓 av start 输出 |

## 偏离和自主决定

- 范围外：`evals/evals.json` 的 `land-test` 场景第一条预期也改了（原文"command 点名运行测试"和新格式矛盾）；记录范围只写了 accept。
- 范围外：`examples/multi-sample/README.md` 的约束说明行同步改了。
- 自主决定：`results.tsv` 每个问题一行、每条通过的约束一行；一条约束只要有出错项，它的每一行都写"出错"。
- 自主决定：判"这次的记录"用修改时间：记录早于这次开跑，按运行层出错处理（审查发现旧记录会造成假通过后补的）；任一份记录里一个测试都没有，也按运行层出错处理。
- 自主决定：`av start` 的可选约束之间加空行；`--only` 可重复；`--out` 不可用或没有要跑的约束时退 3，校验通过后才清旧证据。
- 自主决定：`list --json` 多输出 `path` 字段，审查标为定稿之外，涉及契约面（单向门 3 的输出格式），本该退回确认。
- 评测换了运行器：仓库约定的 `writing-for-agents/scripts/eval` 本机已不存在，改用 dotfiles 的 `skill-eval`；`regress/skill-scenarios` 约束的 command 没改，等用户定。

## 溯源

- base commit：a2c7a64（加未提交改动）
- 执行方：Claude Code，模型 claude-opus-5-5
- av 结论行：部分可信｜要你决定 1｜过 3 跳过 0 跑不了 0｜临时测试 6｜约束改动 3（执行 1221-04，约束改动 3 条来自之前未推送的提交，不是本次）

### 2026-12-22 补充：同一测试跑多个平台

- 用户决定：每个平台都要过。同名测试出现在多份记录里时，每份都要过，失败信息写明是哪份记录；同一份记录里重名仍报 `test-ambiguous`（取代原来"跨记录同名也报 `test-ambiguous`"）。
- 验证：`test_required.py` 的 EveryPlatform；真实 xcodebuild 的 macOS 和 Mac Catalyst：都过退 0，只改坏 Catalyst 退 1 并指明记录（av 执行 1222-01）。
- 自主决定：`tests.sh` 非 0 退出而记录里没有失败的测试，按 `run-failed` 算（审视发现漏打记录的平台会被判过后补的）。
- 已知局限：某个平台的记录里没有这个测试、而 `tests.sh` 退 0 时，脚本看不出来，写进了 `means/test.md` 和 `verify.md` 的审视清单。某个平台没打印记录、同时别的记录里有名单外的测试失败时，点名的测试也会判过；按约定"构建失败的平台也打印 `record=`"就不会发生。
- av 结论行：部分可信（执行 1222-01）。
- 结论和完成等级不变：U7 仍未在真实入口跑过。
- 用户决定：`accept` 评测场景改成真跑（`evals/files/`：可写的小项目，埋一处违反 `core/no-io` 的改动；流程由 `check.py` 读 av 执行记录核对）。
- U7 已证实：最终版 skill 在该场景里从 `av start` 走到 `av end`，必跑约束一次批量跑、一次登记，可选约束一条跑、一条按 `skip_when` 跳过，违规被拦后修好；12 项核对、4 条预期都过。审视后核对脚本补严到 13 项（只认最后一次登记、证据要是全过的批量、点名的测试没被掏空），同一份产物重新核对仍全过。上面"U7 未在真实入口跑过"和"未完成"由此了结。
- 其余 7 个场景：没过 5 条；和改动前对照、存疑的重跑后，没有发现这次改动带来的退步，没过的是原有问题或单次波动。
- 用户决定：评测运行器换成 `skill-eval`，`AGENTS.md` 和 `regress/skill-scenarios` 约束已改（上面"command 没改，等用户定"已了结）。
