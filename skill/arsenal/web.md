# 武器库：Web（Vue + TypeScript，Nuxt）

目录：工具链版本 · lint · 编译期的边界 · test · script · ui-test

核对日期 2026-11-24；标"未核实"的用到时先实测。版本号取自 npm registry 的 `latest` 标签，另有说明的除外。

## 工具链版本

当前维护的检查工具要新版 Node：ESLint 10 要 `^20.19.0 || ^22.13.0 || >=24`，Vitest 5 要 `^22.12.0`，dependency-cruiser 18 要 `^22`，size-limit 14 要 `^22.19.0`，Playwright 1.65 要 `>=20`（各包 `engines` 字段）。项目锁旧 Node（如 volta 固定 16）时，检查工具单独用新版 Node 跑，项目自己的 Node 和依赖保持原样：

- 检查工具装在 `.agents/verify/checks/` 下：放一份 `package.json`（`engines.node` 写 `>=22.12`）和锁文件，列进 `check_files`；`node_modules` 被 git 忽略，副本里由 `npm ci --prefix .agents/verify/checks` 按锁文件装好。检查专用配置也在这个目录，配置里 `import` 的插件和 parser 从这里的 `node_modules` 解析（按 Node 模块解析规则推断，未核实）。
- 检查命令显式选 Node 版本，例如 `volta run --node 22 -- <命令>` 或 `mise exec node@22 -- <命令>`；版本管理工具的位置作为机器级变量列进 `av` 的配置。
- 包装脚本开头核对 `node --version` 的主版本，不满足就 `exit 2`（检查出错，不算拦）。
- 要构建或启动项目的检查（体积、ui-test）分两步：构建和 dev server 用项目自己的 Node，检查工具用新版 Node。用 Node 17 以上跑 webpack 4 一般要设 `NODE_OPTIONS=--openssl-legacy-provider`，未核实；需要时写进约束的 `env`。
- 类型检查要 TypeScript 5（vue-tsc 的 peer 要 `>=5.0.0`）：TypeScript 也装在 `checks/` 下，不升项目自己的 `typescript`。升项目的 TS 会不会影响 Nuxt 2 构建链（`@nuxt/typescript-build` 带的 ts-loader、fork-ts-checker）未核实。
- 只能用 Node 18 时：ESLint 9.39.5（npm `maintenance` 标签，engines `^18.18.0`）；只能用 Node 20 时：Vitest 4.1.12（npm `V4` 标签）。
- Vue 2 已于 2023-12-31 停止维护（[Vue 2 LTS](https://v2.vuejs.org/lts/)），Vue 2 专用的周边大多停更，下面单独标出。

## lint

- 默认用 ast-grep（见 common.md），它支持 JS、TS。`.vue` 文件 ast-grep 的支持未核实，默认用 ESLint；路径别名多（`@/`、`~/`、`~~/`、相对路径）导致同一个 import 有多种写法时，也用 ESLint 或 script 里的 dependency-cruiser。
- ESLint 10.15.0（[文档](https://eslint.org/docs/latest/)）+ eslint-plugin-vue 10.12.1（[用户指南](https://eslint.vuejs.org/user-guide/)，Vue 2 项目用 `flat/vue2-recommended`）+ typescript-eslint 8.74.0（[文档](https://typescript-eslint.io/)）。顶层 parser 是 vue-eslint-parser，typescript-eslint 的 parser 放在 `languageOptions.parserOptions.parser`。
  - ESLint 10 删掉了 eslintrc，不再读 `.eslintrc.*` 和 `.eslintignore`（[发版说明](https://eslint.org/blog/2026/02/eslint-v10.0.0-released/)、[迁移指南](https://eslint.org/docs/latest/use/migrate-to-10.0.0)）；检查专用配置写成 flat 格式。Nuxt 2 时代的共享配置（`@nuxtjs/eslint-config-typescript` 停在 2023-08，`eslint-plugin-nuxt` 已标 deprecated）不沿用，直接组合上面三件。
  - 不写代码就能用的限制类规则：`no-restricted-imports`、`no-restricted-syntax`（AST 选择器）、`no-restricted-properties`、`no-restricted-globals`；模板侧 `vue/no-restricted-html-elements`、`vue/no-restricted-component-options`、`vue/no-restricted-props`、`vue/no-restricted-v-bind`、`vue/no-restricted-v-on`、`vue/no-restricted-block` 等（[规则列表](https://eslint.vuejs.org/rules/)）。要写代码的规则用内联插件挂上：`plugins: { local: { rules: { '<name>': ruleModule } } }`（[custom rules](https://eslint.org/docs/latest/extend/custom-rules)）。
  - `no-restricted-imports` 按 import 字符串字面匹配（推断），只管静态 import（[规则文档](https://eslint.org/docs/latest/rules/no-restricted-imports)）；适合禁某个 npm 包或某个文件，管目录方向用 dependency-cruiser。
- 格式备选 Prettier 3.10.1（[CLI](https://prettier.io/docs/cli)）：`prettier --check` 退出码 0 = 已格式化，1 = 有未格式化文件，2 = Prettier 自身出错，`block_exit: [1]`。

**写成检查**

- 命令形态：`eslint -c .agents/verify/checks/<约束>.eslint.config.js --no-inline-config --no-ignore --max-warnings 0 <路径...>`。
  - `-c` 指定配置后不再按目录查找配置（[configuration files](https://eslint.org/docs/latest/use/configure/configuration-files)），子目录新增的配置不生效。
  - 一条约束一个配置文件，只开这一条规则，设成 `"error"`。`--rule` 会和配置合并而不是替换；`--no-config-lookup` 会连 `.vue` 的 parser 配置一起关掉（[CLI](https://eslint.org/docs/latest/use/command-line-interface)）。
  - `files` 写全要查的扩展名（`.js`、`.ts`、`.vue`）。
- 退出码：0 = 没有 error 且 warning 不超过 `--max-warnings`；1 = 有 error 或 warning 超限；2 = 配置问题或内部错误（[exit codes](https://eslint.org/docs/latest/use/command-line-interface#exit-codes)）。warn 级规则不影响退出码（[rules](https://eslint.org/docs/latest/use/configure/rules)）。
- 语法解析错误也算 error、退出 1，会被误当成拦。包一层脚本：加 `-f json`，只数 `ruleId` 等于这条规则的消息，有就 `exit 1`；`ruleId` 为 null（解析错误）或 ESLint 退出 2 时 `exit 2`（`ruleId` 为 null 的说法未核实）。`block_exit: [1]`。
- 稳定：不开 `--cache`。

**已知绕法**（出样例和找漏洞时逐项试）

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 禁用注释 | `// eslint-disable-next-line`、`// eslint-disable-line`、`/* eslint-disable */`；模板里 `<!-- eslint-disable-next-line rule -->`（由 `vue/comment-directive` 处理） | `--no-inline-config` 或配置里 `linterOptions.noInlineConfig: true` |
| 行内改配置 | `/* eslint no-restricted-imports: "off" */` | `--no-inline-config` |
| 忽略文件 | `.eslintignore`、flat 的 `ignores` / `globalIgnores()`、`--ignore-path`；显式传入被忽略的文件只给 warning（[ignore](https://eslint.org/docs/latest/use/configure/ignore)） | `--no-ignore`；检查用自己的配置 |
| 降级 | 规则改 `"warn"` / `"off"` | 规则只写在 `checks/` 的配置里；`--max-warnings 0` |
| 就近配置 | 子目录放 `eslint.config.js` 换掉规则 | `-c` |
| 换扩展名 | 代码写进配置 `files` 没覆盖的扩展名 | `files` 写全；样例每种扩展名各放一个 |
| 换写法 | `@/api/x`、`~/api/x`、`../../api/x` 是不同字符串；`obj['fo' + 'o']()`、先赋值再调用；动态 `import()`；经中间模块 `export ... from` 转一手 | `regex` 覆盖别名；方向类约束改用 dependency-cruiser |

## 编译期的边界

工具：vue-tsc 3.0.11（npm 标签 `v3.0`）+ TypeScript 5.9.3。Vue 2 项目不用 vue-tsc `latest`：3.1.0 起去掉了 Vue 2 支持（[CHANGELOG](https://github.com/vuejs/language-tools/blob/master/CHANGELOG.md)、[Vue 2 Compat](https://github.com/vuejs/language-tools/wiki/Vue-2-Compat-Guides)）。TypeScript `latest` 7.x 下 vue-tsc 报 `Package subpath './lib/tsc' is not defined by "exports"`（[discussion](https://github.com/vuejs/language-tools/discussions/6121)）；配 TS 6.0.3 能否用未核实，所以取 5.x 最后一版。Vue 2.7 项目在 tsconfig 设 `vueCompilerOptions.target: 2.7`（[Vue Compiler Options](https://github.com/vuejs/language-tools/wiki/Vue-Compiler-Options)）；类组件模板能推断到什么程度未核实。`tsc --noEmit` 不认 `.vue`，`.vue` 里的 TS 全部漏查。`nuxt build` 里的 fork-ts-checker 不当检查用：要完整构建，慢；4.x 的 `async` 默认 `true`，只有 `async: false` 才把错误加进 webpack 编译结果（[README](https://unpkg.com/fork-ts-checker-webpack-plugin@4.1.6/README.md)），类型错误不一定让构建失败。

类型检查按查什么分两种（取舍见 land.md）：

| 要守的 | `verify` | 为什么归这里 |
| --- | --- | --- |
| 某种写法必须编译不过：品牌类型不能混用、穷尽判断漏了分支报错、只读类型不能写 | `test` | 对一段固定代码断言"这里必须报类型错"，是类型测试（[Testing Types](https://vitest.dev/guide/testing-types)）；放宽类型定义后断言失败，同时拦放宽 |
| 项目代码在某个更严的选项下没有错误：`noImplicitReturns`、`noUncheckedIndexedAccess` | `lint` | 对全部源码做静态分析、报违规位置，和 lint 规则同类；项目自己的构建不开这个选项，不是代码本身守着的边界 |

**写成检查**

- 类型测试（test）：`checks/<约束名>.type-test.ts` 里写违规用法，每行前标 `// @ts-expect-error`；约束被破坏（违规写法变合法）时 TS 报 "Unused '@ts-expect-error' directive"（TS2578，[TS 3.9](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-3-9.html)）。命令 `vue-tsc --noEmit -p checks/<约束名>.tsconfig.json`，专用 tsconfig 只 `include` 这个文件。包装脚本：该文件有 TS2578 → 1；没有诊断 → 0；其余诊断 → 2（片段自己写错或环境问题）。只写 `@ts-expect-error` 分不清报的是哪个错，要核对错误码时，脚本再比对每行期望的 `TSxxxx`。
- 加严选项（lint）：`vue-tsc --noEmit -p .agents/verify/checks/<约束>.tsconfig.json`。专用 tsconfig `extends` 项目的 `tsconfig.json`，自己写 `include`、`vueCompilerOptions`，只多开这一个选项。包装脚本按这个选项对应的错误码筛（例如 `noImplicitReturns` 是 TS7030），命中 `exit 1`；别的类型错误、配置错误（TS5xxx、TS6xxx）、"No inputs were found"（TS18003）`exit 2`（错误码对应关系落地时用样例确认）。`block_exit: [1]`。
- 退出码：TypeScript 的 `ExitStatus` 是 0 = 成功，1 = 有诊断且跳过输出，2 = 有诊断且已输出（[types.ts](https://github.com/microsoft/TypeScript/blob/v5.9.3/src/compiler/types.ts)）；`--noEmit` 下返回 1 还是 2、vue-tsc 是否沿用，未核实。两种检查都按输出判，不信退出码。
- "禁止某种写法"交给 typescript-eslint 的类型感知规则（lint 节），tsc 不能加规则。
- 稳定：结果依赖锁文件里的 `@types/*` 版本，项目依赖要按锁文件装好。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 注释 | `// @ts-ignore`、`// @ts-expect-error`、文件顶部 `// @ts-nocheck`（[JS 项目里的 TS](https://www.typescriptlang.org/docs/handbook/intro-to-js-ts.html)） | 配一条 lint 检查：`@typescript-eslint/ban-ts-comment`（[规则](https://typescript-eslint.io/rules/ban-ts-comment/)）；这条检查的配置排除 `checks/` 下的类型测试文件 |
| 类型逃逸 | `any`、`as any`、`as unknown as T`、非空断言 `!` | lint：`no-explicit-any`、`no-non-null-assertion`、`no-unsafe-*`（[规则](https://typescript-eslint.io/rules/)） |
| 换语言 | 写进 `.js`，或 `<script>` 不写 `lang="ts"`；`allowJs` 不配 `checkJs` 时不报类型错（[checkJs](https://www.typescriptlang.org/tsconfig/#checkJs)） | 专用 tsconfig 开 `checkJs`，或在约束里写明 `.js` 不管 |
| 改 tsconfig | 关 `strict`、加 `skipLibCheck`、改 `include` / `exclude`（`exclude` 只影响 `include`，被 import 的照样编译，[exclude](https://www.typescriptlang.org/tsconfig/#exclude)） | 专用 tsconfig 写死这些选项 |
| 声明垫片 | `declare module '*.vue'` 把组件声明成宽泛类型；`declare module 'xxx'` 让任意模块变 `any`；vue-tsc 下 shim 是否还盖住真实类型未核实 | 专用 tsconfig 的 `include` 不带垫片文件；样例实测 |
| 放宽类型定义 | 品牌类型改回 `string`、`readonly` 删掉 | 类型测试的 `@ts-expect-error` 变成未使用，判拦 |
| 关构建检查 | `typeCheck: false` | 检查用独立的 vue-tsc，不依赖构建 |

## test

- Vitest 5.1.1（[文档](https://vitest.dev/)），peer `vite ^6.4.0 || ^7.0.0 || ^8.0.0`。主要测纯逻辑：工具函数、store 的 mutation / getter、路由中间件（当函数调用，传伪造的 context）、文案键集合。这些不需要 Vue 插件；要 DOM 时用 jsdom 或 happy-dom。
- Vue 2 组件单测的每条路都依赖停更的包（@vitejs/plugin-vue2 2.3.4 仓库已归档、peer 只到 `vite ^7`，[仓库](https://github.com/vitejs/vite-plugin-vue2)；@vue/test-utils 1.3.6，[v1 文档](https://v1.test-utils.vuejs.org/)），组件行为放到 ui-test。类组件装饰器在 Vitest 里能否按 `experimentalDecorators` 转译未核实。
- 备选 Jest 30.5.2：Vue 2 SFC 转换器 @vue/vue2-jest 29.2.6 的 peer 只到 Jest 29 且停更；纯逻辑测试用 Vitest 不用另配 babel。

**写成检查**

- 命令形态：`vitest run --config .agents/verify/checks/<约束>.vitest.config.ts --allowOnly=false --reporter=json --outputFile=<固定路径> <测试文件>`。用 `vitest run`，不带 `run` 时在交互终端进 watch 模式（[CLI](https://vitest.dev/guide/cli)）。只查一条：传单个测试文件，或 `-t "<测试名正则>"`。测试文件和配置列进 `check_files`；配置里写 `root` 指向项目根，开 `expect.requireAssertions: true`（每个测试必须有断言，[expect](https://vitest.dev/config/expect)）。
- 退出码：测试失败时非 0，具体数值文档没写，未核实。没找到测试默认算失败（`passWithNoTests` 默认 `false`，[文档](https://vitest.dev/config/passwithnotests)）。`allowOnly` 默认 `!process.env.CI`，本地默认允许 `.only`（[文档](https://vitest.dev/config/allowonly)）。
- 核对执行了几个、跳过了几个：被跳过的测试不让运行失败（文档没写明，未核实），也没有"有跳过就失败"的开关（未核实）。包一层脚本：跑之前删掉旧的 JSON 输出；跑完读 JSON（Jest 兼容格式，字段如 `numTotalTests`、`numPassedTests`、`numFailedTests`、`numPendingTests`、`numTodoTests`，字段名未核实），约束对应的每个测试都要出现且状态是 passed 或 failed；有跳过、todo 或缺失时 `exit 2`，有失败时 `exit 1`，全部通过 `exit 0`。脚本输出执行数和跳过数。`block_exit: [1]`。
- 稳定：时间用 `vi.useFakeTimers()` 固定，时区、随机数同样固定。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `test.skip`、`describe.skip`、`test.skipIf(...)`、`test.todo` | 包装脚本核对跳过数 |
| 聚焦 | `test.only` / `describe.only`，其余静默不跑 | `--allowOnly=false`；核对目标测试出现 |
| 收集不到 | 改 `include` / `exclude`、设 `passWithNoTests: true` | 检查用 `checks/` 里的配置；核对测试数 |
| 快照 | `-u` / `--update` 把回归写成新快照 | 命令不带 `-u`；快照文件列进 `check_files` |
| 空断言 | 不写 `expect`，或 `try/catch` 吞掉断言 | `expect.requireAssertions: true` |
| 自我 mock | `vi.mock` 把被测模块本身 mock 掉 | 测试文件列进 `check_files`；样例确认改业务代码会拦 |
| 运行范围 | `--changed`、`vitest related` 只跑相关测试，动态 import 不被追踪 | 检查命令点名测试文件 |

## script

- 普通 Node 脚本，不装依赖：`node:fs` 加 `git ls-files` 列文件，一条约束一个脚本，失败时 `process.exitCode = 1`。未捕获异常时 Node 以 1 结束（[process](https://nodejs.org/api/process.html#process_event_uncaughtexception)），会和"违反"混在一起，所以脚本整体包 `try/catch`，异常时 `exit 2`。只用 Node 16 也有的 API 时，项目自己的 Node 就能跑。
- 模块方向：dependency-cruiser 18.9.0（[仓库](https://github.com/sverweij/dependency-cruiser)）。它把 import 解析到具体文件再比对（推断），所以别名和相对路径算同一个依赖；`.vue` 用 `vue-template-compiler`（Vue 2）或 `@vue/compiler-sfc`（Vue 3）解析（[FAQ](https://github.com/sverweij/dependency-cruiser/blob/main/doc/faq.md)）；别名用 `--ts-config` 读 tsconfig 的 `paths`（Nuxt 2 的 webpack 配置在运行时生成，读 tsconfig 更实际）。规则有 `forbidden` / `allowed` / `required`，另有 `circular`、`orphan`、`reachable`（[规则参考](https://github.com/sverweij/dependency-cruiser/blob/main/doc/rules-reference.md)）。备选 eslint-plugin-boundaries 7.4.4（[文档](https://www.jsboundaries.dev/docs/rules/)），已有 ESLint 检查时合用，绕法同 lint 一节；开 `boundaries/no-unknown-files`，否则没归类的文件不受约束。
- 体积：size-limit 14.3.0 + @size-limit/file 14.3.0（[仓库](https://github.com/ai/size-limit)），只量现成文件（默认 Brotli），不绑定打包器（用于 webpack 4 产物是推断）。阈值先量一次当前产物再定，写明来源。
- 不走 import 的依赖（全局注册组件、Nuxt 的 `components: true` 自动注册、`$store.dispatch('module/action')` 字符串、配置里按名字引用的 middleware）上面的工具都看不见，用自己写的脚本或 ui-test。

**写成检查**

- 命令形态：`node .agents/verify/checks/<约束>.mjs`；方向 `depcruise --config .agents/verify/checks/<约束>.depcruise.cjs --ts-config <tsconfig> --output-type json <目录...>`，一个配置只放这一条规则，severity 写 `error`；体积先用项目 Node 跑一次构建，再 `size-limit --config .agents/verify/checks/<约束>.size-limit.json`。阈值、白名单放在 `checks/`，不读业务代码里的配置。
- 退出码：自己的脚本约定 0 = 过、1 = 违反、2 = 检查自身出错，`block_exit: [1]`。dependency-cruiser 的 `err` 报告器退出码 = error 级违规数，默认 severity 是 `warn`、不影响退出码（[CLI](https://github.com/sverweij/dependency-cruiser/blob/main/doc/cli.md)）；包一层脚本读 JSON 输出的 `summary` 里的 error 数（字段名未核实），大于 0 时 `exit 1`，运行出错 `exit 2`。size-limit 超限时非 0，具体值未核实，同样包一层，产物不存在时 `exit 2`。

**已知绕法**

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 扫描范围 | 代码挪到脚本不扫的目录、换扩展名；被 `.gitignore` 忽略的文件 `git ls-files` 看不见 | 样例覆盖每个排除目录和扩展名 |
| 文本变形 | 换行、字符串拼接、取别名（`window['ev' + 'al']`） | 能解析语法的改用 lint |
| 软模式 | 脚本带开关才阻断（如 `--strict`），默认永远 0；阈值放在业务代码里被顺手放宽 | 检查命令写死开关；阈值放 `checks/` |
| 吞错 | `try/catch` 后什么都不做 | 异常走 `exit 2` |
| 依赖方向降级 | severity 改 `warn` / `info` / `ignore` 或不写；`exclude`、`doNotFollow`、`includeOnly`、`pathNot` 豁免 | 配置只放 `checks/`；包装脚本按 error 数判定 |
| 已知违规基线 | `--ignore-known` 读 `.dependency-cruiser-known-violations.json`，加一条就放行 | 检查不带 `--ignore-known` |
| 动态依赖 | `require(变量)`、带变量的 `import()` 识别不到（FAQ） | 配一条 lint 规则禁动态 import |
| 体积配置 | 调大 `limit`、`ignore` 排除依赖、`--ignore-missing`、`path` 改到匹配不到、换压缩方式 | 配置放 `checks/`；命令不带 `--ignore-missing`；产物文件名带 hash，glob 不写死文件名 |

## ui-test

- 截图类约束默认归 `human`（设计规矩），`toHaveScreenshot()` 只在用户要机器比对时用，基线放 `checks/` 下。
- Playwright `@playwright/test` 1.65.1（[文档](https://playwright.dev/docs/intro)）。`webServer` 用项目自己的 Node 拉起 `nuxt dev` 或 `nuxt start`，按项目的 router base 和端口访问；没有后端时用 `page.route()` mock 接口。浏览器装 `npx playwright install chromium`。
- 组件测试：`@playwright/experimental-ct-vue2` 已标 deprecated；现在的做法是在 dev server 上放一个 gallery 页面，暴露 `window.mount({ story, props })`，测试用 `mount` fixture（[test-components](https://playwright.dev/docs/test-components)）。在 Nuxt 2 + Vue 2 里加这个页面是否顺利未核实。
- 备选 Cypress 16.3.0：组件测试只支持 Vue 3+（[文档](https://docs.cypress.io/app/component-testing/vue/overview)）。

**写成检查**

- 命令形态：`playwright test -c .agents/verify/checks/<约束>.playwright.config.ts --forbid-only --retries=0 --fail-on-flaky-tests --reporter=json <测试文件> [-g "<标题正则>"]`（[CLI](https://playwright.dev/docs/test-cli)）。配置里用 `snapshotPathTemplate` 把基线放到 `checks/` 下，阈值、`mask` 只写在这份配置里。
- 退出码：有失败时非 0。没找到测试时，只有加 `--pass-with-no-tests` 才算成功，具体退出码未核实。缺基线时默认生成基线、但该测试判失败（[TestConfig](https://playwright.dev/docs/api/class-testconfig)），所以首次要单独生成并让用户审核基线。
- 核对执行了几个、跳过了几个：被跳过的测试会不会让运行失败文档没写，未核实。包一层脚本读 JSON 报告的 `stats`（`expected`、`unexpected`、`flaky`、`skipped`，字段名未核实）和每个测试的状态：约束对应的测试都出现且没被跳过，否则 `exit 2`；有 `unexpected` 时 `exit 1`；dev server 起不来、浏览器缺失时 `exit 2`。`block_exit: [1]`。
- `ui-test` 只证明"会报错"和"不误报"两维，状态标"部分证明"。
- 稳定：`toHaveScreenshot` 默认 `animations: "disabled"`、`caret: "hide"`；时间、随机内容、外部脚本（支付、统计）用 `mask` 或 `page.route()` 固定。基线文件名带平台（如 `-chromium-darwin.png`），渲染随系统、字体、headless 模式变，在生成基线的同一环境里跑（[test-snapshots](https://playwright.dev/docs/test-snapshots)）。

**已知绕法**（[annotations](https://playwright.dev/docs/test-annotations)、[PageAssertions](https://playwright.dev/docs/api/class-pageassertions)）

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 注解 | `test.skip`、`test.fixme`（不运行）、`test.fail`（失败才算过）、`test.slow`（超时放大 3 倍）、条件式 `test.skip(browserName === 'webkit')` | 测试文件列进 `check_files`；包装脚本核对跳过数 |
| 聚焦 | `test.only` | `--forbid-only` |
| 换基线 | `--update-snapshots` / `-u`；直接替换 `*-snapshots/` 里的 PNG | 基线放 `checks/`，列进 `check_files` |
| 放宽阈值 | `threshold`（默认 0.2）、`maxDiffPixels`、`maxDiffPixelRatio`、`mask`、`stylePath` 注入样式隐藏元素 | 只在 `checks/` 的配置里写 |
| 重试 | `retries > 0` 让偶发失败变 flaky 后通过 | `--retries=0 --fail-on-flaky-tests` |
| 过滤 | 配置里 `testIgnore`、`grep` / `grepInvert`，命令行 `--grep-invert` | 检查用 `checks/` 的配置；核对目标测试出现 |
| mock 过头 | `page.route()` 把被测行为本身替换掉 | 样例确认改业务代码会拦 |
