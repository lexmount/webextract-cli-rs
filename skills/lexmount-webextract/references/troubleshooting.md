# Troubleshooting

Extraction writes errors to stderr. Exit code `2` indicates invalid arguments or Schema input. Exit code `1` covers file, credential, network and service failures. Report the HTTP status, error code, stage and request ID when available. Omit keys and private page content.

| Symptom | Action |
| --- | --- |
| Missing executable or incomplete Skill | Reinstall the complete Skill ZIP if files are missing. Run the matching bootstrap, then the doctor script. Stop on a checksum mismatch. |
| Invalid Schema or `400 invalid_request` | Check the source and use a JSON object. To extract a list, use `{"type":"array","items":{...}}`. Avoid double-encoding the Schema. |
| 401 or 403 | Inspect `auth status` and [credential precedence](authentication.md). Check that the project and key match. |
| `422 json_extract_empty_html` | Check the public URL or snapshot for available content. A login wall may require an interactive browser. |
| `502 json_extract_failed` | Check with a smaller Schema and review the requested fields. |
| `503 json_extract_unavailable` | JSON extraction is unavailable on the configured endpoint. Check service configuration or try later. |
| `504 json_extract_timeout` or local timeout | Increasing `--timeout-ms` changes the client deadline only. Avoid repeated requests that may incur charges. |
| Missing fields | Check for restrictive instructions. Inspect `--format json-full` for metadata or reuse the snapshot with a refined Schema. |

Use `--format json-full --include-trace` for a diagnostic request. Raw DOM can be large or sensitive. Request it only when necessary.
