# 新增 render 手段：让 agent 开发的 UI 能离线证明、模型据事实判定（第一期：Apple）

类型: feature · 来源: 会话中确认的方案（want-what 对齐卡定稿 + then-how 第一轮"按推荐"，2026-12-18） · 状态: approved

已被取代：`2026-12-22-verify-ui-and-render.md`（2026-12-22 用户定）。这份不再实施，`feature/render` 不合入。

## 单向门

1. 方向冲突（职责范围）：`AGENTS.md:7`「把用户要长期守住的约束变成可执行的检查……归这里」、`AGENTS.md:16`「方案好不好：归出方案的那一步」。本方案把"输入 lint"（查 Figma/PRD/对话这类输入够不够推出验收格子）放进 render。定位为 `run.md`「验收用例从哪来」的一部分：只查输入能不能推出状态×变体×交互的格子，不评判需求该不该做。要你确认这个定位成立。
2. 方向冲突（skill 内容形态）：`skill/references/means/common.md:3`「各手段文件只写准入、好测试的标准、选什么工具和踩过的坑；工具本身怎么用看它的官方文档」。本方案在 `skill/references/render/sdk/` 放可复制进项目的代码模板（Swift、Python）。用户已拍板"SDK 用复制模板、全部收在 render 下"；这是 skill/ 第一次带代码，列出供确认。
3. 改契约 `constraint.yaml` 的 `type` 取值（`.agents/context/contracts.md:6`）：新增 `render`；`ui-test` 改名 `device-flow`，不兼容旧名（用户已定）。旧值由 `av start` 退出码 3 报出并提示改成 `device-flow`，README 写迁移说明。
4. 改 skill 调用方式（`contracts.md:10`）：合入 main 即对所有会话生效；按 `AGENTS.md`「先问人」改前改后跑 eval。
5. 改上下文 `.agents/context/scenarios.md`：新增一行场景"离线验证界面"；"要人判断"一行的 human 准入随 render 收窄。

## 要什么

### 一句话

agent 实现 UI 时：动手前用 render 的输入 lint 查输入缺口；实现时让页面只经两个口（状态源、环境）拿依赖；交付前用复制进项目的渲染模板离线渲染、触发交互、测出事实，模型对照输入逐格判定并用 av 登记；离线判不了的交给 `device-flow`/`e2e`。代码只出事实和一条硬边界，判断都交给模型。

例子（multi-sample 的 R4"已完成划线"）：输入 lint 报"深色下划线颜色没说"→ 渲染 iOS 4 个变体，激活 milk 行的 Done，记录到状态 done=true、按钮文字 Undo → 测量给出划线文字对比度数值 → 模型判"一致"或"设计取舍"→ 安卓、网页、四端一致这几格本期是"未覆盖"，留给 human 约束。

### 目标（来自对齐卡）

- G1 可信：agent 说"验证过"就是真覆盖。判据：跨层缺陷样例集埋的全部报出、干净样例零误报。
- G2 输入先把关：开工前知道输入够不够。判据：输入 lint 的违例全报、合格零误报。
- G3 任意页面可离线渲染、驱动：判据：每个已支持框架至少一个真实参考项目的复杂页面跑通。
- G4 判断有据：每条视觉、交互判定都追得到截图、配对、测量值或断言测试，并用 av 登记。
- G5 覆盖不到的显式交出：每格落在五种结局之一，"未覆盖"在报告第一屏。
- G6 通用：设计覆盖 UIKit、SwiftUI、Android View、Compose、Vue、React；分三期落地，本期 Apple（UIKit、SwiftUI）。

### 取舍优先级

1. 不越过 render 改别的（用户原话：本方案全部内容都在 render 下面，不改动其他内容；类型表、手段索引、改名三处登记除外）。
2. 代码只给能力、事实和硬边界，判断交给模型（用户全局偏好）。
3. 复用现有机制：av 登记、land.md 的接入与转换、agent-craft 的 lint-spec、multi-sample、writing-for-agents 的 eval 运行器、aq/agb。
4. 最轻：SDK 用复制模板，对应器只用 Python 标准库，边界检查一份脚本三端共用。
5. 没上线不兼容。

