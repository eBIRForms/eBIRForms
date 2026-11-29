driver: gpui-agent-cli 0.5.0

# iOS kit log masking proof

App commit `a9d1fb1b459593bb30392b4b4172e3d18137cba0`; `nsh --version` was `nsh 0.6.1 (8c78cfd)`; sibling `../nsh` was `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`. Device: iPhone 17 Pro Simulator (`6B2C0319-B6C6-44D2-83D6-A2692B109D62`, iOS 26.5). This was the real development host `com.longbridge.nsh.host`, not the `-describe` binary.

Invented values only, in a scratch database created and removed by the e2e runner. The app ran with `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1` as `SIMCTL_CHILD_*`; nothing was queued or sent. Because the mandated invented root `123456789` fails the official TIN check digit, the proof also set the debug-only escape `SIMCTL_CHILD_EBIR_RELAXED_VALIDATION=1`; every other validation still ran.

## Registration

`registration-suite.json` ran `registration-recipe.json` through gpui-agent. The recipe typed `123-456-789-000` and `INVENTED NAME PR727` character by character through gpui-agent `type` steps; no `simctl` tap or OS input step was used. The registration control is the app's nine-digit TIN-root control, so the typed root retained by the form was `123456789`; the typed branch digits are outside that control's length. The recipe selected ZIP `1000` and RDO `040`, pressed `Create taxpayer`, then passed `wait_until tp-page-forms` and `assert tp-tabs`.

Result: `sign-up` passed in 28075 ms. See `e2e-report.md`, `e2e-report.json`, `registration-receipt.json`, `registration-recording.mp4`, and the numbered screenshots. `app-build.log` records the exact app, NSH, tool, Cargo and target folder used for the simulator build.

## Unified-log capture

After the registration run, the positive control launched the same installed host with these invented unknown arguments (`positive-control-input.txt`):

```text
unknown argument proof-123-456-789-000-POSITIVE-HYPHEN
unknown argument proof-1234567890000-POSITIVE-COMPACT
```

The unified log was read with:

```sh
xcrun simctl spawn booted log show --last 20m --predicate 'process == "nsh-ios-host"' --style compact
xcrun simctl spawn booted log show --last 20m --predicate 'subsystem == "com.longbridge.nsh.host"' --style compact
```

The corresponding unified-log lines (`unified-log-excerpt.txt`) are masked:

```text
2026-11-29 09:35:00.682 Df nsh-ios-host[52536:98f4a] [com.longbridge.nsh.host:nsh_ios_host] WARN unknown argument proof-***-***-789-000-POSITIVE-HYPHEN
2026-11-29 09:35:00.683 Df nsh-ios-host[52536:98f4a] [com.longbridge.nsh.host:nsh_ios_host] WARN unknown argument proof-***-***-789-0000-POSITIVE-COMPACT
```

`unified-log-scan.txt` scans the whole 25,833-line process capture. It found zero lines containing `123-456-789-000`, `123-456-789`, `1234567890000`, `123456789`, `INVENTED NAME PR727`, or `1 INVENTED STREET PR727`, while the positive-control labels and masked TIN forms were present.
