#!/usr/bin/env bash
# Exercise the published installer without a GitHub token or a Lexmount account.
set -euo pipefail
tag="${1:?Usage: bash tests/release.sh vX.Y.Z}"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid tag: $tag" >&2; exit 2; }
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64|Darwin-x86_64) target=universal-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  MINGW*-x86_64|MSYS*-x86_64) target=x86_64-pc-windows-msvc.exe ;;
  *) echo "Unsupported test platform" >&2; exit 2 ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
base="https://github.com/lexmount/webextract-cli-rs/releases/download/$tag"
archive="lexmount-webextract-$tag-skillhub.zip"
asset="webextract-cli-$tag-$target"
for name in SHA256SUMS "$archive" "$asset"; do
  curl --proto '=https' -fsSL --retry 4 --retry-all-errors --max-time 120 "$base/$name" -o "$name"
done
test "$(wc -l < SHA256SUMS)" -eq 4
for name in "$archive" "$asset"; do
  expected="$(awk -v name="$name" '{ sub(/^\*/, "", $2); if ($2 == name) print $1 }' SHA256SUMS)"
  [[ "$expected" =~ ^[0-9a-f]{64}$ ]] || { echo "Missing or duplicate checksum for $name" >&2; exit 1; }
  if command -v sha256sum >/dev/null; then
    printf '%s  %s\n' "$expected" "$name" | sha256sum -c -
  else
    printf '%s  %s\n' "$expected" "$name" | shasum -a 256 -c -
  fi
done

if [[ "$target" == *.exe ]]; then
  # Git Bash on Windows runners does not include unzip.
  SKILL_ZIP="$archive" powershell.exe -NoProfile -NonInteractive -Command \
    'Expand-Archive -LiteralPath $env:SKILL_ZIP -DestinationPath skill -ErrorAction Stop'
else
  unzip -q "$archive" -d skill
fi
test "$(find skill -type f | wc -l)" -eq 8
test -f skill/SKILL.md
test ! -e skill/bin
unset LEXMOUNT_WEBEXTRACT_CLI_VERSION LEXMOUNT_WEBEXTRACT_CLI_DOWNLOAD_BASE_URL LEXMOUNT_WEBEXTRACT_CLI_INSTALL_DIR
# The CLI only checks credential presence in doctor. No live API calls here.
export LEXMOUNT_PROJECT_ID=smoke-test LEXMOUNT_API_KEY=smoke-test
export LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE=unused.json
export LEXMOUNT_WEBEXTRACT_BASE_URL=https://example.invalid
cli=skill/bin/webextract-cli
if [[ "$target" == *.exe ]]; then
  powershell.exe -NoProfile -NonInteractive -File skill/scripts/bootstrap.ps1
  cli+=.exe
else
  sh skill/scripts/bootstrap.sh
fi
cmp "$asset" "$cli"
"$cli" version | jq -e --arg version "${tag#v}" '.name == "webextract-cli" and .version == $version'
"$cli" doctor --json | jq -e '.ok and .status == "pass" and all(.checks[]; .status == "pass")'
if [[ "$target" == universal-apple-darwin ]]; then
  lipo "$cli" -verify_arch arm64 x86_64
  codesign --verify --all-architectures --strict "$cli"
  codesign -dv --verbose=4 "$cli" 2>&1 | grep -F 'Authority=Developer ID Application:'
fi
