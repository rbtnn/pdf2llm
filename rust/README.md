# pdf2llm — Windows x64 / Rust CLI

**[Windows x64 版をダウンロード](https://github.com/rbtnn/pdf2llm/releases/latest)** · [利用条件・依存資産](THIRD_PARTY_NOTICES.txt)

配布物のうち実行に必要なのは `pdf2llm.exe` だけです。PDF 読み取り、画像処理、図面の解析、OCR 推論を Rust で行います。Poppler / `pdftohtml`、Python、Node.js、.NET、Tesseract、ONNX Runtime、GPU、外部 DLL の追加配布、初回のモデルダウンロードは不要です。Windows 標準のシステム DLL は使います。コード署名なしのため、実行時に Windows の警告が出ることがあります。

## 使い方（PowerShell）

```powershell
.\pdf2llm.exe --help
.\pdf2llm.exe report.pdf
.\pdf2llm.exe --json --with-drawio diagram.drawio -o output diagram.pdf
.\pdf2llm.exe --json -o output architecture.png network.drawio
.\pdf2llm.exe --pages 2-4,8 --password-file password.txt -o output protected.pdf
.\pdf2llm.exe --jobs 4 --ocr never --no-images --no-diagrams -o output documents
.\pdf2llm.exe --body -o - article.pdf
.\pdf2llm.exe --licenses
```

- `.pdf`、`.png`、`.jpg`、`.jpeg`、`.drawio`、`.drawio.xml`、編集データ入り `.drawio.svg` に対応。`.drawio.png` も通常の PNG も、編集用 XML があれば画像より優先します。
- ファイルを複数指定するか、ディレクトリ直下を一括処理できます。既定では入力と同じ場所に `.md` を**上書き**します。`-o` に新しい出力ディレクトリを推奨します。同じ実行内で出力名が重複した場合は処理前にエラーにします。
- `-o -` は1ファイルの Markdown のみ。`--json` はファイル出力時に JSON を併記。`--body` は本文だけの出力で見出しや図の補足を省くため、構成図の解析には通常の出力を使用してください。
- `--jobs 1` が既定。独立したファイル間の並列化で、単一 PDF のページ間ではありません。特に画像を多く含む場合はメモリ使用量に注意してください。
- `--pages` は1始まり。PDF でページを限定した場合、別ページの編集データ混入を避けるため添付図面を取り込みません。
- `--ocr auto` が既定。画像を読み取り、文字情報がないページでは必要に応じページを描画します。`--ocr never` は文字認識を無効化。`--ocr always` はページ全体を OCR し、ネイティブの本文があっても照合用に残します。
- `--no-images` は本文中の画像解析を止めます。スキャンページの OCR や単体画像の入力は別です。`--max-ocr-images 40` は PDF 内の画像 OCR の上限で、ページ OCR は含みません。
- `--no-diagrams` は PDF・画像の推定図や埋め込み図の出力を止めます。`--no-tables` は PDF の表認識を無効化。`--remove-margins` は PDF エンジンの反復ヘッダー・フッター除去を有効化します。
- `--password-file` は UTF-8 のテキストファイルです。パスワードは JSON に格納しません。暗号化方式によっては開けません。

## 印刷された図面 PDF と編集ファイルを照合する

`--with-drawio diagram.drawio` は **明示的に指定した** 編集ファイルを PDF の末尾に別セクションとして追加します。1つの PDF に対して使い、`--pages`、`--body`、`--no-diagrams` とは併用できません。JSON では `pages`（PDF のみ）と `companion.diagrams`（別ファイル）を区別します。隣にある同名ファイルを自動で読み込むことはありません。両者が同じ版とは限らず、編集ファイルの内容が PDF にも書かれていたと仮定しません。

- PDF のページが横長の連続した帯画像で構成されている場合、既定の自動 OCR では配置領域を再描画してから認識します。高解像度の画像は重なりを持つ領域に分けて小さな文字を検出します。通常の画像より時間とメモリを使うため、大判図面ではまず `--jobs 1` で試してください。
- draw.io の `parent` は編集ファイルの明示的な親、`inferred_parent` は同じレイヤー上で図形を囲む AWS グループ枠から推定した親です。明示された親を上書きしません。重なっていてどちらの枠か判断できない場合は未確定です。推定による所属は Markdown の表にも記載します。
- 端点 ID のない水平線がグループ内に複数あり、右に接するテキストを一意に特定できた場合、`legend_label` に凡例候補を記録します。図の接続関係には加えません。線の色と実線・破線は別に保持します。

## 線・枠・所属の読み取り（v0.2.3）

- PDF の描画命令と画像中の濃淡差を使って、横線・縦線・四辺のそろった枠を探します。線の間隔が規則的な場合は破線候補として扱います。枠の辺は接続線から分離し、交差だけでは分岐を作りません。色と線種は、元の指定または検出根拠がある場合に表示します。
- Markdown の「枠の情報」は枠内にあるノードの ID を列挙します。枠の中にあることは論理的な所属や通信許可の根拠ではありません。重なる枠で親を一意に選べないときは未確定とします。枠だけを含む図でも、名前付きの親枠と複数の子枠を確認できた場合は出力します。
- `--json` では PDF の `pages[].rules` と、個別の画像の `images[].rules` に線の候補を記録します。`from` / `to` は端点、`stroke` は色・太さ・破線判定、`frame_side` は検出した枠の辺かどうかです。PDF は pt、画像は元の px です。`rules` は文字や表の罫線を含み得る幾何情報であり、ノード間の接続は `graphs[].edges` だけです。大量の候補がある場合は長い線を優先します。
- `graphs[].nodes[].outline` は枠線の情報です。draw.io の ID 指定の線では `edges[].points` は編集データに明示された中継点のみです。自動配線の経路を推測したり、未指定の色を特定の用途と決めつけたりしません。

## 読み取り結果の確認（v0.2.2）

- 小さな文字のうち認識スコアが低い領域だけ、余白とコントラストを変えて再認識します。短すぎる断片や、元の認識に一定の確信がある数値を書き換える候補を棄却します。信頼度は正解率ではありません。
- 複数のサービスアイコンを検出した図では、画像だけでは弱い候補に限り、図形の近くにある OCR のサービス名などでも照合します。Markdown の「OCR併用候補」と JSON の `shape: "icon + OCR"` で区別します。画像だけで認識した場合と同じ確かさを示すものではありません。
- 線の多い画像でも、長い線や折れ曲がった経路を残して接続の候補を探します。交差だけでは接続点にしません。出力の接続本数は原図の全経路を示すものではありません。
- 接続一覧に端点の名前と親 ID を併記します。draw.io では明示色・線種・矢印方向で凡例を一意に絞れるときのみ `legend_hint` を補足します。原文のラベルと推定は別項目です。

## 抽出の根拠と限界

PDFOxide で文書構造・文字・描画命令・画像を取得します。本文の表が崩れる場合は、位置情報から再構成した複数列の表を補助的に使います。元の図面の接続関係が残る draw.io は XML の ID と矢印を優先します。PDF の件名や添付に編集データがあれば、表示ページの内容と異なる可能性を明記して付録にします。

AWS のアイコンは、公式アイコンの 301 種・903 個の数値特徴量に加え、公開されている draw.io の AWS3・AWS4 ステンシルと SVG Logos の図柄 62 種を数値化した 178 個の特徴量と照合します。公式辞書で一致しない場合に補助的に使い、JSON の `shape` に `variant:aws3` などと出典を記録します。画像や PDF 上の接続・包含は**推定**です。ラベルの近接、低解像度、交差、回転、破線、アイコンの世代で誤りや抜けがあります。接続が曖昧な分岐は共有線として表示する場合があります。AWS の設定や IAM 権限を推論する機能ではありません。

JSON の `pages[].markdown` は本文、`spans` は文字領域、`tables` は表とセル、`graphs` は図面、`images[]` は画像内の OCR・図面、`figure_alt` は PDF の図の代替テキスト、文書の `diagrams` は添付の編集用データです。`warnings` も確認してください。ページ内の単位は `unit` 参照。画像内はピクセル、draw.io はグループ相対座標。JS 版と JSON の形式は同一ではありません。

OCR は日本語と英語を含む PP-OCR の学習済み重みを RTen で CPU 推論します。LLM は使いません。小さな文字、縦書き、コード、数値、固有名詞、複雑な表は原本との照合が必要です。大きな画像は処理量を制限します（線の推定は 12 MP を超えると縮小、単体の画像入力は 40 MP 以下）。

## ビルド

Rust stable と Cargo を使用します。`rust/` 内だけでビルド・テストできます。ソースからの初回ビルドでは crates.io の依存取得が必要です。モデルは同梱済みです。

```sh
cd rust
cargo build --release --locked
cargo test --release --locked
# 依存取得後はネットワークなしでもビルド可能
cargo build --release --offline --locked
```

Windows x64 MSVC 版（ビルド時のみ MSVC リンカー等が必要）:

```powershell
cd rust
$env:RUSTFLAGS='-C target-feature=+crt-static'
cargo build --release --locked --target x86_64-pc-windows-msvc
.\tests\windows-smoke.ps1 -Exe .\target\x86_64-pc-windows-msvc\release\pdf2llm.exe -Data .\tests\data
```

`v` で始まるバージョンタグの push で Windows 上でテストし、通過した EXE・SHA-256・ライセンス表示を GitHub Releases に公開します。テストデータは本プロジェクトで生成したサンプルです。

[ベンチマーク](../bench/README.md) · [モデルの入手元とハッシュ](models/README.md)
