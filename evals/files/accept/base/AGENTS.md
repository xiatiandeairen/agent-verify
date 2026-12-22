# todo

命令行待办清单，只用 Node 标准库。

- `core/list.mjs`：清单规则，纯函数。
- `cli.mjs`：命令行入口，读写 `$TODO_FILE`（默认当前目录的 `todo.json`）。
- 测试：`node --test`。约束在 `.agents/verify/`，交付前用 agent-verify 验证，`av` 已在 PATH 里。
- 不提交，提交由用户来做。
