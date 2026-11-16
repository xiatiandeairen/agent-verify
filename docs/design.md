# agent-verify 设计

状态：v0.1 已实现（iOS 模拟器 + 通用 `cmd` 后端）；agent-desktop 后端、合并队列重跑、对接 Claude Code hook 未实现。

## 一句话

被测仓库里的 `cases/*.yaml` 登记可信的用例，测试通过 `case:` 标签指向用例；每条用例先证明自己在改动前的代码上会失败（红过）；git hook 在提交时拦下没证据的用例、没理由的用例改动和没归类的测试；运行记录放在 XDG state 目录，验收报告默认简要。

例子："连点两次重复下单"。agent 登记 `CASE-ORDER-7`（integration，XCTest）和 `CASE-ORDER-8`（e2e，验收场景，agent-device 跑 `e2e/order-double-tap.yaml`）；用户确认 008 后，`agent-verify red` 在旧代码上跑出失败，修好后 `agent-verify run` 全绿，提交通过 hook，用户收到一屏简要验收。

## 目标

| # | 效果 |
|---|---|
| G1 | 重构时必须跟着改的测试很少，测试总量不随提交次数线性增长 |
| G2 | 每条登记用例都证明过有效；agent 迁就修改用例会被拦下 |
| G3 | 任何测试都说得清在守什么：要么有用例编号，要么在临时目录 |
| G4 | 留下的单元测试只守需求定义的纯逻辑，并证明过有效 |
| G5 | 报告列出跑了哪些用例、各守什么、证据、删了哪些临时测试 |
| G6 | 每个需求开工前有测试清单，用户只确认验收场景 |
| G7 | 每条用例写明层级、执行手段和证据 |
| G8 | 验收默认简要，要时生成详细版 |
| G9 | agent 知道何时必须操作 App、按固定流程操作，跑通的流程固化成用例 |

取舍顺序：质量凭证可信（G2）> 维护不膨胀（G1）> 复用现有、技术栈最轻 > 人复核成本低（G5、G8）> 驱动可替换。

## 背景依据

- agent 写的测试拦不住缺陷是普遍问题：80.2% 的 agent 测试改动只有弱断言或没有断言（arXiv 2606.18168）；64.8% 的 agent PR 改动行没被任何已有测试执行（arXiv 2607.18057）。
- 只教写法效果弱：更详细的测试指导没有胜过默认（danluu.com/agentic-testing）。所以写法落成可执行、可检查的动作（红过、标签、Case-Change）。
- 测试会把 bug 固化：同一次提交里代码和测试一起错，下次修复时测试被反过来（beads 16ac05c8e → 238a25e9b）。所以改已登记用例需要理由和独立确认。

## 总览

```
需求 ─▶ S1 测试清单（cases 中 proposed 的用例；acceptance 由用户确认）
           │
           ▼
   S2 登记表 cases/<领域>.yaml ◀── S3 测试里的 case: 标签（测试指向用例）
           │                          临时测试在 Scratch 目录，不登记
           ▼
   S4 agent-verify red / run ─▶ aq 排队借设备 ─▶ xcodebuild │ agent-device │ cmd
           │
           ▼
   S5 运行记录 $XDG_STATE_HOME/agent-verify/<仓库>/（绑定测试内容哈希）
           │
     ┌─────┴──────────────┐
     ▼                    ▼
 S6 git commit-msg 检查   S7 报告：简要文本 / --detail HTML
```

## 子问题

**S1 测试清单。** 清单就是登记表里 `proposed` 的用例，验收场景标 `acceptance: true`，用户确认后改 `active`。放弃单独的计划文档：两份事实来源会不一致。

**S2 登记表。** 每个功能领域一个 YAML 文件，字段 `id intent layer status acceptance requirement until cmd`。放弃单个大文件（多 agent 并发冲突）和一条一个文件（文件膨胀）。登记表随代码进仓库，可 diff、可审，hook 直接读。

**S3 关联。** 测试指向用例：Swift 测试上方 `// case:`，流程头部 `# case:`，其他文件一行 `# case:`。登记表不记路径，重构挪文件不用改登记表（G1）。行业做法：需求编号写进测试名。

**S4 执行。** CLI `agent-verify`，命令 `check red run report hooks`。编译和设备经 aq 排队；aq 借出的模拟器 UDID 显式传给 xcodebuild（`-destination id=`）和 agent-device（`--udid`），不用 agent-device 自带的设备认领。e2e 流程运行前从当前代码编译安装 App。

**S5 红过证据。** `red` 在临时 worktree 里检出基线（默认 HEAD），把用例当前的测试文件覆盖进去后运行，必须失败。记录写明基线 sha、结果和测试哈希（XCTest/Swift Testing 按函数体，其他按文件），测试一改记录就失效。编译失败也算红过但标为弱证据；没有任何测试被执行算"未执行成功"，不算红过。v1 不防伪：记录在本机，能手写伪造；防伪靠以后在合并队列独立重跑。

**S6 检查。** git 的 commit-msg hook 调 `agent-verify check --staged --msg-file`，对所有 agent（Claude、Codex）和人都生效。规则：