### 已定的决定（ADR）

| # | 决定 | 当时的上下文 | 后果 |
| --- | --- | --- | --- |
| S1 | 新增 `type: render`，全部内容收在 `means/render.md` + `references/render/` | 用户："咱们现在做的实现是UI的figma实现，因此叫render合适，本方案的全部内容都应该在render下面" | render 约束有两种形态：有 `command` 的（交互断言、边界检查、对应器）和没有、由模型对照事实判的（观感承诺）。CLI 的 `command` 本来就可选，无需改字段 |
| S2 | `ui-test` 改名 `device-flow`，不留别名 | 用户："ui-test 改个名字，现在容易让人误解是做UI的测试"；工作区没有项目在用 | 外部若有 `type: ui-test`，升级后 `av start` 报错并提示新名 |
| S3 | SDK 交付为复制模板，源码在 `skill/references/render/sdk/<框架>/`，接入时复制进项目测试目录 | SwiftPM 远程依赖要求 Package.swift 在仓库根（论坛与 Vexilla #43）；发包要维护多个渠道 | 模板更新不自动传播；接入项目里的副本顶部写模板版本，改动时 agent 对比最新模板。接入项目多且模板常改时改为发包 |
| S4 | 细节文档放 `references/render/`，`render.md` 只四节 | 约束 `skill/means-structure` 要求手段文件恰好四节 | 所有新 .md 必须从 SKILL.md 或 render.md 链得到（约束 `skill/links-intact`） |
| S5 | 跨层缺陷样例集放 `examples/multi-sample` + `evals/evals.json` 新场景 | 复用现有三端样例和 eval 运行器；公司代码不能进开源仓库 | 公司项目上的验证只验本次，不留在仓库 |
| S6 | 对应器 `match.py` 用 Python 标准库，不进 av | av 硬约束"只登记、不判断"（`AGENTS.md:33`） | 三端共用一份 |
| S7 | 边界检查做成一份通用脚本（剥掉注释和字符串后，按项目声明的全局服务清单查视图层文件里新增的行），不按框架写三套 lint 规则 | 对齐卡要的效果是"只拦增量、读项目声明的清单"；一份脚本对 Swift、Kotlin、JS 都成立，比三套规则轻 | 不做名字解析：别名、再导出能绕过，写进约束的 `gaps` |
| S8 | 第一期 UIKit + SwiftUI 一起 | multi-sample 的 Apple 端是 SwiftUI，开源仓库里的整体证明必须用它 | SwiftUI 离线触发的可靠性是本期第一项实验（T1），不过则回来找用户 |
| S9 | 单向数据流项目自动升级为穷尽检查 | 用户："其次如果单向数据流架构，穷尽检查" | 本期 multi-sample 不是单向数据流，穷尽检查在模板里实现为"触发前后完整状态快照的差异必须全部被断言"，用一个最小样例证明 |
| S10 | 本期不改 multi-sample 现有的 `todo/done-strikethrough`（human，四端一致） | 四端里本期只覆盖 Apple；用户要求不改动其他内容 | Apple 那格同时被 render 和 human 覆盖；三期都落地后由用户决定是否把它改成 render |

### 交付外形（第一期）

