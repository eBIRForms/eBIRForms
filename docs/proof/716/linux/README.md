driver: gpui-agent-cli 0.5.0

# Proof of #716 on Linux — a first pass, as written

- commit proved: d8e2d2e27b8c0f2043d583614d39135cd2e63801 (feat/nsh-print-preview), nothing else built or run
- date: 2026-12-11
- distribution: Ubuntu 22.04.5 LTS (x86_64); the builds and the windows ran in the repository's Ubuntu 24.04 build image with the host's X display, the way scripts/setup-linux-nsh.sh arranges it. No xvfb: the machine has a display, so the CI xvfb wrapper did not apply. The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only. BIR_AUTH_BYPASS, BUWIZ_NO_KEYCHAIN, EBIR_TEST_ENV and BIR_SFTP_DRY_RUN were exported exactly as the workflow's job environment sets them; nothing in the repository was changed.

## Step 1 — cargo test --locked --manifest-path nsh/Cargo.toml sheetdoc

5 passed, 0 failed, 1 ignored (192 filtered out), as expected.

## Step 2 — the real-window shot tests (from nsh/, dbus-run-session, target linux)

| test | result |
|---|---|
| shots/nshhtml.test.tsx | 2 passed, 0 failed (wide-light, wide-dark; the narrow looks are filtered out by the test) |
| shots/print.test.tsx | 0 passed, 2 failed |

print.test.tsx fails both looks at shots/print.test.tsx:57: `expect(app.texts()).toContain("page loads: 1")` — after the edit in Item 17 follows into the open preview (the revision does bump to 2), the screen reads **"page loads: 2"**. Everything before that step ran; the pictures up to `-edited` were written. No workaround tried.

## Step 3 — the recipes, as written

`just e2e check` of all four suites: 0 problems each (p718-suite 2 recipes, p716-suite 5, p716-other-suite 2, p716-video-suite 2).

| suite | recipes | result |
|---|---|---|
| p718-suite | setup-2551q, proof | 2 pass (twice, identical) |
| p716-suite | setup-2551q pass; toolbar-and-keys FAIL; form-guide, outline, info not run | 1 fail |
| p716-other-suite | setup-other-form, other-form | 2 pass (twice, identical) |

First failing step of p716-suite: recipe **toolbar-and-keys**, step **key-100** — the driver's exact error: **"node 2120 cannot receive native focus"**. The zoom buttons before it (fit, 100%, 120%, 80%) all worked; the failure is the first preview KEY press. What the app showed: `p716-key100-failure.png` — the preview window fully drawn on the canvas at 100%, the sheet correct; nothing visibly wrong. The focus refusal is invisible.

## The three Linux questions

(a) **screenshot_unavailable: not seen.** Every screenshot step of every recipe passed and wrote a true PNG of the window. One environment fact: the windows live in the build container, so the driver writes the PNGs to the container's own /tmp/gpui-agent-screenshots and they die with it unless copied out during the run; the copies here are those files, byte for byte.

(b) **The window does not open 420 points wide here.** The accessibility tree at the failure shows the main window's frame at 1412x871 points (a 1440x900 window) with the desktop layout; the same tree's print preview is a second window.

(c) **The print preview is a window of its own: yes.** 940x1100 points, with the icon toolbar and the Form guide switch (print-form-guide) at the top right — see any of the preview pictures. For a form other than 2551Q (1701Q) the switch is not there, as the suite expects.

## What each picture shows

Step 2, the shot tests (wide only; light and dark):

- `nshhtml-wide-*-form.png` — the 2551Q form page in the main window before printing.
- `nshhtml-wide-*-preview.png` — the sheet on the native canvas at fit width.
- `nshhtml-wide-*-100.png` — the sheet at 100%.
- `nshhtml-wide-*-page2.png` — the sheet scrolled to page 2.
- `nshhtml-wide-*-top.png` — settled back at the top.
- `print-wide-*-form.png` / `-preview.png` / `-guide-toolbar.png` — form, preview, and the toolbar with the Form guide switched on.
- `print-wide-*-form-with-preview.png` — the main window keeps its own layout beside the preview.
- `print-wide-*-edited.png` — the Item 17 edit followed into the open preview (revision 2). The `-100`, `-saved` and later pictures do not exist: the test failed before them.

Step 3, the recipes:

- `p718-fit-light.png`, `p718-100-light.png`, `p718-fit-dark.png`, `p718-100-dark.png` — p718-suite's own shots of the canvas preview, fit and 100%, light and dark.
- `p716-toolbar-canvas-fit.png`, `p716-toolbar-canvas-100.png`, `p716-toolbar-buttons-120.png` — the toolbar-and-keys shots before the key step failed.
- `p716-key100-failure.png` — the runner's failure capture at key-100.
- `other-form-fit.png`, `other-form-100.png`, `other-form-110.png` — the 1701Q preview: today's drawn sheet under the new toolbar, no Form guide switch.

The receipts are the runner's report.json of each suite, with the machine's home path scrubbed (the repository refuses home paths in tracked files). No video in this folder.
