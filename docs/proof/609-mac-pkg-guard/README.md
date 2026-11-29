# Driven by hexuria/buwiz-forms#609: Agent-upload guard proven on real Mac .pkg files

Base: `origin/main` at `8372370ddec24094b58d37b85845b2d37f88dfad` (`NSH_PINNED_REF` `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`; `nsh 0.6.1 (8c78cfd)`; `../nsh` at the same pin). Both packages were universal Mac App Store packages made by the justfile recipe, with no Apple certificate, keychain, installer signing, notarization, upload, or `testflight-upload` run. The apps were ad-hoc signed; the `.pkg` files were unsigned.

## Package commands

Plain store build, build 609001:

```sh
env -u CODESIGN_IDENTITY -u INSTALLER_IDENTITY -u GOOGLE_CLIENT_ID -u GOOGLE_CLIENT_SECRET \
  BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 \
  BUILD_NUMBER=609001 CARGO_TARGET_DIR=/Users/devin/build-609-target \
  just _package-mac-appstore
```

Agent build, build 609002:

```sh
env -u CODESIGN_IDENTITY -u INSTALLER_IDENTITY -u GOOGLE_CLIENT_ID -u GOOGLE_CLIENT_SECRET \
  BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 \
  BUILD_NUMBER=609002 CARGO_TARGET_DIR=/Users/devin/build-609-target \
  just _package-mac-appstore --agent
```

Each recipe exited 0. Each `.pkg` was copied aside under the names `plain.pkg` and `agent.pkg`; those binaries are not committed.

## Positive control

The plain `.app` was copied, its entitlements were edited only to add `com.apple.security.network.server` = true, it was ad-hoc re-signed with those entitlements, and `productbuild --component ... /Applications` wrapped it as `control.pkg`. Its provenance file remained the plain build's `agent=0` provenance, so refusal of this package isolates the entitlement sign.

## Guard commands

The guard was invoked directly on each `.pkg`, so it used the same artifact-reading path as `testflight-upload`: `pkgutil --expand-full`, then the packaged app's Info.plist, executable, and signed entitlements:

```sh
python3 scripts/agent_upload_guard.py check mac /Users/devin/build-609-artifacts/plain.pkg --provenance /Users/devin/build-609-artifacts/plain.provenance.txt
python3 scripts/agent_upload_guard.py check mac /Users/devin/build-609-artifacts/agent.pkg --provenance /Users/devin/build-609-artifacts/agent.provenance.txt
python3 scripts/agent_upload_guard.py check mac /Users/devin/build-609-artifacts/control.pkg --provenance /Users/devin/build-609-artifacts/control.provenance.txt
```

## Results

| Case | Exit | Result |
|---|---:|---|
| plain store `.pkg` | 0 | PASS: `OK plain.pkg: not an agent build.` |
| agent `.pkg` | 1 | REFUSED, naming all four signs: `NSHAgentBuild`, `snapshot_compact`, `com.apple.security.network.server` without `STORE_GMAIL=1`, and `agent=1` provenance |
| positive-control `.pkg` | 1 | REFUSED on `com.apple.security.network.server` without `STORE_GMAIL=1` |

Exact outputs and exit codes are in `guard-plain.txt`, `guard-agent.txt`, and `guard-control.txt`.

## Signed entitlements

The signed entitlements read from each app are committed here:

- `plain.signed.entitlements.plist` — sandbox, user-selected file access, network client, print; no network server.
- `agent.signed.entitlements.plist` — the same plus `com.apple.security.network.server`.
- `control.signed.entitlements.plist` — the plain set plus only the added `com.apple.security.network.server` positive-control key.

`plain.provenance.txt` and `agent.provenance.txt` are the provenance files written beside the packages by the recipe. No package binaries are committed.
