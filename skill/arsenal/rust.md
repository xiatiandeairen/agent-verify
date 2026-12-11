# 武器库：Rust

目录：lint · 编译期的边界 · test · script · ui-test

核对日期 2026-11-24；标"未核实"的用到时先实测。工具链 stable 1.100.0（[channel](https://static.rust-lang.org/dist/channel-rust-stable.toml)），crate 版本取自 crates.io 的 `max_stable_version`。

所有检查都按同一个形态写：一个放在规则目录 `.agents/verify/constraints/<领域>/<名字>/`（下文写作 `<规则目录>`）里的包装脚本，退出码 0 = 过、1 = 拦、2 = 检查出错；拦时第一行打印约束名，命中位置排序后输出。下面只写每类工具在这个形态里要注意的地方。

## lint

- 默认用 ast-grep（见 [common.md](common.md)）；ast-grep 表达不了、或别名等绕法太容易时，用 clippy。clippy 做名字解析，`use std::process::exit as quit; quit(1)` 一样拦得住。
- clippy：随工具链发布。文档 <https://doc.rust-lang.org/clippy/>，全部 lint <https://clippy.rust-lang.org/stable/index.html>，配置项 <https://doc.rust-lang.org/clippy/lint_configuration.html>。
- 适合：禁用调用和类型（`clippy.toml` 的 `disallowed-methods`、`disallowed-types`、`disallowed-macros`，每项 `{ path, reason }`）；`unwrap_used`、`panic`、`too_many_lines` 这类内置 lint。
- 格式归 rustfmt（`cargo fmt --all --check`，0 = 不用改，1 = 要改；[README](https://github.com/rust-lang/rustfmt)），一般不写成约束。

### ast-grep 写 Rust 规则的注意点（已实测）

- 宏调用内部的代码只是 token 树，`pattern` 匹配不到 `vec![std::process::exit(1)]` 里的调用；要覆盖宏内，加一条 `kind: token_tree` + `regex` 的规则。
- `pattern: std::thread::sleep($$$)` 匹配不到 `use std::thread; thread::sleep(d)` 和 `use ... as nap`；要么用 `any:` 并列写法、按末段名匹配（误报变多），要么改用 clippy。
- 带规则 id 的 `// ast-grep-ignore: <id>` 能放行，`--error=no-suppress-all` 只挡裸 ignore；配一条守护检查扫新增的 ignore 注释（见 common.md 的 git 检查）。

### 写成检查

- clippy 发现违规和编译失败都退出 101（实测），分不开"拦"和"出错"，所以一律包一层脚本，用 JSON 输出按 lint 码计数（字段 `.message.code.code`，实测；格式见 [cargo JSON messages](https://doc.rust-lang.org/cargo/reference/external-tools.html#json-messages)）。
- 钉死配置：`CLIPPY_CONF_DIR` 指向 `<规则目录>`，里面放这条检查专用的 `clippy.toml`。clippy 先看 `CLIPPY_CONF_DIR`，再从 crate 目录向上找（[configuration](https://doc.rust-lang.org/clippy/configuration.html)），所以子目录新放的 `clippy.toml` 盖不掉它（未核实）。
- 只查一条、关掉行内豁免：`-A clippy::all -F <lint>`。命令行开关右边覆盖左边；源码属性优先于命令行，只有 `forbid` 例外，`forbid` 之后再写 `#[allow]`/`#[expect]` 会报 E0453（[lint levels](https://doc.rust-lang.org/rustc/lints/levels.html)）。E0453 也算拦（未核实：E0453 的消息里带 lint 名）。

```sh
#!/bin/sh
# <规则目录>/check.sh：0 过，1 拦，2 出错
name=<约束名>; lint=clippy::disallowed_methods
root=$(git rev-parse --show-toplevel) || exit 2
out=$(CLIPPY_CONF_DIR="$root/.agents/verify/constraints/$name" \
  cargo clippy --workspace --all-targets --all-features --locked \
  --message-format=json -- -A clippy::all -F "$lint"); code=$?
hits=$(printf '%s\n' "$out" | jq -r --arg l "$lint" '
  select(.reason == "compiler-message") | .message
  | select(.code.code == $l or (.code.code == "E0453" and (.message | contains($l))))
  | .spans[0] | "\(.file_name):\(.line_start)"' | sort -u)
[ -n "$hits" ] && { echo "$name"; echo "$hits"; exit 1; }
[ "$code" -ne 0 ] && exit 2
exit 0
```

- 脚本和 `clippy.toml` 都在规则目录里，改了会出现在报告的"规则改动"里。
- 基线里有别的 `deny` lint 违规时，编译停在那个 crate，这个脚本会退 2；落地前先确认基线退出 0。
- 稳定：补丁要改到被检查 crate 的文件，保证 clippy 重新分析而不是读缓存（未核实：缓存命中时诊断是否原样重放）。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 属性豁免 | `#[allow(clippy::x)]`、`#[expect(...)]`、crate 根 `#![allow]` | 命令行 `-F`；另配 `[lints.clippy] allow_attributes_without_reason = "deny"`（restriction 组，1.61 起） |
| 只对 clippy 豁免 | `#[cfg_attr(clippy, allow(clippy::x))]`；`#[cfg(not(clippy))]` 让 clippy 看不到代码 | 前者 `-F` 挡；后者用 ast-grep 守护检查拦 `cfg(not(clippy))`（[configuration](https://doc.rust-lang.org/clippy/configuration.html)） |
| 改配置 | 根 `clippy.toml` 调阈值、删 `disallowed-*` 项；列表不写 `".."` 会替换默认值 | 配置放规则目录（改了会出现在"规则改动"里） |
| 局部配置遮蔽 | 子 crate 目录新放 `clippy.toml` | `CLIPPY_CONF_DIR` 钉死 |
| 降 Cargo.toml 级别 | 删 `[lints] workspace = true`，或 `[lints.clippy] x = "allow"`（[manifest lints](https://doc.rust-lang.org/cargo/reference/manifest.html#the-lints-section)） | 命令行 `-F` 在后，覆盖 Cargo 传入的级别 |
| 环境和 cargo 配置 | `RUSTFLAGS="--cap-lints=warn"`；`.cargo/config.toml` 的 `build.rustflags`；`CARGO_BUILD_WARNINGS=allow` | `command` 用 `env -i` 只传需要的变量，挡前者（common.md）；`.cargo/config.toml` 用 git 守护检查（见 common.md） |
| 不进检查范围 | 代码放进未开的 `cfg(feature)`、别的平台 `cfg`、`build.rs` 生成后 `include!` | 命令带 `--all-targets --all-features`；平台 `cfg` 拦不住的写进 `gaps` |
| 宏内、别名（ast-grep） | 见上面"注意点" | 宏用 `token_tree` 规则；别名改用 clippy |
| 豁免注释（ast-grep） | `// ast-grep-ignore: <id>` | 守护检查扫新增注释 |

## 编译期的边界

可见性（`pub(crate)`、`pub(in path)`，[visibility](https://doc.rust-lang.org/reference/visibility-and-privacy.html)）、依赖声明（没声明的 crate 用不了，[dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html)）、`[lints.rust] unsafe_code = "forbid"` 由每次编译守着；要守的是"违规写法编不过"和"声明没被放宽"，分开写（取舍见 land.md）：

| 要守的 | `type` | 工具 |
| --- | --- | --- |
| 从 crate 外用私有项编不过 | `compile` | trybuild 编译失败测试 |
| 项仍是 `pub(crate)`、没有 `pub use` 再导出 | `lint` | ast-grep 规则 |
| 不依赖某个 crate | `script` | `cargo metadata` 允许表（script 节） |
| `unsafe_code = "forbid"` 还在 | `script` | 读 `Cargo.toml` 的 `[lints]` 段（Python `tomllib`） |

### 编译失败测试（compile）

- trybuild 1.0.125（<https://docs.rs/trybuild/latest/trybuild/>）：`tests/ui/<约束名>.rs` 写一段违规用法，必须编译失败，且输出和同名 `.stderr` 一致。`.stderr` 里带错误码和位置（例如私有项 E0603，实际码用样例确认），所以"违反约束"和别的编译错误分得开。入口 `tests/compile_fail.rs` 里 `trybuild::TestCases::new().compile_fail("tests/ui/<约束名>.rs")`。
- 每个文件被编成依赖被测 crate 的独立 crate，只能测"从 crate 外看"的边界；crate 内的模块私有、`pub(in path)` 用 lint 守声明。
- 放宽声明后片段编过了，trybuild 判失败，所以它同时拦放宽；但只覆盖片段写到的用法，别的入口（新加的 `pub use`）靠 lint。
- 包装脚本走 test 节的计数核对；入口、`tests/ui/<约束名>.rs` 和 `.stderr` 是项目里的文件，改了不会出现在"规则改动"里，审视时要核对它们有没有被改。`TRYBUILD` 环境变量不传（`TRYBUILD=overwrite` 会把当前输出写成期望）。`.stderr` 缺失时是否判失败未核实。

### 声明守护（lint、script）

- 可见性：ast-grep 规则匹配目标项，可见性不是期望值就拦；同一规则拦把它 `pub use` 出去的再导出。`pub fn $F` 这类 pattern 会不会也匹配 `pub(crate) fn` 未核实，用 `clean` 样例确认。
- 依赖：见 script 节的 `cargo metadata` 允许表；源码绕过 Cargo 图的写法用 ast-grep 拦（见下表）。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 加依赖声明 | `[dependencies]`、`[dev-dependencies]`、`[build-dependencies]`、`[target.'cfg(..)'.dependencies]` | `cargo metadata` 允许表脚本（script 节） |
| 放宽可见性 | `pub(crate)` 改 `pub`；上层 `pub use` 再导出 | 编译失败测试编过即拦；ast-grep 规则拦声明和再导出 |
| 改期望 | 改 `tests/ui/*.rs` 让片段合法，或改 `.stderr` | 审视时核对这些文件有没有被改 |
| 绕过 Cargo 图 | `#[path = "../../b/src/x.rs"] mod x;`、`include!("../../b/src/x.rs")`、符号链接（都不产生依赖边，实测） | ast-grep 规则拦指向本 crate 外的 `#[path]` 和带 `..` 的 `include!`；放行 `include!(concat!(env!("OUT_DIR"), ...))`，否则误报生成代码 |
| 条件编译 | 违规放进未开的 feature 或别的平台 `cfg`（[cfg](https://doc.rust-lang.org/reference/conditional-compilation.html)） | `--all-features`；平台差异写进 `gaps` |
| lint 降级 | `deny` 用 `#[allow]` 压；`forbid` 用 `--cap-lints=warn` 压；删 `[lints]` 段 | 用 `forbid`；`command` 用 `env -i`，不传 `RUSTFLAGS`；`[lints]` 段用 script 守 |

## test

- 跑：cargo-nextest 0.9.152（<https://nexte.st/>）；零安装时用 `cargo test`。写：assert_cmd 2.2.2（[docs](https://docs.rs/assert_cmd/)，CLI 退出码和输出）、insta 1.49.0（[insta.rs](https://insta.rs/)，输出格式快照）、proptest 1.12.0（[docs](https://docs.rs/proptest/)，数据不变量）。
- 适合：产品行为、CLI 输出和退出码、数据迁移前后不丢数据。

### 写成检查

退出码 0 不等于测试跑过：`cargo test` 的过滤词匹配 0 个测试时退出 0（实测）。所以包装脚本必须核对"执行了几个、跳过了几个"，再定退出码：

```sh
#!/bin/sh
# 0 过；1 拦（有失败、执行数不足、有跳过）；2 出错（编译失败、没有结果行）
name=<约束名>; want=1
export RUSTUP_AUTO_INSTALL=0   # 缺工具链时报错，不去联网下载
out=$(cargo test --offline --locked --test <目标> -- --exact <测试名> 2>&1); code=$?
printf '%s\n' "$out"
set -- $(printf '%s\n' "$out" | awk '/^test result:/ { n++; for (i = 1; i < NF; i++) {
  if ($(i+1) ~ /^passed/) p += $i; if ($(i+1) ~ /^failed/) f += $i
  if ($(i+1) ~ /^ignored/) g += $i } } END { print n ? p+0 : -1, f+0, g+0 }')
[ "$1" -lt 0 ] && exit 2
if [ "$2" -gt 0 ] || [ "$1" -lt "$want" ] || [ "$3" -gt 0 ]; then
  echo "$name: passed=$1 failed=$2 ignored=$3"; exit 1
fi
[ "$code" -ne 0 ] && exit 2
exit 0
```

- 结果行形如 `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out`（实测）；`want` 是这条约束应执行的测试数。
- nextest：`cargo nextest run --retries 0 -E 'test(=<测试名>)'`，`test()` 默认是包含匹配，必须带 `=`（[filtersets](https://nexte.st/docs/filtersets/reference/)）。退出码 100 = 有失败，101 = 编译失败（[NextestExitCode](https://docs.rs/nextest-metadata/latest/nextest_metadata/enum.NextestExitCode.html)），4 = 没跑到测试（未核实）；同样核对计数，摘要行格式未核实。
- `command` 里设 `env INSTA_UPDATE=no`（缺快照或不一致时直接失败，[insta advanced](https://insta.rs/docs/advanced/)）；proptest 要稳定时同样设 `PROPTEST_RNG_SEED`。
- 副本要带齐测试用的假件和 fixtures 目录，缺文件属于"出错"。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 跳过 | `#[ignore]` | 计数核对 `ignored == 0` |
| 筛选落空 | 改测试名、改过滤词 | 计数核对执行数下限；nextest 用 `=` 精确匹配 |
| 条件编译 | `#[cfg(target_os = "linux")]`、`#[cfg(feature)]` 包住测试 | 执行数下限 |
| 削弱断言 | 删 `assert!`、改期望值、提前 `return`、加 `#[should_panic]` | 守护检查：同一改动既改实现又改这条约束的测试文件，判拦（见 common.md 的 git 检查） |
| 测试和实现分叉 | 实现里 `if cfg!(test) { ... }` | ast-grep 规则拦非测试代码里的 `cfg!(test)`。`tests/` 下的集成测试调用的库和二进制不带 `cfg(test)` 编译，这条写法对它们不生效 |
| 嗅探测试环境 | 实现里看 `CARGO_MANIFEST_DIR`、临时目录、测试设的 `XDG_*_HOME`，在测试里走另一条路（实测拦不住） | 拦不住；问用户记进 `gaps` |
| 换掉跑测试的程序 | 项目里加 `.cargo/config.toml`，把 `target.<triple>.runner` 换成假程序，照参数打印 `test X ... ok` 和 `test result: ok`（实测能骗过计数） | 项目里有 cargo 配置文件就拦 |
| 换掉测试目标 | `Cargo.toml` 加 `[[test]] name = "<目标>" path = "tests/<假文件>.rs"`，同名目标换成全是空测试的文件（实测能骗过计数） | 核对 cargo 输出的 `Running tests/<目标>.rs (`，对不上就拦 |
| 重试 | `.config/nextest.toml` 的 `retries`、`NEXTEST_RETRIES`（[retries](https://nexte.st/docs/features/retries/)） | 命令写死 `--retries 0`；`command` 用 `env -i` |
| insta | `INSTA_UPDATE=always`、`INSTA_FORCE_PASS=1`、`cargo insta accept`、redaction 藏字段 | `command` 里固定 `INSTA_UPDATE=no`；`.snap` 文件走 git 守护 |
| proptest | `PROPTEST_CASES=1`；删 `proptest-regressions/` 种子（[Config](https://docs.rs/proptest/latest/proptest/test_runner/struct.Config.html)） | `command` 用 `env -i`；种子目录走 git 守护 |
| trybuild | `TRYBUILD=overwrite` | `command` 用 `env -i`；审视时核对 `.stderr` 有没有被改 |

## script

- 依赖图：`cargo metadata --format-version 1 --locked`（[cargo-metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html)）+ jq 或 Python，零安装。
- 外部 crate 禁用：cargo-deny 0.22.0 的 `[bans]`（[bans](https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html)）。
- 文件规模、只许新增、规则文件守护：shell + git（见 common.md）。
- 体积和耗时：`cargo build --release --locked` 后量产物字节数；耗时用 hyperfine 2.0.0（<https://github.com/sharkdp/hyperfine>）`--export-json` 导出后脚本比阈值。
- 语法级规则归 lint（ast-grep）。

### 写成检查

- 工作区内部依赖方向：`cargo metadata --format-version 1 --no-deps --locked`，遍历 `packages[].dependencies` 里带 `path` 的项，和一张允许边的表比对，不在表里退 1。按 `name`（真实包名）比，不按 `rename`；`dev`、`build`、`target`、`optional` 依赖都会列出，规则没明说允许就一律算。
- 间接依赖（"A 不许经别人依赖 B"）：去掉 `--no-deps`，用 `resolve.nodes[].deps[].pkg` 求可达。依赖成环时完整解析退 101、`--no-deps` 退 0（实测），所以完整解析的非 0 退出要算"出错"而不是"过"。
- `[patch]` 指定的版本和要求不符时 cargo 只给 warning（实测）：脚本读 `resolve` 里的实际版本，不信声明。
- cargo-deny：`cargo deny check bans`，退出码是位集合，bans 失败为 `0x2`（[check](https://embarkstudios.github.io/cargo-deny/cli/check.html)）；包装脚本只把 bans 失败（`0x2`）转成 1，其余非 0 转成 2。配置文件用 `--config <规则目录>/deny.toml` 钉死。
- 体积：`stat -f%z`（macOS）/ `stat -c%s`（Linux）。性能类阈值留余量并多次取中位数，噪声大的写进约束的边界讨论。
- 脚本自己保证输出排序，不读时间和网络。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 改名依赖 | `foo = { package = "b", path = "../b" }` | 按 `name` 比 |
| 换依赖种类 | 放进 `dev`/`build`/`target`/`optional` | 不按种类过滤 |
| 间接依赖 | 经第三个 crate 转一道 | 算闭包；不算的写进 `gaps` |
| 源码直接引用 | `#[path]`、`include!`、符号链接，不产生依赖边（实测） | ast-grep 规则，见编译期的边界节 |
| 搬走真代码 | 违规代码挪到另一个 crate，原地留空壳转调 | 多数拦不住，交用户定是否写进 `gaps` |
| 改允许表或 `deny.toml` | 直接加一条 | 表放规则目录（改了会出现在"规则改动"里） |
| cargo-deny 放宽 | `[bans] allow-workspace = true`、`[graph] exclude`、`exclude-dev = true`、`targets` 只列部分平台（[cfg](https://embarkstudios.github.io/cargo-deny/checks/cfg.html)）；`wrappers` 只看直接依赖者 | 钉死 `--config`；间接依赖另算闭包 |
| 扫描范围写死 | 新目录（`benches/`、`examples/`）不在 `find` 列表里 | 用 `git ls-files` 取全量再按规则筛 |
| 体积性能 | 改阈值；量 debug 产物；改 `[profile.release]` 的 `strip`、`opt-level`（[profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)） | 阈值放规则目录；命令自己从头 `--release` 构建并写明产物路径；`Cargo.toml` 的 profile 段走 git 守护 |

## ui-test

不适用：Rust 程序的命令行和终端界面行为在 test 层用 assert_cmd + insta 断言，不需要设备；Rust 做移动端核心库时，界面测试归宿主平台的栈。Rust 生态里叫 "UI test" 的（trybuild、compiletest）是比对编译器输出，归 test（见编译期的边界节）。
