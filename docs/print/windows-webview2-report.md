# Windows WebView2 print comparison report

## Scope and method

This is a report, not a gate. It compares WebView2 `PrintToPdf` output with the native PDFs at 150 dpi using pdfium as the rasterizer for both sides. The filled v2 inputs were rendered through the print HTML path from `main` (`cf86c8c076bae0055afa88d62f04e12c31b18d9e`); all 80 samples printed, with the same 214-page count as the native filled set. The native side is the `html-removal/f-windows-gate` merge at `3b043e935d2b18e3e3b31c2698819c8190f4f6b9`. Images were center-fitted without rescaling, then searched over integer shifts within ±3 px.

WebView2 stores many glyphs as Type3 procedures; the native PDF embeds TrueType subsets. A page is classified as **Type3 antialiasing** when the extracted non-whitespace character inventory is identical. Otherwise it is classified as **content**.

## Result

- Blank pages: 91 compared; 90 Type3 antialiasing, 1 content.
- Filled pages: 214 compared; 185 Type3 antialiasing, 29 content.
- Total: 305 compared; 275 Type3 antialiasing, 30 content.
- Every Type3-antialiasing page has best shift `(0,0)` (275/275).
- Even with identical character inventory and zero shift, dense Type3 pages reach 17.87% over16 and mean diff 28.49.

That is why this comparison is not a gate: for the Type3 rows the content and positions are the same, and the measured ink difference comes from WebView2's Type3 glyph antialiasing rather than from missing, extra, or misplaced print content. A raster threshold against WebView2 would reject visually equivalent output, especially on dense pages.

The rows marked **content** are separate migration findings, not Type3 noise. They cluster in continuation/overflow pages (title casing, wrapping or truncation, and vertical placement); the one blank-form content row is `2550m-2007` page 1, where WebView2 prints an extra row of five zeroes.

## Per-page measurements

