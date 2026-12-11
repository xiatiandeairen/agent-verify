#!/bin/sh
# Constraint apple/core-no-force-unwrap: the Apple logic layer does not force unwrap.
# Exit 0 pass, 1 block, 2 error.
#
# Scope: every .swift file under apple/Core (the TodoCore package), found with `find -L`
# so files ignored by git, hidden directories, symlinked files and symlinked directories
# are included (SwiftPM compiles through symlinks; hidden ones are scanned to be safe),
# minus apple/Core/Tests, apple/Core/.build and the package manifests
# (apple/Core/Package.swift, Package@swift-*.swift).
# Rule: core-no-force-unwrap.yml (postfix `x!`, implicitly unwrapped `T!`, unsafelyUnwrapped,
# `init!`, `x!!`).
# Block when:
#   - the rule matches anywhere in scope;
#   - any file in scope contains `ast-grep-ignore` (ast-grep cannot turn off suppressions
#     that name a rule id, so every suppression comment in scope is a block);
#   - no .swift file is left in scope (the logic layer moved out of the package).
# Error when ast-grep is missing or fails for any other reason.
set -u
LC_ALL=C
export LC_ALL
# Split file lists on newlines only, so a path with a space stays one argument.
IFS='
'
NAME=core-no-force-unwrap
CORE=apple/Core
RULE=.agents/verify/constraints/apple/core-no-force-unwrap/rule-ast-grep.yml

command -v ast-grep >/dev/null 2>&1 || { echo "$NAME: 找不到 ast-grep" >&2; exit 2; }
[ -f "$RULE" ] || { echo "$NAME: 规则文件不存在: $RULE" >&2; exit 2; }

if [ -d "$CORE" ]; then
  files=$(find -L "$CORE" \( -path "$CORE/.build" -o -path "$CORE/Tests" \) -prune -o \
    \( -type f -name '*.swift' ! -path "$CORE/Package.swift" ! -path "$CORE/Package@*.swift" \) -print) ||
    { echo "$NAME: 列文件失败" >&2; exit 2; }
  files=$(printf '%s\n' "$files" | sed '/^$/d' | sort)
else
  files=
fi
if [ -z "$files" ]; then
  echo "$NAME: $CORE 下找不到逻辑层的 Swift 文件，逻辑层被挪走或删除"
  exit 1
fi

# shellcheck disable=SC2086 # file list is split on newlines on purpose (IFS above)
suppress=$(grep -Hn 'ast-grep-ignore' $files 2>/dev/null | cut -d: -f1,2 | sed 's/$/ 有 ast-grep-ignore 注释，豁免不被接受/')

# shellcheck disable=SC2086
out=$(ast-grep scan -r "$RULE" --error=core-no-force-unwrap --error=no-suppress-all \
  --no-ignore vcs --no-ignore dot --no-ignore exclude --no-ignore global --no-ignore hidden \
  --follow --report-style short --color never $files 2>&1)
rc=$?
# ast-grep only prints ERROR and exits 0 for a file it cannot read (e.g. a broken symlink).
if printf "%s\n" "$out" | grep -q "^ERROR"; then
  printf "%s\n" "$out" >&2; echo "$NAME: ast-grep 读不了某些文件" >&2; exit 2
fi
case $rc in
  0) hits= ;;
  1) hits=$(printf '%s\n' "$out" | grep -E '^.+:[0-9]+:[0-9]+: error\[' |
       sed -E 's/^(.+:[0-9]+:[0-9]+): error\[([^]]+)\].*/\1 \2/' |
       sed -e 's/ core-no-force-unwrap$/ 强制解包/' -e 's/ no-suppress-all$/ 不带规则名的 ast-grep-ignore/')
     [ -n "$hits" ] || { printf '%s\n' "$out" >&2; echo "$NAME: ast-grep 退出 1 但没解析出命中" >&2; exit 2; } ;;
  *) printf '%s\n' "$out" >&2; echo "$NAME: ast-grep 出错（退出码 $rc）" >&2; exit 2 ;;
esac

all=$(printf '%s\n%s\n' "$hits" "$suppress" | sed '/^$/d' | sort -u)
if [ -n "$all" ]; then
  echo "$NAME: 逻辑层用了强制解包，值为 nil 时会直接崩溃；改用 if let、guard let 或 ??"
  printf '%s\n' "$all"
  exit 1
fi
echo "$NAME: ok"
