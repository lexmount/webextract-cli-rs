use std::{fs, path::Path, process::Command};

use serde_json::Value;
use tempfile::tempdir;

const SKILL_ARCHIVE_FILES: [&str; 8] = [
    "SKILL.md",
    "references/authentication.md",
    "references/commands.md",
    "references/troubleshooting.md",
    "scripts/bootstrap.ps1",
    "scripts/bootstrap.sh",
    "scripts/doctor.ps1",
    "scripts/doctor.sh",
];

fn write_complete_skill(root: &Path) {
    for relative in SKILL_ARCHIVE_FILES {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("manifest file has a parent"))
            .expect("create Skill directory");
        fs::write(path, relative).expect("write Skill manifest file");
    }
}

fn isolated_cli(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_webextract-cli"));
    command
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env_remove("LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE")
        .env_remove("CODEX_HOME")
        .env_remove("CLAUDE_SKILL_DIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEBUDDY_SKILL_DIR")
        .env_remove("LEXMOUNT_PROJECT_ID")
        .env_remove("LEXMOUNT_API_KEY")
        .env_remove("LEXMOUNT_WEBEXTRACT_BASE_URL")
        .env_remove("LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL");
    command
}

fn check<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .expect("doctor checks array")
        .iter()
        .find(|check| check["name"] == name)
        .unwrap_or_else(|| panic!("missing doctor check {name}"))
}

#[test]
fn doctor_cli_accepts_a_complete_claude_skill_and_environment_credentials() {
    let temp = tempdir().expect("temporary directory");
    let skill_root = temp.path().join("claude-skill");
    write_complete_skill(&skill_root);
    let credentials_path = temp.path().join("missing-credentials.json");

    let output = isolated_cli(temp.path())
        .env("CLAUDE_SKILL_DIR", &skill_root)
        .env("LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE", credentials_path)
        .env("LEXMOUNT_PROJECT_ID", "project-integration")
        .env("LEXMOUNT_API_KEY", "secret-integration")
        .env("LEXMOUNT_WEBEXTRACT_BASE_URL", "https://api.example.test")
        .args(["doctor", "--json"])
        .output()
        .expect("run doctor");

    assert!(
        output.status.success(),
        "doctor stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).expect("doctor JSON");
    assert_eq!(report["ok"], true);
    assert_eq!(check(&report, "credentials")["status"], "pass");
    assert_eq!(check(&report, "agent_skill")["status"], "pass");
    assert_eq!(
        check(&report, "agent_skill")["selected"]["sources"][0],
        "claude_skill_dir"
    );
}

#[test]
fn doctor_cli_reports_corrupt_credentials_as_json_with_a_skill_local_repair() {
    let temp = tempdir().expect("temporary directory");
    let skill_root = temp.path().join("claude-skill");
    write_complete_skill(&skill_root);
    let credentials_path = temp.path().join("credentials.json");
    fs::write(&credentials_path, b"{not-json").expect("write corrupt credentials");
    let connect_base_url = "https://browser.example.test";

    let output = isolated_cli(temp.path())
        .env("CLAUDE_SKILL_DIR", &skill_root)
        .env("LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE", &credentials_path)
        .env("LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL", connect_base_url)
        .args(["doctor", "--json"])
        .output()
        .expect("run doctor");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).expect("doctor JSON");
    assert_eq!(report["ok"], false);

    let credentials = check(&report, "credentials");
    assert_eq!(credentials["status"], "fail");
    assert!(
        credentials["message"]
            .as_str()
            .expect("credentials error")
            .contains("Failed to load credentials file")
    );
    let repair = &credentials["repair"];
    assert!(Path::new(repair["executable"].as_str().expect("repair executable")).is_absolute());
    assert_eq!(
        repair["arguments"],
        serde_json::json!([
            "auth",
            "login",
            "--open",
            "--connect-base-url",
            connect_base_url
        ])
    );
    assert_eq!(check(&report, "agent_skill")["status"], "pass");
}

