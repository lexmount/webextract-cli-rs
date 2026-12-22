#!/bin/sh
set -eu

version="${LEXMOUNT_WEBEXTRACT_CLI_VERSION:-0.1.0}"
download_base_url="${LEXMOUNT_WEBEXTRACT_CLI_DOWNLOAD_BASE_URL:-https://cli-bin-1377899528.cos.ap-nanjing.myqcloud.com/releases/webextract-cli}"
repo="${download_base_url%/}/v${version}"
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64|Darwin-x86_64) target="universal-apple-darwin" ;;
  Linux-x86_64) target="x86_64-unknown-linux-musl" ;;
  *) echo "Unsupported platform: $(uname -s) $(uname -m). This release supports macOS Universal (Apple Silicon and Intel), Linux x64, and Windows x64." >&2; exit 2 ;;
esac
asset="webextract-cli-v${version}-${target}"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT INT TERM
curl --proto '=https' --tlsv1.2 -fsSL "$repo/$asset" -o "$tmp_dir/$asset"
curl --proto '=https' --tlsv1.2 -fsSL "$repo/SHA256SUMS" -o "$tmp_dir/SHA256SUMS"
expected="$(awk -v name="$asset" '$2 == name {print $1}' "$tmp_dir/SHA256SUMS")"
[ -n "$expected" ] || { echo "No checksum published for $asset" >&2; exit 3; }
case "$(uname -s)" in
  Darwin) actual="$(openssl dgst -sha256 "$tmp_dir/$asset" | awk '{print $NF}')" ;;
  Linux) actual="$(sha256sum "$tmp_dir/$asset" | awk '{print $1}')" ;;
esac
[ "$expected" = "$actual" ] || { echo "SHA-256 mismatch for $asset" >&2; exit 4; }
skill_dir="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
install_dir="${LEXMOUNT_WEBEXTRACT_CLI_INSTALL_DIR:-$skill_dir/bin}"
mkdir -p "$install_dir"
install -m 0755 "$tmp_dir/$asset" "$install_dir/webextract-cli"
"$install_dir/webextract-cli" version
echo "Installed webextract-cli to $install_dir/webextract-cli"
