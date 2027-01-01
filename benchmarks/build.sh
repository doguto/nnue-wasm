#!/usr/bin/env bash
# build.sh <networks dir> <output dir>
# Builds every implementation. EMSDK and EMSDK_YANEURAOU are the directories of emsdk 7.0.5 and 3.1.43.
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
for network in micro:2048 mini:4096; do
  for target in simd128 relaxed; do
    mkdir -p "$work/generated/${network%:*}-$target"
    "$root/nnue-wasm-compiler/target/release/nnue-wasm-compiler" "$root/nnue-wasm-compiler/specs/ka2_${network#*:}_8_64.nnue" \
      --net "$networks/${network%:*}/nn.bin" --samples "$root/nnue-wasm-compiler/specs/ka2.samples" \
      --target "$target" --namespace nnue_wasm_net -o "$work/generated/${network%:*}-$target/nnue_wasm_net.h" > /dev/null
  done
done

# build_yaneuraou <evaluate|search> <variant> <network> <width>
build_yaneuraou() {
  local name="$1-$2-$3" emsdk="$EMSDK_YANEURAOU" flags link=""
  # emsdk 7.0.5 makes YaneuraOu faster, but its search does not work there.
  if [ "$1" = evaluate ]; then
    emsdk="$EMSDK"
    link="-sINCOMING_MODULE_JS_API=print,printErr,postRun,wasmBinary,locateFile,mainScriptUrlOrBlob"
  fi
  # The options that YaneuraOu recommends for speed. They are off by default.
  flags="-DUSE_LAZY_EVALUATE=4 -DUSE_FINNY_TABLES -DUSE_FINNY_RESET"
  case "$2" in
    nnue-wasm-*) flags="-DUSE_LAZY_EVALUATE=4 -DUSE_NNUE_WASM -I$work/generated/$3-${2#nnue-wasm-} -I$root/integrations/yaneuraou/include -I$root/nnue-wasm-runtime/include" ;;
  esac
  case "$2" in
    *-relaxed) flags="$flags -mrelaxed-simd" ;;
  esac
  mkdir -p "$out/$name" "$work/objects/$name"
  if ! PATH="$emsdk/upstream/emscripten:$PATH" make -C "$yaneuraou/source" tournament COMPILER=em++ TARGET_CPU=WASM PYTHON=python3 \
    YANEURAOU_EDITION="YANEURAOU_ENGINE_SFNN_ka2_$4_8_64_progress8" OBJDIR="$work/objects/$name" TARGET="$out/$name/yaneuraou.js" \
    EM_EXPORT_NAME=YaneuraOu EM_INITIAL_MEMORY_SIZE=167772160 EXTRA_CPPFLAGS="$flags" EXTRA_LDFLAGS="$link" > "$work/$name.log" 2>&1; then
    tail -n 30 "$work/$name.log" >&2
    return 1
  fi
}
export -f build_yaneuraou
export EMSDK EMSDK_YANEURAOU out work root yaneuraou

# The parallel builds share these headers.
for width in 2048 4096; do
  (cd "$yaneuraou/source" && python3 ../tools/build/nnue_arch_gen.py "SFNN_ka2_${width}_8_64_progress8" nnue/architectures > /dev/null)
done
for mode in evaluate search; do
  for variant in yaneuraou yaneuraou-relaxed nnue-wasm-simd128 nnue-wasm-relaxed; do
    echo "$mode $variant micro 2048"
    echo "$mode $variant mini 4096"
  done
done > "$work/list"
xargs -P "$jobs" -L 1 bash -c 'build_yaneuraou "$@"' _ < "$work/list"
