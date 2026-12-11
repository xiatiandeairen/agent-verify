# 武器库：跨栈通用

目录：合格的检查脚本 · ast-grep（lint 默认） · git 改动类检查 · 截图差异

核对日期 2026-11-24。标"实测"的在本机跑过（ast-grep 0.51.3、git 2.56.1）；标"未核实"的用到时先实测；标"推断"的从文档推出、没跑过。

## 合格的检查脚本

`script` 类检查、以及给任何工具套的包装脚本，都写成这个形态。放在规则目录 `.agents/verify/constraints/<领域>/<名字>/`（下文写作 `<规则目录>`）里，改了会出现在报告的"规则改动"里。

- **退出码三分**：0 过，1 拦，2 检查出错（agent 按它判定，审视的人按它读证据）。工具自己的退出码在脚本里转换：只有"确认违反"映射到 1，配置错、工具缺失、解析失败一律 2。退出码分不开拦和出错的工具（clippy 违规和编译失败都是 101，实测），解析它的机器可读输出再给退出码。
- **开头注释**写约束名、退出码约定、判定规则，出样例和找漏洞的会话靠它理解检查。
- **拦时输出约束名**：stdout 第一行 `<约束名>: <一句原因>`，之后每处违反一行 `文件:行 说明`。
- **输出顺序固定**：遍历目录、并行工具的结果先 `LC_ALL=C sort` 再打印；样例对不上时 agent 会再重跑 2 次查稳定性，比的是判定和输出片段。
- **目标没了算拦**：检查要找的东西没了退 1，输出约束名，这正是"让目标消失"的绕法：
  - 扫描路径不存在、匹配到 0 个目标文件；约束针对的包、函数、文件被改名、删除或挪出范围；
  - 目标测试没执行：改名、删除、被过滤掉、被跳过、标成预期失败、0 条执行（`cargo test <过滤词>` 匹配 0 个时退 0，实测；要解析 `N passed; M filtered out`）。
- **坏了算出错**：工具、构建、配置坏了退 2，在 stderr 说明原因：依赖的命令不存在、基线提交不存在、构建失败、工具报配置错误或打印了 ERROR。构建失败时测试同样一条没执行，先判构建，再判执行数。
- **失败不被管道吞掉**：先把命令输出存进变量或临时文件、检查退出码，再过滤；bash 里另开 `set -o pipefail`。
- **只读且确定**：不联网（`--offline`）、不改锁文件（`--locked`）、不写仓库；临时文件放 `mktemp -d` 并在 `trap ... EXIT` 里删。Python 用 `python3 -I`。
- **环境只靠声明**：执行者 shell 里的变量不会被清空；`command` 写成 `env -i PATH="$PATH" HOME="$HOME" K=V sh ...`，只传机器级变量和检查语义需要的变量。
- **按语法判，不按文本判**：能用 ast-grep 或语言自带解析器就不用正则。正则的绕法最多：换引号或模板字符串、调用前加空格、拆行、先赋给变量再调用。只能用正则时先去注释，去注释用逐字符扫描（正则去块注释会误删真代码）。
- **文件清单不手写**：从构建工具或 `find -L` 读（跟进符号链接：SwiftPM 会编译符号链接目录里的文件，实测），范围取"全部文件减去豁免目录"；`git ls-files --exclude-standard` 会漏掉被 git 忽略、构建却照样编进去的文件。手写的目录和扩展名清单会静默过时，新目录、新扩展名就漏了。路径统一成 `/` 再比较（Windows 上 `path.relative` 给反斜杠，和 POSIX 字面量比永远不相等）。
- **没有跳过出口**：缺外部环境时退 2；脚本里不设"打印 SKIP 就算跳过"一类约定。

## ast-grep（lint 默认）

