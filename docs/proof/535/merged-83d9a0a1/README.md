# #535 merged-tree biometric proof

Tree: `83d9a0a1bfe19e6d4edd8feedc1757f3debb2a3c`, built locally as
`origin/test/linux-windows/batch-1040` (`62e82f8b`) + `pull/1076/head` (`3a52dcc6`) +
`pull/1027/head` (`74409538`) + `pull/1113/head` (`02d4c3bd`) + `pull/1114/head` (`eb01b900`) +
`pull/1112/head` (`fb32aaba`) + `pull/1115/head` (`6654fe69`) + `pull/1116/head` (`bca50c52`), in that order.

Environment: mock accounts on loopback, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`; no live filing path.

| platform | result | proof |
| --- | --- | --- |
| iPhone 17 Pro simulator, iOS 26.5 | 5 of 5 passes | `iphone/run1` through `iphone/run5`; run 1 has `visual/positive.mp4` and key frames |
| iPad Pro 11-inch (3rd generation) simulator, iOS 26.5 | 5 of 5 passes | `ipad/run1` through `ipad/run5`; run 1 has `visual/positive.mp4` and key frames |
| macOS, Touch ID hardware present but no finger enrolled | boundary proof passed once | `macos/report.md` and `macos/lock-no-biometric/` |

The passing iOS recipe proves: the first-setup Face ID offer appears; Face ID can be enabled in Settings > Security; Lock shows `lock-biometric`; matching Face ID unlocks; turning the Settings switch off hides `lock-biometric` while the PIN fallback remains.

The macOS boundary recipe proves the unenrolled-finger fallback: no biometric offer or `lock-biometric` control appears, and the owner PIN lock remains visible.
