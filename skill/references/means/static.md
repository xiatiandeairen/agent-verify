# static：不跑业务代码就能判的

判官有三种，按约束挑：规则匹配（lint，读源码写法）、编译器（编违规片段，证明编不过）、脚本（读产物、依赖图、改动历史）。它们只是判官不同，写法、退出码、样例的要求一样。

## 什么时候用

- 规则匹配：一种具体的有害写法能从源码上认出来：禁用调用、依赖方向、调用规范、声明没被放宽（`internal` 仍是 `internal`）。正常构建只报 warning 的写法（调弃用 API）也算，用加严的编译参数编一遍、按诊断分组筛。
- 编译器：边界由编译器守着（可见性、没声明的依赖、`unavailable`、`DeprecationLevel.ERROR`），要证明违规写法编不过，并且报的正是这条约束要的那个错误。
- 脚本：约束落在源码写法之外，又能被机器确定地判：
  - 产物：发布包的体积、内容、权限、fuse，打包后有没有禁用模块。
  - 接口面和依赖：公开 API、preload 暴露面、模块方向、不许依赖某个包、间接依赖。
  - 数据迁移：已发布的迁移文件、schema 版本。
  - 改动约束："只能新增、不能修改"、"这次改动不许碰某些文件"、"不许新增豁免注释"。
- 项目自己的 lint 已经守着这件事：检查命令直接用它，不另抄一份规则。项目没有守着时，规则和配置才跟着约束放。
- 不归这里：
  - 纯风格和格式：交给项目自己的 formatter，不建约束；编译器无条件保证的也不建。
  - 要跑起来才知道对错的：`test`；迁移前后数据不丢也是 `test`。
  - 噪声大到多次测量也判不稳的性能阈值：不建约束。

## 好的测试

- 拦下意味着代码里真有那种写法：按语法树匹配，注释和字符串里的同名文字不误中；要名字解析才拦得住的（别名、再导出）换带名字解析的 lint。脚本判的是实际解析结果（`resolve` 里的实际版本、真实包名、构建出的产物），不是声明或文件名。
- 过意味着范围内真的没有：范围取全部同类文件减豁免目录，改名、挪目录、新建模块仍在范围里。产物检查自己从头构建、写死产物路径，找不到或找到多个算检查出错；层级不明的节点判违规，不跳过。
- 盖不掉：规则跟着约束放的，项目的 lint 配置、子目录新放的配置、行内豁免注释、基线文件都改变不了结论。
- 编译器判的：片段放在被测代码外面，从外面用违规写法；编译成功算拦；失败且诊断含预期内容算过；失败但诊断不对算检查出错。
- 改动约束拿整段改动和基线比，包括未提交、未跟踪的文件；基线解析不出来（浅克隆、分支不存在）算检查出错。
- 确定：输出排序，不读时间、网络和目录遍历顺序。
- 阈值、白名单、例外都和检查脚本放在一起、写明出处；过期的例外能被检查发现。
- 拦下时输出指到文件和行，带约束名和原因。
- 样例按检查读什么来选形式，换台机器能复现、业务代码改了不失效：
  - 读源码文本的：只含相关文件的最小目录。
  - 读编译结果的：最小工程；离不开真实工程（要项目的构建配置、生成步骤）的，只放一份文字说明，写清在项目副本里改哪一处，照着改了再在副本里跑检查。
  - 读产物、依赖图的：给脚本留输入注入口（如 `--describe fixture.json`），样例直接喂构造的输入，不用真编译。
- 编译流程已经守着的（编译开关、lint 配置），检查只确认开关还开着，不重新编一遍：批量执行时会先真编译一次，编译没过整批不算数。开关读解析后的配置：没有改动时第二次构建的日志里没有开关（Rust、Swift 实测），开关关掉后违规代码照样编译成功（Rust 实测）。
- 反例：用正则 `\bprint\(` 扫源码，`let p = print; p("x")` 照样过，注释里的 print 反被误报。
- 反例：编译器判的检查只看"编译失败了"，片段里一个拼写错误就让它永远过。
- 反例：只看最近一个提交的改动，先 `git rm` 再加回改过的同名文件，分两个提交，逐个看都合法。
- 反例：体积检查量的是上次构建留下的 debug 产物。

