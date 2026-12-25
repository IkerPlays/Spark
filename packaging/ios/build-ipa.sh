#!/usr/bin/env bash
# Builds an unsigned IPA (sign it with AltStore, Sideloadly or Xcode). macOS only.
set -euo pipefail
cd "$(dirname "$0")/../.."
eval "$(scripts/version.sh | grep '^version=')"

export IPHONEOS_DEPLOYMENT_TARGET=14.0
cargo build --release --locked --target aarch64-apple-ios --bin spark

app=dist/ios/Payload/Spark.app
rm -rf dist/ios && mkdir -p "$app"
cp target/aarch64-apple-ios/release/spark "$app/spark"
sed "s/@VERSION@/$version/g" packaging/ios/Info.plist >"$app/Info.plist"
cp assets/icon.png "$app/icon.png"
(cd dist/ios && zip -qry ../Spark-ios-arm64-unsigned.ipa Payload)
rm -rf dist/ios
