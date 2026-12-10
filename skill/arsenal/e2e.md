# 武器库：e2e

目录：选型 · 共同规矩 · Maestro · Playwright Test · WebdriverIO + @wdio/electron-service · Appium Mac2 · 备选：agent-device、agent-browser、agent-desktop

核对日期 2026-11-24；标"未核实"的用到时先实测，标"推断"的从文档或源码推出、没跑过。

## 选型

| 平台 | 默认 | 备选 |
| --- | --- | --- |
| iOS 模拟器、Android 模拟器和真机 | Maestro（YAML flow） | agent-device `test --maestro` 跑同一份 YAML；Appium（XCUITest、UiAutomator2） |
| iOS 真机 | agent-device `test --maestro` 跑同一份 Maestro YAML（Maestro 不支持 iOS 真机） | Appium XCUITest |
| Web | Playwright Test，脚本放 `.agents/verify/checks/`，只按 URL 黑盒驱动 | agent-browser |
| Electron | WebdriverIO + `@wdio/electron-service` | Playwright `_electron`（官方标为实验性，见 electron-node.md 的 ui-test） |
| Mac 原生 | Appium Mac2 driver，客户端用 WebdriverIO | agent-desktop |

- 和 `ui-test` 的分界：写在项目测试工程里、import 或 mock 项目代码的，是 `ui-test`；放在 `.agents/verify/checks/`、只从应用外面操作的，是 `e2e`。
- 移动端检查统一写成 Maestro YAML，只用 Maestro 和 agent-device 都支持的写法（`launchApp`、`tapOn`、`inputText`、`assertVisible`、`assertNotVisible`、`extendedWaitUntil` 等），同一份文件两边都能跑。agent-device 遇到子集外的语法带源码位置报错、不跳过（[run-maestro-flows](https://github.com/callstack/agent-device/blob/main/website/docs/docs/run-maestro-flows.md)）。同一份 flow 在两个引擎上结论不同，按不稳定处理。
- Appium 只在 Mac 原生上当默认：它是服务、驱动、客户端三件套，最重；4.0.0 在 2026-11-15 才发布，各驱动随后跳了大版本。

## 共同规矩

- **固定脚本，断言判定。** 检查是 `checks/` 里写好的 flow、spec 或 shell 脚本，结论只来自脚本里的断言和退出码。模型驱动的功能（Maestro 的 `assertWithAI`、`--analyze`，agent-browser 的 `chat`）不进检查。
- **断言绑定元素、整串相等。** 断言"`id=todo-item` 的文字等于 X"，不断言"屏幕上某处出现 X"：输入框里刚输入的 X、placeholder、错误提示里的 X 都会让后者通过。
- **否定断言配样例。** `assertNotVisible`、`absent` 这类断言选择器写错了也永远通过，每条否定断言配一个 `detect` 样例：补丁让元素留着，检查要拦。
- **不开重试。** 工具的重试、`optional`、`retry`、客户端 retries 一律关掉；稳定由 `av prove` 整套连跑 3 次来证明。
- **拦和出错分开。** 工具失败退非 0，但设备没起来、App 没装上也是非 0。包装脚本读 JUnit 报告：只有断言失败才退 1 并输出约束名；没生成报告、执行 0 个或有跳过、工具或设备起不来、断言以外的步骤失败都退 2：flow 放在 `checks/`、列在 `check_files` 里，代码改动跳不过它，0 个或跳过只能是工具出了问题（和 test 类"目标测试没执行算拦"不同）。报告里的 `<failure>` 不全是断言失败：Maestro 把驱动超时、`Unknown error` 也写成 `<failure>`，按消息开头的 `Assertion is false` 区分（实测）。约束写 `block_exit: [1]`。
- **测这次的代码。** 检查命令自己从头构建这次的 App（编译经 `aq run -- <构建脚本>`），构建前先删旧产物，用构建出的路径安装、启动；不按名字启动已安装的旧包，不连已经在跑的实例。
- **先构建，再借设备。** 借着设备等构建排队，设备闲置会被 aq 收回（实测），还会加重内存压力拖慢构建。用 `aq hold` 借，`trap` 里 `aq release`；借不到退 2（字段含义见 aq skill：`status`、`id`、`devices[].id`）。`--wait` 超时后仍在排队的借用也有 `id`，同样 `release`（能否撤掉排队中的借用未核实）。
- **状态干净。** 每次清掉 App 数据（Maestro `clearState: true`，Appium `noReset: false`，浏览器每次新会话、不带 restore、profile、state 类参数）。
- **项目已有的 flow 和脚本。** flow 断言的正好是约束时留在原处，`check` 调它并列进 `check_files`；多于或少于约束时，按约束另写一份放 `checks/`。不经项目的运行脚本，检查直接调工具、写死参数（运行脚本可能带重试、tag 过滤）。构建脚本是业务的一部分，不列进 `check_files`。
- **多端。** 一条约束覆盖几端时，一个检查依次跑各端：任一端拦就退 1，同时把每一端的结论（包括另一端的出错原因）都打出来；各端都过才退 0；其余退 2。一次借齐：`aq hold ios-sim android-emu`，按 `.devices[] | select(.type=="ios-sim")` 取各自的 id。
- **证明的前提。** 单跑一次几分钟（两端 Maestro 实测 200～330 秒），完整证明 2～3 小时：放后台，机器全程醒着、接电源，睡眠时 aq 会收回设备（实测）。
- `ui-test`、`e2e` 只证明 `detect` 和 `clean` 两维（每个样例都要重新构建、启动设备），状态里标为"部分证明"。下文各节"会掩盖失败的特性"不做样例，写检查时就不用，改检查本身由指纹作废挡住。

包装脚本骨架（各工具只换中间两步；两端的完整写法见 [add-at-end.sh](../../examples/multi-sample/.agents/verify/checks/add-at-end.sh)）：

```bash
#!/bin/bash
# 约束 ui/todo-add：新增待办后列表里出现这一条。0 过，1 拦，2 出错。
set -u
NAME=todo-add; OUT=$(mktemp -d); HID=
trap '[ -n "$HID" ] && aq release "$HID" >/dev/null; rm -rf "$OUT"' EXIT
rm -rf build/App.app
aq run --wait 1200 -- scripts/build-app.sh || { echo "$NAME: 构建失败" >&2; exit 2; }
[ -d build/App.app ] || { echo "$NAME: 构建没产出 App" >&2; exit 2; }
hold=$(aq hold ios-sim --wait 600)
HID=$(printf '%s\n' "$hold" | jq -r '.id // empty' | head -1)
UDID=$(printf '%s\n' "$hold" | jq -r 'select(.status=="held") | .devices[0].id')
[ -n "$UDID" ] || { echo "$NAME: 借不到设备: $hold" >&2; exit 2; }
xcrun simctl install "$UDID" build/App.app || { echo "$NAME: 安装失败" >&2; exit 2; }
# 跑工具，产出 $OUT/junit.xml（见各节）
# 哪些 failure 算断言失败按工具换：Maestro 是消息以 Assertion is false 开头
verdict=$(python3 -I -c '
import sys, xml.etree.ElementTree as ET
cs = list(ET.parse(sys.argv[1]).getroot().iter("testcase"))
if not cs or any(c.find("skipped") is not None for c in cs): print("error 执行", len(cs), "个或有跳过"); sys.exit()
msgs = [(f.get("message") or "") + (f.text or "") for c in cs for t in ("failure", "error") for f in c.findall(t)]
asserts = [m for m in msgs if m.startswith("Assertion is false")]
print("block" if asserts else "error" if msgs else "pass", " | ".join(asserts or msgs)[:600])
' "$OUT/junit.xml" 2>/dev/null) || { echo "$NAME: 没有生成报告" >&2; exit 2; }
case $verdict in
  pass*) exit 0 ;;
  block*) echo "$NAME: 断言失败 ${verdict#block }"; exit 1 ;;
  *) echo "$NAME: ${verdict#error }" >&2; exit 2 ;;
esac
```

## Maestro

推荐：Maestro 2.12.1（2026-11-02），<https://github.com/mobile-dev-inc/maestro>，文档 <https://docs.maestro.dev/>。要 Java 17+（官方推荐 17 或 21，过新过旧都可能出问题，[known-issues](https://docs.maestro.dev/extra-materials/troubleshooting/known-issues)），iOS 要 Xcode，Android 要 adb。能跨 App、处理系统权限弹窗。

### 写成检查

```yaml
# .agents/verify/checks/todo-add.yaml
appId: ${APP_ID}
---
- launchApp:
    clearState: true
- tapOn: { id: add-button }
- tapOn: { id: title-field }
- inputText: 买牛奶
- tapOn: { id: save-button }
- assertVisible: { id: todo-item, text: 买牛奶 }   # 绑定 id，整串匹配
- assertNotVisible: { id: error-banner }
```

```bash
maestro test --udid "$UDID" -e APP_ID=com.example.app --no-ansi \
  --format JUNIT --output "$OUT/junit.xml" --test-output-dir "$OUT" \
  .agents/verify/checks/todo-add.yaml
```

- 退出码：全部通过才 0，否则 1（[TestCommand.kt](https://github.com/mobile-dev-inc/maestro/blob/main/maestro-cli/src/main/java/maestro/cli/command/TestCommand.kt) 的 `if (passed == total) 0 else 1`）。flow 默认失败即停。
- 文字匹配是整串正则（[Filters.kt](https://github.com/mobile-dev-inc/maestro/blob/main/maestro-client/src/main/java/maestro/Filters.kt)），期望"Saved"时"Save failed"不会通过；同一个过滤器还匹配 placeholder（`hintText`）、`accessibilityText` 和 2.9.0 起的 `error` 属性，所以一定配 `id`。文字里的 `.`、`$`、`[` 要转义。
- `assertVisible` 会等元素出现（文档写最多 7 秒），元素是 disabled 也算失败。点名 flow 文件，不传目录、不用 tag 过滤：过滤后一个 flow 都不跑时按 `passed == total` 推会退 0（推断），骨架里的"执行 0 个算出错"兜底。

### 会掩盖失败的特性

写检查时一个都不用；登记检查时 grep 这些关键字，出现就改写。

| 特性 | 效果 | 怎么关 |
| --- | --- | --- |
| `optional: true` | 任何命令（含 `assertVisible`）失败只记警告，flow 继续（[文档](https://docs.maestro.dev/maestro-flows/flow-control-and-logic/labeling-and-error-handling)） | 不写；agent-device 跑 Maestro 子集也支持它 |
| `assertWithAI`、`assertNoDefectsWithAI`、`extractTextWithAI` | 模型判定，前两个默认 optional（[文档](https://docs.maestro.dev/reference/commands-available/assertwithai)） | 不写 |
| `retry` | 失败后重跑一段，默认 1 次、最多 3 次（[文档](https://docs.maestro.dev/api-reference/commands/retry)） | 不写 |
| `runFlow` 加 `when` | 条件不满足整段跳过，断言放进条件块就等于"没出现就跳过" | 断言放在顶层 |
| 文字写成 `.*X.*` | 退化成子串匹配 | 写完整文字 |
| `--analyze` | 把调试产物交给 AI 分析 | 不加 |

样例：`detect` 保存按钮不写入数据；保存失败但输入框保留"买牛奶"；保存失败但弹 toast "Save failed: 买牛奶"；`error-banner` 常驻。期望都拦。后两条证明断言绑定了 id、没有退化成子串；`clean` 只改按钮颜色、内部变量名，期望过。

## Playwright Test

推荐：Playwright 1.65.1（`@playwright/test`），<https://playwright.dev/>。依赖装在 `.agents/verify/checks/` 自己的 `package.json` 里，项目锁旧 Node 时的跑法见 web.md 的"工具链版本"。

### 写成检查

```bash
npx playwright test -c .agents/verify/checks/playwright.config.ts --retries=0 --fail-on-flaky-tests --forbid-only
```

```ts
// playwright.config.ts 的 reporter：[['junit', { outputFile: `${process.env.OUT}/junit.xml` }]]
import { test, expect } from '@playwright/test'
test('新增待办', async ({ page }) => {
  await page.goto(process.env.BASE_URL!)
  await page.getByTestId('title').fill('买牛奶')
  await page.getByTestId('save').click()
  await expect(page.getByTestId('todo-item')).toHaveText(['买牛奶'])   // 整串，数量也对齐
})
```

- 动作前自动等元素可操作（[actionability](https://playwright.dev/docs/actionability)），断言自动重试、默认 5 秒（[test-assertions](https://playwright.dev/docs/test-assertions)）。有失败时退出码非 0，具体数值文档没写（未核实）。

### 会掩盖失败的特性

| 特性 | 效果 | 怎么关 |
| --- | --- | --- |
| `retries`（配置、`test.describe.configure`） | 重试才过的记为 flaky，默认不让整次失败（推断，[test-cli](https://playwright.dev/docs/test-cli)） | 命令带 `--retries=0 --fail-on-flaky-tests`，配置里不写 retries |
| `test.fail` | 断言失败反而算通过（[class-test](https://playwright.dev/docs/api/class-test)） | 不写 |
| `test.skip`、`test.fixme`、`test.only` | 用例被跳过或别的用例被挤掉 | 不写；`--forbid-only`；骨架把跳过算出错 |
| `--pass-with-no-tests` | 0 个用例也成功 | 不加 |
| `expect(...).toPass()` | 重试整块，默认不限时 | 不写 |
| `toContainText` | 子串匹配 | 用 `toHaveText`，列表用数组形式 |

样例：`detect` 同 Maestro 一节；另加"列表里出现两条买牛奶"，数组形式的 `toHaveText` 要拦，证明断言也管数量；`clean` 改文案以外的样式、重构组件内部，期望过。

## WebdriverIO + @wdio/electron-service

推荐：`@wdio/electron-service` 10.4.1（2026-10-24），<https://github.com/webdriverio/desktop-mobile/tree/main/packages/electron-service>，依赖 webdriverio 10.2.0；Electron 官方测试文档排第一位的方案（[automated-testing](https://www.electronjs.org/docs/latest/tutorial/automated-testing)）。旧包 `wdio-electron-service` 已弃用。Node 要 `>=22.23.4 <23 || >=24.22.1 <25 || >=26.12.1`。

### 写成检查

```ts
// .agents/verify/checks/wdio.electron.conf.ts
export const config = { runner: 'local', specs: ['./todo-add.e2e.ts'], maxInstances: 1, services: [['electron', {}]],
  capabilities: [{ browserName: 'electron', 'wdio:electronServiceOptions': { appBinaryPath: process.env.APP_BINARY } }], // 键名未核实
  framework: 'mocha', mochaOpts: { retries: 0, timeout: 120000 }, specFileRetries: 0, bail: 0,
  reporters: [['junit', { outputDir: process.env.OUT }]] }   // @wdio/junit-reporter
```

```bash
APP_BINARY=<这次打出的包>/Todo.app/Contents/MacOS/Todo npx wdio run .agents/verify/checks/wdio.electron.conf.ts
```

- 按 `package.json` 里的 `electron` 版本自动下载对应 chromedriver（[configuration](https://webdriver.io/docs/desktop-testing/electron/configuration)）。`appBinaryPath` 指向检查命令刚打出的包；macOS 要指到 `.app/Contents/MacOS/` 下，Arm、Intel、Universal 路径不同。`appEntryPoint`（未打包的 `main.js`）优先级更高，两个只写一个。
- 断言用 `expect(el).toHaveText('买牛奶')`，默认整串相等（[expect-webdriverio](https://webdriver.io/docs/api/expect-webdriverio)）。testrunner 有失败时退 1（未核实）。发布包关了调试相关 fuse 时能否驱动，未核实。

### 会掩盖失败的特性

| 特性 | 效果 | 怎么关 |
| --- | --- | --- |
| `browser.electron.mock(...)` | 替换 App 自己的 Electron API，测的不再是真实行为 | `e2e` 里不 mock；要碰系统文件对话框换 agent-desktop 或 Appium Mac2 |
| `mochaOpts.retries`、`this.retries()`、`specFileRetries` | 重试洗白（[retry](https://webdriver.io/docs/retry)） | 配置写死 0 |
| `expect.soft` + `autoAssertOnTestEnd: false` | 不调 `assertSoftFailures()` 失败就被丢掉 | 不用软断言 |
| `isDisplayed()`、`isExisting()` | 只返回布尔，不抛错 | 用 `waitForDisplayed` 或 `expect` 匹配器 |
| `try/catch` | 断言失败只打日志 | 不包 |

样例：`detect` 同 Maestro 一节；另加"主进程的 IPC handler 直接返回空"，只在界面断言的检查也要拦，证明走的是真实主进程；`clean` 只改样式，期望过。

## Appium Mac2

推荐：Appium Mac2 driver（[文档](https://appium.github.io/appium-mac2-driver/latest/)），基于 Apple XCTest 的黑盒驱动，Appium 团队维护；客户端 webdriverio。要 macOS 11.3+、Xcode 13+，系统设置里给 Xcode Helper 授权（macOS 27 起叫 "Device Control and Data Access"），先跑 `automationmodetool enable-automationmode-without-authentication` 关掉每次会话的授权弹窗（[getting-started](https://appium.github.io/appium-mac2-driver/latest/getting-started/)）。

版本：现在落地锁 Appium 3.9.1 + mac2 3.0.0–4.6.1；或者等 4.x 稳定一两个月再上 Appium 4.0.1 + mac2 ≥5.0.0（5.x 只兼容 Appium 4）。Appium 4 去掉了 Node 20、改为 ESM-only，`npm i -g appium --drivers=...` 不再生效（[migrating-3-to-4](https://github.com/appium/appium/blob/master/packages/appium/docs/en/guides/migrating-3-to-4.md)）。`appium driver doctor mac2` 自检依赖。

### 写成检查

用 webdriverio 独立模式（`remote()`），不用 testrunner，避开它的重试配置。服务进程由检查脚本启停。

```bash
appium --port 4723 --log-level warn >"$OUT/appium.log" 2>&1 & APPIUM_PID=$!
trap 'kill $APPIUM_PID 2>/dev/null; aq release "$HID" >/dev/null; rm -rf "$OUT"' EXIT
for i in $(seq 60); do curl -sf http://127.0.0.1:4723/status >/dev/null && break; sleep 1; done
node .agents/verify/checks/todo-add.mjs; rc=$?   # 脚本自己给 0、1、2
[ $rc -eq 1 ] && echo "$NAME: 断言失败"; exit $rc
```

```js
// todo-add.mjs
import { remote } from 'webdriverio'
import assert from 'node:assert/strict'
let driver, code = 0
try { driver = await remote({ hostname: '127.0.0.1', port: 4723, logLevel: 'warn', capabilities: {
  platformName: 'mac', 'appium:automationName': 'mac2',
  'appium:appPath': process.env.APP_PATH, 'appium:noReset': false } }) }
catch (e) { console.error(e.message); process.exit(2) }          // 会话建不起来：出错
try {
  await driver.$('~add-button').waitForDisplayed({ timeout: 30000 })
  await driver.$('~add-button').click()
  await driver.$('~title-field').setValue('买牛奶')
  await driver.$('~save-button').click()
  const item = driver.$('~todo-item')
  await item.waitForDisplayed({ timeout: 10000 }).catch(() => assert.fail('todo-item 没出现'))
  assert.equal(await item.getText(), '买牛奶')   // 读回，整串相等
} catch (e) { console.error(e.message); code = e.name === 'AssertionError' ? 1 : 2 }
finally { await driver.deleteSession().catch(() => {}) }
process.exit(code)
```

- 没有 JUnit 报告，脚本自己分拦和出错：只有 `AssertionError` 退 1，其余异常退 2；判定结果的等待用 `assert.fail` 转成断言失败（写法未实跑）。
- 用 `appium:appPath` 指向这次编出的 `.app`，不用 `bundleId`（多个旧包并存时按名字可能打开旧版本）。
- W3C 隐式等待默认 0，每个动作前对地标元素显式 `waitForDisplayed`（[timeouts](https://webdriver.io/docs/timeouts)）。同一脚本换 capabilities 也能当 iOS（`XCUITest`、`appium:udid`、`appium:app`）和 Android（`UiAutomator2`）的备选。

### 会掩盖失败的特性

| 特性 | 效果 | 怎么关 |
| --- | --- | --- |
| `isDisplayed()`、`isExisting()` 不包断言 | 永远是绿的 | 用 `waitForDisplayed`、`assert` |
| `appium:noReset: true` | 复用上次数据，上次留下的"买牛奶"让断言通过 | 写死 `false` |
| `appium:autoAcceptAlerts`、`autoDismissAlerts`（iOS）、`autoGrantPermissions`（Android） | 自动处理权限弹窗，涉及弹窗的约束静默通过 | 不开 |
| XPath `contains()`、predicate `CONTAINS`、`textContains` | 子串匹配 | 用 accessibility id，读回后整串比较 |
| 客户端重试、软断言、`try/catch` 吞异常 | 同上一节 | 同上一节 |

样例：`detect` 同 Maestro 一节；另加"App 启动时先弹权限请求"，没开自动处理弹窗时要拦；`clean` 只改样式，期望过。

## 备选：agent-device、agent-browser、agent-desktop

三个驱动都能不靠 agent 写成固定脚本：shell 脚本 `set -u`，每步一条 CLI 命令，准备步骤后接 `|| exit 2`，断言步骤后接 `|| exit 1`，判定只来自退出码、`wait` 超时和用 `jq -e` 判的 `--json` 字段。版本：agent-device v0.21.42（<https://github.com/callstack/agent-device>）、agent-browser v0.44.0（<https://github.com/vercel-labs/agent-browser>）、agent-desktop 1.3.1（<https://github.com/vercel-labs/agent-desktop>）。

- **定位元素用选择器，不用 ref**：agent-device 用 `id=`、`label=`（Android 的 `id=` 写完整 resource-id）；agent-browser 用 `data-testid` 这类 CSS 选择器；agent-desktop 只能用 ref，每次操作前 `find --json` 再用 `jq` 取 ref（字段路径先跑一次确认）。ref 在页面变化或新快照后失效。
- **会话唯一、收尾固定**：每次用唯一 `--session`；设备、浏览器、桌面会话都由 `aq hold` 借（agent-browser 用 aq 给的 browser id 当 session，agent-desktop 用 desktop id）；`trap` 里先关会话再 `aq release`。agent-device 的 `close` 写上 App 名，不写时只结束会话、App 还在前台。
- **先等后断言**：动作只解析一次目标，加载后先 `wait` 一个地标元素；等的是结果本身。
- **不开重试**：agent-device 不用 `test --retries`；跑 Maestro 子集时同样拒收 `optional`、`retry`、`runFlow.when`。agent-browser 的 `batch` 一定带 `--bail`，否则遇错继续操作页面。

| 驱动 | 能当断言的 | 要包 `jq -e` 的 | 其他坑 |
| --- | --- | --- | --- |
| agent-device | `is visible\|hidden\|text <选择器> [值]` 失败退非 0（不轮询）；`wait` 超时报错 | — | `wait text` 是不区分大小写的子串匹配，绑定元素时用 `is text 'id="x"' "精确值"`；选择器匹配多个时 `is` 报 `AMBIGUOUS_MATCH` |
| agent-browser | `wait <选择器>`、`wait --text`、`wait --url` 超时退 1 | `is visible\|enabled\|checked` 不满足也退 0（[actions.rs](https://github.com/vercel-labs/agent-browser/blob/main/cli/src/native/actions.rs)）：`agent-browser is visible "#x" --json \| jq -e '.data.visible'`（字段路径推断）；`diff screenshot` 不一致也退 0 | `wait --text` 是子串匹配；open 后立刻 snapshot 可能为空且退 0，先 `wait --load load`；`flow run` 执行路径不固定，不用 |
| agent-desktop | `wait --text/--window/--element ... --timeout` 超时退 1 | `is <ref> --property ...` 结果为 false 也退 0（[is_check.rs](https://github.com/vercel-labs/agent-desktop/blob/main/crates/core/src/commands/is_check.rs)）：`jq -e '.data.result'` | `set-value`、后台 `press` 返回 `ok:true` 但 App 可能没收到，一律读回判定；屏幕锁着时做不了 |

```bash
# agent-device：iOS 真机或模拟器，$UDID 来自 aq hold
S="verify-$$"
trap 'agent-device close com.example.app --session "$S" >/dev/null 2>&1; aq release "$HID" >/dev/null' EXIT
agent-device open com.example.app --relaunch --udid "$UDID" --session "$S" --timeout 120000 || exit 2
agent-device wait 'id="add-button"' 30000 --session "$S" || exit 2
agent-device press 'id="add-button"' --session "$S" || exit 2
agent-device fill 'id="title-field"' "买牛奶" --session "$S" || exit 2
agent-device press 'id="save-button"' --session "$S" || exit 2
agent-device is text 'id="todo-item"' "买牛奶" --session "$S" || { echo "$NAME: 列表里没有这一条"; exit 1; }
```

这类脚本没有 JUnit 报告，拦和出错由脚本区分：断言命令（`is`、`jq -e`、最终结果的 `wait`）失败退 1；`open`、`aq hold` 这类准备步骤失败退 2。`detect` 样例里给 agent-browser、agent-desktop 各加一条"目标元素被隐藏"，证明 `is` 已经包进了 `jq -e`。