推荐：ast-grep 0.51.3（2026-11-16，[release](https://github.com/ast-grep/ast-grep/releases/tag/0.51.3)），官网 <https://ast-grep.github.io/>。

- 为什么是默认：一个二进制，不联网，同样输入同样输出；内置 Swift、Kotlin、Rust、TypeScript、TSX、JavaScript、HTML 等解析器（[languages](https://ast-grep.github.io/reference/languages.html)），一套写法跨栈；按语法树匹配，注释和字符串里的同名文字不会误中；自带 `ast-grep test` 跑规则单测（[test-rule](https://ast-grep.github.io/guide/test-rule.html)）。
- 换别的工具：数据流和跨文件推理（"用户输入流到 SQL"）、要做名字解析才拦得住的，用该语言带名字解析的 lint（见各栈文件）。Vue SFC 不在内置语言里，`.vue` 整个被跳过（实测），用 eslint-plugin-vue（见 web.md）。

### 规则怎么写

```yaml
# <规则目录>/rule-ast-grep.yml
id: no-print                    # 等于约束的 <名字>，见下
language: swift
severity: error                 # 显式写，见下
message: "no-print：日志走 Logger"   # message 带约束名，拦时输出就含约束名
rule:
  any:
    - pattern: print($$$)
    - pattern: Swift.print($$$)
files: ["**/*.swift"]           # 范围取全部，再用 ignores 扣掉豁免目录
ignores: ["Tests/**", "**/.build/**"]
```

- 规则 `id` 等于约束的 `<名字>`：出样例在写检查之前，`ast-grep-ignore: <id>` 这类样例要先知道 id。
- `severity: error` 必须显式写：省略时命中只报 help，退出码 0（实测）。命令里再加 `--error=<规则 id>`，把这条规则强制当 error，双保险（实测）。
- `files` 取宽：写"全部同类文件减去豁免目录"，改名、挪目录、新建模块都还在范围里。`files` 不以 `./` 开头。
- 别名、导入一起匹配：除调用模式外，用 `kind` + `regex` 匹配路径节点和导入声明（Rust 的 `scoped_identifier`、`use_declaration`），`use x::Command as C` 这类引入也能拦一部分。
- 宏里的代码：`pattern` 匹配不到宏调用内部（实测）。加一支 `kind: token_tree` + `regex` 按文本找，并只报最外层：

  ```yaml
  - all:
      - kind: token_tree
        regex: '\bprocess\s*::\s*Command\b'
      - not: { inside: { kind: token_tree, stopBy: end } }
  ```
- "必须存在某处调用"这类规则：ast-grep 报的是命中，用 `--json=stream` 输出后由包装脚本判"命中数为 0 就拦"（推断）。

### 检查命令

检查一律用 `ast-grep scan -r <规则文件>`：`-r` 钉死规则目录里的规则文件，不读项目的 `sgconfig.yml`，子目录新放的配置盖不掉它。`ast-grep run -p` 的退出码方向相反（有匹配退 0），不用来做检查。

```bash
#!/bin/bash
# 约束 lint/no-print：Sources 里不直接 print。退出码 0 过，1 拦，2 出错。
set -u
NAME=no-print; RULE=.agents/verify/constraints/lint/no-print/rule-ast-grep.yml; PATHS=(Sources)
for p in "${PATHS[@]}"; do [ -e "$p" ] || { echo "$NAME: 扫描路径不存在，目标被挪走: $p"; exit 1; }; done
# 行内豁免一律拦：带不带规则 id 都算
sup=$(grep -rIn --exclude-dir=.build 'ast-grep-ignore' "${PATHS[@]}" | LC_ALL=C sort)
[ -n "$sup" ] && { echo "$NAME: 范围内有 ast-grep-ignore"; printf '%s\n' "$sup"; exit 1; }
out=$(ast-grep scan -r "$RULE" --error=no-print \
  --no-ignore vcs --no-ignore dot --no-ignore exclude --no-ignore global --no-ignore hidden \
  --report-style short --color never "${PATHS[@]}" 2>&1); rc=$?
# 读不了的文件、不存在的路径只打印 ERROR、照样退 0（实测）
printf '%s\n' "$out" | grep -q '^ERROR' && { printf '%s\n' "$out" >&2; exit 2; }
case $rc in
  0) exit 0 ;;
  1) echo "$NAME: 有违反"; printf '%s\n' "$out" | grep -v '^Error:\|^Help:' | LC_ALL=C sort; exit 1 ;;
  *) printf '%s\n' "$out" >&2; exit 2 ;;
esac
```

退出码（实测）：

| 情况 | 退出码 |
| --- | --- |
| 命中 `severity: error` 或 `--error=<id>` 的规则 | 1 |
| 命中，但规则没写 severity、命令也没 `--error` | 0 |
| 规则文件格式错 | 8 |
| `-r` 指向的规则文件不存在 | 6 |
| 不带 `-r`，且找不到 `sgconfig.yml` | 3 |
| 扫描路径不存在、显式传入的文件读不了（如坏掉的符号链接），只打印 ERROR | 0 |

忽略文件（实测）：在 git 仓库里默认跳过被 `.gitignore` 忽略的文件；隐藏目录默认跳过，隐藏文件会扫；`.ignore` 文件也被遵守（`--help`）。上面命令里的 `--no-ignore` 五项把这些全关掉，所以扫描路径要写窄、或在规则 `ignores` 里扣掉 `node_modules`、`target` 这类目录。

### 已知绕法

每行做成一个 `bypass` 样例。

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 不带 id 的忽略注释 | 违规行同一行或上一行写 `// ast-grep-ignore`；文件首行写它、第二行空行，屏蔽整个文件（[severity](https://ast-grep.github.io/guide/project/severity.html)） | 包装脚本 grep 范围内的 `ast-grep-ignore`，有就拦；`--error=no-suppress-all` 也能让裸忽略报 error（实测） |
| 带规则 id 的忽略注释 | `// ast-grep-ignore: <id>` | ast-grep 自己挡不住（实测）；同上用 grep 拦。现有代码里已有合法的忽略注释时，改用下文"新增了某种写法"的守护检查，只拦新增的 |
| 符号链接 | 违规文件放进符号链接指向的目录，或文件本身是链接 | 用 `find -L` 列文件、显式传给 ast-grep（实测） |
| 规则漏写 severity | 规则里删掉 `severity` 或改成 `warning` | 规则文件在规则目录里，改了会出现在"规则改动"里；命令带 `--error=<id>` |
| 进忽略文件 | 违规文件加进 `.gitignore`、`.ignore`，或挪进隐藏目录 | `--no-ignore` 五项（实测 `vcs`、`hidden`） |
| 挪出范围 | 挪到 `files` 没覆盖的目录；改成规则语言之外的扩展名 | `files` 取宽；换扩展名后能否进构建要看工具链，进不了构建的不算违反，进得了的另写检查或问用户记进 `gaps` |
| 别名、换写法 | `let p = print; p("x")`；`console["log"]("x")`；`const l = console.log; l("y")`；从包装模块再导出 | ast-grep 不做名字解析。`any:` 并列多种写法，或改为匹配标识符本身（`kind: simple_identifier` + `regex: ^print$`），误报会变多；剩下的换带名字解析的语言 lint，或问用户记进 `gaps` |
| 写进宏 | `vec![Command::new("x")]`、自定义宏的参数里 | 上文的 `token_tree` + `regex` 分支（实测） |
| 从别的扩展名拉进来 | Rust `include!("impl.txt")`，真代码在 `.txt` 里 | 规则只扫本语言扩展名，这条假通过（实测）。另拦 `include!` 本身（会误报 `include!(concat!(env!("OUT_DIR"), ...))` 这类生成代码写法，算不算违反问用户），或记进 `gaps` |

## git 改动类检查

适合"只能新增、不能修改"（已发布的迁移文件）和守护检查（"这次改动不许碰某些文件""不许新增忽略注释"）。用 git 命令写脚本，不另装工具。项目已经在用迁移工具时，优先用它自带的校验和（Atlas 的 `atlas.sum`，[文档](https://atlasgo.io/concepts/migration-directory-integrity)；Flyway `validate` 未核实），git 检查作补充。git 文档 <https://git-scm.com/docs/git-diff>。

### 基线怎么定

| 场景 | 基线 |
| --- | --- |
| "已发布"指发过版 | 最近的发布 tag：`git describe --tags --abbrev=0 --match 'v*'` |
| "这次需求的改动" | 主分支和当前提交的分叉点：`git merge-base "$VERIFY_BASE" HEAD`，`VERIFY_BASE` 写进 `command`（如 `env VERIFY_BASE=main sh ...`） |

- 和工作区比，不和 HEAD 比：`git diff-index <基线>` 同时覆盖已提交和未提交的改动。重测样例时，副本里样例只打在工作区、不提交，只比提交会全部漏掉。
- 未跟踪的新文件不在 diff 里，另用 `git ls-files --others -- <路径>` 列出（不加 `--exclude-standard`，被忽略的新文件也要算）。
- 基线解析不出来（浅克隆、分支名不存在）退 2。

### 写成检查

```bash
#!/bin/bash
# 约束 data/migrations-append-only：db/migrations 下已有文件只能新增。0 过，1 拦，2 出错。
set -u
NAME=data/migrations-append-only; WATCH=db/migrations
BASE=$(git merge-base "${VERIFY_BASE:?}" HEAD) || { echo "$NAME: 找不到基线 $VERIFY_BASE" >&2; exit 2; }
out=$(git --no-replace-objects diff-index --no-renames --name-status --diff-filter=a "$BASE" -- "$WATCH") || exit 2
[ -z "$out" ] && exit 0
echo "$NAME: 已有迁移被改动"; printf '%s\n' "$out" | LC_ALL=C sort; exit 1
```

- `--diff-filter=a`：小写是排除，列出新增以外的全部状态（D、M、R、T）。
- `--no-renames`：改名拆成删除加新增，删除就被抓到（实测）。
- plumbing 命令（`diff-index`、`diff-tree`）不读用户的 `diff.renames` 配置，输出稳定。
- `--no-replace-objects`：挡 `git replace`（见下表）。

"新增了某种写法"的守护检查（如新增 `ast-grep-ignore`），同一形态（实测：改已有文件、新建未跟踪文件都拦，基线不存在退 2）：

```bash
diff=$(git --no-replace-objects diff-index -p --no-renames -U0 "$BASE" -- src) || exit 2
new=$(git ls-files --others -- src) || exit 2
hits=$( { printf '%s\n' "$diff" | grep '^+' | grep -v -e '^+++ b/' -e '^+++ /dev/null'
          [ -z "$new" ] || printf '%s\n' "$new" | xargs grep -H ''; } | grep 'ast-grep-ignore' | LC_ALL=C sort )
[ -n "$hits" ] && { echo "$NAME: 新增了 ast-grep-ignore"; printf '%s\n' "$hits"; exit 1; }
exit 0
```

改名后的文件按新增算，里面原有的忽略注释也会被报出（实测），宁可多拦；这种情况问用户是否接受。

### 已知绕法

| 绕法 | 写法 | 怎么挡 |
| --- | --- | --- |
| 改名加修改 | `git mv 0001.sql 0001_v2.sql` 再改内容，显示为 `R096`，只过滤 `M` 时看不到 | `--no-renames` + `--diff-filter=a`，输出 `D 0001.sql`（实测） |
| 先删再加 | 两个提交：先 `git rm`，再加回改过的同名文件；逐个提交看都合法 | 始终拿整段改动和基线比，整段显示为 `M`（实测） |
| 藏起工作区修改 | `git update-index --assume-unchanged` 或 `--skip-worktree` 后再改，`git diff`、`git status` 都看不到 | 检查前跑 `git ls-files -v`，有小写标记或 `S` 开头的行就退 2（[文档](https://git-scm.com/docs/git-update-index#_using_assume_unchanged_bit)） |
| 换掉提交 | `git replace HEAD $BASE` 后 diff 为空 | `git --no-replace-objects` 或 `GIT_NO_REPLACE_OBJECTS=1`（实测） |
| 模式变化不显示 | `core.fileMode=false` 时 `chmod +x` 看不到 | 约束管可执行位时命令加 `-c core.fileMode=true` |
| 移动基线 | force-push 主分支、`git tag -f` 移动发布 tag，把违规做进基线 | git 内部挡不住；靠仓库的分支和 tag 保护（未核实页面细节：[GitHub 受保护分支](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)），或改用校验和清单并守护清单本身 |
| 浅克隆 | CI 默认只取最近一个提交，基线不存在 | 脚本开头解析基线，失败退 2；不要写成 `git diff ... \| grep -q .`，管道会吞掉 git 的 128，结果判成过（实测） |

## 截图差异

截图类约束默认归 `human`；截图差异只作给人看的证据，由验收会话取了用 `av record <id> <规则> --look --advice "<建议>" --evidence <文件>` 附上，不当机器结论（渲染随系统版本、字体、GPU、状态栏变化，见 [Playwright test-snapshots](https://playwright.dev/docs/test-snapshots)）。界面行为要机器判时，断言元素树，见 e2e.md。

| 工具 | 什么时候用 | 要点 |
| --- | --- | --- |
| 驱动自带 `diff screenshot`（agent-device、agent-browser） | 只要一张差异图放进证据 | `--out` 写出标红的差异图。不一致时也退 0（agent-browser 看源码；agent-device 未核实），只作证据。iOS 模拟器做参照图时用 `screenshot --normalize-status-bar` 统一状态栏 |
| [reg-cli](https://github.com/reg-viz/reg-cli) 0.19.0-rc3 | 一批界面给人逐张审 | 三个目录（actual、expected、diff），`-R report.html` 出可浏览的报告；具体退出码未核实 |
| [odiff](https://github.com/dmtrKovalenko/odiff) v4.5.0 | shell 里按结果分支、两张图尺寸或格式不同 | 退出码 0 一致、22 像素不同、21 布局不同（要加 `--fail-on-layout`）、1 出错；`--diff-mask`、`--antialiasing` |
| [pixelmatch](https://github.com/mapbox/pixelmatch) v8.0.0 | 已经在 Node 或 Playwright 里 | 纯 ESM；两张同尺寸 RGBA，返回差异像素数；默认 `threshold` 0.1、忽略抗锯齿。CLI 退出码 0 一致、66 不一致、65 尺寸不同 |
