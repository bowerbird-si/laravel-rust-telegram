//! Shared builder state and methods across all Telegram message types.
//!
//! PHP: `NotificationChannels\Telegram\Traits\HasSharedLogic` and `TelegramBase`.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::secret::BotToken;
use crate::types::{ChatId, InlineButton, KeyboardButton, ParseModeInput, Payload};

/// Shared fields embedded in every Telegram message builder.
///
/// Raw per-message bot tokens (`token`) are intentionally skipped during serialization so they
/// can never leak into `laravel::notification::fake()` assertion summaries. Instead, serializing
/// a message with an inline raw token sets `token_omitted_on_serialize = true` so a deserialized
/// (queued) delivery fails closed rather than silently sending with the default bot. Use
/// [`TelegramMessage::bot`](crate::TelegramMessage::bot) with named bots configured in `TelegramConfig` for multi-bot
/// queued notifications.
///
/// PHP: `NotificationChannels\Telegram\Traits\HasSharedLogic`.
#[derive(Clone, Default, PartialEq)]
pub struct SharedFields {
    /// Bot API parameters accumulated on this message.
    pub(crate) payload: Payload,
    /// Reply keyboard buttons added via `keyboard` / `keyboard_button`.
    pub(crate) keyboards: Vec<KeyboardButton>,
    /// Inline keyboard buttons added via `button*` / `inline_button`.
    pub(crate) buttons: Vec<InlineButton>,
    /// Ephemeral message parameters merged across helper calls.
    pub(crate) ephemeral_parameters: Map<String, Value>,
    /// Last reply markup object before `force_reply` was applied.
    pub(crate) reply_markup: Map<String, Value>,
    /// Optional `force_reply` flag applied only to `inline_keyboard` / `keyboard` markups.
    pub(crate) force_reply: Option<bool>,
    /// Optional per-message raw bot token override (never serialized, redacted in `Debug`).
    pub(crate) token: Option<BotToken>,
    /// Set to `true` if a raw per-message token was stripped when serializing this message.
    pub(crate) token_omitted_on_serialize: bool,
    /// Optional named bot profile configured in `TelegramConfig` (safe to serialize for queues).
    pub(crate) bot_name: Option<String>,
    /// Optional send condition (`None` defaults to `true`).
    pub(crate) send_condition: Option<bool>,
}

#[derive(Serialize, Deserialize)]
struct SerializedSharedFields {
    payload: Payload,
    keyboards: Vec<KeyboardButton>,
    buttons: Vec<InlineButton>,
    ephemeral_parameters: Map<String, Value>,
    reply_markup: Map<String, Value>,
    force_reply: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    token_redacted: bool,
    /// Captures legacy serialized `token` fields so deserialization fails closed instead of
    /// silently falling back to the default bot.
    #[serde(default, skip_serializing)]
    token: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bot_name: Option<String>,
    send_condition: Option<bool>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl Serialize for SharedFields {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let repr = SerializedSharedFields {
            payload: self.payload.clone(),
            keyboards: self.keyboards.clone(),
            buttons: self.buttons.clone(),
            ephemeral_parameters: self.ephemeral_parameters.clone(),
            reply_markup: self.reply_markup.clone(),
            force_reply: self.force_reply,
            token_redacted: self.token.is_some() || self.token_omitted_on_serialize,
            token: None,
            bot_name: self.bot_name.clone(),
            send_condition: self.send_condition,
        };
        repr.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedFields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = SerializedSharedFields::deserialize(deserializer)?;
        let had_legacy_token = repr.token.as_ref().is_some_and(|v| !v.is_null());
        Ok(Self {
            payload: repr.payload,
            keyboards: repr.keyboards,
            buttons: repr.buttons,
            ephemeral_parameters: repr.ephemeral_parameters,
            reply_markup: repr.reply_markup,
            force_reply: repr.force_reply,
            token: None,
            token_omitted_on_serialize: repr.token_redacted || had_legacy_token,
            bot_name: repr.bot_name,
            send_condition: repr.send_condition,
        })
    }
}

