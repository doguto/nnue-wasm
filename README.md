# nnue-wasm

[English](README.en.md)

NNUE（差分更新できる評価関数ネットワーク）を WebAssembly SIMD で動かすためのツール。

| ディレクトリ | 内容 |
| --- | --- |
| `nnue-wasm-compiler/` | Rust 製のコマンド。ネットワークの定義と重みから、専用の C++ ヘッダー（wasm SIMD intrinsics）を生成する |
| `nnue-wasm-runtime/` | アキュムレータの差分更新と `nn.bin` の読み込みを行う C++17 のヘッダーオンリーライブラリ |
| `integrations/yaneuraou/` | やねうら王への組み込み |
| `example/` | つようら王11micro をブラウザと Node.js で動かす例 |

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
    --net nn.bin --samples nnue-wasm-compiler/specs/ka2.samples \
    --target simd128 --namespace net -o net.h
```

`--samples` は任意。局面の特徴番号を渡すと、評価値を変えずに 0 の入力をまとめて飛ばせる並びにする。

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

auto weights = std::make_unique<net::Net::Weights>();
std::string error = nnue_wasm::load_network<net::Net>(data, size, *weights);

stack.push() = change;
int32_t score = stack.evaluate(*weights, position, side_to_move, layer_stack);
stack.pop();
```

`MyFeatures` は、局面と指し手から特徴番号への変換を定義する型。必要なメンバーは `accumulator_stack.h` に記載。

`AccumulatorStack` は探索スレッドごとに 1 つ持つ。`Weights` は読み取り専用なので、スレッド間で共有できる。

やねうら王への組み込みは [`integrations/yaneuraou/`](integrations/yaneuraou/) にある。

## 対応する評価関数

| 定義 | 評価関数 |
| --- | --- |
| `halfkp_256_32_32` | 水匠5、Háo、Haojian、COCO、tanuki-（WCSC29〜電竜戦3） |
| `halfkp_512_8_64` | 振電3、水匠10 |
| `halfkp_512_8_96` | tanuki- WCSC35 |
| `halfkp_768_16_64` | AobaNNUE、水匠10beta |
| `halfkp_1024_8_32` | Lí、tanuki- WCSC32 |
| `halfkp_1024_8_64` | 水匠11α、tanuki- WCSC34 |
| `halfkpvm_256_32_32` | tanuki- 電竜戦2 |
| `halfkpe9_256_32_32` | HalfKPE9（tttak）、BURNING BRIDGES |
| `kp_256_32_32` | 魚沼産やねうら王、SuishoPetite |
| `halfka2_1024_8_64` | つようら王11 |
| `ka2_2048_8_64`、`ka2_4096_8_64` | つようら王11micro、mini |
| `halfka2_1024_7_64` | 水匠11、水匠11Plus |
| `halfkahm2_1536_15_32` | 水匠11β |
| `halfk*_512_8_64*` | tatara のサンプル |

これ以外の大きさは、定義を書けば使える。

## 速度

同じ評価関数を動かす Wasm の実装と、7 種の評価関数で比べた。GitHub Actions の x64（Xeon 6975P-C）と arm64、Node.js 24、1 スレッド、中央値。条件と再現手順は [`benchmarks/`](benchmarks/) に記載。

差分計算と推論を合わせた、評価 1 回の時間。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/results/evaluation-dark.svg">
  <img alt="評価 1 回の時間" src="benchmarks/results/evaluation-light.svg">
</picture>

やねうら王に組み込んだときの探索速度。探索するノード数は変わらない。同じ命令を使うやねうら王との比は次のとおり。幅 256 の HalfKP、HalfKP_vm、KP では、arm64 の `simd128` を除いて 1.04〜1.07 倍にとどまる。

| | x64 | arm64 |
| --- | --- | --- |
| `relaxed` | 1.05〜1.47 倍 | 1.05〜1.32 倍 |
| `simd128` | 1.04〜1.39 倍 | 1.30〜1.52 倍 |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/results/search-dark.svg">
  <img alt="探索速度" src="benchmarks/results/search-light.svg">
</picture>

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
