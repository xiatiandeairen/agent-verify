# test：unit、integration、white-box

## 什么时候用

- 规则说的是可观察行为：函数返回值、CLI 输出和退出码、数据迁移前后不丢数据、跨模块或带存储和进程的流程。
- `unit` 测一个模块内的逻辑；`integration` 跨模块、带真实存储或子进程。两者都是黑盒：不改代码，只经公开入口观察。
- `white-box`：正常跑造不出的场景（注入故障、改返回值、走异常分支），在 `setup` 里改代码构造，跑完还原。
- 不归这里：
  - 写法规则（禁用调用、依赖方向）：`static`。读源码文本做断言的测试其实是 `script`，改名就误报、换写法就绕过。
  - 要真设备、真界面才看得到的：`ui-test` 或 `e2e`。
  - "全部测试通过"这类日常卫生：临时测试，不建规则。

## 好的测试

- 一条规则对应确定的几个测试，按名字点名；不拿"全部测试通过"充当。
- 失败意味着规则写的结果真坏了，通过意味着它真成立：断言可观察结果，不断言实现细节；重构内部不让它失败，行为一变它必须失败。
- 检查自己核对执行了几个、跳过了几个：0 条执行、被跳过、标成预期失败或待办都算拦。
- 确定：时间、时区、随机数、网络都固定或注入；每个测试自己准备数据，不依赖执行顺序和别的测试留下的数据。
- 失败信息写出期望和实际，读一眼就知道坏在哪。
- `white-box` 的改动只造场景，不碰被测逻辑本身；改了什么写进证据，审视的人能对上。
- 反例：只断言"没抛错"或"返回非空"，返回错的值也过。
- 反例：靠上一个测试写进数据库的数据，单独跑或换顺序就失败。
- 反例：`vi.mock` 把被测模块本身换掉，测的是 mock。

## 用什么工具

- Swift/iOS：Swift Testing（新测试）、XCTest（已有的）；结果从 xcresult 读。
- Rust：cargo test 或 cargo-nextest；assert_cmd（CLI）、insta（输出快照）、proptest（数据不变量）。
- Android：JUnit 4 + Robolectric + Truth；类和包级边界用 ArchUnit。
- Web：Vitest。
- Electron/Node：node:test；Electron 主进程逻辑用 Vitest mock 掉 `electron`。

## 踩过的坑

- `cargo test <过滤词>` 匹配 0 个测试时退 0（实测）：解析 `N passed; M filtered out`，核对执行数。
- `swift test --filter` 一条没匹配上时只打印 `warning: No matching test cases were run`、退 0（实测）：读结果计数。
- `node --test --test-name-pattern` 一个没匹配上时，把文件本身算成一个通过的测试（examples 里的检查确认过）：按测试名找它自己的 `ok` 行，不只看计数。
- 有的工程 `xcodebuild test` 失败也退 0，进程崩溃后剩下的用例不执行也不计失败：从 xcresult 读通过、失败、跳过数。
- `XCTSkip`、`@Test(.disabled)`、`withKnownIssue` 都退 0，`withKnownIssue` 还记为通过（实测）：核对跳过数和预期失败数都为 0。
- Rust 项目加 `.cargo/config.toml` 换掉 `runner`，或在 `Cargo.toml` 用 `[[test]] path` 把同名目标换成空测试，都能骗过计数（实测）：检查要拦住换 runner、替换测试目标这类骗计数的写法（例如核对输出里的 `Running tests/<目标>.rs`），不误伤正常的 cargo 配置。
- 实现里嗅探测试环境（`CARGO_MANIFEST_DIR`、测试设的 `XDG_*_HOME`）走另一条路，测试拦不住（实测）：问用户记成缺口。
