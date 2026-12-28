use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Standard SpicyAPI response envelope used by `/api/v1/*` and `/console/v1/*` routes.
#[derive(Debug, Deserialize)]
pub(crate) struct Envelope<T> {
    pub(crate) code: i64,
    #[serde(default)]
    pub(crate) msg: String,
    pub(crate) data: Option<T>,
    #[serde(default)]
    pub(crate) request_id: Option<String>,
}

/// Public catalog listing returned by `GET /console/v1/catalog/models`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CatalogResponse {
    /// Active locale returned by the catalog endpoint (for example `"en"`).
    #[serde(default)]
    pub locale: Option<String>,
    /// Public model entries available for inspection.
    #[serde(default)]
    pub items: Vec<CatalogModel>,
}

/// Pricing summary attached to a public catalog model.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelPrice {
    /// USD price expressed as a decimal string or numeric value serialized to JSON.
    #[serde(default)]
    pub amount: Option<Value>,
    /// Currency code, typically `"USD"`.
    #[serde(default)]
    pub currency: Option<String>,
    /// Billing unit such as `"image"`, `"second"`, or `"1M tokens"`.
    #[serde(default)]
    pub unit: Option<String>,
}

/// Single model entry from the SpicyAPI public catalog.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogModel {
    /// Canonical model identifier passed to `quote` and `create_task`.
    pub model: String,
    /// Stable catalog slug.
    #[serde(default)]
    pub slug: Option<String>,
    /// Human-friendly display name.
    #[serde(default)]
    pub display_name: Option<String>,
    /// Model provider name.
    #[serde(default)]
    pub provider: Option<String>,
    /// Primary modality such as `"image"`, `"video"`, `"audio"`, or `"text"`.
    #[serde(default)]
    pub modality: Option<String>,
    /// Supported task categories.
    #[serde(default)]
    pub tasks: Vec<String>,
    /// Whether the model is currently callable through the API.
    #[serde(default)]
    pub callable: Option<bool>,
    /// Publication status such as `"live"`.
    #[serde(default)]
    pub status: Option<String>,
    /// Short description of the model.
    #[serde(default)]
    pub summary: Option<String>,
    /// Optional pricing summary.
    #[serde(default)]
    pub price: Option<ModelPrice>,
}

/// Request payload for `POST /api/v1/jobs/quote`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteRequest {
    /// Target model identifier.
    pub model: String,
    /// Model-specific input object.
    pub input: Value,
    /// Optional webhook callback URL included in the quoted job shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_back_url: Option<String>,
}

impl QuoteRequest {
    /// Creates a quote request for `model` with the given JSON `input`.
    pub fn new(model: impl Into<String>, input: Value) -> Self {
        Self {
            model: model.into(),
            input,
            call_back_url: None,
        }
    }

    /// Attaches an optional webhook callback URL to the quote request.
    pub fn with_callback_url(mut self, url: impl Into<String>) -> Self {
        self.call_back_url = Some(url.into());
        self
    }
}

/// Price quote returned by `POST /api/v1/jobs/quote`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskQuote {
    /// Five-minute quote identifier that can be passed back to `create_task`.
    pub quote_id: String,
    /// Resolved model identifier.
    pub model: String,
    /// Estimated USD cost as a decimal string.
    pub estimated_cost: String,
    /// Maximum USD amount held at submission time.
    pub max_charge: String,
    /// ISO currency code (`"USD"`).
    pub currency: String,
    /// Estimated billable quantity.
    pub quantity: String,
    /// Billable unit.
    pub unit: String,
    /// ISO-8601 expiration timestamp for the quote.
    pub expires_at: String,
    /// Optional economy-route charge estimate when applicable.
    #[serde(default)]
    pub expected_charge: Option<String>,
}

/// Request payload for `POST /api/v1/jobs/createTask`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    /// Target model identifier.
    pub model: String,
    /// Model-specific JSON input object.
    pub input: Value,
    /// Optional HTTPS webhook URL for task completion notifications.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_back_url: Option<String>,
    /// Optional `quoteId` obtained from [`crate::Client::quote`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote_id: Option<String>,
    /// Optional expected USD cost bound to `quote_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_cost: Option<String>,
}

