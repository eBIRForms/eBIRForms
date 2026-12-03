# #1043 before evidence

macOS proof at app commit `5784cf39f3e20d9c6f215b1e3a8ddbd949f0c691`, mock accounts, scratch rooms, dry-run/no-keychain. The app binary is main; `runner-proof-only.patch` is harness-only proof plumbing that lets mock recipes key invented digits into the client/owner PIN cells and cross the taxpayer sign-in boundary. It is not the product fix.

Result: after the client session, the owner's first correct PIN is answered **Wrong PIN**; the second identical correct entry opens the room. The false first correct answer does **not** count as a failure toward the wait: five later wrong PINs still show no wait, and the sixth starts `Try again in 1:00`.
