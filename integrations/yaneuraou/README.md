# やねうら王への組み込み

[やねうら王](https://github.com/yaneurao/YaneuraOu) の Wasm 版の評価関数を nnue-wasm で動かす。対象は標準 NNUE と SFNN。`SFNNv20_*` と共通・分割層（`c*_s*x*`）の SFNN には対応しない。

| ファイル | 内容 |
| --- | --- |
| `YANEURAOU_REF` | 対応するやねうら王のコミット |
| `yaneuraou.patch` | やねうら王への変更。`USE_NNUE_WASM` を定義したビルドで有効になる |
| `include/nnue_wasm/yaneuraou.h` | 局面から特徴番号への変換と、評価関数ファイルの読み込み |
| `include/nnue_wasm/move_ordering.h` | 駒を取らない手の採点と並べ替えの SIMD 版。探索の結果は変わらない |
| `fetch.sh` | やねうら王を取得してパッチを当てる |
| `self_play.js` | 自己対局による検証 |

## ビルド

emsdk 7.0.5 を使う。`$NNUE_WASM` はこのリポジトリの絶対パス。

```sh
$NNUE_WASM/integrations/yaneuraou/fetch.sh yaneuraou

mkdir generated
nnue-wasm-compiler $NNUE_WASM/nnue-wasm-compiler/specs/ka2_2048_8_64.nnue --net eval/nn.bin \
    --samples $NNUE_WASM/nnue-wasm-compiler/specs/ka2.samples --target simd128 --namespace nnue_wasm_net -o generated/nnue_wasm_net.h

make -C yaneuraou/source tournament COMPILER=em++ TARGET_CPU=WASM PYTHON=python3 \
    YANEURAOU_EDITION=YANEURAOU_ENGINE_SFNN_ka2_2048_8_64_progress8 \
    TARGET=$PWD/yaneuraou.js EM_EXPORT_NAME=YaneuraOu EM_INITIAL_MEMORY_SIZE=167772160 \
    EXTRA_CPPFLAGS="-DUSE_NNUE_WASM -I$PWD/generated -I$NNUE_WASM/integrations/yaneuraou/include -I$NNUE_WASM/nnue-wasm-runtime/include" \
    EXTRA_LDFLAGS="-sINCOMING_MODULE_JS_API=print,printErr,postRun,wasmBinary,locateFile,mainScriptUrlOrBlob,noExitRuntime"
```

`noExitRuntime` がないと、探索の途中で Emscripten のランタイムが終了し、`go` に応答しなくなる。

`YANEURAOU_EDITION` は評価関数の型に合わせる（例: 水匠5 は `YANEURAOU_ENGINE_NNUE` と `halfkp_256_32_32.nnue`）。`--samples` には、同じ特徴量の `specs/*.samples` を渡す（ないものは省く）。

生成するヘッダーの名前は `nnue_wasm_net.h`、名前空間は `nnue_wasm_net` にする。

## 検証

`EXTRA_CPPFLAGS` に `-DNNUE_WASM_VERIFY` を足すと、評価と手の並べ替えの結果をやねうら王の実装と比べ、違えば中断する。

```sh
node $NNUE_WASM/integrations/yaneuraou/self_play.js . eval 10
```
