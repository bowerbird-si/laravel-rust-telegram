//! Core types, enums, keyboard buttons, and upload descriptors.
//!
//! PHP: `NotificationChannels\Telegram\Enums\ParseMode`, `FileType`, and shared parameter types.

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;

/// A JSON object payload with insertion-order preservation.
pub type Payload = Map<String, Value>;

/// Formatting mode for Telegram text and captions.
///
/// PHP: `NotificationChannels\Telegram\Enums\ParseMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ParseMode {
    /// Legacy Markdown (`"Markdown"`).
    #[serde(rename = "Markdown")]
    Markdown,
    /// HTML formatting (`"HTML"`).
    #[serde(rename = "HTML")]
    Html,
    /// MarkdownV2 (`"MarkdownV2"`).
    #[serde(rename = "MarkdownV2")]
    MarkdownV2,
}

impl ParseMode {
    /// All supported `ParseMode` variants in upstream PHP declaration order.
    pub const ALL: [Self; 3] = [Self::Markdown, Self::Html, Self::MarkdownV2];

    /// Returns the Bot API wire value for this parse mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown",
            Self::Html => "HTML",
            Self::MarkdownV2 => "MarkdownV2",
        }
    }
}

/// Argument accepted by `parse_mode` methods: either a typed [`ParseMode`] or a raw string.
///
/// PHP: `ParseMode|string`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum ParseModeInput {
    /// A known [`ParseMode`] variant.
    Known(ParseMode),
    /// A custom or forward-compatible parse mode string.
    Raw(String),
}

impl ParseModeInput {
    /// Returns the Bot API string representation.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Known(m) => m.as_str(),
            Self::Raw(s) => s.as_str(),
        }
    }
}

impl From<ParseMode> for ParseModeInput {
    fn from(mode: ParseMode) -> Self {
        Self::Known(mode)
    }
}

impl From<&str> for ParseModeInput {
    fn from(s: &str) -> Self {
        Self::Raw(s.to_owned())
    }
}

impl From<String> for ParseModeInput {
    fn from(s: String) -> Self {
        Self::Raw(s)
    }
}

/// Telegram Bot API file types supported by [`crate::TelegramFile`] and [`crate::TelegramMediaGroup`].
///
/// PHP: `NotificationChannels\Telegram\Enums\FileType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileType {
    /// General document (`document`, `sendDocument`).
    Document,
    /// Photo (`photo`, `sendPhoto`).
    Photo,
    /// Audio file (`audio`, `sendAudio`).
    Audio,
    /// Video file (`video`, `sendVideo`).
    Video,
    /// Animation / GIF (`animation`, `sendAnimation`).
    Animation,
    /// Voice note (`voice`, `sendVoice`).
    Voice,
    /// Round video note (`video_note`, `sendVideoNote`). Does not support captions.
    VideoNote,
    /// Sticker (`sticker`, `sendSticker`). Does not support captions.
    Sticker,
    /// Live photo (`live_photo`, `sendLivePhoto`).
    LivePhoto,
}

impl FileType {
    /// All file type variants in PHP declaration order.
    pub const ALL: [Self; 9] = [
        Self::Document,
        Self::Photo,
        Self::Audio,
        Self::Video,
        Self::Animation,
        Self::Voice,
        Self::VideoNote,
        Self::Sticker,
        Self::LivePhoto,
    ];

