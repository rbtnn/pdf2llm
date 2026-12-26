# Third-party assets

The browser runs from `docs/site/` without a remote CDN. `scripts/prepare-site.mjs` uses the versions pinned in `package-lock.json`.

- [PDF.js](https://github.com/mozilla/pdf.js) — Apache-2.0. See [license](docs/site/vendor/pdfjs-dist/LICENSE) and the individual notices accompanying the bundled [fonts](docs/site/vendor/pdfjs-dist/standard_fonts/), [CMaps](docs/site/vendor/pdfjs-dist/cmaps/) and [WASM codecs](docs/site/vendor/pdfjs-dist/wasm/).
- [Tesseract.js](https://github.com/naptha/tesseract.js) and [Tesseract.js Core](https://github.com/naptha/tesseract.js-core) — Apache-2.0. See [license](docs/site/vendor/tesseract.js/LICENSE.md), [core license](docs/site/vendor/tesseract.js-core/LICENSE) and the bundle notices in [dist](docs/site/vendor/tesseract.js/dist/).
- [Tesseract language data](https://github.com/tesseract-ocr/tessdata_best) — [Apache-2.0](docs/site/vendor/tesseract.js-core/LICENSE), English and Japanese `4.0.0_best_int` data distributed by [naptha/tessdata](https://github.com/naptha/tessdata) via `@tesseract.js-data/eng` and `@tesseract.js-data/jpn`.
- Node-only dependencies include [@napi-rs/canvas](https://github.com/Brooooooklyn/canvas) and [@xmldom/xmldom](https://github.com/xmldom/xmldom). Poppler and Tesseract are separate executables for the optional Python CLI.
- The numeric recognition index in `docs/site/lib/icon-index.js` was computed from the 2026-07-31 [AWS Architecture Icons](https://aws.amazon.com/architecture/icons/) service PNGs. No original AWS image files or whitepapers are included. AWS names and marks belong to Amazon.com, Inc. or its affiliates. This is an independent tool, not an AWS product.

To regenerate the descriptor index, download the indicated icon package from AWS, extract it outside the repository and run `node scripts/build-icon-index.mjs /path/to/Architecture-Service-Icons_07312026`. Archive SHA-256: `d2d166c453526471749d520e0db022c459abef759d2946cf2dd1d1c992dc6526`. Other icon editions can change the results; check the script's edition comment when updating it.
