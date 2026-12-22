# Lexmount Web Extract CLI (Rust)

Extract structured data from a public web page or an existing DOM snapshot
using JSON Schema. The Rust SDK and `webextract-cli` call Lexmount Web Extract.
The CLI writes the extracted JSON value to stdout so you can pipe it to `jq`
or another program.

## Install

Download a standalone executable from [v0.1.0](https://github.com/lexmount/webextract-cli-rs/releases/tag/v0.1.0)
and check its [SHA-256 digest](https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0/SHA256SUMS).
The CLI runs without Rust or an Agent Skill.

| Platform | Download |
| --- | --- |
| macOS 11 or later, Apple Silicon and Intel | [Universal binary](https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0/webextract-cli-v0.1.0-universal-apple-darwin) |
| Windows x64 | [MSVC executable](https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0/webextract-cli-v0.1.0-x86_64-pc-windows-msvc.exe) |
| Linux x64 | [Static musl binary](https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0/webextract-cli-v0.1.0-x86_64-unknown-linux-musl) |
| Codex, Claude Code, WorkBuddy and CodeBuddy | [Agent Skill ZIP](https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0/lexmount-webextract-v0.1.0-skillhub.zip) |

<details>
<summary>Download, verify and install on macOS or Linux</summary>

Run these commands in an empty directory. They install the binary in
`~/.local/bin` and add it to the current shell's search path.

```sh
(
  set -eu
  base=https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64|Darwin-x86_64) target=universal-apple-darwin ;;
    Linux-x86_64) target=x86_64-unknown-linux-musl ;;
    *) echo 'Unsupported platform' >&2; exit 1 ;;
  esac
  asset="webextract-cli-v0.1.0-$target"
  curl -fsSL "$base/$asset" -o "$asset"
  curl -fsSL "$base/SHA256SUMS" -o SHA256SUMS
  expected="$(awk -v file="$asset" '$2 == file {print $1}' SHA256SUMS)"
  test -n "$expected"
  if [ "$(uname -s)" = Darwin ]; then
    printf '%s  %s\n' "$expected" "$asset" | shasum -a 256 -c -
  else
    printf '%s  %s\n' "$expected" "$asset" | sha256sum -c -
  fi
  mkdir -p "$HOME/.local/bin"
  install -m 755 "$asset" "$HOME/.local/bin/webextract-cli"
)
export PATH="$HOME/.local/bin:$PATH"
webextract-cli version
```

</details>

<details>
<summary>Download and verify in Windows PowerShell</summary>

Run these commands in an empty directory. They save the verified executable
as `webextract-cli.exe` in the current directory.

```powershell
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$base = 'https://github.com/lexmount/webextract-cli-rs/releases/download/v0.1.0'
$asset = 'webextract-cli-v0.1.0-x86_64-pc-windows-msvc.exe'
Invoke-WebRequest -UseBasicParsing "$base/$asset" -OutFile $asset
Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS" -OutFile SHA256SUMS
$entry = Get-Content SHA256SUMS | Where-Object { $_ -match ("\s+\*?" + [regex]::Escape($asset) + '$') }
if (!$entry -or (Get-FileHash $asset -Algorithm SHA256).Hash -ne ($entry -split '\s+')[0]) {
  throw 'SHA-256 verification failed'
}
Move-Item $asset .\webextract-cli.exe -Force
.\webextract-cli.exe version
```

</details>

## Use

Sign in through your browser or set `LEXMOUNT_PROJECT_ID` and
`LEXMOUNT_API_KEY` for the same project. Skip the login command if you
already set both variables.

### Extract a heading

On macOS and Linux, pass a small schema directly on the command line.

```sh
webextract-cli auth login --open
webextract-cli extract --url https://example.com \
  --schema '{"type":"object","properties":{"heading":{"type":"string"}},"required":["heading"]}' \
  --instruction 'Extract the main heading.'
```

In Windows PowerShell, use a UTF-8 file to preserve JSON quoting.
The CLI accepts UTF-8 with or without a byte order mark (BOM).

```powershell
.\webextract-cli.exe auth login --open
'{"type":"object","properties":{"heading":{"type":"string"}},"required":["heading"]}' |
  Set-Content -Encoding UTF8 schema.json
.\webextract-cli.exe extract --url https://example.com --schema-file schema.json --instruction 'Extract the main heading.'
```

Both commands return the heading as a JSON object.

```json
{
  "heading": "Example Domain"
}
```

### Extract a list

Use `--schema-file -` to read a schema from stdin. This example returns
an array of books in page order.

```sh
webextract-cli extract --url https://books.toscrape.com/ \
  --instruction 'Extract the first three books in page order. Include the currency symbol in the price.' \
  --schema-file - <<'JSON'
{
  "type": "array",
  "items": {
    "type": "object",
    "properties": {
      "title": {"type": "string"},
      "price": {"type": "string"}
    },
    "required": ["title", "price"]
  }
}
JSON
```

Supply exactly one schema using `--schema`, `--schema-file PATH` or
`--schema-file -`. The schema itself must be a JSON object. It can describe
an object, an array or a scalar. The service interprets the schema and any
optional `--instruction`. The CLI passes the result through without a second
schema validation step.

### Reuse a snapshot

Use `--format json-full` to keep the complete API response, including
`metadata.dom_id` when available. Pass the ID to a second extraction to use
the same page content. A DOM ID from Web Fetch also works.

```bash
webextract-cli extract --url https://example.com \
  --schema '{"type":"string","description":"Main heading"}' \
  --format json-full > response.json

dom_id="$(jq -er '.metadata.dom_id' response.json)" &&
  webextract-cli extract --dom-id "$dom_id" \
    --schema '{"type":"object","properties":{"heading":{"type":"string"}},"required":["heading"]}' \
    --instruction 'Extract the main heading.'
```

| Option | Behavior |
| --- | --- |
| `--url URL`, `--dom-id ID` | Provide an HTTP(S) URL or a snapshot ID. If both are present, the service uses the snapshot. |
| `--instruction TEXT` | Specify filters, order, units or other extraction details. |
| `--timeout-ms MS` | Client timeout in milliseconds, default 60000. The server has its own limits. |
| `--format json` | Print only `result` by default. Strings stay quoted, and `0`, `false` and `null` retain their JSON types. |
| `--format json-full` | Print the full response, including request ID and metadata when available. |
| `--include-trace`, `--include-raw-dom` | Request diagnostics with `json-full` only. Raw content may be large or sensitive. |

Both output modes send `extract.format = "json"` to `POST /v1/extract`.
The CLI exits with `0` on success, `2` for invalid arguments or schema input,
and `1` for file, configuration, network or API errors. Failed extractions
leave stdout empty and write diagnostics to stderr.
See [Troubleshooting](skills/lexmount-webextract/references/troubleshooting.md).

## Authentication and configuration

Browser login uses PKCE and stores credentials separately from Web Fetch in
`~/.config/lexmount/webextract-cli/credentials.json` with mode `0600` on Unix.
Setting `XDG_CONFIG_HOME` replaces the `~/.config` portion of this path.
Environment variables take precedence over the file. Explicit Rust SDK
builder options take precedence over both.

| Variable | Purpose |
| --- | --- |
| `LEXMOUNT_PROJECT_ID`, `LEXMOUNT_API_KEY` | Credentials for one Lexmount project |
| `LEXMOUNT_WEBEXTRACT_BASE_URL` | API endpoint, defaults to the saved address or `https://api.lexmount.cn` |
| `LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL` | Login site, defaults to `https://browser.lexmount.cn` |
| `LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE` | Override the credentials file location |

```bash
webextract-cli auth login --open --client-name "My Agent"
webextract-cli auth status
webextract-cli capabilities --json
```

Omit `--open` to print the login URL and open it in a browser on the same
machine. Use `auth status` to check local configuration without printing the
API key. Use `auth clear-credentials` to delete the local Web Extract login.

## Rust SDK

`ExtractRequest::new` takes a URL, a DOM ID and a JSON Schema. The blocking
`Client::extract` method returns the complete API response on success.
An HTTP failure, a non-null `error` or a missing `result` returns an error.

```rust
use lexmount_webextract::{Client, ExtractRequest, Result};
use serde_json::json;

fn main() -> Result<()> {
    let mut request = ExtractRequest::new(
        Some("https://example.com"),
        None,
        json!({"type": "string"}),
    )?;
    request.instruction = Some("Extract the main heading.".into());
    let response = Client::from_env()?.extract(&request)?;
    println!("{}", response["result"]);
    Ok(())
}
```

## Agent Skill package

Verify the Skill ZIP against `SHA256SUMS` and extract it directly into the
agent's Skill directory. For Codex, check that the resulting path is
`~/.agents/skills/lexmount-webextract/SKILL.md`. Run the following commands
from the directory containing [SKILL.md](skills/lexmount-webextract/SKILL.md).

| Platform | Install or update | Check installation |
| --- | --- | --- |
| macOS and Linux | `sh scripts/bootstrap.sh` | `sh scripts/doctor.sh` |
| Windows PowerShell | `.\scripts\bootstrap.ps1` | `.\scripts\doctor.ps1` |

The archive contains eight files, including three references and four scripts.
Bootstrap downloads the pinned executable from Tencent Cloud COS, verifies its
SHA-256 digest and installs it under `bin/`. If needed, run `auth login --open`
with that executable. The doctor checks the credentials and Skill files locally.
Look for `ok: true` and a `pass` status for both `credentials` and `agent_skill`.
Run an extraction to verify API access.

## Build and test

Use stable Rust with support for the 2024 edition. Run the following commands
from the repository root to build the CLI and the reproducible Skill ZIP.

```bash
cargo build --release --locked
./target/release/webextract-cli version
./scripts/package-skill.sh
unzip -l dist/lexmount-webextract.zip
```

On macOS with Xcode Command Line Tools, build both architectures and combine
them into a single Universal executable.

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
./scripts/build-macos-universal.sh
./target/universal-apple-darwin/release/webextract-cli version
```

Run the local checks on Linux x64 or macOS.

```bash
cargo fmt --all -- --check
cargo test --all-targets --locked
cargo test --doc --locked
cargo clippy --all-targets --locked -- -D warnings
sh tests/skill.sh target/release/webextract-cli
```

The tests use local API responses and download fixtures. Linux installation
tests also require `jq`. On Windows x64, run `tests\skill.ps1 -Binary <path-to-exe>`
in Windows PowerShell 5.1.

## Release

Prepare `releases/vX.Y.Z.md` and keep the tag, `Cargo.toml` and both bootstrap
scripts on the same version. Check the CI and release-check workflows on
`main` before tagging. The [release workflow](.github/workflows/release.yml)
signs and notarizes the Universal binary, builds the Windows and Linux
executables and publishes all three with the Skill ZIP and `SHA256SUMS`.

The `macos-release` environment provides the Developer ID certificate and
notarization credentials. The `cos-release` environment supplies
`TENCENT_CLOUD_SECRET_ID`, `TENCENT_CLOUD_SECRET_KEY`, `COS_BUCKET`,
`COS_REGION`, `COS_PUBLIC_BASE_URL` and `COS_OBJECT_PREFIX`. COS hosts the
three binaries and a separate checksum manifest under
`releases/webextract-cli/vX.Y.Z/`.

After publication, the workflow installs the public Skill on all three
platforms and compares each COS binary with its GitHub release asset.
Use `bash tests/release.sh v0.1.0` to repeat the check locally with `jq`
and Bash (Git Bash on Windows). This test makes no extraction requests.

## License

[MIT](LICENSE)
