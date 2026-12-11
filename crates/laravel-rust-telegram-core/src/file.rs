//! File and media attachment builder (`sendDocument`, `sendPhoto`, `sendVideo`, etc.).
//!
//! PHP: `NotificationChannels\Telegram\TelegramFile` and `Traits\InteractsWithTelegramMedia`.

use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::Error;
use crate::shared::{SharedFields, impl_shared_methods};
use crate::types::{FileType, MultipartPart, ParseMode, Payload, payload_to_multipart};

/// Maximum bytes read from a local file path into memory (50 MiB, Telegram Bot API's upload limit).
pub const MAX_UPLOAD_BYTES: u64 = 50 * 1024 * 1024;

/// How a file or media item is supplied to [`TelegramFile`] or [`crate::TelegramMediaGroup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum FileInput {
    /// Auto-classified string (readable local file path, remote URL, Telegram `file_id`,
    /// or raw content when paired with a `filename`), matching PHP's `file($file, $type, $filename)`.
    Auto {
        /// File path, URL, Telegram `file_id`, or raw string contents.
        value: String,
        /// Optional custom filename (forces multipart upload when `Some`, as in PHP).
        filename: Option<String>,
    },
    /// Explicit Telegram `file_id` (validated against `^[a-zA-Z0-9_-]+$`).
    FileId(String),
    /// Explicit remote URL (validated as a strict URL).
    Url(String),
    /// Explicit local filesystem path to read and upload via multipart.
    Path {
        /// Path on disk.
        path: String,
        /// Optional custom filename sent in `Content-Disposition`.
        filename: Option<String>,
    },
    /// Explicit in-memory binary payload uploaded via multipart.
    Bytes {
        /// Raw bytes to upload.
        bytes: Vec<u8>,
        /// Optional filename sent in `Content-Disposition`.
        filename: Option<String>,
    },
}

impl From<&str> for FileInput {
    fn from(s: &str) -> Self {
        Self::Auto {
            value: s.to_owned(),
            filename: None,
        }
    }
}

impl From<String> for FileInput {
    fn from(s: String) -> Self {
        Self::Auto {
            value: s,
            filename: None,
        }
    }
}

/// Validates a Telegram `file_id` (`^[a-zA-Z0-9_-]+$`).
#[must_use]
pub fn is_valid_file_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Validates a remote URL string strictly, rejecting Unicode/ASCII whitespace, control characters,
/// empty authorities (`https:///...`), and scheme-relative forms without `://`
/// (matching PHP's `filter_var($url, FILTER_VALIDATE_URL)`).
#[must_use]
pub fn is_valid_url(value: &str) -> bool {
    if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if scheme.is_empty() || rest.is_empty() || rest.starts_with('/') {
        return false;
    }
    let Ok(parsed) = Url::parse(value) else {
        return false;
    };
    !parsed.scheme().is_empty() && parsed.has_host()
}

/// Returns `true` if `path` refers to an existing regular file that can be opened for reading.
#[must_use]
pub(crate) fn is_readable_file(path: &str) -> bool {
    let p = Path::new(path);
    fs::File::open(p)
        .and_then(|f| f.metadata())
        .is_ok_and(|m| m.is_file())
}

/// Returns `true` if `value` should be treated as a remote URL or Telegram `file_id`.
#[must_use]
pub(crate) fn is_remote_identifier(value: &str, filename: Option<&str>) -> bool {
    if filename.is_some() || is_readable_file(value) {
        return false;
    }
    is_valid_url(value) || is_valid_file_id(value)
}

/// Opens a local file once, verifies the open handle is a regular file, and reads at most
/// [`MAX_UPLOAD_BYTES`] bytes (failing closed if more bytes are present).
pub(crate) fn read_upload_file(path: &str) -> Result<Vec<u8>, Error> {
    let file = fs::File::open(Path::new(path)).map_err(|_| Error::FileAccessFailed(path.to_owned()))?;
    let meta = file
        .metadata()
        .map_err(|_| Error::FileAccessFailed(path.to_owned()))?;
    if !meta.is_file() {
        return Err(Error::InvalidFileIdentifier(path.to_owned()));
    }
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err(Error::FileAccessFailed(format!(
            "{path} exceeds the {MAX_UPLOAD_BYTES}-byte upload limit"
        )));
    }

    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0).min(64 * 1024));
    let mut bounded = file.take(MAX_UPLOAD_BYTES.saturating_add(1));
    bounded
        .read_to_end(&mut bytes)
        .map_err(|_| Error::FileAccessFailed(path.to_owned()))?;
    if (bytes.len() as u64) > MAX_UPLOAD_BYTES {
        return Err(Error::FileAccessFailed(format!(
            "{path} exceeds the {MAX_UPLOAD_BYTES}-byte upload limit"
        )));
    }
    Ok(bytes)
}

