# ベンチマーク

やねうら王の Wasm 版と nnue-wasm を、7 種の評価関数（[`networks.txt`](networks.txt)）で比べる。つようら王11 では、ほかの Wasm の実装とも比べる。結果は [`results/`](results/) にある。

| 指標 | 内容 |
| --- | --- |
| 評価 | `games.txt` の棋譜を 1 手ずつ進め、差分計算と推論にかかる時間を測る。着手の処理は含まない |
| 探索 | `positions.txt` の 128 局面を、深さ 10 まで 1 スレッドで探索する |

- 評価では全局面の評価値が、探索ではノード数が、すべての実装で一致することも確かめる。
- `positions.txt` は、やねうら王の標準ベンチの 4 局面と、計測用に作った自己対局の 112 局面、合法手を無作為に進めた 12 局面。
- `games.txt` は自己対局の 32 局。この棋譜も `positions.txt` も、`--samples` の局面とは別の対局から取っている。
- 実装ごとに別のプロセスで動かし、全実装を 1 回ずつ測るのを 1 周として、順番を変えながら 7 周する。結果には全周の値を残し、グラフは中央値で描く。
- 評価だけの速さは、置換表などとのキャッシュの取り合いを含まない。実際の速さは探索で見る。

## 比較対象

| 実装 | コミット |
| --- | --- |
| [やねうら王](https://github.com/yaneurao/YaneuraOu) | [`YANEURAOU_REF`](../integrations/yaneuraou/YANEURAOU_REF) |
| [chinpansy](https://github.com/Nakanishi123/chinpansy)（4096 のみ対応）、[haitaka-variants](https://github.com/na2hiro/haitaka-variants)、[ahoshogi](https://github.com/Nakanishi123/ahoshogi) | [`sources.txt`](sources.txt) |

- やねうら王は、既定では無効の高速化オプション `USE_LAZY_EVALUATE=4`、`USE_FINNY_TABLES`、`USE_FINNY_RESET` を有効にする。
- `YaneuraOu (relaxed)` は、やねうら王の Stockfish 用の relaxed SIMD の処理を通常のビルドでも使うようにしたもの。
- C++ の実装は emsdk 7.0.5 でビルドする。

## 実行

```sh
benchmarks/local.sh <作業ディレクトリ>
```

評価関数の取得、ビルド、計測をすべて行い、`result.json` に保存する。git、curl、7z、Python 3、Node.js 24、Rust が必要。周回数と評価関数も指定できる（例: `benchmarks/local.sh work 3 suisho5`）。

`BROWSER=chromium`、`firefox`、`webkit` を指定すると、やねうら王と nnue-wasm を Node.js の代わりにブラウザで測る。Playwright が必要。

`Benchmark` ワークフローは x64 と arm64 で実行し、結果を `x64.json` と `arm64.json` として成果物と実行ページに残す。これを `results/` に置いて `node benchmarks/chart.js benchmarks/results` を実行すると、グラフを更新できる。
