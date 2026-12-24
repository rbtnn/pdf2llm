# pdf2llm — PDF を LLM が読める Markdown に変換する

画像を扱えない LLM / エージェントに PDF の中身を渡すためのツールです。
**本文・表・画像の中の文字**をすべてテキストに落とします。

- **ブラウザ版**（依存資産の事前配置後は静的ファイルのみ。GitHub Pages 対応）
- **Node CLI**（ブラウザ版と同じコアを共有）
- **Python CLI**（poppler + tesseract 版。npm 不要）

PDF はどこにも送信しません。処理はすべて手元（ブラウザ / ローカル）で完結します。LLM・GPU・外部推論サービスは不要です。AWS 専用ではなく一般文書の変換が基本です。

## オフラインで使う（ブラウザ / Node）

```bash
cd pdf2llm
npm ci                     # 配布準備時のみ。Node 24 推奨。postinstall で site/vendor/ を作成
npm run prepare-site       # postinstall を無効化した場合や資産の再生成時のみ
python3 -m http.server --bind 127.0.0.1 -d site 8000
```

`http://127.0.0.1:8000/` を開きます。ブラウザ版は **生成済みの site/ を丸ごと** 別端末にコピーできます。Node 版は同じ OS・CPU 用の `node_modules/` と `site/vendor/lang/` も必要です。ネット接続が必要なのは npm パッケージの取得時だけです。

## 図面の読み取り（ブラウザ / Node）

- `.drawio` / `.drawio.xml`（非圧縮 XML・圧縮済みシート）を直接変換。一般のフローチャートにも対応。AWS 固有の図形 ID だけを辞書でサービス名に展開します。単に本文に AWS サービス名があるだけでは AWS 構成図を生成しません。
- PDF の Subject または `.drawio` / `.xml` / `.mxfile` 添付に編集データがある場合は、**本文を置き換えず付録**に追加。PDF の表示と異なる情報や他シートが含まれ得ます。PDF のページ範囲を指定した場合は付録を生成しません。
- ノード、明示的な親子関係、矢印、線のラベルを表と Mermaid で出力。Mermaid は接続の概略で、所属は表を参照します。JSON は PDF なら `diagrams`、直接入力なら `pages[].diagram` に元の ID を保持します。図の ID や矢印は実リソース数・通信許可を保証しません。
- 通常のタグ付き PDF は `Figure` の代替テキストを原文として出力。画像 OCR 時は配置座標 `pages[].images[].boxes`（左上原点 pt）を記録します。
- **制約**: 編集用 XML のない画像・ベクター図のアイコン照合や矢印の自動復元は未対応。OCR は文字のみであり、サービスの位置・接続を推測しません。Python 版は従来の PDF 変換のみです。

---

## できること

| 入力 | 出力 |
| --- | --- |
| テキストレイヤー（デジタル PDF） | 文字の座標から行・段落を再構成して Markdown に |
| 表 | 行 × 列の格子に並べ直して GFM テーブル（`\| a \| b \|`）に |
| 画像だけのページ（スキャン PDF） | ページを画像化 → OCR（日本語 + 英語）して本文に |
| 本文中の図版・グラフ | 画像を切り出して OCR し、`> 引用` で「画像内テキスト」として添える |
| 暗号化 PDF | パスワードを指定して変換 |
| 出力 | Markdown（`.md`）＋ JSON（ページごとの表・画像情報。CLI は `--json`） |

ページは `## ページ N` で区切られます。OCR したページは `## ページ N (画像から OCR)` になります。

### 出力イメージ

```
## ページ 16

...

| 方法 | 説明 | 例 |
| --- | --- | --- |
| ホスト名ルーティング | 各サービスをホスト名として公開します。 | billing.api.example.com |
| パスルーティング | 各サービスをパスとして公開します。 | api.example.com/billing |

### 画像内テキスト (p.27, 890x108px)
> Circuit breaker
>         x    CLOSED
```

---

## 1. ブラウザ版（GitHub Pages / クライアントサイド JS）

資産配置後の `site/` が公開用の一式です。静的ホスティングに置くだけで動きます。

```
pdf2llm/site/
├── index.html      画面
├── app.js          UI（ドロップ → 変換 → コピー / .md / .json 保存）
├── style.css
└── lib/
    ├── core.js         レイアウト解析の本体（純粋関数）
    ├── convert.js      ページ走査・Markdown 組み立て（Node と共有）
    ├── pdftext.js      pdf.js から単語ボックス・画像を取り出す
    ├── raster.js       画像 → canvas 変換・ハッシュ
    └── env-browser.js  ブラウザ用アダプタ（pdf.js / tesseract.js を同一サイトから読む）
```

