# test：单元、集成测试

## 什么时候用

- 约束说的是可观察行为：函数返回值、CLI 输出和退出码、数据迁移前后不丢数据、跨模块或带存储和进程的流程。
- 测一个模块内的逻辑，或跨模块、带真实存储或子进程的流程，都是 `test`；能经公开入口观察的就黑盒测。
- 只收测试用例：约束只列"由哪些测试守着"（`tests`），测试代码和测试命令归项目；不写 `command`、`setup`，不改代码造场景。
- 不归这里：
  - 测试用例造不出的场景（要改代码注入故障、改返回值、走异常分支）：先问用户，记进 `gaps`，还是换手段。
  - 写法约束（禁用调用、依赖方向）：`static`。读源码文本做断言的测试其实该是 `static`，改名就误报、换写法就绕过。
  - 要真设备、真界面才看得到的：`ui-test` 或 `e2e`。
  - "全部测试通过"这类日常卫生：临时测试，不建约束。

## 好的测试

- 一条约束对应确定的几个测试，在 `tests` 里按名字点名；不拿"全部测试通过"充当。
- 名字：函数名匹配 `^(test_)?av_[a-z0-9]+(_[a-z0-9]+)*$`，`av start` 会查。XCTest、pytest 要求 `test` 开头的写 `test_av_…`；内容建议 `<约束名>_<场景>`（约束名的 `-` 换成 `_`），如 `av_todo_open_count_skips_done_items`。名单写函数名本身：Swift Testing 不带 `()`，Rust 不带模块路径，JUnit 不带类名，node、Vitest 写测试的字符串名。同一份记录里名字不能重复。
- 同一个测试跑多个平台：`tests.sh` 每个平台出一份记录、各打印一行 `record=`，构建失败的平台也照样打印，任何一个平台失败就非 0 退出；每份里的同名测试都要过。某个平台的记录里没有这个测试时 `required.py` 看不出来（它不知道哪些测试该在哪个平台跑），审视时核对。
- 测试改名或删除算改约束：同步改名单，用 `av record --change` 写明原因。
- 项目的 `.agents/verify/tests.sh`：跑项目测试（至少覆盖全部 `av_` 测试），每份结果记录打印一行 `record=<路径> format=<xcresult|junit|cargo-text>`，路径相对项目根。有测试失败时非 0 退出；非 0 退出而记录里没有失败的测试，算没跑完整，报 `run-failed`；记录怎么读、缺了、跳过、预期失败怎么判，都由 `required.py` 统一处理，各约束不再自己核对计数。
- 失败意味着约束写的结果真坏了，通过意味着它真成立：断言可观察结果，不断言实现细节；重构内部不让它失败，行为一变它必须失败。
- 确定：时间、时区、随机数、网络都固定或注入；每个测试自己准备数据，不依赖执行顺序和别的测试留下的数据。
- 失败信息写出期望和实际，读一眼就知道坏在哪。
- 测试抓得住违规、重构不误报（效果见 `constraint.md`「样例」）：落地和改约束时在临时副本里手写几个改坏的版本（每个关键断言对应的逻辑各改坏一处），`required.py --root <副本> --only <约束>` 都要拦；再做一个不改行为的重构，要过。不留样例文件，每个版本的改动和结果按 `common.md` 留证据，登记方式见 `constraint.md`「落地」。
- 反例：只断言"没抛错"或"返回非空"，返回错的值也过。
- 反例：靠上一个测试写进数据库的数据，单独跑或换顺序就失败。
- 反例：`vi.mock` 把被测模块本身换掉，测的是 mock。

## 用什么工具

- `tests.sh` 按栈产出 `required.py` 认的记录：
  - Xcode 工程、Swift 包：`xcodebuild test -resultBundlePath <路径>`（Swift 包用 `-scheme <包>-Package`），`format=xcresult`；脚本用 `xcrun xcresulttool get test-results tests` 读，逐条分得清 Passed、Failed、Skipped、Expected Failure。
  - Rust：`cargo test`，把完整输出存成文件，`format=cargo-text`。
  - Node：`node --test --test-reporter=junit --test-reporter-destination=<文件>`，`format=junit`。
  - 其他能出 JUnit XML 的（pytest `--junitxml`、Gradle 的 `build/test-results/`、Vitest `--reporter=junit`）：`format=junit`。
- Swift/iOS：Swift Testing（新测试）、XCTest（已有的）。
- Rust：cargo test；assert_cmd（CLI）、insta（输出快照）、proptest（数据不变量）。
- Android：JUnit 4 + Robolectric + Truth；类和包级边界用 ArchUnit。
- Web：Vitest。
- Electron/Node：node:test；Electron 主进程逻辑用 Vitest mock 掉 `electron`。

## 踩过的坑

- `swift test` 产不出 xcresult，`xcrun swift test` 也一样；它的 `--xunit-output` 把 `XCTSkip` 和 `withKnownIssue` 都记成通过，XCTest 部分还要加 `--parallel` 才写文件（实测）：Swift 包也用 `xcodebuild test` 出 xcresult。
- `cargo test -q` 只打点，不打 `test <名> ... ok` 行（实测）：`tests.sh` 里不加 `-q`。稳定版没有 JSON 格式（`-Z unstable-options` 只在 nightly，实测）。
- Rust 测试名里有 `__` 会报 `non_snake_case`（实测）：命名规则只允许单下划线。
- node 的 todo 测试在 JUnit 里同时带 `failure` 和 `<skipped type="todo">`（实测）：`required.py` 按预期失败算，不当作普通失败。
- Rust 项目加 `.cargo/config.toml` 换掉 `runner`，能打印假的 `test <名> ... ok` 行（实测）：`required.py` 只读记录、看不出来，审视时核对 `tests.sh` 和 cargo 配置没有换 runner；拦不住时问用户记成缺口。
- 实现里嗅探测试环境（`CARGO_MANIFEST_DIR`、测试设的 `XDG_*_HOME`）走另一条路，测试拦不住（实测）：问用户记成缺口。
