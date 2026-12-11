//! Rich message and streaming rich message draft builders.
//!
//! PHP: `NotificationChannels\Telegram\TelegramRichMessage` and `TelegramRichMessageDraft`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::shared::{SharedFields, impl_shared_methods};
use crate::types::Payload;

/// Rich text argument accepted by rich message block builders: plain string or structured JSON.
///
/// PHP: `string|array<mixed>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum RichText {
    /// Plain text string.
    Plain(String),
    /// Structured rich text JSON value.
    Structured(Value),
}

impl RichText {
    /// Converts this value into a [`Value`].
    #[must_use]
    pub fn into_value(self) -> Value {
        match self {
            Self::Plain(s) => Value::from(s),
            Self::Structured(v) => v,
        }
    }
}

impl From<&str> for RichText {
    fn from(s: &str) -> Self {
        Self::Plain(s.to_owned())
    }
}

impl From<String> for RichText {
    fn from(s: String) -> Self {
        Self::Plain(s)
    }
}

impl From<Value> for RichText {
    fn from(v: Value) -> Self {
        match v {
            Value::String(s) => Self::Plain(s),
            other => Self::Structured(other),
        }
    }
}

/// Content argument for [`TelegramRichMessage::blockquote`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum BlockquoteContent {
    /// A plain string wrapped into a single paragraph block.
    Text(String),
    /// Explicit list of nested block JSON objects.
    Blocks(Vec<Value>),
}

impl From<&str> for BlockquoteContent {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for BlockquoteContent {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<Vec<Value>> for BlockquoteContent {
    fn from(blocks: Vec<Value>) -> Self {
        Self::Blocks(blocks)
    }
}

/// Item argument for [`TelegramRichMessage::list_block`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RichListItem {
    /// Plain string wrapped into `{"blocks": [{"type": "paragraph", "text": "..."}]}`.
    Text(String),
    /// Structured `InputRichBlockListItem` JSON object.
    Raw(Value),
}

impl RichListItem {
    fn into_value(self) -> Value {
        match self {
            Self::Text(text) => {
                let mut para = Map::new();
                para.insert("type".to_owned(), Value::from("paragraph"));
                para.insert("text".to_owned(), Value::from(text));
                let mut item = Map::new();
                item.insert("blocks".to_owned(), Value::Array(vec![Value::Object(para)]));
                Value::Object(item)
            }
            Self::Raw(v) => v,
        }
    }
}

impl From<&str> for RichListItem {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for RichListItem {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<Value> for RichListItem {
    fn from(v: Value) -> Self {
        match v {
            Value::String(s) => Self::Text(s),
            other => Self::Raw(other),
        }
    }
}

fn is_valid_rich_media_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Builds an `InputRichMessage` sent via `sendRichMessage`.
///
/// PHP: `NotificationChannels\Telegram\TelegramRichMessage`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramRichMessage {
    pub(crate) shared: SharedFields,
    pub(crate) rich_message: Map<String, Value>,
}

impl TelegramRichMessage {
    /// Creates a new rich message; sets `markdown` only when non-empty.
    ///
    /// PHP: `TelegramRichMessage::create(string $markdown = '')`.
    #[must_use]
    pub fn create(markdown: impl Into<String>) -> Self {
        let md = markdown.into();
        let builder = Self::default();
        if md.is_empty() {
            builder
        } else {
            builder.markdown(md)
        }
    }

    /// Sets `markdown` content. PHP: `TelegramRichMessage::markdown()`.
    #[must_use]
    pub fn markdown(mut self, markdown: impl Into<String>) -> Self {
        self.rich_message
            .insert("markdown".to_owned(), Value::from(markdown.into()));
        self
    }

    /// Sets `html` content. PHP: `TelegramRichMessage::html()`.
    #[must_use]
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.rich_message
            .insert("html".to_owned(), Value::from(html.into()));
        self
    }

    /// Sets `is_rtl`. PHP: `TelegramRichMessage::rtl()`.
    #[must_use]
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.rich_message.insert("is_rtl".to_owned(), Value::from(rtl));
        self
    }

    /// Sets `skip_entity_detection`. PHP: `TelegramRichMessage::skipEntityDetection()`.
    #[must_use]
    pub fn skip_entity_detection(mut self, skip: bool) -> Self {
        self.rich_message
            .insert("skip_entity_detection".to_owned(), Value::from(skip));
        self
    }

