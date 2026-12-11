//! Transport and sleeper abstractions for the framework-free Telegram client.

use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use url::Url;

/// An outbound HTTP `POST` request to the Telegram Bot API.
///
/// [`fmt::Debug`] prints only scheme, host, optional port, and a redacted `/bot[redacted]` marker—
/// never custom base paths, bot tokens, headers, or body bytes.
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
        let safe_url = match Url::parse(&self.url) {
            Ok(parsed) => {
                let host = parsed.host_str().unwrap_or("");
                match parsed.port() {
                    Some(port) => format!("{}://{host}:{port}/bot[redacted]", parsed.scheme()),
                    None => format!("{}://{host}/bot[redacted]", parsed.scheme()),
                }
            }
            Err(_) => "[redacted-url]".to_owned(),
        };
        f.debug_struct("HttpRequest")
            .field("url", &safe_url)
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
/// Standalone [`crate::Client::new`] defaults to [`StdSleeper`], which waits asynchronously
/// without blocking the caller's executor thread. The Laravel adapter installs `TokioSleeper`,
/// and tests can inject [`NoopSleeper`] or a custom recording sleeper.
pub trait Sleeper: Send + Sync {
    /// Sleeps for `duration`.
    fn sleep(&self, duration: Duration) -> SleepFuture;
}

/// A runtime-agnostic sleeper that waits on a dedicated timer thread without blocking the caller's
/// async executor thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct StdSleeper;

struct TimerState {
    done: bool,
    waker: Option<Waker>,
}

struct TimerFuture {
    state: Arc<Mutex<TimerState>>,
}

impl Future for TimerFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if let Ok(mut guard) = self.state.lock() {
            if guard.done {
                return Poll::Ready(());
            }
            guard.waker = Some(cx.waker().clone());
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    }
}

impl Sleeper for StdSleeper {
    fn sleep(&self, duration: Duration) -> SleepFuture {
        if duration.is_zero() {
            return Box::pin(async {});
        }
        let state = Arc::new(Mutex::new(TimerState {
            done: false,
            waker: None,
        }));
        let worker_state = Arc::clone(&state);
        std::thread::spawn(move || {
            std::thread::sleep(duration);
            if let Ok(mut guard) = worker_state.lock() {
                guard.done = true;
                if let Some(waker) = guard.waker.take() {
                    waker.wake();
                }
            }
        });
        Box::pin(TimerFuture { state })
    }
}

/// A no-op sleeper that yields immediately without waiting (intended for tests).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopSleeper;

impl Sleeper for NoopSleeper {
    fn sleep(&self, _duration: Duration) -> SleepFuture {
        Box::pin(async {})
    }
}
