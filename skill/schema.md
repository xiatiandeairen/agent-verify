# 约束数据集格式

约束数据集放在项目仓库的 `.agents/verify/`，一条记录一个 YAML 文件，编号就是文件路径。命令见 [SKILL.md](SKILL.md)。

目录：编号 · 粒度 · config.yaml · 作用域 · 引用文件 · 意图 · 约束 · 指纹 · av check 查什么

```
.agents/verify/
├── config.yaml                         阶段和手段的取值（可省略，用默认值）
├── scopes/<名字>.yaml                  作用域：项目声明的名字和路径
├── intents/<领域>/<短名>.yaml          意图：原则、需求、决策、冲突裁决
└── constraints/<领域>/<短名>.yaml      约束：需求行为和代码规则
```

## 编号

- 编号 = `<领域>/<短名>`，即 `intents/` 或 `constraints/` 下去掉 `.yaml` 的相对路径。意图和约束共用一个编号空间，不能重名。
- 新记录用语义短名（`theme/ai-module-light-only`）；迁移来的旧编号可以原样当短名（`devpanel/CASE-DEVPANEL-3`）。
- 废弃的记录不删文件，状态改成 `retired`；编号不再复用。
- 测试和约束对应：测试紧挨着的注释里写编号，搜编号能搜到。

## 粒度

一条约束只对应一个能单独判对错的点。一段原文含几个点就拆成几条。判断方法：能写出一个只违反其中一点、不违反其他点的反例，就要拆。

- 例：「保存 addObserver 返回的 token，并在 deinit 里逐个 removeObserver」→ 两条。反例：存了 token 但从不移除，只违反第二点。
- 例：「布局考虑窄屏、iPad、横竖屏、键盘、RTL……」这种清单 → 一条，`expect` 写成可判的结果（这些情形下不错位、不截断），守护用 `manual` 或 `llm`；不为清单里每一项各建一条。
- 几个点由同一个守护一次判全、理由也相同时（例如 clippy 同时禁 unwrap、expect、panic），可以合成一条。
- 原文和补充说明不一致（例如函数改名后补了一段）：以补充、以现在的代码为准，`why` 写明。

## config.yaml

```yaml
stages: [edit, commit, accept, periodic, release]   # 默认值
means: [build, lint, unit, integration, e2e, llm, manual]
```

## 作用域（scopes/）

工具只认"一个名字对应一组路径"，不读项目的构建配置。模块、层、App 目录都由项目在这里声明。名字 = 文件名去掉 `.yaml`。

```yaml
# scopes/MXAIUIModule.yaml
paths: ["Modules/Features/MXAIUIModule/**"]

# scopes/Features.yaml   层：由别的作用域组成
includes: [MXAIUIModule, MXMeetingModule]
```

- `paths` 是相对仓库根的 glob，`**` 匹配任意层目录。
- `includes` 引用别的作用域，可以和 `paths` 并用。
- 每个作用域至少要匹配到仓库里的一个文件，否则 `check` 报"作用域已空"（多半是目录搬家或删除了）。
- 项目想自动生成可以自己写脚本从构建配置生成这些文件；脚本归项目。

## 引用文件

`source.ref` 和 `guards[].ref` 指向仓库里的文件时，有两种写法：

- 仓库路径：`AGENTS.md:52-53`、`Tools/checks/l10n.py`。
- 作用域相对路径：`作用域名:作用域内的路径`，例如 `RustBridge:CLAUDE.md:3-5`，按这个作用域 `paths` 的第一项解析。文件在某个模块目录里时用这种写法，目录搬家只改作用域文件，引用不用动。

`#锚点` 只给人看，例如 `.swiftlint.yml#tls_credential_outside_policy`。没有 `/` 也没有 `.` 的引用（如 `CASE-DEVPANEL-3`、`用户会话`）当作仓库外的线索。

## 意图

```yaml
# intents/theme/dynamic-color.yaml
statement: 颜色走主题机制，支持明暗切换
source: { ref: "AGENTS.md:55", date: 2026-11-09, fp: 9b31c0e2 }
status: active
reviewed: 1f0a33c8
```