### 使い方

1. 上記のローカル HTTP サーバ等で開く（`file://` は不可）
2. PDF をドラッグ＆ドロップ（複数可）
3. 結果を確認して「コピー」/「.md を保存」/「JSON を保存」

オプション: OCR（自動 / 常に / 使わない）、OCR 言語（日+英 / 日 / 英）、ページ範囲、パスワード、
表の整形、画像 OCR の有無。

暗号化 PDF は「パスワードが必要です」と表示されるので、パスワード欄に入力して「再実行」します。

### GitHub Pages への公開

同梱のワークフロー `.github/workflows/pages-pdf2llm.yml` が `pdf2llm/site` をそのまま公開します。

1. リポジトリの **Settings → Pages → Source** で **GitHub Actions** を選ぶ
2. `main` に push（または Actions から手動実行）

公開 URL は `https://<user>.github.io/<repo>/` になり、`pdf2llm/site` の中身がルートに出ます。
サイト内は相対パスだけで書いているので、サブパス配信でもそのまま動きます。

### 読み込むライブラリ（ローカル配置・バージョン固定）

- [pdf.js](https://mozilla.github.io/pdf.js/) 6.5.438（`pdf.min.mjs` / `pdf.worker.min.mjs` / cmaps / wasm）
- [tesseract.js](https://tesseract.js.org/) 7.0.0（言語データは tessdata の jpn / eng を取得）

worker・WASM・言語データも `site/vendor/` から取得します。Node で追加言語を使う場合は、使用言語すべての `<言語>.traineddata.gz` を置いたディレクトリを `PDF2LLM_TESSDATA` に指定します。

---

## 2. Node CLI

ブラウザ版と同じ `site/lib/*` のコアを使います。

```bash
cd pdf2llm
npm install

# 自作の構成図サンプルを標準出力に表示
node node/cli.mjs -o - tests/architecture.drawio

# 単一ファイル（同じ場所に .md が出る）
node node/cli.mjs document.pdf

# 出力先を指定 / ディレクトリ一括
node node/cli.mjs -o text/ pdfs/
node node/cli.mjs -o text/ *.pdf

# パスワード付き PDF
node node/cli.mjs --password-file password.txt document.pdf

# ページ範囲・JSON も出力・進捗表示
node node/cli.mjs --pages 3-5 --json -v big.pdf

# テキストレイヤーがあっても強制的に OCR
node node/cli.mjs --ocr always scan.pdf

# 標準出力へ
node node/cli.mjs -o - doc.pdf | less
```

主なオプション:

| オプション | 説明 |
| --- | --- |
| `-o, --out <dir>` | 出力ディレクトリ（`-` で標準出力） |
| `--json`, `--json-dir <dir>` | JSON も出力 |
| `--password`, `--password-file` | PDF のパスワード |
| `--pages 1-5,9` | ページ範囲 |
| `--ocr auto\|always\|never` | OCR の使い方（既定 `auto`） |
| `--lang eng+jpn` / `--dpi 300` / `--psm 3` / `--min-conf 40` | OCR 設定 |
| `--no-tables` / `--no-images` | 表の再構成 / 画像 OCR を無効化 |
| `--ocr-all-images` | ページ全体を覆う画像も OCR |
| `--max-ocr-images 40` | 画像 OCR の上限 |

依存パッケージ:

- `pdfjs-dist`（テキスト抽出・ページ描画）
- `tesseract.js`（OCR）
- `@napi-rs/canvas`（ページ描画用。未インストールなら OCR をスキップ）

---

## 3. Python CLI（poppler + tesseract 版・npm 不要）

サーバや素の Alpine など、Node のパッケージを入れられない環境向けです。

```bash
apk add --no-cache poppler-utils poppler-data tesseract-ocr tesseract-ocr-data-jpn

python3 pdf2llm.py document.pdf                  # -> document.md
python3 pdf2llm.py -o text/ --pages 1-20 scans/  # ディレクトリでも可
python3 pdf2llm.py --password-file pw.txt a.pdf
python3 pdf2llm.py --json -o text/ doc.pdf       # .md と .json
python3 pdf2llm.py --no-images --ocr never doc.pdf
```

Node 版と同じ考え方（座標ベースの行・段落・表の再構成、画像 OCR、重複画像の 1 回処理）を
Python で実装したものです。出力はほぼ同じ形式です。

---

## 仕組み

### 1. テキストレイヤー → 単語ボックス

- ブラウザ / Node: pdf.js の `getTextContent()` の各アイテムを、文字数で座標を按分して単語に分割
- Python: `pdftotext -bbox` の単語ボックスを利用
- どちらも **ページ左上が原点・単位は pt** の `{x0, y0, x1, y1, text}` に揃える

### 2. 行・段落の再構成（`site/lib/core.js`）

- ベースラインが近い単語をまとめて「行」に
- 縦の空きが大きいところで「ブロック」に分割
- 座標の空き（gap）から空白の有無を推定して文字を連結する
  - 日本語は詰める（PDF の寄せ由来の空きを空白にしない）
  - 英語などは空きで空白を入れる
  - 意図的に大きく空いていれば空白を複数入れて列構造を保つ
  - `= + − ・` などの記号が境界なら、元の空白を残す
  - 1 文字ずつ置かれた CJK（表の縦書きラベル・見出し）は詰める

### 3. 表の再構成

1. ブロック内で「1 語も被っていない縦の帯」を求め、それを列の境界にする
2. 行 × 列の格子に単語を割り当てる
3. **検証**してダメなら表にせずテキストにフォールバックする
   - 列ごとにセルの左端（または右端）が揃っていること
   - 2 行以上が 2 セル以上を持っていること
   - 記号だけの列（`•` など）は表ではなく箇条書きとみなす

この「無理に表にしない」判定のおかげで、帳票の破線や箇条書きを誤って表にしません。

### 4. OCR

- テキストレイヤーが無いページ（または `--ocr always`）は `pdftoppm` / pdf.js で描画して tesseract
- OCR 結果は座標つき（TSV）で受け取り、同じ手順で行・段落・表を再構成
- OCR が数字を全角・丸付き数字（`①②⑤`）に誤認識した場合は正規化する
- 罫線を `|` `_` と誤認識しただけの語は捨てる
- 図版などの小画像は 2〜3 倍に拡大してから OCR（精度が上がる）
- 本文中の画像は `page.objs` から取り出し、内容ハッシュで重複を判定して 1 回だけ処理

---

## 検証

```bash
cd pdf2llm

# フィクスチャ作成（スキャン PDF 相当を生成）
node tests/make-fixtures.mjs

# draw.io / PDF 統合テスト + Node CLI 回帰テスト
npm test

# ブラウザ版の E2E（playwright-core + Chromium。必要なら CHROMIUM_PATH を指定）
node tests/browser-check.mjs
```

確認している内容:

- テキスト抽出（チェック仕様書の箇条書き・記号付きの式）
- 表の再構成（列名・単価・数量）
- OCR ページ（スキャン PDF 相当）
- 本文中の図版の OCR
- 箇条書きを表にしないこと
- 暗号化 PDF（誤パスワード → 再入力で成功）
- JSON 出力

---

## 既知の限界

- **OCR の精度は元の解像度とフォント次第**です。小さな文字（帳票の 8pt など）や図の中の文字は誤認識します
  （例: `0.25` → `0.②⑤` のような誤り。数字は正規化しますが完全ではありません）
- スキャンした帳票の表は、列の対応が崩れて **表にならずレイアウト文字にフォールバック** することがあります。
  その場合は「桁を空白で合わせたテキスト」として出力されます（誤った対応付けをするよりは安全なため）
- 数式・縦書き・複雑な段組み・回り込みは完全には再現しません
- 表の検出は座標のヒューリスティックです。列がずれた特殊なレイアウトは取りこぼすことがあります
- ページの回転（Rotate 90 など）は座標変換で概ね追随しますが、完全ではありません

---

## ディレクトリ構成

```
pdf2llm/
├── README.md
├── package.json            Node CLI / テスト用
├── pdf2llm.py              Python CLI（poppler 版）
├── site/                   ブラウザ版（GitHub Pages にそのまま公開）
│   ├── index.html
│   ├── app.js
│   ├── style.css
│   └── lib/{core,convert,pdftext,raster,env-browser}.js
├── node/
│   ├── cli.mjs             Node CLI
│   └── env-node.js         Node 用アダプタ
└── tests/
    ├── make-fixtures.mjs   スキャン PDF 相当のフィクスチャ生成
    ├── run.mjs             Node CLI の回帰テスト
    ├── browser-check.mjs   ブラウザ版の E2E
    └── fixtures/           生成済みフィクスチャ
```

## ライセンス・依存

- pdf.js (Apache-2.0)、tesseract.js (Apache-2.0)、@napi-rs/canvas (MIT)
- poppler（GPL、Python CLI が利用）、tesseract（Apache-2.0）
- 言語データ: `jpn.traineddata` / `eng.traineddata`（tessdata）
