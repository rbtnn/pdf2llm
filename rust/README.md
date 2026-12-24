# pdf2llm-rs — ネイティブ CLI 試作版

テキストレイヤーのある PDF をローカルで Markdown にします。PDF のデコードは **Poppler の `pdftohtml`** を文書ごとに起動。Rust は XML から文字と書式を取得し、行・見出し・段組み・空白で区切られた表・等幅ブロックを復元します。ネットワークや LLM は使いません。

既存のブラウザ・Node・Python 版を置き換えません。画像・スキャン・draw.io・AWS 構成図・結合セルの罫線解析・JSON・パスワード指定には既存の対応版を使用してください。テキストのないページでは標準エラーに警告します。段組みや複数行セルは誤認することがあります。PDF 内の HTML 風文字列を実行する機能はありませんが、変換結果は原本と同じく信頼できない入力として扱ってください。

## ビルド

Rust / Cargo と `pdftohtml`（Debian 系なら `poppler-utils`、Alpine なら `poppler-utils poppler-data`）を用意します。Poppler は同梱しません。日本語の PDF では CMap データも必要になる場合があります。

```sh
# リポジトリのルートで実行
cargo build --release --locked --manifest-path rust/Cargo.toml
rust/target/release/pdf2llm-rs --help
rust/target/release/pdf2llm-rs -o - report.pdf
rust/target/release/pdf2llm-rs --body -o output/ report.pdf
rust/target/release/pdf2llm-rs --jobs 4 -o output/ documents/
```

- 初回ビルドは依存パッケージの取得が必要です。準備後は `cargo build --offline --release --locked` で再ビルドできます（`rust/` 内）。実行時にはバイナリと Poppler が必要です。
- 既定では PDF と同じ場所に `.md` を**上書き**します。`-o` に新しい出力ディレクトリを指定することを推奨します。1回の実行で同じ出力パスになる場合は変換前にエラーにします。
- ディレクトリ直下の PDF が対象です。既定の並列数は 1。`--jobs` は独立した文書間だけを並列化します。メモリ消費と Poppler のプロセス数も増えます。
- `--body` は文書名、ページ見出しと空ページのプレースホルダーを省きます。`-o -` は1文書のみ指定可能です。

## テスト

```sh
# 単体テストだけなら Node は不要
cargo test --release --locked --manifest-path rust/Cargo.toml --bin pdf2llm-rs
# 統合テストでは既存の自作 PDF を利用
npm ci
node tests/make-fixtures.mjs
cargo test --release --locked --manifest-path rust/Cargo.toml
```

[速度・品質の測定方法](../bench/README.md)
