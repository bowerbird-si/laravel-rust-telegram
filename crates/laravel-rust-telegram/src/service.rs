//! Container-managed Telegram service.
//!
//! PHP: `NotificationChannels\Telegram\Telegram` container binding and `Facades\Telegram`.

use std::fmt;
use std::sync::{Arc, Mutex};

use laravel_rust_telegram_core::{
    Client, Error, SendOutput, TelegramEnvelope, TelegramRichMessageDraft, TelegramUpdates,
};
use serde_json::Value;

use crate::config::{ConfigError, TelegramConfig};
use crate::testing::FakeState;
use crate::transport::{TelegramTransport, TokioSleeper};

/// Telegram Bot API client backed by [`TelegramTransport`].
pub type TelegramClient = Client<TelegramTransport>;

/// Container service for sending Telegram messages and calling Bot API methods.
///
/// PHP: `app(NotificationChannels\Telegram\Telegram::class)` and `Facades\Telegram`.
///
/// ```no_run
/// use laravel_rust_telegram::{Telegram, TelegramMessage};
///
/// # async fn example() -> laravel::Result<()> {
/// let telegram = (*laravel::resolve::<Telegram>().await?).clone();
/// let message = TelegramMessage::create("Deployed *v1.0*!").to(12345);
/// telegram.send(message).await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Telegram {
    inner: Arc<Inner>,
}

struct Inner {
    client: Result<Arc<TelegramClient>, ConfigError>,
    fake: Mutex<Option<FakeState>>,
}

impl fmt::Debug for Telegram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = match &self.inner.client {
            Ok(client) => {
                if client.has_token() {
                    "ready"
                } else {
                    "ready (no default token)"
                }
            }
            Err(_) => "misconfigured",
        };
        f.debug_struct("Telegram").field("state", &state).finish()
    }
}

impl Telegram {
    /// Builds the service from [`TelegramConfig`].
    ///
    /// Configuration errors are captured so non-production apps that do not use Telegram can boot
    /// and surface the error only when sending.
    #[must_use]
    pub fn from_config(config: &TelegramConfig) -> Self {
        Self {
            inner: Arc::new(Inner {
                client: build_client(config),
                fake: Mutex::new(None),
            }),
        }
    }

    /// Returns the underlying [`TelegramClient`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the service configuration was invalid.
    pub fn client(&self) -> Result<&TelegramClient, ConfigError> {
        self.inner.client.as_deref().map_err(Clone::clone)
    }

    /// Returns the configuration error if the client could not be constructed.
    #[must_use]
    pub fn config_error(&self) -> Option<&ConfigError> {
        self.inner.client.as_ref().err()
    }

    /// Validates that the service is ready to send; in production, requires a configured bot token.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when configuration is invalid or `TELEGRAM_BOT_TOKEN` is missing in production.
    pub fn check(&self, production: bool) -> Result<(), ConfigError> {
        let client = self.client()?;
        if production && !client.has_token() {
            return Err(ConfigError::new(
                "`TELEGRAM_BOT_TOKEN` is not set (required in production)",
            ));
        }
        Ok(())
    }

    /// Sends any message convertible into [`TelegramEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns [`laravel::Error`] on configuration, fake, validation, transport, or Telegram API error.
    pub async fn send(&self, message: impl Into<TelegramEnvelope>) -> laravel::Result<SendOutput> {
        let envelope = message.into();
        self.send_envelope(&envelope).await.map_err(Into::into)
    }

    /// Sends an envelope and preserves the typed core [`Error`] for channel failure event reporting.
    pub(crate) async fn send_envelope(&self, envelope: &TelegramEnvelope) -> Result<SendOutput, Error> {
        if let Some(fake) = self.fake() {
            return fake.record_send(envelope);
        }
        let client = self
            .client()
            .map_err(|err| Error::Communication(err.to_string()))?;
        client.send(envelope).await
    }

    /// Finalizes a [`TelegramRichMessageDraft`] into a permanent message via `sendRichMessage`.
    ///
    /// # Errors
    ///
    /// Returns [`laravel::Error`] on configuration, transport, or Telegram API error.
    pub async fn finalize_draft(&self, draft: &TelegramRichMessageDraft) -> laravel::Result<Value> {
        if let Some(fake) = self.fake() {
            return Ok(fake.record_finalize(draft)?);
        }
        Ok(self.client()?.finalize_draft(draft).await?)
    }

    /// Fetches updates via `getUpdates`.
    ///
    /// PHP: `TelegramUpdates::get()`.
    ///
    /// # Errors
    ///
    /// Returns [`laravel::Error`] on configuration, transport, or Telegram API error.
    pub async fn updates(&self, query: &TelegramUpdates) -> laravel::Result<Value> {
        if let Some(fake) = self.fake() {
            return Ok(fake.record_updates(query)?);
        }
        Ok(self.client()?.fetch_updates(query).await?)
    }

    pub(crate) fn set_fake(&self, state: Option<FakeState>) {
        if let Ok(mut guard) = self.inner.fake.lock() {
            *guard = state;
        }
    }

    pub(crate) fn fake(&self) -> Option<FakeState> {
        self.inner.fake.lock().ok().and_then(|g| g.clone())
    }
}

fn build_client(config: &TelegramConfig) -> Result<Arc<TelegramClient>, ConfigError> {
    config.validate()?;
    let endpoint = config.endpoint()?;
    let token = config.bot_token()?;
    let transport = TelegramTransport::new(config, &endpoint)?;
    let client = Client::new(token, transport)
        .with_endpoint(endpoint)
        .with_sleeper(Arc::new(TokioSleeper));
    Ok(Arc::new(client))
}
