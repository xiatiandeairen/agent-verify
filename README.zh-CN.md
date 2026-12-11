# agent-verify

一个 skill 加一个小命令行：你给项目定的规则落成检查放进仓库，每次交付前 agent 逐条执行、登记结果和证据、经独立审视，再给你一份简报。

- **规则放在仓库里**：一条规则一个目录 `.agents/verify/constraints/<领域>/<名字>/`，里面是 `rule.yaml`（规则、为什么、用什么手段查：`lint`、`compile`、`unit`、`integration`、`white-box`、`ui-test`、`e2e`、`script`、`human`，以及可选的前置准备、什么时候跳过、更新或移除）、这条规则自己的检查脚本、测检查本身的样例补丁。格式见 [skill/land.md](skill/land.md)。
- **agent 跑，`av` 登记**：交付前 agent 逐条执行适用的规则，失败就修代码直到通过。`av start` 发执行 id 和规则清单，`av record` 登记每条的结果和证据（过、跳过并写理由、要你看并附建议、跑不了），`av review` 写入独立审视的结论，`av end` 核对每条都登记过才结束，出文字简报（`--html` 出网页）。步骤见 [skill/run.md](skill/run.md)。

`av` 不做判断、不调用模型。执行记录放 `~/.local/state/agent-verify/<项目>/runs/<id>/`。

## 安装

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

需要 `git`，以及检查里用到的工具。要设备的检查自己借、自己还（本机经 [aq](https://github.com/xiatiandeairen/agent-quay)）。

## 试一下

`examples/multi-sample` 是同一个待办 App 的四端版本，`examples/multi-sample/.agents/verify/` 里有六条规则。在那个目录跑 `av start` 看清单，用 `av record` 登记几条结果，`av review` 写审视，`av end` 出简报。
