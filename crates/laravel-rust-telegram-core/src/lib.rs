//! Framework-free core for `laravel-rust-telegram`, a Rust port of
//! [`laravel-notification-channels/telegram`](https://github.com/laravel-notification-channels/telegram).
//! Community package, not affiliated with Laravel.
//!
//! This crate provides all framework-free Telegram Bot API notification pieces:
//!
//! - Fluent builders for text ([`TelegramMessage`]), files ([`TelegramFile`]), locations
//!   ([`TelegramLocation`]), venues ([`TelegramVenue`]), contacts ([`TelegramContact`]),
//!   polls ([`TelegramPoll`]), dice ([`TelegramDice`]), media groups ([`TelegramMediaGroup`]),
//!   rich messages ([`TelegramRichMessage`], [`TelegramRichMessageDraft`]), and updates
//!   ([`TelegramUpdates`]).
//! - Inline and reply keyboards, parse modes, Markdown/MarkdownV2 escaping, and UTF-8 message
//!   chunking.
//! - Transport-agnostic [`Client`] with form-urlencoded and multipart/form-data encoding,
//!   429 rate-limit retry, endpoint/method validation, and fail-closed bot token redaction.
//!
//! ```
//! use laravel_rust_telegram_core::{ParseMode, TelegramMessage};
//!
//! let message = TelegramMessage::create("Hello *Telegram*!")
//!     .to(12345)
//!     .parse_mode(ParseMode::Markdown)
//!     .button("Open docs", "https://example.com");
//!
//! let payload = message.to_payload();
//! assert_eq!(payload["chat_id"], 12345);
//! assert_eq!(payload["text"], "Hello *Telegram*!");
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod builders;
mod client;
mod envelope;
mod error;
mod file;
mod media_group;
mod message;
mod rich_message;
mod secret;
mod shared;
mod transport;
mod types;
mod wire;

use std::time::Duration;

pub use builders::{
    PollChoice, TelegramContact, TelegramDice, TelegramLocation, TelegramPoll, TelegramUpdates, TelegramVenue,
};
pub use client::{
    Client, Endpoint, decode_response, is_loopback_endpoint, parse_api_error, parse_retry_after,
    validate_method_name,
};
pub use envelope::{SendOutput, TelegramEnvelope};
pub use error::Error;
pub use file::{FileInput, MAX_UPLOAD_BYTES, TelegramFile, is_valid_file_id, is_valid_url};
pub use media_group::TelegramMediaGroup;
pub use message::TelegramMessage;
pub use rich_message::{
    BlockquoteContent, RichListItem, RichText, TelegramRichMessage, TelegramRichMessageDraft,
};
pub use secret::{
    BotToken, REDACTED, WITHHELD_DESCRIPTION, redact_bot_path_segments, redact_token,
    sanitize_peer_description, sanitize_transport_message,
};
pub use shared::SharedFields;
pub use transport::{
    HttpRequest, HttpResponse, NoopSleeper, SleepFuture, Sleeper, StdSleeper, Transport, TransportError,
};
pub use types::{
    ChatId, Coordinate, FileType, HorizontalAccuracy, InlineButton, InlineButtonKind, InlineButtonStyle,
    KeyboardButton, MultipartPart, MultipartValue, ParseMode, ParseModeInput, Payload, payload_to_multipart,
};
pub use wire::{encode_form_params, encode_multipart};

/// Default Telegram Bot API base URI. PHP: `Telegram::API_BASE_URI`.
pub const API_BASE_URI: &str = "https://api.telegram.org";

/// Default HTTP request timeout. PHP: `Telegram::DEFAULT_TIMEOUT`.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Default HTTP connection timeout. PHP: `Telegram::DEFAULT_CONNECT_TIMEOUT`.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum character length of a single Telegram text message chunk.
/// PHP: `TelegramMessage::DEFAULT_CHUNK_SIZE`.
pub const DEFAULT_CHUNK_SIZE: usize = 4096;

/// Maximum number of retries after an HTTP 429 rate-limit response.
/// PHP: `Telegram::MAX_RATE_LIMIT_RETRIES`.
pub const MAX_RATE_LIMIT_RETRIES: u32 = 1;

/// Longest `retry_after` duration (in seconds) waited before failing fast.
/// PHP: `Telegram::MAX_RETRY_AFTER`.
pub const MAX_RETRY_AFTER: u64 = 60;

/// Maximum response body size read from Telegram in bytes (1 MiB).
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Returns the version of this crate.
///
/// ```
/// assert!(!laravel_rust_telegram_core::version().is_empty());
/// ```
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
