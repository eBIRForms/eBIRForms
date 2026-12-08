# Versions and build numbers

One version number names a release everywhere: the downloads, the Mac App Store, the App Store for iPhone and iPad,
the Microsoft Store and Google Play. This page says where that number lives, what each store adds to it, and how to raise
it in one step.

## The two numbers

| Number | Looks like | Where it lives | Who changes it |
| --- | --- | --- | --- |
| Version | `1.0.0` | `nsh/nsh.json` (`version`), the workspace `Cargo.toml`, `nsh/Cargo.toml`, `crates/bir-print/Cargo.toml`, and the lock files | `scripts/set_release_version.py`, never by hand |
| Apple build number | `27` | Nowhere in the repository for a store build: `just app`, `just ios-appstore` and `just play-bundle` ask App Store Connect for the highest build it has and use the next one (`scripts/bump_build.py --print-next`) | The recipe, at packaging time |

`BUILD_NUMBER` in the `justfile` is only the fallback for a package made without asking App Store Connect.

## What each store shows and requires

| Where | What the user sees | What the store compares | Rule |
| --- | --- | --- | --- |
| Downloads (the website and the release page) | `1.0.0` | The tag `v1.0.0`; the in-app updater compares versions | A new tag for every release |
| Mac App Store | `1.0.0` (`CFBundleShortVersionString`) | The build number (`CFBundleVersion`) | Every upload needs a higher build number, even when the version is the same |
| App Store, iPhone and iPad | `1.0.0` | The same build counter as the Mac (one App Store Connect app, one counter) | The same |
| Microsoft Store | `1.0.0` | The package version `1.0.0.0` | Every upload needs a higher package version than the one before |
| Google Play | `1.0.0` (`versionName`) | `versionCode`: the Apple build number | Every upload needs a higher `versionCode` than any Google Play already has, on any track |

The Microsoft Store package has no separate build number. `scripts/package_nsh_windows.ps1` passes the version's
third part to `scripts/package_msix.ps1`, which writes `Major.Minor.Patch.0`; the Store requires the fourth part to
be 0. So for Windows the version itself is the only thing that can go up.

Google Play's `versionCode` is the Apple build number, so that one counter serves every store that has one:
`just play-bundle --allow-dotenv` takes App Store Connect's next number, as the Apple recipes do (it reads `.env` for
that; the bundle bakes nothing from it, and the Google client only with `STORE_GMAIL=1`). Google Play does not know App
Store Connect, so two Google Play uploads with no Apple upload between them would get the same number, and Google Play
refuses the second. Then pass the number yourself, one higher: `just play-bundle 28 --allow-dotenv` on the owner's Mac,
whose checkout has a `.env`
([platforms/android.md](platforms/android.md)).

## Raising the version

```bash
python3 scripts/set_release_version.py 1.0.0
```

That one command:

1. writes the version into every manifest listed above, or into none of them if one is not as expected;
2. refreshes both lock files;
3. regenerates `crates/bir-rules/src/generated/manifest.json`, which carries the generator's version, and runs the
   rules check (CI's `validation-rules-v2` job fails on a stale manifest);
4. lists the tests that still spell out the old version, so they can be changed in the same commit. The app's own
   tests compare the running version with a written one in a few places.

If any step fails, every file is put back as it was.

It needs the NSH checkout beside this repository at the commit named by `NSH_PINNED_REF` in
`.github/workflows/nsh.yml`, because `nsh/Cargo.lock` is refreshed against it.

## Which number to raise, and when

| Situation | Version | Apple build |
| --- | --- | --- |
| A new release | Raise it, once, for every store | The next one, taken at packaging time |
| A store rejected the release and the code changes | Raise the patch number (`1.0.0` to `1.0.1`) everywhere, because the Microsoft Store has nothing else to raise | The next one |
| Apple needs the same code uploaded again (a packaging or signing mistake) | Unchanged | The next one; nothing changes for Windows |
| A change that is not released | Unchanged | Unchanged |

A release is one version everywhere. Do not let the Mac ship `1.0.1` while Windows is still on `1.0.0`: the next
Windows upload would then have to skip a number, and the downloads' updater would disagree with the stores.

## Order of work for a release

1. `python3 scripts/set_release_version.py X.Y.Z`, fix the tests it lists, open a pull request, merge it.
2. Review the release-notes draft in `docs/releases/` (`v1.0.0` is `docs/releases/v1.0.0.md`) against the exact tag.
3. Tag `vX.Y.Z` on `main`. The release workflows build the downloads and, in a job of its own
   (`build-windows-store`), the unsigned `.msix` for the Microsoft Store. No build, Store or direct download, has the
   Google OAuth client (and so Gmail Connect) unless the repository variable `STORE_GMAIL` is `1`: 1.0.0 ships none.
   Every platform's release job checks its packages against that switch with
   `scripts/audit_google_client.py`: `--self-test` first (the detector finds planted ones), then `--absent` on the
   Windows updater ZIP and `.msix`, the macOS archives and the Linux `.tar.gz` (`--present` when the switch is on).
   Gmail sign-in returns in 1.0.x through native Google clients that hold no secret. The `.msix` is not on the public GitHub release: it is
   unsigned and cannot be sideloaded. It stays in the run's `windows-store` artifact. For 1.0.0 the release waits for
   the Store job, so a Store failure holds the direct downloads too. After 1.0.0 that may be loosened so a Store-only
   failure no longer holds them.

   After the GitHub release is published, put its installers on the downloads site in two steps: run the
   **Publish downloads** workflow for the tag with `make_latest` off, which copies the installers and the immutable
   versioned manifest into `ebirforms/releases/vX.Y.Z/`; check that run and the copied manifest, then run the same
   workflow for the same tag again with `make_latest` on, which copies that same manifest to `ebirforms/latest.json`
   and makes the version live on <https://downloads.buwiz.com>.
4. `just app` builds the Mac App Store package and `just ios-appstore` the iPhone and iPad one, each with the next
   build number; `just testflight-upload` and `just ios-appstore-upload` send them.
5. Upload the `.msix` from the tag run's `windows-store` artifact in Partner Center. Check it against
   `SHA256SUMS-windows-store-x64.txt` in the same artifact.
6. Press Submit in each store.

### Reading the first release run without a Google client (1.0.0)

The first tag run after the switch-off (#511) is read against this list before anything is uploaded:

1. Every audit log says `self-test passed`, then for every package both `no client id in any file` and
   `no client secret in any file`. That covers the Windows updater ZIP and `.msix`, every macOS `.tar.gz` and every
   Linux `.tar.gz`. Any `refused` is a stop.
2. The build steps' env shows `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` **empty**, not `***` (`***` means a value
   reached the build). Look at the Windows "Build the NSH Windows app" step and the macOS job's env in particular.
3. No `Google OAuth client secrets are empty` error anywhere.
4. The macOS check names every `.tar.gz` that is uploaded.
5. Afterwards, download the **published** Linux `.tar.gz` and Windows ZIP and run
   `python3 scripts/audit_google_client.py --absent <file>` on each locally.
