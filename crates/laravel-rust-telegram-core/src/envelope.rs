//! Unified notification envelope and send output types.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::builders::{TelegramContact, TelegramDice, TelegramLocation, TelegramPoll, TelegramVenue};
use crate::error::Error;
use crate::file::TelegramFile;
use crate::media_group::TelegramMediaGroup;
use crate::message::TelegramMessage;
use crate::rich_message::{TelegramRichMessage, TelegramRichMessageDraft};
use crate::secret::BotToken;
use crate::types::{ChatId, Payload};

/// Any Telegram notification message accepted by [`crate::Client::send`] and the Laravel channel.
///
/// Implements `From` for every message builder as well as `String` and `&str` (matching PHP's
/// string-to-`TelegramMessage` coercion in `TelegramChannel::send()`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TelegramEnvelope {
    /// Text message (`sendMessage`).
    Message(TelegramMessage),
    /// File or media attachment (`sendDocument`, `sendPhoto`, etc.).
    File(TelegramFile),
    /// Location (`sendLocation`).
    Location(TelegramLocation),
    /// Venue (`sendVenue`).
    Venue(TelegramVenue),
    /// Contact (`sendContact`).
    Contact(TelegramContact),
    /// Poll or quiz (`sendPoll`).
    Poll(TelegramPoll),
    /// Animated dice (`sendDice`).
    Dice(TelegramDice),
    /// Media group / album (`sendMediaGroup`).
    MediaGroup(TelegramMediaGroup),
    /// Rich message (`sendRichMessage`).
    RichMessage(TelegramRichMessage),
    /// Streaming rich message draft (`sendRichMessageDraft`).
    RichMessageDraft(TelegramRichMessageDraft),
}

impl TelegramEnvelope {
    /// Returns `true` when the message's `send_when` condition permits sending.
    #[must_use]
    pub fn can_send(&self) -> bool {
        match self {
            Self::Message(m) => m.can_send(),
            Self::File(m) => m.can_send(),
            Self::Location(m) => m.can_send(),
            Self::Venue(m) => m.can_send(),
            Self::Contact(m) => m.can_send(),
            Self::Poll(m) => m.can_send(),
            Self::Dice(m) => m.can_send(),
            Self::MediaGroup(m) => m.can_send(),
            Self::RichMessage(m) => m.can_send(),
            Self::RichMessageDraft(m) => m.can_send(),
        }
    }

    /// Returns the recipient `chat_id` configured directly on the message, if any.
    #[must_use]
    pub fn chat_id(&self) -> Option<ChatId> {
        match self {
            Self::Message(m) => m.chat_id(),
            Self::File(m) => m.chat_id(),
            Self::Location(m) => m.chat_id(),
            Self::Venue(m) => m.chat_id(),
            Self::Contact(m) => m.chat_id(),
            Self::Poll(m) => m.chat_id(),
            Self::Dice(m) => m.chat_id(),
            Self::MediaGroup(m) => m.chat_id(),
            Self::RichMessage(m) => m.chat_id(),
            Self::RichMessageDraft(m) => m.chat_id(),
        }
    }

    /// Returns a copy of this envelope with `chat_id` set to `recipient`.
    #[must_use]
    pub fn with_chat_id(self, recipient: ChatId) -> Self {
        match self {
            Self::Message(m) => Self::Message(m.to(recipient)),
            Self::File(m) => Self::File(m.to(recipient)),
            Self::Location(m) => Self::Location(m.to(recipient)),
            Self::Venue(m) => Self::Venue(m.to(recipient)),
            Self::Contact(m) => Self::Contact(m.to(recipient)),
            Self::Poll(m) => Self::Poll(m.to(recipient)),
            Self::Dice(m) => Self::Dice(m.to(recipient)),
            Self::MediaGroup(m) => Self::MediaGroup(m.to(recipient)),
            Self::RichMessage(m) => Self::RichMessage(m.to(recipient)),
            Self::RichMessageDraft(m) => Self::RichMessageDraft(m.to(recipient)),
        }
    }

    /// Returns the per-message raw bot token override, if any.
    #[must_use]
    pub const fn token_override(&self) -> Option<&BotToken> {
        match self {
            Self::Message(m) => m.token_override(),
            Self::File(m) => m.token_override(),
            Self::Location(m) => m.token_override(),
            Self::Venue(m) => m.token_override(),
            Self::Contact(m) => m.token_override(),
            Self::Poll(m) => m.token_override(),
            Self::Dice(m) => m.token_override(),
            Self::MediaGroup(m) => m.token_override(),
            Self::RichMessage(m) => m.token_override(),
            Self::RichMessageDraft(m) => m.token_override(),
        }
    }

    /// Returns `true` if a raw token override was stripped during serialization (such as queueing).
    #[must_use]
    pub const fn token_was_omitted_on_serialize(&self) -> bool {
        match self {
            Self::Message(m) => m.token_was_omitted_on_serialize(),
            Self::File(m) => m.token_was_omitted_on_serialize(),
            Self::Location(m) => m.token_was_omitted_on_serialize(),
            Self::Venue(m) => m.token_was_omitted_on_serialize(),
            Self::Contact(m) => m.token_was_omitted_on_serialize(),
            Self::Poll(m) => m.token_was_omitted_on_serialize(),
            Self::Dice(m) => m.token_was_omitted_on_serialize(),
            Self::MediaGroup(m) => m.token_was_omitted_on_serialize(),
            Self::RichMessage(m) => m.token_was_omitted_on_serialize(),
            Self::RichMessageDraft(m) => m.token_was_omitted_on_serialize(),
        }
    }

