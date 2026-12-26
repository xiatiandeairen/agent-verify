# 模块依赖和表一致

## 要守什么

项目里每个模块可以依赖谁，都写在一张完整的表里。多一条依赖、多一个没写的模块，或表里写了实际没有的，都算不过；按层写的那一行，整层都没用到也算。

理由：依赖方向反了，底层就没法单独测试和替换；编译器只拦循环依赖，不拦方向。要改模块划分时，表和工程文件一起改，这一改动用户看得到。

## 填表

表是 `deps.json`，和 `check.sh`、`check.py` 放在一起；Gradle 项目还要 `init.gradle`。先照现状填，再请用户看哪几条不该有；用户说暂时留着的也写在表里，同时记进约束的"现存违规"，表里没有别的地方能放过它。

按模块写，每个模块列出它直接依赖的模块，什么都不依赖写 `[]`：

```json
{"source": "cargo", "allow": {"core": [], "store": ["core"], "app": ["core", "store"]}}
```

模块多时先分层，层里的模块共用一行；同一层互相依赖，要在这一行里写上这一层自己。某个模块多出来的依赖，单独给它写一行：

```json
{"source": "gradle",
 "layers": {"基础": [":base", ":net"], "功能": [":chat", ":pay"]},
 "allow": {"基础": [], "功能": ["基础"], ":pay": [":chat"]}}
```

TypeScript 没有模块声明，自己划：每个模块列目录或文件，写得更长的优先。没划进去的新文件会被拦下；`src` 之外的文件，被 `src` 里不是测试的代码引用到才算，一样要划进去。

```json
{"source": "typescript", "src": "src",
 "modules": {"规则": ["src/rules"], "界面": ["src/ui", "src/main.ts"]},
 "allow": {"规则": [], "界面": ["规则"]}}
```

| `source` | 读什么 | 模块叫什么 |
|---|---|---|
| `tuist` | `tuist graph` | 目标名 |
| `cargo` | 工作区里的包，和它们用路径引用的包 | 包名 |
| `swiftpm` | 根目录的包，和它用路径引用的本地包 | 目标名 |
| `gradle` | 项目自己的 `./gradlew`，不联网 | 项目路径，如 `:core:net` |
| `typescript` | 源码里的 import；别名读 `tsconfig.json`，在别处就写 `"tsconfig"` | 表里自己起 |

- 测试目标、只给测试用的依赖和第三方库不算；TypeScript 的测试认 `*.test.*`、`*.spec.*` 和 `__tests__/`。
- TypeScript 用 npx 取固定版本的 dependency-cruiser，第一次要联网。`.vue`、`.svelte`、`.astro` 里的 import 读不了，有这些文件时报检查出错。
- 样例不用编译：写一份 `{"模块": ["依赖"]}`，用 `check.py --graph <文件>` 判。
- 读取换成项目自己的：写一段脚本输出同样格式的 `{"模块": ["依赖"]}`，`check.sh` 改成先跑它、再用 `check.py --graph <文件>` 判；表里不用写 `source`。这样拦下时说得出是哪两个模块，说不出是哪个源文件。

## 挡不住什么

- 不经过依赖声明的引用：Rust 指到别的包的 `#[path]` 和 `include!`、符号链接。Swift 里 import 了没声明的模块，只有打开编译器的检查才拦得住。
- TypeScript 里拼出来的路径，例如 ``import(`../ui/${name}`)``：读不到，也不会提醒；``new Worker(new URL("../ui/b.ts", import.meta.url))`` 这样的引用也一样。
- Cargo 用 `[patch]` 换成的本地包，既不在工作区里、也没有别的包用路径引用它；写在 `.cargo/config.toml` 里的 `[patch]`。
- 反过来会多拦的一种：Cargo 的 `[patch]` 段注释里提到本地包的名字，会当成换成了它，把注释里的名字去掉。
- 同一个模块内部的分层，例如单个 Java 模块里的包。
- TypeScript 一次只认一份 `tsconfig`。几个包各有自己的别名（都叫 `@/`，指到各自目录）时会认错：把这个包的文件当成另一个包的，不报出错。这种仓库要自己换读取的那一段。包之间用包名引用的能判，指到编译产物的要先编译。
- Gradle 的 `includeBuild` 和 `buildSrc`；Xcode 工程（不是 Tuist 生成的）；Maven。
