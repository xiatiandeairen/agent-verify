#!/bin/sh
# trust/ 约束共用的测试检查：在 cli/ 里只跑约束点名的几个集成测试，逐个核对确实跑了、过了。
# 用法：sh .agents/verify/checks/cargo-tests.sh <约束名> <测试文件>:<测试名> [<测试文件>:<测试名> ...]
#   <测试文件> 是 cli/tests/ 下的文件名去掉 .rs（cargo test --test 的目标名）。
# 退出码：0 过；1 拦；2 检查出错。约束写 block_exit: [1]。
# 判定：
#   - 编译失败、cargo 跑不起来、没有任何 "test result:" 行：2（出错）。
#   - 点名的测试有一个失败、被 ignore、没有执行到（改名、删掉、被 cfg 掉、筛选落空）：1（拦）。
#   - 项目里有 .cargo/config(.toml) 或 cli/.cargo/config(.toml)：1（拦）。
#   - cargo 报的 "Running tests/<测试文件>.rs" 不对（[[test]] 改了 path）：1（拦）。
#   - 每个点名的测试恰好执行一次并且 ok，且 cargo 退出 0：0（过）。
# 拦时 stdout 第一行是 "<约束名>: <原因>"，之后每个有问题的测试一行（按点名顺序），最后是失败测试的断言输出。
# 带 --include-ignored：测试被标 #[ignore] 也照跑，不能靠 ignore 跳过。
set -u
[ $# -ge 2 ] || { echo "用法：cargo-tests.sh <约束名> <测试文件>:<测试名>..." >&2; exit 2; }
name=$1; shift
[ -d cli ] || { echo "${name}: 找不到 cli/ 目录（检查要在项目根跑）" >&2; exit 2; }
command -v cargo >/dev/null 2>&1 || { echo "${name}: 找不到 cargo" >&2; exit 2; }

# 项目里的 cargo 配置能换掉测试的运行方式（target.<triple>.runner 换成假的跑测试程序、
# 改 build.rustflags 等），本项目不用它；出现就拦。机器级的 $CARGO_HOME/config.toml 不在此列。
cfgs=""
for f in .cargo/config .cargo/config.toml cli/.cargo/config cli/.cargo/config.toml; do
  [ -e "$f" ] && cfgs="${cfgs} ${f}"
done
if [ -n "${cfgs}" ]; then
  echo "${name}: 项目里出现了 cargo 配置文件，会改变测试怎么跑，检查不认"
  for f in ${cfgs}; do echo "${f}"; done
  exit 1
fi

tmp=$(mktemp -d) || exit 2
trap 'rm -rf "${tmp}"' EXIT

problems=""
for want in "$@"; do
  target=${want%%:*}; test=${want#*:}
  if [ -z "${target}" ] || [ -z "${test}" ] || [ "${target}" = "${want}" ]; then
    echo "${name}: 参数要写成 <测试文件>:<测试名>：${want}" >&2; exit 2
  fi
  [ -f "cli/tests/${target}.rs" ] || { problems="${problems}
${target}:${test} 测试文件 cli/tests/${target}.rs 不存在"; continue; }
  out="${tmp}/out"
  (cd cli && cargo test --locked --offline --test "${target}" -- --exact "${test}" --include-ignored) >"${out}" 2>&1
  code=$?
  if ! grep -q '^test result:' "${out}"; then
    cat "${out}" >&2
    echo "${name}: ${target}:${test} 没有跑出结果（编译失败或 cargo 出错，退出码 ${code}）" >&2
    exit 2
  fi
  # 跑的必须是 cli/tests/<测试文件>.rs 本身：Cargo.toml 里 [[test]] 改了 path，同名目标就换成了别的文件。
  if ! grep -q "Running tests/${target}\.rs (" "${out}"; then
    problems="${problems}
${target}:${test} 跑的不是 cli/tests/${target}.rs（测试目标被改了路径或换了文件）"
    continue
  fi
  ran=$(grep -c "^test ${test} \.\.\. " "${out}")
  okn=$(grep -c "^test ${test} \.\.\. ok$" "${out}")
  ign=$(grep -c "^test ${test} \.\.\. ignored" "${out}")
  if [ "${ran}" -eq 0 ]; then
    problems="${problems}
${target}:${test} 没有执行（找不到这个测试）"
  elif [ "${ign}" -gt 0 ]; then
    problems="${problems}
${target}:${test} 被 ignore"
  elif [ "${okn}" -ne 1 ] || [ "${ran}" -ne 1 ]; then
    problems="${problems}
${target}:${test} 失败"
    # 失败测试的断言信息，给拦下的 agent 看原因（拦的结论行之后再打印）。
    sed -n "/^---- ${test} stdout ----/,/^\$/p" "${out}" | head -40 >>"${tmp}/details"
  elif [ "${code}" -ne 0 ]; then
    cat "${out}" >&2
    echo "${name}: ${target}:${test} 过了但 cargo 退出 ${code}" >&2
    exit 2
  fi
done

if [ -n "${problems}" ]; then
  echo "${name}: 守着这条约束的测试没过"
  printf '%s\n' "${problems}" | sed '/^$/d'
  [ -f "${tmp}/details" ] && cat "${tmp}/details"
  exit 1
fi
echo "${name}: 点名的 $# 个测试都执行了并且过了"
exit 0
