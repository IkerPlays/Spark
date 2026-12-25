#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) Spark.app. macOS only.
set -euo pipefail
cd "$(dirname "$0")/../.."
eval "$(scripts/version.sh | grep '^version=')"

export MACOSX_DEPLOYMENT_TARGET=11.0
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --locked --target "$target" --bin spark
done

rm -rf dist/macos && mkdir -p dist/macos/Spark.app/Contents/{MacOS,Resources} dist/macos/icon.iconset
contents=dist/macos/Spark.app/Contents
lipo -create -output dist/spark-bin-macos-universal \
  target/aarch64-apple-darwin/release/spark target/x86_64-apple-darwin/release/spark
codesign --force --sign - dist/spark-bin-macos-universal
cp dist/spark-bin-macos-universal "$contents/MacOS/spark"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist >"$contents/Info.plist"
for size in 16 32 128 256; do
  sips -z $size $size assets/icon.png --out "dist/macos/icon.iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double assets/icon.png --out "dist/macos/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns dist/macos/icon.iconset -o "$contents/Resources/icon.icns"
ditto -c -k --keepParent dist/macos/Spark.app dist/Spark-macos-universal.zip

# Installer package that puts Spark in /Applications, wherever other copies are.
mkdir -p dist/macos/root
cp -R dist/macos/Spark.app dist/macos/root/
pkgbuild --analyze --root dist/macos/root dist/macos/components.plist
plutil -replace 0.BundleIsRelocatable -bool NO dist/macos/components.plist
pkgbuild --root dist/macos/root --component-plist dist/macos/components.plist \
  --identifier io.github.ikerplays.spark --version "$version" \
  --install-location /Applications dist/Spark-macos-universal.pkg
rm -rf dist/macos
