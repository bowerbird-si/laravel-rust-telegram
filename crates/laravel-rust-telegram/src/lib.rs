//! Rust port of [`laravel-notification-channels/telegram`](https://github.com/laravel-notification-channels/telegram)
//! for [Laravel for Rust](https://github.com/laravel/rust-framework): Telegram Bot API notification
//! channel with fluent builders for text, files, locations, venues, contacts, polls, dice, media
//! groups, rich messages, drafts, keyboards, chunking, and `getUpdates`. Community package, not
//! affiliated with Laravel.
//!
//! ```
//! use laravel::Application;
//! use laravel_rust_telegram::TelegramServiceProvider;
//!
//! let _builder = Application::configure().with_providers(|providers| {
//!     providers.add(TelegramServiceProvider::new());
//! });
//! ```
//!
//! # Configuration
//!
//! Set `TELEGRAM_BOT_TOKEN` (never logged, never shown in `Debug` or error strings). See
//! [`TelegramConfig`] for named bots, base URI, and timeout settings.
//!
//! # Testing
//!
//! [`testing::fake`] intercepts [`TelegramChannel`] and [`Telegram`] service calls in
//! `APP_ENV=testing` without a bot token or network calls. Direct calls on [`Telegram::client`]
//! still use the configured HTTP client.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod testing;

mod channel;
mod config;
mod provider;
mod service;
mod transport;

pub use channel::{NotificationFailed, TelegramChannel, TelegramChat, TelegramRoute};
pub use config::{ConfigError, TelegramConfig};
pub use laravel::notification::Receives;
pub use laravel_rust_telegram_core::{
    API_BASE_URI, BlockquoteContent, BotToken, ChatId, Client, Coordinate, DEFAULT_CHUNK_SIZE,
    DEFAULT_CONNECT_TIMEOUT, DEFAULT_TIMEOUT, Endpoint, Error, FileInput, FileType, HorizontalAccuracy,
    HttpRequest, HttpResponse, InlineButton, InlineButtonKind, InlineButtonStyle, KeyboardButton,
    MAX_RATE_LIMIT_RETRIES, MAX_RESPONSE_BYTES, MAX_RETRY_AFTER, MAX_UPLOAD_BYTES, MultipartPart,
    MultipartValue, NoopSleeper, ParseMode, ParseModeInput, Payload, PollChoice, REDACTED, RichListItem,
    RichText, SendOutput, SharedFields, SleepFuture, Sleeper, StdSleeper, TelegramContact, TelegramDice,
    TelegramEnvelope, TelegramFile, TelegramLocation, TelegramMediaGroup, TelegramMessage, TelegramPoll,
    TelegramRichMessage, TelegramRichMessageDraft, TelegramUpdates, TelegramVenue, Transport, TransportError,
    WITHHELD_DESCRIPTION, decode_response, encode_form_params, encode_multipart, is_loopback_endpoint,
    is_valid_file_id, is_valid_url, parse_api_error, parse_retry_after, payload_to_multipart,
    redact_bot_path_segments, redact_token, sanitize_peer_description, sanitize_transport_message,
    validate_method_name,
};
pub use provider::TelegramServiceProvider;
pub use service::{Telegram, TelegramClient};
pub use transport::{TelegramTransport, TokioSleeper};

/// Returns the version of this crate.
///
/// ```
/// assert!(!laravel_rust_telegram::version().is_empty());
/// ```
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
