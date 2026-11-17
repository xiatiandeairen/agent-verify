# agent-verify

一个 skill：让 agent 把需求变成少而准的用例，维护一张简短的用例表，并在单元、集成、界面三层上执行和出报告。

- **资产是行为，不是测试代码**：`cases.md`，每个项目一份，放在 `~/.local/share/agent-verify/` 下，不进仓库；每行一条需求定义的行为（编号、场景、预期效果、验证层）。测试代码是这一行的实现，名字里带编号，可以随时照着这一行重写；没登记的测试是一次性的，坏了就删。
- **放在最便宜的一层**：能用单元测试判对错的规则不上界面；要真实存储的用集成；用户看到的东西和核心路径冒烟才用界面（iOS、Android 模拟器，macOS App，浏览器）。同一个行为只守一次。
- **先计划再执行**：计划会话（最强档模型）把一句话变成测试计划：回归哪些、新增哪些放哪层、哪些不测以及理由，交给用户 review。执行会话（便宜一档的模型）跑测试、驱动设备，核对每条结论的依据，留下证据。
- **设备经 aq**：编译、测试、模拟器、浏览器和桌面会话都经过 [aq](https://github.com/xiatiandeairen/agent-quay)；驱动分别是 agent-device（移动端）、agent-desktop（macOS）、agent-browser（网页），默认在后台运行。
- **报告**：每次执行后一屏简要报告（通过、失败、不稳定、没验证成、请你看、没有测试守着、表外测试的处理建议）；需要时按模板生成 HTML 详细报告。

每次验证的计划、报告和证据放在 `~/.local/state/agent-verify/<项目>/`，每个项目保留最近 20 次和 30 天内的全部（有 `KEEP` 文件的不删），编译产物放临时目录。没有命令行工具，没有数据库：skill 就是 `skill/` 下的四个文件。

## 安装

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
```

需要 `aq`，以及各端用到的驱动：`npm install -g agent-device agent-desktop agent-browser`。

## 试一下

`examples/multi-sample` 是同一个待办 App 的四端版本，埋了同一个计数 bug。让 agent "把待办用例在四端回归一遍"；`openCount` 修好之前，`CASE-TODO-2` 的单元测试和界面验证都会失败。设计和验收结果见 [docs/design.md](docs/design.md)。
