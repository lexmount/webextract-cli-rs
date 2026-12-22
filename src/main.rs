use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use lexmount_webextract::{Client, Error, ExtractRequest, Result, auth, client};
use serde_json::{Value, json};

mod diagnostics;
mod skill;

#[derive(Parser)]
#[command(
    name = "webextract-cli",
    version,
    about = "Extract JSON from a web page using a JSON Schema"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Extract data from a URL or an existing DOM snapshot.
    Extract(ExtractArgs),
    /// Manage Web Extract credentials.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Check credentials and the installed Agent Skill.
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Show supported inputs, output formats and exit codes.
    Capabilities {
        #[arg(long)]
        json: bool,
    },
    /// Print the version and configuration locations as JSON.
    Version,
}

#[derive(Subcommand)]
enum AuthCommand {
    /// Sign in through Lexmount Connect and save credentials locally.
    Login {
        /// Open the login URL in the default browser.
        #[arg(long)]
        open: bool,
        #[arg(long)]
        connect_base_url: Option<String>,
        #[arg(long, default_value = auth::DEFAULT_CLIENT_NAME)]
        client_name: String,
        #[arg(long, default_value_t = 300, value_parser = clap::value_parser!(u64).range(1..))]
        timeout_seconds: u64,
    },
    /// Show credential sources without revealing the API key.
    Status,
    /// Delete the locally saved Web Extract credential file.
    ClearCredentials,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OutputFormat {
    /// Only the extracted JSON value.
    Json,
    /// The full response, including request ID and metadata.
    JsonFull,
}

#[derive(Args)]
#[command(
    group(ArgGroup::new("source").args(["url", "dom_id"]).required(true).multiple(true)),
    group(ArgGroup::new("schema_source").args(["schema", "schema_file"]).required(true))
)]
struct ExtractArgs {
    /// Public HTTP or HTTPS URL.
    #[arg(long)]
    url: Option<String>,
    /// Reuse a DOM snapshot. Takes precedence over --url.
    #[arg(long)]
    dom_id: Option<String>,
    /// Inline JSON Schema object.
    #[arg(long, value_name = "JSON")]
    schema: Option<String>,
    /// Read a UTF-8 JSON Schema (optional BOM) from a file or use - for stdin.
    #[arg(long, value_name = "PATH")]
    schema_file: Option<PathBuf>,
    /// Optional extraction instructions, such as a filter or ordering.
    #[arg(long)]
    instruction: Option<String>,
    /// HTTP client timeout in milliseconds.
    #[arg(long, default_value_t = client::DEFAULT_TIMEOUT.as_millis() as u64, value_parser = clap::value_parser!(u64).range(1..))]
    timeout_ms: u64,
    /// Select local output. Setaria always receives format=json.
    #[arg(long, value_enum, default_value = "json")]
    format: OutputFormat,
    /// Return execution steps with --format json-full.
    #[arg(long)]
    include_trace: bool,
    /// Return original HTML with --format json-full.
    #[arg(long)]
    include_raw_dom: bool,
}

impl ExtractArgs {
    fn read_schema(&self) -> Result<Value> {
        let bytes = match (&self.schema, &self.schema_file) {
            (Some(text), None) => text.as_bytes().to_vec(),
            (None, Some(path)) if path.as_os_str() == "-" => {
                let mut buf = Vec::new();
                io::stdin().lock().read_to_end(&mut buf)?;
                buf
            }
            (None, Some(path)) => std::fs::read(path).map_err(|e| {
                Error::Io(io::Error::new(
                    e.kind(),
                    format!("Cannot read schema file {}: {e}", path.display()),
                ))
            })?,
            _ => {
                return Err(Error::InvalidInput(
                    "Provide exactly one of --schema and --schema-file.".into(),
                ));
            }
        };
        // Windows PowerShell 5.1 writes a BOM with Set-Content -Encoding UTF8.
        let input = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        serde_json::from_slice(input)
            .map_err(|e| Error::InvalidInput(format!("Invalid JSON in schema: {e}")))
    }

