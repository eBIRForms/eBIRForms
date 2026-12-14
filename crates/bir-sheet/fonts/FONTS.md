# Print sheet fonts

The one font source for the sheet canvas and the PDF/raster painters.

- `arimo-latin-wght-{normal,italic}.ttf` — Arimo, variable font, `wght` axis.
- `tinos-latin-{400,700}-normal.ttf` — Tinos static, 400/700.

Each primary file is the latin subset of the upstream full font, subsetted with fonttools and with
U+25CF BLACK CIRCLE, U+2248 ALMOST EQUAL TO and U+20B1 PESO SIGN kept as well: the frozen
sheets use the black circle in list bullets, and filled values may use the peso sign. Upstream
sources: googlefonts/arimo `22e482e2ce0ebb2e6f88ba49d029d60f558d5d67`,
googlefonts/tinos `4106aab86ddefe26d58a69745e04ae9479d22993`.

- `arimo-symbols-fallback-{normal,italic}.ttf` — variable Arimo fallback
  subsets (U+039C, U+0178 and U+25CF BLACK CIRCLE), subset with fonttools from upstream Arimo.
  They are used only for code points the primary latin subsets do not cover;
  unlike a geometrically different symbols font, they keep the Arial-compatible
  advance and outline metrics WebView2 uses through its Arial fallback.

All fonts are licensed under the SIL Open Font License 1.1 (`OFL.txt`).
Copyright holders: The Arimo Project Authors (https://github.com/googlefonts/arimo)
and The Tinos Project Authors (https://github.com/googlefonts/tinos).
