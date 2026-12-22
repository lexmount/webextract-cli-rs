//! Blocking Rust client for Lexmount Web Extract.
//!
//! ```no_run
//! use lexmount_webextract::{Client, ExtractRequest};
//! use serde_json::json;
//!
//! let schema = json!({"type": "string", "description": "Main heading"});
//! let request = ExtractRequest::new(Some("https://example.com"), None, schema)?;
//! let response = Client::from_env()?.extract(&request)?;
//! println!("{}", response["result"]);
//! # Ok::<(), lexmount_webextract::Error>(())
//! ```

pub mod auth;
pub mod client;
pub mod error;

pub use client::{Client, ClientBuilder, ExtractRequest};
pub use error::{Error, Result};