    fn execute(self) -> Result<()> {
        if (self.include_trace || self.include_raw_dom)
            && !matches!(self.format, OutputFormat::JsonFull)
        {
            return Err(Error::InvalidInput(
                "--include-trace and --include-raw-dom require --format json-full.".into(),
            ));
        }
        let schema = self.read_schema()?;
        let mut request = ExtractRequest::new(self.url.as_deref(), self.dom_id.as_deref(), schema)?;
        request.instruction = self.instruction;
        request.include_trace = self.include_trace;
        request.include_raw_dom = self.include_raw_dom;
        let client = Client::builder()
            .timeout(Duration::from_millis(self.timeout_ms))
            .build()?;
        let payload = client.extract(&request)?;
        match self.format {
            OutputFormat::Json => emit_json(&payload["result"]),
            OutputFormat::JsonFull => emit_json(&payload),
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("error: {error}");
            match error {
                Error::InvalidInput(_) => ExitCode::from(2),
                _ => ExitCode::FAILURE,
            }
        }
    }
}

fn run(cli: Cli) -> Result<u8> {
    match cli.command {
        Command::Version => emit_json(&json!({
            "name": env!("CARGO_BIN_NAME"),
            "version": env!("CARGO_PKG_VERSION"),
            "api_base_url_env": client::BASE_URL_ENV,
            "credentials_file": auth::credentials_path(None)?,
        }))?,
        Command::Capabilities { .. } => emit_json(&capabilities())?,
        Command::Doctor { .. } => {
            let value = diagnostics::doctor()?;
            emit_json(&value)?;
            if value["ok"] != true {
                return Ok(1);
            }
        }
        Command::Auth { command } => match command {
            AuthCommand::Login {
                open,
                connect_base_url,
                client_name,
                timeout_seconds,
            } => {
                let base = connect_base_url
                    .or_else(|| std::env::var(auth::CONNECT_BASE_URL_ENV).ok())
                    .unwrap_or_else(|| auth::DEFAULT_CONNECT_BASE_URL.into());
                emit_json(&auth::login(
                    &base,
                    &client_name,
                    Duration::from_secs(timeout_seconds),
                    open,
                    None,
                )?)?;
            }
            AuthCommand::Status => emit_json(&diagnostics::auth_status()?)?,
            AuthCommand::ClearCredentials => {
                let path = auth::credentials_path(None)?;
                emit_json(&json!({
                    "ok": true,
                    "removed": auth::clear_credentials(Some(&path))?,
                    "credentials_file": path,
                }))?;
            }
        },
        Command::Extract(args) => args.execute()?,
    }
    Ok(0)
}

fn emit_json(value: &Value) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn capabilities() -> Value {
    json!({
        "name": env!("CARGO_BIN_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "default_format": "json",
        "formats": ["json", "json-full"],
        "commands": {
            "extract": {
                "inputs": ["url", "dom_id"],
                "schema_inputs": ["schema", "schema_file"],
                "schema_required": true,
                "stdin": "--schema-file -",
                "options": ["instruction", "timeout_ms", "format", "include_trace", "include_raw_dom"],
                "default_timeout_ms": client::DEFAULT_TIMEOUT.as_millis(),
                "default_output": "result",
                "debug_output": "json-full",
                "requires_json_full": ["include_trace", "include_raw_dom"],
            },
        },
        "exit_codes": {"0": "success", "1": "runtime or API error", "2": "invalid CLI usage"},
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auth_login_defaults_client_name_to_agent() {
        let cli = Cli::try_parse_from(["webextract-cli", "auth", "login"]).unwrap();
        let Command::Auth {
            command: AuthCommand::Login { client_name, .. },
        } = cli.command
        else {
            panic!("expected auth login command");
        };

        assert_eq!(client_name, auth::DEFAULT_CLIENT_NAME);
    }

    #[test]
    fn auth_login_parses_custom_client_name() {
        let client_name = "Claude Code 中文";
        let cli = Cli::try_parse_from([
            "webextract-cli",
            "auth",
            "login",
            "--client-name",
            client_name,
        ])
        .unwrap();
        let Command::Auth {
            command:
                AuthCommand::Login {
                    client_name: parsed,
                    ..
                },
        } = cli.command
        else {
            panic!("expected auth login command");
        };

        assert_eq!(parsed, client_name);
    }

    #[test]
    fn legacy_skill_install_commands_are_not_exposed() {
        assert!(Cli::try_parse_from(["webextract-cli", "skill", "status"]).is_err());
        assert!(Cli::try_parse_from(["webextract-cli", "skill", "install"]).is_err());
    }
}
