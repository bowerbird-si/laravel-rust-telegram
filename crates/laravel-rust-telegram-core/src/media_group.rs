//! Media group (album) builder sent via `sendMediaGroup`.
//!
//! PHP: `NotificationChannels\Telegram\TelegramMediaGroup`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::file::{FileInput, ResolvedAttachment, resolve_file_input};
use crate::shared::{SharedFields, impl_shared_methods};
use crate::types::{FileType, MultipartPart, ParseMode, Payload, payload_to_multipart};

/// Keys accepted by Telegram's `sendMediaGroup` endpoint, matching PHP's `allowedPayload()`.
const ALLOWED_KEYS: [&str; 10] = [
    "business_connection_id",
    "chat_id",
    "message_thread_id",
    "direct_messages_topic_id",
    "disable_notification",
    "protect_content",
    "allow_paid_broadcast",
    "message_effect_id",
    "suggested_post_parameters",
    "reply_parameters",
];

/// Builds a media group (album) sent via `sendMediaGroup`.
///
/// Defaults `parse_mode` to [`ParseMode::Markdown`] for item captions, matching PHP.
/// PHP: `NotificationChannels\Telegram\TelegramMediaGroup`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramMediaGroup {
    shared: SharedFields,
    media: Vec<Value>,
    attachments: Vec<MultipartPart>,
}

impl Default for TelegramMediaGroup {
    fn default() -> Self {
        Self::create()
    }
}

impl TelegramMediaGroup {
    /// Creates an empty media group with `parse_mode = "Markdown"`.
    ///
    /// PHP: `TelegramMediaGroup::create()`.
    #[must_use]
    pub fn create() -> Self {
        let mut shared = SharedFields::default();
        shared.set_parse_mode(ParseMode::Markdown);
        Self {
            shared,
            media: Vec::new(),
            attachments: Vec::new(),
        }
    }

    /// Adds a photo to the media group. PHP: `TelegramMediaGroup::photo()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn photo(
        self,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        self.add_media(FileType::Photo, media, caption, filename)
    }

    /// Adds a video to the media group. PHP: `TelegramMediaGroup::video()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn video(
        self,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        self.add_media(FileType::Video, media, caption, filename)
    }

    /// Adds an audio file to the media group. PHP: `TelegramMediaGroup::audio()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn audio(
        self,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        self.add_media(FileType::Audio, media, caption, filename)
    }

    /// Adds a document to the media group. PHP: `TelegramMediaGroup::document()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn document(
        self,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        self.add_media(FileType::Document, media, caption, filename)
    }

    /// Adds a live photo to the media group. PHP: `TelegramMediaGroup::livePhoto()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn live_photo(
        self,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        self.add_media(FileType::LivePhoto, media, caption, filename)
    }

    /// Adds a media item of an allowed group [`FileType`].
    ///
    /// Only `Photo`, `Video`, `Audio`, `Document`, and `LivePhoto` are permitted by Telegram.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFileIdentifier`] for unsupported types or invalid inputs, or
    /// [`Error::FileAccessFailed`] if a local file cannot be read.
    pub fn add_media(
        mut self,
        file_type: FileType,
        media: impl Into<FileInput>,
        caption: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        if !matches!(
            file_type,
            FileType::Photo | FileType::Video | FileType::Audio | FileType::Document | FileType::LivePhoto
        ) {
            return Err(Error::InvalidFileIdentifier(file_type.as_str().to_owned()));
        }

        let mut input = media.into();
        if let Some(fname) = filename {
            input = match input {
                FileInput::Auto { value, .. } => FileInput::Auto {
                    value,
                    filename: Some(fname.to_owned()),
                },
                FileInput::Path { path, .. } => FileInput::Path {
                    path,
                    filename: Some(fname.to_owned()),
                },
                FileInput::Bytes { bytes, .. } => FileInput::Bytes {
                    bytes,
                    filename: Some(fname.to_owned()),
                },
                other => other,
            };
        }

        let mut item = Map::new();
        item.insert("type".to_owned(), Value::from(file_type.as_str()));

        match resolve_file_input(input)? {
            ResolvedAttachment::Remote(remote) => {
                item.insert("media".to_owned(), Value::from(remote));
            }
            ResolvedAttachment::Upload { bytes, filename } => {
                let attachment_name = format!("file{}", self.attachments.len());
                item.insert(
                    "media".to_owned(),
                    Value::from(format!("attach://{attachment_name}")),
                );
                self.attachments
                    .push(MultipartPart::bytes(attachment_name, bytes, filename));
            }
        }

        if let Some(cap) = caption {
            item.insert("caption".to_owned(), Value::from(cap));
            if let Some(parse_mode) = self
                .shared
                .get_payload_value("parse_mode")
                .and_then(Value::as_str)
            {
                item.insert("parse_mode".to_owned(), Value::from(parse_mode));
            }
        }

        self.media.push(Value::Object(item));
        Ok(self)
    }

    /// Returns `true` if any media item requires a multipart binary upload.
    ///
    /// PHP: `TelegramMediaGroup::hasAttachments()`.
    #[must_use]
    pub fn has_attachments(&self) -> bool {
        !self.attachments.is_empty()
    }

    /// Returns the form payload filtered strictly to `sendMediaGroup`'s allowed keys plus `media`.
    ///
    /// PHP: `TelegramMediaGroup::toArray()` (non-multipart branch) and `allowedPayload()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        let mut payload = Payload::new();
        for (k, v) in &self.shared.payload {
            if ALLOWED_KEYS.contains(&k.as_str()) {
                payload.insert(k.clone(), v.clone());
            }
        }
        let encoded_media = serde_json::to_string(&self.media).unwrap_or_else(|_| "[]".to_owned());
        payload.insert("media".to_owned(), Value::String(encoded_media));
        payload
    }

    /// Builds the ordered multipart parts list (`[...payload, ...attachments]`).
    ///
    /// PHP: `TelegramMediaGroup::toArray()` (multipart branch).
    #[must_use]
    pub fn to_multipart(&self) -> Vec<MultipartPart> {
        let mut parts = payload_to_multipart(&self.to_payload());
        parts.extend(self.attachments.iter().cloned());
        parts
    }
}

impl_shared_methods!(TelegramMediaGroup, shared);
