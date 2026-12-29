# e2e：agent 像用户一样自由探索

## 什么时候用

- 用户的路径因人而异，写死一条路径证明不了：入口多、顺序可变、要看当时的界面决定下一步。
- 要求写起点和逐条检查点，每条都能对着界面判对错；agent 用驱动操作 App，自己决定路径，逐条判定。
- 没有检查脚本；结论来自 agent 对照检查点的判断，所以证据要够别人复核。样例测检查点写得清不清楚，写法和盲判同 [spec-review.md](spec-review.md)。
- 要验的状态正常操作到不了：按 [common.md](common.md)「造场景」造出来再走。
- 不归这里：
  - 只看一个页面：`render`。
  - 一条固定路径就够：`device-flow`，可重复，不靠判断。
  - 纯观感：`human`。
  - 不需要界面的行为：`test`。

## 好的测试

- 检查点写成可观察的结果（"列表最后一条是刚加的待办"），不是"流程走完了"；每个检查点单独给结论：过、拦，或做不到及原因。
- 拦意味着用户真会遇到：至少用一条独立的路径复现过，并说明排除了驱动自己的失误（点偏、输入没送达）。
- 过意味着真成立：读回界面上的实际值确认，不信驱动返回的 `ok`。
- 测这次的代码、从干净状态开始：启动这次构建出的 App，清掉旧数据，用唯一的会话名；结论不依赖别的约束留下的数据。
- 证据是录屏或每个检查点的截图，加每个检查点的判断和依据；走过的路径列出来，别人能照着走一遍。
- 等的是能证明结果的东西：计数、列表里新出现的那一行、新窗口；agent-desktop 里刚输入的字在输入框里就能匹配上，等它证明不了已经提交。agent-browser 打开页面后先 `wait --load load` 或 `wait --text`，再读页面（直接读可能是空的，退出码照样 0）。
- 反例：只截一张"首页打开了"就判过。
- 反例：驱动报 `ok:true` 就当输入成功，没读回输入框的值。
- 反例：接着上一条约束留下的数据操作，结论取决于执行顺序。

## 用什么工具

- Swift/iOS、Android：agent-device（iOS 用 `--udid`、Android 用 `--serial` 指定 aq 给的设备）。
- Web：agent-browser（`--session` 用 aq 给的 browser id）。
- Electron、macOS 原生：agent-desktop（`--session` 用 aq 给的 desktop id）。
- Rust：不适用。

## 踩过的坑

- 驱动报 `ok:true` 不等于 App 收到了（agent-desktop 的 `set-value`、`press --app … return` 都出现过）：以读回界面或数据为准（实测）。
- 收尾一定先 `close`（关 App 和会话），再 `aq release`：设备被 aq 收回后，残留会话的 `close` 会去启动已经删掉的模拟器、报启动失败，会话清不掉，只能在 daemon 上没有别人的会话时停掉 daemon（实测）。
- aq 收回设备时不关驱动会话；daemon 上还有会话时，升级后的新版命令行不肯替换旧 daemon，所有命令报 daemon-busy：升级前先确认没有会话在用，或停掉旧 daemon（会打断上面的会话）（实测）。
- 模拟器是 agent-device 自己启动的，不带包名的 `close` 会把它一起关机，aq 那边看不出来：用 aq 借出时就开着的模拟器，中途别先关机再让 agent-device 去启动（实测）。
- Android 按名字（`--device`）选设备，两个会话会挤到同一台，后到的报 DEVICE_IN_USE：只用 aq 给的 `emulator-<端口>` 走 `--serial`（实测）。
- Android 的 `id=` 写短名匹配不到：写 `snapshot --raw` 里的完整 `<包名>:id/<名字>`（实测）。
- 每行都有同名按钮时，id 和 label 只选得到第一行：在 `snapshot --raw` 里按 y 坐标对上那一行，马上用它的 ref，点完读回是哪一行变了（实测）。
- agent-browser 按名字找控件默认包含就算：`find role button click --name Settings` 会点到 `Reset settings`，还返回成功。加 `--exact`（实测）。
- SwiftUI 开关点外层返回成功但值不变：点完读 `value`，没变就点同一位置没有 label 的里层开关（实测）。
- 开关的 label 不随状态变：读 `selected` 或 `value`，不读 label（实测）。
- `snapshot -i` 只列可交互的元素，读不到计数这类纯文字：用 `snapshot --raw`，按行解析（实测）。
- ref 用最近一次输出里打印的：`snapshot -i`、操作后返回的差异、`find … list` 给的都可以直接用；更早拿到的先重新 `snapshot -i`。
- 新机第一次打开 App 很慢：真机按 90 秒估（实测 59 秒），新建的模拟器按 120 秒估。
- Android `--relaunch` 偶发进程关不掉：先 `adb -s <serial> shell am force-stop <包名>` 再打开（实测）。
- 真机上 `logs start` 会重启 App：在用例开始前启动日志（实测）。
- agent-device 报 `Daemon request timed out` 时 App 可能已经打开了：先 snapshot 看一眼再决定重试。
- agent-device 的 macos 模式会抢前台：macOS App 只用 agent-desktop（实测）。
- agent-desktop 后台 `type` 报 POLICY_DENIED：用 `press --app <App> <键>` 逐键输入、提交点按钮，不抢前台；不带 `--app` 的按键会发给当前前台的 App（实测、源码）。
- agent-desktop 第一次截图会弹屏幕录制确认、抢前台几秒：在用户在场时先截一张（实测）。
- agent-desktop 查状态写 `is <ref> --property checked`，不能把状态当位置参数（实测）。
- 桌面端要求屏幕已解锁：`ioreg -n Root -d1 | grep IOConsoleLocked` 为 Yes 时读不到界面（实测）。
- 本机常有同一个 App 的旧包，按名字或 bundle id 启动可能打开旧的：每次用 `open <这次编出的 .app 的完整路径>`（实测）。
- zsh 不拆分变量里的多个参数：设备、会话参数逐个写，或写进 sh 脚本（实测）。
