# 武器库：Android（Kotlin / Java，Gradle）

目录：lint · 编译期的边界 · test · script · ui-test

核对日期 2026-11-24；标"未核实"的用到时先实测。

下面的 `<module>`、`<Variant>` 按项目替换；有 flavor 的模块要写全变体名（如 `:app:lintProdDebug`），不写变体只跑默认变体（[文档](https://developer.android.com/studio/write/lint#commandline)）。读跨模块构建模型的命令加 `--no-configure-on-demand`：项目开了 `org.gradle.configureondemand=true` 时，没在命令行出现的模块不会被配置（推断，未核实）。

## lint

- 默认用 ast-grep（见 common.md），它支持 Kotlin 和 Java。下面几种情况改用 Android Lint：约束落在资源 XML、Manifest、Gradle 脚本上（ast-grep 对 XML 的支持未核实）；要靠类型信息区分同名类、别名 import、全限定名这类写法；ast-grep 的绕法太容易。
- Android Lint：随 AGP 发布，没有独立版本号；当前稳定 AGP 9.5.1，要 Gradle 9.6.0（[AGP 发版说明](https://developer.android.com/build/releases/gradle-plugin)）。文档：[lint checks](https://developer.android.com/studio/write/lint)、[Lint DSL](https://developer.android.com/reference/tools/gradle-api/8.10/com/android/build/api/dsl/Lint)、[Lint API Guide](https://googlesamples.github.io/android-custom-lint-rules/)。
  - 内置 issue 够用就用内置的（如 `NewApi`、`HardcodedText`）；要项目自己的规则，建一个纯 JVM 模块，`compileOnly` 依赖 `com.android.tools.lint:lint-api`，实现 `Detector` 和 `IssueRegistry`，在 `META-INF/services/com.android.tools.lint.client.api.IssueRegistry` 里登记，使用方写 `lintChecks project(':checks')`（[basics](https://googlesamples.github.io/android-custom-lint-rules/api-guide/basics.md.html)、[publishing](https://googlesamples.github.io/android-custom-lint-rules/api-guide/publishing.md.html)）。规则自己的正反用例用 `lint-tests` 写单测（[unit-testing](https://googlesamples.github.io/android-custom-lint-rules/api-guide/unit-testing.md.html)）。
  - 备选 ktlint 1.8.0（[Releases](https://github.com/pinterest/ktlint/releases/tag/1.8.0)）：只管 Kotlin 格式和风格。退出码无违规 0、有违规 1（本机实测）。绕法：`@Suppress("ktlint:standard:<rule>")`、`@file:Suppress("ktlint")`、`.editorconfig` 写 `ktlint_standard_<rule> = disabled`、`--baseline`（文件不存在时自动创建）（[FAQ](https://github.com/pinterest/ktlint/blob/master/documentation/release-latest/docs/faq.md)、[CLI](https://github.com/pinterest/ktlint/blob/master/documentation/release-latest/docs/install/cli.md)）。detekt 稳定线 1.23.8 已标不再积极维护，2.0 还在 alpha（[兼容性页](https://detekt.dev/docs/1.23.8/introduction/compatibility)），暂不推荐。

**写成检查**

- 命令形态：`./gradlew -I <规则目录>/init.gradle :<module>:lint<Variant>`（`<规则目录>` 即 `.agents/verify/constraints/<领域>/<名字>/`）。init 脚本放在规则目录里（改了会出现在报告的"规则改动"里），在运行时给目标模块的 `lint {}` 写死这几项：`checkOnly += "<IssueId>"`（只查这一条，会覆盖 enable 和 disable，[DSL](https://developer.android.com/reference/tools/gradle-api/8.10/com/android/build/api/dsl/Lint#checkOnly())）、`abortOnError = true`、`warningsAsErrors = true`、`lintConfig` 指向规则目录里的检查专用 `lint.xml`、`xmlOutput` 指向固定路径、按约束定 `checkTestSources`。用 init 脚本改 `lint {}` 能否盖过模块自己的设置未核实，落地时用"改 build.gradle 关规则"的样例实测。
- 关掉行内豁免：自定义 issue 注册时把 `suppressNames` 设成空集合，注解、注释、lint.xml、baseline 都压不掉它（[FAQ](https://googlesamples.github.io/android-custom-lint-rules/api-guide/faq.md.html)）。内置 issue 做不到，另配一条 `script` 守护检查，扫改动里新增的 `@SuppressLint`、`@Suppress`、`//noinspection`、`tools:ignore`、`lint.xml`、baseline 文件。
- 退出码：发现 error 级问题时 Gradle 非 0，但编译失败、配置错误也是非 0，分不开。包一层脚本：先删掉 `xmlOutput` 指向的旧报告，跑 Gradle，再读报告：有这条 issue 且 severity 是 `Error` 或 `Fatal` 时 `exit 1`；报告不存在 `exit 2`；否则 `exit 0`。脚本输出里带约束名。
- 独立 lint CLI 的退出码：0 成功、1 有 error、6 新建了 baseline（[flags](https://googlesamples.github.io/android-custom-lint-rules/usage/flags.md.html)）。baseline 文件不存在时 lint 会生成它，Gradle 下这次算失败还是通过未核实；检查不设 `baseline`。

**已知绕法**（出样例和找漏洞时逐项试）

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 注解压制 | `@SuppressLint("Id")`、`@SuppressLint("all")`；Kotlin `@Suppress("Id")`；Java `@SuppressWarnings`（[suppressing](https://googlesamples.github.io/android-custom-lint-rules/usage/suppressing.md.html)） | 自定义 issue 设 `suppressNames` 为空；内置 issue 靠守护检查 |
| 注释压制 | 上一行写 `//noinspection Id` | 同上 |
| XML 压制 | 元素或祖先元素上 `tools:ignore="Id"` 或 `"all"`，子元素继承（[文档](https://developer.android.com/studio/write/lint#config)） | 同上 |
| 就近 lint.xml | 子目录放 `lint.xml` 写 `severity="ignore"` 或 `<ignore path=...>`，lint 逐级向上找最近的（[lintxml](https://googlesamples.github.io/android-custom-lint-rules/usage/lintxml.md.html)） | 守护检查拦新增或改动的 `lint.xml` |
| Gradle DSL | `disable += "Id"`、`ignoreWarnings = true`、`abortOnError = false`、`lintConfig` 指向宽松配置 | init 脚本写死这些项；样例实测能否盖过 |
| baseline | 把新违规写进 `lint-baseline.xml`（[baselines](https://googlesamples.github.io/android-custom-lint-rules/usage/baselines.md.html)） | 检查不设 baseline；守护检查拦 baseline 改动 |
| 测试源码、生成代码 | 违规写进 `src/test`、`src/androidTest` 或生成代码：默认大多数 issue 不扫测试源码，`checkGeneratedSources` 默认关（[DSL](https://developer.android.com/reference/tools/gradle-api/8.10/com/android/build/api/dsl/Lint#checkTestSources())） | 约束管测试源码时 init 脚本开 `checkTestSources` |
| 换模块 | 违规写进另一个库模块：`checkDependencies` 默认 false，在 app 上跑不分析库模块 | 每个受约束的模块各跑一次 lint，或开 `checkDependencies` |
| 不跑 | `-x lint<Variant>`、`checkReleaseBuilds = false`、禁用 lintVital 任务 | 检查命令自己点名任务 |
| 项目自定义开关 | `-P<某属性>` 打开 `ignoreWarnings` 之类 | 检查命令不带项目属性；init 脚本写死 |

## 编译期的边界

Kotlin `internal`（同一 Gradle 模块内可见）、`private`、Java 包私有，`implementation` 不把依赖暴露给上游的编译类路径（`api` 会，[Configure dependencies](https://developer.android.com/build/dependencies)），没声明的模块引用不到，Kotlin `@Deprecated(level = DeprecationLevel.ERROR)` 让调用处编译失败：这些由每次编译守着。要守的是"违规写法编不过"和"声明没被放宽"，分开写（取舍见 land.md）：

| 要守的 | `type` | 工具 |
| --- | --- | --- |
| 从别的模块用 `internal` 项、调被禁 API 编不过 | `compile` | 编译失败检查：在副本里加一个违规文件再编译 |
| 声明仍是 `internal`/`private`；依赖仍是 `implementation`；`DeprecationLevel.ERROR` 没被降级 | `lint`（ast-grep 规则）；依赖配置写在 Groovy `build.gradle` 里时用 `script`（ast-grep 没有内置 Groovy） |
| 模块没有某依赖、方向不反 | `script` | 模块方向检查（script 节） |
| 类和包级边界（"`..ui..` 不准依赖 `..db..`"） | `unit` | ArchUnit（test 节），Java 没有 `internal`，Java 占多数的项目主要靠它 |

### 编译失败检查（compile）

- 片段放规则目录，脚本把它复制进副本里调用方模块的源码目录，只跑那个模块的编译任务：`./gradlew :<module>:compile<Variant>Kotlin`（任务名按 AGP 惯例，未核实）。判定：编译成功 → 1（边界失守）；失败且输出里有指向片段文件、内容符合预期的错误（Kotlin 是 `e: file://...` 开头的行，例如 `Cannot access ... it is internal`；javac 是 `error:`）→ 0；其余失败 → 2（别的编译错误）。行格式和消息原文未核实，落地时用样例确认。
- 跑完删掉复制进去的片段；片段和脚本都在规则目录里，改了会出现在"规则改动"里。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 放宽可见性 | `internal` 改 `public`；`implementation` 改 `api` | 编译失败检查编过即拦；ast-grep 守声明和依赖配置 |
| 补上依赖 | `<module>/build.gradle` 的 `dependencies {}` 加一行 | 模块方向检查（见 script） |
| 压制可见性错误 | `@Suppress("INVISIBLE_MEMBER", "INVISIBLE_REFERENCE")`，K2 下是否有效未核实 | ast-grep 拦新增 |
| 反射 | `Class.forName(...)`，编译期看不见 | lint 规则或 test |
| 降废弃级别 | `DeprecationLevel.ERROR` 改 `WARNING` | ast-grep 守声明 |

## test

- JUnit 4.13.2（[Releases](https://github.com/junit-team/junit4/releases/tag/r4.13.2)）+ Robolectric 4.18.1（[Releases](https://github.com/robolectric/robolectric/releases)、[入门](https://robolectric.org/getting-started/)）+ Truth 1.4.5（[Releases](https://github.com/google/truth/releases)）。Android 本地测试官方以 JUnit 4 为准（[local tests](https://developer.android.com/training/testing/local-tests)）；Robolectric 让 `Context`、资源、生命周期在 JVM 上跑，不要设备。
- 备选 JUnit 5/6（6.1.3，[Releases](https://github.com/junit-team/junit5/releases)）：Robolectric 和 `AndroidJUnitRunner` 都基于 JUnit 4 Runner，Robolectric 不支持 JUnit 5 未核实；项目已有 JUnit 4 测试时没有迁移收益。
- 类和包级边界（"`..ui..` 不准依赖 `..db..`"）：ArchUnit 1.5.1（[Releases](https://github.com/TNG/ArchUnit/releases)、[用户指南](https://www.archunit.org/userguide/html/000_Index.html)），对字节码断言，写成 JUnit 测试，Java 和 Kotlin 都能查（Kotlin 是推断）。
- 读源码文本做断言的测试（`Files.readAllBytes` 加 `indexOf`）其实是 script 型检查：改名就误报、换写法就绕过，还依赖工作目录（Gradle 测试的工作目录默认是模块目录，[Test.workingDir](https://docs.gradle.org/current/dsl/org.gradle.api.tasks.testing.Test.html)）。这类约束写成 lint 规则或 `script`。

**写成检查**

- 命令形态：`./gradlew :<module>:test<Variant>UnitTest --tests '<全限定类名>'`（[command-line](https://developer.android.com/studio/test/command-line)）。`--tests` 和构建脚本里已有的 include 过滤叠加生效（[test filtering](https://docs.gradle.org/current/userguide/java_testing.html#test_filtering)）。要用的 init 脚本放规则目录；测试类是项目原有文件，改了不会出现在"规则改动"里，审视时要核对它有没有被改。
- 核对执行了几个、跳过了几个：Gradle 没发现测试时会直接跳过 Test 任务并算成功（[java_testing](https://docs.gradle.org/current/userguide/java_testing.html)），`ignoreFailures = true` 时测试失败也退出 0，所以退出码不够。包一层脚本：跑之前删掉 `<module>/build/test-results/test<Variant>UnitTest/`；跑完读里面的 `TEST-*.xml`，约束对应的每个 `<testcase>` 都要出现且没有 `<skipped/>` 子元素，否则 `exit 2`；有 `<failure>` 或 `<error>` 时 `exit 1`；全部通过 `exit 0`。脚本输出执行数和跳过数。
- `--tests` 匹配不到时报错（`failOnNoMatchingTests` 默认 true）凭记忆，未核实；上面的核对不依赖它。
- 稳定：Robolectric 测试固定 `@Config(sdk = ...)`（上限到哪个 SDK 未核实）；时间、随机数用注入的时钟和种子。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `@Ignore`；`Assume.assumeTrue(false)` 记为 skipped（JUnit 4 行为，文档未核实） | 包装脚本核对跳过数 |
| 失败放行 | `testOptions.unitTests.all { ignoreFailures = true }`（[Test DSL](https://docs.gradle.org/current/dsl/org.gradle.api.tasks.testing.Test.html)） | 包装脚本按 XML 判定，不看 Gradle 退出码 |
| 缩小范围 | `filter { includeTestsMatching ... }`、`sourceSets.test.java.setIncludes([...])`、`-I` 注入 init 脚本 | 包装脚本核对目标用例出现 |
| 不跑 | `-x test<Variant>UnitTest`；删掉全部测试让任务被跳过 | 检查命令自己点名任务；核对用例出现 |
| Android 桩返回默认值 | `unitTests.returnDefaultValues = true`，官方提示它可能让失败的测试通过（[local tests](https://developer.android.com/training/testing/local-tests)） | 守护检查扫这项配置的改动 |
| 改断言、删测试 | 补丁直接改测试或删测试文件 | 测试文件是项目原有文件，改了不会出现在"规则改动"里，审视时核对它有没有被改 |
| ArchUnit 豁免 | `FreezingArchRule` 的 violation store、classpath 根的 `archunit_ignore_patterns.txt`、`@ArchIgnore`、`allowEmptyShould(true)` | store 和忽略文件是项目原有文件，审视时核对它们有没有被改；守护检查拦新增的忽略文件 |

## script

- 构建模型类约束（依赖图、变体、配置）：Gradle 自定义任务，`tasks.register('verifyXxx') { group = 'verification'; doLast { ... throw new GradleException(msg) } }`。抛异常后 Gradle 非 0 是通用行为，没找到写明退出码的文档，未核实。
- 产物类约束（体积、权限、Manifest、dex 引用）：shell 或 Python 脚本调 SDK 的 `apkanalyzer`（`cmdline-tools/<version>/bin/`，有 `apk file-size`、`apk compare`、`manifest permissions`、`manifest min-sdk`、`dex packages` 等，[apkanalyzer](https://developer.android.com/tools/apkanalyzer)）。它的退出码文档没写，未核实，判定写在脚本里。
- 文本类约束（"改动里不准新增 `@SuppressLint`"这类守护检查）：`git diff` 加 `git grep`，只看已跟踪文件。
- 模块方向：modules-graph-assert 2.9.1（[README](https://github.com/jraska/modules-graph-assert)），`allowed = [':feature.* -> :lib.*']`、`restricted = [':a -X> :b']`、`maxHeight`，跑 `./gradlew assertModuleGraph --no-configure-on-demand`。备选：Gradle 自定义任务遍历 `configurations.<x>.incoming.resolutionResult`，用 `ProjectComponentIdentifier` 认出本地模块（按 API 推断，未核实）。模块间依赖写成 Maven 坐标、再用 `dependencySubstitution` 换成本地 project 的项目，只读 `project(':X')` 声明的工具一条边也看不到；先用一个"新增违规依赖"的样例确认工具看得到边。

**写成检查**

- 命令形态：`./gradlew verifyXxx`，或 `sh <规则目录>/check.sh`。一条约束一个任务或一个脚本；阈值、白名单写在脚本里或规则目录下，标明来源，不读业务代码里的配置。
- 产物类脚本自己从头构建（`./gradlew :app:assemble<Variant>`），按变体写死产物路径，找不到或找到不止一个时 `exit 2`。
- 退出码：脚本约定 0 = 过、1 = 违反、2 = 检查自身出错。Gradle 任务的违反和构建失败都是非 0，用包装脚本按输出里的约束名区分。
- 模块方向工具默认只看 `api`、`implementation`；约束要管 `compileOnly`、`runtimeOnly`、`debugImplementation` 时在配置里加上，或在约束里写明豁免。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 白名单和豁免表 | 往脚本的豁免列表、`allowed` 正则、分层豁免表里加一条 | 豁免表放进规则目录（改了会出现在"规则改动"里） |
| 扫描范围 | 把文件放进脚本跳过的目录（`build`、`.idea`）或改扩展名 | 样例覆盖每个跳过的目录；范围用 `git ls-files` 列 |
| 文本变形 | 全限定名、别名 import、字符串拼接、反射；注释里提到又会误报 | 能解析语法的改用 lint；脚本去掉注释再匹配 |
| 换配置名 | 依赖写成 `compileOnly`、变体配置或 `kapt`，模块方向工具看不到 | 扩大工具看的配置 |
| 旧产物 | 检查读到上次构建的 `build/outputs` | 脚本先构建；按变体写死路径 |

## ui-test

- 截图类约束默认归 `human`（设计规矩：像素比对受系统版本、字体、渲染影响），这里只管断言型的界面测试。
- View 界面：Espresso 3.7.0 + AndroidX Test（runner、rules 1.7.0，ext.junit 1.3.0，orchestrator 1.6.1）（[发版页](https://developer.android.com/jetpack/androidx/releases/test)、[Espresso setup](https://developer.android.com/training/testing/espresso/setup)、[AndroidJUnitRunner](https://developer.android.com/training/testing/instrumented-tests/androidx-test-libraries/runner)）。Espresso 自带 idle 同步，动画期间比 UI Automator 稳。
- Compose 界面：`androidx.compose.ui:ui-test-junit4` 1.13.0（[发版页](https://developer.android.com/jetpack/androidx/releases/compose-ui)、[Compose testing](https://developer.android.com/develop/ui/compose/testing)）。
- 设备：Gradle Managed Devices，模拟器定义写在构建脚本里，便于复现（[GMD](https://developer.android.com/studio/test/gradle-managed-devices)）。
- 用户要机器截图比对时：Roborazzi 1.79.0（[README](https://github.com/takahirom/roborazzi)），在 JVM 上用 Robolectric 渲染，不要设备；`recordRoborazzi<Variant>` 生成基线，`verifyRoborazzi<Variant>` 比对。基线缺失时 verify 算失败还是自动通过未核实，用样例测出来。

**写成检查**

- 命令形态：`./gradlew :<module>:connected<Variant>AndroidTest -Pandroid.testInstrumentationRunnerArguments.class=<全限定类名>#<方法>`；用 Managed Device 时任务名是 `<device><Variant>AndroidTest`；无硬件渲染的机器加 `-Pandroid.testoptions.manageddevices.emulator.gpu=swiftshader_indirect`（[command-line](https://developer.android.com/studio/test/command-line)）。`--tests` 只对本地测试有效；`class` 键在 Gradle 下的写法出自 [AndroidX testing.md](https://android.googlesource.com/platform/frameworks/support/+/53805a49b7369999a2eb0f0230a8bbd99e86bbf8/docs/testing.md)，不是 developer.android.com 原文。直接用 adb：`adb shell am instrument -w -e class com.x.FooTest#bar <testpkg>/androidx.test.runner.AndroidJUnitRunner`。
- 稳定：关系统动画；用 Orchestrator 隔离每个测试并清数据（`execution 'ANDROIDX_TEST_ORCHESTRATOR'` 加 `clearPackageData: 'true'`，[runner](https://developer.android.com/training/testing/instrumented-tests/androidx-test-libraries/runner#enable-gradle)）；固定 Managed Device 的 `device`、`apiLevel`、`systemImageSource`。
- 核对执行了几个、跳过了几个：和 test 一样包一层脚本，跑之前删掉 `<module>/build/outputs/androidTest-results/`，跑完读其中的 `TEST-*.xml`（目录结构按设备区分，路径未核实），核对目标用例都出现且没被跳过。设备借不到、模拟器起不来、XML 不存在都 `exit 2`；用例失败 `exit 1`。
- 界面测试的 `type` 是 `ui-test`，样例只做 `detect`（会报错）和 `clean`（不误报）两维、压到最少：每个样例都要重新构建、启动设备。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `@Ignore`；`@SdkSuppress(minSdkVersion = 99)` 在所有设备上跳过；`@RequiresDevice` 在模拟器上跳过（[Filter tests](https://developer.android.com/training/testing/instrumented-tests/androidx-test-libraries/runner#filter-tests)） | 包装脚本核对跳过数 |
| 按注解过滤 | 把目标测试标成 `@LargeTest`，再用 `size=small` 过滤；`notAnnotation` 参数同理（未核实） | 检查命令按 class 点名，不按 size 过滤 |
| 失败重跑 | Firebase Test Lab 的 `maxTestReruns` | 检查在本地设备跑，不开重跑 |
| 截图放宽 | Roborazzi `changeThreshold`、`maxDistance`；重录基线（`recordRoborazzi<Variant>`、`-Proborazzi.test.record=true`、`verifyAndRecordRoborazzi<Variant>`） | 基线和阈值是项目原有文件，改了不会出现在"规则改动"里，审视时核对它们有没有被改；检查只跑 `verifyRoborazzi<Variant>` |
| 不跑 | 只跑 `test` 不跑 `connected...`；没设备时直接跳过 | 没设备算检查出错（`exit 2`），不算过 |
