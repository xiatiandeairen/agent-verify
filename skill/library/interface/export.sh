#!/bin/sh
# 换成你项目的导出办法：把对外接口打印成文字，每次一样，只在接口变时才变。
# 命令行工具照下面改：先编出这次的代码，再把命令交给 export-cli.sh。
set -e
cargo build --quiet
exec sh "$(dirname "$0")/export-cli.sh" target/debug/mytool