| 字段 | 必填 | 含义 |
|---|---|---|
| `statement` | 是 | 意图本身，一句话 |
| `source` | 是 | `ref` 出处、`date` 日期；`ref` 是仓库里的文件（可带 `:行` 或 `:起-止`）时 `fp` 由 `av review` 写入，文件内容变了 `check` 报可疑；仓库外的来源（会话、工单、PRD、Figma）只作线索，工具发现不了它的变化 |
| `status` | 是 | `proposed` / `active` / `deprecating` / `retired` |
| `replaced_by` | 否 | 被取代时指向新记录的编号 |
| `reviewed` | 否 | 由 `av review` 写入 |

意图只登记用户说过、文档写过的；不为了给约束配父节点而编造。

## 约束

```yaml
# constraints/theme/ai-module-light-only.yaml
when: 在 MXAIUIModule 里给视图设颜色
expect: 走 mx 动态色 API，不直接写 cgColor，也不进 lint 豁免
why: 只支持 light 是临时决策，底层写死 cgColor 将来开暗色时整个模块返工
scope: MXAIUIModule
source: { ref: ".claude/experiences/conventions/ai-module-light-only.md", date: 2026-11-21, fp: 4d02aa17 }
parents:
  - { id: theme/dynamic-color, fp: 3a9c1e55 }
  - { id: theme/no-raw-layer-color, fp: 77b0d2c4 }
guards:
  - { stage: commit, means: lint, ref: ".swiftlint.yml#no_direct_layer_border_color_ios" }
status: active
reviewed: 5d12aa90
```

| 字段 | 必填 | 含义 |
|---|---|---|
| `when` | 是 | 情形：什么代码、什么场景。规则可写"任何代码……时" |
| `expect` | 是 | 效果：能判对错的结果。"只许在某处出现"写在这里，不写进 scope |
| `why` | 是 | 为什么。原文没写原因时写"推断：……" |
| `scope` | 否 | 被约束的代码在哪。`all` = 全部代码；`名字`、`[名字, …]`、`名字:子路径/**`（这个作用域每条 `paths` 去掉末尾 `**` 后接上子路径）、`{ except: [名字, …] }`（除这些以外的全部）。不写 = 不绑定代码位置，多见于需求行为；按路径和作用域查时不出现，按编号和关键词能查到。代码规则一定写 scope，作用于全部代码的写 `all`。"只许在 X 做某事"约束的是所有可能做这件事的代码：scope 写 `all`（或可能做这件事的范围），X 写进 `expect`（例：「清除登出标记只在登录入口里做」→ `scope: all`，`expect` 写"只在 LifecycleEffect.login 里清除"） |
| `source` | 否 | 同意图；迁移来的约束指回原文件 |
| `parents` | 否 | 父节点：意图或被细化的上层约束，可多个；`fp` 由 `av review` 写入。没有现成意图就不写 |
| `guards` | 生效时必填 | 守护：`stage` 阶段、`means` 手段类型；可选 `ref` 指向已有的 lint 规则、脚本或用例号（`文件#锚点`），可选 `ends` 写哪几端 |
| `status` | 是 | `proposed` / `active` / `deprecating` / `retired`；进 `active` 和 `retired` 要用户批准 |
| `replaced_by` | 否 | 被取代时指向新记录 |
| `reviewed` | 否 | 由 `av review` 写入 |

细化：`parents` 里放上层约束，表示在它的范围内收得更紧。`check` 检查子约束的作用域落在父约束的作用域之内；有没有放宽上层，是语义判断，交给 skill。

## 指纹

- 意图的指纹取 `statement`；约束的指纹取 `when`、`expect`、`scope`。改 `why`、`guards`、`status` 不改指纹。
- `parents[].fp`：确认时父节点的指纹。父节点后来改了，这条就是"可疑"。父节点被废弃也算可疑。
- `reviewed`：确认时本条的指纹。本条后来改了，这条就是"未审"。
- `source.fp`：确认时出处文件（或那几行）的指纹。
- 这三处都只由 `av review` 写；不要手填。

## av check 查什么


1. 字段和枚举合法，必填字段齐，编号唯一。
2. `parents`、`replaced_by` 指向存在的记录，父链无环。
3. `scope` 里的名字在 `scopes/` 里有声明；每个作用域至少匹配一个文件；`includes` 无环。
4. 父节点是约束时，子的作用域是父的子集。
5. 可疑：`parents[].fp` 与父节点现在的指纹不同，或父节点已废弃；未审：`reviewed` 缺失或与本条现在的指纹不同。
6. 生效的约束至少一个守护；`stage`、`means` 在取值里；`ref` 指向的文件存在。
7. `source.fp` 与出处文件现在的内容不同时，报可疑。
