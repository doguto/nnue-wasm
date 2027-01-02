#!/usr/bin/env bash
# build.sh: builds wasm/. Needs Rust and em++ of emsdk 7.0.5.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

node -e 'require(process.argv[1])().catch((error) => { console.error(error); process.exit(1); })' "$here/network.js"
cargo build --quiet --locked --release --manifest-path "$root/nnue-wasm-compiler/Cargo.toml"
"$root/integrations/yaneuraou/fetch.sh" "$work/yaneuraou"

for target in relaxed simd128; do
  mkdir -p "$work/$target" "$here/wasm/$target"
  "$root/nnue-wasm-compiler/target/release/nnue-wasm-compiler" "$root/nnue-wasm-compiler/specs/ka2_2048_8_64.nnue" \
    --net "$here/eval/nn.bin" --samples "$root/nnue-wasm-compiler/specs/ka2.samples" \
    --target "$target" --namespace nnue_wasm_net -o "$work/$target/nnue_wasm_net.h"
  flags="-DUSE_LAZY_EVALUATE=4 -DUSE_NNUE_WASM -I$work/$target -I$root/integrations/yaneuraou/include -I$root/nnue-wasm-runtime/include"
  [ "$target" = relaxed ] && flags="$flags -mrelaxed-simd"
  make -C "$work/yaneuraou/source" -j"$(nproc)" tournament COMPILER=em++ TARGET_CPU=WASM PYTHON=python3 \
    YANEURAOU_EDITION=YANEURAOU_ENGINE_SFNN_ka2_2048_8_64_progress8 OBJDIR="$work/$target/objects" TARGET="$work/$target/yaneuraou.js" \
    EM_EXPORT_NAME=YaneuraOu EM_INITIAL_MEMORY_SIZE=167772160 EXTRA_CPPFLAGS="$flags" \
    EXTRA_LDFLAGS="-sINCOMING_MODULE_JS_API=print,printErr,postRun,wasmBinary,locateFile,mainScriptUrlOrBlob,noExitRuntime" > "$work/$target/log" 2>&1 \
    || { tail -n 30 "$work/$target/log" >&2; exit 1; }
  cp "$work/$target"/yaneuraou.{js,wasm} "$here/wasm/$target/"
done
