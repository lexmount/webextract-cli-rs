#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
target_dir="${CARGO_TARGET_DIR:-target}"
out="$target_dir/universal-apple-darwin/release/webextract-cli"
lipo="${LIPO:-lipo}"

cargo build --release --locked --target-dir "$target_dir" \
  --target aarch64-apple-darwin --target x86_64-apple-darwin
mkdir -p "$(dirname "$out")"
"$lipo" -create \
  "$target_dir/aarch64-apple-darwin/release/webextract-cli" \
  "$target_dir/x86_64-apple-darwin/release/webextract-cli" \
  -output "$out"
chmod 755 "$out"
"$lipo" "$out" -verify_arch arm64 x86_64
"$lipo" -info "$out"
if [ "$(uname -s)" = Darwin ]; then
  # The release job replaces this local signature with the Developer ID.
  codesign --force --sign - "$out"
  codesign --verify --all-architectures --strict "$out"
  "$out" version
fi
