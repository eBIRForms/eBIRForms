# #1043 owner-return handoff proof

macOS mock-account driver proof. Before, the same `owner-return-handoff` recipe typed the first correct owner PIN in a client session and stopped at the visible `Wrong PIN` state (`before-owner-return-receipt.json`, step `s7`). After the fix the same recipe passed 9/9: the first correct owner PIN opened the owner frame directly, `owner-lock-error` stayed absent, and the owner taxpayer row was visible (`after-owner-return-receipt.json`).

The full recording and GIF are on the never-merge `proof-media/1043` branch; this directory carries the PNGs and receipts required on the pull request.
