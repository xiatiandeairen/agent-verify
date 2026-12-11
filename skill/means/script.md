# script：产物、接口、迁移、改动规则

## 什么时候用

- 规则落在源码写法之外，又能被机器确定地判：
  - 产物：发布包的体积、内容、权限、fuse，打包后有没有禁用模块。
  - 接口面和依赖：公开 API、preload 暴露面、模块方向、不许依赖某个包、间接依赖。
  - 数据迁移：已发布的迁移文件、schema 版本。
  - 改动规则："只能新增、不能修改"、"这次改动不许碰某些文件"、"不许新增豁免注释"。
- 不归这里：
  - 能从语法树认出的写法：`static`，比文本脚本难绕。
  - 要跑起来看行为的：`test`；迁移前后数据不丢是 `integration`。
  - 噪声大到多次测量也判不稳的性能阈值：不建规则。

## 好的测试

- 拦意味着真违反了：判的是实际解析结果（`resolve` 里的实际版本、真实包名、构建出的产物），不是声明或文件名。
- 过意味着真成立：产物检查自己从头构建、写死产物路径，找不到或找到多个算检查出错；层级不明的节点判违规，不跳过。
- 改动规则拿整段改动和基线比，包括未提交、未跟踪的文件；基线解析不出来（浅克隆、分支不存在）算检查出错。
- 确定：输出排序，不读时间、网络和目录遍历顺序。
- 阈值、白名单、例外都放在规则目录、写明出处；过期的例外能被检查发现。
- 给脚本留输入注入口（如 `--describe fixture.json`），样例能直接喂构造的输入，不用真编译。
- 反例：只看最近一个提交的改动，先 `git rm` 再加回改过的同名文件，分两个提交，逐个看都合法。
- 反例：体积检查量的是上次构建留下的 debug 产物。

## 用什么工具

- 跨栈：git（改动规则）、Python 标准库或 shell 脚本；项目在用的迁移工具自带校验和时优先用它（如 Atlas 的 `atlas.sum`）。
- Swift/iOS：`swift package describe --type json`；XcodeProj；Tuist 工程用 `tuist inspect dependencies`。
- Rust：`cargo metadata`；cargo-deny；hyperfine（耗时）。
- Android：modules-graph-assert；apkanalyzer；Gradle 自定义任务。
- Web：dependency-cruiser；size-limit。
- Electron/Node：Node 脚本（`node:assert`）；@electron/fuses、@electron/asar、size-limit。

## 踩过的坑

- `git mv` 改名再改内容显示为 `R096`，只过滤 `M` 看不到（实测）：`--no-renames --diff-filter=a`，改名拆成删除加新增。
- 只和 HEAD 比会漏掉工作区改动，样例只打在工作区、不提交：用 `git diff-index <基线>` 比工作区，未跟踪文件另用 `git ls-files --others` 列（不加 `--exclude-standard`）。
- `git replace` 能让 diff 变空（实测）：git 命令加 `--no-replace-objects`。
- 改名后的文件按新增算，里面原有的豁免注释也会被"不许新增豁免"的检查报出（实测）：宁可多拦，问用户是否接受。
- `cargo metadata` 依赖成环时完整解析退 101，`--no-deps` 退 0（实测）：完整解析的非 0 算检查出错，不算过。
- `[patch]` 指定的版本不符要求时 cargo 只给 warning（实测）：读 `resolve` 里的实际版本，不信声明。
- Rust 的 `#[path = "../../b/src/x.rs"]`、`include!`、符号链接不产生依赖边，`cargo metadata` 看不到（实测）：另用 ast-grep 拦指向 crate 外的 `#[path]` 和带 `..` 的 `include!`。
