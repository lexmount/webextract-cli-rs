#!/bin/sh
set -eu
export TZ=UTC
repo_dir="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
skill_dir="$repo_dir/skills/lexmount-webextract"
dist_dir="$repo_dir/dist"
staging_dir="$(mktemp -d)"
trap 'rm -rf "$staging_dir"' EXIT INT TERM
mkdir -p "$dist_dir"
cd "$staging_dir"
mkdir -p references scripts

# Stage only the published manifest, even when the Skill has been bootstrapped.
for path in SKILL.md references/authentication.md references/commands.md \
  references/troubleshooting.md scripts/bootstrap.ps1 scripts/bootstrap.sh \
  scripts/doctor.ps1 scripts/doctor.sh; do
  cp "$skill_dir/$path" "$path"
  case "$path" in
    scripts/*) chmod 0755 "$path" ;;
    *) chmod 0644 "$path" ;;
  esac
  touch -t 198001010000 "$path"
  printf '%s\n' "$path" >> manifest
done
zip -X -9 -q skill.zip -@ < manifest
mv skill.zip "$dist_dir/lexmount-webextract.zip"
echo "$dist_dir/lexmount-webextract.zip"
