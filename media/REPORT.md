# job570-fix final-head validation — merge head 4e410e190

Validated exact merge head `4e410e190bbbb5ce752d45ed448cf04b6c7c64f2`, containing real `origin/main` `514455be0b538a5560bcd8aa9ee8ed403d5dbed9`. Diff vs `origin/main` is exactly two insertions: the tax-year `scroll main-scroll --dy 300` and the one-line `FormPage.tsx` Scroll `marginBottom` clearance. `store-ios-fill-form.json` and `store-ios-06-print.json` are byte-for-byte HEAD/origin.

Command: `just e2e ios store-shots-ios --accounts mock --reply-timeout-ms 15000 --out <evidence>` with mock loopback accounts, scratch simulator state, no keychain, dry-run SFTP, no production services, and no Queue/Send/Submit.

## Results

| run | suite | in-repo #1088 checker |
|---|---:|---:|
| iPhone 17 Pro Max light, iOS 26.5 | 14 pass / 0 fail | rc=0 |
| iPhone 17 Pro Max dark, iOS 26.5 | 14 pass / 0 fail | rc=0 |
| iPad Pro 13-inch (M5) light, iOS 26.5 | 14 pass / 0 fail | rc=0 |

Print `s1` timings: iPhone light 10514 ms; iPhone dark 7861 ms; iPad light 5691 ms. Default 8000 ms remains insufficient/flaky: iPhone light exceeded it by more than 2.5 seconds at this head, while dark happened to finish just under it.

## Visual result

Every generated PNG in the three final evidence folders was inspected through contact sheets; filled-form captures and before/after composites were inspected at larger scale. No input/control is visible behind the bottom pill in form-filled on iPhone light, iPhone dark, or iPad light. Rows and amounts remain meaningfully framed. No old logo, keyboard in capture, stale filter, toast, wrong framing, floating artifact, clipped primary content, or dark-mode contrast failure was found.

Fresh before/after composites at this merge head were produced by temporarily removing only the margin line, running the same suite, and restoring the line. Diagnostic before folders are `iphone-light-before-final` and `ipad-light-before-final`.

## Artifacts

- `iphone-form-before-after.png`, `ipad-form-before-after.png`
- `iphone-light-contact.png`, `iphone-dark-contact.png`, `ipad-light-contact.png`
- `ipad-store-shots-proof.mp4` (about 55 seconds)
- `evidence-final/iphone-light-final/`, `evidence-final/iphone-dark-final/`, `evidence-final/ipad-light-final/`
- diagnostic before evidence in `evidence-final/*-before-final/`
- logs/checker output in `logs/`

Nothing committed or pushed.
