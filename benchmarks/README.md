# ベンチマーク

同じ評価関数（つようら王11）を動かせる Wasm の実装を比べる。結果は [`results/`](results/) にある。

| 指標 | 内容 |
| --- | --- |
| 評価 | `games.txt` の棋譜を 1 手ずつ進め、差分計算と推論にかかる時間を測る。着手の処理は含まない |
| 探索 | やねうら王に組み込み、深さ 12 まで 1 スレッドで探索する |

評価では全局面の評価値が、探索ではノード数が、すべての実装で一致することも確かめる。

## 比較対象

| 実装 | コミット |
| --- | --- |
| [やねうら王](https://github.com/yaneurao/YaneuraOu) | [`YANEURAOU_REF`](../integrations/yaneuraou/YANEURAOU_REF) |
| [chinpansy](https://github.com/Nakanishi123/chinpansy)（4096 のみ対応）、[haitaka-variants](https://github.com/na2hiro/haitaka-variants)、[ahoshogi](https://github.com/Nakanishi123/ahoshogi) | [`sources.txt`](sources.txt) |

- やねうら王は、既定では無効の高速化オプション `USE_LAZY_EVALUATE=4`、`USE_FINNY_TABLES`、`USE_FINNY_RESET` を有効にする。
- `YaneuraOu (relaxed)` は、やねうら王の Stockfish 用の relaxed SIMD の処理を通常のビルドでも使うようにしたもの。
- C++ の実装は emsdk 7.0.5 でビルドする。探索だけは、7.0.5 ではやねうら王が動かないため 3.1.43 を使う。

## 実行

`networks/{micro,mini}/` に `nn.bin` と `progress.bin` を置く。

```sh
rustup target add wasm32-unknown-unknown
EMSDK=<emsdk 7.0.5> EMSDK_YANEURAOU=<emsdk 3.1.43> benchmarks/build.sh networks build
node benchmarks/run.js build networks result.json
```

`Benchmark` ワークフローは x64 と arm64 で実行し、結果を `x64.json` と `arm64.json` として成果物と実行ページに残す。これを `results/` に置いて `node benchmarks/chart.js benchmarks/results` を実行すると、グラフを更新できる。
