# NSH 0.8.0 Windows after measurement

App: `kit/nsh-080-dry-run` at `24ae8e1c21b10fa49fddb5b3566ce19e37876858`. Kit CLI: `nsh 0.8.0+hexuria.1 (fc94695)`. Nominal kit source: `fc94695ccd0ef18cb93ed7e6b89d59ea9bc9ee1f`. Host: Windows Server 2022 Standard build 20348, `IddSampleDriver Device`, Intel Xeon Platinum 8559C, 8 logical processors.

The measured binary is not a pure unchanged dry-run binary: to link the Windows agent plug, nine dev-surface/testing source files in the disposable kit copy were advanced to their exact `9d14edd68d4d1a99d1b662603168894f38475d6d` versions, and the plug used `hexuria/nsh-gpui-agent` PR #46 head `9cabf26a8e71da07f9d95b70c5887c938aa1b42f`. Those files are the Windows development-surface/testing pieces needed by the plug; the CLI remained the pinned `fc94695` build. `just nsh-check` still stops at the dry run's two known typecheck errors (`Menu.inGlobalMenu`, `Tray.available`), so the app was built with the documented `nsh build` path after that known failure.

## Method

The same local harness and counters as `baseline.md` were used: GPU is the sum of the process's engine utilization counters, process CPU is normalized by 8 logical processors, and working set is MiB. Each scenario ran three times for a nominal 60 seconds. The runner used mock accounts only, a scratch database, invented values, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, and `BIR_SFTP_DRY_RUN=1`; nothing went to the production relay or real BIR.

The visible inputs were driven through the gpui-agent recipes, not OS input injection. Typing used repeated `type` into `fp-frm2551Qv2018:telNo`; scrolling used alternating positive/negative deltas in the long 2551Q form; resize used a `MoveWindow` width/height sine loop every about 35 ms (about 970 calls per 60-second run); minimized used `ShowWindow(hwnd, SW_MINIMIZE)`; covered used maximised Notepad foregrounded over the app. `--fps` was deliberately absent from these primary runs because the kit ticker itself schedules frames; it is a separate supplemental probe below.

## Results

Cell order is `CPU mean/p95 %`; `GPU mean/p95 %`; `working-set mean/max MiB`.

| Scenario | Old pin `c47f05ef` | NSH 0.8.0 hybrid agent build |
|---|---:|---:|
| idle-home | 0.07/0.39; 0.00/0.00; 214/254 | 0.06/0.39; 0.01/0.00; 192/226 |
| typing-form | 0.38/1.75; 0.50/2.34; 219/254 | 0.32/1.17; 0.37/1.92; 198/233 |
| scrolling-form | 0.37/1.93; 1.51/7.84; 111/145 | 0.48/1.56; 1.95/7.35; 98/125 |
| resize-drag-loop | 5.33/6.42; 23.74/27.73; 127/146 | 5.10/6.56; 16.78/19.92; 106/117 |
| minimized | 0.08/0.58; 0.02/0.00; 104/112 | 0.07/0.39; 0.00/0.00; 73/77 |
| covered | 0.09/0.39; 0.09/0.09; 96/102 | 0.05/0.39; 0.00/0.00; 73/82 |

`--fps`/partial-redraw supplemental result: **not exposed through this app runner**. The pinned CLI help exposes `--fps` for Windows and documents once-a-second `nsh::fps` host readings with `-v`. A supplemental probe ran the app through `nsh -v run --target windows --fps`, drove a 20-second resize loop plus 20 seconds idle, then stopped the host so its output flushed; the evidence log contained no `fps ` line and therefore no usable partial-redraw figures. This is a measurement limitation of the dry-run runner path, not evidence that partial redraw itself is absent.

## Behaviour while minimised or covered

