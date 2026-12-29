use crate::error::{Error, Result};
use crate::types::{
    CatalogResponse, ChatCompletionRequest, ChatCompletionResponse, CreateTaskOptions,
    CreateTaskRequest, CreateTaskResponse, Envelope, QuoteRequest, TaskQuote, TaskRecord,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::fmt;
use std::time::Duration;

// Keep credentials out of both the builder and client's derived Debug output.
#[derive(Clone)]
struct ApiKey(String);

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Default SpicyAPI production origin.
pub const DEFAULT_BASE_URL: &str = "https://api.spicyapi.ai";

/// Default per-request HTTP timeout in seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// Builder for configuring a [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    api_key: Option<ApiKey>,
    base_url: String,
    timeout: Duration,
    user_agent: String,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            api_key: None,
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            user_agent: format!("spicyapi-rust/{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

impl ClientBuilder {
    /// Sets the Bearer API key (`sk-spicy-...`).
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        let trimmed = key.into().trim().to_string();
        self.api_key = if trimmed.is_empty() {
            None
        } else {
            Some(ApiKey(trimmed))
        };
        self
    }

    /// Overrides the API base URL (defaults to [`DEFAULT_BASE_URL`]).
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets the HTTP request timeout (defaults to 30 seconds).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets a custom `User-Agent` header value.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Validates configuration and constructs the [`Client`].
    pub fn build(self) -> Result<Client> {
        let base_url = self.base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty()
            || (!base_url.starts_with("https://") && !base_url.starts_with("http://"))
        {
            return Err(Error::Config(
                "base_url must be an absolute http:// or https:// URL".to_string(),
            ));
        }
        if self.timeout.is_zero() {
            return Err(Error::Config(
                "timeout must be greater than zero".to_string(),
            ));
        }

        let agent = ureq::AgentBuilder::new()
            .timeout(self.timeout)
            .user_agent(&self.user_agent)
            .build();

        let parsed = agent
            .get(&base_url)
            .request_url()
            .map_err(|_| Error::Config("base_url must be a valid HTTP(S) URL".to_string()))?;
        let url = parsed.as_url();
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || base_url.chars().any(char::is_whitespace)
        {
            return Err(Error::Config(
                "base_url must not include credentials, whitespace, a query or a fragment"
                    .to_string(),
            ));
        }

        Ok(Client {
            agent,
            api_key: self.api_key,
            base_url,
            timeout: self.timeout,
        })
    }
}

/// Blocking HTTP client for the [SpicyAPI](https://spicyapi.ai) platform.
#[derive(Debug, Clone)]
pub struct Client {
    agent: ureq::Agent,
    api_key: Option<ApiKey>,
    base_url: String,
    timeout: Duration,
}

impl Client {
    /// Creates a new [`ClientBuilder`].
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Constructs a client authenticated with the provided Bearer API key.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        let key = api_key.into();
        if key.trim().is_empty() {
            return Err(Error::Config("api_key must not be empty".to_string()));
        }
        Self::builder().api_key(key).build()
    }

    /// Constructs a client from `SPICY_API_KEY` and optional `SPICY_API_BASE_URL` environment
    /// variables.
    pub fn from_env() -> Result<Self> {
        let api_key = std::env::var("SPICY_API_KEY").map_err(|_| {
            Error::Config("SPICY_API_KEY environment variable is not set".to_string())
        })?;
        if api_key.trim().is_empty() {
            return Err(Error::Config("SPICY_API_KEY must not be empty".to_string()));
        }
        let mut builder = Self::builder().api_key(api_key);
        if let Ok(base_url) = std::env::var("SPICY_API_BASE_URL") {
            if !base_url.trim().is_empty() {
                builder = builder.base_url(base_url);
            }
        }
        builder.build()
    }

    /// Lists public models from `GET /console/v1/catalog/models`.
    ///
    /// This endpoint is publicly readable and does not require an API key.
    pub fn list_models(&self, locale: Option<&str>) -> Result<CatalogResponse> {
        let path = match locale {
            Some(loc) if !loc.trim().is_empty() => {
                format!(
                    "/console/v1/catalog/models?locale={}",
                    percent_encode(loc.trim())
                )
            }
            _ => "/console/v1/catalog/models".to_string(),
        };
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.agent.get(&url).set("Accept", "application/json");
        if let Some(ApiKey(key)) = &self.api_key {
            req = req.set("Authorization", &format!("Bearer {key}"));
        }
        self.decode(execute_request(req))
    }

    /// Requests a USD price quote via `POST /api/v1/jobs/quote`.
    pub fn quote(&self, request: &QuoteRequest) -> Result<TaskQuote> {
        let key = self.require_api_key()?;
        let url = format!("{}/api/v1/jobs/quote", self.base_url);
        let payload = serde_json::to_string(request)?;
        let req = self
            .agent
            .post(&url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .set("Content-Type", "application/json");
        let quote: TaskQuote = self.decode(execute_json_request(req, &payload))?;
        if quote.currency != "USD"
            || quote.quote_id.trim().is_empty()
            || !valid_usd(&quote.estimated_cost)
            || !valid_usd(&quote.max_charge)
            || quote
                .expected_charge
                .as_deref()
                .is_some_and(|s| !valid_usd(s))
        {
            return Err(Error::InvalidResponse(
                "expected a valid USD quote".to_string(),
            ));
        }
        Ok(quote)
    }

    /// Submits an asynchronous generation task via `POST /api/v1/jobs/createTask`.
    pub fn create_task(&self, request: &CreateTaskRequest) -> Result<CreateTaskResponse> {
        self.create_task_with_options(request, &CreateTaskOptions::default())
    }

    /// Submits an asynchronous generation task with idempotency, wait, or retention controls.
    pub fn create_task_with_options(
        &self,
        request: &CreateTaskRequest,
        options: &CreateTaskOptions,
    ) -> Result<CreateTaskResponse> {
        let key = self.require_api_key()?;
        if request
            .expected_cost
            .as_deref()
            .is_some_and(|s| !valid_usd(s))
        {
            return Err(Error::Config(
                "expected_cost must be a non-negative USD decimal with at most nine fractional digits".to_string(),
            ));
        }
        if request
            .quote_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(Error::Config("quote_id must not be empty".to_string()));
        }
        let url = match options.wait_seconds {
            Some(wait) => format!("{}/api/v1/jobs/createTask?wait={wait}", self.base_url),
            None => format!("{}/api/v1/jobs/createTask", self.base_url),
        };
        let payload = serde_json::to_string(request)?;

        let mut req = self
            .agent
            .post(&url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .set("Content-Type", "application/json");

        if let Some(wait) = options.wait_seconds {
            let needed = Duration::from_secs(u64::from(wait) + 10);
            if needed > self.timeout {
                req = req.timeout(needed);
            }
        }
        if let Some(idem) = &options.idempotency_key {
            let trimmed = idem.trim();
            if !trimmed.is_empty() {
                req = req.set("Idempotency-Key", trimmed);
            }
        }
        if let Some(retention) = options.retention_seconds {
            req = req.set("X-Spicy-Retention", &retention.to_string());
        }

        self.decode(execute_json_request(req, &payload))
    }

    /// Fetches the current status and outputs of a task via `GET /api/v1/jobs/recordInfo`.
    pub fn get_task(&self, task_id: &str) -> Result<TaskRecord> {
        let key = self.require_api_key()?;
        let trimmed = task_id.trim();
        if trimmed.is_empty() {
            return Err(Error::Config("task_id must not be empty".to_string()));
        }
        let url = format!(
            "{}/api/v1/jobs/recordInfo?taskId={}",
            self.base_url,
            percent_encode(trimmed)
        );
        let req = self
            .agent
            .get(&url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json");
        self.decode(execute_request(req))
    }

    /// Calls the OpenAI-compatible chat completions endpoint at `POST /v1/chat/completions`.
    pub fn chat_completions(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse> {
        self.send_chat_completions(request, None)
            .map_err(|err| self.redact(err))
    }

    /// Calls `POST /v1/chat/completions` with an `Idempotency-Key` header.
    pub fn chat_completions_with_idempotency(
        &self,
        request: &ChatCompletionRequest,
        idempotency_key: &str,
    ) -> Result<ChatCompletionResponse> {
        self.send_chat_completions(request, Some(idempotency_key))
            .map_err(|err| self.redact(err))
    }

    fn send_chat_completions<T: Serialize>(
        &self,
        request: &T,
        idempotency_key: Option<&str>,
    ) -> Result<ChatCompletionResponse> {
        let key = self.require_api_key()?;
        let url = format!("{}/v1/chat/completions", self.base_url);
        let payload = serde_json::to_string(request)?;
        let mut req = self
            .agent
            .post(&url)
            .set("Authorization", &format!("Bearer {key}"))
            .set("Accept", "application/json")
            .set("Content-Type", "application/json");
        if let Some(idem) = idempotency_key {
            let trimmed = idem.trim();
            if !trimmed.is_empty() {
                req = req.set("Idempotency-Key", trimmed);
            }
        }
        let (status, body, task_id) = execute_json_request(req, &payload)?;
        let trimmed_body = body.trim();

        if !(200..300).contains(&status) {
            return Err(parse_chat_error(status, trimmed_body));
        }

        let raw: Value = serde_json::from_str(trimmed_body)?;
        if raw.get("error").is_some() {
            return Err(parse_chat_error(status, trimmed_body));
        }

        let mut parsed: ChatCompletionResponse = serde_json::from_value(raw)?;
        parsed.task_id = task_id;
        Ok(parsed)
    }

    fn decode<T: DeserializeOwned>(
        &self,
        response: Result<(u16, String, Option<String>)>,
    ) -> Result<T> {
        response
            .and_then(|(status, body, _)| parse_envelope(status, &body))
            .map_err(|err| self.redact(err))
    }

    // Only scrub errors. A successful model response must be returned unchanged.
    fn redact(&self, err: Error) -> Error {
        let Some(ApiKey(key)) = &self.api_key else {
            return err;
        };
        let clean = |text: String| text.replace(key, "[REDACTED]");
        match err {
            Error::Api {
                status,
                code,
                message,
                request_id,
            } => Error::Api {
                status,
                code: code.map(clean),
                message: clean(message),
                request_id: request_id.map(clean),
            },
            Error::Http(text) => Error::Http(clean(text)),
            Error::Json(ref source) if source.to_string().contains(key) => {
                Error::InvalidResponse("invalid JSON response".to_string())
            }
            other => other,
        }
    }

    fn require_api_key(&self) -> Result<&str> {
        self.api_key
            .as_ref()
            .map(|key| key.0.as_str())
            .ok_or_else(|| {
                Error::Config(
                    "an API key is required for this endpoint; set SPICY_API_KEY or pass it to Client::new"
                        .to_string(),
                )
            })
    }
}

fn valid_usd(value: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match value.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction) && fraction.len() <= 9,
        None => digits(value),
    }
}

fn execute_request(req: ureq::Request) -> Result<(u16, String, Option<String>)> {
    handle_ureq_result(req.call())
}

fn execute_json_request(
    req: ureq::Request,
    payload: &str,
) -> Result<(u16, String, Option<String>)> {
    handle_ureq_result(req.send_string(payload))
}

fn handle_ureq_result(
    res: std::result::Result<ureq::Response, ureq::Error>,
) -> Result<(u16, String, Option<String>)> {
    match res {
        Ok(resp) => {
            let status = resp.status();
            let task_id = resp.header("X-Spicy-Task-Id").map(str::to_string);
            let body = resp
                .into_string()
                .map_err(|err| Error::Http(format!("failed reading response body: {err}")))?;
            Ok((status, body, task_id))
        }
        Err(ureq::Error::Status(status, resp)) => {
            let task_id = resp.header("X-Spicy-Task-Id").map(str::to_string);
            let body = resp.into_string().unwrap_or_default();
            Ok((status, body, task_id))
        }
        Err(ureq::Error::Transport(err)) => Err(Error::Http(err.to_string())),
    }
}

fn parse_envelope<T: DeserializeOwned>(status: u16, body: &str) -> Result<T> {
    if !(200..300).contains(&status) {
        if let Ok(env) = serde_json::from_str::<Envelope<Value>>(body) {
            let message = if env.msg.is_empty() {
                format!("request failed with HTTP {status}")
            } else {
                env.msg
            };
            return Err(Error::Api {
                status,
                code: Some(env.code.to_string()),
                message,
                request_id: env.request_id,
            });
        }
        return Err(Error::Api {
            status,
            code: None,
            message: if body.trim().is_empty() {
                format!("request failed with HTTP {status}")
            } else {
                body.trim().to_string()
            },
            request_id: None,
        });
    }

    // An error envelope can carry a different data shape from a success.
    let env: Envelope<Value> = serde_json::from_str(body)?;
    if env.code != 200 {
        return Err(Error::Api {
            status,
            code: Some(env.code.to_string()),
            message: if env.msg.is_empty() {
                format!("unexpected API envelope code {}", env.code)
            } else {
                env.msg
            },
            request_id: env.request_id,
        });
    }

    let data = env.data.ok_or_else(|| {
        Error::InvalidResponse("response envelope succeeded without a data payload".to_string())
    })?;
    Ok(serde_json::from_value(data)?)
}

fn parse_chat_error(status: u16, body: &str) -> Error {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        if let Some(err_obj) = value.get("error").and_then(Value::as_object) {
            let message = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("chat completion failed")
                .to_string();
            let code = err_obj
                .get("code")
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                })
                .or_else(|| {
                    err_obj
                        .get("type")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                });
            let request_id = value
                .get("request_id")
                .and_then(Value::as_str)
                .map(str::to_string);
            return Error::Api {
                status,
                code,
                message,
                request_id,
            };
        }
    }

    Error::Api {
        status,
        code: None,
        message: if body.is_empty() {
            format!("chat completion failed with HTTP {status}")
        } else {
            body.to_string()
        },
        request_id: None,
    }
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