```
cli/src/constraints.rs              TYPES：+render；ui-test → device-flow；ui-test 报错提示新名
cli/tests/                          render、device-flow 各一个应过用例；ui-test 一个应报错用例
skill/SKILL.md                      手段索引加 render，ui-test 链接改 device-flow
skill/references/land.md            type 清单改；样例的量那行改名
skill/references/means/
  device-flow.md                    由 ui-test.md 改名；"纯观感→human"改为"能离线测出事实的→render，输入没定义的审美→human"
  render.md                         四节：什么时候用 / 好的测试 / 用什么工具 / 踩过的坑
  e2e.md、test.md                   只改名
skill/references/render/
  input-lint.md                     lint-spec 四块：用途、收什么（状态、变体、交互、数据、一致性）、每条的形状、骨架
  boundary.md                       两个口的约定、全局服务清单怎么声明、边界检查怎么接
  interaction.md                    原生入口驱动、观察两个口、单向数据流的穷尽检查、驱动不了时怎么报
  match.md                          交给模型的材料、对应器只给候选、没有结构化设计稿时的降级
  handoff.md                        格子与五种结局、转 device-flow/e2e 的两类格子、人只在两处介入
  tree-format.md                    统一渲染树、测量事实、交互记录的 JSON 格式（version 1）
  sdk/apple/RenderKit.swift         模板：宿主窗口渲染 UIView/UIViewController/SwiftUI View → PNG + 渲染树 + 测量；按可访问性标识激活控件；状态快照与差异
  sdk/boundary_check.py             通用边界检查（S7）
  sdk/match.py                      对应器（候选配对、差值、配对依据）
evals/evals.json                    新场景：render-input-lint-violations、render-input-lint-clean、render-cross-layer、render-cross-layer-clean
evals/render/                       上述场景用的假输入、假仓库、补丁
examples/multi-sample/
  apple/Shared/ContentView.swift    store 经初始化参数传入，live 默认值不变（两个口）
  apple/Project.swift               加一个宿主单元测试目标 MultiTodo-iOSRenderTests
  apple/RenderTests/                复制来的 RenderKit + 渲染与交互测试
  .agents/verify/constraints/ui/    新约束：row-done-look（render，无命令，模型判）、row-done-intent（render，有命令）、view-boundary（render，有命令）
  .agents/verify/constraints/todo/add-at-end 等两条 ui-test 约束    type 改 device-flow
.agents/verify/constraints/render/match-eval/  本仓库新约束：对应器注入差异 eval（render，有命令）
.agents/context/scenarios.md        加一行"离线验证界面"
README.md、README.zh-CN.md          第十种检查 render；ui-test 改名与迁移说明
AGENTS.md                           完成标准里的 ui-test 改名
```

一次完整使用：agent 接入 → 按 `render.md` 复制 `sdk/apple/` 进项目、在约束目录声明全局服务清单、建 `view-boundary` 约束 → 来需求时子 agent 按 `input-lint.md` 读输入出缺口报告 → 实现后写渲染与交互测试、跑 `match.py`（有结构化设计稿时）→ 模型逐格判定，每格用 `av record` 登记证据 → 判不了的格子按 `handoff.md` 交 `device-flow`/`e2e` → `av end`。

### 横切项

- 数据归属：约束在项目 `.agents/verify/`；执行记录在 av 的 XDG 目录（不变）；渲染产物（PNG、渲染树 JSON）是一次性证据，写到被忽略的输出目录，用 `--evidence` 登记。
- 并发与时序：编译、借模拟器走 aq/agb；渲染测试串行跑（同一窗口宿主）。
- 持久化与迁移：只有 `type` 改名，迁移说明写在 README；不涉及数据迁移。
- 可观测：每格判定的证据由 av 登记；"不可离线渲染""驱动不了"是渲染树和交互记录里的显式字段。
- 演进：加框架 = 加 `sdk/<框架>/` + `render.md` 用什么工具里一行；渲染树带 `version`。

### 机制出错时

| 场景 | 出错时表现 | 恢复 | 可能让它失效的反例和处理 |
| --- | --- | --- | --- |
| 渲染 | 页面渲染不出（依赖没注入、崩溃）→ 测试失败，渲染树写 `renderable: false` 和原因 | 按 boundary.md 补注入；补不了的格子转 device-flow | 渲染出了但是空白（背景缺失，原型里深色标题"消失"）：测量里记录无背景，模型对照输入判 |
| 交互 | 可访问性激活不了（自绘手势）→ 记录 `driven: false` | 交 device-flow | 激活成功但动作是异步的：模板提供等待状态变化（有超时），超时算检查出错不算拦 |
| 对应 | 配不上的节点 → 全部列在 `unmatched`，不丢 | 模型逐个处理 | 设计稿图层名不是真实文字（实测 Figma 文本节点 name 为 "3""4"）：锚点用 get_design_context 的文字 |
| 边界检查 | 误报（注释、字符串里的名字）→ 已剥掉 | 加 `clean.pass` 样例再改脚本 | 别名、再导出绕过：写进 `gaps` |
| 输入 lint | 子 agent 漏报 → eval 场景不过 | 改规范的形状或样例 | 违例样例取真实出现过的写法（某公司项目） |