| Behaviour | Old pin | NSH 0.8.0 hybrid agent build |
|---|---|---|
| JS timer while minimised | Yes: countdown decreased 9 seconds over 9.25 minimised wall seconds | **Yes**: `4:27` before minimise, `4:19` during minimise, `4:17` after restore; 10 countdown seconds elapsed over 9.28 minimised wall seconds |
| Queued mock return leaves queue while minimised | Yes: `Queued` -> `Submitted`; loopback relay inbox held the expected 2551Q XML | **Yes**: `Queued` at 00:32:58 -> `Submitted` at 00:33:08 while minimised; loopback relay inbox held `2551Qv2018\11111111400000-2551Qv2018-122026Q3#e2e@example.com#.xml` |
| Agent `tree` while minimised | Empty tree (`ready: false`, no nodes) | **Yes, non-empty tree**: 3/3 minimized tree probes exited zero and contained the form tree/system text menu |
| Agent `press` while minimised | No: `the viewport is not laid out yet` | **Yes**: 3/3 minimized `fp-nav-0` presses exited zero with `delivered_unverified` |
| Agent `tree`/`press` while covered | Yes | **Yes**: 3/3 covered tree probes and 3/3 `fp-nav-0` presses succeeded |
| Win+L while minimised, then restore | Not driven | **Not driven**: unchanged safety limitation; this machine still has no known non-interactive unlock credential |

Queue-driver caveat: the positive queue evidence above is from the first queue probe. Repeats exposed local harness-suite defects rather than app behaviour: the first sign-in is an optional transition step that intentionally fails on a fresh no-taxpayer setup, one repeat then flaked before `nav-home`, and the original queue recipe relied on implicit scrolling. The recipe was locally corrected with an explicit `scroll form-scroll --dy 500` step, but a clean end-to-end repeat did not complete before this report.

## What 0.8.0 changed

| Check | Result |
|---|---|
| Resize lag/black borders | GPU use fell from about 24% to about 17% mean at nearly the same CPU use. No internal black border is visible in the after screenshots or recording. The window still repaints continuously under the synthetic resize loop; this is not a zero-cost resize. |
| Typing/scrolling | Typing is slightly lower CPU/GPU. Scrolling is slightly higher mean CPU/GPU but lower peak CPU/GPU; treat this as roughly unchanged within this noisy one-process external measurement. |
| Minimised/covered cost | Already near zero at the old pin and still near zero on 0.8.0; no measurable regression. |
| Minimised agent surface | Materially better: the old pin returned an empty tree and could not press; the hybrid 0.8.0 agent build returns a non-empty tree and accepts presses while minimised. |
| IME candidate position | Not driven: only the US keyboard layout (`00000409`) is installed; no IME is installed. |
| Fast sign-in code-box typing | No failure observed: repeated mock sign-in recipes typed the code boxes and reached the home/setup boundary during the harness runs. No separate IME-style composition test was possible. |

## Resize evidence

Before stills from the committed baseline:

![old-pin resize mid](resize-mid.png)

After 0.8.0 stills:

![0.8.0 resize mid](resize-after-080-mid.png)

![0.8.0 resize end](resize-after-080-end.png)

Comparison GIF (old-pin committed still, then/beside the 0.8.0 recording frames):

![before-after resize comparison](resize-before-after.gif)

MP4s are on the never-merge media branch [`proof-media/nsh-080-windows`](https://github.com/eBIRForms/eBIRForms/tree/proof-media/nsh-080-windows/docs/proof/nsh-080/windows/media): `nsh080-resize-after.mp4` and `nsh080-resize-comparison.mp4`.

**Evidence gap:** the old-pin resize MP4 was not recorded before the old-pin build folder was deleted with owner authorization. The conductor ordered that the old pin not be rebuilt, so the comparison uses the committed before stills and numbers. This gap is also documented in the media branch README.

## Honest conclusion

The clearest improvement is resize GPU use: about 24% mean at the old pin versus about 17% on 0.8.0, with CPU essentially unchanged and no visible black border. Idle, minimised and covered were already near zero and remain near zero, so 0.8.0 does not show a large additional win there in this setup. Typing is slightly cheaper, scrolling is mixed enough to call unchanged, and working-set numbers are lower but affected by Windows trimming. The largest functional change is the minimised agent surface, which now exposes a non-empty tree and accepts presses in this hybrid agent build. Nothing measured was clearly worse, but the result is not a pure unmodified dry-run binary because the Windows agent required the dev-surface hybrid described above, and the queue repeat plus FPS probe limitations are stated explicitly rather than hidden.
