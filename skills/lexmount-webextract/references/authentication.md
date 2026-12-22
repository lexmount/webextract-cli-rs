# Authentication

Run `auth status` using the Skill-local CLI for a redacted view of configured credentials. This checks local configuration only. If credentials are missing, use the same binary to run `auth login --open --client-name "Agent name"`. Pass the actual agent name when available or omit the option for the default `Agent`.

The user approves access in their browser. The CLI uses PKCE and a loopback callback with a five-minute default timeout. Without `--open`, open the printed login URL on the machine running the CLI. Keep keys out of chat and Skill files.

After login, rerun the local doctor script. The credentials check and the installed Skill check should both pass. The login file belongs to Web Extract. Only clear it on a user request to disconnect or replace credentials.

| Variable | Purpose |
| --- | --- |
| `LEXMOUNT_API_KEY` and `LEXMOUNT_PROJECT_ID` | Matching project credentials, taking precedence over the file |
| `LEXMOUNT_WEBEXTRACT_BASE_URL` | API base, defaults to the saved endpoint or `https://api.lexmount.cn` |
| `LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL` | Login site, defaults to `https://browser.lexmount.cn` |
| `LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE` | Override the default `~/.config/lexmount/webextract-cli/credentials.json` or equivalent under `XDG_CONFIG_HOME` |
