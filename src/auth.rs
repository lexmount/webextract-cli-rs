use std::{
    collections::HashMap,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

use crate::{Error, Result, client::DEFAULT_API_BASE_URL};

pub const DEFAULT_CONNECT_BASE_URL: &str = "https://browser.lexmount.cn";
pub const DEFAULT_CLIENT_NAME: &str = "Agent";
pub const CONNECT_BASE_URL_ENV: &str = "LEXMOUNT_WEBEXTRACT_CONNECT_BASE_URL";
pub const CREDENTIALS_FILE_ENV: &str = "LEXMOUNT_WEBEXTRACT_CREDENTIALS_FILE";
pub const DEFAULT_SCOPES: &[&str] = &["browser:read"];

#[derive(Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub project_id: String,
    pub api_base_url: String,
    pub api_key: String,
    #[serde(default)]
    pub scope: Vec<String>,
    #[serde(default)]
    pub saved_at: Option<u64>,
}

pub fn credentials_path(override_path: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = override_path {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os(CREDENTIALS_FILE_ENV) {
        return Ok(PathBuf::from(path));
    }
    let root = if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(xdg)
    } else {
        dirs::home_dir()
            .ok_or_else(|| Error::Config("home directory is unavailable".into()))?
            .join(".config")
    };
    Ok(root.join("lexmount/webextract-cli/credentials.json"))
}

