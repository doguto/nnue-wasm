# nnue-wasm

NNUE（差分更新できる評価関数ネットワーク）を WebAssembly SIMD で動かすためのツール。

| ディレクトリ | 内容 |
| --- | --- |
| `nnue-wasm-compiler/` | Rust 製のコマンド。ネットワークの定義と重みから、専用の C++ ヘッダー（wasm SIMD intrinsics）を生成する |
| `nnue-wasm-runtime/` | アキュムレータの差分更新と `nn.bin` の読み込みを行う C++17 のヘッダーオンリーライブラリ |

## ビルド

```sh
cargo install --path nnue-wasm-compiler
```

## 使い方

ネットワークを定義する。

```
network ka2_2048_8_64
features 1791 active 40
transformer 2048
pairwise_mul clamp 127 shift 7
stacks 8
affine 8
sqr_concat_clip shift 6
affine 64
clip shift 6
affine 1
```

ヘッダーを生成する。

```sh
nnue-wasm-compiler nnue-wasm-compiler/specs/ka2_2048_8_64.nnue \
    --net nn.bin --target relaxed --namespace net -o net.h
```

| `--target` | 必要な環境 |
| --- | --- |
| `relaxed` | Wasm relaxed SIMD（`-mrelaxed-simd`） |
| `simd128` | Wasm SIMD（`-msimd128`） |
| `scalar` | 任意の C++17 環境。結果の照合に使う |

エンジンに組み込む。

```cpp
#include "net.h"
#include "nnue_wasm/accumulator_stack.h"

using Stack = nnue_wasm::AccumulatorStack<net::Net, MyFeatures, 256>;

stack.push() = change;
int32_t score = stack.evaluate(weights, position, side_to_move, layer_stack);
stack.pop();
```

`MyFeatures` は、局面と指し手から特徴番号への変換を定義する型。必要なメンバーは `accumulator_stack.h` に記載。

## テスト

カーネルのテストには `em++` と `node` が必要。

```sh
cargo test --manifest-path nnue-wasm-compiler/Cargo.toml
g++ -std=c++17 -I nnue-wasm-runtime/include tests/accumulator_stack.cpp -o stack_test && ./stack_test
tests/run.sh nnue-wasm-compiler nnue-wasm-compiler/specs/ka2_2048_8_64.nnue relaxed [nn.bin]
```

## 参考元

次の処理は [やねうら王](https://github.com/yaneurao/YaneuraOu) と [Stockfish](https://github.com/official-stockfish/Stockfish)（いずれも GPLv3）の実装を参考にしている。

- 8 ビットに収まらない特徴変換の重みの補正
- 0 でない入力の列挙と、疎な入力の全結合
- 祖先の局面からのアキュムレータの差分更新

## ライセンス

[GPL-3.0-only](LICENSE)
