# agent-verify 对外契约

只记哪些面有人依赖、改了会坏掉谁、改之前问谁；字段、顺序、版式看真源，不写在这里。改一行就整行重写，不往后加。

| 契约面 | 真源 | 谁在依赖、改了会怎样 | 改之前 |
| --- | --- | --- | --- |
| `av` 的子命令、选项、退出码和输出里的下一步 | `av --help`（`cli/src/main.rs`） | agent 照输出走：skill 不讲约束的字段和存放位置，这些只由 `av` 的输出告诉它；命令或选项没了调用直接失败，退出码含义变了 agent 会走错下一步 | 问用户；`skill/` 同一改动里跟着改（约束 `skill/matches-help`） |
| `av projects --json` 的字段：数组，每个项目 `key`、`name`、`root`（主检出里的位置；都不在了就是最后一次的位置）、`last`（最近一次执行：`id`、`title`、`started`、`ended`、`report`）、`results`（每条约束最近一次不是跳过的结果：`constraint`、`outcome`=`pass`/`look`/`error`、`at`、`run`；约束后来删了的也在）、`unreadable`（读不了的执行，非空时 `results` 可能不全） | `cli/src/projects.rs` | AgentTug 的项目页照它显示：字段改名或删掉就读不出来；只加不改 | 问用户 |
| `constraint.yaml` 字段、每种类型要回答什么 | `cli/src/constraints.rs` 的 `ITEMS`；给人看的说明在 `README.md`「A constraint」 | 各用户项目里已有的约束文件：字段、类型改名或改含义后旧约束读不出来或被误读；类型改名不留别名，旧名报错并指到新名 | 问用户；已有约束要能继续读，或给出迁移说明。新加的必答项只在 `av set` 保存时要（`Need::Save`），不让已有约束跑不起来 |
| 约束目录布局 `.agents/verify/constraints/<领域>/<名字>/` 、样例命名（`<block\|pass>.<说明>`，旧名 `<类别>.<block\|pass\|gap>.<说明>` 照读） | `cli/src/edit.rs` | 同上：已有项目的约束找不到或样例对不上 | 问用户；同上 |
| 测试入口 `.agents/verify/tests.sh`：打印 `record=<路径> format=<格式>`，退出码照测试命令的 | `cli/src/constraints.rs` 的 `TESTS_SCRIPT_RULE`、`skill/scripts/required.py` | 各项目已写好的入口：约定变了批量脚本读不到记录，或把坏的判成过 | 问用户；已有入口要能继续用 |
| 批量脚本 `required.py` 的参数、退出码和原因代号 | `skill/scripts/required.py` | `av start` 打印的命令、agent 按代号决定改代码还是改检查 | 问用户；`cli/src/run.rs` 同一改动里跟着改 |
| XDG 执行记录布局 `$XDG_STATE_HOME/agent-verify/<项目>/runs/<编号>/`；`<项目>` 有 git 时由仓库算出，没有时由项目路径算出 | `cli/src/xdg.rs` | 用户和 agent 回看历史执行、证据：路径变了旧记录找不到 | 问用户；不动已有记录 |
| 报告 `report.txt` / `report.html` 的内容和位置 | `cli/src/report.rs`、`cli/src/html.rs` | `av end` 照登记的原样出：从上往下是等你定（要你看和跑不了的约束）、没验证的、说法和证据（图在步骤下面，文字证据给链接）、长期约束（机器自动判的、改动、跳过）、审视，文字版和网页同一个顺序；网页是单栏，引用同目录 `evidence/` 里的文件，开头的注释写着 agent 怎么处理它（等你定的事、为什么是这个结论、没验证的分组、每步摘行），这段注释里的写法和样式名也是契约：skill 让 agent 照它改；原样另存一份 `report.recorded.html`，agent 不改，审视拿它对照；agent 据它向用户交付，结论、要定的事和没验证的都和它一致，用户据此决定；`cli/tests` 读它；固定文字有中文和英文两种（`av start --lang`），版式、样式名和 id 相同，改一边要改另一边 | 问用户 |
| 安装的名字：Homebrew 公式 `xiatiandeairen/tap/agent-verify`、release 附件 `av-<版本>-macos.tar.gz`、插件 `agent-verify@agent-verify` | `.claude-plugin/`、`scripts/package.sh`、homebrew-tap 仓库的 `Formula/agent-verify.rb` | 已经装了的人：改名后升级找不到 | 问用户 |
| 模板库里检查的退出码、输出格式和配置（`deps.json`、`rules/`、`interface.txt`、`no-leak/` 的各个 `.tsv` 和 `project.json`） | `skill/library/` 各目录的脚本和 README | 复制进项目的是各自独立的一份，改模板不影响它们；以后有人拿新脚本配旧配置才会出错 | 旧配置要能继续用，或在模板的 README 里写怎么改；测试 `skill/scripts/tests/test_library.py` |
| skill 的调用方式（`skill/SKILL.md`、`skill-ui/SKILL.md` 和它们链接的文件） | `skill/`、`skill-ui/` | 外部 agent 照着干活：措辞变了行为就变，装了软链的合入 main 即对所有会话生效；`skill-ui/` 只由用户主动调用 | 按 AGENTS.md「先问人」跑 eval 对比 |