impl fmt::Debug for SharedFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedFields")
            .field("payload", &self.payload)
            .field("keyboards_len", &self.keyboards.len())
            .field("buttons_len", &self.buttons.len())
            .field("force_reply", &self.force_reply)
            .field("has_token", &self.token.is_some())
            .field("token_omitted_on_serialize", &self.token_omitted_on_serialize)
            .field("bot_name", &self.bot_name)
            .field("send_condition", &self.send_condition)
            .finish()
    }
}

impl SharedFields {
    /// Sets `chat_id`.
    pub fn set_to(&mut self, chat_id: impl Into<ChatId>) {
        self.payload
            .insert("chat_id".to_owned(), chat_id.into().to_json_value());
    }

    /// Returns `true` when `chat_id` is absent or explicitly `null`, matching PHP `isset()`.
    #[must_use]
    pub fn to_not_given(&self) -> bool {
        !matches!(self.payload.get("chat_id"), Some(v) if !v.is_null())
    }

    /// Returns the configured `chat_id` if present and non-null.
    #[must_use]
    pub fn chat_id(&self) -> Option<ChatId> {
        match self.payload.get("chat_id") {
            Some(Value::Number(n)) => n.as_i64().map(ChatId::Id),
            Some(Value::String(s)) => Some(ChatId::Username(s.clone())),
            _ => None,
        }
    }

    /// Sets `parse_mode`.
    pub fn set_parse_mode(&mut self, mode: impl Into<ParseModeInput>) {
        self.payload.insert(
            "parse_mode".to_owned(),
            Value::from(mode.into().as_str().to_owned()),
        );
    }

    /// Unsets `parse_mode`.
    pub fn clear_parse_mode(&mut self) {
        self.payload.remove("parse_mode");
    }

    /// Sets `reply_markup` from a JSON object, applying `force_reply` when appropriate.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Serialization`] if JSON encoding fails.
    pub fn set_keyboard_markup(&mut self, mut markup: Map<String, Value>) -> Result<(), Error> {
        self.reply_markup = markup.clone();

        if let Some(force) = self.force_reply
            && (markup.contains_key("inline_keyboard") || markup.contains_key("keyboard"))
        {
            markup.insert("force_reply".to_owned(), Value::from(force));
        }

        self.set_json_payload("reply_markup", &Value::Object(markup))
    }

    /// Sets `force_reply` and reapplies it to any existing keyboard markup.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Serialization`] if JSON encoding fails.
    pub fn set_force_reply(&mut self, force: bool) -> Result<(), Error> {
        self.force_reply = Some(force);
        if !self.reply_markup.is_empty() {
            let current = self.reply_markup.clone();
            self.set_keyboard_markup(current)?;
        }
        Ok(())
    }

    /// Appends a reply keyboard button and rebuilds `reply_markup`.
    ///
    /// Columns are clamped to at least 1, matching PHP `max(1, $columns)`.
    pub fn add_keyboard_button(&mut self, button: KeyboardButton, columns: usize) {
        let cols = columns.max(1);
        self.keyboards.push(button);
        let rows: Vec<Value> = self
            .keyboards
            .chunks(cols)
            .map(|chunk| Value::Array(chunk.iter().map(KeyboardButton::to_json_value).collect()))
            .collect();

        let mut markup = Map::new();
        markup.insert("keyboard".to_owned(), Value::Array(rows));
        markup.insert("one_time_keyboard".to_owned(), Value::from(true));
        markup.insert("resize_keyboard".to_owned(), Value::from(true));

        let _ = self.set_keyboard_markup(markup);
    }

    /// Appends an inline keyboard button and rebuilds `reply_markup`.
    ///
    /// Columns are clamped to at least 1, matching PHP `max(1, $columns)`.
    pub fn add_inline_button(&mut self, button: InlineButton, columns: usize) {
        let cols = columns.max(1);
        self.buttons.push(button);
        let rows: Vec<Value> = self
            .buttons
            .chunks(cols)
            .map(|chunk| Value::Array(chunk.iter().map(InlineButton::to_json_value).collect()))
            .collect();

        let mut markup = Map::new();
        markup.insert("inline_keyboard".to_owned(), Value::Array(rows));

        let _ = self.set_keyboard_markup(markup);
    }

