# PR #707 on main — print render comparison

These PNGs compare the Rule 6 follow-up branch after it was merged through
main with main itself.

- before: main `04e945f0dc8b094961f8a67d562628ab1a6879cf`
- after: `bd2a4d3a3c169480af1d8c60fb11a1f1523d12b9`

The three `long-text-200` renders fill every writer-cells text join of the
sheet with the same 200-character overflow probe used by
`long_text_prints_as_pinned_on_every_sheet`. The `0605` render uses the
extreme unbreakable taxpayer name from
`form_0605_long_word_name_fits_two_lines_within_inner_height_and_never_three`.
The documents were rendered in the print layout and rasterized as PNGs.

## Result

Each before/after pair is byte-identical as a PNG:

| pair | sha256 |
|---|---|
| `0605-1999-long-name` | `ee789bdafd7a75e46e14f009a79f2b0bf75b1039b64aaeb19ac43e301f9a804e` |
| `1601-fq-2020-long-text-200` | `d6dccaf74d3d61eabc7af4a8b562419bdc66b0f24a44d4e1e7bda0be1c6ca564` |
| `1606-2018-long-text-200` | `caeeeb14c626c2b6eef43c9ae29a99a6671ab82bbf604d2931c11e6c01e0c3ef` |
| `1702q-2018-long-text-200` | `c92e4723cf4fcc43d267b3351be0e261763efd5f160663aeb42a8c1a3ec65fea` |

Visual inspection matches those hashes: main's accepted fill-cell-first and
continuation-strip output is unchanged. On the 0605 sheet the long taxpayer
name remains inside its two-line field with an ellipsis, while the complete
value prints on the additional sheet. Because the three pinned-sheet renders
did not change, the overflow golden hashes were not re-blessed.
