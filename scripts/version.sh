#!/usr/bin/env bash
# Prints version, channel, tag, release title and version branch from Cargo.toml.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -1)
channel=$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -1)

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid version '$version' (expected X.Z.Y)" >&2; exit 1; }
case $channel in
  stable)   tag="v$version";          title="Spark v.$version" ;;
  devbuild) tag="devbuild-v$version"; title="Spark devbuild v.$version" ;;
  *) echo "Invalid channel '$channel' (use stable or devbuild)" >&2; exit 1 ;;
esac

echo "version=$version"
echo "channel=$channel"
echo "tag=$tag"
echo "title=$title"
echo "branch=${version%.*}"
