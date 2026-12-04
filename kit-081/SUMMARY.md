# Windows NSH 0.8.1 kit proof

Branches: 0.8.0 app `c7054724` + kit `a6cb1428`; 0.8.1 app `6cad688358e9a07027acc9a4b0d3410503dcf14e` + kit `719b9861a1e5ad38f03cb7a819d74ea0ec6a0fad` / plug `9f0805466e38cc19ffe2c7f220734a51c311af74`. Windows, mock accounts, driven runs without `BIR_AUTH_BYPASS`.

| area | 0.8.0 | 0.8.1 | same / better / worse |
|---|---|---|---|
| compile/link | pass (driven build) | `just nsh-check` rc 0; `nsh build` rc 0 | same |
| screen tests | only the differing file rerun | 257 run / 256 pass / 1 fail | same |
| `shell/accountValidationTyping.test.ts` | fail rc 1: no pressable `id:fp-frm2551Qv2018:txt15` | same failure and same on-screen semantic tree | same |
| launch/sign-in/Home | pass | pass in every required suite | same |
| `lock-no-biometric` | not rerun (no failure to attribute) | 2/2 pass | same |
| `second-account` | not rerun (no failure to attribute) | 10/10 pass | same |
| `sign-out-mock` | not rerun (no failure to attribute) | 2/2 pass; confirmation modal accepted | same |
| `legacy-unlock-one-pin` | not rerun (no failure to attribute) | 2/2 pass | same |
| `client-handoff` | fail: `sign-up` skipped (no desktop variant), then `profile.save requires args.name` | identical failure | same |
| fast TIN burst | `auth-tin` never reached; legacy unlock page shown instead | identical failure before digits are typed | same |
| PIN/menu/resize visual probe | not rerun | PIN sign-in passed; menu opened; viewport 1280x800 -> 700x800 -> 420x900 -> 1280x800 all passed with screenshots | same |
| warm full smoke wall time | 133.139 s, 14/14 pass | 120.596 s, 14/14 pass | better by 12.543 s (9.4%) |

Performance note: the proof page's usable Windows measure found here is the full smoke wall time. No frame-time, tray-memory, or resize-lag harness is defined on the page, so none was invented. The first 0.8.1 smoke timing of 175.586 s included a one-time rebuild and is retained but not used for the comparison; the warm rerun above is the comparable number.

Screen failure detail: both sides report `no pressable view matches id:fp-frm2551Qv2018:txt15` while the semantic screen contains `input:fp-frm2551Qv2018:txt15`.

Not covered as a kit regression: the physical system-tray click is outside gpui-agent's window plane. In-window menus, the hide/tray-related desktop logic in the passing screen tests, and the real-window resize/menu/modal paths above were exercised; no tray-specific difference was observed.
