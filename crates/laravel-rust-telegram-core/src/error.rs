//! Typed errors for Telegram Bot API builders, validation, and HTTP requests.
//!
//! PHP: `NotificationChannels\Telegram\Exceptions\CouldNotSendNotification`.

use crate::types::FileType;

/// An error produced while building, validating, or sending a Telegram notification.
///
/// Bot tokens are redacted from every error variant and formatted output.
/// PHP: `NotificationChannels\Telegram\Exceptions\CouldNotSendNotification`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// No bot token was configured on the client or message.
    ///
    /// PHP: `CouldNotSendNotification::telegramBotTokenNotProvided()`.
    #[error("You must provide your telegram bot token to make any API requests.")]
    MissingToken,

    /// The supplied bot token is malformed or contains disallowed URL characters.
    #[error("Invalid Telegram bot token: {0}.")]
    InvalidToken(&'static str),

    /// The configured API base URI is invalid or uses an unsafe scheme/component.
    #[error("Invalid Telegram API base URI: {0}.")]
    InvalidEndpoint(&'static str),

    /// A Telegram Bot API method name is empty or contains invalid characters.
    #[error("Invalid Telegram Bot API method name: {0}.")]
    InvalidMethod(&'static str),

    /// Telegram responded with an HTTP error status (4xx or 5xx).
    ///
    /// PHP: `CouldNotSendNotification::telegramRespondedWithAnError()`.
    #[error("Telegram responded with an error `{status} - {description}`")]
    Api {
        /// HTTP status code returned by Telegram.
        status: u16,
        /// Redacted error description from Telegram, or `"no description given"`.
        description: String,
        /// Optional `parameters.retry_after` value (in seconds) returned on HTTP 429.
        retry_after: Option<u64>,
    },

    /// Transport or network communication with Telegram failed.
    ///
    /// PHP: `CouldNotSendNotification::couldNotCommunicateWithTelegram()`.
    #[error("The communication with Telegram failed. `{0}`")]
    Communication(String),

    /// The HTTP response body exceeded [`crate::MAX_RESPONSE_BYTES`].
    #[error("Telegram response exceeded the {limit}-byte limit.")]
    ResponseTooLarge {
        /// The maximum permitted response size in bytes.
        limit: usize,
    },

    /// Telegram returned a response body that could not be decoded as a JSON object.
    #[error("Telegram returned invalid JSON: {0}")]
    InvalidResponse(String),

    /// A local file could not be opened or read for upload.
    ///
    /// PHP: `CouldNotSendNotification::fileAccessFailed()`.
    #[error("Failed to open file: {0}")]
    FileAccessFailed(String),

    /// A file identifier, URL, or upload input is invalid.
    ///
    /// PHP: `CouldNotSendNotification::invalidFileIdentifier()`.
    #[error("Invalid file identifier: {0}")]
    InvalidFileIdentifier(String),

    /// An unknown file type string was passed.
    ///
    /// PHP: `CouldNotSendNotification::invalidFileType()`.
    #[error("Invalid file type: {given}. Supported types: {supported}.")]
    InvalidFileType {
        /// The unsupported type string supplied by the caller.
        given: String,
        /// Comma-separated list of supported Bot API file types.
        supported: String,
    },

    /// A rich message media identifier failed the `^[A-Za-z0-9_-]{1,64}$` check.
    ///
    /// PHP: `CouldNotSendNotification::invalidRichMessageMediaId()`.
    #[error(
        "Invalid rich message media identifier: {0}. It must be 1-64 characters long and contain only letters, digits, underscores and hyphens."
    )]
    InvalidRichMessageMediaId(String),

    /// A rich message draft identifier was zero.
    ///
    /// PHP: `CouldNotSendNotification::invalidRichMessageDraftId()`.
    #[error("Invalid rich message draft identifier: {0}. It must be a non-zero integer.")]
    InvalidRichMessageDraftId(i64),

    /// A rich message draft was sent without calling `draft_id()`.
    ///
    /// PHP: `CouldNotSendNotification::richMessageDraftIdNotProvided()`.
    #[error("You must provide a draft identifier with `draftId()` to send a rich message draft.")]
    RichMessageDraftIdNotProvided,

    /// Payload or structured field serialization failed.
    #[error("Failed to serialize Telegram payload: {0}")]
    Serialization(String),
}

impl Error {
    /// Builds [`Error::InvalidFileType`] with the full supported types list.
    #[must_use]
    pub fn invalid_file_type(given: impl Into<String>) -> Self {
        let supported = FileType::ALL
            .iter()
            .map(|t| t.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Self::InvalidFileType {
            given: given.into(),
            supported,
        }
    }

    /// Returns the HTTP status code if this is an [`Error::Api`] error.
    #[must_use]
    pub const fn status_code(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// Returns `true` if Telegram refused the request with a permanent 4xx client error
    /// (excluding 408 Request Timeout, 409 Conflict, and 429 Too Many Requests).
    #[must_use]
    pub const fn is_permanent_client_error(&self) -> bool {
        match self {
            Self::Api { status, .. } => {
                *status >= 400 && *status < 500 && !matches!(*status, 408 | 409 | 429)
            }
            _ => false,
        }
    }
}