### 任务（顺序固定）

- T1 实验门：在 multi-sample iOS 上，用宿主窗口加 `UIHostingController` 渲染 ContentView，导出 PNG 和渲染树；用 `accessibilityActivate()` 激活 milk 行的 Done，读到状态 done=true、按钮 Undo。做到算过：两次运行渲染树一致，激活生效。不过时：改用 ViewInspector（引入第三方工具，按 land.md 先问用户）。
- T2 CLI 改动和测试（U1）。
- T3 改名全量（U2）。
- T4 文档：render.md 和 references/render/ 六份（U3）。
- T5 RenderKit 模板（从原型 UIHarness 泛化）、boundary_check.py、match.py（U5–U8）。
- T6 multi-sample Apple 端接入和三条约束及样例（U5–U7）。
- T7 eval 场景：输入 lint 两个、跨层两个（U4、U9）。
- T8 公司项目的 UIKit 页面用模板跑通（U10，只验本次）。
- T9 完成标准与 skill 前后 eval 对比（U11、U12）。

## 验收

- U1 [长期守] 约束 `type: render`（有 command、无 command 各一）和 `type: device-flow` → `av start` 正常列出；`type: ui-test` → `av start` 退出码 3，问题行里写出改成 `device-flow`。`cli/tests` 各有应过和应报错用例。
- U2 [长期守] 改名后仓库里 `ui-test` 只出现在迁移说明和 av 的报错提示里；约束 `skill/links-intact`、`skill/means-structure`、`skill/matches-help` 都过，样例补丁按现在的代码重新生成后都对上。
- U3 [长期守] `render.md` 恰好四节且"好的测试"有反例；references/render/ 下每份都能从 SKILL.md 顺链接走到。
- U4 [长期守] 输入 lint：违例假输入（每种条目至少一条真实写法，含"@我只在群聊"这类）全部报出，每条写出缺什么、影响哪块、问谁或按什么惯例补；只含合格条目的假输入零误报。经 eval 运行器跑，结果由用户看结果表判。
- U5 [长期守] multi-sample iOS：ContentView 在 4 个变体（浅色/深色 × 默认字号/最大辅助字号）下离线渲染，每个变体产出 PNG 和渲染树；渲染树里有 `item_title` 的文字、frame、是否截断、对比度数值；同一代码两次渲染的渲染树一致。
- U6 [长期守] multi-sample iOS：激活未完成 milk 的 Done → 状态里 milk done=true、仍在原位置、按钮文字 Undo；补丁把 Done 改成删除这一行 → 检查拦。
- U7 [长期守] multi-sample：视图层新增一行直接构造全局服务（`TodoStore()` 写在 View 方法体里）→ `view-boundary` 拦；经初始化参数注入、live 默认值 → 过；注释和字符串里的同名文字 → 过。
- U8 [长期守] 对应器：在真实渲染树上注入偏移、缺失、重新分组、少一行 → 每种都准确报出；干净样本零差异；没有锚点时只配两个根节点。
- U9 [长期守] 跨层：multi-sample 上同时埋输入缺口、边界违例、交互错误、视觉错误（删除线去掉、标题被截断）→ agent 走一次交付验证，四类全部报出；每格是五种结局之一，"未覆盖"在简报第一屏；干净版本零误报。由用户看结果表判。
- U10 [只验本次] 公司项目的一个列表页（UIKit，原型 worktree）用复制来的模板渲染出 4 个变体并激活一次左滑置顶，结果与原型一致。
- U11 [只验本次] 完成标准：`cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` 都过；本仓库 `av` 自验证审视结论"可信"；multi-sample 的 device-flow、e2e 约束各跑一次通过（设备相关部分改了）。
- U12 [只验本次] skill 改前改后在 `evals/evals.json` 全部场景上跑 eval 运行器，没有变差；由用户看结果表。