    /// Attaches a referenced media item with an ID matching `^[A-Za-z0-9_-]{1,64}$`.
    ///
    /// PHP: `TelegramRichMessage::media(string $id, array $media)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRichMessageMediaId`] when `id` is empty, longer than 64 bytes,
    /// or contains disallowed characters.
    pub fn media(mut self, id: impl Into<String>, media: Value) -> Result<Self, Error> {
        let id = id.into();
        if !is_valid_rich_media_id(&id) {
            return Err(Error::InvalidRichMessageMediaId(id));
        }

        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::from(id));
        entry.insert("media".to_owned(), media);

        let items = self
            .rich_message
            .entry("media".to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(arr) = items {
            arr.push(Value::Object(entry));
        }
        Ok(self)
    }

    /// Adds a paragraph block. PHP: `TelegramRichMessage::paragraph()`.
    #[must_use]
    pub fn paragraph(self, text: impl Into<RichText>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("paragraph"));
        b.insert("text".to_owned(), text.into().into_value());
        self.block(Value::Object(b))
    }

    /// Adds a heading block (default size in PHP is `1`). PHP: `TelegramRichMessage::heading()`.
    #[must_use]
    pub fn heading(self, text: impl Into<RichText>, size: i64) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("heading"));
        b.insert("text".to_owned(), text.into().into_value());
        b.insert("size".to_owned(), Value::from(size));
        self.block(Value::Object(b))
    }

    /// Adds a preformatted (`pre`) block. PHP: `TelegramRichMessage::preformatted()`.
    #[must_use]
    pub fn preformatted(self, text: impl Into<RichText>, language: Option<&str>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("pre"));
        b.insert("text".to_owned(), text.into().into_value());
        if let Some(lang) = language {
            b.insert("language".to_owned(), Value::from(lang));
        }
        self.block(Value::Object(b))
    }

    /// Adds a footer block. PHP: `TelegramRichMessage::footer()`.
    #[must_use]
    pub fn footer(self, text: impl Into<RichText>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("footer"));
        b.insert("text".to_owned(), text.into().into_value());
        self.block(Value::Object(b))
    }

    /// Adds a divider block. PHP: `TelegramRichMessage::divider()`.
    #[must_use]
    pub fn divider(self) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("divider"));
        self.block(Value::Object(b))
    }

    /// Adds a mathematical expression block. PHP: `TelegramRichMessage::math()`.
    #[must_use]
    pub fn math(self, expression: impl Into<String>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("mathematical_expression"));
        b.insert("expression".to_owned(), Value::from(expression.into()));
        self.block(Value::Object(b))
    }

    /// Adds an anchor block. PHP: `TelegramRichMessage::anchor()`.
    #[must_use]
    pub fn anchor(self, name: impl Into<String>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("anchor"));
        b.insert("name".to_owned(), Value::from(name.into()));
        self.block(Value::Object(b))
    }

    /// Adds a blockquote block. A string is wrapped into a single paragraph block.
    ///
    /// PHP: `TelegramRichMessage::blockquote()`.
    #[must_use]
    pub fn blockquote(self, content: impl Into<BlockquoteContent>, credit: Option<RichText>) -> Self {
        let blocks = match content.into() {
            BlockquoteContent::Text(s) => {
                let mut para = Map::new();
                para.insert("type".to_owned(), Value::from("paragraph"));
                para.insert("text".to_owned(), Value::from(s));
                vec![Value::Object(para)]
            }
            BlockquoteContent::Blocks(v) => v,
        };
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("blockquote"));
        b.insert("blocks".to_owned(), Value::Array(blocks));
        if let Some(c) = credit {
            b.insert("credit".to_owned(), c.into_value());
        }
        self.block(Value::Object(b))
    }

    /// Adds an expandable blockquote block. PHP: `TelegramRichMessage::expandableBlockquote()`.
    #[must_use]
    pub fn expandable_blockquote(self, text: impl Into<RichText>, credit: Option<RichText>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("expandable_blockquote"));
        b.insert("text".to_owned(), text.into().into_value());
        if let Some(c) = credit {
            b.insert("credit".to_owned(), c.into_value());
        }
        self.block(Value::Object(b))
    }

    /// Adds a pullquote block. PHP: `TelegramRichMessage::pullquote()`.
    #[must_use]
    pub fn pullquote(self, text: impl Into<RichText>, credit: Option<RichText>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("pullquote"));
        b.insert("text".to_owned(), text.into().into_value());
        if let Some(c) = credit {
            b.insert("credit".to_owned(), c.into_value());
        }
        self.block(Value::Object(b))
    }

    /// Adds a collapsible details block. PHP: `TelegramRichMessage::details()`.
    #[must_use]
    pub fn details(self, summary: impl Into<RichText>, blocks: Vec<Value>, is_open: bool) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("details"));
        b.insert("summary".to_owned(), summary.into().into_value());
        b.insert("blocks".to_owned(), Value::Array(blocks));
        b.insert("is_open".to_owned(), Value::from(is_open));
        self.block(Value::Object(b))
    }

    /// Adds a table block. PHP: `TelegramRichMessage::table()`.
    #[must_use]
    pub fn table(
        self,
        cells: Vec<Vec<Value>>,
        bordered: bool,
        striped: bool,
        caption: Option<RichText>,
        compact: bool,
    ) -> Self {
        let rows: Vec<Value> = cells.into_iter().map(Value::Array).collect();
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("table"));
        b.insert("cells".to_owned(), Value::Array(rows));
        b.insert("is_bordered".to_owned(), Value::from(bordered));
        b.insert("is_striped".to_owned(), Value::from(striped));
        b.insert("is_compact".to_owned(), Value::from(compact));
        if let Some(c) = caption {
            b.insert("caption".to_owned(), c.into_value());
        }
        self.block(Value::Object(b))
    }

    /// Adds a list block. Strings are wrapped into paragraph item blocks.
    ///
    /// PHP: `TelegramRichMessage::listBlock()`.
    #[must_use]
    pub fn list_block<I, T>(self, items: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<RichListItem>,
    {
        let encoded: Vec<Value> = items.into_iter().map(|item| item.into().into_value()).collect();
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("list"));
        b.insert("items".to_owned(), Value::Array(encoded));
        self.block(Value::Object(b))
    }

    /// Adds a row of rich message buttons. PHP: `TelegramRichMessage::buttons()`.
    #[must_use]
    pub fn buttons(self, buttons: Vec<Value>, align: Option<&str>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("buttons"));
        b.insert("buttons".to_owned(), Value::Array(buttons));
        if let Some(a) = align {
            b.insert("align".to_owned(), Value::from(a));
        }
        self.block(Value::Object(b))
    }

    /// Adds a thinking block. PHP: `TelegramRichMessage::thinking()`.
    #[must_use]
    pub fn thinking(self, text: impl Into<RichText>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("thinking"));
        b.insert("text".to_owned(), text.into().into_value());
        self.block(Value::Object(b))
    }

    /// Adds a map block. PHP: `TelegramRichMessage::map()`.
    #[must_use]
    pub fn map(self, latitude: f64, longitude: f64, zoom: i64, width: i64, height: i64) -> Self {
        let mut loc = Map::new();
        loc.insert("latitude".to_owned(), Value::from(latitude));
        loc.insert("longitude".to_owned(), Value::from(longitude));
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from("map"));
        b.insert("location".to_owned(), Value::Object(loc));
        b.insert("zoom".to_owned(), Value::from(zoom));
        b.insert("width".to_owned(), Value::from(width));
        b.insert("height".to_owned(), Value::from(height));
        self.block(Value::Object(b))
    }

    /// Adds a photo block. PHP: `TelegramRichMessage::photoBlock()`.
    #[must_use]
    pub fn photo_block(self, photo: Value, caption: Option<Value>) -> Self {
        self.media_block("photo", photo, caption)
    }

    /// Adds a video block. PHP: `TelegramRichMessage::videoBlock()`.
    #[must_use]
    pub fn video_block(self, video: Value, caption: Option<Value>) -> Self {
        self.media_block("video", video, caption)
    }

    /// Adds an audio block. PHP: `TelegramRichMessage::audioBlock()`.
    #[must_use]
    pub fn audio_block(self, audio: Value, caption: Option<Value>) -> Self {
        self.media_block("audio", audio, caption)
    }

    /// Adds a document block. PHP: `TelegramRichMessage::documentBlock()`.
    #[must_use]
    pub fn document_block(self, document: Value, caption: Option<Value>) -> Self {
        self.media_block("document", document, caption)
    }

    /// Adds an animation block. PHP: `TelegramRichMessage::animationBlock()`.
    #[must_use]
    pub fn animation_block(self, animation: Value, caption: Option<Value>) -> Self {
        self.media_block("animation", animation, caption)
    }

    /// Adds a voice note block. PHP: `TelegramRichMessage::voiceNoteBlock()`.
    #[must_use]
    pub fn voice_note_block(self, voice_note: Value, caption: Option<Value>) -> Self {
        self.media_block("voice_note", voice_note, caption)
    }

    /// Appends a raw `InputRichBlock` JSON object. PHP: `TelegramRichMessage::block()`.
    #[must_use]
    pub fn block(mut self, block: Value) -> Self {
        let blocks = self
            .rich_message
            .entry("blocks".to_owned())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(arr) = blocks {
            arr.push(block);
        }
        self
    }

    /// Returns the `InputRichMessage` map built so far. PHP: `TelegramRichMessage::getRichMessage()`.
    #[must_use]
    pub fn rich_message(&self) -> &Map<String, Value> {
        &self.rich_message
    }

    /// Returns the complete payload map, always including `rich_message` as a JSON object string (`"{}"` when empty).
    ///
    /// PHP: `TelegramRichMessage::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        let mut payload = self.shared.to_payload();
        let encoded = serde_json::to_string(&self.rich_message).unwrap_or_else(|_| "{}".to_owned());
        payload.insert("rich_message".to_owned(), Value::String(encoded));
        payload
    }

    fn media_block(self, kind: &str, media: Value, caption: Option<Value>) -> Self {
        let mut b = Map::new();
        b.insert("type".to_owned(), Value::from(kind));
        b.insert(kind.to_owned(), media);
        if let Some(cap) = caption {
            b.insert("caption".to_owned(), cap);
        }
        self.block(Value::Object(b))
    }
}

