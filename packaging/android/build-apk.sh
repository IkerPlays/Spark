#!/usr/bin/env bash
# Builds dist/Spark-android-arm64.apk. Needs ANDROID_HOME, an NDK and cargo-ndk.
#
# Signing: set ANDROID_KEYSTORE_BASE64 and ANDROID_KEYSTORE_PASSWORD (key alias
# "spark"). Without them a throwaway key is generated, and Android will refuse to
# install such an APK over a previous one.
set -euo pipefail
cd "$(dirname "$0")/../.."

eval "$(scripts/version.sh | grep '^version=')"
IFS=. read -r major minor patch <<<"$version"
code=$((major * 1000000 + minor * 1000 + patch))

tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
platform=$(ls -d "$ANDROID_HOME"/platforms/android-[0-9]* | sort -V | tail -1)/android.jar

work=packaging/android/build
rm -rf "$work" && mkdir -p "$work/res/drawable" "$work/root" dist
cp assets/icon.png "$work/res/drawable/icon.png"

cargo ndk --target arm64-v8a --platform 26 --output-dir "$work/root/lib" build --release --lib --locked

"$tools/aapt2" compile --dir "$work/res" -o "$work/res.zip"
"$tools/aapt2" link -o "$work/unsigned.apk" -I "$platform" \
  --manifest packaging/android/AndroidManifest.xml \
  --min-sdk-version 26 --target-sdk-version 34 \
  --version-code "$code" --version-name "$version" \
  "$work/res.zip"
(cd "$work/root" && zip -qr ../unsigned.apk lib)

# The only Java in Spark: the provider that hands updates to the installer.
mkdir -p "$work/classes" "$work/dex"
javac -source 8 -target 8 -Xlint:-options -classpath "$platform" -d "$work/classes" \
  packaging/android/java/io/github/ikerplays/spark/*.java
"$tools/d8" --release --min-api 26 --lib "$platform" --output "$work/dex" \
  $(find "$work/classes" -name '*.class')
(cd "$work/dex" && zip -q ../unsigned.apk classes.dex)
"$tools/zipalign" -f -p 4 "$work/unsigned.apk" "$work/aligned.apk"

if [[ -n "${ANDROID_KEYSTORE_BASE64:-}" ]]; then
  base64 -d <<<"$ANDROID_KEYSTORE_BASE64" >"$work/release.keystore"
  export KEY_PASSWORD="$ANDROID_KEYSTORE_PASSWORD"
else
  echo "::warning::No Android keystore secret, signing with a temporary key."
  export KEY_PASSWORD=temporary
  keytool -genkeypair -keystore "$work/release.keystore" -alias spark \
    -storepass "$KEY_PASSWORD" -keypass "$KEY_PASSWORD" \
    -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Spark"
fi
"$tools/apksigner" sign --ks "$work/release.keystore" --ks-key-alias spark \
  --ks-pass env:KEY_PASSWORD --key-pass env:KEY_PASSWORD \
  --out dist/Spark-android-arm64.apk "$work/aligned.apk"
"$tools/apksigner" verify dist/Spark-android-arm64.apk
rm -f dist/*.idsig "$work/release.keystore"
