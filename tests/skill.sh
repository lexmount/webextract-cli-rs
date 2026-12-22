#!/bin/sh
# Simulate a COS release with a freshly built native executable.
set -eu
binary="${1:?Provide the path to webextract-cli}"
version="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)"
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64|Darwin-x86_64) target=universal-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  *) echo 'This test needs a supported native platform.' >&2; exit 2 ;;
esac
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT INT TERM
export RELEASE_FIXTURE="$work/releases/webextract-cli/v$version"
mkdir -p "$RELEASE_FIXTURE" "$work/bin"
asset="webextract-cli-v$version-$target"
cp "$binary" "$RELEASE_FIXTURE/$asset"
(cd "$RELEASE_FIXTURE" && shasum -a 256 "$asset" > SHA256SUMS)

cat > "$work/bin/curl" <<'STUB'
#!/bin/sh
set -eu
while [ "$#" -gt 3 ]; do shift; done
test "$2" = "-o"
prefix="https://cli-bin-1377899528.cos.ap-nanjing.myqcloud.com/releases/webextract-cli/$(basename "$RELEASE_FIXTURE")/"
github="https://github.com/lexmount/webextract-cli-rs/releases/download/$(basename "$RELEASE_FIXTURE")/"
case "$1" in
  "$prefix"*) cp "$RELEASE_FIXTURE/${1#"$prefix"}" "$3" ;;
  "$github"*) cp "$RELEASE_FIXTURE/github/${1#"$github"}" "$3" ;;
  *) echo "Unexpected release URL $1" >&2; exit 1 ;;
esac
STUB
chmod +x "$work/bin/curl"
ln -s /usr/bin/false "$work/bin/webextract-cli"
export PATH="$work/bin:$PATH"
export LEXMOUNT_API_KEY=local-fixture LEXMOUNT_PROJECT_ID=local-project
export LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE="$work/unused.json"
unset LEXMOUNT_WEBEXTRACT_CLI_VERSION LEXMOUNT_WEBEXTRACT_CLI_DOWNLOAD_BASE_URL LEXMOUNT_WEBEXTRACT_CLI_INSTALL_DIR

archive="$(./scripts/package-skill.sh)"
cp "$archive" "$work/first.zip"
./scripts/package-skill.sh
cmp "$archive" "$work/first.zip"
test "$(unzip -Z1 "$archive" | wc -l)" -eq 8
skill="$work/Installed Skill"
unzip -q "$archive" -d "$skill"
"$skill/scripts/bootstrap.sh"
cmp "$binary" "$skill/bin/webextract-cli"
"$skill/scripts/doctor.sh" > "$work/report.json"
grep -q '"ok": true' "$work/report.json"

# Exercise the public download test against a local GitHub/COS pair.
if [ "$target" = x86_64-unknown-linux-musl ]; then
  github="$RELEASE_FIXTURE/github"
  mkdir "$github"
  cp "$archive" "$github/lexmount-webextract-v$version-skillhub.zip"
  cp "$binary" "$github/$asset"
  touch "$github/webextract-cli-v$version-universal-apple-darwin" \
    "$github/webextract-cli-v$version-x86_64-pc-windows-msvc.exe"
  (cd "$github" && sha256sum lexmount-* webextract-* > SHA256SUMS)
  bash tests/release.sh "v$version"
  printf 'mismatch' > "$github/$asset"
  (cd "$github" && sha256sum lexmount-* webextract-* > SHA256SUMS)
  if bash tests/release.sh "v$version" > "$work/compare.log" 2>&1; then
    echo "Different GitHub and COS binaries should fail verification" >&2
    exit 1
  fi
fi

# A bad artifact must fail verification without replacing the existing CLI.
printf 'corrupt' > "$RELEASE_FIXTURE/$asset"
status=0
"$skill/scripts/bootstrap.sh" 2>"$work/error" || status=$?
test "$status" -eq 4
grep -q 'SHA-256 mismatch' "$work/error"
cmp "$binary" "$skill/bin/webextract-cli"