#[test]
fn authentication_is_independent_and_environment_takes_priority() {
    let dir = tempdir().unwrap();
    let config = dir.path().join(".config/lexmount");
    let other = config.join("webfetch-cli/credentials.json");
    let own = config.join("webextract-cli/credentials.json");
    let data = serde_json::json!({
        "project_id":"file-project", "api_key":"secret-from-file", "api_base_url":"https://example.test"
    }).to_string();
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, &data).unwrap();
    let status = |env: bool| {
        let mut command = isolated_cli(dir.path());
        command.env("LEXMOUNT_WEBFETCH_CREDENTIALS_FILE", &other);
        if env {
            command
                .env("LEXMOUNT_PROJECT_ID", "env-project")
                .env("LEXMOUNT_API_KEY", "secret-from-env")
                .env("LEXMOUNT_WEBEXTRACT_BASE_URL", "https://env.example.test/");
        }
        let output = command.args(["auth", "status"]).output().unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert!(!String::from_utf8_lossy(&output.stdout).contains("secret-from-"));
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert_eq!(status(false)["authenticated"], false);
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, &data).unwrap();
    let stored = status(false);
    assert_eq!(Path::new(stored["credentials_file"].as_str().unwrap()), own);
    assert_eq!(stored["sources"]["api_key"], "credentials_file");
    assert_eq!(stored["project_id"], "file-project");
    let active = status(true);
    assert_eq!(active["sources"]["api_key"], "env");
    assert_eq!(active["project_id"], "env-project");
    assert_eq!(active["api_base_url"], "https://env.example.test");
    let clear = isolated_cli(dir.path())
        .args(["auth", "clear-credentials"])
        .output()
        .unwrap();
    assert!(clear.status.success());
    assert!(!own.exists());
    assert_eq!(fs::read_to_string(other).unwrap(), data);
}

#[test]
fn capabilities_describe_the_extract_cli() {
    let dir = tempdir().unwrap();
    let out = isolated_cli(dir.path())
        .args(["capabilities", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let caps: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(caps["default_format"], "json");
    assert_eq!(caps["formats"], serde_json::json!(["json", "json-full"]));
    assert!(caps["commands"].get("dump-dom").is_none());
    let extract = &caps["commands"]["extract"];
    assert_eq!(extract["stdin"], "--schema-file -");
    assert_eq!(extract["default_output"], "result");
    assert_eq!(extract["default_timeout_ms"], 60000);
}

#[test]
fn login_round_trips_through_loopback_and_rejects_a_mismatched_state() {
    use httpmock::{Method::POST, MockServer};
    use serde_json::json;
    use std::{collections::HashMap, io::BufReader, process::Stdio, time::Duration};
    use url::Url;

    for valid in [true, false] {
        let dir = tempdir().unwrap();
        let server = MockServer::start();
        let mut child = isolated_cli(dir.path())
            .env("LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL", server.base_url())
            .args([
                "auth",
                "login",
                "--timeout-seconds",
                "10",
                "--client-name",
                "Test Agent",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut events =
            serde_json::Deserializer::from_reader(BufReader::new(child.stdout.take().unwrap()))
                .into_iter::<Value>();
        let event = events.next().unwrap().unwrap();
        let login = Url::parse(event["login_url"].as_str().unwrap()).unwrap();
        let query: HashMap<_, _> = login.query_pairs().collect();
        assert_eq!(login.path(), "/connect/codex");
        assert_eq!(query["client_name"], "Test Agent");
        assert_eq!(query["code_challenge_method"], "S256");
        assert_eq!(query["code_challenge"].len(), 43);
        assert_eq!(query["scope"], "browser:read");
        let mut callback = Url::parse(&query["redirect_uri"]).unwrap();
        assert_eq!(callback.host_str(), Some("127.0.0.1"));
        assert_eq!(callback.path(), "/callback");
        let exchange = server.mock(|when,then| {
            when.method(POST).path("/api/connect/codex/exchange")
                .json_body_partial(json!({"code":"test-code","redirect_uri":callback.as_str()}).to_string())
                .body_contains("code_verifier");
            then.status(200).json_body(json!({"credential":{
                "api_key":"private-login-key", "project_id":"project-id","api_base_url":"https://api.example.test"
            }}));
        });
        let state = if valid {
            query["state"].as_ref()
        } else {
            "wrong"
        };
        callback
            .query_pairs_mut()
            .append_pair("state", state)
            .append_pair("code", "test-code");
        reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
            .get(callback)
            .send()
            .unwrap()
            .error_for_status()
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let path = dir
            .path()
            .join(".config/lexmount/webextract-cli/credentials.json");
        if valid {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let saved = events.next().unwrap().unwrap();
            assert_eq!(saved["credentials_saved"], true);
            assert!(!saved.to_string().contains("private-login-key"));
            assert_eq!(
                lexmount_webextract::auth::load_credentials(Some(&path))
                    .unwrap()
                    .unwrap()
                    .api_key,
                "private-login-key"
            );
            exchange.assert();
        } else {
            assert_eq!(output.status.code(), Some(1));
            assert!(String::from_utf8_lossy(&output.stderr).contains("state mismatch"));
            assert!(!path.exists());
            exchange.assert_hits(0);
        }
    }
}
