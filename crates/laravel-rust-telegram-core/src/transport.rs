//! Transport and sleeper abstractions for the framework-free Telegram client.

use std::fmt;
use std::pin::Pin;
use std::time::Duration;

use crate::secret::redact_bot_path_segments;

/// An outbound HTTP `POST` request to the Telegram Bot API.
///
/// [`fmt::Debug`] redacts any `/bot<token>` segment from `url` and never prints headers or body bytes.
#[derive(Clone)]
pub struct HttpRequest {
    /// Full request URL (containing the bot token in the path).
    pub url: String,
    /// HTTP headers as `(name, value)` pairs.
    pub headers: Vec<(String, String)>,
    /// Raw request body bytes.
    pub body: Vec<u8>,
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpRequest")
            .field("url", &redact_bot_path_segments(&self.url))
            .field("headers_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// An HTTP response returned by a [`Transport`].
///
/// [`fmt::Debug`] reports only status and byte lengths, never body or header values.
#[derive(Clone)]
pub struct HttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response headers as `(name, value)` pairs.
    pub headers: Vec<(String, String)>,
    /// Raw response body bytes.
    pub body: Vec<u8>,
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// A transport-level error returned before an HTTP response is received.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TransportError {
    /// The request timed out.
    #[error("request timed out: {0}")]
    Timeout(String),
    /// Connecting or reading the response failed.
    #[error("{0}")]
    Connect(String),
}

/// Carries HTTP `POST` requests to the Telegram Bot API.
pub trait Transport: Send + Sync {
    /// Sends a single HTTP `POST` request and returns the raw status, headers, and body.
    fn send(&self, request: HttpRequest)
    -> impl Future<Output = Result<HttpResponse, TransportError>> + Send;
}

/// Boxed future used by [`Sleeper`].
pub type SleepFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Asynchronous sleep hook used between message chunks and before 429 rate-limit retries.
///
/// Production code uses the runtime's timer; tests can inject a recording no-op sleeper.
pub trait Sleeper: Send + Sync {
    /// Sleeps for `duration`.
    fn sleep(&self, duration: Duration) -> SleepFuture;
}

/// A no-op sleeper that yields immediately without waiting.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopSleeper;

impl Sleeper for NoopSleeper {
    fn sleep(&self, _duration: Duration) -> SleepFuture {
        Box::pin(async {})
    }
}
