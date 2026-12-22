use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
    time::Duration,
};

use httpmock::{Method::POST, MockServer};
use lexmount_webextract::{Client, ExtractRequest};
use serde_json::{Value, json};
use tempfile::tempdir;

const URL: &str = "https://example.com";
const KEY: &str = "test-api-key";

fn extract(server: &MockServer) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_webextract-cli"));
    command
        .env("LEXMOUNT_PROJECT_ID", "project-1")
        .env("LEXMOUNT_API_KEY", KEY)
        .env(
            "LEXMOUNT_WEBEXTRACT_BASE_URL",
            format!("{}/", server.base_url()),
        )
        .env(
            "LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE",
            "unused-test-credentials",
        )
        .arg("extract");
    command
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn failure(output: Output, code: i32) -> String {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty());
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(!message.is_empty());
    assert!(!message.contains(KEY));
    message
}

#[test]
fn inline_schema_and_instruction_return_just_the_result() {
    let server = MockServer::start();
    let schema = json!({
        "type": "object",
        "properties": {"heading": {"type": "string"}},
        "required": ["heading"]
    });
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/v1/extract")
            .header("x-project-id", "project-1")
            .header("x-api-key", KEY)
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .json_body(json!({
                "extract": {
                    "url": URL,
                    "format": "json",
                    "options": {"schema": schema, "instruction": "提取标题\n保留原文"}
                }
            }));
        then.status(200).json_body(json!({
            "result": {"heading":"Example Domain"}, "request_id":"req-1", "metadata":{"dom_id":"123"}
        }));
    });
    let output = extract(&server)
        .args([
            "--url",
            URL,
            "--schema",
            &schema.to_string(),
            "--instruction",
            " 提取标题\n保留原文 ",
        ])
        .output()
        .unwrap();
    mock.assert();
    assert_eq!(success(output), json!({"heading":"Example Domain"}));
}

#[test]
fn schema_file_reuses_dom_and_can_include_diagnostics() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("list schema.json");
    let schema =
        json!({"type":"array","items":{"type":"object","properties":{"price":{"type":"number"}}}});
    fs::write(&path, schema.to_string()).unwrap();
    let server = MockServer::start();
    let full = json!({
        "result":[{"price": 19.99}], "request_id":"req-2",
        "metadata":{"dom_id":"123"}, "trace":[{"stage":"extract"}], "raw_dom":"<main>19.99</main>"
    });
    let mock = server.mock(|when, then| {
        when.method(POST).path("/v1/extract").json_body(json!({
            "extract":{"dom_id":"123","format":"json","options":{"schema":schema}},
            "trace":{"include_steps":true, "include_raw_dom":true}
        }));
        then.status(200).json_body(full.clone());
    });
    let output = extract(&server)
        .args(["--dom-id", "123", "--schema-file"])
        .arg(&path)
        .args([
            "--format",
            "json-full",
            "--include-trace",
            "--include-raw-dom",
            "--instruction",
            "  ",
        ])
        .output()
        .unwrap();
    mock.assert();
    assert_eq!(success(output), full);
}