| kind | sample/form | page | over16 % | mean diff | best shift | cause class |
|---|---|---:|---:|---:|---|---|
| blank | `0605-1999` | 1 | 8.20 | 12.14 | (0,0) | Type3 antialiasing |
| blank | `0619e-2018` | 1 | 11.00 | 16.85 | (0,0) | Type3 antialiasing |
| blank | `0619f-2018` | 1 | 12.05 | 18.66 | (0,0) | Type3 antialiasing |
| blank | `1600-pt-2018` | 1 | 10.80 | 16.22 | (0,0) | Type3 antialiasing |
| blank | `1600-pt-2018` | 2 | 2.40 | 3.54 | (0,0) | Type3 antialiasing |
| blank | `1600-vt-2018` | 1 | 11.42 | 18.02 | (0,0) | Type3 antialiasing |
| blank | `1600-vt-2018` | 2 | 2.36 | 3.47 | (0,0) | Type3 antialiasing |
| blank | `1600wp-2010` | 1 | 11.60 | 17.31 | (0,0) | Type3 antialiasing |
| blank | `1601-fq-2020` | 1 | 11.63 | 16.72 | (0,0) | Type3 antialiasing |
| blank | `1601-fq-2020` | 2 | 2.49 | 4.02 | (0,0) | Type3 antialiasing |
| blank | `1601c-2018` | 1 | 13.36 | 19.64 | (0,0) | Type3 antialiasing |
| blank | `1601c-2018` | 2 | 3.07 | 4.61 | (0,0) | Type3 antialiasing |
| blank | `1601eq-2019` | 1 | 12.29 | 18.38 | (0,0) | Type3 antialiasing |
| blank | `1601eq-2019` | 2 | 1.44 | 1.98 | (0,0) | Type3 antialiasing |
| blank | `1602q-2019` | 1 | 11.70 | 17.25 | (0,0) | Type3 antialiasing |
| blank | `1602q-2019` | 2 | 10.21 | 17.87 | (0,0) | Type3 antialiasing |
| blank | `1602q-2019` | 3 | 1.19 | 1.80 | (0,0) | Type3 antialiasing |
| blank | `1603q-2018` | 1 | 10.52 | 15.42 | (0,0) | Type3 antialiasing |
| blank | `1603q-2018` | 2 | 3.51 | 4.97 | (0,0) | Type3 antialiasing |
| blank | `1604c-2018` | 1 | 10.98 | 17.40 | (0,0) | Type3 antialiasing |
| blank | `1604e-2018` | 1 | 9.48 | 14.14 | (0,0) | Type3 antialiasing |
| blank | `1604e-2018` | 2 | 3.91 | 5.76 | (0,0) | Type3 antialiasing |
| blank | `1604f-2018` | 1 | 10.40 | 15.35 | (0,0) | Type3 antialiasing |
| blank | `1604f-2018` | 2 | 5.56 | 8.08 | (0,0) | Type3 antialiasing |
| blank | `1606-2018` | 1 | 11.57 | 16.71 | (0,0) | Type3 antialiasing |
| blank | `1606-2018` | 2 | 9.33 | 14.57 | (0,0) | Type3 antialiasing |
| blank | `1700-2018` | 1 | 12.61 | 18.77 | (0,0) | Type3 antialiasing |
| blank | `1700-2018` | 2 | 10.17 | 15.61 | (0,0) | Type3 antialiasing |
| blank | `1701-2018` | 1 | 14.03 | 20.04 | (0,0) | Type3 antialiasing |
| blank | `1701-2018` | 2 | 14.30 | 21.21 | (0,0) | Type3 antialiasing |
| blank | `1701-2018` | 3 | 11.78 | 19.23 | (0,0) | Type3 antialiasing |
| blank | `1701-2018` | 4 | 11.70 | 19.10 | (0,0) | Type3 antialiasing |
| blank | `1701a-2018` | 1 | 12.32 | 17.60 | (0,0) | Type3 antialiasing |
| blank | `1701a-2018` | 2 | 12.17 | 18.39 | (0,0) | Type3 antialiasing |
| blank | `1701ms-2024` | 1 | 14.17 | 19.73 | (0,0) | Type3 antialiasing |
| blank | `1701ms-2024` | 2 | 13.11 | 20.19 | (0,0) | Type3 antialiasing |
| blank | `1701q-2018` | 1 | 15.10 | 21.05 | (0,0) | Type3 antialiasing |
| blank | `1701q-2018` | 2 | 10.39 | 16.48 | (0,0) | Type3 antialiasing |
| blank | `1702ex-2018` | 1 | 11.70 | 17.35 | (0,0) | Type3 antialiasing |
| blank | `1702ex-2018` | 2 | 9.36 | 14.51 | (0,0) | Type3 antialiasing |
| blank | `1702ex-2018` | 3 | 9.74 | 16.86 | (0,0) | Type3 antialiasing |
| blank | `1702mx-2018c` | 1 | 11.27 | 16.83 | (0,0) | Type3 antialiasing |
| blank | `1702mx-2018c` | 2 | 13.47 | 19.44 | (0,0) | Type3 antialiasing |
| blank | `1702mx-2018c` | 3 | 11.69 | 18.98 | (0,0) | Type3 antialiasing |
| blank | `1702mx-2018c` | 4 | 10.80 | 17.25 | (0,0) | Type3 antialiasing |
| blank | `1702q-2018` | 1 | 10.99 | 16.48 | (0,0) | Type3 antialiasing |
| blank | `1702q-2018` | 2 | 10.68 | 15.83 | (0,0) | Type3 antialiasing |
| blank | `1702rt-2018c` | 1 | 10.78 | 16.48 | (0,0) | Type3 antialiasing |
| blank | `1702rt-2018c` | 2 | 10.11 | 15.47 | (0,0) | Type3 antialiasing |
| blank | `1702rt-2018c` | 3 | 6.96 | 12.10 | (0,0) | Type3 antialiasing |
| blank | `1702rt-2018c` | 4 | 9.57 | 15.87 | (0,0) | Type3 antialiasing |
| blank | `1706-2018` | 1 | 12.01 | 18.12 | (0,0) | Type3 antialiasing |
| blank | `1706-2018` | 2 | 9.62 | 15.22 | (0,0) | Type3 antialiasing |
| blank | `1707-2021` | 1 | 12.52 | 16.54 | (0,0) | Type3 antialiasing |
| blank | `1707-2021` | 2 | 6.47 | 10.93 | (0,0) | Type3 antialiasing |
| blank | `1707a-2021` | 1 | 11.07 | 14.77 | (0,0) | Type3 antialiasing |
| blank | `1707a-2021` | 2 | 5.32 | 9.30 | (0,0) | Type3 antialiasing |
| blank | `1800-2018` | 1 | 11.33 | 17.05 | (0,0) | Type3 antialiasing |
| blank | `1800-2018` | 2 | 9.88 | 18.57 | (0,0) | Type3 antialiasing |
| blank | `1801-2018` | 1 | 11.51 | 17.33 | (0,0) | Type3 antialiasing |
| blank | `1801-2018` | 2 | 14.17 | 23.52 | (0,0) | Type3 antialiasing |
| blank | `2000-dst-2018` | 1 | 12.02 | 17.75 | (0,0) | Type3 antialiasing |
| blank | `2000-dst-2018` | 2 | 5.45 | 9.09 | (0,0) | Type3 antialiasing |
| blank | `2000-ot-2018` | 1 | 11.69 | 17.01 | (0,0) | Type3 antialiasing |
| blank | `2000-ot-2018` | 2 | 5.90 | 9.93 | (0,0) | Type3 antialiasing |
| blank | `2200a-2020` | 1 | 12.43 | 17.71 | (0,0) | Type3 antialiasing |
| blank | `2200a-2020` | 2 | 10.81 | 15.83 | (0,0) | Type3 antialiasing |
| blank | `2200a-2020` | 3 | 3.61 | 5.28 | (0,0) | Type3 antialiasing |
| blank | `2200an-2018` | 1 | 12.24 | 17.91 | (0,0) | Type3 antialiasing |
| blank | `2200an-2018` | 2 | 8.94 | 14.13 | (0,0) | Type3 antialiasing |
| blank | `2200c-2018` | 1 | 12.04 | 17.39 | (0,0) | Type3 antialiasing |
| blank | `2200c-2018` | 2 | 2.78 | 4.59 | (0,0) | Type3 antialiasing |
| blank | `2200m-2018` | 1 | 10.92 | 14.75 | (0,0) | Type3 antialiasing |
| blank | `2200m-2018` | 2 | 6.74 | 10.38 | (0,0) | Type3 antialiasing |
| blank | `2200p-2020` | 1 | 11.94 | 16.65 | (0,0) | Type3 antialiasing |
| blank | `2200p-2020` | 2 | 7.64 | 11.60 | (0,0) | Type3 antialiasing |
| blank | `2200s-2018` | 1 | 12.01 | 18.26 | (0,0) | Type3 antialiasing |
| blank | `2200s-2018` | 2 | 5.33 | 7.78 | (0,0) | Type3 antialiasing |
| blank | `2200t-2020` | 1 | 12.40 | 17.55 | (0,0) | Type3 antialiasing |
| blank | `2200t-2020` | 2 | 10.28 | 14.51 | (0,0) | Type3 antialiasing |
| blank | `2200t-2020` | 3 | 5.05 | 7.45 | (0,0) | Type3 antialiasing |
| blank | `2307-2018` | 1 | 10.56 | 18.57 | (0,0) | Type3 antialiasing |
| blank | `2550m-2007` | 1 | 11.03 | 14.48 | (0,0) | content |
| blank | `2550m-2007` | 2 | 10.95 | 18.00 | (0,0) | Type3 antialiasing |
| blank | `2550q-2024` | 1 | 11.26 | 16.99 | (0,0) | Type3 antialiasing |
| blank | `2550q-2024` | 2 | 12.94 | 20.28 | (0,0) | Type3 antialiasing |
| blank | `2551q-2018` | 1 | 11.32 | 16.20 | (0,0) | Type3 antialiasing |
| blank | `2551q-2018` | 2 | 2.19 | 3.84 | (0,0) | Type3 antialiasing |
| blank | `2552-2018` | 1 | 12.05 | 17.93 | (0,0) | Type3 antialiasing |
| blank | `2552-2018` | 2 | 9.23 | 17.10 | (0,0) | Type3 antialiasing |
| blank | `2553-1999` | 1 | 8.56 | 12.66 | (0,0) | Type3 antialiasing |
| filled | `0605-12312025090203` | 1 | 9.35 | 13.83 | (0,0) | Type3 antialiasing |
| filled | `0619E-062025` | 1 | 12.83 | 20.11 | (0,0) | Type3 antialiasing |
| filled | `0619F-062025WF` | 1 | 13.53 | 21.19 | (0,0) | Type3 antialiasing |
| filled | `1600PT-062025` | 1 | 12.53 | 19.05 | (0,0) | Type3 antialiasing |
| filled | `1600PT-062025` | 2 | 3.16 | 4.68 | (0,0) | Type3 antialiasing |
| filled | `1600PT-072025` | 1 | 12.15 | 18.48 | (0,0) | Type3 antialiasing |
| filled | `1600PT-072025` | 2 | 2.93 | 4.47 | (0,0) | Type3 antialiasing |
| filled | `1600PT-082025` | 1 | 12.24 | 18.54 | (0,0) | Type3 antialiasing |
| filled | `1600PT-082025` | 2 | 2.93 | 4.47 | (0,0) | Type3 antialiasing |
| filled | `1600VT-062025` | 1 | 13.17 | 20.73 | (0,0) | Type3 antialiasing |
| filled | `1600VT-062025` | 2 | 3.13 | 4.61 | (0,0) | Type3 antialiasing |
| filled | `1600VT-072025` | 1 | 12.86 | 20.26 | (0,0) | Type3 antialiasing |
| filled | `1600VT-072025` | 2 | 2.89 | 4.39 | (0,0) | Type3 antialiasing |
| filled | `1600VT-082025` | 1 | 13.00 | 20.42 | (0,0) | Type3 antialiasing |
| filled | `1600VT-082025` | 2 | 2.89 | 4.39 | (0,0) | Type3 antialiasing |
| filled | `1600WP-06152025` | 1 | 12.96 | 19.41 | (0,0) | Type3 antialiasing |
| filled | `1600WP-06152025` | 2 | 4.09 | 6.53 | (0,2) | content |
| filled | `1600WP-07012025` | 1 | 12.66 | 19.12 | (0,0) | Type3 antialiasing |
| filled | `1600WP-08312025` | 1 | 12.63 | 19.08 | (0,0) | Type3 antialiasing |
| filled | `1601C-062025` | 1 | 14.78 | 21.95 | (0,0) | Type3 antialiasing |
| filled | `1601C-062025` | 2 | 3.70 | 5.63 | (0,0) | Type3 antialiasing |
| filled | `1601EQ-2025Q1` | 1 | 13.91 | 20.79 | (0,0) | Type3 antialiasing |
| filled | `1601EQ-2025Q1` | 2 | 1.73 | 2.55 | (0,0) | Type3 antialiasing |
| filled | `1601EQ-2025Q1` | 3 | 2.89 | 4.09 | (0,0) | content |
| filled | `1601FQ-2025Q2` | 1 | 13.03 | 18.88 | (0,0) | Type3 antialiasing |
| filled | `1601FQ-2025Q2` | 2 | 3.14 | 5.13 | (0,0) | Type3 antialiasing |
| filled | `1602Q-2025Q3` | 1 | 13.20 | 19.82 | (0,0) | Type3 antialiasing |
| filled | `1602Q-2025Q3` | 2 | 11.50 | 19.86 | (0,0) | Type3 antialiasing |
| filled | `1602Q-2025Q3` | 3 | 1.57 | 2.61 | (0,0) | Type3 antialiasing |
| filled | `1603Q-2025Q3` | 1 | 11.88 | 17.74 | (0,0) | Type3 antialiasing |
| filled | `1603Q-2025Q3` | 2 | 4.18 | 6.30 | (0,0) | Type3 antialiasing |
| filled | `1604C-2025` | 1 | 13.50 | 21.43 | (0,0) | Type3 antialiasing |
| filled | `1604E-2025` | 1 | 11.83 | 17.92 | (0,0) | Type3 antialiasing |
| filled | `1604E-2025` | 2 | 4.56 | 7.15 | (0,0) | Type3 antialiasing |
| filled | `1604F-2025` | 1 | 12.65 | 18.76 | (0,0) | Type3 antialiasing |
| filled | `1604F-2025` | 2 | 6.04 | 9.01 | (0,0) | Type3 antialiasing |
| filled | `1606-06152025_T123456` | 1 | 12.75 | 18.42 | (0,0) | Type3 antialiasing |
| filled | `1606-06152025_T123456` | 2 | 10.96 | 17.13 | (0,0) | Type3 antialiasing |
| filled | `1700-2025` | 1 | 13.89 | 20.97 | (0,0) | Type3 antialiasing |
| filled | `1700-2025` | 2 | 11.24 | 17.40 | (0,0) | Type3 antialiasing |
| filled | `1700-2025-joint` | 1 | 14.11 | 21.20 | (0,0) | Type3 antialiasing |
| filled | `1700-2025-joint` | 2 | 11.56 | 17.72 | (0,0) | Type3 antialiasing |
| filled | `1700-2025-others` | 1 | 13.91 | 20.99 | (0,0) | Type3 antialiasing |
| filled | `1700-2025-others` | 2 | 11.36 | 17.57 | (0,0) | Type3 antialiasing |
| filled | `1700-2025-others` | 3 | 4.75 | 8.99 | (0,3) | content |
| filled | `1701-122025` | 1 | 15.56 | 22.60 | (0,0) | Type3 antialiasing |
| filled | `1701-122025` | 2 | 16.02 | 24.18 | (0,0) | Type3 antialiasing |
| filled | `1701-122025` | 3 | 12.80 | 20.97 | (0,0) | Type3 antialiasing |
| filled | `1701-122025` | 4 | 12.76 | 20.83 | (0,0) | Type3 antialiasing |
| filled | `1701-122025-joint` | 1 | 15.41 | 22.31 | (0,0) | Type3 antialiasing |
| filled | `1701-122025-joint` | 2 | 15.75 | 23.70 | (0,0) | Type3 antialiasing |
| filled | `1701-122025-joint` | 3 | 13.08 | 21.40 | (0,0) | Type3 antialiasing |
| filled | `1701-122025-joint` | 4 | 12.76 | 20.71 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025` | 1 | 13.88 | 20.41 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025` | 2 | 13.50 | 20.91 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint` | 1 | 13.96 | 20.49 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint` | 2 | 14.04 | 21.73 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-many` | 1 | 13.96 | 20.49 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-many` | 2 | 14.09 | 21.79 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-many` | 3 | 3.40 | 5.62 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-more` | 1 | 13.97 | 20.49 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-more` | 2 | 14.09 | 21.78 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-joint-more` | 3 | 1.90 | 2.92 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-more` | 1 | 13.88 | 20.41 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-more` | 2 | 13.49 | 20.88 | (0,0) | Type3 antialiasing |
| filled | `1701A-122025-more` | 3 | 1.73 | 2.58 | (0,0) | Type3 antialiasing |
| filled | `1701MS-122025` | 1 | 15.98 | 22.61 | (0,0) | Type3 antialiasing |
| filled | `1701MS-122025` | 2 | 14.42 | 22.20 | (0,0) | Type3 antialiasing |
| filled | `1701MS-122025` | 3 | 2.38 | 3.92 | (0,2) | content |
| filled | `1701MS-122025-special` | 1 | 15.58 | 22.22 | (0,0) | Type3 antialiasing |
| filled | `1701MS-122025-special` | 2 | 16.98 | 24.12 | (0,0) | content |
| filled | `1701MS-122025-special` | 3 | 2.66 | 4.38 | (0,-1) | content |
| filled | `1701Q-2025Q2` | 1 | 16.69 | 23.80 | (0,0) | Type3 antialiasing |
| filled | `1701Q-2025Q2` | 2 | 11.68 | 18.58 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025` | 1 | 13.03 | 19.61 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025` | 2 | 10.60 | 16.88 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025` | 3 | 10.96 | 18.85 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025-popups` | 1 | 13.03 | 19.61 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025-popups` | 2 | 10.59 | 16.87 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025-popups` | 3 | 11.17 | 19.09 | (0,0) | Type3 antialiasing |
| filled | `1702EX-122025-popups` | 4 | 8.80 | 17.37 | (0,2) | content |
| filled | `1702EX-122025-popups` | 5 | 2.77 | 5.20 | (0,2) | content |
| filled | `1702MX-0625-fiscal` | 1 | 12.57 | 19.13 | (0,0) | Type3 antialiasing |
| filled | `1702MX-0625-fiscal` | 2 | 15.92 | 23.28 | (0,0) | Type3 antialiasing |
| filled | `1702MX-0625-fiscal` | 3 | 13.16 | 21.35 | (0,0) | Type3 antialiasing |
| filled | `1702MX-0625-fiscal` | 4 | 12.42 | 19.95 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225` | 1 | 12.57 | 19.14 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225` | 2 | 16.34 | 23.81 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225` | 3 | 13.58 | 21.85 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225` | 4 | 12.46 | 19.99 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225-sched6` | 1 | 12.57 | 19.14 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225-sched6` | 2 | 16.36 | 23.84 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225-sched6` | 3 | 13.79 | 22.09 | (0,0) | Type3 antialiasing |
| filled | `1702MX-1225-sched6` | 4 | 12.46 | 19.98 | (0,0) | Type3 antialiasing |
| filled | `1702Q-2025Q2` | 1 | 12.42 | 18.76 | (0,0) | Type3 antialiasing |
| filled | `1702Q-2025Q2` | 2 | 12.62 | 18.95 | (0,0) | Type3 antialiasing |
| filled | `1702Q-2025Q2` | 3 | 2.37 | 3.88 | (0,2) | content |
| filled | `1702RT-122025` | 1 | 12.25 | 19.02 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025` | 2 | 11.37 | 17.54 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025` | 3 | 7.81 | 13.44 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025` | 4 | 11.14 | 18.37 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-more` | 1 | 12.23 | 18.99 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-more` | 2 | 11.39 | 17.58 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-more` | 3 | 8.27 | 13.95 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-more` | 4 | 11.27 | 18.52 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-small-loss` | 1 | 12.13 | 18.87 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-small-loss` | 2 | 10.92 | 17.04 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-small-loss` | 3 | 7.52 | 13.10 | (0,0) | Type3 antialiasing |
| filled | `1702RT-122025-small-loss` | 4 | 10.65 | 17.79 | (0,0) | Type3 antialiasing |
| filled | `1706-03152025_T123456` | 1 | 13.26 | 19.95 | (0,0) | Type3 antialiasing |
| filled | `1706-03152025_T123456` | 2 | 11.27 | 18.03 | (0,0) | Type3 antialiasing |
| filled | `1706-03152025_T123456` | 3 | 2.64 | 4.42 | (0,2) | content |
| filled | `1707-06302025` | 1 | 14.23 | 19.12 | (0,0) | Type3 antialiasing |
| filled | `1707-06302025` | 2 | 7.46 | 12.25 | (0,0) | Type3 antialiasing |
| filled | `1707-07152025` | 1 | 14.22 | 19.11 | (0,0) | Type3 antialiasing |
| filled | `1707-07152025` | 2 | 7.59 | 12.37 | (0,0) | Type3 antialiasing |
| filled | `1707-07152025` | 3 | 1.55 | 2.27 | (0,0) | content |
| filled | `1707-07152025` | 4 | 3.70 | 6.61 | (0,-3) | content |
| filled | `1707-08292025` | 1 | 14.22 | 19.12 | (0,0) | Type3 antialiasing |
| filled | `1707-08292025` | 2 | 7.59 | 12.37 | (0,0) | Type3 antialiasing |
| filled | `1707-08292025` | 3 | 2.66 | 4.55 | (0,0) | content |
| filled | `1707-08292025` | 4 | 6.45 | 11.84 | (0,-3) | content |
| filled | `1707A-12312023` | 1 | 12.47 | 17.07 | (0,0) | Type3 antialiasing |
| filled | `1707A-12312023` | 2 | 7.12 | 11.85 | (0,0) | Type3 antialiasing |
| filled | `1707A-12312023` | 3 | 10.60 | 19.00 | (0,-1) | content |
| filled | `1707A-12312023` | 4 | 4.26 | 7.71 | (0,3) | content |
| filled | `1707A-12312024` | 1 | 12.47 | 17.07 | (0,0) | Type3 antialiasing |
| filled | `1707A-12312024` | 2 | 7.11 | 11.83 | (0,0) | Type3 antialiasing |
| filled | `1707A-12312024` | 3 | 6.63 | 12.03 | (0,3) | content |
| filled | `1707A-12312025` | 1 | 12.47 | 17.06 | (0,0) | Type3 antialiasing |
| filled | `1707A-12312025` | 2 | 6.70 | 11.36 | (0,0) | Type3 antialiasing |
| filled | `1800-03102025` | 1 | 12.88 | 19.25 | (0,0) | Type3 antialiasing |
| filled | `1800-03102025` | 2 | 11.13 | 20.29 | (0,0) | Type3 antialiasing |
| filled | `1800-03112025` | 1 | 12.88 | 19.25 | (0,0) | Type3 antialiasing |
| filled | `1800-03112025` | 2 | 12.14 | 21.26 | (0,0) | Type3 antialiasing |
| filled | `1800-03112025` | 3 | 2.61 | 4.25 | (0,0) | Type3 antialiasing |
| filled | `1800-03112025` | 4 | 3.51 | 5.21 | (0,0) | Type3 antialiasing |
| filled | `1801-06052025` | 1 | 12.86 | 19.50 | (0,0) | Type3 antialiasing |
| filled | `1801-06052025` | 2 | 17.34 | 27.89 | (0,0) | Type3 antialiasing |
| filled | `1801-09152025` | 1 | 12.93 | 19.58 | (0,0) | Type3 antialiasing |
| filled | `1801-09152025` | 2 | 17.72 | 28.33 | (0,0) | Type3 antialiasing |
| filled | `1801-09152025` | 3 | 2.81 | 4.64 | (0,0) | Type3 antialiasing |
| filled | `1801-09152025` | 4 | 1.75 | 2.95 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 1 | 12.92 | 19.59 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 2 | 17.87 | 28.49 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 3 | 10.00 | 17.68 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 4 | 3.30 | 5.38 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 5 | 2.93 | 4.86 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 6 | 2.23 | 4.00 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 7 | 2.51 | 4.37 | (0,0) | Type3 antialiasing |
| filled | `1801-09162025` | 8 | 2.82 | 4.59 | (0,0) | Type3 antialiasing |
| filled | `2000-062025` | 1 | 13.27 | 19.68 | (0,0) | Type3 antialiasing |
| filled | `2000-062025` | 2 | 6.26 | 10.03 | (0,0) | Type3 antialiasing |
| filled | `2000-062025` | 3 | 2.22 | 3.67 | (0,0) | content |
| filled | `2000-062025` | 4 | 2.01 | 3.42 | (0,0) | content |
| filled | `2000OT-06152025` | 1 | 13.33 | 19.62 | (0,0) | Type3 antialiasing |
| filled | `2000OT-06152025` | 2 | 7.98 | 12.75 | (0,0) | Type3 antialiasing |
| filled | `2000OT-06152025` | 3 | 3.07 | 5.04 | (0,0) | Type3 antialiasing |
| filled | `2000OT-06162025` | 1 | 13.12 | 19.34 | (0,0) | Type3 antialiasing |
| filled | `2000OT-06162025` | 2 | 6.99 | 11.62 | (0,0) | Type3 antialiasing |
| filled | `2000OT-06162025` | 3 | 2.54 | 4.44 | (0,3) | content |
| filled | `2200A-03142025` | 1 | 13.95 | 19.81 | (0,0) | Type3 antialiasing |
| filled | `2200A-03142025` | 2 | 13.80 | 19.96 | (0,0) | Type3 antialiasing |
| filled | `2200A-03142025` | 3 | 4.75 | 6.80 | (0,0) | Type3 antialiasing |
| filled | `2200AN-06302025` | 1 | 13.65 | 19.99 | (0,0) | Type3 antialiasing |
| filled | `2200AN-06302025` | 2 | 10.19 | 16.01 | (0,0) | Type3 antialiasing |
| filled | `2200AN-06302025` | 3 | 2.29 | 3.79 | (0,2) | content |
| filled | `2200C-06302025` | 1 | 13.41 | 19.49 | (0,0) | Type3 antialiasing |
| filled | `2200C-06302025` | 2 | 4.26 | 6.35 | (0,0) | Type3 antialiasing |
| filled | `2200M-03132025` | 1 | 12.89 | 17.67 | (0,0) | Type3 antialiasing |
| filled | `2200M-03132025` | 2 | 7.99 | 12.14 | (0,0) | Type3 antialiasing |
| filled | `2200M-03132025` | 3 | 6.45 | 11.51 | (0,1) | content |
| filled | `2200M-03142025` | 1 | 12.89 | 17.67 | (0,0) | Type3 antialiasing |
| filled | `2200M-03142025` | 2 | 7.99 | 12.14 | (0,0) | Type3 antialiasing |
| filled | `2200M-03142025` | 3 | 4.62 | 8.36 | (0,-1) | content |
| filled | `2200P-03132025` | 1 | 13.87 | 19.26 | (0,0) | Type3 antialiasing |
| filled | `2200P-03132025` | 2 | 8.82 | 13.25 | (0,0) | Type3 antialiasing |
| filled | `2200P-03132025` | 3 | 4.78 | 8.63 | (0,3) | content |
| filled | `2200P-03142025` | 1 | 13.87 | 19.27 | (0,0) | Type3 antialiasing |
| filled | `2200P-03142025` | 2 | 8.73 | 13.16 | (0,0) | Type3 antialiasing |
| filled | `2200P-03142025` | 3 | 3.13 | 5.34 | (0,-1) | content |
| filled | `2200S-06292025` | 1 | 13.62 | 20.75 | (0,0) | Type3 antialiasing |
| filled | `2200S-06292025` | 2 | 6.92 | 10.24 | (0,0) | Type3 antialiasing |
| filled | `2200S-06292025` | 3 | 2.50 | 4.67 | (0,2) | content |
| filled | `2200S-06302025` | 1 | 13.62 | 20.75 | (0,0) | Type3 antialiasing |
| filled | `2200S-06302025` | 2 | 6.74 | 10.01 | (0,0) | Type3 antialiasing |
| filled | `2200T-03142025` | 1 | 13.27 | 18.40 | (0,0) | Type3 antialiasing |
| filled | `2200T-03142025` | 2 | 11.89 | 16.44 | (0,0) | Type3 antialiasing |
| filled | `2200T-03142025` | 3 | 5.96 | 8.53 | (0,0) | Type3 antialiasing |
| filled | `2307-2025Q1` | 1 | 13.10 | 21.56 | (0,0) | Type3 antialiasing |
| filled | `2550M-062022` | 1 | 12.33 | 15.83 | (0,0) | Type3 antialiasing |
| filled | `2550M-062022` | 2 | 11.24 | 18.33 | (0,0) | Type3 antialiasing |
| filled | `2550M-072022` | 1 | 12.20 | 15.69 | (0,0) | Type3 antialiasing |
| filled | `2550M-072022` | 2 | 11.44 | 18.55 | (0,0) | Type3 antialiasing |
| filled | `2550M-082022` | 1 | 12.31 | 15.81 | (0,0) | Type3 antialiasing |
| filled | `2550M-082022` | 2 | 12.18 | 19.28 | (0,0) | Type3 antialiasing |
| filled | `2550M-082022` | 3 | 1.93 | 3.28 | (0,3) | content |
| filled | `2550M-092022` | 1 | 12.18 | 15.66 | (0,0) | Type3 antialiasing |
| filled | `2550M-092022` | 2 | 11.82 | 18.94 | (0,0) | Type3 antialiasing |
| filled | `2550M-092022` | 3 | 1.92 | 3.26 | (0,3) | content |
| filled | `2550Q-122025Q1` | 1 | 12.25 | 18.51 | (0,0) | Type3 antialiasing |
| filled | `2550Q-122025Q1` | 2 | 14.30 | 22.15 | (0,0) | Type3 antialiasing |
| filled | `2550Q-122025Q1-schedules` | 1 | 12.27 | 18.54 | (0,0) | Type3 antialiasing |
| filled | `2550Q-122025Q1-schedules` | 2 | 15.41 | 23.46 | (0,0) | Type3 antialiasing |
| filled | `2550Q-122025Q1-schedules` | 3 | 1.84 | 3.17 | (0,3) | content |
| filled | `2550Q-122025Q1-specify` | 1 | 12.29 | 18.56 | (0,0) | Type3 antialiasing |
| filled | `2550Q-122025Q1-specify` | 2 | 14.44 | 22.32 | (0,0) | Type3 antialiasing |
| filled | `2551Q-122025Q1` | 1 | 12.63 | 18.40 | (0,0) | Type3 antialiasing |
| filled | `2551Q-122025Q1` | 2 | 2.59 | 4.37 | (0,0) | Type3 antialiasing |
| filled | `2552-03122025` | 1 | 13.48 | 20.35 | (0,0) | Type3 antialiasing |
| filled | `2552-03122025` | 2 | 11.66 | 20.42 | (0,0) | Type3 antialiasing |
| filled | `2552-03142025` | 1 | 13.51 | 20.42 | (0,0) | Type3 antialiasing |
| filled | `2552-03142025` | 2 | 11.66 | 20.37 | (0,0) | Type3 antialiasing |
| filled | `2553-122025Q1` | 1 | 9.55 | 13.86 | (0,0) | Type3 antialiasing |

## Notes

- `over16` is the percentage of pixels whose mean RGB absolute difference is greater than 16 after the best integer shift.
- The Type3/content class is a cause classification, not a pass/fail judgement. The WebView2 path is being removed; this report exists to document what differences are expected representation noise and which rows need content review.
- No WebView2 row is part of the Windows native print gate.
