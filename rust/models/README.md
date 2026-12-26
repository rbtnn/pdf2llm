# Bundled OCR weights and matching data

Runtime: Rust RTen, CPU only. All data are embedded at compile time. No build script or runtime process fetches models. The following PaddleOCR weights and dictionary are unchanged from the listed Apache-2.0 distributions. See [notices](../THIRD_PARTY_NOTICES.txt).

| File | Source | SHA-256 |
| --- | --- | --- |
| `det.onnx` | [PP-OCR v3 detection, monkt](https://huggingface.co/monkt/paddleocr-onnx/blob/7b02d0a30a07ba2b92ad1ff5a8941ae2c633de65/detection/v3/det.onnx) | `ee40e80071ba3a320d4efda75f3e22047a7d049e9bf7bcaaf9daea23fc21b935` |
| `rec.onnx` | [PP-OCRv5 mobile recognition, RapidOCR v3.10.0](https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5/rec/ch_PP-OCRv5_rec_mobile.onnx) | `5825fc7ebf84ae7a412be049820b4d86d77620f204a041697b0494669b1742c5` |
| `dict.txt` | [PP-OCRv5 multilingual character table, monkt](https://huggingface.co/monkt/paddleocr-onnx/blob/7b02d0a30a07ba2b92ad1ff5a8941ae2c633de65/languages/chinese/dict.txt) | `d1979e9f794c464c0d2e0b70a7fe14dd978e9dc644c0e71f14158cdf8342af1b` |

`service-icons.json` is the JSON representation of the numeric descriptor rows in `docs/site/lib/icon-index.js`. The Rust implementation includes no JS engine or original AWS artwork. See [asset provenance](../../THIRD_PARTY.md).