    /// Returns the Bot API payload field name (for example `"video_note"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Photo => "photo",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Animation => "animation",
            Self::Voice => "voice",
            Self::VideoNote => "video_note",
            Self::Sticker => "sticker",
            Self::LivePhoto => "live_photo",
        }
    }

    /// Returns the PHP enum case name (for example `"VideoNote"`).
    #[must_use]
    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::Document => "Document",
            Self::Photo => "Photo",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Animation => "Animation",
            Self::Voice => "Voice",
            Self::VideoNote => "VideoNote",
            Self::Sticker => "Sticker",
            Self::LivePhoto => "LivePhoto",
        }
    }

    /// Returns the Bot API send method name (for example `"sendVideoNote"`).
    #[must_use]
    pub const fn send_method(self) -> &'static str {
        match self {
            Self::Document => "sendDocument",
            Self::Photo => "sendPhoto",
            Self::Audio => "sendAudio",
            Self::Video => "sendVideo",
            Self::Animation => "sendAnimation",
            Self::Voice => "sendVoice",
            Self::VideoNote => "sendVideoNote",
            Self::Sticker => "sendSticker",
            Self::LivePhoto => "sendLivePhoto",
        }
    }

    /// Returns `true` if Telegram supports a `caption` field for this file type.
    ///
    /// PHP: `TelegramFile::supportsCaptions()` (`VideoNote` and `Sticker` return `false`).
    #[must_use]
    pub const fn supports_caption(self) -> bool {
        !matches!(self, Self::VideoNote | Self::Sticker)
    }

    /// Returns a map of PHP enum case names to Bot API values.
    ///
    /// PHP: `FileType::toArray()`.
    #[must_use]
    pub fn to_array() -> BTreeMap<&'static str, &'static str> {
        Self::ALL
            .into_iter()
            .map(|t| (t.variant_name(), t.as_str()))
            .collect()
    }
}

impl FromStr for FileType {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "document" => Ok(Self::Document),
            "photo" => Ok(Self::Photo),
            "audio" => Ok(Self::Audio),
            "video" => Ok(Self::Video),
            "animation" => Ok(Self::Animation),
            "voice" => Ok(Self::Voice),
            "video_note" => Ok(Self::VideoNote),
            "sticker" => Ok(Self::Sticker),
            "live_photo" => Ok(Self::LivePhoto),
            other => Err(Error::invalid_file_type(other)),
        }
    }
}

/// Unique identifier for a target Telegram chat or `@channelusername`.
///
/// PHP: `int|string $chatId`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum ChatId {
    /// Numeric chat identifier (positive for users, negative for groups/supergroups/channels).
    Id(i64),
    /// String chat identifier or `@channelusername`.
    Username(String),
}

impl ChatId {
    /// Converts the chat ID to its JSON payload value.
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        match self {
            Self::Id(id) => Value::from(*id),
            Self::Username(name) => Value::from(name.clone()),
        }
    }
}

impl From<i64> for ChatId {
    fn from(id: i64) -> Self {
        Self::Id(id)
    }
}

impl From<i32> for ChatId {
    fn from(id: i32) -> Self {
        Self::Id(i64::from(id))
    }
}

impl From<&str> for ChatId {
    fn from(s: &str) -> Self {
        Self::Username(s.to_owned())
    }
}

impl From<String> for ChatId {
    fn from(s: String) -> Self {
        Self::Username(s)
    }
}

/// Latitude or longitude value matching PHP's `float|string`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum Coordinate {
    /// Floating-point coordinate.
    Float(f64),
    /// String coordinate (kept verbatim in the payload, as in PHP).
    String(String),
}

impl Coordinate {
    /// Converts the coordinate to its JSON payload value.
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        match self {
            Self::Float(v) => Value::from(*v),
            Self::String(s) => Value::from(s.clone()),
        }
    }
}

impl From<f64> for Coordinate {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<f32> for Coordinate {
    fn from(v: f32) -> Self {
        Self::Float(f64::from(v))
    }
}

impl From<&str> for Coordinate {
    fn from(s: &str) -> Self {
        Self::String(s.to_owned())
    }
}

impl From<String> for Coordinate {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

/// Horizontal accuracy value matching PHP's `float|int|string`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum HorizontalAccuracy {
    /// Integer meters.
    Int(i64),
    /// Floating-point meters.
    Float(f64),
    /// String representation.
    String(String),
}

impl HorizontalAccuracy {
    /// Converts the accuracy to its JSON payload value.
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        match self {
            Self::Int(v) => Value::from(*v),
            Self::Float(v) => Value::from(*v),
            Self::String(s) => Value::from(s.clone()),
        }
    }
}

