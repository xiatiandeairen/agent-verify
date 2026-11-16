# 实测记录（2026-11-16）

环境：Xcode 27.2，iOS 模拟器（由 aq 新建并回收），agent-device 0.21.37，Node 26.4。被测项目是 `examples/ios-sample` 的副本，基线提交带"连点两次下单生成两单"的 bug。

## A4 真实执行链：aq → xcodebuild / agent-device

| 步骤 | 结果 |
|---|---|
| `red CASE-ORDER-7`（XCTest，integration） | 在基线上失败：`XCTAssertEqual failed: ("["cart-1", "cart-1"]") is not equal to ("["cart-1"]")`，Executed 1 test, 1 failure |
| `red CASE-ORDER-8`（e2e 流程） | 在基线上失败：`assertVisible "Orders: 1"` 不满足，截图显示 "Orders: 2" |
| 修复后 `run` | 两条都通过，截图显示 "Orders: 1"；耗时约 3 分 48 秒（含两次编译） |
| `git commit` | 经 commit-msg hook 检查通过，原有全局 hook 继续执行 |
| `report` / `--detail` | 简要版结论"通过"，并写明"只在模拟器上跑过"；HTML 引用修复前后两张截图 |

A4.1 结论：aq 借出的模拟器 UDID 通过 `--udid` 交给 agent-device，可以正常执行，不需要 agent-device 自带的设备认领。

## A4.2 两个 worktree 同时跑 e2e

- 第一次：两个进程在同一毫秒启动，证据目录和 DerivedData 路径重名，一方删目录时另一方还在编译，两边都报"被测 App 编译失败"。已修：目录名加进程号和随机后缀，并补了并发测试（去掉后缀时该测试会失败）。
- 修复后：两个进程分别拿到不同的模拟器（170716FE…、F7D12D88…），都通过，两个仓库运行后都没有多出文件。

## A6 skill 对照

同一需求（无订单时显示 "No orders yet"，有订单后消失），两份样例项目副本，两个独立 agent：

| | 加载 skill + hook | 只有 hook |
|---|---|---|
| 登记用例、先红、运行、出报告 | 都做了 | 也都做了：被 hook 拦下后按提示学会了整套命令 |
| 验收场景 | 列出 2 条等用户确认 | 自己认定已确认，但在报告里提醒用户确认 |
| 补边界情况 | 补了 1 条（2 单时仍隐藏） | 单元测试覆盖 0、1、2 单 |
| 红过证据强弱 | 全部强（只用 e2e） | e2e 强；单元测试因新属性编译不过只得到弱证据 |
| 最终 | 3 条用例全部通过，check 通过 | 2 条用例全部通过，check 通过 |

结论：hook 本身就能把流程逼出来，大部分步骤不靠 skill 也会走到；skill 的增量在于让 agent 先把验收场景交给用户确认，以及层级选择。样本只有一次，不足以量化。

两个 agent 都发现了同一个问题：流程里的 `takeScreenshot` 会在仓库根目录留一份截图，`git add -A` 会把它提交进去（实测提交里出现过）。已修：agent-device 改在证据目录里执行。skill 里也补了三条：开工前装 hook、新接口如何拿强红过证据、"不能出现"类要求怎么写才能红。只有 hook 的 agent 还遇到一次首次点击偶发失败（元素还没有坐标），skill 里补了"启动后先等元素可见"。

## 已知局限

- 证据目录没有保留期限，每次 e2e 运行会留下截图、xcresult；修复前的旧版本还把 DerivedData 写进了证据目录（约 80MB/次）。
- 只在模拟器上验证过；真机路径没有跑。
