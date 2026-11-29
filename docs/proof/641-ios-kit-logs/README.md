# iOS kit log masking proof

Invented values only. Device: iPhone 17 Pro Simulator, iOS 26.5. Every process ran with `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1` as `SIMCTL_CHILD_*`; no database path was named and nothing was queued or sent.

The probe is the release runner started as a copy named `nsh-ios-app-describe` in a folder whose path carries the invented TIN `123-456-789-000` and the positive control `POSITIVE-CONTROL`. With no sibling `nsh/bundle.nshc`, the kit's own startup code logs its bundle-read error. The `-describe` name uses the app's existing registration escape so the unmediated before control lets the kit's unified logger own the `log` facade. On exact `main`, the normal registration already sends kit records to the app's masked daily file, so the defect this proof isolates is loss of masked unified-log routing rather than an unmasked normal-main line.

Before (`8372370ddec24094b58d37b85845b2d37f88dfad`, control registration suppressed):

```text
2026-11-29 06:30:20.305 E  nsh-ios-app-describe[6980:8de47] [nsh-ios-app-describe:nsh_ios_app] cannot read the app bundle in /private/tmp/probe-123-456-789-000-POSITIVE-CONTROL/nsh: No such file or directory (os error 2)
```

After (`56bc1ceb942132b393c26b9d9c295b727aebce35`, final head, same probe):

```text
2026-11-29 07:03:57.080 E  nsh-ios-app-describe[74765:ef214] [nsh-ios-app-describe:nsh_ios_app] cannot read the app bundle in /private/tmp/probe-***-***-789-000-POSITIVE-CONTROL/nsh: No such file or directory (os error 2)
```

The before line carries the whole invented TIN; the after line masks it as `***-***-789-000` while preserving `POSITIVE-CONTROL`. Raw captures are in `before-log-show.txt` and `after-log-show.txt`.
