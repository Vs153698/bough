#!/bin/bash
# Release maintainer only. Requires both macOS Rust targets and Xcode CLI tools.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F '"' '/^version = / {print $2;exit}' Cargo.toml)
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_TARGET_DIR="$PWD/target"
mkdir -p dist
for arch in aarch64 x86_64; do
  cargo build --locked --release --target "$arch-apple-darwin"
done
lipo -create target/{aarch64,x86_64}-apple-darwin/release/bough -output dist/bough
codesign --force -s - dist/bough
codesign --verify --all-architectures dist/bough
lipo dist/bough -verify_arch arm64 x86_64
test "$(dist/bough --version)" = "bough $version"
cp LICENSE dist/
cd dist
archive="bough-$version-macos-universal.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$archive" bough LICENSE
shasum -a 256 "$archive" | tee SHA256SUMS
