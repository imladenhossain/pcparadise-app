#!/bin/bash
# Builds the Android app and signs it with the TEST key: bash build-android.sh
# For Google Play a private release key is needed instead (never keep it in this folder).
set -euo pipefail
cd "$(dirname "$0")/app"
export JAVA_HOME="C:/Program Files/Android/Android Studio/jbr" ANDROID_HOME="D:/Android/Sdk" ANDROID_SDK_ROOT="D:/Android/Sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358" NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358" GRADLE_USER_HOME="D:/Android/gradle"
export PATH="/d/Android/tools/dlltool:/d/Android/tools/dx:$HOME/.cargo/bin:$PATH"
TOOLS="/d/Android/Sdk/build-tools/36.0.0"
OUT="../dist"; mkdir -p "$OUT"
# The file name carries the version from Cargo.toml, e.g. "PC PARADISE 0.4.0.apk": raise it there for every update.
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
[ -n "$VERSION" ] || { echo "No version in Cargo.toml"; exit 1; }
FILE="$OUT/PC PARADISE $VERSION.apk"

dx build --android --release --target aarch64-linux-android

# Our own name, icon and settings, on top of the Android project that dx generates.
GEN=$(ls -td /d/Android/target/dx/*/pc-paradise/release/android/app | head -1)
MAIN="$GEN/app/src/main"
cp -r android/res/. "$MAIN/res/"
# The sign-in stays on this phone only: never copied to backups.
grep -q allowBackup "$MAIN/AndroidManifest.xml" || sed -i 's/<application /<application android:allowBackup="false" /' "$MAIN/AndroidManifest.xml"
grep -q windowSoftInputMode "$MAIN/AndroidManifest.xml" || sed -i 's/<activity /<activity android:windowSoftInputMode="adjustResize" /' "$MAIN/AndroidManifest.xml"
# Android 16 skips the web view's own Back handling (it would close the app) unless this is off.
grep -q enableOnBackInvokedCallback "$MAIN/AndroidManifest.xml" || sed -i 's/<application /<application android:enableOnBackInvokedCallback="false" /' "$MAIN/AndroidManifest.xml"
# Looking for news while the app is closed: the only own Kotlin in the app, because Android can wake nothing else.
# A tap on a notification opens the running app again instead of a second one.
patch() { grep -q "$1" "$MAIN/AndroidManifest.xml" || sed -i "$2" "$MAIN/AndroidManifest.xml"; }
patch launchMode 's/<activity /<activity android:launchMode="singleTask" /'
patch POST_NOTIFICATIONS 's#<application #<uses-permission android:name="android.permission.POST_NOTIFICATIONS" /><uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" /><application #'
patch NewsCheck 's#</application>#<service android:name="com.pcparadisebd.app.NewsCheck" android:permission="android.permission.BIND_JOB_SERVICE" android:exported="true" /></application>#'
# A tap while the app is running: hand the tapped notification to Rust (phone.rs, opened_page).
ACT="$MAIN/kotlin/dev/dioxus/main/MainActivity.kt"
grep -q onNewIntent "$ACT" || sed -i 's/^class MainActivity : WryActivity()\s*$/class MainActivity : WryActivity() {\n    override fun onNewIntent(intent: android.content.Intent) { super.onNewIntent(intent); setIntent(intent) }\n}/' "$ACT"
grep -q onNewIntent "$ACT" || { echo "MainActivity.kt has changed: the notification tap is missing"; exit 1; }
mkdir -p "$MAIN/kotlin/com/pcparadisebd/app"; cp android/NewsCheck.kt "$MAIN/kotlin/com/pcparadisebd/app/"
rm -f "$GEN/app/firebase.pro" "$MAIN/res/values/firebase.xml" # from an earlier try
"$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-strip.exe" --strip-all "$MAIN/jniLibs/arm64-v8a/libmain.so"
# Without lint: this old Android plugin's checker can't run on Android Studio's Java. It only gives style advice.
cd "$GEN"
RESULT=0; ./gradlew assembleRelease -x lintVitalAnalyzeRelease -x lintVitalReportRelease -x lintVitalRelease --console=plain -q || RESULT=$?
./gradlew --stop >/dev/null || true
cd - >/dev/null
[ $RESULT = 0 ] || exit $RESULT
APK=$(ls -t "$GEN"/app/build/outputs/apk/release/*.apk | head -1)
[ -n "$APK" ] || { echo "No APK was built"; exit 1; }
"$TOOLS/zipalign.exe" -f -P 16 4 "$APK" "$OUT/aligned.apk"
"$JAVA_HOME/bin/java.exe" -jar "$TOOLS/lib/apksigner.jar" sign --ks D:/Android/keys/test.keystore --ks-pass pass:android --key-pass pass:android --out "$FILE" "$OUT/aligned.apk"
rm -f "$OUT/aligned.apk" "$FILE.idsig"
"$JAVA_HOME/bin/java.exe" -jar "$TOOLS/lib/apksigner.jar" verify --print-certs "$FILE" | head -1
ls -la "$OUT"
