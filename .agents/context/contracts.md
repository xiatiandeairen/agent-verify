# agent-verify 对外契约

| 契约面 | 真源 | 谁在依赖、改了会怎样 | 改之前 |
| --- | --- | --- | --- |
| `av` 的子命令、选项和退出码 | `av --help`（`cli/src/main.rs`） | agent 照 `skill/` 调用并按退出码决定下一步：命令或选项没了调用直接失败，退出码含义变了 agent 会走错下一步 | 问用户；`skill/` 同一改动里跟着改（约束 `skill/matches-help`） |
| `constraint.yaml` 字段 | `skill/references/constraint.md`、`cli/src/constraints.rs` | 各用户项目里已有的约束文件：字段改名或改含义后旧约束读不出来或被误读 | 问用户；已有约束要能继续读，或给出迁移说明 |
| 约束目录布局 `.agents/verify/constraints/<领域>/<名字>/` 和样例命名 | `skill/references/constraint.md` | 同上：已有项目的约束找不到或样例对不上 | 问用户；同上 |
| XDG 执行记录布局 `$XDG_STATE_HOME/agent-verify/<项目>/runs/<编号>/` | `cli/src/xdg.rs` | 用户和 agent 回看历史执行、证据：路径变了旧记录找不到 | 问用户；不动已有记录 |
| 报告 `report.txt` / `report.html` 的内容和位置 | `cli/src/report.rs`、`cli/src/html.rs` | agent 把简报原样交给用户，用户据此决定；`cli/tests` 读它 | 问用户 |
| skill 的调用方式（`skill/SKILL.md` 和 references） | `skill/` | 外部 agent 照着干活：措辞变了行为就变，合入 main 即对所有会话生效 | 按 AGENTS.md「先问人」跑 eval 对比 |
