# 武器库：Electron、Node

目录：总览 · 安全清单落到哪类检查 · lint · 打包产物（script） · test · script · ui-test

核对日期 2026-11-24；标"未核实"的用到时先实测，标"推断"的从文档推出、没跑过。npm 包版本取自 registry 的 `latest`，括号里是发布日期。这里只写 Electron 和 Node 特有的部分；ESLint 通用写法、Vitest、TypeScript 类型检查、Vue 组件测试、检查工具要新版 Node 的跑法见 web.md；ast-grep 和检查脚本的通用要求见 common.md；从应用外面驱动的 `e2e` 见 e2e.md。

Electron 只支持最新三个稳定大版本（[timelines](https://www.electronjs.org/docs/latest/tutorial/electron-timelines)），2026-11-18 是 45、44、43（[releases.json](https://releases.electronjs.org/releases.json)）。Node 当前 LTS 是 v26.13.1、v24.22.3。

## 总览

| 验证方式 | 推荐 | 管什么 |
| --- | --- | --- |
| lint | ESLint 的 `no-restricted-*` + eslint-plugin-n + eslint-plugin-vue；依赖方向用 dependency-cruiser | webPreferences 写法、禁用调用、主进程和渲染进程的 import 边界（含传递依赖） |
| script（打包产物） | electron-builder 产物 + @electron/fuses + @electron/asar + size-limit | 发布包的 fuse、包内容、体积、打包后 bundle 里有没有禁用模块 |
| test | Node 工具用 `node:test`；主进程逻辑用 Vitest mock `electron` | IPC handler 的 sender 校验、传给 BrowserWindow 的选项、CLI 输出格式 |
| script | Node 脚本（`node:assert`）+ ast-grep | "必须存在某个 handler"、preload 暴露面清单、Electron 版本下限 |
| ui-test | Playwright `_electron`（实验性） | 渲染进程实际拿不拿得到 Node、preload 实际暴露了什么、窗口和导航行为 |

## 安全清单落到哪类检查

编号和标题见 [Electron 安全清单](https://www.electronjs.org/docs/latest/tutorial/security#checklist-security-recommendations)。

| 条目 | 检查 |
| --- | --- |
| 1 只加载安全内容 | lint：`loadURL('http:` 字面量；ui-test：`page.on('request')` 收集请求，断言没有 `http:`、`ws:` |
| 2 远程内容不开 Node 集成；3 开上下文隔离；4 开沙箱 | lint：`nodeIntegration*: true`、`contextIsolation: false`、`sandbox: false`（`nodeIntegration: true` 也会关沙箱，[sandbox](https://www.electronjs.org/docs/latest/tutorial/sandbox)）；ui-test：页面里 `typeof require`、`typeof process` 是 `'undefined'`，看不到 preload 的变量 |
| 5 远程内容的 session 设权限处理器 | script：存在 `setPermissionRequestHandler`；ui-test：页面请求摄像头期望被拒 |
| 6 不关 webSecurity；8 allowRunningInsecureContent；9 experimentalFeatures；10 enableBlinkFeatures | lint：字面量；`<webview disablewebsecurity>` 用 eslint-plugin-vue |
| 7 定义 CSP | script：产物 HTML 有 `Content-Security-Policy` 且含 `script-src 'self'`；ui-test：内联脚本被拦 |
| 11 `<webview>` 不用 allowpopups | lint（eslint-plugin-vue） |
| 12 校验 webview 选项；13 限制导航；14 限制新窗口 | script：存在 `will-attach-webview`、`will-navigate`、`setWindowOpenHandler`；test：给处理器喂参数；ui-test：改 `location.href`、`window.open` 后 URL 和窗口数不变 |
| 15 不把不可信内容交给 `shell.openExternal` | lint：只许在一个白名单模块里调用；test：白名单函数的协议判断 |
| 16 用当前版本的 Electron | script：主版本号不低于仓库里手工维护的下限（不联网） |
| 17 校验 IPC sender | lint 自定义规则（启发式）：handler 里读了 `senderFrame`；test：喂假 sender 期望拒绝 |
| 18 不用 `file://` | lint：`loadFile`、`loadURL('file:`；ui-test：窗口 URL 是自定义协议 |
| 19 检查 fuse | script：读发布包 fuse |
| 20 不把 Electron API 暴露给页面 | script：`exposeInMainWorld` 参数里没有 `ipcRenderer`，暴露的键等于白名单；ui-test：运行时暴露的键等于白名单 |

开发模式下可以用 `ELECTRON_ENABLE_SECURITY_WARNINGS` 强制打印 Electron 自己的安全警告，收集 `page.on('console')` 也能当一条检查（打包后默认不打印，推断）。

## lint

推荐：
- ESLint 10.15.0（2026-11-13），<https://eslint.org/docs/latest/>。核心规则 `no-restricted-syntax`（AST 选择器，[selectors](https://eslint.org/docs/latest/extend/selectors)）、`no-restricted-imports`、`no-restricted-properties` 能表达大部分 Electron 写法约束，不用专门插件。v10 只认 flat config（[migrate-to-10](https://eslint.org/docs/latest/use/migrate-to-10.0.0#remove-eslintrc)）；v8、v9 已停止维护（[version-support](https://eslint.org/version-support/)）。
- eslint-plugin-n 18.5.0（2026-10-18），<https://github.com/eslint-community/eslint-plugin-n>：`n/no-restricted-require` 管 CommonJS `require()`（核心的 `no-restricted-modules` 已弃用，替代就是它）。
- eslint-plugin-vue 10.12.1（2026-11-09），<https://eslint.vuejs.org/>：`.vue` 模板里的 `<webview>` 属性用 `vue/no-restricted-static-attribute`、`vue/no-restricted-v-bind`；Vue 2 用 `flat/vue2-*` 配置。
- dependency-cruiser 18.9.0（2026-11-22），<https://github.com/sverweij/dependency-cruiser>：依赖方向，`reachable: true` 看整张图，管得到传递依赖（[rules-reference](https://github.com/sverweij/dependency-cruiser/blob/main/doc/rules-reference.md#reachable---detecting-dead-wood-and-transient-dependencies)）。
- Electronegativity 最后一版 1.10.3 停在 2023-03-09，不选；eslint-plugin-boundaries 只看直接 import，传递依赖用 dependency-cruiser。

### 写成检查

每组约束一个检查专用配置 `<规则目录>/eslint.config.mjs`（`<规则目录>` 即 `.agents/verify/constraints/<领域>/<名字>/`），命令 `npx eslint -c <它> --no-inline-config <路径>`，不带 `--cache`、`--fix`（`vue-cli-service lint` 默认改文件，检查直接调 `npx eslint`）。

```js
{ files: ['src/main/**/*.{js,ts}', 'src/preload/**/*.{js,ts}', 'src/background.{js,ts}'],
  linterOptions: { noInlineConfig: true, reportUnusedDisableDirectives: 'error' },
  rules: {
    'no-restricted-syntax': ['error',
      { selector: "Property[key.name=/^(nodeIntegration|nodeIntegrationInWorker|nodeIntegrationInSubFrames|allowRunningInsecureContent|experimentalFeatures)$/][value.value=true]", message: 'electron/web-prefs：安全清单 2/8/9' },
      { selector: "Property[key.name=/^(contextIsolation|sandbox|webSecurity)$/][value.value=false]", message: 'electron/web-prefs：安全清单 3/4/6' },
      { selector: "Property[key.name='enableBlinkFeatures']", message: 'electron/web-prefs：安全清单 10' }],
    'no-restricted-properties': ['error', { object: 'shell', property: 'openExternal', message: 'electron/open-external：走白名单模块' }],
    'n/no-restricted-require': ['error', [{ name: ['@/shared/native', '@/shared/native/*'], message: 'arch/main-no-native：主进程不加载原生模块' }]],
  } }
```

- 退出码：0 没有 error；1 有 error（或 warning 超过 `--max-warnings`）；2 配置或内部错误（[CLI](https://eslint.org/docs/latest/use/command-line-interface)）。只有 warning 时退 0，约束规则一律配 `'error'`。
- 键名以 [WebPreferences](https://www.electronjs.org/docs/latest/api/structures/web-preferences) 为准；`message` 带约束名，拦时输出就含约束名。
- `--rule` 会和配置文件合并，`--no-config-lookup` 又会丢掉 TS、Vue 解析器，所以"只跑这一条"靠专用配置文件；另一种做法是 `-f json` 输出后按 `ruleId` 计数，由包装脚本给退出码（推断）。
- 自定义规则写成 flat config 的虚拟插件（[文档](https://eslint.org/docs/latest/use/configure/plugins#configure-a-virtual-plugin)），例：`ipcMain.handle` 回调体里必须有 `senderFrame` 成员访问。
- 存量违规：`eslint --suppress-rule <规则>` 生成 `eslint-suppressions.json`，之后只拦新增（[suppressions](https://eslint.org/docs/latest/use/suppressions)）；用了它的约束要写 `existing`。
- 依赖方向：

  ```js
  // <规则目录>/dependency-cruiser.cjs 的 forbidden 一项
  { name: 'arch/main-no-native', severity: 'error',
    from: { path: '^src/(main/|preload/|background\\.)' }, to: { path: '^src/shared/native', reachable: true } }
  ```
  命令 `npx depcruise --config <它> src`，退出码等于 error 级违规数（[cli](https://github.com/sverweij/dependency-cruiser/blob/main/doc/cli.md)），包装脚本把非 0 的违规数映射成 1、自身报错映射成 2。`@/` 别名靠 `--webpack-config` 或 `--ts-config` 解析；`reachable` 规则的 `from`、`to` 只能用 `path`、`pathNot`；渲染进程里的 `window.require('x')` 要在 `options.exoticRequireStrings` 加 `"window.require"`（[options](https://github.com/sverweij/dependency-cruiser/blob/main/doc/options-reference.md#exotic-ways-to-require-modules---exoticrequirestrings)）。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 行内压制 | `// eslint-disable-next-line ...`、文件头 `/* eslint-disable */` | `noInlineConfig: true` 或 `--no-inline-config`（[文档](https://eslint.org/docs/latest/use/configure/configuration-files)） |
| 批量压制 | 往 `eslint-suppressions.json` 加条目、重跑 `--suppress-all`、`--pass-on-unpruned-suppressions` | 压制文件是项目原有文件，改了不会出现在"规则改动"里，审视时要核对它有没有被改；或用 `--suppressions-location` 指向规则目录里的空文件（未核实）；样例：已压制的文件里再加一处同类违规仍要拦（推断） |
| 忽略清单 | 路径加进项目配置的 `ignores`、`.eslintignore`；显式传入被忽略的文件只报 warning、退 0 | `-c` 钉死专用配置，不读项目配置 |
| `files` 范围外 | 违规写在专用配置没覆盖的主进程目录（第二个窗口的主进程侧、worker） | `files` 取宽：全部非渲染进程代码，用 `ignores` 扣掉渲染进程目录 |
| 换成 `require()`、`import()` | `no-restricted-imports` 只看静态 import（[文档](https://eslint.org/docs/latest/rules/no-restricted-imports)） | 同时配 `n/no-restricted-require`；动态 `import()` 用 `no-restricted-syntax` 选 `ImportExpression` |
| 间接依赖 | import 一个没被禁的中间模块，由它去 import 目标 | dependency-cruiser `reachable: true` |
| 选择器只认字面形状 | `'nodeIntegration': true`（字符串键）、`['nodeIntegration']: true`、`nodeIntegration: flag`、`nodeIntegration: process.env.X`、`...sharedPrefs`（推断） | 选择器同时匹配 `key.value`、计算键；值不是字面量 `false` 的一律拦（`contextIsolation` 等写成"值必须是字面量 true"）；剩下的靠 ui-test 的运行时断言 |
| 构造后再改 | 在 `will-attach-webview` 回调里 `webPreferences.nodeIntegration = true`（赋值不是对象属性） | 再选 `AssignmentExpression[left.property.name=...]`；运行时断言兜底 |
| 写在模板或字符串里 | `<webview nodeintegration>` 写在 `.vue` 或 HTML 字符串里 | `.vue` 用 eslint-plugin-vue；拼进 `innerHTML` 的谁都看不到，记进 `gaps` 或靠 ui-test |
| 包一层 | `const { openExternal } = shell`、`const s = shell; s.openExternal()` | `no-restricted-syntax` 另拦对 `shell` 的解构和赋值；自定义 senderFrame 规则会被"读了但不判断"骗过，用 test 兜底 |
| dependency-cruiser 看不到 | `require(name)`、`` import(`./${x}`) ``（[faq](https://github.com/sverweij/dependency-cruiser/blob/main/doc/faq.md)）；`--exclude`、`doNotFollow` 把路径排除出图；重新生成 `--ignore-known` 的基线 | 专用配置不设排除和基线；变量路径的 require 另用 lint 拦"参数不是字面量的 require/import" |

## 打包产物（script）

检查对象是打包产物，不是源码：脚本自己构建，再读产物判定，`type` 写 `script`。TypeScript 类型检查和编译失败断言见 web.md 的"编译期的边界"。

推荐：
- electron-builder 26.18.0（2026-10-20），<https://www.electron.build/>：产出被检查的包；26.0.0 起有 `electronFuses` 配置（打包后、签名前翻 fuse，[adding-electron-fuses](https://github.com/electron-userland/electron-builder/blob/master/website/docs/tutorials/adding-electron-fuses.md)）。用 Electron Forge 的项目照用 Forge，检查不依赖打包器。
- @electron/fuses 2.1.3（2026-06-29），<https://github.com/electron/fuses>：脚本里用导出的 `getCurrentFuseWire` 读包里的 fuse；fuse 列表和默认值见 [fuses](https://www.electronjs.org/docs/latest/tutorial/fuses)。`fuses read` 只打印，输出格式未核实，不解析它。
- @electron/asar 4.3.2（2026-11-12），<https://github.com/electron/asar>：`asar list <app.asar>` 列包内文件。
- size-limit 14.3.0（2026-10-22）+ `@size-limit/file`，<https://github.com/ai/size-limit>：体积门槛。

### 写成检查

- 检查命令自己从头构建，并写明测的是哪个产物：发布包和测试包（带 devtools、调试端口、测试钩子、未翻 fuse）分开，约束说发布包就构建发布配置。多段构建（主进程、各窗口页面、worker 各一个打包器）要全部重建，只建一段会留下旧产物。用"只出目录、不打安装包"的目标（electron-builder `--dir`）更快。
- fuse：`node <规则目录>/fuses.mjs <App 路径>`，内部 `getCurrentFuseWire` 和期望表比对（`RunAsNode` 关、`OnlyLoadAppFromAsar` 开、`EnableEmbeddedAsarIntegrityValidation` 开），不符退 1。
- 包内容：`asar list` 的结果和禁止模式比（`\.map$`、`/\.env`、`/tests/`），另把 `app.asar.unpacked/`、`resources/` 下的 `extraResources`、`extraFiles` 一起列；要列的目录从打包配置读，不在脚本里写死。
- 打包后 bundle 里有没有禁用模块：读打包器的模块清单（webpack `--json` stats、esbuild metafile）按模块路径判，比 `grep` 产物文本稳（推断）。这条能抓住 lint 漏掉的传递依赖。
- 体积：`.size-limit.json` 写 `[{ "path": "<app.asar 路径>", "limit": "150 MB", "brotli": false }]`，`npx size-limit --config <它>`。`brotli: false` 按原始字节算（默认是压缩后大小）。超限或路径缺失退 1，所以包装脚本先确认路径存在、缺失退 2。
- 样例要从头构建，每个是分钟级；体积会因时间戳、签名差几字节，上限留余量。要目标平台的机器：mac 包在 mac 上打，Windows 产物只在 Windows 上有。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 放到 asar 外面 | 走 `extraResources`、`extraFiles` 或 `asarUnpack`（[contents](https://github.com/electron-userland/electron-builder/blob/master/website/docs/contents.md)） | 从打包配置读这些目录一起列 |
| 查错产物 | 在测试包或开发二进制（`node_modules/electron`）上查 | 检查自己构建发布配置，路径指向这次的产物 |
| fuse 被翻回 | 删 `electronFuses`，或在 `afterPack` 钩子里再调 `flipFuses` | 读最终产物的 fuse，不读配置 |
| 加密或改名 | asar 加密后列不出内容；`.map` 改扩展名、`.env` 改名 | 加密包列不出内容时退 2，改查加密前的产物；按内容特征（source map 的 `"mappings"` 字段）而不只按文件名判 |
| bundle 里路径不见了 | 生产构建把模块路径压成数字 id、做了 scope hoisting，`grep` 找不到 | 读打包器的模块清单 |
| 只构建一段 | 只重建一个打包器，其余是旧文件 | 检查在干净副本上全量构建，不复用旧输出目录 |
| size-limit 放水 | `--why`（超限也退 0，见源码 `packages/size-limit/run.js`）、调大 `limit`、`ignore` 排除依赖、`--ignore-missing` | 专用配置钉死，命令不带这些参数 |

## test

推荐：
- Node 服务和工具：`node:test`，Node 内置、Stable（<https://nodejs.org/api/test.html>）；快照测试自 v23.4.0 起不再是实验功能。零依赖，适合没有构建步骤的 CommonJS 仓库。
- Electron 主进程逻辑：Vitest（版本和用法见 web.md），`vi.mock('electron')` 换掉 `BrowserWindow`、`ipcMain`、`shell`，断言代码传给它们的参数（[vi.mock](https://vitest.dev/api/vi.html#vi-mock)）。这一层判的是"我们的代码调 Electron 时传了什么"，不是 Electron 实际怎么做。
- 要真实 Electron 进程（原生模块 ABI、`safeStorage`）走 ui-test；electron-mocha 13.1.0 停在 2025-01-16，不选。

### 写成检查

```ts
vi.mock('electron', () => ({ BrowserWindow: vi.fn(), ipcMain: { handle: vi.fn() }, shell: { openExternal: vi.fn() } }))
// 调 createMainWindow() 之后：
expect(vi.mocked(BrowserWindow).mock.calls[0][0].webPreferences).toMatchObject({ contextIsolation: true, sandbox: true })
// IPC：从 ipcMain.handle 的调用里取出回调，传 senderFrame.url 为 https://evil.example 的假 event，期望抛错
```

- 命令：`node --test --test-name-pattern="<名字>" <文件>`（[过滤](https://nodejs.org/api/test.html#filtering-tests-by-name)）；`npx vitest run <文件> -t "<名字>"`。
- 退出码：`node:test` 有失败退 1；一个都没匹配上时的退出码未核实，所以包装脚本用 `--test-reporter=junit` 或 TAP 输出数执行了几个、跳过了几个，0 个或有跳过都退 1（目标测试没执行，见 common.md）。Vitest 默认找不到测试就失败。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过和待办 | `t.skip()`、`{ skip: true }`、`{ todo: true }`（todo 失败不算失败）；Vitest `.skip`、`.todo` | 包装脚本数跳过和 todo，有就退 1；测试文件是项目原有文件，改了不会出现在"规则改动"里，审视时核对它有没有被改 |
| `.only` | `--test-only` 下只跑 only；Vitest `allowOnly` 默认 `!process.env.CI` | 命令不带 `--test-only`；Vitest 设 `--allowOnly=false`（推断） |
| 更新快照 | `--test-update-snapshots`、Vitest `-u`，快照文件跟补丁一起改 | 快照文件是项目原有文件，审视时核对它有没有被改；命令不带更新参数 |
| 项目的跳过名单 | 把用例加进项目自建的隔离名单、环境变量开关 | 检查命令直接点名测试文件，不经项目的跳过机制；`command` 用 `env -i` 只传需要的变量（common.md） |
| 没有测试也过 | `--passWithNoTests`；测试文件不在 include glob 里 | 数执行个数 |
| mock 说什么就是什么 | 偏好在别处（`web-contents-created`）被改，mock 层看不到；改走 `new WebContentsView`，只 mock 了 `BrowserWindow` 的测试照样绿（推断） | 断言"所有创建窗口和视图的调用"，并配 ui-test 的运行时断言 |
| 断言放水 | `toMatchObject` 只比列出的键 | 列全约束关心的键 |

## script

推荐：
- Node 脚本：`node:assert` + `node:fs`，一条约束一个文件，失败抛 `AssertionError`；按 common.md 的形态把退出码转成 0、1、2（未捕获异常也是 1，要在顶层 `catch` 里区分断言失败和其他错误）。
- ast-grep（`@ast-grep/cli` 0.51.3，见 common.md）：匹配 JavaScript、TypeScript、HTML，`.vue` 查不了。
- 要依赖图时读 `depcruise --output-type json`。正则扫源码只在 ast-grep 表达不了时用；要名字解析时用 TypeScript 编译器 API 或 `@babel/parser`。

### 写成检查

- "必须存在某个 handler"：ast-grep 找 `$C.on('will-navigate', $H)`、`$W.setWindowOpenHandler($$$)`，`--json=stream` 输出，命中 0 个就拦（推断）。
- 暴露面清单：收集所有 `exposeInMainWorld('<key>', ...)`，含项目自己的包装函数（非隔离时直接 `Object.defineProperty(window, ...)` 的、把 `require` 暴露给页面的），和规则目录里的 `preload-api.allowlist.json` 比，多出来就拦。
- Electron 版本：`package.json` 的 `electron` 主版本号不低于规则目录里手工维护的下限，不联网。

```yaml
id: expose-raw-ipc
language: TypeScript
severity: error
message: "electron/no-raw-ipc：不把 ipcRenderer 原样暴露给页面（安全清单 20）"
rule:
  pattern: contextBridge.exposeInMainWorld($KEY, $$$ARGS)
  has: { pattern: ipcRenderer, stopBy: end }   # has/stopBy 写法未核实
```

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 正则写死引号和空格 | 对 `/require\(["']electron["']\)/`：`` require(`electron`) ``、`require ("electron")`、`const m = "electron"; require(m)`、`await import("electron")` | 用 ast-grep；变量参数的 require 单独拦 |
| 拆行、赋值后调用 | 函数名和 `(` 拆到两行；`fn = target; fn()` | 按语法树匹配标识符本身 |
| 目录和扩展名清单 | 代码放进新目录、改成 `.ts`、`.cts` | 文件清单从 `git ls-files` 取全部，再扣豁免 |
| 白名单 | 把自己的文件加进脚本里的允许清单 | 清单放规则目录（改了会出现在"规则改动"里） |
| 打印 SKIP、进跳过名单 | 输出以 `SKIP` 开头的行，或让脚本被"会弹窗"一类特征识别器判成默认跳过 | 检查直接调这条脚本，不经项目的批量 runner |
| 包装函数 | 从包装模块导出的 `exposeInMainWorld`、`const BW = BrowserWindow; new BW({...})` | 规则同时匹配包装函数名；剩下的配 ui-test 的运行时清单 |
| ast-grep 忽略注释 | `// ast-grep-ignore`、`// ast-grep-ignore: <id>` | 见 common.md |
| 遍历顺序 | `readdirSync` 的顺序文档不保证（未核实） | 输出前排序 |

## ui-test

推荐：Playwright 1.65.1（`@playwright/test`），`_electron.launch()`（[class-electron](https://playwright.dev/docs/api/class-electron)、[ElectronApplication](https://playwright.dev/docs/api/class-electronapplication)），Electron 官方测试文档也给了这条路。官方定位是实验性、支持 Electron v21+；维护者说 API 实际多年没有破坏性变化（[#39477](https://github.com/microsoft/playwright/issues/39477#issuecomment-3991183251)）。从应用外面驱动打包好的二进制属于 `e2e`，默认用 WebdriverIO（见 e2e.md）。

限制：
- Playwright 给 Electron 加 `--inspect=0 --remote-debugging-port=0` 再连上去，要求 `EnableNodeCliInspectArguments` fuse 没关。所以按安全清单 19 加固过的发布包测不了，只能测未翻 fuse 的包（推断：或让应用自己开调试端口再 `chromium.connectOverCDP`）。
- 继承了 `ELECTRON_RUN_AS_NODE=1` 会启动失败（[#39922](https://github.com/microsoft/playwright/issues/39922)，报告人复核）；`command` 用 `env -i` 只传需要的变量时不会带上它（common.md）。
- `electronApp.evaluate(({ app, dialog }) => ...)` 能在主进程执行任意代码，原生能力靠在主进程里打桩。
- 做不到（issue 都以 not planned 关闭）：`BrowserView` 不作为 Page 暴露（[#39507](https://github.com/microsoft/playwright/issues/39507)，`WebContentsView` 未核实）；`dialog.showOpenDialog` 不触发 `filechooser`（[#8278](https://github.com/microsoft/playwright/issues/8278)）；应用级快捷键、菜单加速键、原生右键菜单不生效（[#38606](https://github.com/microsoft/playwright/issues/38606)、[#11100](https://github.com/microsoft/playwright/issues/11100)），要测就在主进程直接调菜单项的 `click`。

### 写成检查

```ts
import { test, expect, _electron as electron } from '@playwright/test'
test('electron/renderer-no-node', async () => {
  const app = await electron.launch({ executablePath: process.env.APP_BINARY })
  const win = await app.firstWindow()
  expect(await win.evaluate(() => [typeof (window as any).require, typeof (window as any).process])).toEqual(['undefined', 'undefined'])
  await app.close()
})
```

- 命令：`npx playwright test -c <规则目录>/playwright.config.ts -g "<用例名>" --retries=0 --fail-on-flaky-tests --forbid-only`（[test-cli](https://playwright.dev/docs/test-cli)），JUnit 报告交给包装脚本分拦和出错（骨架见 e2e.md）。
- 检查命令自己构建这次的包再启动；不连已经在跑的开发实例（补丁后没重启测的是旧代码）。
- 通用断言放 fixture：每个新窗口自动断言"无 `require`、暴露的键等于白名单"。
- 会启动窗口、抢焦点；设备（desktop 会话）由检查命令经 aq 借还。样例只做 `detect`、`clean` 两维。截图只作证据（common.md）。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `test.skip()`、`test.fixme()`、`test.fail()` | spec 放规则目录（改了会出现在"规则改动"里）；包装脚本把跳过算出错 |
| 重试吞掉失败 | 配置 `retries` 下第二次过记为 flaky、退 0（[test-retries](https://playwright.dev/docs/test-retries)） | `--retries=0 --fail-on-flaky-tests` |
| 不在任何 project 里 | spec 不在 `testMatch` 清单、或所属 project 靠环境变量开关 | 检查用专用配置，点名 spec；包装脚本数执行个数 |
| 测的不是这次的代码 | 连已在跑的实例；没重新构建测的是旧产物 | 检查命令从头构建、用 `executablePath` 启动这次的包 |
| 测试包不等于发布包 | 测试包带测试钩子、调试端口、未翻 fuse | 约束写明测的是哪个包；发布包的 fuse 归打包产物检查（script） |
| 打桩过头 | 主进程把 `shell.openExternal`、`dialog` 换掉后，断言的只是桩被调用 | 桩只替换系统边界，断言落在桩之前的应用逻辑上；真实对话框换 e2e |
