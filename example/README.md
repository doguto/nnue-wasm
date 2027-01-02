# つようら王11micro の例

nnue-wasm を組み込んだやねうら王を、ブラウザと Node.js で動かす。

```sh
node example/server.js                                          # http://localhost:8000
node example/cli.js relaxed "startpos moves 7g7f" "depth 20"    # 局面と探索条件は省略できる
```

Node.js 24 が必要。評価関数は、初回の実行時に `eval/` へダウンロードする。

| ファイル | 内容 |
| --- | --- |
| `index.html` | 対局と解析の画面 |
| `cli.js` | コマンドラインでの探索 |
| `server.js` | `index.html` を配信するサーバー。スレッドに必要な COOP、COEP ヘッダーを付ける |
| `wasm/relaxed/`、`wasm/simd128/` | ビルド済みのやねうら王。`simd128` は relaxed SIMD に対応しない環境用 |
| `build.sh` | `wasm/` を作り直す。Rust と emsdk 7.0.5 が必要 |

`wasm/` は GPL-3.0。ソースコードは、[やねうら王](https://github.com/yaneurao/YaneuraOu)の [`YANEURAOU_REF`](../integrations/yaneuraou/YANEURAOU_REF) のコミットと、このリポジトリにある。
