#!/usr/bin/env bash
# build.sh <networks dir> <output dir>
# Builds every implementation. EMSDK is the directory of emsdk 7.0.5.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
networks="$(cd "$1" && pwd)"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
work="$out/work"
jobs="${JOBS:-$(nproc)}"

(cd "$networks" && sha256sum --check --quiet "$here/networks.sha256")
mkdir "$work"
cp -r "$here/adapters" "$work/adapters"

while read -r name url commit; do
  git init --quiet "$work/$name"
  git -C "$work/$name" fetch --quiet --depth 1 "$url" "$commit"
  git -C "$work/$name" checkout --quiet FETCH_HEAD
done < "$here/sources.txt"

for name in haitaka ahoshogi; do
  ln -s "$work/$name" "$work/adapters/$name/upstream"
  (cd "$work/adapters/$name" && RUSTFLAGS="-C target-feature=+simd128" cargo build --quiet --locked --release --target wasm32-unknown-unknown)
  cp "$work/adapters/$name/target/wasm32-unknown-unknown/release/bench_$name.wasm" "$out/$name.wasm"
done

"$EMSDK/upstream/emscripten/em++" -std=c++23 -O3 -DNDEBUG -msimd128 -DCHINPANSY_CUSTOM_MINI_PRODUCT \
  -I"$work/chinpansy/core/include" -I"$work/chinpansy/core/src" \
  "$work"/chinpansy/core/src/*.cpp "$work/chinpansy/platform/mini_wasm.cpp" "$work/adapters/chinpansy.cpp" \
  -sMODULARIZE=1 -sEXPORT_NAME=Chinpansy -sENVIRONMENT=node -sFILESYSTEM=1 -sEXPORTED_RUNTIME_METHODS=FS \
  -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=1MB -o "$out/chinpansy.js"

# All variants use the same source: the patch of nnue-wasm has no effect without USE_NNUE_WASM.
yaneuraou="$work/yaneuraou"
"$root/integrations/yaneuraou/fetch.sh" "$yaneuraou"
cp "$here/adapters/yaneuraou.cpp" "$yaneuraou/source/main.cpp"
# Upstream has a relaxed SIMD path, but only for its Stockfish mode.
python3 - "$yaneuraou/source/nnue/simd.h" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding="utf-8", newline="").read()
text, count = re.subn(r"(m128_add_dpbusd_epi32\([^)]*\) \{\r?\n#if STOCKFISH)", r"\1 || defined(__wasm_relaxed_simd__)", text)
assert count == 1
open(path, "w", encoding="utf-8", newline="").write(text)
PY

cargo build --quiet --locked --release --manifest-path "$root/nnue-wasm-compiler/Cargo.toml"
while read -r network _ spec samples; do
  for target in simd128 relaxed; do
    mkdir -p "$work/generated/$network-$target"
    "$root/nnue-wasm-compiler/target/release/nnue-wasm-compiler" "$root/nnue-wasm-compiler/specs/$spec.nnue" \
      --net "$networks/$network/nn.bin" --samples "$root/nnue-wasm-compiler/specs/$samples.samples" \
      --target "$target" --namespace nnue_wasm_net -o "$work/generated/$network-$target/nnue_wasm_net.h" > /dev/null 2>&1
  done
done < "$here/networks.txt"

# build_yaneuraou <variant> <network> <edition>
build_yaneuraou() {
  local name="$1-$2" flags
  # YaneuraOu links with STRICT, which ignores these. Without noExitRuntime the runtime exits before the search ends.
  local link="-sINCOMING_MODULE_JS_API=print,printErr,postRun,wasmBinary,locateFile,mainScriptUrlOrBlob,noExitRuntime"
  # The options that YaneuraOu recommends for speed. They are off by default.
  flags="-DUSE_LAZY_EVALUATE=4 -DUSE_FINNY_TABLES -DUSE_FINNY_RESET"
  case "$1" in
    nnue-wasm-*) flags="-DUSE_LAZY_EVALUATE=4 -DUSE_NNUE_WASM -I$work/generated/$2-${1#nnue-wasm-} -I$root/integrations/yaneuraou/include -I$root/nnue-wasm-runtime/include" ;;
  esac
  case "$1" in
    *-relaxed) flags="$flags -mrelaxed-simd" ;;
  esac
  mkdir -p "$out/$name" "$work/objects/$name"
  if ! PATH="$EMSDK/upstream/emscripten:$PATH" make -C "$yaneuraou/source" tournament COMPILER=em++ TARGET_CPU=WASM PYTHON=python3 \
    YANEURAOU_EDITION="YANEURAOU_ENGINE_$3" OBJDIR="$work/objects/$name" TARGET="$out/$name/yaneuraou.js" \
    EM_EXPORT_NAME=YaneuraOu EM_INITIAL_MEMORY_SIZE=167772160 EXTRA_CPPFLAGS="$flags" EXTRA_LDFLAGS="$link" > "$work/$name.log" 2>&1; then
    tail -n 30 "$work/$name.log" >&2
    return 1
  fi
}
export -f build_yaneuraou
export EMSDK out work root yaneuraou

# The parallel builds share these headers.
while read -r _ edition _; do
  case "$edition" in
    SFNN_* | NNUE_halfkp_*) (cd "$yaneuraou/source" && python3 ../tools/build/nnue_arch_gen.py "$edition" nnue/architectures > /dev/null) ;;
  esac
done < "$here/networks.txt"
while read -r network edition _; do
  for variant in yaneuraou yaneuraou-relaxed nnue-wasm-simd128 nnue-wasm-relaxed; do
    echo "$variant $network $edition"
  done
done < "$here/networks.txt" > "$work/list"
xargs -P "$jobs" -L 1 bash -c 'build_yaneuraou "$@"' _ < "$work/list"
