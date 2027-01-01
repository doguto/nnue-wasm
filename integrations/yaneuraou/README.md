# やねうら王への組み込み

[やねうら王](https://github.com/yaneurao/YaneuraOu) の Wasm 版の評価関数を nnue-wasm で動かす。対象は特徴量が K+A2 の SFNN（`SFNN_ka2_*`）。

| ファイル | 内容 |
| --- | --- |
| `YANEURAOU_REF` | 対応するやねうら王のコミット |
| `yaneuraou.patch` | やねうら王への変更。`USE_NNUE_WASM` を定義したビルドで有効になる |
| `include/nnue_wasm/yaneuraou.h` | 局面から特徴番号への変換と、評価関数ファイルの読み込み |
| `fetch.sh` | やねうら王を取得してパッチを当てる |
| `self_play.js` | 自己対局による検証と、プロファイルの作成 |
| `ka2.profile` | K+A2 の特徴番号によるプロファイル。幅や重みが違うネットワークにも使える |

## ビルド

emsdk 3.1.43 を使う。`$NNUE_WASM` はこのリポジトリの絶対パス。

```sh
$NNUE_WASM/integrations/yaneuraou/fetch.sh yaneuraou

mkdir generated
nnue-wasm-compiler $NNUE_WASM/nnue-wasm-compiler/specs/ka2_2048_8_64.nnue --net eval/nn.bin \
    --profile $NNUE_WASM/integrations/yaneuraou/ka2.profile --target simd128 --namespace nnue_wasm_net -o generated/nnue_wasm_net.h

make -C yaneuraou/source tournament COMPILER=em++ TARGET_CPU=WASM PYTHON=python3 \
    YANEURAOU_EDITION=YANEURAOU_ENGINE_SFNN_ka2_2048_8_64_progress8 \
    TARGET=$PWD/yaneuraou.js EM_EXPORT_NAME=YaneuraOu EM_INITIAL_MEMORY_SIZE=167772160 \
    EXTRA_CPPFLAGS="-DUSE_NNUE_WASM -I$PWD/generated -I$NNUE_WASM/integrations/yaneuraou/include -I$NNUE_WASM/nnue-wasm-runtime/include"
```

生成するヘッダーの名前は `nnue_wasm_net.h`、名前空間は `nnue_wasm_net` にする。

## 検証

`EXTRA_CPPFLAGS` に `-DNNUE_WASM_VERIFY` を足すと、評価のたびにやねうら王の実装と結果を比べ、違えば中断する。

```sh
node $NNUE_WASM/integrations/yaneuraou/self_play.js . eval 10
```

## プロファイルの作成

`EXTRA_CPPFLAGS` に `-DNNUE_WASM_PROFILE` を足してビルドし、自己対局の局面を書き出す。

```sh
node $NNUE_WASM/integrations/yaneuraou/self_play.js . eval 8 4 ka2.profile
```
