//! Rust client for [SpicyAPI](https://spicyapi.ai), providing typed access to the public model
//! catalog, USD job quoting, asynchronous media generation tasks, and OpenAI-compatible chat
//! completions.
//!
//! Full API reference and guides live at <https://spicyapi.ai/docs>.
//!
//! # Quick start
//!
//! Set `SPICY_API_KEY` in your environment (never commit keys to source control) and build a
//! [`Client`]:
//!
//! ```no_run
//! use serde_json::json;
//! use spicyapi::{Client, CreateTaskRequest, QuoteRequest};
//!
//! fn main() -> spicyapi::Result<()> {
//!     let client = Client::from_env()?;
//!
//!     let quote = client.quote(&QuoteRequest::new(
//!         "bytedance/seedream-5.5/edit",
//!         json!({ "prompt": "Studio product shot on warm stone" }),
//!     ))?;
//!     println!("Estimated USD cost: {}", quote.estimated_cost);
//!
//!     let created = client.create_task(&CreateTaskRequest::new(
//!         "bytedance/seedream-5.5/edit",
//!         json!({ "prompt": "Studio product shot on warm stone" }),
//!     ))?;
//!     let record = client.get_task(&created.task_id)?;
//!     println!("Task {} is {:?}", record.task_id, record.state);
//!     Ok(())
//! }
//! ```
//!
//! # Public catalog without authentication
//!
//! Browsing the public model catalog at `/console/v1/catalog/models` does not require an API key:
//!
//! ```no_run
//! use spicyapi::Client;
//!
//! fn main() -> spicyapi::Result<()> {
//!     let client = Client::builder().build()?;
//!     let catalog = client.list_models(Some("en"))?;
//!     println!("Loaded {} models from SpicyAPI", catalog.items.len());
//!     Ok(())
//! }
//! ```
//!
//! See <https://spicyapi.ai> for pricing and model capabilities, and <https://spicyapi.ai/docs>
//! for endpoint specifications.

mod client;
mod error;
mod types;

pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL, DEFAULT_TIMEOUT_SECS};
pub use error::{Error, Result};
pub use types::{
    CatalogModel, CatalogResponse, ChatChoice, ChatChoiceMessage, ChatCompletionRequest,
    ChatCompletionResponse, ChatMessage, ChatUsage, CreateTaskOptions, CreateTaskRequest,
    CreateTaskResponse, ModelPrice, QuoteRequest, TaskOutput, TaskOutputAsset, TaskQuote,
    TaskRecord, TaskState,
};
