#!/usr/bin/env bash
# Build the tiny proof-only clipboard writer used before the OTP long-press. It is not part of the app.
set -euo pipefail
ROOT="${PROOF_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
BT="$SDK/build-tools/35.0.1"
WORK="$ROOT/run/clipboard-helper"
rm -rf "$WORK"
mkdir -p "$WORK/src/dev/buwiz/clipset" "$WORK/classes" "$WORK/dex"
cat > "$WORK/src/dev/buwiz/clipset/MainActivity.java" <<'JAVA'
package dev.buwiz.clipset;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.os.Bundle;

public final class MainActivity extends Activity {
  @Override protected void onCreate(Bundle state) {
    super.onCreate(state);
    String text = getIntent().getStringExtra("text");
    if (text != null) {
      ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
      clipboard.setPrimaryClip(ClipData.newPlainText("proof", text));
    }
    finish();
  }
}
JAVA
cat > "$WORK/AndroidManifest.xml" <<'XML'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.buwiz.clipset">
  <uses-sdk android:minSdkVersion="23" android:targetSdkVersion="35"/>
  <application android:label="Proof Clipboard" android:exported="true">
    <activity android:name=".MainActivity" android:exported="true">
      <intent-filter><action android:name="android.intent.action.MAIN"/></intent-filter>
    </activity>
  </application>
</manifest>
XML
javac -source 8 -target 8 -classpath "$SDK/platforms/android-35/android.jar" -d "$WORK/classes" "$WORK/src/dev/buwiz/clipset/MainActivity.java"
"$BT/d8" --min-api 23 --output "$WORK/dex" "$WORK/classes/dev/buwiz/clipset/MainActivity.class" >/dev/null 2>&1
"$BT/aapt" package -f -M "$WORK/AndroidManifest.xml" -I "$SDK/platforms/android-35/android.jar" -F "$WORK/unsigned.apk"
(cd "$WORK/dex" && zip -q "$WORK/unsigned.apk" classes.dex)
"$BT/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android --out "$ROOT/run/clipset.apk" "$WORK/unsigned.apk" >/dev/null 2>&1
printf '%s\n' "$ROOT/run/clipset.apk"
