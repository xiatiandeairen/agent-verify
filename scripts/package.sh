#!/bin/bash
# 构建 macOS 通用的 av（Apple 芯片和 Intel），打成 cli/target/dist/av-<版本>-macos.tar.gz，打印它的 sha256。
# 只在本地生成文件：不改版本号、不打 tag、不上传。发布步骤见 RELEASING.md。
# 退出码：0 打好了；1 版本号对不上、构建失败或产物不对。
set -euo pipefail
cd "$(dirname "$0")/.."
die() { echo "package: $*" >&2; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' cli/Cargo.toml | head -1)
grep -q "\"version\": \"${version}\"" .claude-plugin/plugin.json \
  || die "cli/Cargo.toml says ${version}, .claude-plugin/plugin.json does not"

cd cli
dist=target/dist
mkdir -p "${dist}"
# 源码路径会编进二进制，里面有编译机的用户名：换掉。后写的优先，仓库目录放后面
flags="${RUSTFLAGS:+${RUSTFLAGS} }--remap-path-prefix=${HOME}=~ --remap-path-prefix=${PWD}=."
targets=(aarch64-apple-darwin x86_64-apple-darwin)
for t in "${targets[@]}"; do RUSTFLAGS="${flags}" cargo build -q --release --locked --target-dir target --target "${t}"; done
lipo -create -output "${dist}/av" "target/${targets[0]}/release/av" "target/${targets[1]}/release/av"
[ "$(lipo -archs "${dist}/av")" = "x86_64 arm64" ] || die "not universal: $(lipo -archs "${dist}/av")"
[ "$("${dist}/av" --version)" = "av ${version}" ] || die "the binary reports $("${dist}/av" --version)"
if grep -qaF "${HOME}/" "${dist}/av"; then die "the binary contains paths under the home directory"; fi

tarball="${dist}/av-${version}-macos.tar.gz"
tar -czf "${tarball}" -C "${dist}" av
echo "cli/${tarball}"
shasum -a 256 "${tarball}" | cut -d' ' -f1
