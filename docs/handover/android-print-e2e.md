# Android native print: emulator proof and e2e handover

State at f5fa82e6 (html-removal/android-print-fixes, contained in html-removal/union-next from 9ae5f8b8b).

## Done

- Controller tests: `just nsh-test screens/print/controller.test.ts`, 18/18 with the nsh 0.8.1 tool.
- `cargo clippy --lib --target aarch64-linux-android` (NDK 29): clean in `print.rs`, `print_android.rs`,
  `print_android_policy.rs`; `cargo test --lib print_android_policy`: 4/4.
- Adapter proof on an Android 15 emulator (API 35, google_apis, arm64-v8a): passed. Every page range (all, first,
  last, first and last) is written byte-identical and reported as `ALL_PAGES`, only the first layout reports a change,
  and the cache file is deleted on finish. logcat has no `fdsan` or `EBADF` line.

## Left to run

1. `android-native-print-suite` on html-removal/android-print-fixes (f5fa82e6): no recipe has run yet.
2. The same suite on the newest html-removal/union-next.
3. Report per recipe for both; put the system print preview screenshots and the recording on
   `proof-media/android-print-fixes`; close the emulator and app.

## Emulator

```sh
sdkmanager --install "system-images;android-35;google_apis;arm64-v8a"   # about 1.5 GB download, 3.8 GB installed
echo no | avdmanager create avd -n buwiz -k "system-images;android-35;google_apis;arm64-v8a" -d pixel_7
# In the AVD's config.ini: disk.dataPartition.size=6G, hw.ramSize=4G (the 2G default is small for the app).
emulator -avd buwiz -no-snapshot -no-boot-anim -gpu host &
adb wait-for-device; until [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 4; done
```

With a recent JDK, `avdmanager` writes the AVD to `~/.config/.android/avd` while `emulator` looks in `~/.android/avd`:
set `ANDROID_AVD_HOME=~/.config/.android/avd` for `emulator`. On a Mac, start it on an empty AeroSpace workspace
(`aerospace workspace 9`).

## Adapter proof

The proof is `nsh/android/test/com/buwiz/ebirforms/print/NativePdfPrintDocumentAdapterTest.java` (with
`nsh/android/test/android/print/AdapterTestCallbacks.java`), run with `app_process` on the device:

```sh
AJ=$ANDROID_HOME/platforms/android-36/android.jar; BT=$ANDROID_HOME/build-tools/36.0.0
javac --release 11 -cp $AJ -d classes nsh/android/src/com/buwiz/ebirforms/print/NativePdfPrintDocumentAdapter.java
javac --release 11 -cp $AJ:classes -d testclasses nsh/android/test/android/print/AdapterTestCallbacks.java \
  nsh/android/test/com/buwiz/ebirforms/print/NativePdfPrintDocumentAdapterTest.java
$BT/d8 --min-api 26 --lib $AJ --output dex $(find classes testclasses -name '*.class')
D=/data/local/tmp/print-proof; adb shell "mkdir -p $D/work"
adb push dex/classes.dex $D/proof.dex; adb push <any 4-page PDF> $D/in.pdf
adb shell "CLASSPATH=$D/proof.dex app_process /system/bin \
  com.buwiz.ebirforms.print.NativePdfPrintDocumentAdapterTest $D/in.pdf 4 $D/work"
adb logcat -d | grep -ciE 'fdsan|EBADF'   # expect 0
adb shell rm -rf $D
```

`nsh/android/libs/native-pdf-print.jar` is built from the same adapter class (`javac --release 11` against
android-36, `jar --create --date=...`).

## nsh tool and Android runtimes

The app's crate is described by nsh 0.8.1, so an older `nsh` refuses to run its tests. Build the CLI and both Android
runtimes at the kit pin (`nsh/kit-pins.toml`, `kit_ref`) into a tools folder of their own:

```sh
NSH_TOOLS=<tools> CARGO_TARGET_DIR=<cli target> scripts/setup-android-macos.sh   # CLI and the release runtime
```

`cargo xtask android` looks for `libnsh.so` under the checkout's own `target/` (`nsh/crates/xtask/src/android.rs`,
`root().join("target")`) and ignores `CARGO_TARGET_DIR`, so the runtime step must run with `CARGO_TARGET_DIR` unset:
it builds into `<nsh checkout>/target`. `nsh run --target android` takes the **dev** runtime, which the setup script
does not build:

```sh
(cd <nsh checkout> && cargo xtask android --release --dev)            # -> target/android/release-dev
mkdir -p <tools>/runtime/android/dev && cp -R <nsh checkout>/target/android/release-dev/. <tools>/runtime/android/dev/
cp <tools>/runtime/android/release/nsh-ref <tools>/runtime/android/dev/nsh-ref
```

On a Mac whose `cargo` on PATH is a fork that shares one build folder between checkouts, put the pinned toolchain's
own cargo first (`scripts/pinned-cargo-path.sh`, or `rustup which cargo` in the nsh checkout).

For a plain `cargo check` / `clippy` of the app crate for Android from a Mac, bindgen needs the NDK sysroot:
`BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK/toolchains/llvm/prebuilt/darwin-x86_64/sysroot --target=aarch64-linux-android26"`,
with `CC_`, `CXX_`, `AR_`, `RANLIB_aarch64_linux_android` and `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER` pointing at the
NDK's clang and llvm tools.

## The e2e suite

```sh
export NSH_TOOLS=<tools> CARGO_TARGET_DIR=<app target> ANDROID_SERIAL=emulator-5554
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1
unset BIR_AUTH_BYPASS BIR_SFTP_LIVE
python3 scripts/e2e android android-native-print-suite --accounts mock --record --out <evidence folder>
```

- **BIR_AUTH_BYPASS stays unset.** The suite signs in against the loopback mock account server (`--accounts mock`,
  127.0.0.1:3008, reached from the emulator through `adb reverse`). `scripts/e2e` refuses mock mode when
  `BIR_AUTH_BYPASS=1` is in the environment and sets `BIR_AUTH_BYPASS=0` for the app itself. The other three safety
  variables stay set: nothing is sent to an account server or the BIR.
- **bash 3.2.** `justfile` `nsh-run-agent` ends with `exec "${NSH_RUN[@]}" nsh run …`. With `set -u`, macOS's
  `/bin/bash` 3.2 stops there when `NSH_RUN` is empty ("NSH_RUN[@]: unbound variable"); the other uses in the
  justfile have the `${NSH_RUN[@]+"${NSH_RUN[@]}"}` form. On a Mac put a bash 5 first on PATH (Homebrew's
  `/opt/homebrew/bin`), or give that line the same guard. Linux machines have bash 5.
- Pass `--out` (default `~/BuwizNsh/evidence/e2e/<target>-<time>`) when that folder is not yours to write.
- The first run builds the app for Android (about 20 to 30 minutes on a Mac); later runs reuse the build folder.
- The suite: `sign-in-mock-fresh`, `setup-2307` (data plane), then `android-native-print-proof.json`: the system print
  preview opens (screenshot), `test.cancel_print_panel` ends it, opening again works, a second request replaces the
  preview that is up, and leaving the return dismisses it.
