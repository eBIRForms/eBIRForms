# Print sheet fonts

The one font source for the sheet canvas and the PDF/raster painters.

- `arimo-latin-wght-{normal,italic}.ttf` — Arimo, variable font, `wght` axis;
  latin subset, decompressed from the woff2 in `html-frozen/fonts/`
  (same font software; conversion with fonttools, byte-identical outlines).
- `tinos-latin-{400,700}-normal.ttf` — Tinos static, latin subset, same provenance.
- `arimo-symbols-fallback-{normal,italic}.ttf` — variable Arimo fallback
  subsets (U+039C, U+0178 and U+25CF BLACK CIRCLE), subset with fonttools from upstream Arimo.
  They are used only for code points the primary latin subsets do not cover;
  unlike a geometrically different symbols font, they keep the Arial-compatible
  advance and outline metrics WebView2 uses through its Arial fallback.

All fonts are licensed under the SIL Open Font License 1.1 (`OFL.txt`).
Copyright holders: The Arimo Project Authors (https://github.com/googlefonts/arimo)
and The Tinos Project Authors (https://github.com/googlefonts/tinos).
