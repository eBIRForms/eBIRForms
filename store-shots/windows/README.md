# Windows Store rehearsal media for issue #573

Rehearsal source: `eBIRForms/eBIRForms` main `514455be0b538a5560bcd8aa9ee8ed403d5dbed9`.
Suite: Windows `store-shots`, 14/14 recipes passed, mock accounts only.

## Capture environment and formats

- Host display: 1920x1080 at 100% scale.
- The ten application screenshots are exact 1600x900 PNG captures, the size authored by the project's Store-shot collector.
- `store-trailer.mp4` is exact H.264 1920x1080, 30 fps, 30.000 s. It follows the same first-run-to-print-preview walk in six five-second excerpts, starts after device-PIN entry so no sign-in code or PIN appears, is cropped to the application content and scaled to 1920x1080, and ends held on the print preview.
- `store-thumbnail.png` is exact 1920x1080, scaled from the 1600x900 print-preview capture.
- Mock/invented taxpayer data only; no production relay, account server, BIR endpoint, store page, or Partner Center submission was used.

## Files

| file | bytes | sha256 |
|---|---:|---|
| `01-first-run.png` | 124297 | `fc64a8fc013a31846053caaa2866e2047eabf6219dc56f7bf12a66129961e1c8` |
| `02-main.png` | 151882 | `ff11c27044eb11b728c36ee8ec203995834c92e4a81e549c0b52c20ce454ce86` |
| `03-forms.png` | 113673 | `6351ba89c0edafa75e60e92c678a0b89fa1b9067572a18109b86a981947e2070` |
| `04-form.png` | 190103 | `7325af268580de4e0be05f9a66577cde55fd7bd69401d244aee0063697cb2f9b` |
| `05-form-totals.png` | 199953 | `eabc967a574021259d8b24349ea1348d046b07198ffe9b109ad721cc49d71175` |
| `06-validation.png` | 199532 | `3974858fe0a5d79fbdf69b32436021fe951f65d0f7a5e80a67133b91481a8252` |
| `07-print.png` | 421234 | `52c07d43c606aa5f165029b79805b1b0c910b1abc775ee80c2d489bb46bb400a` |
| `08-calendar.png` | 155167 | `735a85d9c8c4197498d7b8e3795ef46556e50b1ea04e9ea381c23a954892b5c3` |
| `09-profile.png` | 179064 | `351764bdbb384297d3863d6914673a3fc43da45b77850ae3fd59561c0d4ce30e` |
| `10-main-dark.png` | 189339 | `aebc0c41cd78ee7252bc35365b70482a869a205480279ab7ce4acd02d8909063` |
| `e2e-report.md` | 973 | `d6f92d3f36950fcafa8a635a00ba1cd13147cb32cd9ed9d9043f637376d25650` |
| `store-thumbnail.png` | 414819 | `b24868f0e887a02f7abf7f77ab32cb348f030afe1b352abb8e387618738b0393` |
| `store-trailer.mp4` | 1953769 | `a690e3a68eab6416e34683e8e7efef03a4975d6cdbf63cc40814f4e0b728cf16` |

## Visual inspection note

All ten PNGs and the trailer frame sheet were reviewed for private data, local paths, sign-in codes/PINs, incomplete rendering, and desktop leakage. `05-form-totals.png` no longer shows the MonthPicker tooltip. The trailer begins on first-run setup after PIN entry and ends on the print preview.