impl CreateTaskRequest {
    /// Builds a task creation payload for `model` and `input`.
    pub fn new(model: impl Into<String>, input: Value) -> Self {
        Self {
            model: model.into(),
            input,
            call_back_url: None,
            quote_id: None,
            expected_cost: None,
        }
    }

    /// Sets an optional webhook callback URL.
    pub fn with_callback_url(mut self, url: impl Into<String>) -> Self {
        self.call_back_url = Some(url.into());
        self
    }

    /// Pins the submission to a previously returned [`TaskQuote`].
    pub fn with_quote(
        mut self,
        quote_id: impl Into<String>,
        expected_cost: impl Into<String>,
    ) -> Self {
        self.quote_id = Some(quote_id.into());
        self.expected_cost = Some(expected_cost.into());
        self
    }
}

/// Optional request-level controls for [`crate::Client::create_task_with_options`].
#[derive(Debug, Clone, Default)]
pub struct CreateTaskOptions {
    /// Value sent in the `Idempotency-Key` header for safe retries.
    pub idempotency_key: Option<String>,
    /// Server-side long-poll budget in seconds (`?wait=N`).
    pub wait_seconds: Option<u32>,
    /// Per-task content retention override in seconds (`X-Spicy-Retention`).
    pub retention_seconds: Option<u64>,
}

/// Lifecycle state of an asynchronous SpicyAPI task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    /// Accepted and waiting for execution capacity.
    Queued,
    /// Currently running on an inference worker.
    Running,
    /// Completed successfully with outputs ready.
    Succeeded,
    /// Execution failed; held funds are released unless noted otherwise.
    Failed,
    /// Task was canceled before completion.
    Canceled,
    /// Task expired before finishing.
    Expired,
    /// Forward-compatible fallback for unrecognized server states.
    #[serde(other)]
    Unknown,
}

impl TaskState {
    /// Returns `true` once the task will no longer transition to another state.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskState::Succeeded | TaskState::Failed | TaskState::Canceled | TaskState::Expired
        )
    }
}

/// Acceptance response returned by `POST /api/v1/jobs/createTask`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskResponse {
    /// Unique identifier for polling via [`crate::Client::get_task`].
    pub task_id: String,
    /// Current lifecycle state (`queued` for a fresh submission).
    pub state: TaskState,
    /// USD amount held when the task was accepted.
    pub estimated_cost: String,
    /// Server-side execution deadline timestamp.
    pub deadline_at: String,
}

/// Single generated media asset inside [`TaskOutput`].
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOutputAsset {
    /// Asset key within the task record.
    #[serde(default)]
    pub key: Option<String>,
    /// Signed download URL if available.
    #[serde(default)]
    pub url: Option<String>,
    /// MIME type such as `"image/png"` or `"video/mp4"`.
    #[serde(default)]
    pub mime_type: Option<String>,
    /// Whether the asset is still being finalized.
    #[serde(default)]
    pub pending: Option<bool>,
    /// Whether the asset is no longer available.
    #[serde(default)]
    pub unavailable: Option<bool>,
}

/// Structured output payload attached to a finished [`TaskRecord`].
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOutput {
    /// Generated media files.
    #[serde(default)]
    pub assets: Vec<TaskOutputAsset>,
    /// Optional plain-text output produced by text or transcription models.
    #[serde(default)]
    pub text: Option<String>,
    /// Additional model-specific fields preserved as raw JSON.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Full task status record returned by `GET /api/v1/jobs/recordInfo`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    /// Unique task identifier.
    pub task_id: String,
    /// Model identifier executed for this task.
    pub model: String,
    /// Current task lifecycle state.
    pub state: TaskState,
    /// Held estimate while unsettled, or final settled USD charge once terminal.
    pub cost: String,
    /// Whether billing has been finalized.
    pub settled: bool,
    /// Creation timestamp (ISO-8601).
    pub created_at: String,
    /// Execution deadline timestamp, when provided.
    #[serde(default)]
    pub deadline_at: Option<String>,
    /// Completion timestamp once terminal.
    #[serde(default)]
    pub completed_at: Option<String>,
    /// Generated outputs when `state == TaskState::Succeeded`.
    #[serde(default)]
    pub output: Option<TaskOutput>,
    /// Stable failure code when `state == TaskState::Failed`.
    #[serde(default)]
    pub error_code: Option<String>,
    /// Human-readable error message when `state == TaskState::Failed`.
    #[serde(default)]
    pub error_message: Option<String>,
}

