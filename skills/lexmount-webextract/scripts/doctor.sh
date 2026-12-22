#!/bin/sh
set -eu
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64|Darwin-x86_64|Linux-x86_64) ;;
  *) echo '{"ok":false,"error":"unsupported_platform","message":"This Skill supports macOS Universal (Apple Silicon and Intel) and Linux x64 through scripts/doctor.sh, and Windows x64 through scripts/doctor.ps1."}'; exit 2 ;;
esac
skill_dir="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
if [ -x "$skill_dir/bin/webextract-cli" ]; then exec "$skill_dir/bin/webextract-cli" doctor --json; fi
echo '{"ok":false,"error":"command_not_found","message":"Skill-local webextract-cli is missing. Run scripts/bootstrap.sh first."}'
exit 1