impl From<i64> for HorizontalAccuracy {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<i32> for HorizontalAccuracy {
    fn from(v: i32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<f64> for HorizontalAccuracy {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}

impl From<&str> for HorizontalAccuracy {
    fn from(s: &str) -> Self {
        Self::String(s.to_owned())
    }
}

impl From<String> for HorizontalAccuracy {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

/// Optional visual style for an inline keyboard button.
///
/// PHP: `?string $style` (`'danger'`, `'success'`, `'primary'`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum InlineButtonStyle {
    /// Red destructive style (`"danger"`).
    Danger,
    /// Green confirmation style (`"success"`).
    Success,
    /// Blue primary style (`"primary"`).
    Primary,
    /// Any other Bot API button style string.
    Custom(String),
}

impl InlineButtonStyle {
    /// Returns the wire string for this style.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Danger => "danger",
            Self::Success => "success",
            Self::Primary => "primary",
            Self::Custom(s) => s.as_str(),
        }
    }
}

impl From<&str> for InlineButtonStyle {
    fn from(s: &str) -> Self {
        match s {
            "danger" => Self::Danger,
            "success" => Self::Success,
            "primary" => Self::Primary,
            other => Self::Custom(other.to_owned()),
        }
    }
}

impl From<String> for InlineButtonStyle {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

/// An inline keyboard button.
///
/// PHP: `HasSharedLogic::button()`, `buttonWithCallback()`, `buttonWithWebApp()`, `disabledButton()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineButton {
    /// Label text displayed on the button.
    pub text: String,
    /// Button action payload.
    pub kind: InlineButtonKind,
    /// Optional style (`"danger"`, `"success"`, `"primary"`).
    pub style: Option<InlineButtonStyle>,
    /// Optional custom emoji identifier shown as the button icon.
    pub icon_custom_emoji_id: Option<String>,
}

/// The action triggered by an [`InlineButton`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum InlineButtonKind {
    /// Opens an HTTP or `tg://` URL.
    Url(String),
    /// Sends callback query data to the bot.
    CallbackData(String),
    /// Opens a Telegram Web App at the given URL.
    WebApp {
        /// Web App URL.
        url: String,
    },
    /// A disabled button that performs no action (`"disabled": {}`).
    Disabled,
}

impl InlineButton {
    /// Creates a URL inline button.
    #[must_use]
    pub fn url(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: InlineButtonKind::Url(url.into()),
            style: None,
            icon_custom_emoji_id: None,
        }
    }

    /// Creates a callback-data inline button.
    #[must_use]
    pub fn callback(text: impl Into<String>, callback_data: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: InlineButtonKind::CallbackData(callback_data.into()),
            style: None,
            icon_custom_emoji_id: None,
        }
    }

    /// Creates a Web App inline button.
    #[must_use]
    pub fn web_app(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: InlineButtonKind::WebApp { url: url.into() },
            style: None,
            icon_custom_emoji_id: None,
        }
    }

    /// Creates a disabled inline button.
    #[must_use]
    pub fn disabled(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: InlineButtonKind::Disabled,
            style: None,
            icon_custom_emoji_id: None,
        }
    }

    /// Sets the button style (`"danger"`, `"success"`, `"primary"`).
    #[must_use]
    pub fn style(mut self, style: impl Into<InlineButtonStyle>) -> Self {
        self.style = Some(style.into());
        self
    }

    /// Sets the custom emoji icon identifier for this button.
    #[must_use]
    pub fn icon_custom_emoji_id(mut self, id: impl Into<String>) -> Self {
        self.icon_custom_emoji_id = Some(id.into());
        self
    }

    /// Serializes this button to its Bot API JSON object.
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("text".to_owned(), Value::from(self.text.clone()));
        match &self.kind {
            InlineButtonKind::Url(url) => {
                map.insert("url".to_owned(), Value::from(url.clone()));
            }
            InlineButtonKind::CallbackData(data) => {
                map.insert("callback_data".to_owned(), Value::from(data.clone()));
            }
            InlineButtonKind::WebApp { url } => {
                let mut wa = Map::new();
                wa.insert("url".to_owned(), Value::from(url.clone()));
                map.insert("web_app".to_owned(), Value::Object(wa));
            }
            InlineButtonKind::Disabled => {
                map.insert("disabled".to_owned(), Value::Object(Map::new()));
            }
        }
        if let Some(style) = &self.style {
            map.insert("style".to_owned(), Value::from(style.as_str()));
        }
        if let Some(emoji_id) = &self.icon_custom_emoji_id {
            map.insert("icon_custom_emoji_id".to_owned(), Value::from(emoji_id.clone()));
        }
        Value::Object(map)
    }
}