impl TaskRecord {
    /// Returns `true` when the task has reached a terminal state.
    pub fn is_terminal(&self) -> bool {
        self.state.is_terminal()
    }
}

/// Chat message sent to `POST /v1/chat/completions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Role such as `"system"`, `"user"`, or `"assistant"`.
    pub role: String,
    /// Message content as text or structured multimodal JSON.
    pub content: Value,
}

impl ChatMessage {
    /// Creates a plain-text message with the given role and content.
    pub fn text(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: Value::String(content.into()),
        }
    }

    /// Creates a `system` message.
    pub fn system(content: impl Into<String>) -> Self {
        Self::text("system", content)
    }

    /// Creates a `user` message.
    pub fn user(content: impl Into<String>) -> Self {
        Self::text("user", content)
    }

    /// Creates an `assistant` message.
    pub fn assistant(content: impl Into<String>) -> Self {
        Self::text("assistant", content)
    }
}

/// Request body for `POST /v1/chat/completions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionRequest {
    /// Chat model identifier (for example `"publisher/model/chat"`).
    pub model: String,
    /// Ordered conversation messages.
    pub messages: Vec<ChatMessage>,
    /// Optional sampling temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// Optional nucleus sampling parameter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    /// Optional maximum output tokens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Optional deterministic seed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    /// Additional model parameters passed through unchanged.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl ChatCompletionRequest {
    /// Constructs a chat completion request for `model` and `messages`.
    pub fn new(model: impl Into<String>, messages: Vec<ChatMessage>) -> Self {
        Self {
            model: model.into(),
            messages,
            temperature: None,
            top_p: None,
            max_tokens: None,
            seed: None,
            extra: BTreeMap::new(),
        }
    }
}

/// Assistant message returned inside a [`ChatChoice`].
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChatChoiceMessage {
    /// Typically `"assistant"`.
    pub role: String,
    /// Generated text content, if present.
    #[serde(default)]
    pub content: Option<String>,
    /// Optional reasoning content returned by reasoning-capable models.
    #[serde(default)]
    pub reasoning_content: Option<String>,
}

/// Single completion candidate returned by `/v1/chat/completions`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChatChoice {
    /// Zero-based candidate index.
    pub index: u32,
    /// Assistant message payload.
    pub message: ChatChoiceMessage,
    /// Reason generation stopped (for example `"stop"` or `"length"`).
    #[serde(default)]
    pub finish_reason: Option<String>,
}

/// Token usage accounting returned by `/v1/chat/completions`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChatUsage {
    /// Input prompt tokens.
    #[serde(default)]
    pub prompt_tokens: u64,
    /// Output completion tokens.
    #[serde(default)]
    pub completion_tokens: u64,
    /// Combined token count.
    #[serde(default)]
    pub total_tokens: u64,
}

/// OpenAI-compatible chat completion response returned by `POST /v1/chat/completions`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChatCompletionResponse {
    /// Completion identifier.
    pub id: String,
    /// Object discriminator (`"chat.completion"`).
    #[serde(default)]
    pub object: Option<String>,
    /// Unix creation timestamp in seconds.
    #[serde(default)]
    pub created: Option<u64>,
    /// Model identifier that served the completion.
    pub model: String,
    /// Returned completion choices.
    #[serde(default)]
    pub choices: Vec<ChatChoice>,
    /// Token usage metrics when provided.
    #[serde(default)]
    pub usage: Option<ChatUsage>,
    /// SpicyAPI task identifier captured from the `X-Spicy-Task-Id` response header.
    #[serde(skip)]
    pub task_id: Option<String>,
}
