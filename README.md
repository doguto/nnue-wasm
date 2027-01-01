# nnue-wasm

[English](README.en.md)

NNUE（差分更新できる評価関数ネットワーク）を WebAssembly SIMD で動かすためのツール。

| ディレクトリ | 内容 |
| --- | --- |
| `nnue-wasm-compiler/` | Rust 製のコマンド。ネットワークの定義と重みから、専用の C++ ヘッダー（wasm SIMD intrinsics）を生成する |
| `nnue-wasm-runtime/` | アキュムレータの差分更新と `nn.bin` の読み込みを行う C++17 のヘッダーオンリーライブラリ |
| `integrations/yaneuraou/` | やねうら王への組み込み |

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
    --net nn.bin --target simd128 --namespace net -o net.h
```

| `--target` | 必要な環境 |
| --- | --- |
| `relaxed` | Wasm relaxed SIMD（`-mrelaxed-simd`） |
| `simd128` | Wasm SIMD（`-msimd128`） |
| `scalar` | 任意の C++17 環境。結果の照合に使う |

`--profile` に局面の例を渡すと、重みを並べ替えて計算を減らす。評価値は変わらない。形式は 1 行に 1 局面で、有効な特徴番号を空白で区切る。

エンジンに組み込む。

```cpp
#include "net.h"
#include "nnue_wasm/accumulator_stack.h"

using Stack = nnue_wasm::AccumulatorStack<net::Net, MyFeatures, 256>;

auto weights = std::make_unique<net::Net::Weights>();
std::string error = nnue_wasm::load_network<net::Net>(data, size, *weights);

stack.push() = change;
int32_t score = stack.evaluate(*weights, position, side_to_move, layer_stack);
stack.pop();
```

`MyFeatures` は、局面と指し手から特徴番号への変換を定義する型。必要なメンバーは `accumulator_stack.h` に記載。

`AccumulatorStack` は探索スレッドごとに 1 つ持つ。`Weights` は読み取り専用なので、スレッド間で共有できる。

やねうら王への組み込みは [`integrations/yaneuraou/`](integrations/yaneuraou/) にある。

## 速度

やねうら王の Wasm 版に組み込んだときの探索速度（`simd128`、1 スレッド、深さ固定、Node.js 22、Xeon 2.3GHz、中央値）。

| ネットワーク | やねうら王 | nnue-wasm | 比 |
| --- | --- | --- | --- |
| つようら王11mini（4096） | 137k nps | 341k nps | 2.5 倍 |
| つようら王11micro（2048） | 219k nps | 422k nps | 1.9 倍 |

## テスト

カーネルのテストには `em++` と `node` が、`BROWSER` を指定するときは Playwright も必要。

```sh
cargo test --manifest-path nnue-wasm-compiler/Cargo.toml
g++ -std=c++17 -I nnue-wasm-runtime/include tests/accumulator_stack.cpp -o stack_test && ./stack_test
tests/run.sh nnue-wasm-compiler nnue-wasm-compiler/specs/ka2_2048_8_64.nnue relaxed [nn.bin]
BROWSER=firefox tests/run.sh nnue-wasm-compiler nnue-wasm-compiler/specs/ka2_2048_8_64.nnue simd128
```

## 参考元

次の処理は [やねうら王](https://github.com/yaneurao/YaneuraOu) と [Stockfish](https://github.com/official-stockfish/Stockfish)（いずれも GPLv3）の実装を参考にしている。

- 8 ビットに収まらない特徴変換の重みの補正
- 0 でない入力の列挙と、疎な入力の全結合
- 祖先の局面からのアキュムレータの差分更新

## ライセンス

[GPL-3.0-only](LICENSE)
