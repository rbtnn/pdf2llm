# pdf2llm

PDF・PNG・JPEG・draw.io の内容を、画像を扱えない AI にも渡せる **Markdown** と **JSON** に変換します。一般文書、表、スキャン、技術資料が対象です。図面では、AWS のサービスアイコンの照合と、図形や矢印に基づく接続候補の抽出も行います。

**[Windows x64 版をダウンロード](https://github.com/rbtnn/pdf2llm/releases/latest)** · **[ブラウザで使う](https://rbtnn.github.io/pdf2llm/)** · [動作検証と制約](docs/verification.md) · [依存資産](THIRD_PARTY.md)

- ファイルはブラウザ内またはローカル CLI で処理します。LLM、外部推論 API、GPU は不要です。
- 日本語・英語 OCR は Rust 版では PP-OCR と RTen、ブラウザ・Node・Python 版では Tesseract を使用します。生成 AI に説明文や設定値を作らせる機能はありません。
- 出力はテキストだけで読めます。図の表現にはノード一覧、接続一覧、Mermaid を併用します。**Terraform や AWS 設定は生成しません。**

## Windows x64 / Rust CLI

[Releases](https://github.com/rbtnn/pdf2llm/releases) の `pdf2llm.exe` を1つダウンロードしてください。PDF 解析から日本語・英語 OCR、AWS アイコン照合まで内蔵しており、実行時に追加ファイル、Poppler、Tesseract、Python、Node.js は不要です。EXE は未署名です。

```powershell
.\pdf2llm.exe document.pdf
.\pdf2llm.exe --json --with-drawio diagram.drawio -o output diagram.pdf
.\pdf2llm.exe --json -o output diagram.png topology.drawio
.\pdf2llm.exe --jobs 4 --ocr never --no-images --no-diagrams -o output documents
.\pdf2llm.exe --help
```

出力先に同名ファイルがあると上書きされます。指定がない場合、入力と同じ場所に Markdown を保存します。図形や OCR の結果は原図と照合してください。

[CLI の仕様・Rust ビルド手順](rust/README.md) · [200文書の測定](bench/README.md) · [Rust 版のライセンス表示](rust/THIRD_PARTY_NOTICES.txt)

## ブラウザ版

1. [変換画面](https://rbtnn.github.io/pdf2llm/) を開き、PDF、画像（`.png` / `.jpg` / `.jpeg`）または図面をドロップします。複数ファイルは順番に処理します。
2. 「解析結果を図で確認」で文書の読み順や、原図と推定した接続を見比べます。図面ごとに番号が振られ、Markdown と対応します。
3. Markdown をコピーするか、`.md` / `.json` を保存します。画面の長文プレビューが省略されても、ダウンロードには全体が入ります。

パスワード付き PDF はパスワードを入力して実行します。プレビューで再度求められた場合は上部のパスワード欄を使ってください。英語の資料は OCR 言語を「英語」にすると処理が軽くなります。

### 外部ネットワークなしで使う

公開ページを閲覧する場合、アプリや OCR データの読み込みには GitHub Pages への通信が必要です。完全に切り離すなら、あらかじめ [ソース ZIP](https://github.com/rbtnn/pdf2llm/archive/refs/heads/main.zip) を取得し、**展開した `docs/site/` 一式**を端末にコピーしてください。`docs/site/vendor/` も必要です。ブラウザ版では npm のインストールも CDN も不要です。

リポジトリのルートで以下を実行し、`http://127.0.0.1:8000/` を開きます。

```sh
python3 -m http.server 8000 --bind 127.0.0.1 -d docs/site
```

最新の Chromium 系ブラウザを推奨します。ES Modules と Worker を使うため `file://` で直接開く方法はサポートしません。ローカル配信中も PDF はサーバーにアップロードされません。

## Node CLI

Node.js 24 推奨。最初に `npm ci` で依存を取得します。切り離した環境には同じ OS / CPU 用の `node_modules/` とこのリポジトリ一式を用意してください。

```sh
npm ci
node node/cli.mjs document.pdf                       # document.md
node node/cli.mjs --json diagram.png photo.jpg       # 画像を直接 OCR・図面解析
node node/cli.mjs --json -o output/ reports/         # ディレクトリ一括
node node/cli.mjs --pages 2-5,9 --lang eng input.pdf
node node/cli.mjs --password-file password.txt protected.pdf
node node/cli.mjs -o - tests/two-zones.drawio        # サンプルを標準出力へ
node node/cli.mjs --json --remove-margins manual.pdf
node node/cli.mjs --no-diagrams --ocr never text.pdf
```

同じ実行の中で出力先が重複した場合は後続をエラーにします。**以前の実行で作成した同名のファイルは上書き**します。必要に応じて `-o` で空のディレクトリを指定してください。標準出力 `-o -` は Markdown のみです。CLI では元ファイルの絶対パスを含むので、外部に渡す前に確認してください。

| オプション | 動作 |
| --- | --- |
| `--json` / `--json-dir <dir>` | Markdown に加え JSON を出力 / JSON の保存先 |
| `--pages 1-3,7` | PDF のページまたは draw.io のシートを選択（1 始まり） |
| `--ocr auto` | テキストのないページを OCR。本文中の画像は別に処理 |
| `--ocr always` | ページ全体を OCR。照合用に元の文字も残す |
| `--ocr never` | ページ・画像両方の OCR を無効化 |
| `--no-images` | 本文中の画像の OCR を停止。スキャンのページ OCR とは独立 |
| `--ocr-all-images` | 本文と重なる大画像も OCR |
| `--max-ocr-images 40` | 文書内の画像 OCR 試行上限。省略数を Markdown に記載 |
| `--lang eng+jpn` | 言語。追加言語は `PDF2LLM_TESSDATA` に必要な全言語の `.traineddata.gz` を配置 |
| `--dpi 300` / `--psm 3` / `--min-conf 40` | ページの描画解像度 / 分割モード / 語の信頼度しきい値 |
| `--no-tables` | 表の構造復元を停止 |
| `--no-diagrams` | PDF の推定図と埋め込み編集データ付録を停止。図の代替テキストは残す |
| `--remove-margins` | 3 ページ以上かつ選択ページの 70% 以上に共通する独立した端のブロックを Markdown から省略。原文は JSON に保持 |
| `-v` / `--help` | 進捗 / ヘルプ |

## 読み取りのしくみ

### 一般文書・表

PDF.js の文字を左上原点の座標に変換し、行や段落を再構成します。本文サイズとの差を使った見出し候補、等幅フォントのコードブロック、連続した空白帯による二段・三段組みの分割に対応します。表は罫線の交点を優先し、罫線がない場合は文字の整列を調べます。単純な表は GFM、結合を検出した表は HTML で出力します。認識した範囲を原本と照合してください。

### 図と AWS アーキテクチャ

| 情報源 | 出力 | 注意 |
| --- | --- | --- |
| `.drawio` / `.drawio.xml` | シート、明示的な親子関係、線の両端・矢印・ラベル・線種 | 図面上のグループは AWS の実際の所属とは限りません |
| `.png` / `.jpg` / `.jpeg` | 画像1枚を1ページとして OCR・表・図形解析 | JSON の座標は px。画像の OCR は `--ocr never` で停止。`--no-images` は PDF 内の画像向け |
| `.drawio.png` / `.drawio.svg` | 編集用 XML を優先。通常の `.png` でも XML を検出 | 編集データのない PNG は画像として処理。PNG の見た目だけを OCR する場合は `--no-diagrams` |
| PDF の件名や添付の draw.io XML | 文書の付録として出力 | 表示と異なる情報や他シートが含まれることがあります。ページ指定時は付録を省略 |
| タグ付き PDF の `Figure` | 代替テキストを原文として保持 | リンクの説明とは区別 |
| PDF のベクター図 | 矩形、線分、矢印、ラベルから構造を推定 | 座標、線の重なり、グループに依存 |
| 画像・スキャン | OCR、色付きサービスアイコン、枠、主に縦横の接続線を解析 | 画像 OCR を有効にしてください。実際の接続があっても抜けることがあります |

AWS と無関係な図ではサービス名を文章から補いません。アイコン辞書には AWS 公式サービスアイコンの特徴量に加え、公開されている draw.io の AWS3・AWS4 ステンシルと SVG Logos の図柄を数値化した特徴量を使います。公式辞書で一致しない場合に限り補助的に照合し、`variant:aws3` などの出典種別を JSON に記録します。同じアイコンが複数回配置されていても別の図形として扱います。類似度は認識確率ではありません。図の個数を本番のインスタンス数と見なしたり、矢印からポート番号・IAM 権限・通信許可を補ったりしません。

図の例（[サンプル](tests/architecture.drawio)）:

```mermaid
flowchart TD
  subgraph N1["N1 VPC 10.0.0.0/16"]
    N2["N2 Amazon EC2 Web Server"]
    N3["N3 Amazon RDS PostgreSQL"]
  end
  N2 -.->|"TCP:5432"| N3
```

**AI に渡す前に**、添付情報・OCR の数値・矢印・表のセル対応を確認してください。推定図は候補であり、原本より優先できる根拠ではありません。凡例の意味や写真の内容は生成しません。

### JSON の主な項目

- `pages[].blocks`: 本文・見出し・コード・段組みなど。`bbox` は左上原点の `[left, top, right, bottom]`（pt）。
- `pages[].tables`: `rows`, `markdown`, `bbox`。罫線による表には `cells` と `rowspan`, `colspan` も含みます。
- `pages[].images`: 画像のピクセル寸法、配置 `boxes`、OCR、近くにある図番号付きキャプション、重複・省略理由。
- `pages[].figureAlt`, `pages[].ocr`, `pages[].warnings`: 図の説明原文、OCR 品質情報、処理上の注意。
- `pages[].graphs`: 推定したノードと接続。`kind` は `vector` または `raster`。座標系は各 `viewport` に対応し、画像内は px。`imageIndex` はページ内の `images` の添字。
- `pages[].diagram`: 直接入力した draw.io のシート。`diagrams`: PDF から取得した編集用の付録。Markdown の N1 等は図ごとの表示用 ID です。JSON は元 ID を保持します。

## Python CLI（軽量版）

Poppler と Tesseract を使う独立した変換版です。PNG / JPEG 単体は Tesseract のみで直接 OCR できます。本文、空白に基づく表、画像 OCR に対応します。**図面解析・AWS 照合には Rust、ブラウザまたは Node を使用してください。** JSON の形式も異なります。

```sh
# Alpine の例
apk add --no-cache poppler-utils poppler-data tesseract-ocr tesseract-ocr-data-jpn tesseract-ocr-data-eng
python3 pdf2llm.py --json -o output/ document.pdf photo.jpeg
python3 pdf2llm.py --ocr never --pages 1-3 document.pdf
```

## 開発・公開

```sh
npm ci
npm test                          # 自作 PDF を生成し、単体・統合・Node CLI テストを実行
CHROMIUM_PATH=/usr/bin/chromium npm run test:browser
npm run prepare-site              # npm ci 時にも実行。静的資産と docs の HTML を再生成
```

GitHub Pages は `main` の `/docs` から配信します。画面の変更は `docs/site/index.html` に行い、`npm run prepare-site` で `docs/index.html` に反映します。公開するファイルに文書・`.env`・一時ファイルを含めないでください。依存更新時は `docs/site/vendor/` とライセンスも更新・確認してください。
