# agent-verify

给多 agent 开发的项目维护一套可信的测试用例资产。

- **登记表**：`cases/<领域>.yaml` 记录项目保证的行为：意图、层级、状态。测试用 `case:` 标签指向用例；登记表不记测试路径，重构不用改它。
- **先红**：`agent-verify red <编号>` 在改动前的代码上跑这条用例当前的测试，必须失败，否则这条测试抓不到问题。记录绑定测试内容的哈希。
- **提交检查**：git `commit-msg` hook 拦下没标签的测试、未登记的编号、缺红过记录的 active 用例、没写 `Case-Change:` 理由的用例改动、没隔离就跳过的测试。
- **报告**：`agent-verify report` 输出一屏简要验收；`--detail` 生成带截图和日志的 HTML。
- **驱动**：XCTest / Swift Testing 走 `xcodebuild`，端到端流程（Maestro YAML 子集）走 [agent-device](https://github.com/callstackincubator/agent-device)，其他用 `cmd`。桌面和浏览器测试写成 `cmd` 脚本，分别用 [agent-desktop](https://github.com/vercel-labs/agent-desktop) 和 [agent-browser](https://github.com/vercel-labs/agent-browser) 驱动，它们在后台运行，不占用用户的光标和焦点。装了 `aq` 时，编译和模拟器经它排队。

临时测试放在任意 `Scratch/` 目录下，不登记，失败就删。

## 安装

```bash
npm install -g .                   # 在克隆目录执行；Node >= 23.6（尚未发布到 npm）
agent-verify hooks install         # 在被测仓库里执行；原有 hook 继续生效
```

端到端测试需要：`npm install -g agent-device@0.21.37`（移动端）；桌面和浏览器脚本另需 `npm install -g agent-desktop@1.3.1 agent-browser@0.43.0`。

## 使用

```bash
agent-verify check                 # 检查登记表、标签、红过记录、用例改动
agent-verify red CASE-ORDER-7      # 证明测试在修复前的代码上会失败
agent-verify run                   # 运行全部 active 用例
agent-verify report [--detail]     # 验收报告
```

本机状态遵循 XDG：记录、证据、报告在 `$XDG_STATE_HOME/agent-verify/`，临时 worktree 在 `$XDG_CACHE_HOME/agent-verify/`。

给 agent 的流程见 [skill/SKILL.md](skill/SKILL.md)，设计见 [docs/design.md](docs/design.md)，可运行的 iOS 示例见 [examples/ios-sample](examples/ios-sample)。
