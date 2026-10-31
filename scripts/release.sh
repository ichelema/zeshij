#!/usr/bin/env bash
# Release files in dist/ (F19.11): dist/zeshij-<version>-linux-x86_64/ with the plugin
# (zeshij.wasm), the CLI (zeshij), its man page, the bash, zsh and fish completions, README and
# LICENSE; the same folder as a .tar.gz; SHA256SUMS of the archive and of zeshij.wasm.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(grep -m1 '^version' cli/Cargo.toml | cut -d'"' -f2)
name="zeshij-$version-linux-x86_64"
out="dist/$name"

cargo wasm
cargo build --release -p zeshij-cli
bin=target/release/zeshij

mkdir -p "$out/completions"
cp target/wasm32-wasip1/release/zeshij.wasm "$bin" README.md LICENSE "$out/"
cp target/wasm32-wasip1/release/zeshij.wasm dist/
# Local subcommands only: an empty PATH proves they never call zellij.
PATH=/var/empty "$bin" man >"$out/zeshij.1"
PATH=/var/empty "$bin" completion bash >"$out/completions/zeshij.bash"
PATH=/var/empty "$bin" completion zsh >"$out/completions/_zeshij"
PATH=/var/empty "$bin" completion fish >"$out/completions/zeshij.fish"

tar -C dist -czf "dist/$name.tar.gz" "$name"
(cd dist && sha256sum "$name.tar.gz" zeshij.wasm >SHA256SUMS)
cat dist/SHA256SUMS
