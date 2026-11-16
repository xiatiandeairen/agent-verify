# 端到端测试和驱动

驱动后端：移动端 agent-device，桌面端 agent-desktop，浏览器 agent-browser。驱动只是执行手段，用例和标签不绑定驱动。

- 对应的驱动没装：告诉用户、等装好，不换用别的驱动。原因：agent-device 的 macos、web 模式会把 App 调到前台、抢走用户的光标和焦点；agent-desktop、agent-browser 默认在后台运行。
- 桌面和浏览器还没有内置后端：测试写成脚本，登记表里用 `cmd` 运行。

## 什么时候必须真的操作 App

- 验收用例（acceptance）里用户能看到的结果。
- 系统交互：权限弹窗、推送、后台切换、深链接。
- 只在真实环境出现的问题：窗口状态、时序、键盘遮挡。

## 探索时（还没有流程文件）

1. 借设备：`aq hold ios-sim`，只用返回的设备 id；做完 `aq release <借用id>`。
2. 操作：`agent-device open <bundleId> --udid <id> --platform ios --foreground`，按 `press|fill ... --settle` 一步一观察，断言用 `wait text`、`is`、`get`，单独一张截图不算验证。
3. 断言落在效果上：订单数确实变了，而不只是按钮按下去了。

## 固化成用例

- 跑通的流程写成 `e2e/<名字>.yaml`，用 agent-device 支持的 Maestro YAML 子集（`agent-device help maestro`）。
- 第一步 `launchApp: { clearState: true }`，从已知状态开始；紧接着用 `extendedWaitUntil` 等第一个要操作的元素可见再点，App 刚启动时元素可能还没有坐标，直接点会偶发失败。
- 关键步骤后 `takeScreenshot: <名字>`（截图进证据目录，不进仓库），结果用 `assertVisible` / `assertNotVisible` 断言。
- 头部写 `# case: <编号>`，登记为 `layer: e2e`。
- `agent-verify run` 会借模拟器、从当前代码编译安装 App，再执行流程，截图进证据目录。

## 环境差异要写明

- 模拟器通过不等于真机通过；报告会写"真机未验证"。需要真机时告诉用户装哪个包、怎么操作、应该看到什么。
- agent-device 在 iOS 真机上不能改系统设置、发推送，重置基本只能重装。