/// Resolved representation of a file/media attachment: either remote string or multipart bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ResolvedAttachment {
    Remote(String),
    Upload {
        bytes: Vec<u8>,
        filename: Option<String>,
    },
}

/// Resolves a [`FileInput`] into either a remote identifier or upload bytes.
pub(crate) fn resolve_file_input(input: FileInput) -> Result<ResolvedAttachment, Error> {
    match input {
        FileInput::FileId(id) => {
            if !is_valid_file_id(&id) {
                return Err(Error::InvalidFileIdentifier(id));
            }
            Ok(ResolvedAttachment::Remote(id))
        }
        FileInput::Url(url) => {
            if !is_valid_url(&url) {
                return Err(Error::InvalidFileIdentifier(url));
            }
            Ok(ResolvedAttachment::Remote(url))
        }
        FileInput::Path { path, filename } => {
            let bytes = read_upload_file(&path)?;
            let derived_name = filename.or_else(|| {
                Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned)
            });
            Ok(ResolvedAttachment::Upload {
                bytes,
                filename: derived_name,
            })
        }
        FileInput::Bytes { bytes, filename } => Ok(ResolvedAttachment::Upload { bytes, filename }),
        FileInput::Auto { value, filename } => {
            if is_remote_identifier(&value, filename.as_deref()) {
                return Ok(ResolvedAttachment::Remote(value));
            }
            if is_readable_file(&value) {
                let bytes = read_upload_file(&value)?;
                let derived_name = filename.or_else(|| {
                    Path::new(&value)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_owned)
                });
                return Ok(ResolvedAttachment::Upload {
                    bytes,
                    filename: derived_name,
                });
            }
            if let Some(fname) = filename {
                return Ok(ResolvedAttachment::Upload {
                    bytes: value.into_bytes(),
                    filename: Some(fname),
                });
            }
            Err(Error::InvalidFileIdentifier(value))
        }
    }
}

/// Builds a file or media notification sent via `sendDocument`, `sendPhoto`, `sendVideo`, etc.
///
/// Defaults `file_type` to [`FileType::Document`], `caption` to `""`, and `parse_mode` to
/// [`ParseMode::Markdown`], matching PHP's `TelegramFile`.
/// PHP: `NotificationChannels\Telegram\TelegramFile`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramFile {
    shared: SharedFields,
    file_type: FileType,
    upload: Option<MultipartPart>,
}

impl Default for TelegramFile {
    fn default() -> Self {
        Self::create("")
    }
}

impl TelegramFile {
    /// Creates a new file message with optional caption and default `FileType::Document`.
    ///
    /// PHP: `TelegramFile::create(string $content = '')`.
    #[must_use]
    pub fn create(content: impl Into<String>) -> Self {
        let mut shared = SharedFields::default();
        shared
            .payload
            .insert("caption".to_owned(), Value::from(content.into()));
        shared.set_parse_mode(ParseMode::Markdown);
        Self {
            shared,
            file_type: FileType::Document,
            upload: None,
        }
    }

