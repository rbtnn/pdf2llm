# PDF 200文書のベンチマーク

開発用の[合成PDFレイアウト評価](synthetic/README.md)を別に用意しています。合成コーパスはv3（1,350件）とv4（2,550件、複数ページ・追加カテゴリを含む）で、生成PDFと正解データはリポジトリに含めません。AWS構成図専用の[AWS Diagram Benchmark v1](aws/README.md)（600件、draw.io/PDF/PNG/JPEG）も追加しています。

## 現行の回帰ゲート

一般ベンチマークの最新の受け入れ基準は[general-baseline.json](general-baseline.json)に記録しています。

```sh
npm run bench:general -- \
  --root /path/to/opendataloader-bench \
  --cli rust/target/release/pdf2llm \
  --out /tmp/pdf2llm-general-result.json
```

標準の評価条件は `--ocr never --no-images --no-diagrams` です。Overallの低下、NID/TEDS/MHSの0.001を超える低下、欠測、対象件数の変化を拒否します。文書集合と文書別スコアも照合し、文書単位のOverall 0.02超またはNID/TEDS/MHS 0.05超の低下を拒否します。許容値はコマンドラインで変更できます。結果を世代保存する場合は `--history-dir /path/to/history` を指定します。

合成ベンチマークは生成済みの `bench/synthetic/v3` を使い、次のように実行します。

```sh
npm run bench:synth -- \
  --cli rust/target/release/pdf2llm \
  --data bench/synthetic/v3 \
  --work /tmp/p2l-synthetic-pred \
  --out /tmp/p2l-synthetic-result.json
npm run bench:synth:compare -- bench/synthetic/baseline.json /tmp/p2l-synthetic-result.json
```

AWS構成図ベンチマークは次のように実行します。

```sh
node bench/aws/generate.mjs --out bench/aws/data
python3 bench/aws/evaluate.py --cli rust/target/release/pdf2llm \
  --data bench/aws/data --work /tmp/aws-bench-work --out /tmp/aws-bench-result.json
python3 bench/aws/compare.py bench/aws/baseline.json /tmp/aws-bench-result.json
```

この節より下の表は、v0.2.0時点の比較記録です。最新値は[quality-roadmap.md](../docs/plans/quality-roadmap.md)を参照してください。

**[現行 Rust 版（v0.2.0）の測定結果](native.md)** · [測定値 JSON](native.json)

以下の表は、比較のために残した **旧版 v0.1.0（Poppler 使用）** の結果です。v0.2.0 以降の Rust CLI は PDFOxide と RTen で動作し、Poppler 等の外部コマンドを呼び出しません。

[opendataloader-bench の固定版](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109) の PDF、正解、評価コードを使用。上流の公式ランキングではなく、同一ホストでの独自測定です。文書・正解・予測本文は同梱していません。[集計データ](results.json) に各回の所要時間と全指標を記録しました。

## 通常の CLI で Markdown を保存する時間

各方式で200ファイル（各1ページ）を1プロセスのバッチとして3回、順番を入れ替えて実行。OCR・図面解析なし、表あり。CLI 起動・入力・変換・Markdown 書き出し込み、ビルド・採点時間を除きます。ファイルキャッシュは破棄していません。

| CLI | 1回目 (秒) | 2回目 | 3回目 | 中央値 | ms/文書 | 対 Node |
|---|---:|---:|---:|---:|---:|---:|
| Node / PDF.js | 6.844 | 6.624 | 6.614 | 6.624 | 33.12 | 1.00× |
| Python / Poppler | 4.346 | 4.353 | 4.431 | 4.353 | 21.76 | 1.52× |
| Rust / Poppler | 2.328 | 2.360 | 2.351 | 2.351 | 11.76 | 2.82× |
| Rust / Poppler `--jobs 4` | 0.582 | 0.580 | 0.591 | 0.582 | 2.91 | 11.38× |

Rust 1並列と4並列は各回、全ファイルで出力がバイト単位で一致しました。4並列の値は複数文書のスループットです。単一の長い PDF 内のページは並列化しません。Node は PDF.js による罫線解析、Python は複数の Poppler コマンド、Rust は `pdftohtml` 1回と独自のレイアウト処理を使います。**言語単独の速度差ではなく、パイプライン全体の比較**です。Rust の実験版には OCR・作図・画像入力・罫線解析・JSON 出力はありません。

