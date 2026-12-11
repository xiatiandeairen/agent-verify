# e2e：agent 像用户一样自由探索

## 什么时候用

- 用户的路径因人而异，写死一条路径证明不了：入口多、顺序可变、要看当时的界面决定下一步。
- 规则的 `rule` 字段列出检查点，每条都能对着界面判对错；agent 用驱动操作 App，自己决定路径，逐条判定。
- 没有 `command`，没有样例；结论来自 agent 对照检查点的判断，所以证据要够别人复核。
- 不归这里：
  - 一条固定路径就够：`ui-test`，可重复，不靠判断。
  - 纯观感：`human`。
  - 不需要界面的行为：`test`。

## 好的测试

- 检查点写成可观察的结果（"列表最后一条是刚加的待办"），不是"流程走完了"；每个检查点单独给结论：过、拦，或做不到及原因。
- 拦意味着用户真会遇到：至少用一条独立的路径复现过，并说明排除了驱动自己的失误（点偏、输入没送达）。
- 过意味着真成立：读回界面上的实际值确认，不信驱动返回的 `ok`。
- 测这次的代码、从干净状态开始：启动这次构建出的 App，清掉旧数据，用唯一的会话名；结论不依赖别的规则留下的数据。
- 证据是录屏或每个检查点的截图，加每个检查点的判断和依据；走过的路径列出来，别人能照着走一遍。
- 反例：只截一张"首页打开了"就判过。
- 反例：驱动报 `ok:true` 就当输入成功，没读回输入框的值。
- 反例：接着上一条规则留下的数据操作，结论取决于执行顺序。

## 用什么工具

- Swift/iOS、Android：agent-device（iOS 用 `--udid`、Android 用 `--serial` 指定 aq 给的设备）。
- Web：agent-browser（`--session` 用 aq 给的 browser id）。
- Electron、macOS 原生：agent-desktop（`--session` 用 aq 给的 desktop id）。
- Rust：不适用。

## 踩过的坑

- 先构建再借设备：借着设备等构建排队，闲置的借用会被 aq 收回（实测）。
- agent-device 的 macos、web 模式会抢前台：桌面和浏览器只用 agent-desktop、agent-browser。
- 桌面端要求屏幕已解锁：`ioreg -n Root -d1 | grep IOConsoleLocked` 为 Yes 时做不了；模拟器和浏览器不受影响。
- agent-desktop 后台模式不能合成按键（`type` 报 POLICY_DENIED），`set-value` 改得了显示但 App 收不到：输入那一步加 `--headed`（会抢前台和光标）；App 用不带 `-g` 的 `open` 启动，带 `-g` 时 headed 输入后窗口会消失。
- 桌面窗口按标题定位，避开用户自己开着的同一个 App。
- 本机常有同一个 App 的旧包，按名字或 bundle id 启动可能打开旧的：每次用 `open <这次编出的 .app 的完整路径>`。
- `snapshot -i` 只列可交互的元素：读计数这类文字用不带 `-i` 的 `snapshot`（agent-device 用 `snapshot --raw`）。
- 界面一变，之前拿到的 ref 就可能失效：重新 `snapshot`，或用 `label=`、`id=` 选择器。
- 新建的模拟器第一次启动 App 要等 runner 起来，首屏可能要 120 秒。
- Android 按名字（`--device`）选设备，两个会话会挤到同一台，后到的报 DEVICE_IN_USE（实测）：只用 aq 给的 `emulator-<端口>` 走 `--serial`。
- Android `--relaunch` 偶发进程关不掉：先 `adb -s <serial> shell am force-stop <包名>` 再打开。
- zsh 不拆分变量里的多个参数：设备、会话参数逐个写，或写进 sh 脚本。
