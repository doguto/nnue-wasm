#!/usr/bin/env bash
# local.sh <work dir> [rounds] [network...]
# Downloads, builds and measures everything on this machine, and writes <work dir>/result.json.
# Needs git, curl, 7z, Python 3, Node.js 24 and Rust. Finished steps are not repeated.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"
dir="$(cd "$1" && pwd)"
shift
if [ -z "${EMSDK:-}" ]; then
  export EMSDK="$dir/emsdk"
  [ -d "$EMSDK" ] || git clone --quiet --depth 1 --branch 7.0.5 https://github.com/emscripten-core/emsdk.git "$EMSDK"
  "$EMSDK/emsdk" install 7.0.5
  "$EMSDK/emsdk" activate 7.0.5
fi
"$here/download.sh" "$dir/networks"
revision="$(git -C "$here" rev-parse HEAD)"
if [ "$(cat "$dir/revision" 2> /dev/null)" != "$revision" ]; then
  rm -rf "$dir/build"
  rustup target add wasm32-unknown-unknown
  "$here/build.sh" "$dir/networks" "$dir/build"
  echo "$revision" > "$dir/revision"
fi
node "$here/run.js" "$dir/build" "$dir/networks" "$dir/result.json" "$@"
