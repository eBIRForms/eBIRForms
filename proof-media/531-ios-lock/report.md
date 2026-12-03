# issue #531 iPhone/iPad simulator lock proof at 30e95c1a

Mock-account mode only; invented owner/account/PINs; no production server/relay/BIR. Starting state on each device was the ordinary unlocked frame (`frame` in the gpui tree).

| device | cycle | verdict | key evidence |
|---|---|---|---|
| iphone | background then return | GREEN: owner PIN lock page was the first agent-visible surface; no unlocked frame in the immediate tree | `iphone/bg-after-return.png`, `iphone/bg-immediate.tree.json`, `iphone/bg-video.mov` |
| iphone | lock screen then unlock | GREEN: owner PIN lock page was the first agent-visible surface; no unlocked frame in the immediate tree | `iphone/screenlock-after-unlock.png`, `iphone/screenlock-immediate.tree.json`, `iphone/screenlock-video.mov` |
| ipad | background then return | GREEN: owner PIN lock page was the first agent-visible surface; no unlocked frame in the immediate tree | `ipad/bg-after-return.png`, `ipad/bg-immediate.tree.json`, `ipad/bg-video.mov` |
| ipad | lock screen then unlock | GREEN: owner PIN lock page was the first agent-visible surface; no unlocked frame in the immediate tree | `ipad/screenlock-after-unlock.png`, `ipad/screenlock-immediate.tree.json`, `ipad/screenlock-video.mov` |

Lifecycle note: NSH iOS maps `UISceneDidEnterBackgroundNotification`/`UIApplicationDidEnterBackgroundNotification` to `background`, and `willDeactivate`/foregrounding notifications to `inactive` (`nsh-platform-ios/src/surface.rs`). Since `wakeCount()` is documented/implemented as system sleep wake on desktop platforms, the observed screen-lock locking is consistent with iOS screen lock reaching `background`, not with the false `inactive` branch. No source edit was made.

Control notes: one simulator was booted at a time. Device > Lock and Device > Home were used for the system lock/wake, and a real upward mouse swipe unlocked the lock screen. The mock-account sign-in code is sequential: iPhone used the first mock code and iPad the next one.
