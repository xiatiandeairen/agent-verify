# static：lint、compile

## 什么时候用

- `lint`：一种具体的有害写法能从源码上认出来：禁用调用、依赖方向、调用规范、声明没被放宽（`internal` 仍是 `internal`）。正常构建只报 warning 的写法（调弃用 API）也算，用加严的编译参数编一遍、按诊断分组筛。
- `compile`：边界由编译器守着（可见性、没声明的依赖、`unavailable`、`DeprecationLevel.ERROR`），要证明违规写法编不过，并且报的正是这条约束要的那个错误。
- 不归这里：
  - 纯风格和格式：交给项目自己的 formatter，不建约束；编译器无条件保证的也不建。
  - 要跑起来才知道对错的：`test`。
  - 依赖图、产物、改动历史（"只能新增"）：`script`。

## 好的测试

- 拦下意味着代码里真有那种写法：按语法树匹配，注释和字符串里的同名文字不误中；要名字解析才拦得住的（别名、再导出）换带名字解析的 lint。
- 过意味着范围内真的没有：范围取全部同类文件减豁免目录，改名、挪目录、新建模块仍在范围里。
- 工具的规则和配置钉死在约束目录：项目的 lint 配置、子目录新放的配置、行内豁免注释、基线文件都盖不掉它。
- `compile` 的片段放在被测代码外面，从外面用违规写法：编译成功算拦；失败且诊断含预期内容算过；失败但诊断不对算检查出错。
- 拦下时输出指到文件和行，带约束名和原因。
- 反例：用正则 `\bprint\(` 扫源码，`let p = print; p("x")` 照样过，注释里的 print 反被误报。
- 反例：`compile` 检查只看"编译失败了"，片段里一个拼写错误就让它永远过。

## 用什么工具

- 跨栈：ast-grep（lint 默认）。
- Rust：clippy（`disallowed-methods`、`disallowed-types`，要名字解析时）；`compile` 用 trybuild。
- Swift/iOS：SwiftLint；编译器加严参数（`-Werror <诊断分组>`）；`compile` 在临时 SwiftPM 包里编违规片段，要 iOS SDK 时用 xcodebuild。
- Android：Android Lint（资源 XML、Manifest、要类型信息时）；`compile` 在副本里加违规文件再 Gradle 编译。
- Web：ESLint（含 eslint-plugin-vue）；类型检查用 vue-tsc 或 tsc。
- Electron/Node：ESLint（`no-restricted-*`、eslint-plugin-n）。

## 踩过的坑

- ast-grep 扫描路径不存在或文件读不了时只打印 ERROR、退 0（实测）：包装脚本先查路径，输出里有 `^ERROR` 就算检查出错。
- ast-grep 规则省略 `severity` 时命中只报 help、退 0（实测）：显式写 `severity: error`，命令再加 `--error=<规则 id>`。
- ast-grep 的 `pattern` 匹配不到宏调用内部，如 `vec![Command::new("x")]`（实测）：加一支 `kind: token_tree` + `regex`。
- ast-grep 挡不住带 id 的 `// ast-grep-ignore: <id>`（实测）：包装脚本 grep 范围内的 `ast-grep-ignore`，有就拦。
- ast-grep 默认跳过 `.gitignore` 里的文件和隐藏目录（实测）：加 `--no-ignore` 的 vcs、dot、exclude、global、hidden 五项，再用规则的 `ignores` 扣掉 `node_modules`、`target`。
- ast-grep 整个跳过 `.vue` 文件（实测）：`.vue` 用 eslint-plugin-vue。
- ast-grep 只扫本语言扩展名，Rust `include!("impl.txt")` 里的真代码看不到（实测）：另拦 `include!`，或问用户记成缺口。
- clippy 发现违规和编译失败都退 101（实测）：用 JSON 输出按 `.message.code.code` 计数再定退出码。
- SwiftLint 有违规退 2；不带 `--strict` 时只有 warning 退 0（实测）：带 `--strict`，按报告计数再转退出码。
- SwiftLint 子目录放 `.swiftlint.yml` 能关掉规则（实测）：`--config` 钉死约束目录里的配置。
- swift-format 的 CLI 不能只跑一条规则（实测）：不用它承载约束。
- SwiftPM 的 `--explicit-target-dependency-import-check` 默认只给 warning、退 0，要写成 `error`；它也不拦经间接依赖可见的模块（实测）。
- Swift 告警升级参数后写的覆盖先写的，`-Werror G -Wwarning G` 最终是 warning（实测）：升级参数放在命令最后。