impl_shared_methods!(TelegramRichMessage, shared);

/// Builds a streaming rich message draft sent via `sendRichMessageDraft` and finalized via `sendRichMessage`.
///
/// PHP: `NotificationChannels\Telegram\TelegramRichMessageDraft`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramRichMessageDraft {
    inner: TelegramRichMessage,
}

impl TelegramRichMessageDraft {
    /// Creates a new rich message draft; sets `markdown` only when non-empty.
    ///
    /// PHP: `TelegramRichMessageDraft::create(string $markdown = '')`.
    #[must_use]
    pub fn create(markdown: impl Into<String>) -> Self {
        Self {
            inner: TelegramRichMessage::create(markdown),
        }
    }

    /// Sets the non-zero `draft_id`.
    ///
    /// PHP: `TelegramRichMessageDraft::draftId(int $draftId)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRichMessageDraftId`] if `draft_id == 0`.
    pub fn draft_id(mut self, draft_id: i64) -> Result<Self, Error> {
        if draft_id == 0 {
            return Err(Error::InvalidRichMessageDraftId(draft_id));
        }
        self.inner
            .shared
            .payload
            .insert("draft_id".to_owned(), Value::from(draft_id));
        Ok(self)
    }

    /// Returns the configured `draft_id`, if set.
    #[must_use]
    pub fn get_draft_id(&self) -> Option<i64> {
        self.inner
            .shared
            .get_payload_value("draft_id")
            .and_then(Value::as_i64)
    }