#[test]
fn utf8_bom_is_accepted_in_schema_files_and_stdin() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("schema.json");
    let schema = json!({"type":"string", "description":"网页\u{feff}标题"});
    let text = format!("\u{feff}{schema}\r\n");
    fs::write(&path, &text).unwrap();
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST).path("/v1/extract").json_body(json!({
            "extract":{"url":URL,"format":"json","options":{"schema":schema}}
        }));
        then.status(200)
            .json_body(json!({"result":"Example Domain"}));
    });

    let output = extract(&server)
        .args(["--url", URL, "--schema-file"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(success(output), "Example Domain");

    let mut child = extract(&server)
        .args(["--url", URL, "--schema-file", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    assert_eq!(success(child.wait_with_output().unwrap()), "Example Domain");
    mock.assert_hits(2);
}

#[test]
fn stdin_keeps_both_sources_and_omits_unrequested_fields() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/v1/extract")
            .json_body(json!({
                "extract":{"url": URL, "dom_id":"dom", "format":"json", "options":{"schema":{"type":"boolean"}}}
            }));
        then.status(200).json_body(json!({"result":false}));
    });
    let mut child = extract(&server)
        .args([
            "--url",
            URL,
            "--dom-id",
            "dom",
            "--schema-file",
            "-",
            "--format",
            "json",
            "--timeout-ms",
            "10000",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"type":"boolean"}"#)
        .unwrap();
    let output = child.wait_with_output().unwrap();
    mock.assert();
    assert_eq!(success(output), false);
}

#[test]
fn preserves_any_json_result_including_explicit_null_and_large_integers() {
    let server = MockServer::start();
    for raw in [
        "null",
        "false",
        "0",
        r#""a string""#,
        "[]",
        "{}",
        "9007199254740993",
        "123456789012345678901234567890",
        r#"[{"nested":{"error":"user data","result":null}}]"#,
    ] {
        let mut mock = server.mock(|when, then| {
            when.path("/v1/extract");
            then.status(200)
                .body(format!(r#"{{"result":{raw},"error":null}}"#));
        });
        let output = extract(&server)
            .args(["--dom-id", "123", "--schema", "{}"])
            .output()
            .unwrap();
        assert_eq!(success(output).to_string(), raw);
        mock.delete();
    }
}

#[test]
fn sdk_returns_the_full_payload_and_selects_trace_fields_independently() {
    let server = MockServer::start();
    let client = Client::builder()
        .api_key(KEY)
        .project_id("test")
        .base_url(server.base_url())
        .build()
        .unwrap();
    let schema = json!({"type":"null"});
    let mut request = ExtractRequest::new(Some(URL), None, schema.clone()).unwrap();
    for field in ["include_steps", "include_raw_dom"] {
        request.include_trace = field == "include_steps";
        request.include_raw_dom = field == "include_raw_dom";
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/v1/extract")
                .header("x-project-id", "test")
                .json_body(json!({
                    "extract":{"url":URL,"format":"json","options":{"schema":schema}},
                    "trace":{(field):true}
                }));
            then.status(200)
                .json_body(json!({"result":null,"metadata":{"dom_id":"snap"}}));
        });
        let response = client.extract(&request).unwrap();
        mock.assert();
        assert_eq!(
            response,
            json!({"result":null,"metadata":{"dom_id":"snap"}})
        );
    }
}

#[test]
fn invalid_arguments_do_not_reach_the_api() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.any_request();
        then.status(500);
    });
    for args in [
        &["--url", URL][..],
        &["--schema", "{}"],
        &["--url", URL, "--schema", "{}", "--schema-file", "-"],
        &["--dom-id", " ", "--schema", "{}"],
        &["--url", "file:///local", "--schema", "{}"],
        &["--url", URL, "--schema", "{}", "--format", "md"],
        &["--url", URL, "--schema", "{}", "--timeout-ms", "0"],
        &["--url", URL, "--schema", "{}", "--include-trace"],
        &["--url", URL, "--schema", "{}", "--include-raw-dom"],
    ] {
        failure(extract(&server).args(args).output().unwrap(), 2);
    }
    for invalid in ["{", "", "{} {}", "true", "null", "42", "[]", r#""text""#] {
        let output = extract(&server)
            .args(["--url", URL, "--schema", invalid])
            .output()
            .unwrap();
        assert!(failure(output, 2).to_lowercase().contains("schema"));
    }
    let dir = tempdir().unwrap();
    let path = dir.path().join("missing.json");
    let file = || {
        extract(&server)
            .args(["--url", URL, "--schema-file"])
            .arg(&path)
            .output()
            .unwrap()
    };
    assert!(failure(file(), 1).contains("missing.json"));
    fs::write(&path, "[]").unwrap();
    assert!(failure(file(), 2).contains("JSON object"));
    for invalid in ["\u{feff}", "\u{feff}\u{feff}{}", "\u{feff}{"] {
        fs::write(&path, invalid).unwrap();
        assert!(failure(file(), 2).contains("Invalid JSON"));
    }
    mock.assert_hits(0);
}

#[test]
fn errors_keep_http_status_and_request_id_off_stdout() {
    let server = MockServer::start();
    for (status, body, expected) in [
        (
            400,
            r#"{"error":{"code":"invalid_request","stage":"input","message":"bad schema"},"request_id":"body-id"}"#,
            "bad schema code=invalid_request stage=input request_id=body-id",
        ),
        (
            401,
            r#"{"message":"Invalid credentials test-api-key","code":"unauthorized"}"#,
            "Invalid credentials [REDACTED] code=unauthorized request_id=header-id",
        ),
        (
            422,
            r#"{"error":{"code":"json_extract_empty_html"}}"#,
            "code=json_extract_empty_html",
        ),
        (
            502,
            r#"{"error":"json_extract_failed"}"#,
            "json_extract_failed",
        ),
        (
            503,
            r#"{"error":{"code":"json_extract_unavailable"}}"#,
            "code=json_extract_unavailable",
        ),
        (
            504,
            r#"{"error":{"code":"json_extract_timeout"}}"#,
            "code=json_extract_timeout",
        ),
        (
            502,
            "<html>Gateway failed</html>",
            "Expected a JSON response request_id=header-id",
        ),
        (
            200,
            r#"{"result":null,"error":{"message":"failed"}}"#,
            "failed request_id=header-id",
        ),
        (200, r#"{"metadata":{}}"#, "missing result"),
        (200, "not JSON", "Expected a JSON response"),
    ] {
        let mut mock = server.mock(|when, then| {
            when.path("/v1/extract");
            then.status(status)
                .header("X-Request-ID", "header-id")
                .body(body);
        });
        let output = extract(&server)
            .args(["--url", URL, "--schema", "{}", "--format", "json-full"])
            .output()
            .unwrap();
        let error = failure(output, 1);
        assert!(error.contains(&format!("HTTP {status}")), "{error}");
        assert!(error.contains(expected), "{error}");
        mock.delete();
    }
}

#[test]
fn timeout_is_a_runtime_failure() {
    let server = MockServer::start();
    let _mock = server.mock(|when, then| {
        when.path("/v1/extract");
        then.status(200)
            .delay(Duration::from_millis(600))
            .json_body(json!({"result":1}));
    });
    let output = extract(&server)
        .args(["--url", URL, "--schema", "{}", "--timeout-ms", "50"])
        .output()
        .unwrap();
    assert!(failure(output, 1).contains("timed out"));
}
