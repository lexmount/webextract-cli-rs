# Lexmount Web Extract CLI (Rust)

Native Rust SDK and command-line client for extracting structured data from
web pages with JSON Schema.

## Build

```bash
cargo build --release --locked
./target/release/webextract-cli version
```

[The latest GitHub release](https://github.com/lexmount/webextract-cli-rs/releases/latest)
provides standalone binaries for macOS 11+ (Universal, Apple Silicon and Intel),
Windows x64 (MSVC) and Linux x64 (static musl). Verify the download against
`SHA256SUMS` with `shasum -a 256`, `Get-FileHash` or `sha256sum`, respectively.
Rename it to `webextract-cli` or `webextract-cli.exe` and add it to your `PATH`.
On macOS and Linux, run `chmod +x webextract-cli` first.

Set `LEXMOUNT_API_KEY` and `LEXMOUNT_PROJECT_ID` or run
`webextract-cli auth login --open`. PKCE login stores credentials in
`~/.config/lexmount/webextract-cli/credentials.json` with mode `0600` on Unix.
Use `LEXMOUNT_WEBEXTRACT_BASE_URL` to override the API endpoint.

## Use

```bash
webextract-cli extract --url https://example.com \
  --schema '{"type":"object","properties":{"heading":{"type":"string"}},"required":["heading"]}' \
  --instruction 'Extract the main heading.'
webextract-cli extract --dom-id 123 --schema-file schema.json
```

Provide a public URL or a saved DOM ID. Use `--schema` for inline JSON,
`--schema-file PATH` for a UTF-8 file or `--schema-file -` for stdin.
The default output is the extracted JSON value, such as
`{"heading":"Example Domain"}`. Use `--format json-full` for the complete
response, including `metadata.dom_id` when available.
See the [command reference](skills/lexmount-webextract/references/commands.md)
for list extraction and PowerShell examples.

## Agent Skill package

Build the reproducible [Skill](skills/lexmount-webextract/SKILL.md) ZIP locally
or download it from the release.

```bash
./scripts/package-skill.sh
```

Extract the eight files directly into the agent's Skill directory. From the
directory containing `SKILL.md`, run `sh scripts/bootstrap.sh` on macOS or Linux
or `.\scripts\bootstrap.ps1` in Windows PowerShell. Bootstrap downloads the pinned
CLI from Tencent Cloud COS and verifies its SHA-256 digest. Run the matching
doctor script to check [credentials](skills/lexmount-webextract/references/authentication.md)
and [troubleshoot setup](skills/lexmount-webextract/references/troubleshooting.md).

Tagged releases publish the Skill ZIP, `SHA256SUMS` and three binaries. The
`macos-release` GitHub environment supplies the Developer ID certificate and
notarization credentials for the Universal binary. The `cos-release` environment
supplies the [release workflow](.github/workflows/release.yml) with the Tencent
Cloud credentials and bucket settings for the three platform downloads.
