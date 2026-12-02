# Windows baseline at the old NSH pin

Date: 2026-12-02. App commit `4c636c8f49cc083f017e7bd9817d25e6f1c2e84d` (`origin/main`). Kit pin `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` (hexuria/nsh `buwiz-next`, NSH 0.6.1). Windows build 20348. GPU model `IddSampleDriver Device`. 8 logical processors. `--accounts mock` only; no production sign-in, production relay or real BIR.

## Measurement method

The pinned kit has no `--fps` flag or performance-monitor hook in `nsh run --help` / the kit Windows development documentation, so measurement was external. The harness launched the committed e2e runner in mock-account mode, left the debug app running locally, and sampled once per second with:

```powershell
typeperf "\GPU Engine(pid_<pid>*)\Utilization Percentage" "\Process(<instance>)\% Processor Time" "\Process(<instance>)\Working Set" -si 1 -o perf.csv
```

GPU is the sum of the process's engine utilization counters; process CPU is normalized by 8 logical processors; working set is MiB. Each scenario ran three times for a nominal 60 seconds. Covered runs are slightly longer because the same harness also performed the agent probe inside the window. The launcher command shape was:

```powershell
python scripts/e2e windows perf-park --accounts mock --reply-timeout-ms 7200000
```

The temporary harness/recipes were local-only and are not part of this commit. The app used a scratch rooms database and invented e2e taxpayer values. Idle was measured in the first invocation of the same harness and the other scenarios in the immediately following invocation after a harness navigation correction; the binary, commit, pin, window state sequence and counter method were unchanged.

Scenario drivers: idle home = no input; typing = repeated `type` into `fp-frm2551Qv2018:telNo`; scrolling = alternating positive/negative scroll deltas in the long 2551Q form; resize = `MoveWindow` width/height sine loop every about 35 ms (about 1,700 calls per run); minimised = `ShowWindow(hwnd, SW_MINIMIZE)`; covered = maximised Notepad foregrounded over the app.

## CPU, GPU and memory

| scenario | run | samples | CPU mean % | CPU p95 % | GPU mean % | GPU p95 % | WS mean MiB | WS max MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| idle-home | 1 | 59 | 0.08 | 0.39 | 0.00 | 0.00 | 252.5 | 253.9 |
| idle-home | 2 | 59 | 0.08 | 0.39 | 0.00 | 0.00 | 232.9 | 253.9 |
| idle-home | 3 | 59 | 0.05 | 0.20 | 0.00 | 0.00 | 155.9 | 191.3 |
| typing-form | 1 | 60 | 0.54 | 1.75 | 0.74 | 2.34 | 253.0 | 254.0 |
| typing-form | 2 | 60 | 0.32 | 1.56 | 0.39 | 2.20 | 235.0 | 254.0 |
| typing-form | 3 | 60 | 0.27 | 1.33 | 0.36 | 1.52 | 168.9 | 201.6 |
| scrolling-form | 1 | 60 | 0.38 | 1.75 | 1.49 | 7.84 | 121.4 | 144.8 |
| scrolling-form | 2 | 60 | 0.36 | 1.93 | 1.52 | 7.84 | 105.4 | 106.7 |
| scrolling-form | 3 | 60 | 0.37 | 1.56 | 1.52 | 7.76 | 100.4 | 105.2 |
| resize-drag-loop | 1 | 60 | 5.31 | 6.39 | 23.96 | 26.41 | 130.0 | 145.8 |
| resize-drag-loop | 2 | 60 | 5.18 | 6.04 | 23.55 | 26.61 | 134.8 | 144.8 |
| resize-drag-loop | 3 | 60 | 5.50 | 6.42 | 23.72 | 27.73 | 115.4 | 132.4 |
| minimized | 1 | 60 | 0.11 | 0.58 | 0.07 | 0.00 | 109.4 | 109.8 |
| minimized | 2 | 60 | 0.07 | 0.58 | 0.00 | 0.00 | 106.7 | 112.4 |
| minimized | 3 | 60 | 0.06 | 0.20 | 0.00 | 0.00 | 96.2 | 103.1 |
| covered | 1 | 64 | 0.13 | 0.39 | 0.24 | 0.09 | 100.4 | 102.2 |
| covered | 2 | 63 | 0.06 | 0.20 | 0.01 | 0.00 | 100.9 | 102.4 |
| covered | 3 | 63 | 0.09 | 0.39 | 0.01 | 0.00 | 87.0 | 94.2 |

The dominant result is resize: continuous edge dragging costs about 5.3% CPU and 24% GPU on this virtual display driver, versus near-zero idle/hidden use. Minimised and covered windows are already near zero on both CPU and GPU in these 60-second samples. Working-set decreases across consecutive scenarios are Windows working-set trimming/cache effects, not evidence of memory being freed deterministically by the app.

## Resize appearance

![resize during drag loop](resize-mid.png)

![resize after drag loop](resize-after.png)

No black border is visible in either capture; the form remains painted while the window size is changed. A still capture cannot measure frame-by-frame temporal lag, but the resize loop itself is quantified above and the visible content tracked the changing window size in both captures.

## Behaviour while minimised or covered

| question | old-pin answer | evidence |
|---|---|---|
| Does a JS timer keep firing while minimised? | **Yes** | Sign-in resend countdown was `4:25` before minimise and `4:16` after restore; wall time minimised before the restore snapshot was 9.25 seconds and the countdown decreased by 9 seconds. |
| Can the agent answer `tree` while minimised? | **Partially** | `tree replies 3/3; press success 0/3; first result: error: the viewport is not laid out yet`. The reply is a valid protocol answer but its tree is empty (`ready: false`, `nodes: []`). |
| Can the agent `press` while minimised? | **No** | All three minimized probes exited nonzero with `the viewport is not laid out yet`. |
| Can the agent answer `tree`/`press` while covered? | **Yes** | Tree replies 3/3; press success 3/3. The covered snapshots contain the full form tree and `fp-nav-0` presses returned `delivered_unverified`. |
| Does a queued return leave the queue through the loopback relay while minimised? | **Yes** | The scratch database status while minimised moved from `Queued` at 13:29:45 to `Submitted` at 13:29:55; the loopback relay inbox held `2551Qv2018/11111111400000-2551Qv2018-122026Q3#e2e@example.com#.xml` (947 bytes, SHA-256 validated). The mock relay deliberately delayed acceptance by 10 seconds so the window was already minimised before completion. |
| Win+L while minimised, then restore | **Not safely runtime-tested** | This machine has no known non-interactive unlock credential, and the job forbids typing/printing passwords. Locking the only console session risked leaving the build machine unusable, so no lock was performed. |

Queue-test relay note: the Rust `mock_relay` binary was attempted first, but its fresh feature build stalled in the `openssl-sys` build script with only about 5 GB disk free. The queue evidence therefore uses a loopback-only Python implementation of the same `/v1/health` and `/v1/submissions` protocol, including SHA-256 validation and inbox/receipt writes. Nothing was forwarded beyond loopback.

Timer evidence file: `timer-result.json` in the local harness output; the exact labels and minimized empty-tree response are reproduced above. Agent-probe evidence is in the measurement harness `actions.json` excerpts.

## Interpretation cautions

The virtual GPU is an indirect-display sample driver, so GPU percentages are machine-relative rather than hardware-general. CPU percentages are one process normalized across all 8 logical processors. The agent's minimized empty tree means UI-state evidence cannot be read directly while minimized; the timer result is therefore proven by comparing the visible countdown before minimize and after restore.