/// A reply keyboard button.
///
/// PHP: `HasSharedLogic::keyboard()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyboardButton {
    /// Text displayed on the keyboard button.
    pub text: String,
    /// Whether pressing the button requests the user's phone contact.
    pub request_contact: bool,
    /// Whether pressing the button requests the user's location.
    pub request_location: bool,
}

impl KeyboardButton {
    /// Creates a plain reply keyboard button.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            request_contact: false,
            request_location: false,
        }
    }

    /// Sets `request_contact`.
    #[must_use]
    pub const fn request_contact(mut self, request: bool) -> Self {
        self.request_contact = request;
        self
    }

    /// Sets `request_location`.
    #[must_use]
    pub const fn request_location(mut self, request: bool) -> Self {
        self.request_location = request;
        self
    }

    /// Serializes this button to its Bot API JSON object.
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("text".to_owned(), Value::from(self.text.clone()));
        map.insert("request_contact".to_owned(), Value::from(self.request_contact));
        map.insert("request_location".to_owned(), Value::from(self.request_location));
        Value::Object(map)
    }
}

/// A single part in a `multipart/form-data` request body.
///
/// PHP: `array{name: string, contents: mixed, filename?: string}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipartPart {
    /// Multipart form field name.
    pub name: String,
    /// Field content: text or raw binary bytes.
    pub value: MultipartValue,
    /// Optional filename header parameter.
    pub filename: Option<String>,
}

/// Content of a [`MultipartPart`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum MultipartValue {
    /// UTF-8 text value (for form fields).
    Text(String),
    /// Raw bytes (for uploaded files).
    Bytes(Vec<u8>),
}

impl MultipartPart {
    /// Creates a text multipart field.
    #[must_use]
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: MultipartValue::Text(value.into()),
            filename: None,
        }
    }

    /// Creates a binary multipart field with an optional filename.
    #[must_use]
    pub fn bytes(name: impl Into<String>, bytes: Vec<u8>, filename: Option<String>) -> Self {
        Self {
            name: name.into(),
            value: MultipartValue::Bytes(bytes),
            filename,
        }
    }

    /// Returns the raw bytes of this part.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match &self.value {
            MultipartValue::Text(s) => s.as_bytes(),
            MultipartValue::Bytes(b) => b.as_slice(),
        }
    }
}

/// Converts a JSON [`Payload`] into text [`MultipartPart`] entries, preserving key order.
///
/// Matches Guzzle's `MultipartStream`: `null` emits an empty string part and nested arrays/objects
/// are flattened using bracketed form names (`custom[flag]`, `items[0]`).
#[must_use]
pub fn payload_to_multipart(payload: &Payload) -> Vec<MultipartPart> {
    let mut parts = Vec::with_capacity(payload.len());
    for (name, value) in payload {
        append_multipart_value(&mut parts, name, value);
    }
    parts
}

fn append_multipart_value(parts: &mut Vec<MultipartPart>, name: &str, value: &Value) {
    match value {
        Value::Null => parts.push(MultipartPart::text(name.to_owned(), String::new())),
        Value::Bool(b) => parts.push(MultipartPart::text(
            name.to_owned(),
            if *b { "1".to_owned() } else { String::new() },
        )),
        Value::Number(n) => parts.push(MultipartPart::text(name.to_owned(), n.to_string())),
        Value::String(s) => parts.push(MultipartPart::text(name.to_owned(), s.clone())),
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                append_multipart_value(parts, &format!("{name}[{idx}]"), item);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                append_multipart_value(parts, &format!("{name}[{k}]"), v);
            }
        }
    }
}
