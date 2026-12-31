#!/usr/bin/env bash
# run.sh <compiler> <spec> <relaxed|simd128> [net] [compiler options...]
# BROWSER=chromium|firefox|webkit runs it in a browser instead of node, with random weights only.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
compiler="$1"; spec="$2"; target="$3"; net="${4:-}"; shift $(( $# < 4 ? $# : 4 ))
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
arguments=(); [ -n "$net" ] && arguments=(--net "$net")
"$compiler" "$spec" "${arguments[@]}" --target scalar --namespace scalar -o "$work/scalar.h" 2> /dev/null
"$compiler" "$spec" "${arguments[@]}" --target "$target" --namespace simd -o "$work/simd.h" "$@" 2> /dev/null
flags=(-msimd128); [ "$target" = relaxed ] && flags+=(-mrelaxed-simd)
if [ -n "${BROWSER:-}" ]; then flags+=(-sSINGLE_FILE=1); else flags+=(-sNODERAWFS=1); fi
em++ -std=c++20 -O3 -Wall -Wextra "${flags[@]}" -I "$root/nnue-wasm-runtime/include" \
    -DSCALAR_HEADER="\"$work/scalar.h\"" -DSIMD_HEADER="\"$work/simd.h\"" "$root/tests/kernels.cpp" \
    -sALLOW_MEMORY_GROWTH=1 -sMAXIMUM_MEMORY=4GB -sSTACK_SIZE=1MB -o "$work/test.js"
if [ -n "${BROWSER:-}" ]; then
    node "$root/tests/browser.js" "$BROWSER" "$work/test.js"
else
    node "$work/test.js" ${net:+"$net"}
fi
