# nnue-wasm

[日本語](README.md)

Tools for running NNUE (efficiently updatable neural networks) with WebAssembly SIMD.

| Directory | Contents |
| --- | --- |
| `nnue-wasm-compiler/` | A Rust command that turns a network description and its weights into a specialized C++ header (wasm SIMD intrinsics) |
| `nnue-wasm-runtime/` | A C++17 header-only library: incremental accumulator updates and `nn.bin` loading |
| `integrations/yaneuraou/` | Integration with the shogi engine YaneuraOu |

## Build

```sh
cargo install --path nnue-wasm-compiler
```

## Usage

Describe the network:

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

Generate the header:

```sh
nnue-wasm-compiler nnue-wasm-compiler/specs/ka2_2048_8_64.nnue \
    --net nn.bin --samples nnue-wasm-compiler/specs/ka2.samples \
    --target simd128 --namespace net -o net.h
```

`--samples` is optional. Given the features of some positions, it reorders the units so that more zero inputs are skipped. The evaluation does not change.

| `--target` | Requires |
| --- | --- |
| `relaxed` | Wasm relaxed SIMD (`-mrelaxed-simd`) |
| `simd128` | Wasm SIMD (`-msimd128`) |
| `scalar` | Any C++17 compiler; the reference for the tests |

Use it in an engine:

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

`MyFeatures` maps positions and moves to feature indices. Its members are listed in `accumulator_stack.h`.

Keep one `AccumulatorStack` per search thread. `Weights` is read-only and can be shared.

## Speed

Compared with other Wasm implementations running the same networks (Tsuyouraou 11 mini / micro, width 4096 / 2048). GitHub Actions x64 and arm64, Node.js 24, 1 thread, median. See [`benchmarks/`](benchmarks/) for the conditions and how to reproduce (Japanese).

Time per evaluation, incremental update and inference together:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/results/evaluation-dark.svg">
  <img alt="Time per evaluation" src="benchmarks/results/evaluation-light.svg">
</picture>

Search speed inside YaneuraOu: 1.3x to 1.5x the original with `relaxed`, 1.2x to 1.3x with `simd128`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/results/search-dark.svg">
  <img alt="Search speed" src="benchmarks/results/search-light.svg">
</picture>

## Credits

The following parts are based on the implementations in [YaneuraOu](https://github.com/yaneurao/YaneuraOu) and [Stockfish](https://github.com/official-stockfish/Stockfish), both GPLv3:

- the correction of feature transformer weights that do not fit in 8 bits
- the enumeration of nonzero inputs and the sparse affine layer
- the incremental accumulator update from an ancestor position

## License

[GPL-3.0-only](LICENSE)