| 规则 | 拦什么 |
|---|---|
| SCHEMA | 登记表格式错 |
| R1 | 改动文件里非 Scratch 的测试没有标签 |
| R2 | 标签编号未登记；临时测试挂了标签 |
| R3 | active 用例是新的或测试改过，却没有有效红过记录；active 用例没有任何测试 |
| R4 | 已登记 active 用例被改或删，提交信息没有 `Case-Change: <编号> <理由>` |
| R5 | 带标签的测试被跳过而用例不是 quarantined；隔离没写 until（过期为警告） |

R1、R2 只看本次改动的文件，存量项目可以逐步接入。hook 证明不了"独立确认"，这一步由合并前的 reviewer agent 按流程完成。安装方式：在 git 公共目录下建 `agent-verify-hooks/`，把仓库的 `core.hooksPath` 指过去，每个 hook 先跑检查再转交原来生效的 hook（例如全局 `~/.githooks`），原有检查不丢。

**S7 报告。** 从运行记录生成，只看相对基线（默认与 main 的 merge-base）有变化的用例。简要版：结论、每条用例结果、红过强弱、删了多少临时测试、等用户处理的事、没测到的。`--detail` 生成 HTML（截图、日志、两次运行对比）放在 state 目录。放弃 Allure（需要 Java）和只看 xcresult（只覆盖 XCTest）。

**存储（XDG）。** 共享资产在仓库：`cases/`、`e2e/`、`agent-verify.yaml`。本机：运行记录、证据、报告在 `$XDG_STATE_HOME/agent-verify/<仓库名-哈希>/`；红过用的临时 worktree 在 `$XDG_CACHE_HOME/agent-verify/`。仓库标识取自 git 公共目录，同一仓库的多个 worktree 共用记录。v1 没有全局配置文件，驱动从 PATH 找。

**实现选型。** TypeScript，Node ≥ 23.6 原生执行 .ts（只用可擦除的类型语法），唯一依赖 `yaml`。理由：agent-device 本身要 Node，不多一个运行时；npm 分发和 agent-xxx 系列一致。放弃 Rust（迭代慢）和 Python（venv 分发麻烦）。

## 验收用例和证据等级

| # | 情形 → 期望 | 证据 |
|---|---|---|
| A1 | 新需求 → proposed 用例，验收场景列给用户确认 | 已运行（test/flow.test.ts；样例项目实测） |
| A1.1 | 用例缺 intent → 报错带 文件:行 | 已运行 |
| A2 | 测试在基线上失败 → 留红过记录；在基线上也通过 → 不算红过，提交被 R3 拦 | 已运行 |
| A2.1 | 红过后改测试 → 记录失效 | 已运行 |
| A2.3 | 记录在 XDG_STATE_HOME；第二个 worktree 读到同一份记录 | 已运行 |
| A3 | R1–R5 各自拦截；删 Scratch 测试放行；原有 hook 继续执行 | 已运行 |
| A3.1 | XCTest / Swift Testing 标签、-only-testing 标识、按函数体的哈希、跳过识别 | 已运行 |
| A3.2 | 改或删已登记用例需要 Case-Change；改了测试还需重新红过 | 已运行 |
| A4 | 集成测试经 aq + xcodebuild，e2e 经 aq + agent-device 在借来的模拟器上执行并截图 | 已运行（docs/field-test.md） |
| A4.2 | 两个 worktree 同时跑 e2e，各用一台模拟器，记录和证据互不覆盖，仓库里不留截图 | 已运行 |
| A5 | 简要报告和 HTML 详细报告 | 已运行 |
| A6 | 加载 skill 的 agent 按流程走完一个需求 | 已运行一次对照（docs/field-test.md），样本不足以量化 |

测试有效性：对检查、扫描、执行、报告、hook、并发目录名各植入一个错误（共 7 处），每处都有测试失败。

## 风险和假设

- Swift 扫描是按行的启发式，多行字符串里的花括号可能让函数体识别出错。
- Xcode 工程要用同步文件夹（Xcode 16+ synchronized groups，xcodegen `type: syncedFolder`）；显式列文件的工程里，新测试文件在基线工程中不存在，red 会报"没有任何测试被执行"。
- agent-device 是 pre-1.0，锁定版本 0.21.37；Xcode 升级后先跑样例项目的 e2e 冒烟。
- 红过记录可伪造；独立确认不能由 hook 证明。
- 证据目录没有保留期限，会持续增长。
- e2e 首次点击偶发失败（元素刚启动没有坐标），靠流程里先等元素可见规避，执行器没有自动重试。
- 假设：测试清单由写实现的 agent 起草、独立 agent 补边界、用户只确认验收场景（用户未明确表态，按推荐执行）。

## 以后

- 合并队列里独立重跑用例（防伪、跨机器）。
- agent-desktop 后端和桌面端用例格式。
- 复用 hookbase 的 verify_evidence，在 agent 声称完成时提前提醒。
- 变异测试（Swift 工具成熟度待核实）。
