#!/bin/sh
set -eu
version=0.1.1
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=linux-x86_64; hash=f07c3ea0300f2f4723955724a36825286f8f918da20abe91420ad99f118335eb ;;
  Linux-aarch64|Linux-arm64) target=linux-arm64; hash=032e4a4692c5cccaf4a09644d37e735026040140f720f90b66276992dfb33543 ;;
  Darwin-arm64|Darwin-x86_64) target=macos-universal; hash=f19ad593a94d95b1d8da4724df1c5e464bd4bb84a8d2bdb3e2ddde7b5482d857 ;;
  *) echo "Unsupported system. See the Bough releases." >&2; exit 1 ;;
esac
name=bough-$version-$target.tar.gz
dest=${BOUGH_BIN_DIR:-"$HOME/.local/bin"}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 "https://github.com/Vs153698/bough/releases/download/v$version/$name" -o "$tmp/$name"
(
  cd "$tmp"
  if command -v sha256sum >/dev/null; then
    printf '%s  %s\n' "$hash" "$name" | sha256sum -c -
  else
    printf '%s  %s\n' "$hash" "$name" | shasum -a 256 -c -
  fi
  tar -xzf "$name" bough
  test "$(./bough --version)" = "bough $version"
)
mkdir -p "$dest"
stage=$(mktemp "$dest/.bough.XXXXXXXX")
trap 'rm -rf "$tmp"; rm -f "$stage"' EXIT
install -m 755 "$tmp/bough" "$stage"
mv -f "$stage" "$dest/bough"
echo "Installed Bough $version to $dest/bough"
case ":${PATH:-}:" in
  *:"$dest":*) echo 'Run bough ui' ;;
  *) echo "Add $dest to PATH or run $dest/bough ui" ;;
esac