    /// Creates an empty file message.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the file caption.
    ///
    /// PHP: `TelegramFile::content(string $content)`.
    #[must_use]
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("caption".to_owned(), Value::from(content.into()));
        self
    }

    /// Returns the active [`FileType`].
    #[must_use]
    pub const fn file_type(&self) -> FileType {
        self.file_type
    }

    /// Returns `true` if a binary multipart file upload is attached.
    ///
    /// PHP: `TelegramFile::hasFile()`.
    #[must_use]
    pub const fn has_file(&self) -> bool {
        self.upload.is_some()
    }

    /// Attaches a file of the given [`FileType`].
    ///
    /// PHP: `TelegramFile::file($file, FileType|string $type, ?string $filename = null)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFileIdentifier`] or [`Error::FileAccessFailed`] if the input is invalid.
    pub fn file(
        mut self,
        input: impl Into<FileInput>,
        file_type: FileType,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        let mut file_input = input.into();
        if let Some(fname) = filename {
            file_input = match file_input {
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

        self.file_type = file_type;
        match resolve_file_input(file_input)? {
            ResolvedAttachment::Remote(remote) => {
                self.upload = None;
                self.shared
                    .payload
                    .insert(file_type.as_str().to_owned(), Value::from(remote));
            }
            ResolvedAttachment::Upload { bytes, filename } => {
                self.shared.payload.shift_remove(file_type.as_str());
                self.upload = Some(MultipartPart::bytes(
                    file_type.as_str().to_owned(),
                    bytes,
                    filename,
                ));
            }
        }
        Ok(self)
    }

    /// Attaches a file resolving `file_type` from a string (e.g. `"photo"`, `"video_note"`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFileType`] if `file_type` is unknown, or file validation errors.
    pub fn file_with_type_str(
        self,
        input: impl Into<FileInput>,
        file_type: &str,
        filename: Option<&str>,
    ) -> Result<Self, Error> {
        let parsed = FileType::from_str(file_type)?;
        self.file(input, parsed, filename)
    }

    /// Attaches an existing Telegram file by its explicit `file_id`.
    ///
    /// PHP: `TelegramFile::fileId(string $fileId, FileType $type = FileType::Document)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFileIdentifier`] if `file_id` does not match `^[a-zA-Z0-9_-]+$`.
    pub fn file_id(self, file_id: impl Into<String>, file_type: FileType) -> Result<Self, Error> {
        self.file(FileInput::FileId(file_id.into()), file_type, None)
    }

    /// Attaches a remote file by its explicit URL.
    ///
    /// PHP: `TelegramFile::url(string $url, FileType $type = FileType::Document)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidFileIdentifier`] if `url` is not a valid URL.
    pub fn url(self, url: impl Into<String>, file_type: FileType) -> Result<Self, Error> {
        self.file(FileInput::Url(url.into()), file_type, None)
    }

    /// Attaches raw bytes with an explicit filename and [`FileType`].
    ///
    /// # Errors
    ///
    /// Never fails for `FileInput::Bytes`, returned as `Result` for chaining symmetry.
    pub fn bytes(
        self,
        bytes: Vec<u8>,
        file_type: FileType,
        filename: impl Into<String>,
    ) -> Result<Self, Error> {
        self.file(
            FileInput::Bytes {
                bytes,
                filename: Some(filename.into()),
            },
            file_type,
            None,
        )
    }

    /// Attaches a photo. PHP: `TelegramFile::photo()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn photo(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Photo, None)
    }

    /// Attaches an audio file. PHP: `TelegramFile::audio()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn audio(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Audio, None)
    }

    /// Attaches a document with an optional custom filename. PHP: `TelegramFile::document()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn document(self, file: impl Into<FileInput>, filename: Option<&str>) -> Result<Self, Error> {
        self.file(file, FileType::Document, filename)
    }

    /// Attaches a video file. PHP: `TelegramFile::video()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn video(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Video, None)
    }

    /// Attaches an animation / GIF. PHP: `TelegramFile::animation()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn animation(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Animation, None)
    }

    /// Attaches a voice message. PHP: `TelegramFile::voice()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn voice(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Voice, None)
    }

    /// Attaches a round video note (captions are stripped on send). PHP: `TelegramFile::videoNote()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn video_note(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::VideoNote, None)
    }

    /// Attaches a sticker (captions are stripped on send). PHP: `TelegramFile::sticker()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn sticker(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::Sticker, None)
    }

    /// Attaches a live photo. PHP: `TelegramFile::livePhoto()`.
    ///
    /// # Errors
    ///
    /// Returns file validation or I/O errors.
    pub fn live_photo(self, file: impl Into<FileInput>) -> Result<Self, Error> {
        self.file(file, FileType::LivePhoto, None)
    }

    /// Sets `caption_entities` as a JSON-encoded array.
    ///
    /// PHP: `TelegramFile::captionEntities()`.
    #[must_use]
    pub fn caption_entities(mut self, entities: Vec<Value>) -> Self {
        let _ = self
            .shared
            .set_json_payload("caption_entities", &Value::Array(entities));
        self
    }

    /// Sets `show_caption_above_media`.
    ///
    /// PHP: `TelegramFile::showCaptionAboveMedia()`.
    #[must_use]
    pub fn show_caption_above_media(mut self, show: bool) -> Self {
        self.shared
            .payload
            .insert("show_caption_above_media".to_owned(), Value::from(show));
        self
    }

    /// Returns the form payload map, stripping `caption` for [`FileType::VideoNote`] and [`FileType::Sticker`].
    ///
    /// PHP: `TelegramFile::toArray()` (non-multipart branch).
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        let mut payload = self.shared.to_payload();
        if !self.file_type.supports_caption() {
            payload.shift_remove("caption");
        }
        payload
    }

    /// Builds the ordered multipart parts list (payload fields first, then the uploaded file),
    /// stripping `caption` for unsupported file types.
    ///
    /// PHP: `TelegramFile::toMultipart()`.
    #[must_use]
    pub fn to_multipart(&self) -> Vec<MultipartPart> {
        let payload = self.to_payload();
        let mut parts = payload_to_multipart(&payload);
        if let Some(upload) = &self.upload {
            parts.push(upload.clone());
        }
        parts
    }
}

impl_shared_methods!(TelegramFile, shared);