    /// Sets `can_stop`. PHP: `TelegramRichMessageDraft::canStop()`.
    #[must_use]
    pub fn can_stop(mut self, can_stop: bool) -> Self {
        self.inner
            .shared
            .payload
            .insert("can_stop".to_owned(), Value::from(can_stop));
        self
    }

    /// Sets `keep_on_stop`. PHP: `TelegramRichMessageDraft::keepOnStop()`.
    #[must_use]
    pub fn keep_on_stop(mut self, keep: bool) -> Self {
        self.inner
            .shared
            .payload
            .insert("keep_on_stop".to_owned(), Value::from(keep));
        self
    }

    /// Updates the inner [`TelegramRichMessage`] using a closure.
    #[must_use]
    pub fn map_rich_message(mut self, f: impl FnOnce(TelegramRichMessage) -> TelegramRichMessage) -> Self {
        self.inner = f(self.inner);
        self
    }

    /// Sets `markdown` content.
    #[must_use]
    pub fn markdown(mut self, markdown: impl Into<String>) -> Self {
        self.inner = self.inner.markdown(markdown);
        self
    }

    /// Sets `html` content.
    #[must_use]
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.inner = self.inner.html(html);
        self
    }

    /// Sets `is_rtl`.
    #[must_use]
    pub fn rtl(mut self, rtl: bool) -> Self {
        self.inner = self.inner.rtl(rtl);
        self
    }

    /// Sets `skip_entity_detection`.
    #[must_use]
    pub fn skip_entity_detection(mut self, skip: bool) -> Self {
        self.inner = self.inner.skip_entity_detection(skip);
        self
    }

    /// Attaches a referenced media item.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRichMessageMediaId`] if `id` is invalid.
    pub fn media(mut self, id: impl Into<String>, media: Value) -> Result<Self, Error> {
        self.inner = self.inner.media(id, media)?;
        Ok(self)
    }

    /// Appends a paragraph block.
    #[must_use]
    pub fn paragraph(mut self, text: impl Into<RichText>) -> Self {
        self.inner = self.inner.paragraph(text);
        self
    }

    /// Appends a heading block.
    #[must_use]
    pub fn heading(mut self, text: impl Into<RichText>, size: i64) -> Self {
        self.inner = self.inner.heading(text, size);
        self
    }

    /// Appends a raw block.
    #[must_use]
    pub fn block(mut self, block: Value) -> Self {
        self.inner = self.inner.block(block);
        self
    }

    /// Returns the `InputRichMessage` map built so far.
    #[must_use]
    pub fn rich_message(&self) -> &Map<String, Value> {
        self.inner.rich_message()
    }

    /// Returns the payload for `sendRichMessageDraft` (requires `draft_id` when sending).
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.inner.to_payload()
    }

    /// Validates that `draft_id` is present and non-zero, and returns the payload for `sendRichMessageDraft`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::RichMessageDraftIdNotProvided`] when `draft_id` is absent, or
    /// [`Error::InvalidRichMessageDraftId`] when `draft_id` is `0`.
    pub fn checked_draft_payload(&self) -> Result<Payload, Error> {
        match self.get_draft_id() {
            None => Err(Error::RichMessageDraftIdNotProvided),
            Some(0) => Err(Error::InvalidRichMessageDraftId(0)),
            Some(_) => Ok(self.to_payload()),
        }
    }

    /// Returns the payload for `finalize()` (`sendRichMessage`), stripping `draft_id`, `can_stop`,
    /// and `keep_on_stop` while leaving the draft untouched.
    ///
    /// PHP: `TelegramRichMessageDraft::finalize()`.
    #[must_use]
    pub fn finalize_payload(&self) -> Payload {
        let mut params = self.to_payload();
        params.shift_remove("draft_id");
        params.shift_remove("can_stop");
        params.shift_remove("keep_on_stop");
        params
    }

    /// Returns a reference to the underlying [`TelegramRichMessage`].
    #[must_use]
    pub const fn as_rich_message(&self) -> &TelegramRichMessage {
        &self.inner
    }
}