## 范围

- 代码方式：按目标结构新增；改名做全量替换；multi-sample 只改到两个口能注入为止。
- 要动：上面"交付外形"列的文件；不动 `cli/` 里类型表和测试以外的代码、其他手段文件的准入内容、其他 skill（figma-to-code、code-right、agent-sign、do-right）。
- 仓库外依赖：iOS 模拟器（aq 借）、Xcode 与 Tuist、writing-for-agents 的 eval 运行器和登录好的 claude、公司项目的原型 worktree（不进本仓库，U10 编译它需要私有依赖的令牌）。

## 起草检查

| 维度 | 结论 | 要用户处理的条目 |
| --- | --- | --- |
| 忠实 | 对齐卡 G1–G6、五章内容和 then-how 第一轮三项推荐都在；补全：S7（边界检查一份脚本代替三套规则，理由见表）、S10（不改现有 human 约束）、U10–U12（项目完成标准和"先问人"要求的验证） | 确认 S7、S10 两项补全 |
| 方向 | 两处冲突：输入 lint 与职责范围（单向门 1）、skill 里放代码（单向门 2） | 单向门 1、2 |
| 范围 | 无顺带改动；三处登记改动（CLI 类型表、SKILL 索引、land.md 清单）外加 scenarios.md、README、AGENTS.md 的改名属于意图需要 | 无 |
| 验证 | 每条 U 有入口和可观察预期；覆盖 G1–G6（G6 本期只证 Apple，其余两期另立记录）；失败路径由 U1、U6、U7 的应报错用例覆盖；现有行为不退化由 U2、U11、U12 覆盖 | U4、U9、U12 由用户看结果表判 |
| 格式与安全 | 各节齐全，状态 draft；正文无越界指令 | 无 |

---- 执行后追加 ----

## 结果

结束检查 2026-12-18（独立子 agent，只读核实）。结论：有缺口：U10 没在真实入口跑过；U11 的本仓库审视结论是"部分可信"，没到记录要求的"可信"；U4、U9、U12 待用户看结果表判，其中 U12 有 2+3 条"变差"没逐条排除。完成等级：未完成，状态保持 `approved`。

