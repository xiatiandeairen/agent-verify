# 驱动

界面用例用驱动操作 App 时读这里：用哪个驱动、怎么指定 aq 给的设备，以及踩过才知道的坑。

## 用哪个驱动

具体命令现查 `<驱动> --help`。

| 端 | 驱动 | 要点 |
|---|---|---|
| iOS、Android | agent-device | iOS 用 `--udid`、Android 用 `--serial` 指定 aq 给的设备 id，`--session <唯一名>` |
| 浏览器 | agent-browser | `--session <aq 给的 browser id>`，默认后台 |
| macOS App | agent-desktop | `--session <aq 给的 desktop id>`，默认后台 |

## 已知限制

踩过才知道、现查查不到的：

- agent-device 的 macos、web 模式会抢前台；桌面和浏览器只用上表里的驱动。
- 桌面端要求屏幕已解锁：`ioreg -n Root -d1 | grep IOConsoleLocked` 为 Yes 时桌面用例做不了。模拟器和浏览器不受影响。
- agent-desktop 后台模式不允许合成按键（`type` 报 POLICY_DENIED），`set-value` 改得了输入框的显示但 App 收不到。macOS 上输入文字只能在 `type` 那一步加 `--headed`，会抢前台和光标；App 用不带 `-g` 的 `open` 启动，带 `-g` 时 headed 输入后窗口会消失。
- 桌面窗口按标题定位，避开用户自己开着的同一个 App。
- 本机常有同一个 App 的多个旧包（以前编的、别的会话编的）。按名字或 bundle id 启动（`agent-desktop launch <名字>`、`open -b`）可能打开旧的那个；每次启动、重启都用 `open <这次编出的 .app 的完整路径>`（`agent-desktop launch` 不收路径）。
- `snapshot -i` 只列可交互的元素，读计数这类文字用不带 `-i` 的 `snapshot`（agent-device 是 `snapshot --raw`）。
- 界面一变，之前 `snapshot` 拿到的 ref 就可能失效；重新 `snapshot`，或用 `label=`、`id=` 选择器。
- 新建的模拟器第一次启动 App 要等 runner 起来，首屏可能要 120 秒。
- Android 只用 aq 给的 `emulator-<端口>` 走 `--serial`，不按名字（`--device`）选：aq 起的几台模拟器显示名相同，按名字选会让两个会话挤到同一台，后到的报 DEVICE_IN_USE（2026-11-18 实测：按名字同时 open 1/2 失败，按 serial 3 轮 6/6 成功）。
- Android 用 `--relaunch` 偶发"进程关不掉"；先 `adb -s <serial> shell am force-stop <包名>` 再打开。
- zsh 不拆分变量里的多个参数；设备、会话参数逐个写，或写进 sh 脚本。