    /// Returns the named bot profile configured on this message, if any.
    #[must_use]
    pub fn bot_name(&self) -> Option<&str> {
        match self {
            Self::Message(m) => m.bot_name(),
            Self::File(m) => m.bot_name(),
            Self::Location(m) => m.bot_name(),
            Self::Venue(m) => m.bot_name(),
            Self::Contact(m) => m.bot_name(),
            Self::Poll(m) => m.bot_name(),
            Self::Dice(m) => m.bot_name(),
            Self::MediaGroup(m) => m.bot_name(),
            Self::RichMessage(m) => m.bot_name(),
            Self::RichMessageDraft(m) => m.bot_name(),
        }
    }

    /// Returns the Bot API payload map for diagnostics and failure events.
    ///
    /// Never includes the dedicated per-message token override field.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        match self {
            Self::Message(m) => m.to_payload(),
            Self::File(m) => m.to_payload(),
            Self::Location(m) => m.to_payload(),
            Self::Venue(m) => m.to_payload(),
            Self::Contact(m) => m.to_payload(),
            Self::Poll(m) => m.to_payload(),
            Self::Dice(m) => m.to_payload(),
            Self::MediaGroup(m) => m.to_payload(),
            Self::RichMessage(m) => m.to_payload(),
            Self::RichMessageDraft(m) => m.to_payload(),
        }
    }

    /// Returns the Telegram Bot API endpoint method name for this message.
    #[must_use]
    pub const fn method_name(&self) -> &'static str {
        match self {
            Self::Message(_) => "sendMessage",
            Self::File(f) => f.file_type().send_method(),
            Self::Location(_) => "sendLocation",
            Self::Venue(_) => "sendVenue",
            Self::Contact(_) => "sendContact",
            Self::Poll(_) => "sendPoll",
            Self::Dice(_) => "sendDice",
            Self::MediaGroup(_) => "sendMediaGroup",
            Self::RichMessage(_) => "sendRichMessage",
            Self::RichMessageDraft(_) => "sendRichMessageDraft",
        }
    }

    /// Validates send-time invariants (draft ID presence and non-zero value, and stripped tokens).
    ///
    /// # Errors
    ///
    /// Returns [`Error::RichMessageDraftIdNotProvided`], [`Error::InvalidRichMessageDraftId`],
    /// or [`Error::InvalidToken`] when a raw per-message token was lost across serialization.
    pub fn validate(&self) -> Result<(), Error> {
        if self.token_was_omitted_on_serialize() {
            return Err(Error::InvalidToken(
                "per-message raw token overrides cannot be serialized for queued delivery; configure a named bot instead",
            ));
        }
        if let Self::RichMessageDraft(draft) = self {
            let _ = draft.checked_draft_payload()?;
        }
        Ok(())
    }
}

impl From<TelegramMessage> for TelegramEnvelope {
    fn from(m: TelegramMessage) -> Self {
        Self::Message(m)
    }
}

impl From<&str> for TelegramEnvelope {
    fn from(text: &str) -> Self {
        Self::Message(TelegramMessage::create(text))
    }
}

impl From<String> for TelegramEnvelope {
    fn from(text: String) -> Self {
        Self::Message(TelegramMessage::create(text))
    }
}

impl From<TelegramFile> for TelegramEnvelope {
    fn from(m: TelegramFile) -> Self {
        Self::File(m)
    }
}

impl From<TelegramLocation> for TelegramEnvelope {
    fn from(m: TelegramLocation) -> Self {
        Self::Location(m)
    }
}

impl From<TelegramVenue> for TelegramEnvelope {
    fn from(m: TelegramVenue) -> Self {
        Self::Venue(m)
    }
}

impl From<TelegramContact> for TelegramEnvelope {
    fn from(m: TelegramContact) -> Self {
        Self::Contact(m)
    }
}

impl From<TelegramPoll> for TelegramEnvelope {
    fn from(m: TelegramPoll) -> Self {
        Self::Poll(m)
    }
}

impl From<TelegramDice> for TelegramEnvelope {
    fn from(m: TelegramDice) -> Self {
        Self::Dice(m)
    }
}

impl From<TelegramMediaGroup> for TelegramEnvelope {
    fn from(m: TelegramMediaGroup) -> Self {
        Self::MediaGroup(m)
    }
}

impl From<TelegramRichMessage> for TelegramEnvelope {
    fn from(m: TelegramRichMessage) -> Self {
        Self::RichMessage(m)
    }
}

impl From<TelegramRichMessageDraft> for TelegramEnvelope {
    fn from(m: TelegramRichMessageDraft) -> Self {
        Self::RichMessageDraft(m)
    }
}

/// Decoded response returned by [`crate::Client::send`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SendOutput {
    /// A single decoded Telegram API JSON response object.
    Single(Value),
    /// Multiple decoded Telegram API JSON responses produced by a chunked [`TelegramMessage`].
    Chunked(Vec<Value>),
}

impl SendOutput {
    /// Returns the single response object when this is [`SendOutput::Single`].
    #[must_use]
    pub const fn as_single(&self) -> Option<&Value> {
        match self {
            Self::Single(v) => Some(v),
            Self::Chunked(_) => None,
        }
    }

    /// Returns the slice of responses when this is [`SendOutput::Chunked`].
    #[must_use]
    pub fn as_chunked(&self) -> Option<&[Value]> {
        match self {
            Self::Single(_) => None,
            Self::Chunked(v) => Some(v.as_slice()),
        }
    }
}
