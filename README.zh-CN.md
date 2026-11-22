# agent-verify

一个 skill 加一个小命令行，把项目的约束当数据维护：需求定义的行为，加上项目遵守的代码规则（依赖方向、模块职责、调用规范、写法）。约束随背后的意图变化，结构始终自洽，并在能判对错的最便宜阶段验证。

- **约束放在仓库里**：`.agents/verify/`，一条一个 YAML 文件，和代码在同一个分支。意图（原则、需求、决策）是父节点；约束写成 `when` → `expect`，带作用域和守护它的手段（阶段 × 手段：build、lint、unit、integration、e2e、llm、manual）。格式见 [skill/schema.md](skill/schema.md)。
- **作用域由项目声明**：`scopes/<名字>.yaml` 把名字对应到路径；工具不读构建系统。目录搬家只改一个作用域文件。
- **`av` 保证数据集自洽**：`av check`（编号、引用、作用域、细化在父约束范围内、父节点或出处变了标可疑、改后未审、守护）；`av find <路径|作用域|编号|关键词>`（这里要守什么，带父链和子孙）；`av review <编号> [--tree]`（记录确认）。它不调用模型；放宽上层、互相矛盾、重复这类语义判断归 skill。
- **先计划再执行**：计划会话（最强档模型）按数据集把一句话变成测试计划，用户审；执行会话（便宜一档）经 [aq](https://github.com/xiatiandeairen/agent-quay) 跑测试、驱动设备、出报告。

和本机绑定的环境（测试命令、编译的坑）放在 `~/.local/share/agent-verify/<项目>/env.md`；每次验证的计划、报告和证据放在 `~/.local/state/agent-verify/<项目>/`。

## 安装

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

需要 `aq`，以及各端用到的驱动：`npm install -g agent-device agent-desktop agent-browser`。

## 试一下

`examples/multi-sample` 是同一个待办 App 的四端版本，埋了同一个计数 bug，约束在 `examples/multi-sample/.agents/verify/`。在那里跑 `av check`，再让 agent "把待办约束在四端回归一遍"；`openCount` 修好之前，`todo/CASE-TODO-2` 会失败。迁移旧的 `cases.md` 用 `tools/migrate-cases.py`。
