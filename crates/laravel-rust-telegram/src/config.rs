//! Configuration section for `laravel-rust-telegram`.
//!
//! PHP: `config/services.php` (`services.telegram.*` and legacy `services.telegram-bot-api.*`).

use std::collections::BTreeMap;
use std::fmt;

use laravel::config::{Env, Section};
use laravel::time::ExactDuration;
use laravel_rust_telegram_core::{API_BASE_URI, BotToken, Endpoint};

/// Primary environment variable for the bot token.
const TOKEN_VARIABLE: &str = "TELEGRAM_BOT_TOKEN";

/// Fallback environment variable for the bot token.
const LEGACY_TOKEN_VARIABLE: &str = "TELEGRAM_TOKEN";

/// Environment variable for a custom Bot API base URI.
const BASE_URI_VARIABLE: &str = "TELEGRAM_BASE_URI";

/// Reads the bot token as a raw string so typed-env parse errors can never print a secret value.
///
/// Falls back to `TELEGRAM_TOKEN` when `TELEGRAM_BOT_TOKEN` is unset or blank.
fn read_token(env: &Env) -> Option<String> {
    env.get::<String>(TOKEN_VARIABLE)
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            env.get::<String>(LEGACY_TOKEN_VARIABLE)
                .filter(|v| !v.trim().is_empty())
        })
}

/// Package settings read from environment variables.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_telegram::TelegramConfig;
///
/// let _builder = Application::configure().with_config(|config, _env| {
///     config.section_mut::<TelegramConfig>().timeout = std::time::Duration::from_secs(15).into();
/// });
/// ```
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct TelegramConfig {
    /// Bot token (`TELEGRAM_BOT_TOKEN`, fallback `TELEGRAM_TOKEN`). Redacted from `Debug`.
    #[env(with = read_token)]
    pub token: Option<String>,
    /// Named bot profiles (`name -> raw token`) added in code for queued multi-bot notifications.
    ///
    /// Values are redacted in `Debug` (only bot names are shown).
    pub bots: BTreeMap<String, String>,
    /// Telegram Bot API base URI (`TELEGRAM_BASE_URI`). Defaults to `https://api.telegram.org`.
    ///
    /// Must be `https://` or `http://` on a numeric loopback IP (`127.0.0.0/8` or `::1`).
    #[env("TELEGRAM_BASE_URI", default = API_BASE_URI.to_owned())]
    pub base_uri: String,
    /// Per-request HTTP timeout in seconds (`TELEGRAM_TIMEOUT`). Defaults to 30 seconds.
    #[env("TELEGRAM_TIMEOUT", seconds, default = 30)]
    pub timeout: ExactDuration,
    /// TCP connection timeout in seconds (`TELEGRAM_CONNECT_TIMEOUT`). Defaults to 10 seconds.
    #[env("TELEGRAM_CONNECT_TIMEOUT", seconds, default = 10)]
    pub connect_timeout: ExactDuration,
}

impl fmt::Debug for TelegramConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let base_uri_desc = if self.base_uri == API_BASE_URI {
            "Telegram's default API"
        } else {
            "custom address from `TELEGRAM_BASE_URI`"
        };
        let bot_names: Vec<&str> = self.bots.keys().map(String::as_str).collect();
        f.debug_struct("TelegramConfig")
            .field(
                "token",
                if self.token.is_some() {
                    &"[redacted]"
                } else {
                    &None::<&str>
                },
            )
            .field("bots", &bot_names)
            .field("base_uri", &base_uri_desc)
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .finish()
    }
}

impl TelegramConfig {
    /// Registers a named bot token for messages selecting `.bot(name)`.
    pub fn bot(&mut self, name: impl Into<String>, token: impl Into<String>) -> &mut Self {
        self.bots.insert(name.into(), token.into());
        self
    }

    /// Parses and validates the configured Bot API [`Endpoint`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] naming `TELEGRAM_BASE_URI` without echoing the URL value.
    pub fn endpoint(&self) -> Result<Endpoint, ConfigError> {
        Endpoint::parse(&self.base_uri)
            .map_err(|err| ConfigError::new(format!("`{BASE_URI_VARIABLE}`: {err}")))
    }

    /// Parses and validates the configured default [`BotToken`], if set.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] without echoing the token value if it is malformed.
    pub fn bot_token(&self) -> Result<Option<BotToken>, ConfigError> {
        match &self.token {
            None => Ok(None),
            Some(raw) => BotToken::new(raw.clone())
                .map(Some)
                .map_err(|err| ConfigError::new(format!("`{TOKEN_VARIABLE}`: {err}"))),
        }
    }

    /// Parses and validates all named bot tokens configured in [`Self::bots`].
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] without echoing any token value if a name or token is invalid.
    pub fn named_bot_tokens(&self) -> Result<BTreeMap<String, BotToken>, ConfigError> {
        let mut parsed = BTreeMap::new();
        for (name, raw) in &self.bots {
            if !is_valid_bot_name(name) {
                return Err(ConfigError::new(
                    "named Telegram bot identifiers must be 1 to 64 ASCII letters, digits, '-', '_' or '.'",
                ));
            }
            let tok = BotToken::new(raw.clone())
                .map_err(|err| ConfigError::new(format!("telegram.bots.{name}: {err}")))?;
            parsed.insert(name.clone(), tok);
        }
        Ok(parsed)
    }

    /// Validates the endpoint, timeouts, default token, and named bot tokens.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] naming the invalid setting without leaking secret values.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.endpoint()?;
        if self.timeout.is_zero() || self.connect_timeout.is_zero() {
            return Err(ConfigError::new(
                "telegram.timeout and telegram.connect_timeout must be greater than zero",
            ));
        }
        let _ = self.bot_token()?;
        let _ = self.named_bot_tokens()?;
        Ok(())
    }
}

fn is_valid_bot_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Invalid Telegram configuration or missing production credentials.
///
/// Never contains the bot token or raw custom endpoint URLs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(String);

impl ConfigError {
    /// Creates a new configuration error.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
