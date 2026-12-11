//! Container-managed Telegram service.
//!
//! PHP: `NotificationChannels\Telegram\Telegram` container binding and `Facades\Telegram`.

use std::collections::BTreeMap;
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
    bots: BTreeMap<String, Arc<TelegramClient>>,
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
        let bot_names: Vec<&str> = self.inner.bots.keys().map(String::as_str).collect();
        f.debug_struct("Telegram")
            .field("state", &state)
            .field("bots", &bot_names)
            .finish()
    }
}

impl Telegram {
    /// Builds the service from [`TelegramConfig`].
    ///
    /// Configuration errors are captured so non-production apps that do not use Telegram can boot
    /// and surface the error only when sending.
    #[must_use]
    pub fn from_config(config: &TelegramConfig) -> Self {
        let (client, bots) = build_clients(config);
        Self {
            inner: Arc::new(Inner {
                client,
                bots,
                fake: Mutex::new(None),
            }),
        }
    }

    /// Returns the underlying default [`TelegramClient`].
    ///
    /// Calling methods directly on this client bypasses [`crate::testing::fake`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the service configuration was invalid.
    pub fn client(&self) -> Result<&TelegramClient, ConfigError> {
        self.client_for(None)
    }

    /// Returns the [`TelegramClient`] for a named bot profile, or the default client when `None`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if the configuration is invalid or the named bot does not exist.
    pub fn client_for(&self, bot_name: Option<&str>) -> Result<&TelegramClient, ConfigError> {
        match bot_name {
            None => self.inner.client.as_deref().map_err(Clone::clone),
            Some(name) => {
                let _ = self.inner.client.as_deref().map_err(Clone::clone)?;
                self.inner
                    .bots
                    .get(name)
                    .map(Arc::as_ref)
                    .ok_or_else(|| ConfigError::new(format!("no Telegram bot is named `{name}`")))
            }
        }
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
            .client_for(envelope.bot_name())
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
        Ok(self.client_for(draft.bot_name())?.finalize_draft(draft).await?)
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

fn build_clients(
    config: &TelegramConfig,
) -> (
    Result<Arc<TelegramClient>, ConfigError>,
    BTreeMap<String, Arc<TelegramClient>>,
) {
    if let Err(err) = config.validate() {
        return (Err(err), BTreeMap::new());
    }
    let endpoint = match config.endpoint() {
        Ok(ep) => ep,
        Err(err) => return (Err(err), BTreeMap::new()),
    };
    let token = match config.bot_token() {
        Ok(tok) => tok,
        Err(err) => return (Err(err), BTreeMap::new()),
    };
    let named_tokens = match config.named_bot_tokens() {
        Ok(map) => map,
        Err(err) => return (Err(err), BTreeMap::new()),
    };
    let transport = match TelegramTransport::new(config, &endpoint) {
        Ok(t) => t,
        Err(err) => return (Err(err), BTreeMap::new()),
    };

    let sleeper: Arc<dyn laravel_rust_telegram_core::Sleeper> = Arc::new(TokioSleeper);
    let default_client = Arc::new(
        Client::new(token, transport.clone())
            .with_endpoint(endpoint.clone())
            .with_sleeper(Arc::clone(&sleeper)),
    );

    let mut bots = BTreeMap::new();
    for (name, bot_tok) in named_tokens {
        let bot_client = Arc::new(
            Client::new(Some(bot_tok), transport.clone())
                .with_endpoint(endpoint.clone())
                .with_sleeper(Arc::clone(&sleeper)),
        );
        bots.insert(name, bot_client);
    }

    (Ok(default_client), bots)
}