pub fn load_credentials(path: Option<&Path>) -> Result<Option<Credentials>> {
    let path = credentials_path(path)?;
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|err| {
            Error::Config(format!(
                "Invalid credential file at line {}, column {}",
                err.line(),
                err.column()
            ))
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn save_credentials(credentials: &Credentials, path: Option<&Path>) -> Result<PathBuf> {
    let path = credentials_path(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    // NamedTempFile creates a private file (0600 on Unix) before writing any key.
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut tmp, credentials)?;
    tmp.persist(&path).map_err(|e| e.error)?;
    Ok(path)
}

pub fn clear_credentials(path: Option<&Path>) -> Result<bool> {
    let path = credentials_path(path)?;
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn build_login_url(
    connect_base_url: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
    client_name: &str,
) -> Result<Url> {
    let connect_base_url = connect_base_url.trim_end_matches('/');
    let mut login_url = Url::parse(&format!("{connect_base_url}/connect/codex"))
        .map_err(|e| Error::Config(format!("invalid connect base URL: {e}")))?;
    let client_name = if client_name.trim().is_empty() {
        DEFAULT_CLIENT_NAME
    } else {
        client_name
    };
    login_url
        .query_pairs_mut()
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("scope", &DEFAULT_SCOPES.join(" "))
        .append_pair("client_name", client_name);
    Ok(login_url)
}

pub fn login(
    connect_base_url: &str,
    client_name: &str,
    timeout: Duration,
    open_browser: bool,
    path: Option<&Path>,
) -> Result<Value> {
    let connect_base_url = connect_base_url.trim_end_matches('/');
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let redirect_uri = format!(
        "http://127.0.0.1:{}/callback",
        listener.local_addr()?.port()
    );
    let verifier = random_urlsafe(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_urlsafe(24);
    let login_url = build_login_url(
        connect_base_url,
        &redirect_uri,
        &state,
        &challenge,
        client_name,
    )?;
    if open_browser {
        open::that(login_url.as_str()).map_err(|e| Error::Io(std::io::Error::other(e)))?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "ok": true, "login_url": login_url.as_str(),
            "opened_browser": open_browser, "callback_timeout_seconds": timeout.as_secs(),
        }))?
    );
    io::stdout().flush()?;

    let started = Instant::now();
    let callback = loop {
        if started.elapsed() >= timeout {
            return Err(Error::Timeout(
                "Timed out waiting for browser authorization callback.".into(),
            ));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut line = String::new();
                BufReader::new((&stream).take(16_384)).read_line(&mut line)?;
                let Some(target) = line
                    .strip_prefix("GET ")
                    .and_then(|s| s.split_whitespace().next())
                    .filter(|target| target.starts_with("/callback?"))
                else {
                    let _ =
                        stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
                    continue;
                };
                let callback = Url::parse(&format!("http://127.0.0.1{target}"))
                    .map_err(|e| Error::Config(format!("invalid OAuth callback: {e}")))?;
                let body = b"Lexmount Web Extract login received. You can close this tab.";
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )?;
                stream.write_all(body)?;
                break callback;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100))
            }
            Err(e) => return Err(e.into()),
        }
    };
    let query: HashMap<_, _> = callback.query_pairs().collect();
    if query.get("state").map(|v| v.as_ref()) != Some(state.as_str()) {
        return Err(Error::Authentication("OAuth state mismatch".into()));
    }
    let code = query.get("code").ok_or_else(|| {
        Error::Authentication(
            query
                .get("error")
                .map(ToString::to_string)
                .unwrap_or_else(|| "callback did not include an authorization code".into()),
        )
    })?;
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .post(format!("{connect_base_url}/api/connect/codex/exchange"))
        .json(&json!({"code":code,"code_verifier":verifier,"redirect_uri":redirect_uri}))
        .send()?;
    let status = response.status();
    let payload: Value = response.json()?;
    if !status.is_success() {
        return Err(Error::Api {
            status: status.as_u16(),
            message: payload
                .get("message")
                .or_else(|| payload.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("credential exchange failed")
                .into(),
            body: Some(payload),
        });
    }
    let credential = payload.get("credential").unwrap_or(&payload);
    let project_id = credential
        .get("project_id")
        .or_else(|| payload.get("project_id"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let api_key = credential
        .get("api_key")
        .or_else(|| payload.get("api_key"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if project_id.is_empty() || api_key.is_empty() {
        return Err(Error::Authentication(
            "Connect exchange did not return project_id and api_key.".into(),
        ));
    }
    let api_base_url = credential
        .get("api_base_url")
        .or_else(|| payload.get("api_base_url"))
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_API_BASE_URL)
        .trim_end_matches('/');
    if is_internal_api_base_url(api_base_url) {
        return Err(Error::Authentication(
            "credential exchange returned an internal API base URL".into(),
        ));
    }
    let scope = match payload.get("scope").or_else(|| credential.get("scope")) {
        Some(Value::Array(v)) => v
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        Some(Value::String(v)) => v.split_whitespace().map(str::to_owned).collect(),
        _ => DEFAULT_SCOPES.iter().map(|v| (*v).to_owned()).collect(),
    };
    let credentials = Credentials {
        project_id: project_id.into(),
        api_base_url: api_base_url.into(),
        api_key: api_key.into(),
        scope,
        saved_at: Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        ),
    };
    let saved = save_credentials(&credentials, path)?;
    Ok(json!({
        "ok": true, "credentials_saved": true, "credentials_file": saved,
        "project_id": credentials.project_id, "api_base_url": credentials.api_base_url,
        "scope": credentials.scope, "api_key_redacted": true,
    }))
}

fn random_urlsafe(size: usize) -> String {
    let mut bytes = vec![0_u8; size];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn is_internal_api_base_url(value: &str) -> bool {
    let host = Url::parse(value)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| value.split('/').next().unwrap_or(value).to_owned())
        .trim_end_matches('.')
        .to_ascii_lowercase();
    host.contains(".svc.") || host.ends_with(".svc") || host.ends_with(".cluster.local")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rejects_internal_cluster_api_hosts() {
        assert!(is_internal_api_base_url(
            "http://webextract.default.svc.cluster.local"
        ));
        assert!(!is_internal_api_base_url("https://api.lexmount.cn"));
    }

    #[test]
    fn login_url_encodes_and_round_trips_client_name() {
        let client_name = "Claude Code 中文 &/?/#/%/+";
        let login_url = build_login_url(
            "https://browser.lexmount.cn",
            "http://127.0.0.1:12345/callback",
            "state",
            "challenge",
            client_name,
        )
        .unwrap();

        assert!(
            login_url
                .as_str()
                .contains("client_name=Claude+Code+%E4%B8%AD%E6%96%87+%26%2F%3F%2F%23%2F%25%2F%2B")
        );
        assert_eq!(
            login_url
                .query_pairs()
                .find(|(key, _)| key == "client_name")
                .map(|(_, value)| value.into_owned()),
            Some(client_name.to_owned())
        );
    }

    #[test]
    fn login_url_accepts_trailing_slashes_and_rejects_invalid_base_url() {
        let login_url = build_login_url(
            "https://browser.lexmount.cn///",
            "http://127.0.0.1:12345/callback",
            "state",
            "challenge",
            DEFAULT_CLIENT_NAME,
        )
        .unwrap();

        assert_eq!(login_url.path(), "/connect/codex");
        assert!(matches!(
            build_login_url(
                "not a URL",
                "http://127.0.0.1:12345/callback",
                "state",
                "challenge",
                DEFAULT_CLIENT_NAME,
            ),
            Err(Error::Config(message)) if message.starts_with("invalid connect base URL:")
        ));
    }

    #[test]
    fn login_url_uses_default_for_blank_client_name() {
        let login_url = build_login_url(
            DEFAULT_CONNECT_BASE_URL,
            "http://127.0.0.1:12345/callback",
            "state",
            "challenge",
            "  ",
        )
        .unwrap();

        assert_eq!(
            login_url
                .query_pairs()
                .find(|(key, _)| key == "client_name")
                .map(|(_, value)| value.into_owned()),
            Some(DEFAULT_CLIENT_NAME.to_owned())
        );
    }

    #[test]
    fn credentials_can_be_replaced_and_cleared_privately() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("credentials.json");
        let credentials = Credentials {
            project_id: "project-1".into(),
            api_base_url: "https://api.example.test".into(),
            api_key: "secret".into(),
            scope: vec!["browser:read".into()],
            saved_at: Some(1),
        };
        save_credentials(&credentials, Some(&path)).unwrap();
        let loaded = load_credentials(Some(&path)).unwrap().unwrap();
        assert_eq!(loaded.project_id, "project-1");
        assert_eq!(loaded.api_key, "secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        save_credentials(&credentials, Some(&path)).unwrap();
        assert!(clear_credentials(Some(&path)).unwrap());
        assert!(!clear_credentials(Some(&path)).unwrap());
        assert!(load_credentials(Some(&path)).unwrap().is_none());
    }
}
