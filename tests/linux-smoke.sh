#!/bin/sh
# Run with the devnap containerd VM running and a working network.
set -eu
bin="$(pwd)/target/release/bough"
dir=$(mktemp -d "$HOME/.devnap-smoke.XXXXXX")
cd "$dir"
export DEVNAP_PROJECT="devnap-smoke-$$"
trap '"$bin" compose down || true; rm -f "$dir/Dockerfile" "$dir/compose.yaml"; rmdir "$dir"' EXIT
printf 'FROM alpine:3.21\nRUN echo devnap-ok >/check\nCMD ["cat","/check"]\n' >Dockerfile
"$bin" build -t "$DEVNAP_PROJECT" .
"$bin" run --rm "$DEVNAP_PROJECT" | grep devnap-ok
printf 'services:\n  test:\n    image: %s\n    command: ["sleep","120"]\n' "$DEVNAP_PROJECT" >compose.yaml
"$bin" compose up -d
"$bin" compose ps
"$bin" stats
"$bin" compose down
"$bin" ctl rmi "$DEVNAP_PROJECT"
