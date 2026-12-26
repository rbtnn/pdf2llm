# Alternate AWS icon descriptors

`variants.json` contains numerical reference features, not the source images. The converter does not download artwork, run a script or contact a remote model. It uses a nearest-prototype classifier with an absolute threshold and a margin over the best *different* service. Unknowns are intentional. The original service index is checked first. `shape: variant:aws3`, `variant:aws4` and `variant:logos` identify an alternate match in JSON.

## Public inputs

| ID | Selected templates | Snapshot SHA-256 |
|---|---:|---|
| [aws3](https://app.diagrams.net/stencils/aws3.xml) | 38 | `e96c79d67bbb087a64aa94559f965c8af2707172e80e6ee36806a99456b75ede` |
| [aws4](https://app.diagrams.net/stencils/aws4.xml) | 60 | `3a0ce4f9ea2d8d46129b098ebf560dc216438d7a9967de0f6ba2f5e9ba588078` |
| [logos](https://raw.githubusercontent.com/iconify/icon-sets/master/json/logos.json) | 40 | `7cecfa515e3e938310da123db570a2fce569db22e33ba8d8e074643210e809ca` |

These are third-party collections, not necessarily independent designs. Some are redrawings or variants of AWS marks. AWS and service logos belong to their respective owners. No endorsement is implied. No private PDF, drawing or OCR text was used to create the descriptors.

Each row has `[library, source_key, canonical_label, mode, base64_signed_bytes]`. The `mode` is `current` for the original-coloured or white-background profile and `dark` for a dark-on-white profile. Render selected public shapes onto a 160px canvas. Composite the older artwork over white and the AWS4 path masks in white with 10% padding on a coloured tile. Trim the foreground, average its contrast into a 16×16 grid, subtract the mean, L2-normalize, and quantize to signed bytes. The profile comparison is not a probability. Recognition depends on segmentation; small, touching, recoloured, or borderless icons can be missed. The CLI also tries a whole-image match for compact standalone artwork.

## Attribution and terms

- draw.io / diagrams.net: JGraph Holdings Ltd and contributors. See [upstream license and restrictions](https://github.com/jgraph/drawio/blob/cdf72adce764bcc945fab900b1213df3013418ec/README.md#license). The following restriction applies to reuse of the corresponding libraries and derivatives:

> The icon sets and stencil libraries included in this software, and any derivatives thereof (including conversions to other formats, traced reproductions, substantially similar visual representations, or AI-generated images created using these icons as reference or training input), may not be used as software assets in, distributed for use with, or incorporated into Atlassian products or products distributed through the Atlassian marketplace or plugin ecosystem, without explicit written permission.

- [SVG Logos by Gil Barbara and contributors](https://github.com/gilbarbara/logos), via [Iconify](https://github.com/iconify/icon-sets), [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Trademark rights are separate.
