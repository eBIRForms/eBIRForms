# Privacy review — final AFTER 2c88f160

Scope: the selected final PNGs and the two focused GIFs. The full MP4s remain proof recordings of the complete harness flow; they are not the source of any selected public still frame.

## Selected PNG frame sources

| Final file | Frame source |
|---|---|
| `macos-add-owner-first.png` | `macos-rowA-ownerfirst/05-after-legacy-relaunch-initial.png` |
| `macos-add-offer.png` | `macos-rowA-ownerfirst/07-offer-before-add.png` |
| `macos-add-home.png` | `macos-rowA-ownerfirst/10-home-immediate-settled.png` |
| `iphone-add-owner-first.png` | `ios-rowA-ownerfirst/05-after-legacy-relaunch-initial.png` |
| `iphone-add-offer.png` | `ios-rowA-ownerfirst/07-offer-before-add.png` |
| `iphone-add-home.png` | `ios-rowA-ownerfirst/10b-home-immediate-scrolled.png` |
| `macos-second-add.png` | `macos-rowB-secondadd/12-after-second-add.png` |
| `macos-lock-owner.png` | `macos-rowC-offerlock/09-after-lock.png` |
| `macos-lock-offer.png` | `macos-rowC-offerlock/10-after-unlock.png` |
| `macos-lock-key-owner.png` | `macos-rowD-offerlock/09-after-lock.png` |
| `macos-lock-key-offer.png` | `macos-rowD-offerlock/10-after-unlock.png` |
| `macos-first-run.png` | `macos-row2/02-after-owner-pin-settled.png` |
| `macos-upgrade-home.png` | `macos-rowB-secondadd/06-home-immediate.png` |

Some final files are byte-identical because the deterministic UI state is identical; each was copied from the distinct row artifact listed above.

## Selected GIF frame sources

| Final file | Frame source reviewed |
|---|---|
| `macos-add-flow.gif` | Continuous focused sequence derived from `macos-rowA-ownerfirst/video/recording.mov`: owner PIN/transition segment approximately 38.0–39.8 s, then offer/Add/Home segment approximately 39.8–46.0 s. Review contact sheet: `gif-review/mac-focused-contact.png`. Duration 8.0 s, size about 254 KiB. |
| `iphone-add-flow.gif` | Continuous focused sequence derived from `ios-rowA-ownerfirst/video/recording.mp4`, approximately 42.0–50.5 s. Review contact sheet: `gif-review/ios-final-gif-contact.png`. Duration 9.0 s, size about 935 KiB. |

## Selected MP4 frame sources

| Final file | Frame source reviewed |
|---|---|
| `macos-add-flow.mp4` | Add-path segment derived from `macos-rowA-ownerfirst/video/recording.mov`, approximately 38.0–48.1 s, re-encoded as H.264 MP4. Review contact sheet: `full-video-review/mac-public-contact.png`. Duration 10.1 s. |
| `iphone-add-flow.mp4` | Add-path segment derived from `ios-rowA-ownerfirst/video/recording.mp4`, approximately 42.0–51.1 s, re-encoded as H.264 MP4. Review contact sheet: `full-video-review/ios-public-contact.png`. Duration 9.1 s. |

The complete harness recordings remain only in the local evidence row folders because they include precondition/setup context. The proof-branch MP4s are trimmed to the Add path and reviewed against the same privacy guard as the stills/GIFs. Review contact sheets are copied under `after-privacy-frames/`.

## Privacy findings

- No selected PNG semantic artifact contains `Recovery key` or `Client sign-in`; a text scan of the captured JSON semantic artifacts found neither string. The phrases appear in this review/report only as negative privacy checks.
- The owner-PIN images show the owner unlock page alone. No older-data page is beside it or beneath it.
- The owner-PIN images contain only the ordinary owner-unlock controls (`PIN`, `Forgot PIN?`, `Not you? Sign out`); they do not show `Client sign-in`.
- No recovery-key step appears in the selected PNGs, reviewed GIF contact sheets, or reviewed MP4 contact sheets.
- No bare setup page appears in the selected PNGs, reviewed GIF contact sheets, or reviewed MP4 contact sheets.
- `macos-first-run.png` is the allowed first-run question itself: `Who will use eBIRForms on this computer?`
- The account email is masked/invented mock data (`ac•••@example.com`), and all taxpayer/TIN values are invented demo data.
