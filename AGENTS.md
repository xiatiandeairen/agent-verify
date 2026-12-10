# agent-verify

一个 skill（`skill/`）加命令行 `av`（`cli/`，Rust）：把项目约束落成机器检查，用样例证明检查有效，交付时验收出报告；约束、样例、检查放在项目仓库的 `.agents/verify/`。权威文档：[docs/design.md](docs/design.md)（目标、原则、决策、任务）、[skill/SKILL.md](skill/SKILL.md)（给外部 agent 的用法）。

## 完成标准

两项都过才算完成：

1. `cd cli && cargo test` 全绿。在 `av` 之外跑这一遍，防 `av` 本身坏了时误判。
2. 按 [skill/accept.md](skill/accept.md) 对本仓库验收，没有"没达到"。约束在本仓库的 `.agents/verify/`。
   - 用本仓库编出的 `av`，按路径调用，不用装在本机的：`cli/target/debug/av --root . accept start <需求名> ...`。
   - 贵的检查按改动选：改了 `skill/` 选 `regress/skill-scenarios`。
   - 临时验证清单交给验收子会话，逐条 `av accept temp`：
     - `cargo test 全绿` -- `sh -c 'cd cli && cargo test'`
     - `clippy 没有警告` -- `sh -c 'cd cli && cargo clippy --all-targets -- -D warnings'`
     - `rustfmt 格式` -- `sh -c 'cd cli && cargo fmt --check'`
     - 改了设备相关的（`examples/multi-sample` 的 `ui-test`、`e2e` 约束或脚本、`av` 跑检查的方式）时加一条：`multi-sample 设备约束经 av 跑通` -- `sh -c 'cli/target/debug/av --root examples/multi-sample accept start devices --all --reason "设备回归" && cli/target/debug/av --root examples/multi-sample accept finish'`。两条设备约束的证明有效时约 10 分钟；证明失效会当场重证，约 3 小时，要求机器接电源、不睡眠。

## 硬约束

- `av` 只做程序能算出来的结论：不调用模型、不联网，同样输入同样输出（同样输出由 `same_records_same_screen`、`same_input_same_summary` 兜底；不调用模型、不联网无检查）。
- 指纹的输入和算法是格式契约（`cli/src/proof.rs` 的 `fingerprint`）：改了会让所有已有证明一次性作废，只能连同 `FP_VERSION` 一起改（由 `tests/prove.rs` 的 `fingerprint_is_pinned` 兜底）。
- 项目 key 决定证明、运行记录、认可证据放在哪个目录：同一仓库的各个 worktree 是同一个 key，不同仓库不同（由 `tests/status.rs` 的 `worktrees_of_one_repository_without_a_remote_share_the_key_and_the_proofs`、`different_repositories_get_different_keys` 兜底）。
- 约束格式的每条规则、`prove`/`accept`/`status` 的每个行为，各有一个应通过和一个应报错的用例（`cli/tests/prove.rs`、`accept.rs`、`status.rs`）；新增或改一项时两边都补（由 `cargo test` 兜底）。
- `skill/` 下的命令、参数、退出码和 `av --help` 一致（由约束 `skill/matches-help` 兜底）；skill 的链接和文件名完整（由约束 `skill/links-intact` 兜底）。

## 先问人

- 改 `skill/` 前后：先把改前的 `skill/` 复制一份，用 `skill-evals/run.sh skill --before <副本> --only <场景id>...` 跑至少 2 条相关场景，对比改前改后的行为（用法见 `skill-evals/README.md`）；`skill/` 经软链装到 `~/.claude/skills/agent-verify`，合入 main 即对所有会话生效。
- 改数据格式：约束字段、样例命名、指纹、XDG 目录布局。
- 动用户项目里已有的数据集（含旧格式的），或 XDG 目录里的证明、运行记录、认可证据。

## 做什么读什么

| 任务 | 读 |
| --- | --- |
| 改约束格式或 `prove` 的规则 | `skill/land.md`、`cli/src/spec.rs`、`cli/src/prove.rs`、docs/design.md 的"证明"一节 |
| 改验收流程或报告 | `skill/accept.md`、`cli/src/accept.rs`、`cli/src/html.rs`、docs/design.md 的"验收报告"一节 |
| 改 skill 的行为 | `skill/SKILL.md` 和它链接的附属文件 |
| 给某个技术栈写检查、出样例 | `skill/arsenal/` |
| 改样例数据集 | `examples/multi-sample/README.md` 和 `.agents/verify/` |
| 改本仓库自己的约束 | `.agents/verify/`，按 [skill/land.md](skill/land.md) |

## 坑

- `tests/sample.rs` 在 `examples/multi-sample` 上跑 `node --test` 和 `ast-grep`：PATH 里缺一个，`cargo test` 就失败。
- 样例补丁的路径相对 git 仓库根（`examples/multi-sample/...`），上下文行取自当时的代码：改了 `examples/multi-sample` 的代码，别的约束的样例可能打不上，`tests/sample.rs` 失败；按现在的代码重新生成那条约束的样例，补丁的上下文避开别的约束会改的行。
