# agent-verify

一个 skill（`skill/`）加命令行 `av`（`cli/`，Rust），在项目仓库的 `.agents/verify/` 里维护约束数据集并按它验证。权威文档：[docs/design.md](docs/design.md)（目标、决策、验收结果）、[skill/SKILL.md](skill/SKILL.md)（给外部 agent 的用法）、[skill/schema.md](skill/schema.md)（数据格式）。

## 完成标准

`cd cli && aq run -- cargo test` 全绿，且 `cli/target/debug/av --root examples/multi-sample check` 退出码为 0，才算完成。改了 `skill/` 时，另按"先问人"跑场景验证。

## 硬约束

- `av` 只做机器能判定的事：不调用模型、不联网，同样输入同样输出（无检查）。
- 指纹的输入是格式契约：意图取 `statement`，约束取 `when`、`expect`、`scope`（`cli/src/fp.rs`）。改输入或算法会让所有已有数据集一次性变可疑，只能连同迁移说明一起改（无检查，建议补一个固定样例指纹的测试）。
- `cli/tests/cli.rs` 里 `check` 的每一项检查都有一个应通过、一个应报错的用例；新增或改一项检查时两边都补（由 `cargo test` 兜底）。
- `skill/` 下的字段名、命令、退出码和 `cli/` 的实际行为一致（无检查）。

## 先问人

- 改 `skill/` 前后：各跑至少 2 条场景（例如"用户提了新需求""需求改了"），对比改前改后的行为；`skill/` 经软链装到 `~/.claude/skills/agent-verify`，合入 main 即对所有会话生效。
- 改数据格式（字段、作用域语义、引用写法、指纹）。
- 动用户项目里的数据集或旧的 `cases.md`（`~/.local/share/agent-verify/*/`）。

## 做什么读什么

| 任务 | 读 |
| --- | --- |
| 改格式或 `check` 规则 | `skill/schema.md`、`cli/src/check.rs`、docs/design.md 的决策表 |
| 改 skill 的行为 | `skill/SKILL.md` 和它链接的附属文件 |
| 迁移旧的 `cases.md` | `tools/migrate-cases.py` 头注释、`skill/maintain.md` 的"从现有文件迁移" |
| 界面用例的驱动 | `skill/drivers.md` |

## 坑

- 文件清单：`av` 在 git 仓库里用 `git ls-files --cached --others --exclude-standard`，被忽略的文件不在任何作用域里；不在 git 仓库时（测试用的临时目录）改用遍历目录。两条路径行为不同，测作用域时注意是哪一条。
- `examples/multi-sample` 既是样例 App 也是数据集：它的测试名里带着旧编号（`CASE-TODO-2`），数据集沿用同样的短名，改编号要两边一起改。
