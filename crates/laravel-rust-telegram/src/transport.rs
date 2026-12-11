//! Dedicated `reqwest` transport and Tokio sleeper for `laravel-rust-telegram`.

use std::time::Duration;

use laravel::http::client::reqwest;
use laravel_rust_telegram_core::{
    Endpoint, HttpRequest, HttpResponse, MAX_RESPONSE_BYTES, SleepFuture, Sleeper, Transport, TransportError,
    is_loopback_endpoint,
};

use crate::config::{ConfigError, TelegramConfig};

/// Carries Bot API requests on a dedicated `reqwest::Client` bound to one validated [`Endpoint`].
///
/// Redirects and client-level retries are disabled so every attempt puts at most one request
/// on the wire and never forwards the URL-embedded bot token to another host. Every outbound
/// [`HttpRequest::url`] is verified against the configured [`Endpoint`] before sending, and
/// requests to `http://` numeric loopback endpoints (`127.0.0.0/8` or `::1`) use a separate
/// no-proxy client so ambient proxy variables cannot intercept cleartext local test traffic.
#[derive(Clone)]
pub struct TelegramTransport {
    endpoint: Endpoint,
    http: reqwest::Client,
    direct: Option<reqwest::Client>,
    timeout: Duration,
}

impl std::fmt::Debug for TelegramTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TelegramTransport")
            .field("endpoint", &self.endpoint)
            .field("has_direct_loopback_client", &self.direct.is_some())
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl TelegramTransport {
    /// Builds a transport bound to `endpoint` from [`TelegramConfig`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if building the underlying HTTP client fails.
    pub fn new(config: &TelegramConfig, endpoint: &Endpoint) -> Result<Self, ConfigError> {
        install_tls_provider();

        let build = |direct: bool| {
            let mut builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(*config.connect_timeout);
            if direct {
                builder = builder.no_proxy();
            }
            builder
                .build()
                .map_err(|_| ConfigError::new("could not build Telegram HTTP client"))
        };

        let direct = is_loopback_endpoint(endpoint.as_str())
            .then(|| build(true))
            .transpose()?;
        let http = build(false)?;

        Ok(Self {
            endpoint: endpoint.clone(),
            http,
            direct,
            timeout: *config.timeout,
        })
    }

    async fn post(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        if !self.endpoint.matches_request_url(&request.url) {
            return Err(TransportError::Connect(
                "request URL does not match the configured Telegram endpoint".to_owned(),
            ));
        }

        let http = if is_loopback_endpoint(&request.url) {
            self.direct.as_ref().ok_or_else(|| {
                TransportError::Connect("no no-proxy HTTP client configured for loopback endpoint".to_owned())
            })?
        } else {
            &self.http
        };

        let mut req = http.post(&request.url);
        for (name, value) in &request.headers {
            req = req.header(name, value);
        }

        let mut response = req
            .body(request.body)
            .timeout(self.timeout)
            .send()
            .await
            .map_err(transport_error)?;

        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                value
                    .to_str()
                    .ok()
                    .map(|val| (name.as_str().to_owned(), val.to_owned()))
            })
            .collect();

        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                body.resize(MAX_RESPONSE_BYTES + 1, 0);
                break;
            }
            body.extend_from_slice(&chunk);
        }

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

/// Maps `reqwest::Error` into fixed local diagnostics so neither URLs nor peer strings leak.
fn transport_error(error: reqwest::Error) -> TransportError {
    if error.is_timeout() {
        TransportError::Timeout("request timed out".to_owned())
    } else if error.is_connect() {
        TransportError::Connect("connection to Telegram failed".to_owned())
    } else if error.is_redirect() {
        TransportError::Connect("unexpected redirect rejected".to_owned())
    } else if error.is_body() || error.is_decode() {
        TransportError::Connect("failed reading Telegram response body".to_owned())
    } else {
        TransportError::Connect("HTTP transport error".to_owned())
    }
}

fn install_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated, reason = "matches the TLS provider installed by laravel-rust")]
        let provider = rustls::crypto::ring::default_provider();
        let _ = provider.install_default();
    }
}

impl Transport for TelegramTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        self.post(request).await
    }
}

/// [`Sleeper`] backed by [`tokio::time::sleep`].
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioSleeper;

impl Sleeper for TokioSleeper {
    fn sleep(&self, duration: Duration) -> SleepFuture {
        Box::pin(tokio::time::sleep(duration))
    }
}
