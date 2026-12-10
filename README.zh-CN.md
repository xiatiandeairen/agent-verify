# agent-verify

一个 skill 加一个小命令行：把你给项目定的约束落成机器检查，用样例证明检查本身有效，交付时给你一份验收报告。报告里的每个结论都来自检查或你本人，不来自写代码的 agent。

- **约束放在仓库里**：`.agents/verify/constraints/<领域>/<名字>.yaml`，一条约束一个文件（`when`、`expect`、`why`，以及验证方式：`lint`、`test`、`script`、`ui-test`、`e2e`、`human`）。专门为约束写的检查放 `.agents/verify/checks/`；项目原有的测试和 lint 配置留在原处。格式见 [skill/land.md](skill/land.md)。
- **样例证明检查**：每条机器检查的约束旁边放样例补丁（该拦的、该过的、范围、边界、已知绕法）。`av prove <约束>` 把样例逐个打到项目副本上、整套连跑 3 次，按指纹记下证明；约束、检查、样例任何一样改了，证明就作废。
- **交付时验收**：`av accept start` 重新证明改过的约束，跑全部便宜的检查和这次选中的贵检查；`av accept finish` 出一屏摘要和网页完整版（达到、没达到、要你看，附证据）。步骤见 [skill/accept.md](skill/accept.md)。
- **`av status`**：每条约束的状态一屏看完：证明有效、作废、未证明、人看、已知缺口、各被拦过几次。

`av` 不调用模型、不联网。证明放 `~/.cache/agent-verify/<项目>/`，运行记录和报告放 `~/.local/state/agent-verify/<项目>/`，你认可过的证据放 `~/.local/share/agent-verify/<项目>/`。

## 安装

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

需要 `git`，以及检查里用到的工具。要设备的检查自己借、自己还（本机经 [aq](https://github.com/xiatiandeairen/agent-quay)）。

## 试一下

`examples/multi-sample` 是同一个待办 App 的四端版本，`examples/multi-sample/.agents/verify/` 里有三条约束。在那个目录跑 `av prove arch/logic-no-ui` 和 `av status`；再把 `web/todo.mjs` 的 `openCount` 改坏，跑 `av accept start "修计数"`，`todo/open-count` 会拦下。