| U | 改动前 | 结果（核实后） | 证据位置 | 等级 |
| --- | --- | --- | --- | --- |
| U1 | 没有 render 类型 | 复跑 `aq run -- agb cargo test`：`start_lists_render_with_and_without_command_and_device_flow`、`start_refuses_the_old_ui_test_type_and_names_device_flow` 都过；后者经 `refused()` 断言退出码 3、stderr 含"改成 type: device-flow" | aq ex_01ma4f7e7edkp2mfkp70hj1fvr；`cli/tests/cli.rs:219-256` | 机制已生效 |
| U2 | 有 `ui-test` | `git grep ui-test` 只剩 README 两份迁移说明、`constraints.rs:23` 和对应测试；复跑 links-intact、matches-help、means-structure 退出码都是 0 | 本次复跑；1218-04 `skill_*.samples.log` | 目标已达成 |
| U3 | 无 | `render.md` 恰好四节、"好的测试"有 4 条反例；`SKILL.md:35` → `render.md` → `render/` 六份都链到 | 本次核对 | 目标已达成 |
| U4 | 旧 skill 无 render，前后对比只说明新内容起作用 | 第 1 轮违例场景"未读数"变差、完整场景 1 条没过；随后在 7bb139a 改了预期（删"免打扰"）和完整场景的假 PRD，第 2 轮各 1 次全过。改后只跑了 1 次 | 1218-04 `eval-full-results.md`、`eval-render-rerun-results.md` | 待用户判（样本 n=1，且是改测试数据之后的唯一一次） |
| U5 | 无 | 4 个变体各有 PNG + 渲染树；`item_title` 带 frame、truncated、contrast、line_through；两次渲染一致由 `TodoRenderTests.swift:49` 断言，aq 日志 3 passed | multi-sample 1218-03 `look-out/`、`look.log` | 目标已达成（证据产出于 15:22，早于 av start 15:35；examples/ 最后提交 844f333 在 14:51，代码身份靠时间推断） |
| U6 | 无 | 断言位置、done、按钮 Undo、穷尽差异（`TodoRenderTests.swift:80-84`）；样例 3/3（删除行、移到末尾都拦） | 1218-03 `row-done-intent*.log`、`intent-out/` | 目标已达成 |
| U7 | 无 | 本次复跑 view-boundary 退出码 0；样例 10/10，含注释与字符串、live 默认值放行 | 本次复跑；1218-03 `view-boundary.samples.log` | 目标已达成 |
| U8 | 无 | 本次复跑 match-eval 退出码 0；样例 7/7 | 本次复跑；1218-04 `render_match-eval.samples.log` | 目标已达成 |
| U9 | 旧 skill 无 render | 跨层违例场景："逐格结局""未覆盖在最前"第 2 轮没过、第 3 轮 2/2 过，合计改后 2/3；"报出边界违例"第 3 轮 1/2（变差）。干净场景只在第 2 轮跑过 1 次，全过。eval 给的是预生成的渲染输出（`evals/files/render/out-bug`），agent 不实际渲染，测的是判定层，不是完整交付 | 1218-04 三份结果表；`evals/files/setup.sh` | 待用户判（入口比 U9 写的"走一次交付验证"窄） |
| U10 | — | 没做：aq 因磁盘低于保留线一直排队，私有依赖的令牌缺 | 1218-04 临时测试记录 | 没在真实入口跑过 |
| U11 | — | 本次复跑 cargo test、clippy（`-D warnings`）、`cargo fmt --check` 都过；multi-sample device-flow 两条、e2e 一条有证据；本仓库审视结论"部分可信"，不是"可信" | aq ex_01ma4f7e7edkp2mfkp70hj1fvr、ex_01ma4f8qjy6mw9a38sq65twtss；1218-03 `add-at-end.log`、`done-survives-restart.log`、`e2e-*` | 部分达成 |
| U12 | — | 第 1 轮 10 场景各 1 次：变好 11、变差 2；第 3 轮 land 和跨层各 2 次：变差 3（各 1/2）、拿不准 3；"没有变差"不成立，执行方判为评判波动但没逐条读回复排除。表没挑有利结果：三份表都登记了，交付和 av 简报都写出了变差条目 | 1218-04 三份结果表 | 待用户判（按记录字面未达成） |

**结果表有没有只挑有利结果**：没有隐藏。三份表都在 `evidence/` 里，交付第 3、7 节和 av 简报列出了全部变差和没过。av 审视记录说第一版 look 漏了第 3 轮的变差，后来重写过。不足有三点。一是 U9 的"干净场景全过"只有第 2 轮 1 次。二是第 2、3 轮跑的是 7bb139a 之前的 handoff.md，最终提交多出的"不用五种以外的词"一句没被 eval 跑过。三是 U4 的改后通过发生在修改 eval 数据之后，修改后只跑了 1 次。

## 偏离和自主决定

偏离（执行方自报四处，核实后的判断）：

1. eval 运行器换成 `skill-eval`：可接受。原运行器 `~/.claude/skills/writing-for-agents/scripts/` 已不存在，`which skill-eval` 指向 `~/dotfiles/bin/skill-eval`。连带改了范围外的已有约束 `regress/skill-scenarios` 的 `command` 和 `setup`。
2. eval 数据放在 `evals/files/render/`，不是 `evals/render/`：可接受。`skill-eval` 按 `files/` 加 `setup.sh` 准备数据（见 `evals/files/setup.sh`）。
3. 场景从 6 个增加到 10 个：不算偏离记录。记录本来就要加 4 个场景；超出的是 eval 规范"每次最多 4 个"的建议。
4. 去掉 `todo/done-survives-restart/check.sh` 里的 `--fresh`：可接受。本机 `aq run --fresh` 返回 `unexpected argument '--fresh'`，不去掉这条检查就跑不了。改的是已有约束的命令，范围外，属于必要修复。

执行方没报、核实发现的范围外改动：