## 用什么工具

- 跨栈：ast-grep（规则匹配默认）；git（改动约束）；Python 标准库或 shell 脚本；项目在用的迁移工具自带校验和时优先用它（如 Atlas 的 `atlas.sum`）。
- Rust：clippy（`disallowed-methods`、`disallowed-types`，要名字解析时）；编译器判的用 trybuild；`cargo metadata`；cargo-deny；hyperfine（耗时）。
- Swift/iOS：SwiftLint；编译器加严参数（`-Werror <诊断分组>`）；编译器判的用 `swiftc -typecheck` 编片段，要 iOS SDK 时用 xcodebuild；`swift package describe --type json`；XcodeProj；Tuist 工程用 `tuist inspect dependencies`。
- Android：Android Lint（资源 XML、Manifest、要类型信息时）；编译器判的在副本里加违规文件再 Gradle 编译；modules-graph-assert；apkanalyzer；Gradle 自定义任务。
- Web：ESLint（含 eslint-plugin-vue）；类型检查用 vue-tsc 或 tsc；dependency-cruiser；size-limit。
- Electron/Node：ESLint（`no-restricted-*`、eslint-plugin-n）；Node 脚本（`node:assert`）；@electron/fuses、@electron/asar、size-limit。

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
- SwiftLint 子目录放 `.swiftlint.yml` 能关掉规则（实测）：`--config` 钉死这条检查用的配置。
- swift-format 的 CLI 不能只跑一条规则（实测）：不用它承载约束。
- SwiftPM 的 `--explicit-target-dependency-import-check` 默认只给 warning、退 0，要写成 `error`；它也不拦经间接依赖可见的模块（实测）。
- Swift 告警升级参数后写的覆盖先写的，`-Werror G -Wwarning G` 最终是 warning（实测）：升级参数放在命令最后。
- SwiftPM 并行编译时一个文件失败会取消其他文件，同一样例时过时拦（实测）：编片段用单进程的 `swiftc -typecheck -wmo`。
- 编译器输出带 ANSI 颜色码，按 `文件:行: error:` 解析会漏（实测）：解析前去掉颜色码。
- 编译片段漏了运行上下文（如 `@MainActor`），先报出的隔离错误盖住了要测的那个错误（实测）：检查把"出现预期外的错误"算检查出错，片段补齐上下文。
- `git mv` 改名再改内容显示为 `R096`，只过滤 `M` 看不到（实测）：`--no-renames --diff-filter=a`，改名拆成删除加新增。
- 只和 HEAD 比会漏掉工作区改动：用 `git diff-index <基线>` 比工作区，未跟踪文件另用 `git ls-files --others` 列（不加 `--exclude-standard`）。
- `git replace` 能让 diff 变空（实测）：git 命令加 `--no-replace-objects`。
- 改名后的文件按新增算，里面原有的豁免注释也会被"不许新增豁免"的检查报出（实测）：宁可多拦，问用户是否接受。
- `cargo metadata` 依赖成环时完整解析退 101，`--no-deps` 退 0（实测）：完整解析的非 0 算检查出错，不算过。
- `[patch]` 指定的版本不符要求时 cargo 只给 warning（实测）：读 `resolve` 里的实际版本，不信声明。
- Rust 的 `#[path = "../../b/src/x.rs"]`、`include!`、符号链接不产生依赖边，`cargo metadata` 看不到（实测）：另用 ast-grep 拦指向 crate 外的 `#[path]` 和带 `..` 的 `include!`。
- 样例要编译、换了 SDK 或工具链版本就编不过：样例里只放违规那几行和它直接依赖的声明；编不过时检查退 2，不会被当成"对不上"。
