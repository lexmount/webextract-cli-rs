# Command reference

Replace `<cli>` with the absolute invocation from [SKILL.md](../SKILL.md).

```text
<cli> extract (--url URL | --dom-id ID) (--schema JSON | --schema-file PATH)
  [--instruction TEXT] [--timeout-ms MS] [--format json|json-full]
  [--include-trace] [--include-raw-dom]
<cli> version
<cli> capabilities --json
<cli> doctor --json
<cli> auth status
<cli> auth login [--open] [--client-name NAME] [--timeout-seconds 300]
  [--connect-base-url https://browser.lexmount.cn]
<cli> auth clear-credentials
```

Pass exactly one Schema source. The CLI accepts any JSON object as a Schema and delegates interpretation to the service. Setaria always receives `extract.format = "json"`. Client timeout defaults to 60,000 ms.

## Article list from stdin

```sh
"<skill-root>/bin/webextract-cli" extract \
  --url https://news.ycombinator.com/ --schema-file - \
  --instruction "Keep the top five stories in page order. Resolve links to absolute URLs." <<'JSON'
{
  "type": "array",
  "items": {
    "type": "object",
    "properties": {"title": {"type": "string"}, "url": {"type": "string"}},
    "required": ["title", "url"]
  }
}
JSON
```

## Nested records from a file

For product pages, save a schema like this in `product.json`. Omit the offer when no price is shown.

```json
{
  "type": "object",
  "properties": {
    "name": {"type": "string"},
    "offer": {
      "type": "object",
      "properties": {"amount": {"type": "number"}, "currency": {"type": "string"}},
      "required": ["amount", "currency"]
    }
  },
  "required": ["name"]
}
```

```powershell
& "<skill-root>\bin\webextract-cli.exe" extract --url $productUrl --schema-file product.json --instruction "Use the current price. Omit the offer if unavailable."
```

## Reuse a snapshot

Choose `--format json-full` on the first request if you need `metadata.dom_id`. A Web Fetch snapshot ID works too. Replace `123` with the returned ID. Both URL and ID can be supplied, and the snapshot takes precedence.

```sh
"<skill-root>/bin/webextract-cli" extract --dom-id 123 \
  --schema '{"type":"string","description":"Main page heading"}'
```

Default `--format json` prints the extracted value. `json-full` includes the full API envelope. Explicitly add `--include-trace` for execution steps or `--include-raw-dom` for original HTML only when needed. Both require `json-full`.