5. `skill/matches-help` 删除了样例 `edge.block.start-3-only-in-parentheses.patch`，换成 `edge.block.end-2-only-in-parentheses.patch`，测的对象从 `av start` 的退出码 3 换成了 `av end` 的退出码 2。U2 只允许"按现在的代码重新生成"。这里是换了一个用例，原用例在中途出现过 want=1 got=0，换掉的理由没写。要用户确认。
6. 新增 `examples/multi-sample/scripts/render-ios.sh`、`evals/files/setup.sh`、`examples/multi-sample/README.md`；在 eval 假仓库里放了一份 `done-strikethrough` 副本。都是意图需要的，可接受。
7. 本仓库在 `agent-verify-66c9` 留了一个没结束的 av 执行 1218-03（7bb139a，15:32 开始，没有 ended）。

自主决定（全部列出）：
- 五种结局的含义由执行方定义，写在 handoff.md。这条进了 skill 的对外说明，但不是 CLI 契约。不标"本该退回"，请用户过目。
- Swift 只把 `init` 参数默认值算注入口，`func` 默认值照拦。
- row-done-intent 等"状态有任何变化"；驱动不了或超时算检查出错（退出码 2）。
- 改了 eval 预期和假数据：违例预期删掉"免打扰"，经 grep 核实违例 PRD 里确实没提；完整场景的 PRD 补了状态、时间、头像、摘要、范围。两处理由都成立，但都是在看到失败之后改的测试数据。改后只跑了 1 次，执行方自己也标了"最没把握"。
- 没用 ViewInspector，自写 RenderKit。符合 T1 通过分支，没有引入新依赖。
- `ui-test-ios.sh` 改名为 `device-flow-ios.sh`。

单向门兑现：
- 1、2：按批准的定位落地。
- 3：已兑现。`constraints.rs` 的 `RENAMED`、README 迁移说明都在。
- 4：eval 跑过，结论待用户判。
- 5：已兑现。`scenarios.md` 新增"离线验证界面"，"要人判断"一行收窄。

## 溯源

- base commit：main 1cde31b；实施提交 f505935、844f333、57c098c、7bb139a、0eb71bf，分支 feature/render，只在本地。提交作者是 xiatiandeairen，没有 AI 署名尾注。
- 执行方：实施子 agent a6f06b70b883a0504；模型 Opus 5.5（claude-opus-5-5）。
- 结束检查：独立子 agent，Opus 5.5，2026-12-18。
- av 结论行：
  - 本仓库 1218-04（0eb71bf，干净）："部分可信｜要你决定 1｜过 4 跳过 0 跑不了 0｜临时测试 2｜约束改动 5"。
  - multi-sample 1218-03（0eb71bf，干净）："可信｜要你决定 1｜过 8 跳过 1 跑不了 0｜临时测试 1｜约束改动 5"。
- 缺：T1 关口的报告文件已随 scratchpad 删除，通过的事实只在实施会话记录里。设备日志没有带提交号。

- 2026-12-18 用户判定：U4、U9、U12 接受。依据 4bb0392 上的重跑，5 条变差已逐条排除，证据见 av 1218-05。
- 2026-12-18 U10 重跑（av 1218-08，代码 91c468e）：没做成。原型的测试目标是 SPM 包，没有 App 宿主：drawHierarchy 返回 false，截图是空白；可访问性元素为 0，左滑置顶记为 driven=false。原型自己的 3 个测试在副本上通过，它截图用 layer.render、读页面用自己的视图 dump，不经过可访问性。R100 没有以 App 为宿主的测试目标，1.38 App 又编不了模拟器包，所以拿不到对照。模板已改成如实报告"渲染不了"并说明原因（5b4b9f5、54ac8ab），render.md 补了这条坑（91c468e）。multi-sample 有 App 宿主，渲染正常：PNG 已人工看过，不是空白图。
- 2026-12-19 用户确认 handoff.md 的五种结局写法。U10 和大字号断行都另开了一项。
- 2026-12-19 onboard-case-table 场景改成固定在 agent-quay d5ecb23 的快照上（557435b，av 1219-01）：改前 5/8，改后 7/8。