impl TelegramRichMessageDraft {
    /// Sets the recipient's Telegram chat ID or `@channelusername`.
    #[must_use]
    pub fn to(mut self, chat_id: impl Into<crate::types::ChatId>) -> Self {
        self.inner = self.inner.to(chat_id);
        self
    }

    /// Returns `true` if no `chat_id` is set.
    #[must_use]
    pub fn to_not_given(&self) -> bool {
        self.inner.to_not_given()
    }

    /// Returns the configured `chat_id`, if set.
    #[must_use]
    pub fn chat_id(&self) -> Option<crate::types::ChatId> {
        self.inner.chat_id()
    }

    /// Sets `message_thread_id`.
    #[must_use]
    pub fn message_thread_id(mut self, id: i64) -> Self {
        self.inner = self.inner.message_thread_id(id);
        self
    }

    /// Overrides the bot token for this draft.
    ///
    /// # Errors
    ///
    /// Returns token validation errors.
    pub fn token(mut self, token: impl Into<String>) -> Result<Self, Error> {
        self.inner = self.inner.token(token)?;
        Ok(self)
    }

    /// Returns `true` if a per-message bot token override is set.
    #[must_use]
    pub const fn has_token(&self) -> bool {
        self.inner.has_token()
    }

    /// Selects a named bot configured in `TelegramConfig` (safe for queued notifications).
    #[must_use]
    pub fn bot(mut self, name: impl Into<String>) -> Self {
        self.inner = self.inner.bot(name);
        self
    }

    /// Returns `true` if a raw token override was stripped during serialization.
    #[must_use]
    pub const fn token_was_omitted_on_serialize(&self) -> bool {
        self.inner.token_was_omitted_on_serialize()
    }

    /// Returns the named bot profile, if set.
    #[must_use]
    pub fn bot_name(&self) -> Option<&str> {
        self.inner.bot_name()
    }

    /// Returns the per-message token override, if any.
    #[must_use]
    pub const fn token_override(&self) -> Option<&crate::secret::BotToken> {
        self.inner.token_override()
    }

    /// Sets `send_when`.
    #[must_use]
    pub fn send_when(mut self, condition: bool) -> Self {
        self.inner = self.inner.send_when(condition);
        self
    }

    /// Returns `true` when sending is enabled.
    #[must_use]
    pub fn can_send(&self) -> bool {
        self.inner.can_send()
    }

    /// Returns the raw payload value for `key`.
    #[must_use]
    pub fn get_payload_value(&self, key: &str) -> Option<&Value> {
        self.inner.get_payload_value(key)
    }
}
