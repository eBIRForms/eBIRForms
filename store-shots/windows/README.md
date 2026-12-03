# Windows Store rehearsal media for issue #573

Rehearsal source: `eBIRForms/eBIRForms` main `5ed1361bed8b9bdef425fb8eb805e13922568273`.
Suite: Windows `store-shots`, 14/14 recipes passed, mock accounts only.

## Capture environment and formats

- Display driver offered only 1600x1200 at 100% scale; 1920x1080 was not available on this machine.
- The ten application screenshots are exact 1600x900 PNG captures.
- `store-trailer.mp4` is H.264, 1592x900, 30 fps, 60.2 s. It is the system-recorded recipe walk, trimmed after sign-in so no sign-in code or PIN appears, cropped by 8 px to remove the host desktop edge, and frozen for 1 s on the print preview.
- `store-thumbnail.png` is exact 1920x1080, upscaled from the 1600x900 print-preview capture because the display could not provide 1920x1080.
- Mock/invented taxpayer data only; no production relay, account server, BIR endpoint, store page, or Partner Center submission was used.

## Files

| file | bytes | sha256 |
|---|---:|---|
| `01-first-run.png` | 124297 | `fc64a8fc013a31846053caaa2866e2047eabf6219dc56f7bf12a66129961e1c8` |
| `02-main.png` | 152650 | `add5a41b385ab4c60a223b378807b0c942191df0bd58d2e32a9c415c67f931f2` |
| `03-forms.png` | 113673 | `6351ba89c0edafa75e60e92c678a0b89fa1b9067572a18109b86a981947e2070` |
| `04-form.png` | 190103 | `7325af268580de4e0be05f9a66577cde55fd7bd69401d244aee0063697cb2f9b` |
| `05-form-totals.png` | 205719 | `c120ab8652ffbb128b833093242fbd5cdae3aa9689ebc95984b6c2023bf8ae15` |
| `06-validation.png` | 199734 | `bb5a6a2bc5fe4529b80c93227d39f33ba8efe007671cb8a876f8b50a81347876` |
| `07-print.png` | 421234 | `52c07d43c606aa5f165029b79805b1b0c910b1abc775ee80c2d489bb46bb400a` |
| `08-calendar.png` | 154789 | `871d7530c26dbeaa7c933c9e458b4b506537e5cfdc38d9ab9ffe3be2a98d574c` |
| `09-profile.png` | 179064 | `351764bdbb384297d3863d6914673a3fc43da45b77850ae3fd59561c0d4ce30e` |
| `10-main-dark.png` | 190204 | `d1878c86a9749f75bad6ee6668b2cd92b06db85895cbb20d01a861ca735ca74f` |
| `e2e-report.md` | 973 | `e88c56df5d1a22698471689be4d59e23bd43b15b29858d1c907d2622fe82a40b` |
| `store-thumbnail.png` | 414819 | `b24868f0e887a02f7abf7f77ab32cb348f030afe1b352abb8e387618738b0393` |
| `store-trailer.mp4` | 2815546 | `70cd4fd00bcc149d11ad08fb541617cb1af58dbe496185218ecd42cea831b4cf` |

## Visual inspection note

All ten PNGs and the trailer frames were reviewed for private data, local paths, sign-in codes/PINs, and incomplete rendering. The suite capture `05-form-totals.png` includes a fully rendered but clipped floating field label at the top edge (`Pick the month for Year Ended (MM/YYYY)`); this is a rehearsal finding in the current app/recipe output, not edited away.
