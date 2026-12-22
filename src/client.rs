use std::{env, time::Duration};

use reqwest::blocking::{Client as HttpClient, Response};
use serde_json::{Value, json};
use url::Url;

use crate::{Error, Result, auth};

pub const DEFAULT_API_BASE_URL: &str = "https://api.lexmount.cn";
pub const BASE_URL_ENV: &str = "LEXMOUNT_WEBEXTRACT_BASE_URL";
pub const API_KEY_ENV: &str = "LEXMOUNT_API_KEY";
pub const PROJECT_ID_ENV: &str = "LEXMOUNT_PROJECT_ID";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// A validated page source and JSON Schema for a single extraction.
/// Setaria uses the DOM snapshot when both sources are provided.
#[derive(Debug, Clone)]
pub struct ExtractRequest {
    url: Option<String>,
    dom_id: Option<String>,
    schema: Value,
    pub instruction: Option<String>,
    pub include_trace: bool,
    pub include_raw_dom: bool,
}

impl ExtractRequest {
    pub fn new(url: Option<&str>, dom_id: Option<&str>, schema: Value) -> Result<Self> {
        let url = url.map(str::trim).filter(|s| !s.is_empty());
        let dom_id = dom_id.map(str::trim).filter(|s| !s.is_empty());
        if url.is_none() && dom_id.is_none() {
            return Err(Error::InvalidInput("A URL or DOM ID is required.".into()));
        }
        if let Some(url) = url
            && !Url::parse(url)
                .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
        {
            return Err(Error::InvalidInput("Expected an HTTP or HTTPS URL.".into()));
        }
        if !schema.is_object() {
            return Err(Error::InvalidInput("Schema must be a JSON object.".into()));
        }
        Ok(Self {
            url: url.map(str::to_owned),
            dom_id: dom_id.map(str::to_owned),
            schema,
            instruction: None,
            include_trace: false,
            include_raw_dom: false,
        })
    }

    fn payload(&self) -> Value {
        let mut body = json!({
            "extract": {"format": "json", "options": {"schema": self.schema}}
        });
        let extract = &mut body["extract"];
        if let Some(url) = &self.url {
            extract["url"] = json!(url);
        }
        if let Some(id) = &self.dom_id {
            extract["dom_id"] = json!(id);
        }
        if let Some(text) = self
            .instruction
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            extract["options"]["instruction"] = json!(text);
        }
        if self.include_trace {
            body["trace"]["include_steps"] = json!(true);
        }
        if self.include_raw_dom {
            body["trace"]["include_raw_dom"] = json!(true);
        }
        body
    }
}

#[derive(Clone, Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    project_id: Option<String>,
    base_url: Option<String>,
    timeout: Option<Duration>,
}

impl ClientBuilder {
    pub fn api_key(mut self, value: impl Into<String>) -> Self {
        self.api_key = Some(value.into());
        self
    }
    pub fn project_id(mut self, value: impl Into<String>) -> Self {
        self.project_id = Some(value.into());
        self
    }
    pub fn base_url(mut self, value: impl Into<String>) -> Self {
        self.base_url = Some(value.into());
        self
    }
    pub fn timeout(mut self, value: Duration) -> Self {
        self.timeout = Some(value);
        self
    }

    pub fn build(self) -> Result<Client> {
        let stored = auth::load_credentials(None).ok().flatten();
        let project_id = self
            .project_id
            .or_else(|| env::var(PROJECT_ID_ENV).ok())
            .or_else(|| stored.as_ref().map(|c| c.project_id.clone()))
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                Error::Config(format!(
                    "Missing project id. Run `webextract-cli auth login --open` or set {PROJECT_ID_ENV}."
                ))
            })?;
        let api_key = self
            .api_key
            .or_else(|| env::var(API_KEY_ENV).ok())
            .or_else(|| stored.as_ref().map(|c| c.api_key.clone()))
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                Error::Config(format!(
                    "Missing API key. Run `webextract-cli auth login --open` or set {API_KEY_ENV}."
                ))
            })?;
        let base_url = self
            .base_url
            .or_else(|| env::var(BASE_URL_ENV).ok())
            .or_else(|| stored.as_ref().map(|c| c.api_base_url.clone()))
            .unwrap_or_else(|| DEFAULT_API_BASE_URL.into())
            .trim_end_matches('/')
            .to_owned();
        if !Url::parse(&base_url).is_ok_and(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
        }) {
            return Err(Error::Config(
                "Expected an HTTP(S) API base URL without credentials, query or fragment.".into(),
            ));
        }
        let http = HttpClient::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(self.timeout.unwrap_or(DEFAULT_TIMEOUT))
            .build()?;
        Ok(Client {
            api_key,
            project_id,
            base_url,
            http,
        })
    }
}

#[derive(Clone)]
pub struct Client {
    api_key: String,
    project_id: String,
    base_url: String,
    http: HttpClient,
}

impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }
    pub fn from_env() -> Result<Self> {
        Self::builder().build()
    }
    pub fn project_id(&self) -> &str {
        &self.project_id
    }
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Return the complete response. A successful response always has a
    /// `result` key, whose value may be any JSON value, including null.
    pub fn extract(&self, request: &ExtractRequest) -> Result<Value> {
        let response = self
            .http
            .post(format!("{}/v1/extract", self.base_url))
            .header("x-project-id", &self.project_id)
            .header("x-api-key", &self.api_key)
            .header("accept", "application/json")
            .json(&request.payload())
            .send()
            .map_err(http_error)?;
        decode_response(response, &self.api_key)
    }
}

fn http_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout("Web Extract did not respond before the client deadline.".into())
    } else {
        Error::Http(error)
    }
}

fn decode_response(response: Response, api_key: &str) -> Result<Value> {
    let status = response.status();
    let header_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = response.bytes().map_err(http_error)?;
    let body = match serde_json::from_slice::<Value>(&bytes) {
        Ok(payload)
            if status.is_success()
                && payload["error"].is_null()
                && payload.get("result").is_some() =>
        {
            return Ok(payload);
        }
        other => other.ok(),
    };
    let payload = body.as_ref().unwrap_or(&Value::Null);
    let error = &payload["error"];
    let fallback = if body.is_none() {
        "Expected a JSON response"
    } else if status.is_success() && error.is_null() {
        "Response is missing result"
    } else {
        "Extraction failed"
    };
    let mut message = error["message"]
        .as_str()
        .or_else(|| error.as_str())
        .or_else(|| payload["message"].as_str())
        .or_else(|| payload["details"].as_str())
        .unwrap_or(fallback)
        .to_owned();
    let request_id = payload["request_id"].as_str().or(header_id.as_deref());
    for (key, value) in [
        (
            "code",
            error["code"].as_str().or_else(|| payload["code"].as_str()),
        ),
        (
            "stage",
            error["stage"]
                .as_str()
                .or_else(|| payload["stage"].as_str()),
        ),
        ("request_id", request_id),
    ] {
        if let Some(value) = value {
            message.push_str(&format!(" {key}={value}"));
        }
    }
    Err(Error::Api {
        status: status.as_u16(),
        // A gateway may echo the supplied key in its rejection message.
        message: message.replace(api_key, "[REDACTED]"),
        body,
    })
}
