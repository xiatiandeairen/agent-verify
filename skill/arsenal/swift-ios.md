# 武器库：Swift / iOS

目录：lint · 编译期的边界 · test · script · ui-test

核对日期 2026-11-24；标"未核实"的用到时先实测。标"实测"的是在 Xcode 27.2（Swift 6.4.2）上跑过最小例子。

所有检查都按同一个形态写：一个放在规则目录 `.agents/verify/constraints/<领域>/<名字>/`（下文写作 `<规则目录>`）里的包装脚本，退出码 0 = 过、1 = 拦、2 = 检查出错；拦时第一行打印约束名，命中位置排序后输出。下面只写每类工具在这个形态里要注意的地方。

## lint

- 默认用 ast-grep（见 [common.md](common.md)）；ast-grep 表达不了、或别名等绕法太容易时，用 SwiftLint。SwiftLint 的优势在内置规则（`file_length`、`nesting`、`force_unwrapping` 等，[规则目录](https://realm.github.io/SwiftLint/rule-directory.html)）和要类型信息的 analyzer 规则（`unused_import`、`explicit_self`）。
- SwiftLint 0.65.1（[releases](https://github.com/realm/SwiftLint/releases)，[README](https://github.com/realm/SwiftLint)）。正则规则写在 `custom_rules`：`regex`、`included`、`excluded`、`match_kinds`（例如只在 `identifier` 里匹配，注释和字符串不命中）、`severity`、`message`（[Defining Custom Rules](https://github.com/realm/SwiftLint#defining-custom-rules)）；Swift 写的原生规则要用 Bazel 自编 SwiftLint，成本高。
- ast-grep 0.51.3 的 Swift 语法树（实测）：
  - 隐式解包类型 `T!` 里的 `!` 是匿名节点，写 `kind: '!'` 报 Illegal character，`has: { field: type }` 也匹配不到；只能在 `type_annotation`、`parameter` 和声明节点上用 `regex`。
  - `init!` 的 `!` 是 `init_declaration` 下的 `bang` 子节点；前缀取反 `!x` 也是 `bang`，配合 `postfix_expression` 才分得开。
  - `x!!` 解析成 `ERROR` 加 `custom_operator`。
- 哪些文件进构建（实测）：SwiftPM 不编隐藏目录里的文件，也不编大写扩展名 `.Swift`；会编符号链接目录里的文件。挪进隐藏目录、改扩展名的绕法在 Swift 包里不生效，扫描范围照样包括它们，多拦无害。
- 格式归 swift-format 604.0.0（[releases](https://github.com/swiftlang/swift-format/releases)，随工具链发布，`xcrun swift-format`）。它只能开关内置规则，CLI 不能只跑一条（实测），不拿来写约束。

### 写成检查

- 命令：`swiftlint lint --config <规则目录>/swiftlint.yml --strict --quiet --no-cache --only-rule <规则 id> --reporter json <路径...>`
  - `--config` 钉死专用配置：显式给了 `--config`，子目录的嵌套 `.swiftlint.yml` 不生效（[Nested Configurations](https://github.com/realm/SwiftLint#nested-configurations)，实测）。
  - `--only-rule` 只跑一条，可重复，会忽略配置里的 `only_rules`、`opt_in_rules`、`disabled_rules`；自定义规则的 id 也能传（实测）。
  - `--strict` 让 warning 也算违规；不带时只有 warning 的退出 0（实测）。`--strict` 和 `--lenient` 同时给会报错退出（[源码](https://github.com/realm/SwiftLint/blob/0.65.1/Source/SwiftLintFramework/LintOrAnalyzeCommand.swift)）。
  - 加 `--force-exclude`，否则命令行点名的文件不受 `excluded` 约束（`swiftlint lint --help`）。
- 退出码：有违规时 2（源码 `exit(2)`，实测）；配置错误、找不到可检查文件时的退出码未核实。所以包一层：用 JSON 报告按 `rule_id` 计数，命中退 1，没命中但非 0 退 2（JSON 字段名 `rule_id`、`file`、`line` 未核实）。

```sh
#!/bin/sh
name=<约束名>; rule=<规则 id>
root=$(git rev-parse --show-toplevel) || exit 2
out=$(swiftlint lint --config "$root/.agents/verify/constraints/$name/swiftlint.yml" \
  --strict --quiet --no-cache --force-exclude --only-rule "$rule" --reporter json <路径...>); code=$?
hits=$(printf '%s' "$out" | jq -r --arg r "$rule" '.[] | select(.rule_id == $r) | "\(.file):\(.line)"' | sort -u)
[ -n "$hits" ] && { echo "$name"; echo "$hits"; exit 1; }
[ "$code" -ne 0 ] && exit 2
exit 0
```

- 关掉行内豁免：SwiftLint 没有忽略 `// swiftlint:disable` 的开关（未核实）。配一条守护检查扫本次新增的 `swiftlint:disable`（带本规则 id 或 `all`），做法见 common.md 的 git 检查。
- analyzer 规则：`swiftlint analyze --compiler-log-path <完整 xcodebuild 日志>`，要先完整编译一遍（实测）；构建配置写进检查命令。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 行内关规则 | `// swiftlint:disable <规则>`、`disable all`、`disable:next`、`:this`、`:previous`（[Disable rules in code](https://github.com/realm/SwiftLint#disable-rules-in-code)）；加了退出 0（实测） | 守护检查扫新增 disable 注释；生成代码里合法的 `disable all` 列为例外 |
| 嵌套配置 | 子目录放 `.swiftlint.yml` 写 `disabled_rules: [custom_rules]`；裸跑时违规消失（实测） | `--config` 钉死，实测仍拦 |
| 配置里排除 | 根配置 `excluded`、`disabled_rules`、`only_rules`，或单条规则的 `excluded` 正则 | 专用配置放规则目录（改了会出现在报告的"规则改动"里） |
| 降成 warning | `severity: warning` + `strict: false`；`--lenient`；配置 `lenient: true` | 命令写死 `--strict`；专用配置里规则写 `severity: error` |
| 基线 | `--baseline <文件>` 过滤已有违规（实测） | 命令不带 `--baseline` |
| 规则自留的豁免 | 正则里留的 `(?m)^(?![^\n]*xxx-ok:)` 之类放行标记 | 出样例时逐个试；放行标记写进约束的 `rule` |
| 躲开正则 | `let l = view.layer; l.borderColor = nil` 躲过 `\blayer\.borderColor\s*=`（实测）；拆成多行 | 改用 ast-grep 按语法匹配；拦不住的写进 `gaps` |
| 工具缺失放行 | 脚本里 `which swiftlint` 失败只打印 warning | 工具缺失退 2 |
| swift-format | `// swift-format-ignore`、`-ignore-file`、`.swift-format-ignore`（命令行点名的文件也受它管，实测）、子目录 `.swift-format`、去掉 `--strict`（[IgnoringSource.md](https://github.com/swiftlang/swift-format/blob/main/Documentation/IgnoringSource.md)） | 只用于格式，不承载约束 |

## 编译期的边界

访问级别（`package`，[SE-0386](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0386-package-access-modifier.md)）、不导出成 product 的 target 包外 import 不到、Swift 6 语言模式加 `SWIFT_STRICT_CONCURRENCY=complete`、每个文件显式 import（[SE-0444](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0444-member-import-visibility.md)）、`@available(*, unavailable)` 由每次编译守着；要守的是"违规写法编不过"和"声明没被放宽"，分开写（取舍见 land.md）。正常构建只给 warning 的写法不在此列，用更严的编译参数当 lint 查。

| 要守的 | `type` | 工具 |
| --- | --- | --- |
| 从包外、别的 target 用 `internal` 项或调被禁 API 编不过 | `compile` | 编译失败检查：编译一个违规片段 |
| 声明仍是 `internal`/`package`/`private`；被禁 API 仍标着 `@available` | `lint` | ast-grep 规则 |
| target 没有某依赖、不导出成 product | `script` | 分层脚本（script 节） |
| 工程仍开着 Swift 6、严格并发、告警升级 | `script` | 读构建设置 |
| 项目代码里没有正常构建只报 warning 的写法：调弃用 API、import 没声明的 target | `lint` | 编译器当 lint：加严参数编一遍，按诊断分组筛命中 |

### 编译失败检查（compile）

- 片段放规则目录，脚本在副本外的临时目录建一个 SwiftPM 包，以 path 依赖引用被测包，片段做违规用法（`import Core; Core.internalThing()`），用独立 `--scratch-path` 编译。判定：编译成功 → 1（边界失守）；失败且诊断含预期内容（例如 `is inaccessible due to 'internal' protection level`）→ 0；失败但诊断不含预期 → 2（别的编译错误）。`swiftc` 有 error 时退出 1（实测）。
- 要 iOS SDK 的片段用 xcodebuild 编：`-destination 'generic/platform=iOS Simulator' -derivedDataPath <独立目录>`，不用启动模拟器。有的工程里 xcodebuild 失败也返回 0（失败的具体码未核实），按日志判，不信退出码。
- 片段和脚本都在规则目录里，改了会出现在"规则改动"里。

### 编译器当 lint（lint）

- 弃用当禁用：给 API 标 `@available(*, deprecated, message:)`，再把 `DeprecatedDeclaration` 分组升成 error（[SE-0443](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0443-warning-control-flags.md)）。只适用于能改声明的 API。
- SPM：`swift build --package-path <包> -Xswiftc -Werror -Xswiftc DeprecatedDeclaration`，分组名印在诊断末尾，例如 `[#DeprecatedDeclaration]`（实测）。xcodebuild：`xcodebuild build -scheme <S> -configuration <C> -destination 'generic/platform=iOS Simulator' -derivedDataPath <独立目录> SWIFT_WARNINGS_AS_ERRORS_GROUPS=DeprecatedDeclaration`（[Swift.xcspec](https://github.com/swiftlang/swift-build/blob/main/Sources/SWBUniversalPlatform/Specs/Swift.xcspec)）。
- 同包内 import 了没声明的 target：默认只给 warning、退出 0；加 `--explicit-target-dependency-import-check error` 变 error、退出 1（实测，[SwiftBuild.md](https://github.com/swiftlang/swift-package-manager/blob/main/Sources/PackageManagerDocs/Documentation.docc/SwiftBuild.md)）。它不拦经间接依赖可见的模块（C→B→A 时 C 直接 `import A` 能过，实测），native 构建路径会跳过带生成源码或插件的 target（[源码](https://github.com/swiftlang/swift-package-manager/blob/main/Sources/Build/BuildOperation.swift)）；依赖方向用分层脚本。
- 包装脚本按日志判，不按退出码：诊断里有本约束的分组或被禁符号名 → 1；没有 `** BUILD SUCCEEDED **`（SPM 是非 0 退出）→ 2；否则 0。构建配置、destination、产物目录写进命令，`-derivedDataPath` 或 `--scratch-path` 用独立目录。

### 声明守护（lint、script）

- 访问级别、`@available`：ast-grep 规则匹配目标声明，修饰符放宽或标注被删就拦。
- 构建设置：`xcodebuild -showBuildSettings -json -scheme <S> -configuration <C>` 读 `SWIFT_VERSION`、`SWIFT_STRICT_CONCURRENCY`、告警升级项（JSON 结构未核实，先跑一次看输出）；SPM 读 `swift package describe --type json`。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 放宽访问级别 | `internal` 改 `public`、`package` 改 `public` | 编译失败检查编过即拦；ast-grep 守声明 |
| 补依赖声明 | `Package.swift`、`Project.swift` 里加一条 | 分层脚本（script 节） |
| 间接依赖 | 经别的 target 可见就能 import | 分层脚本算闭包，或写进 `gaps` |
| `@testable import` | 带 `-enable-testing` 的模块，测试能访问 `internal` | 约束只管非测试 target 时在 `rule` 里写明 |
| 改声明本身 | 删掉被禁 API 的 `@available`；在弃用上下文里调用弃用 API 不报告警（未核实） | ast-grep 守标注 |
| 告警升级被覆盖 | `-warnings-as-errors -no-warnings-as-errors`、`-Werror G -Wwarning G` 最终是 warning（SE-0443，实测）；target 层设置改成 `NO`；`-suppress-warnings`、`unsafeFlags(["-w"])` | 升级参数写在脚本里、放命令最后（未核实：命令行 `-Xswiftc` 是否排在 manifest `unsafeFlags` 之后，用样例试）；工程设置用构建设置脚本守 |
| 并发逃生口 | `@preconcurrency import`、`nonisolated(unsafe)`、`@unchecked Sendable`（未核实，[Concurrency](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/concurrency/)） | ast-grep 规则拦新增 |
| 条件编译 | `#if DEBUG`、`#if canImport(...)` 里放违规 | 命令写明配置；要两种配置都守就编两遍 |
| 远程依赖 | manifest 的 `treatAllWarnings` 对远程依赖不生效（[SE-0480](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0480-swiftpm-warning-control.md)） | 约束只管本仓库代码时在 `rule` 里写明 |

## test

- 新测试用 Swift Testing（`@Test`、`#expect`，随工具链发布，[文档源](https://github.com/swiftlang/swift-testing/tree/main/Sources/Testing/Testing.docc)）；已有 XCTest 照用，`swift test` 一次两种都跑（实测）。
- 适合：产品行为、数据规则、契约测试（同一组用例在真实现和假件上各跑一遍）、资源和迁移。
- 要不要设备：能在 macOS 上编译的纯 Swift 包用 `swift test`；import UIKit、二进制依赖没有 macOS slice、要宿主 App 的测试走 `xcodebuild test` 加 iOS 模拟器。

### 写成检查

退出码 0 不等于测试跑过：`swift test --filter` 一条都没匹配上时只打印 `warning: No matching test cases were run`，退出 0（实测）；有的工程 `xcodebuild test` 失败也退出 0，进程崩溃后剩下的用例不执行也不计失败。包装脚本读结果计数再定退出码：

- 取结果：
  - `swift test --package-path <包> --filter '<Target>.<Suite>/<test>' --xunit-output out.xml`；用了 Swift Testing 时另生成 `out-swift-testing.xml`。
  - `xcodebuild test -scheme <S> -destination 'platform=iOS Simulator,id=<UDID>' -only-testing:<Target>/<Class>/<method> -resultBundlePath R.xcresult`，再 `xcrun xcresulttool get test-results summary --path R.xcresult` 读 JSON。字段 `passedTests`、`failedTests`、`skippedTests`、`expectedFailures`、`testFailures[].failureText` 实测可用。summary 看不出构建失败：通过数为 0 时再读 `xcrun xcresulttool get build-results --path R.xcresult` 的 `errorCount`（这条分支未实跑）。
- 判定：结果文件缺失或解析不了 → 2；有失败 → 1；跳过数、预期失败数（`withKnownIssue`、`XCTExpectFailure`）大于 0 → 1；通过数为 0 时，构建有错误 → 2，否则 → 1（目标测试没执行）；执行数和这条约束应执行的数对不上 → 1；以上都没有 → 0。
- `command` 里设 `env SNAPSHOT_TESTING_RECORD=never`（项目里有截图断言时）。
- 命令不带 `-retry-tests-on-failure`；scheme、test plan 文件走 git 守护。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `throw XCTSkip(...)`（[XCTSkip](https://developer.apple.com/documentation/xctest/xctskip-swift.struct)）；`@Test(.disabled(...))`、`.enabled(if:)`（[EnablingAndDisabling](https://github.com/swiftlang/swift-testing/blob/main/Sources/Testing/Testing.docc/EnablingAndDisabling.md)）；都退出 0（实测） | 跳过数上限 |
| 标成已知问题 | `withKnownIssue { }`（[known-issues](https://github.com/swiftlang/swift-testing/blob/main/Sources/Testing/Testing.docc/known-issues.md)，记为通过，实测）；`XCTExpectFailure`（[文档](https://developer.apple.com/documentation/xctest/xctexpectfailure)） | 预期失败数为 0 |
| 筛选落空 | filter 写错、改测试名，0 条执行退出 0（实测） | 执行数下限 |
| 命令或配置排除 | `--skip`、`-skip-testing:`；test plan、scheme 里去掉 target | 命令写死；scheme 和 test plan 走 git 守护 |
| 失败重跑 | `-retry-tests-on-failure` | 命令不带；稳定性用 `-test-iterations N -run-tests-until-failure` 单独验 |
| 崩溃吞用例 | 测试进程崩溃后剩余用例不执行、不计失败 | 执行数下限 |
| 削弱断言 | 改弱 `#expect`、删 `@Test` | 守护检查：同一改动既改实现又改这条约束的测试文件，判拦 |

## script

- 文本和路径规则：Python 3 标准库脚本，`python3 -I <规则目录>/check.py`。
- 包依赖图：`swift package describe --type json`。
- 要语法树而 ast-grep 不够时（识别声明、函数被当作值传递）：SwiftSyntax 604.0.0（[releases](https://github.com/swiftlang/swift-syntax/releases)）。
- Xcode 工程文件：XcodeProj 9.17.8（[releases](https://github.com/tuist/XcodeProj/releases)）或直接解析 `project.pbxproj`，读 target 依赖和 `Link Binary` 阶段。Xcode 构建系统允许隐式依赖，没有"禁止 A 依赖 B"的开关（未核实）。
- Tuist 工程：Tuist 4.218.4（[releases](https://github.com/tuist/tuist/releases)），`tuist inspect dependencies --only implicit` 拦 import 了却没声明的依赖，发现问题退出非 0（[CLI](https://tuist.dev/en/docs/cli/inspect/dependencies)）。它不管依赖方向，方向仍要脚本。
- 适合："只许一个地方调用某 API"、"依赖不能指向上层"、例外清单只减不增。

### 写成检查

- 退出码 0 = 干净，1 = 有违规，2 = 检查自己跑不起来（例如 `swift package describe` 失败）。
- 文件清单用 `git ls-files --cached --others --exclude-standard`；`rglob` 会扫进被忽略的构建产物。
- 匹配前先把注释和字符串挖空，函数被当作值传递也要能抓到。
- 分层脚本：读 describe JSON，`target_dependencies` 和 `product_dependencies` 都看；层级不明的 target 判违规而不是跳过；例外写在规则目录里并注明原因，某条例外不再需要时脚本报错要求删掉。
- 给脚本留输入注入口（如 `--describe fixture.json`），样例能直接喂构造的依赖图，不用编译。
- 输出排序，不读时间、网络和目录遍历顺序。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 加白名单 | 往例外清单加一条 | 清单放规则目录（改了会出现在"规则改动"里） |
| 挪出扫描范围 | 放进不扫的目录或后缀 | 全量 `git ls-files` 再按规则筛；范围外放置写成"范围对"样例 |
| 按目录定层 | 把 target 搬到别层目录，或放到任何层目录之外 | 层级不明判违规 |
| 跳过测试 target | `type == 'test'` 整体跳过 | 约束文字写明测试 target 是否在内 |
| 只看部分依赖 | 改成独立包再以 product 依赖 | 两类依赖都看 |
| 条件 import | `#if canImport(X)` 包住 import，Tuist 静态分析看不懂（[Implicit imports](https://tuist.dev/en/docs/guides/features/projects/inspect/implicit-dependencies)） | ast-grep 规则拦条件 import，或写进 `gaps` |
| 转导出 | `@_exported import`（未核实） | ast-grep 规则拦新增 |
| 动态调用 | `dlsym`、`NSSelectorFromString`、`perform(_:)` 不出现函数名（未核实） | 一并列入禁用写法，拦不住的写进 `gaps` |
| 重写基线 | 用脚本的 `--baseline` 把现状写成基线 | 基线文件放规则目录（改了会出现在"规则改动"里） |

## ui-test

- 界面交互：XCUITest（[XCUIApplication](https://developer.apple.com/documentation/xcuiautomation/xcuiapplication)）。界面测试的 `type` 是 `ui-test`，样例只做 `detect`（会报错）和 `clean`（不误报）两维、压到最少：每个样例都要重新构建、启动设备。
- 截图类约束默认归 `human`。用户明确要机器结论时用 swift-snapshot-testing 1.19.7（[README](https://github.com/pointfreeco/swift-snapshot-testing)），参考图在测试文件旁的 `__Snapshots__/`。
- 设备：iOS 模拟器，机型和系统版本固定、每条执行通道单独一台；参考图只能在录它的那台模拟器上比（README 原文 "Snapshots must be compared using the exact same simulator that originally took the reference"）。相机、麦克风、性能结论要真机。
- 黑盒、从应用外驱动的流程归 `e2e`，不在这里写。

### 写成检查

完整模板（实测跑通）：[done-survives-restart.sh](../../examples/multi-sample/.agents/verify/constraints/todo/done-survives-restart/check.sh)。要点：

- 先 `aq hold` 借模拟器，状态是 `waiting` 时用 `aq status <id> --wait` 轮询，`trap` 里 `aq release`；再经 `aq run` 构建并跑测试，`xcodebuild test -scheme <S> -destination 'platform=iOS Simulator,id=<UDID>' -only-testing:<UITests>/<Class>/<test> -resultBundlePath R.xcresult`，计数判定同 test 节，不信退出码。执行检查命令时外面不再套 `aq run`，否则和检查里的 `aq run` 嵌套排队。
- 机型和系统版本写死在检查脚本的 `aq hold` 参数里（如 `'ios-sim@27.2:iPhone 17 Pro'`），脚本在规则目录里，改了会出现在"规则改动"里。换到没有这台模拟器的机器上检查退 2，改参数并用样例重测。
- 每次跑之前卸载 App（`xcrun simctl uninstall <UDID> <bundle id>`），测试里新建的数据带随机后缀：上一次运行留在模拟器上的数据会让断言误过。
- Tuist、XcodeGen 工程先 generate 再构建。scheme 是从 `Project.swift`、`project.yml` 生成的，它们是项目原有文件、随业务改动，改了不会出现在"规则改动"里；删 target、排除测试这类改法由执行数判定兜住。
- 耗时：单跑 1～3 分钟，7 个样例全部重测约 40 分钟（实测），样例数压到下限，放后台跑。
- 截图：`assertSnapshot(of: vc, as: .image(precision: 1, perceptualPrecision: 1))`。录制模式读 `SNAPSHOT_TESTING_RECORD`（`all`、`failed`、`missing`、`never`），默认 `missing` 会在缺参考图时自动录一张并让本次失败、下次通过（[源码](https://github.com/pointfreeco/swift-snapshot-testing/blob/1.19.7/Sources/SnapshotTesting/AssertSnapshot.swift)）。约束的 `command` 里设 `env SNAPSHOT_TESTING_RECORD=never`。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 录制模式 | `withSnapshotTesting(record: .all)`、`@Suite(.snapshots(record: .failed))`、`assertSnapshot(..., record: .all)` | ast-grep 规则拦源码里的 `record:` |
| 换参考图 | 改或删 `__Snapshots__/` 下的 png，再跑两次 | 参考图目录走 git 守护，变了交用户审 |
| 放宽阈值 | `precision`、`perceptualPrecision` 调到 1 以下 | ast-grep 规则拦小于 1 的取值 |
| 跳过和重跑 | `XCTSkip`、`.disabled`、`-skip-testing`、`-retry-tests-on-failure` | 同 test 节 |
| 换设备 | 不在录图的那台模拟器上比，误报 | 检查命令写死机型和系统版本，记进运行环境 |
