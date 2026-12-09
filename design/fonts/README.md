# Fonts

The interface's fonts (DESIGN.md §2.4, ADR-0064), from [google/fonts](https://github.com/google/fonts) at commit `1179807583d55291a13604e30b6affd988d08bb4`, cut down by `make-fonts.py` (fontTools 4.60) to the characters Figtree, their predecessor, covered. Both are under the SIL Open Font License 1.1 without a Reserved Font Name, so the cut-down files keep their names. The desktop client embeds the TTFs (`crates/mellow-desktop/src/theme/fonts.rs`); the web client (`web/src/app.css`, embedded in the server binary with it) loads their WOFF2 copies (`*.woff2`), about 14 % lighter on the wire than the TTFs with brotli.

The WOFF2 files are lossless conversions written by `make-web-fonts.py` (fontTools 4.60 and the `brotli` package): nothing is subset or changed, and the script decodes each file again and fails unless every table and glyph matches the TTF (WOFF2 only sets bit 11 of `head.flags` and drops Source Code Pro's empty `DSIG` stub, which signs nothing). Per the OFL FAQ, such a WOFF2 is not a Modified Version, so Source Code Pro keeps its name. Run `python3 design/fonts/make-web-fonts.py` after changing any TTF the web client uses.

[M PLUS Rounded 1c](https://fonts.google.com/specimen/M+PLUS+Rounded+1c) (`font.family.sans`, every text that is not a title): static weights 400, 500, 700 and 800, see `MPLUSRounded1c-OFL.txt`. It has no italic: `MPLUSRounded1c-Italic.ttf` and `MPLUSRounded1c-BoldItalic.ttf` are slanted copies (11°) of the Regular and Bold made by the script, which both clients use, so italics look the same everywhere. Upstream files and SHA-256:

| File | SHA-256 |
|---|---|
| `MPLUSRounded1c-Regular.ttf` | `fd003ca21668b7f1ab5665accd1a785587b75e18b8edff65c663fa6facefd882` |
| `MPLUSRounded1c-Medium.ttf` | `8c4bf1b2b3ec7eb1956b0603197a95dafa5981e4b17053f7948d149ecc37972d` |
| `MPLUSRounded1c-Bold.ttf` | `c698330e24aadd0da80cab1f321eee9c052d41b66ef84e7e5379e81fb084a890` |
| `MPLUSRounded1c-ExtraBold.ttf` | `990f04475a93ef0c7a3fadbaa3307d449172c75ca7c0f9bd754c614b93190e15` |
| `Baloo2[wght].ttf` | `d47a6852548059b1db49a1319d06d499d546c3fa2237cf9eee9c43c8abb025c2` |

[Baloo 2](https://fonts.google.com/specimen/Baloo+2) (`font.family.heading`: display, headings, buttons): the variable font (`wght` 400–800), see `Baloo2-OFL.txt`.

To rebuild them, download the five files above into a folder and run `python3 design/fonts/make-fonts.py <folder>`.

[Source Code Pro](https://github.com/adobe-fonts/source-code-pro) variable font (`wght` 200–900), upright only, from [google/fonts](https://github.com/google/fonts/tree/main/ofl/sourcecodepro) (upstream commit `803b7e2`). SIL Open Font License 1.1 with the Reserved Font Name "Source", see `SourceCodePro-OFL.txt`; the file is bundled unmodified, so the name may stay. The `type.code` face for inline code and code blocks (DESIGN.md §2.4); the browser downloads it only when code is on screen, and slants it for the rare italic code.

`desktop/` holds the faces only the desktop client embeds. GPUI's Linux text system registers a variable font as one face at its default weight, so Baloo 2 has static instances at the weights the tokens use (700, 800). M PLUS has no 600 (`font.weight.semibold`): `MPLUSRounded1c-SemiBold.ttf` is its Bold under weight 600, so every platform's font matching lands on the same face; browsers pick the 700 by themselves. The Source Code Pro faces (Regular, It, Semibold, Bold) are Adobe's static TTFs copied unmodified from the release `2.042R-u/1.062R-i/1.026R-vf` (`TTF-source-code-pro-2.042R-u_1.062R-i.zip`, SHA-256 `0c85bac90d15c040b82939aa92bc8404420fccc02e37bbcb9c93a7f21abb52c6`), so the reserved name "Source" may stay.
