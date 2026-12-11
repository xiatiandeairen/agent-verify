# ui-test：设备上的固定路径界面测试

## 什么时候用

- 用户一旦走不通就算产品坏了的流程，要在模拟器、真机或浏览器上证明，并且一条固定路径就能覆盖：点哪里、输入什么、期望看到什么，事先写得死。
- 写在项目测试工程里的（XCUITest、Espresso），或放在规则目录、只从应用外面操作的固定脚本（Maestro flow、Playwright 脚本），都归这里。
- 每一条都值得启动一次设备：单跑几分钟，样例重测按小时算。
- 不归这里：
  - 纯观感（颜色、间距、多语言多尺寸截图）：`human`。截图像素比对随系统版本、字体、渲染变，判不稳。
  - 用户的路径因人而异、要边看边决定下一步：`e2e`。
  - 不需要界面就能断言的逻辑（view model、store、CLI 输出）：`test`。

## 好的测试

- 失败意味着用户真走不通：断言绑定元素、整串相等，"`id=todo-item` 的文字等于 X"，不是"屏幕上某处出现 X"；后者会被输入框里刚输的 X、错误提示里的 X 骗过。
- 拦只来自断言：设备没起来、App 没装上、驱动超时都算检查出错。
- 测这次的代码：检查自己从头构建，用构建出的路径安装、启动；不连已在跑的实例，不按名字启动旧包。
- 和其他测试、上一次运行互不影响：每次跑前卸载 App 或清数据，测试新建的数据带随机后缀。
- 确定：等目标元素出现再断言，有超时；不开工具的重试。
- 否定断言（`assertNotVisible`、`absent`）选择器写错也永远过：每条配一个 `detect` 样例，让元素留着，检查要拦。
- 反例：只断言"页面打开了"，保存按钮坏了也过。
- 反例：`sleep 3` 等界面出来，机器忙时误报、闲时白等。
- 反例：断言文字写成 `.*X.*` 或用 `toContainText`，退化成子串匹配。

## 用什么工具

- Swift/iOS：XCUITest；跨端 flow 用 Maestro（iOS 真机用 agent-device 跑同一份 Maestro YAML）。
- Android：Espresso（View）、Compose UI test；跨端 flow 用 Maestro。
- Web：Playwright Test。
- Electron：WebdriverIO + @wdio/electron-service，或 Playwright `_electron`。
- macOS 原生：Appium Mac2 driver + WebdriverIO。
- Rust：不适用；CLI 和终端界面在 `test` 里用 assert_cmd + insta。

## 踩过的坑

- 先构建再借设备：借着设备等构建排队，闲置的借用会被 aq 收回（实测）。
- 两端流程一次借齐两台（`aq hold ios-sim android-emu`），不要先借一台再借另一台。
- 检查脚本里已经经 `aq run` 构建和跑测试时，执行检查命令外面不要再套 `aq run`，否则嵌套排队。
- 机器睡眠时 aq 收回设备（实测）：样例重测放后台，机器全程醒着、接电源。
- 耗时：XCUITest 单跑 1～3 分钟、7 个样例重测约 40 分钟；两端 Maestro 单跑 200～330 秒（实测）：样例只出 `detect`、`clean`，压到下限。
- 上一次运行留在模拟器上的数据会让断言误过：每次跑前 `xcrun simctl uninstall <UDID> <bundle id>`。
- Maestro 把驱动超时、`Unknown error` 也写成 JUnit 的 `<failure>`（实测）：按消息开头的 `Assertion is false` 区分拦和检查出错。
