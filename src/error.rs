use std::fmt;

/// Convenience result alias returned by [`crate::Client`] operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors returned by the SpicyAPI Rust client.
#[derive(Debug)]
pub enum Error {
    /// Invalid client configuration or missing required credentials.
    Config(String),
    /// Network or HTTP transport failure before a valid HTTP response was received.
    Http(String),
    /// The API responded with a non-success HTTP status or error envelope.
    Api {
        /// HTTP status code returned by the server.
        status: u16,
        /// Optional SpicyAPI business or OpenAI compatibility error code.
        code: Option<String>,
        /// Human-readable diagnostic message from the server.
        message: String,
        /// Optional server `request_id` for support inquiries at `support@spicyapi.ai`.
        request_id: Option<String>,
    },
    /// Failed to serialize a request body or deserialize a JSON response.
    Json(serde_json::Error),
    /// The server returned a syntactically valid response missing expected fields.
    InvalidResponse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(msg) => write!(f, "configuration error: {msg}"),
            Error::Http(msg) => write!(f, "http transport error: {msg}"),
            Error::Api {
                status,
                code,
                message,
                request_id,
            } => {
                write!(f, "spicyapi error (HTTP {status}")?;
                if let Some(code) = code {
                    write!(f, ", code {code}")?;
                }
                if let Some(req_id) = request_id {
                    write!(f, ", request_id {req_id}")?;
                }
                write!(f, "): {message}")
            }
            Error::Json(err) => write!(f, "json error: {err}"),
            Error::InvalidResponse(msg) => write!(f, "invalid api response: {msg}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Json(err) => Some(err),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::Json(err)
    }
}