    /// Merges ephemeral message parameters and encodes `ephemeral_message_parameters`.
    pub fn merge_ephemeral_parameters(&mut self, params: Map<String, Value>) {
        for (k, v) in params {
            self.ephemeral_parameters.insert(k, v);
        }
        let encoded = Value::Object(self.ephemeral_parameters.clone());
        let _ = self.set_json_payload("ephemeral_message_parameters", &encoded);
    }

    /// Sets a JSON-encoded string parameter in the payload.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Serialization`] if `value` cannot be serialized to JSON.
    pub fn set_json_payload(&mut self, key: &str, value: &Value) -> Result<(), Error> {
        let encoded = serde_json::to_string(value).map_err(|e| Error::Serialization(e.to_string()))?;
        self.payload.insert(key.to_owned(), Value::String(encoded));
        Ok(())
    }

    /// Sets a per-message raw bot token override.
    pub fn set_token(&mut self, token: BotToken) {
        self.token = Some(token);
        self.token_omitted_on_serialize = false;
    }

    /// Sets a named bot profile to resolve from `TelegramConfig`.
    pub fn set_bot_name(&mut self, name: impl Into<String>) {
        self.bot_name = Some(name.into());
    }

    /// Returns `true` if a per-message token override is set.
    #[must_use]
    pub const fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// Returns `true` if a per-message raw token was stripped by serialization (such as queueing).
    #[must_use]
    pub const fn token_was_omitted_on_serialize(&self) -> bool {
        self.token_omitted_on_serialize && self.token.is_none()
    }

    /// Returns the per-message raw token override, if any.
    #[must_use]
    pub const fn token(&self) -> Option<&BotToken> {
        self.token.as_ref()
    }

    /// Returns the named bot profile, if set.
    #[must_use]
    pub fn bot_name(&self) -> Option<&str> {
        self.bot_name.as_deref()
    }

    /// Merges arbitrary options into the payload.
    pub fn merge_options(&mut self, options: Payload) {
        for (k, v) in options {
            self.payload.insert(k, v);
        }
    }

    /// Sets the conditional send flag.
    pub fn set_send_when(&mut self, condition: bool) {
        self.send_condition = Some(condition);
    }

    /// Returns whether the message should be sent (defaults to `true`).
    #[must_use]
    pub fn can_send(&self) -> bool {
        self.send_condition.unwrap_or(true)
    }

    /// Returns a payload value by key.
    #[must_use]
    pub fn get_payload_value(&self, key: &str) -> Option<&Value> {
        self.payload.get(key)
    }

    /// Returns a clone of the shared payload map.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.payload.clone()
    }
}

