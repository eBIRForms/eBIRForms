# batch12-pre2 Linux driven matrix — machine 2 of 3

Tree: b64af2d3d639b502124671b6d1462bc6ceaf17ae (verified `git rev-parse origin/rehearse/batch12-pre2^{tree}` = bcacf26183c85c052eb872d767eb69d19efe96e5 before building). Narrow Linux in the container, gpui-agent, mock accounts, no auth bypass, three rounds each, fresh runner-made state per round.

| suite | round | result | exit |
|---|---|---|---|
| legacy-unlock-one-pin | 1 | 3 pass | 0 |
| legacy-unlock-one-pin | 2 | 3 pass | 0 |
| legacy-unlock-one-pin | 3 | 3 pass | 0 |
| legacy-v020-lock | 1 | 3 pass | 0 |
| legacy-v020-lock | 2 | 3 pass | 0 |
| legacy-v020-lock | 3 | 3 pass | 0 |
| legacy-v020-computer | 1 | 1 fail, 1 pass | 1 |
| legacy-v020-computer | 2 | 1 fail, 1 pass | 1 |
| legacy-v020-computer | 3 | 1 fail, 1 pass | 1 |
| lock-forgot-mock | 1 | 3 pass | 0 |
| lock-forgot-mock | 2 | 3 pass | 0 |
| lock-forgot-mock | 3 | 3 pass | 0 |

## legacy-v020-computer: structural on Linux, counts for nothing

The recipe's first step waits for `legacy-unlock-computer` — the "Use this computer's login" button. That button renders only when the host offers the computer-login route, and `mac_login_available()` (crates/bir-app-api/src/bir_module.rs:2572) is `cfg!(any(target_os = "macos", target_os = "windows"))` — false on Linux by construction, on this tree, on main, on any tree. The failure tree (v020-computer-failure-tree.json) shows the Linux legacy-unlock page exactly as designed: Old PIN, Recovery key, "Not mine", no computer-login button. The suite is the macOS (and Windows) computer-login proof; it has no linux variant and cannot have one. This is not a regression and not caused by the batch: the same wait would time out on real main 22606dda for the same structural reason.

## the step-6 checkpoint grep

"the step-6 checkpoint was busy" appears in NO app log of the 12 rounds (the string exists in crates/bir-core/src/legacy_claim/mod.rs:1719; zero occurrences across all 12 app.log files).