## 品質

同じ評価器で本文版と通常出力を別々に採点。200件全件を変換、欠測なし。読み順 NID は200件、表 TEDS は42件、見出し MHS は107件が対象です。Overall は各文書で値がある指標を平均し、文書間で平均したものです。

| 本文版 | Overall | 読み順 | 表 | 見出し | 通常出力 Overall |
|---|---:|---:|---:|---:|---:|
| Node fast | 0.7257 | 0.8831 | 0.3511 | 0.3998 | 0.6881 |
| Node standard | 0.7257 | 0.8831 | 0.3511 | 0.3998 | 0.6620 |
| Node full | 0.7257 | 0.8831 | 0.3511 | 0.3998 | 0.6597 |
| Python | 0.5644 | 0.8350 | 0.0948 | 0.0000 | 0.6122 |
| Rust | 0.7289 | 0.8768 | 0.3553 | 0.4468 | 0.7164 |

- 本文版はファイル情報・ページ見出しなどを除外。Node では `pages[].blocks` の Markdown に限定し、画像 OCR の補足、図の代替テキスト、推定図は除外します。Python と Rust は出力からページ本文を切り出します。通常出力には独自の見出しや元ファイル情報が入るため、作業ディレクトリでも値が変わり得ます。ページ見出しだけでも MHS に影響するので、値が高ければ構造が正しいとは限りません。
- Node fast は `--ocr never --no-diagrams`。standard は自動 OCR・図面解析なし、full は自動 OCR・図面解析あり（ともに `eng+jpn`）。品質測定用の変換時間はそれぞれ約6.5秒、132.9秒、137.7秒（各1回、本文・通常の2種を保存、他作業の影響あり）。後者2モードは各150件の OCR を実行。1ページで描画命令数の上限による警告が出ました。本文版のスコアが同じでも、画像内のテキストや図の正確性はこの指標では評価できません。
- Rust の初版は Overall 0.702、TEDS 0.103。失敗例を確認し、表をまたぐキャプションと中央揃えの列を扱うよう修正して同じ200件を再測定しました。独立したテストセットではなく、0.003程度の総合差で優劣は断定できません。日本語・AWS図面・スキャンの品質を示す数値でもありません。

## 再現手順

測定環境: Linux x86_64、AMD Ryzen 9 6900HX（16論理CPU）、Node 24.24.0、Python 3.14.11、Rust 1.96.1 release、Poppler 25.12.0。Node / Python 版は `2a21e29`、旧 Rust 版は `73cd303`。下記は現行版用の手順です。旧結果を再現する場合は `73cd303` のベンチマーク手順と旧バイナリを使用してください。Python も比較する場合のみ `pdfinfo`、`pdftotext`、`pdfimages`、`pdftoppm` と CMap データを用意します。

```sh
# pdf2llm のルート。B は書き込み可能な未使用の作業用ディレクトリを指定
B=$(mktemp -d)
git clone https://github.com/opendataloader-project/opendataloader-bench.git "$B"
git -C "$B" checkout 7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109
python3 -m venv "$B/venv"
"$B/venv/bin/pip" install apted==1.1.0 beautifulsoup4==4.15.0 lxml==6.2.1 rapidfuzz==4.0.1
npm ci
cargo build --release --locked --manifest-path rust/Cargo.toml
for mode in fast standard full python rust; do
  node bench/run.mjs "$B" "$mode" rust/target/release/pdf2llm || exit 1
  for suffix in '' '-raw'; do
    "$B/venv/bin/python" "$B/src/evaluator.py" --ground-truth-dir "$B/ground-truth/markdown" \
      --prediction-root "$B/prediction" --engine "pdf2llm-$mode$suffix" --log-level WARNING || exit 1
  done
done
python3 bench/time_cli.py "$B/pdfs" > "$B/times.jsonl"
python3 bench/report.py "$B" "$B/times.jsonl" > "$B/results.json"
```

`bench/run.mjs` は上流リポジトリ内の `prediction/pdf2llm-*` を作業領域として更新します。結果集計では既存の他エンジンは読みません。速度比較にはアダプターの `summary.json` ではなく `time_cli.py` の独立した計測を使ってください。