/// Generates inherent fluent methods from `HasSharedLogic` on every Telegram message builder.
macro_rules! impl_shared_methods {
    ($ty:ty, $field:ident) => {
        impl $ty {
            /// Sets the recipient's Telegram chat ID or `@channelusername`.
            ///
            /// PHP: `HasSharedLogic::to()`.
            #[must_use]
            pub fn to(mut self, chat_id: impl Into<$crate::types::ChatId>) -> Self {
                self.$field.set_to(chat_id);
                self
            }

            /// Returns `true` if no non-null recipient `chat_id` has been set on this message.
            ///
            /// PHP: `HasSharedLogic::toNotGiven()`.
            #[must_use]
            pub fn to_not_given(&self) -> bool {
                self.$field.to_not_given()
            }

            /// Returns the configured recipient `chat_id`, if set.
            #[must_use]
            pub fn chat_id(&self) -> Option<$crate::types::ChatId> {
                self.$field.chat_id()
            }

            /// Sets the `parse_mode` of the message.
            ///
            /// PHP: `HasSharedLogic::parseMode()`.
            #[must_use]
            pub fn parse_mode(mut self, mode: impl Into<$crate::types::ParseModeInput>) -> Self {
                self.$field.set_parse_mode(mode);
                self
            }

            /// Unsets `parse_mode` so Telegram sends plain unformatted text.
            ///
            /// PHP: `HasSharedLogic::normal()`.
            #[must_use]
            pub fn normal(mut self) -> Self {
                self.$field.clear_parse_mode();
                self
            }

            /// Sets raw `reply_markup` from a JSON object.
            ///
            /// PHP: `HasSharedLogic::keyboardMarkup()`.
            #[must_use]
            pub fn keyboard_markup(mut self, markup: $crate::types::Payload) -> Self {
                let _ = self.$field.set_keyboard_markup(markup);
                self
            }

            /// Shows or hides the reply interface on `inline_keyboard` and `keyboard` markups.
            ///
            /// PHP: `HasSharedLogic::forceReply()`.
            #[must_use]
            pub fn force_reply(mut self, force: bool) -> Self {
                let _ = self.$field.set_force_reply(force);
                self
            }

            /// Adds a reply keyboard button using the default 2-column layout.
            ///
            /// PHP: `HasSharedLogic::keyboard()`.
            #[must_use]
            pub fn keyboard(mut self, text: impl Into<String>) -> Self {
                self.$field
                    .add_keyboard_button($crate::types::KeyboardButton::new(text), 2);
                self
            }

            /// Adds a configured [`KeyboardButton`](crate::KeyboardButton) with an explicit column count.
            ///
            /// PHP: `HasSharedLogic::keyboard($text, $columns, $requestContact, $requestLocation)`.
            #[must_use]
            pub fn keyboard_button(mut self, button: $crate::types::KeyboardButton, columns: usize) -> Self {
                self.$field.add_keyboard_button(button, columns);
                self
            }

            /// Adds an inline URL button using the default 2-column layout.
            ///
            /// PHP: `HasSharedLogic::button()`.
            #[must_use]
            pub fn button(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
                self.$field
                    .add_inline_button($crate::types::InlineButton::url(text, url), 2);
                self
            }

            /// Adds an inline callback-data button using the default 2-column layout.
            ///
            /// PHP: `HasSharedLogic::buttonWithCallback()`.
            #[must_use]
            pub fn button_with_callback(
                mut self,
                text: impl Into<String>,
                callback_data: impl Into<String>,
            ) -> Self {
                self.$field.add_inline_button(
                    $crate::types::InlineButton::callback(text, callback_data),
                    2,
                );
                self
            }

            /// Adds an inline Web App button using the default 2-column layout.
            ///
            /// PHP: `HasSharedLogic::buttonWithWebApp()`.
            #[must_use]
            pub fn button_with_web_app(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
                self.$field
                    .add_inline_button($crate::types::InlineButton::web_app(text, url), 2);
                self
            }

            /// Adds a disabled inline button using the default 2-column layout.
            ///
            /// PHP: `HasSharedLogic::disabledButton()`.
            #[must_use]
            pub fn disabled_button(mut self, text: impl Into<String>) -> Self {
                self.$field
                    .add_inline_button($crate::types::InlineButton::disabled(text), 2);
                self
            }

            /// Adds a configured [`InlineButton`](crate::InlineButton) (with style, emoji icon,
            /// and explicit column count).
            ///
            /// PHP: `HasSharedLogic::button*($text, ..., $columns, $style, $iconCustomEmojiId)`.
            #[must_use]
            pub fn inline_button(mut self, button: $crate::types::InlineButton, columns: usize) -> Self {
                self.$field.add_inline_button(button, columns);
                self
            }

            /// Sends the message silently when `disable` is `true`.
            ///
            /// PHP: `HasSharedLogic::disableNotification()`.
            #[must_use]
            pub fn disable_notification(mut self, disable: bool) -> Self {
                self.$field.payload.insert(
                    "disable_notification".to_owned(),
                    serde_json::Value::from(disable),
                );
                self
            }

            /// Sets `business_connection_id`.
            ///
            /// PHP: `HasSharedLogic::businessConnectionId()`.
            #[must_use]
            pub fn business_connection_id(mut self, id: impl Into<String>) -> Self {
                self.$field.payload.insert(
                    "business_connection_id".to_owned(),
                    serde_json::Value::from(id.into()),
                );
                self
            }

            /// Sets `message_thread_id` for forum topics.
            ///
            /// PHP: `HasSharedLogic::messageThreadId()`.
            #[must_use]
            pub fn message_thread_id(mut self, id: i64) -> Self {
                self.$field
                    .payload
                    .insert("message_thread_id".to_owned(), serde_json::Value::from(id));
                self
            }

            /// Sets `direct_messages_topic_id`.
            ///
            /// PHP: `HasSharedLogic::directMessagesTopicId()`.
            #[must_use]
            pub fn direct_messages_topic_id(mut self, id: i64) -> Self {
                self.$field.payload.insert(
                    "direct_messages_topic_id".to_owned(),
                    serde_json::Value::from(id),
                );
                self
            }

            /// Protects the sent message from forwarding and saving.
            ///
            /// PHP: `HasSharedLogic::protectContent()`.
            #[must_use]
            pub fn protect_content(mut self, protect: bool) -> Self {
                self.$field.payload.insert(
                    "protect_content".to_owned(),
                    serde_json::Value::from(protect),
                );
                self
            }

            /// Allows broadcasting up to 1000 messages per second using Telegram Stars.
            ///
            /// PHP: `HasSharedLogic::allowPaidBroadcast()`.
            #[must_use]
            pub fn allow_paid_broadcast(mut self, allow: bool) -> Self {
                self.$field.payload.insert(
                    "allow_paid_broadcast".to_owned(),
                    serde_json::Value::from(allow),
                );
                self
            }

            /// Sets `message_effect_id`.
            ///
            /// PHP: `HasSharedLogic::messageEffectId()`.
            #[must_use]
            pub fn message_effect_id(mut self, id: impl Into<String>) -> Self {
                self.$field.payload.insert(
                    "message_effect_id".to_owned(),
                    serde_json::Value::from(id.into()),
                );
                self
            }

            /// Merges parameters into `ephemeral_message_parameters`.
            ///
            /// PHP: `HasSharedLogic::ephemeralMessageParameters()`.
            #[must_use]
            pub fn ephemeral_message_parameters(mut self, params: $crate::types::Payload) -> Self {
                self.$field.merge_ephemeral_parameters(params);
                self
            }

            /// Sets `receiver_user_id` inside `ephemeral_message_parameters`.
            ///
            /// PHP: `HasSharedLogic::receiverUserId()`.
            #[must_use]
            pub fn receiver_user_id(mut self, user_id: i64) -> Self {
                let mut map = serde_json::Map::new();
                map.insert(
                    "receiver_user_id".to_owned(),
                    serde_json::Value::from(user_id),
                );
                self.$field.merge_ephemeral_parameters(map);
                self
            }

            /// Sets `callback_query_id` inside `ephemeral_message_parameters`.
            ///
            /// PHP: `HasSharedLogic::callbackQueryId()`.
            #[must_use]
            pub fn callback_query_id(mut self, callback_query_id: impl Into<String>) -> Self {
                let mut map = serde_json::Map::new();
                map.insert(
                    "callback_query_id".to_owned(),
                    serde_json::Value::from(callback_query_id.into()),
                );
                self.$field.merge_ephemeral_parameters(map);
                self
            }

            /// Sets `replace_callback_query_message` inside `ephemeral_message_parameters`.
            ///
            /// PHP: `HasSharedLogic::replaceCallbackQueryMessage()`.
            #[must_use]
            pub fn replace_callback_query_message(mut self, replace: bool) -> Self {
                let mut map = serde_json::Map::new();
                map.insert(
                    "replace_callback_query_message".to_owned(),
                    serde_json::Value::from(replace),
                );
                self.$field.merge_ephemeral_parameters(map);
                self
            }

            /// Sets `reply_parameters` as a JSON-encoded string.
            ///
            /// PHP: `HasSharedLogic::replyParameters()`.
            #[must_use]
            pub fn reply_parameters(mut self, params: serde_json::Value) -> Self {
                let _ = self.$field.set_json_payload("reply_parameters", &params);
                self
            }

            /// Sets `suggested_post_parameters` as a JSON-encoded string.
            ///
            /// PHP: `HasSharedLogic::suggestedPostParameters()`.
            #[must_use]
            pub fn suggested_post_parameters(mut self, params: serde_json::Value) -> Self {
                let _ = self
                    .$field
                    .set_json_payload("suggested_post_parameters", &params);
                self
            }

            /// Overrides the default bot token for this message only (synchronous/direct sends).
            ///
            /// Raw tokens are never serialized so they cannot leak into notification fakes. For
            /// queued multi-bot notifications, configure a named bot in `TelegramConfig` and select
            /// it with [`bot`](Self::bot).
            ///
            /// PHP: `HasSharedLogic::token()`.
            ///
            /// # Errors
            ///
            /// Returns [`Error::MissingToken`](crate::Error::MissingToken) or
            /// [`Error::InvalidToken`](crate::Error::InvalidToken) if the token is invalid.
            pub fn token(mut self, token: impl Into<String>) -> Result<Self, $crate::Error> {
                let validated = $crate::secret::BotToken::new(token)?;
                self.$field.set_token(validated);
                Ok(self)
            }

            /// Overrides the default bot token with an already validated [`BotToken`](crate::BotToken).
            #[must_use]
            pub fn bot_token(mut self, token: $crate::secret::BotToken) -> Self {
                self.$field.set_token(token);
                self
            }

            /// Selects a named bot configured in `TelegramConfig` (safe for queued notifications).
            #[must_use]
            pub fn bot(mut self, name: impl Into<String>) -> Self {
                self.$field.set_bot_name(name);
                self
            }

            /// Returns `true` if a per-message raw bot token override is set.
            ///
            /// PHP: `HasSharedLogic::hasToken()`.
            #[must_use]
            pub const fn has_token(&self) -> bool {
                self.$field.has_token()
            }

            /// Returns `true` if a raw token override was stripped during serialization.
            #[must_use]
            pub const fn token_was_omitted_on_serialize(&self) -> bool {
                self.$field.token_was_omitted_on_serialize()
            }

            /// Returns the per-message bot token override, if any.
            #[must_use]
            pub const fn token_override(&self) -> Option<&$crate::secret::BotToken> {
                self.$field.token()
            }

            /// Returns the named bot profile, if set.
            #[must_use]
            pub fn bot_name(&self) -> Option<&str> {
                self.$field.bot_name()
            }

            /// Merges arbitrary Bot API parameters into this message's payload.
            ///
            /// PHP: `HasSharedLogic::options()`.
            #[must_use]
            pub fn options(mut self, options: $crate::types::Payload) -> Self {
                self.$field.merge_options(options);
                self
            }

            /// Controls whether this message should be sent when dispatched through a channel.
            ///
            /// PHP: `HasSharedLogic::sendWhen()`.
            #[must_use]
            pub fn send_when(mut self, condition: bool) -> Self {
                self.$field.set_send_when(condition);
                self
            }

            /// Evaluates a predicate to decide whether this message should be sent.
            ///
            /// PHP: `HasSharedLogic::sendWhen(callable)`.
            #[must_use]
            pub fn send_when_fn(mut self, condition: impl FnOnce() -> bool) -> Self {
                self.$field.set_send_when(condition());
                self
            }

            /// Returns `true` when the message is allowed to be sent.
            ///
            /// PHP: `HasSharedLogic::canSend()`.
            #[must_use]
            pub fn can_send(&self) -> bool {
                self.$field.can_send()
            }

            /// Conditionally transforms the builder when `condition` is `true`.
            ///
            /// PHP: `Illuminate\Support\Traits\Conditionable::when()`.
            #[must_use]
            pub fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
                if condition { f(self) } else { self }
            }

            /// Returns the raw payload value for `key`, if present.
            ///
            /// PHP: `HasSharedLogic::getPayloadValue()`.
            #[must_use]
            pub fn get_payload_value(&self, key: &str) -> Option<&serde_json::Value> {
                self.$field.get_payload_value(key)
            }
        }
    };
}

pub(crate) use impl_shared_methods;
