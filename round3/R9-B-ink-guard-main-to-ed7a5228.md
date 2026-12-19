# R9-B ink guard: main (16349818) -> html-removal/print-fidelity-r9-lines ed7a5228 (F1 + F2 + F3)

A script, not a suite test (it rasterises 304 pages twice at 600 dpi; about 3 minutes optimised, far longer in a debug test run).
Every page of the 44 blank forms and the 80 samples (124 documents, 304 pages), by the raster painter at 600 dpi.
Ink = a pixel whose three channels sum under 384. One line's width = 0.72 pt = 6 px.

- G1 no ink lost: every ink pixel of main has ink within 6 px after the change, except inside a ring picture that main drew and the branch draws as lines.
- G2 no ink gained: every ink pixel after the change has main ink within 6 px, or lies inside one stored ink rectangle of the form page.

| | places | pixels | failures |
|---|---|---|---|
| G1 lost, outside any rule | 0 | 0 | 0 |
| G1 lost, inside a ring picture (rule: ring edge over a form line) | 7 | 717 | listed |
| G2 gained, outside any rule | 0 | 0 | 0 |
| G2 gained, inside a stored ink rectangle and a ring picture | 16 | 11,192 | listed |
| G2 gained, inside a stored ink rectangle (F1: a line drawn at its whole stored weight) | 22 | 828 | listed |

Pages with identical operations: 3. Documents with any differing pixel: 93 of 124.

## Listed places, by rule and form

| form | documents | rule | places per document | pixels per document | what it is |
|---|---|---|---|---|---|
| 2550M | 5 (blank + 4 samples) | lost in a ring picture | 1 | 143 | page 1, box 102.84,118.56..124.08,118.68 pt: the top 0.12 pt of the ring's bottom edge; the form's own line 0.29 pt below now draws that edge |
| 0605 | 2 (blank + 1 sample) | lost in a ring picture | 1 | 1 | page 1, 174.72,227.28 pt: one pixel of the smoothed ring picture |
| 1600WP | 4 (blank + 3 samples) | gained in stored ink, in a ring picture | 4 | 2,798 | page 1, bottom edge of the second box group, y 430.92..431.52 pt: the picture drew it too pale to count as ink; now a line of the box's weight |
| 1801 | 4 (blank + 3 samples) | gained in stored ink | 4 | 150 | page 1: a stored 0.21 pt line of which main drew 0.11 pt (too pale to count at 600 dpi); now its whole stored weight |
| 1701A | 6 (blank + 5 samples) | gained in stored ink | 1 | 38 | page 2: the same, one line |

Every other form: 0 places lost, 0 places gained.

## F2 + F3 alone (F1 f6abef42 -> ed7a5228)

Lost: the same 7 places (717 px). Gained: the 16 places on 1600WP (11,192 px). Nothing else. Text, fill, path and clip operations are identical on all 304 pages; picture operations 132 -> 13; ink rectangles 129,810 -> 128,861.
