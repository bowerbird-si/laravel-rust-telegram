//! The Laravel for Rust Telegram notification channel and failure event.
//!
//! PHP: `NotificationChannels\Telegram\TelegramChannel` and `Illuminate\Notifications\Events\NotificationFailed`.

use laravel::event::Event;
use laravel::notification::{self, Receives};
use laravel_rust_telegram_core::{ChatId, Error, Payload, TelegramEnvelope};
use serde::{Deserialize, Serialize};

use crate::service::Telegram;

/// Where a notifiable receives [`TelegramChannel`] notifications.
///
/// Return `Some(TelegramRoute::FromMessage)` from [`Receives::route`] when a notifiable has no
/// stored chat ID but notifications may still address a chat explicitly with `.to(chat_id)`.
/// Returning `None` skips the channel before the notification message is built.
///
/// PHP: `routeNotificationFor('telegram')` returning an `int|string` chat ID, or routing from the
/// message's own `to(...)` call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TelegramRoute {
    /// A specific Telegram numeric chat ID or `@channelusername`.
    Chat(ChatId),
    /// Use the `chat_id` already set on the message with `.to(...)` (skips if unset).
    FromMessage,
}

impl TelegramRoute {
    /// Wraps a numeric or string chat ID as a route.
    #[must_use]
    pub fn chat(id: impl Into<ChatId>) -> Self {
        Self::Chat(id.into())
    }
}

impl From<ChatId> for TelegramRoute {
    fn from(id: ChatId) -> Self {
        Self::Chat(id)
    }
}

impl From<i64> for TelegramRoute {
    fn from(id: i64) -> Self {
        Self::Chat(ChatId::Id(id))
    }
}

impl From<i32> for TelegramRoute {
    fn from(id: i32) -> Self {
        Self::Chat(ChatId::Id(i64::from(id)))
    }
}

impl From<&str> for TelegramRoute {
    fn from(s: &str) -> Self {
        Self::Chat(ChatId::Username(s.to_owned()))
    }
}

impl From<String> for TelegramRoute {
    fn from(s: String) -> Self {
        Self::Chat(ChatId::Username(s))
    }
}

/// An anonymous notifiable targeting a single Telegram chat or channel.
///
/// PHP: `Notification::route('telegram', 12345)->notify(...)`.
///
/// ```
/// use laravel_rust_telegram::TelegramChat;
///
/// let chat = TelegramChat::new(12345);
/// assert_eq!(chat.chat_id(), &laravel_rust_telegram::ChatId::Id(12345));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelegramChat(ChatId);

impl TelegramChat {
    /// Creates an anonymous notifiable for the given chat ID or `@channelusername`.
    #[must_use]
    pub fn new(chat_id: impl Into<ChatId>) -> Self {
        Self(chat_id.into())
    }

    /// Returns the target [`ChatId`].
    #[must_use]
    pub const fn chat_id(&self) -> &ChatId {
        &self.0
    }
}

impl Receives<TelegramChannel> for TelegramChat {
    fn route(&self) -> Option<TelegramRoute> {
        Some(TelegramRoute::Chat(self.0.clone()))
    }
}

/// Dispatched when [`TelegramChannel`] fails to send a notification.
///
/// PHP: `Illuminate\Notifications\Events\NotificationFailed` dispatched by `TelegramChannel::send()`
/// with `['to' => ..., 'request' => ..., 'exception' => ...]`.
///
/// `request` excludes the dedicated per-message token override field (it preserves caller-supplied
/// message parameters), and `error` has bot tokens redacted.
#[derive(Debug, Clone, Event)]
pub struct NotificationFailed {
    /// The resolved Telegram chat ID, if one was set.
    pub to: Option<ChatId>,
    /// The Telegram Bot API method that failed (for example `"sendMessage"`).
    pub method: String,
    /// The Bot API request payload map (excludes the dedicated per-message token override field).
    pub request: Payload,
    /// The sanitized error returned by the Telegram client.
    pub error: Error,
}

impl NotificationFailed {
    /// Returns the HTTP status code if Telegram responded with an HTTP error.
    #[must_use]
    pub const fn status_code(&self) -> Option<u16> {
        self.error.status_code()
    }
}

/// Sends notifications to Telegram through the Bot API.
///
/// PHP: `NotificationChannels\Telegram\TelegramChannel`.
///
/// Skips sending when `message.can_send()` is `false` or when neither the message nor the route
/// provides a recipient `chat_id`. On failure (including send-time validation such as a missing
/// draft ID), dispatches [`NotificationFailed`] and returns the error, matching PHP's
/// dispatch-and-rethrow contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelegramChannel;

#[notification::channel(name = "telegram")]
impl TelegramChannel {
    /// Sends a [`TelegramEnvelope`] to the resolved recipient.
    ///
    /// PHP: `TelegramChannel::send()`.
    async fn send(route: TelegramRoute, message: TelegramEnvelope) -> laravel::Result<()> {
        if !message.can_send() {
            return Ok(());
        }

        // Message's own `chat_id` takes precedence over the notifiable's route, matching PHP.
        let recipient = match message.chat_id() {
            Some(chat_id) => chat_id,
            None => match route {
                TelegramRoute::Chat(chat_id) => chat_id,
                TelegramRoute::FromMessage => return Ok(()),
            },
        };

        let envelope = message.with_chat_id(recipient.clone());
        let telegram = laravel::resolve::<Telegram>().await?;

        match telegram.send_envelope(&envelope).await {
            Ok(_) => Ok(()),
            Err(error) => {
                NotificationFailed {
                    to: Some(recipient),
                    method: envelope.method_name().to_owned(),
                    request: envelope.to_payload(),
                    error: error.clone(),
                }
                .dispatch()
                .await?;
                Err(error.into())
            }
        }
    }
}
