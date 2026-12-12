//! Telegram Bot API HTTP client, endpoint validation, 429 rate-limit retries, and response decoding.
//!
//! PHP: `NotificationChannels\Telegram\Telegram`.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use url::{Host, Url};

use crate::builders::TelegramUpdates;
use crate::envelope::{SendOutput, TelegramEnvelope};
use crate::error::Error;
use crate::rich_message::TelegramRichMessageDraft;
use crate::secret::{BotToken, sanitize_peer_description, sanitize_transport_message};
use crate::transport::{HttpRequest, HttpResponse, Sleeper, StdSleeper, Transport};
use crate::types::{FileType, MultipartPart, Payload};
use crate::wire::{encode_form_params, encode_multipart};
use crate::{API_BASE_URI, MAX_RATE_LIMIT_RETRIES, MAX_RESPONSE_BYTES, MAX_RETRY_AFTER};

/// Validated Telegram Bot API base URI.
///
/// Permits `https://` to any host, or `http://` strictly to numeric loopback IP literals
/// (`127.0.0.0/8` or `::1`) for local mock servers. Rejects userinfo, query strings, fragments,
/// whitespace, and `/bot` path segments. [`fmt::Debug`] prints only scheme, host, and optional
/// port—never a custom path.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    base_uri: String,
    safe_summary: String,
}

impl Default for Endpoint {
    fn default() -> Self {
        Self {
            base_uri: API_BASE_URI.to_owned(),
            safe_summary: "https://api.telegram.org".to_owned(),
        }
    }
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Endpoint").field(&self.safe_summary).finish()
    }
}

impl Endpoint {
    /// Returns the default Telegram Bot API endpoint (`https://api.telegram.org`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses and validates a custom base URI, storing the canonical parsed URL without trailing `/`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidEndpoint`] without echoing the URL if the URI is malformed,
    /// contains whitespace/control chars, userinfo, query/fragment, a `/bot` path segment,
    /// or uses a non-HTTPS scheme outside numeric loopback.
    pub fn parse(raw: &str) -> Result<Self, Error> {
        if raw.is_empty() || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(Error::InvalidEndpoint(
                "it must not be empty or contain whitespace or control characters",
            ));
        }
        let Some((scheme_part, rest)) = raw.split_once("://") else {
            return Err(Error::InvalidEndpoint("it must include a `://` scheme separator"));
        };
        if scheme_part.is_empty() || rest.is_empty() || rest.starts_with('/') {
            return Err(Error::InvalidEndpoint("it is not a valid URL"));
        }

        let trimmed = raw.trim_end_matches('/');
        let Ok(url) = Url::parse(trimmed) else {
            return Err(Error::InvalidEndpoint("it is not a valid URL"));
        };
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Error::InvalidEndpoint("it must not contain userinfo"));
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(Error::InvalidEndpoint(
                "it must not contain a query string or fragment",
            ));
        }
        if url.path_segments().is_some_and(|mut segs| {
            segs.any(|seg| {
                let decoded = decode_percent_segment(seg);
                let has_bot = |s: &str| s.len() >= 3 && s.as_bytes()[..3].eq_ignore_ascii_case(b"bot");
                has_bot(seg) || has_bot(&decoded)
            })
        }) {
            return Err(Error::InvalidEndpoint(
                "base URI path must not contain a `/bot...` segment",
            ));
        }
        match url.scheme() {
            "https" => {
                if !url.has_host() {
                    return Err(Error::InvalidEndpoint("it must include a host"));
                }
            }
            "http" => {
                let is_numeric_loopback = match url.host() {
                    Some(Host::Ipv4(ip)) => ip.is_loopback(),
                    Some(Host::Ipv6(ip)) => ip.is_loopback(),
                    Some(Host::Domain(_)) | None => false,
                };
                if !is_numeric_loopback {
                    return Err(Error::InvalidEndpoint(
                        "plain http is only allowed on numeric loopback addresses (127.0.0.0/8 or ::1)",
                    ));
                }
            }
            _ => {
                return Err(Error::InvalidEndpoint(
                    "scheme must be https (or http on numeric loopback)",
                ));
            }
        }

        // Canonicalize from the parsed Url so the exact validated representation is what gets sent.
        let canonical = url.as_str().trim_end_matches('/').to_owned();
        let host_str = url.host_str().unwrap_or("");
        let safe_summary = match url.port() {
            Some(port) => format!("{}://{host_str}:{port}", url.scheme()),
            None => format!("{}://{host_str}", url.scheme()),
        };

        Ok(Self {
            base_uri: canonical,
            safe_summary,
        })
    }

    /// Returns the normalized canonical base URI without trailing slashes.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.base_uri
    }

    /// Verifies that an outbound `request_url` targets this exact endpoint (same scheme, host,
    /// port, base path prefix, `/bot.../<method>` suffix, and no userinfo/query/fragment).
    #[must_use]
    pub fn matches_request_url(&self, request_url: &str) -> bool {
        if request_url.is_empty()
            || request_url.chars().any(|c| c.is_whitespace() || c.is_control())
            || request_url.contains("..")
        {
            return false;
        }
        let Ok(base) = Url::parse(&self.base_uri) else {
            return false;
        };
        let Ok(req) = Url::parse(request_url) else {
            return false;
        };
        if !req.username().is_empty()
            || req.password().is_some()
            || req.query().is_some()
            || req.fragment().is_some()
        {
            return false;
        }
        if req.scheme() != base.scheme()
            || req.host() != base.host()
            || req.port_or_known_default() != base.port_or_known_default()
        {
            return false;
        }
        let base_segs: Vec<&str> = base
            .path_segments()
            .map(|s| s.filter(|seg| !seg.is_empty()).collect())
            .unwrap_or_default();
        let req_segs: Vec<&str> = req
            .path_segments()
            .map(|s| s.filter(|seg| !seg.is_empty()).collect())
            .unwrap_or_default();
        // Must be `<base_segs...>/bot<token>/<method>` exactly.
        if req_segs.len() != base_segs.len() + 2 {
            return false;
        }
        if req_segs[..base_segs.len()] != base_segs[..] {
            return false;
        }
        let bot_seg = req_segs[base_segs.len()];
        let method_seg = req_segs[base_segs.len() + 1];
        bot_seg.len() > 3 && bot_seg.starts_with("bot") && validate_method_name(method_seg).is_ok()
    }
}

fn decode_percent_segment(seg: &str) -> String {
    let bytes = seg.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_digit(bytes[i + 1]), hex_digit(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Returns `true` if `url` is `http://` targeting a numeric loopback IP (`127.0.0.0/8` or `::1`).
#[must_use]
pub fn is_loopback_endpoint(endpoint: &str) -> bool {
    Url::parse(endpoint).is_ok_and(|url| {
        url.scheme() == "http"
            && match url.host() {
                Some(Host::Ipv4(ip)) => ip.is_loopback(),
                Some(Host::Ipv6(ip)) => ip.is_loopback(),
                Some(Host::Domain(_)) | None => false,
            }
    })
}

/// Validates a Telegram Bot API method name (`^[A-Za-z][A-Za-z0-9]{0,63}$`).
///
/// Prevents path traversal, query injection, or arbitrary URL path manipulation.
///
/// # Errors
///
/// Returns [`Error::InvalidMethod`] if the method name is empty, too long, or contains
/// non-alphanumeric characters.
pub fn validate_method_name(method: &str) -> Result<(), Error> {
    let bytes = method.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(Error::InvalidMethod("must be 1 to 64 ASCII characters"));
    }
    if !bytes[0].is_ascii_alphabetic() {
        return Err(Error::InvalidMethod("must start with an ASCII letter"));
    }
    if !bytes.iter().all(u8::is_ascii_alphanumeric) {
        return Err(Error::InvalidMethod("must contain only ASCII letters and digits"));
    }
    Ok(())
}

/// Converts a snake_case file type string (such as `"video_note"`) into StudlyCase (`"VideoNote"`),
/// matching PHP's `'send' . Str::studly($type)`.
fn studly_file_method(file_type: &str) -> Result<String, Error> {
    let mut method = String::from("send");
    let mut capitalize = true;
    for ch in file_type.chars() {
        if ch == '_' || ch == '-' {
            capitalize = true;
        } else if ch.is_ascii_alphanumeric() {
            if capitalize {
                method.push(ch.to_ascii_uppercase());
                capitalize = false;
            } else {
                method.push(ch);
            }
        } else {
            return Err(Error::InvalidMethod(
                "file type contains invalid characters for a Bot API method",
            ));
        }
    }
    validate_method_name(&method)?;
    Ok(method)
}

/// Framework-free Telegram Bot API client generic over any [`Transport`].
///
/// PHP: `NotificationChannels\Telegram\Telegram`.
pub struct Client<T: Transport> {
    token: Option<BotToken>,
    endpoint: Endpoint,
    transport: T,
    sleeper: Arc<dyn Sleeper>,
}

impl<T: Transport + Clone> Clone for Client<T> {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            endpoint: self.endpoint.clone(),
            transport: self.transport.clone(),
            sleeper: Arc::clone(&self.sleeper),
        }
    }
}

impl<T: Transport> fmt::Debug for Client<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("has_token", &self.token.is_some())
            .field("endpoint", &self.endpoint)
            .finish()
    }
}

impl<T: Transport> Client<T> {
    /// Creates a new client with an optional [`BotToken`], the default Telegram Bot API endpoint,
    /// and [`StdSleeper`] so chunking and 429 retries wait properly out of the box.
    #[must_use]
    pub fn new(token: Option<BotToken>, transport: T) -> Self {
        Self {
            token,
            endpoint: Endpoint::default(),
            transport,
            sleeper: Arc::new(StdSleeper),
        }
    }

    /// Sets a custom validated [`Endpoint`].
    #[must_use]
    pub fn with_endpoint(mut self, endpoint: Endpoint) -> Self {
        self.endpoint = endpoint;
        self
    }

    /// Parses and sets a custom API base URI.
    ///
    /// PHP: `Telegram::setApiBaseUri()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidEndpoint`] if the base URI is rejected.
    pub fn with_base_uri(mut self, base_uri: &str) -> Result<Self, Error> {
        self.endpoint = Endpoint::parse(base_uri)?;
        Ok(self)
    }

    /// Configures the async [`Sleeper`] used between message chunks and before 429 retries.
    #[must_use]
    pub fn with_sleeper(mut self, sleeper: Arc<dyn Sleeper>) -> Self {
        self.sleeper = sleeper;
        self
    }

    /// Returns whether a bot token is configured on this client.
    #[must_use]
    pub const fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// Returns the configured [`BotToken`], if any.
    #[must_use]
    pub const fn token(&self) -> Option<&BotToken> {
        self.token.as_ref()
    }

    /// Returns the normalized API base URI (without trailing slashes).
    ///
    /// PHP: `Telegram::getApiBaseUri()`.
    #[must_use]
    pub fn base_uri(&self) -> &str {
        self.endpoint.as_str()
    }

    /// Sends any [`TelegramEnvelope`] (text, file, location, venue, contact, poll, dice,
    /// media group, rich message, or rich message draft).
    ///
    /// Handles chunked text messages (attaching `reply_markup` only to the final chunk and sleeping
    /// 1 second between chunks via the configured [`Sleeper`]), multipart uploads, and per-message
    /// token overrides without mutating the client.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on validation, transport, rate-limit exhaustion, or Telegram API errors.
    pub async fn send(&self, envelope: &TelegramEnvelope) -> Result<SendOutput, Error> {
        envelope.validate()?;
        let token_override = envelope.token_override();

        match envelope {
            TelegramEnvelope::Message(msg) => {
                if msg.should_chunk() {
                    let chunks = msg.chunked_payloads();
                    let last = chunks.len().saturating_sub(1);
                    let mut responses = Vec::with_capacity(chunks.len());
                    for (idx, payload) in chunks.into_iter().enumerate() {
                        let resp = self
                            .send_form_with_token("sendMessage", &payload, token_override)
                            .await?;
                        responses.push(resp);
                        if idx != last {
                            self.sleeper.sleep(Duration::from_secs(1)).await;
                        }
                    }
                    Ok(SendOutput::Chunked(responses))
                } else {
                    let resp = self
                        .send_form_with_token("sendMessage", &msg.to_payload(), token_override)
                        .await?;
                    Ok(SendOutput::Single(resp))
                }
            }
            TelegramEnvelope::File(file) => {
                let method = file.file_type().send_method();
                let resp = if file.has_file() {
                    self.send_multipart_with_token(method, &file.to_multipart(), token_override)
                        .await?
                } else {
                    self.send_form_with_token(method, &file.to_payload(), token_override)
                        .await?
                };
                Ok(SendOutput::Single(resp))
            }
            TelegramEnvelope::Location(loc) => Ok(SendOutput::Single(
                self.send_form_with_token("sendLocation", &loc.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::Venue(venue) => Ok(SendOutput::Single(
                self.send_form_with_token("sendVenue", &venue.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::Contact(contact) => Ok(SendOutput::Single(
                self.send_form_with_token("sendContact", &contact.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::Poll(poll) => Ok(SendOutput::Single(
                self.send_form_with_token("sendPoll", &poll.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::Dice(dice) => Ok(SendOutput::Single(
                self.send_form_with_token("sendDice", &dice.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::MediaGroup(group) => {
                let resp = if group.has_attachments() {
                    self.send_multipart_with_token("sendMediaGroup", &group.to_multipart(), token_override)
                        .await?
                } else {
                    self.send_form_with_token("sendMediaGroup", &group.to_payload(), token_override)
                        .await?
                };
                Ok(SendOutput::Single(resp))
            }
            TelegramEnvelope::RichMessage(rich) => Ok(SendOutput::Single(
                self.send_form_with_token("sendRichMessage", &rich.to_payload(), token_override)
                    .await?,
            )),
            TelegramEnvelope::RichMessageDraft(draft) => {
                let payload = draft.checked_draft_payload()?;
                Ok(SendOutput::Single(
                    self.send_form_with_token("sendRichMessageDraft", &payload, token_override)
                        .await?,
                ))
            }
        }
    }

    /// Finalizes a [`TelegramRichMessageDraft`] into a permanent message via `sendRichMessage`,
    /// dropping `draft_id`, `can_stop`, and `keep_on_stop`.
    ///
    /// PHP: `TelegramRichMessageDraft::finalize()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on validation, transport, or Telegram API failure.
    pub async fn finalize_draft(&self, draft: &TelegramRichMessageDraft) -> Result<Value, Error> {
        if draft.token_was_omitted_on_serialize() {
            return Err(Error::InvalidToken(
                "per-message raw token overrides cannot be serialized for queued delivery; configure a named bot instead",
            ));
        }
        let params = draft.finalize_payload();
        self.send_form_with_token("sendRichMessage", &params, draft.token_override())
            .await
    }

    /// Fetches updates using a [`TelegramUpdates`] builder.
    ///
    /// PHP: `TelegramUpdates::get()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or Telegram API failure.
    pub async fn fetch_updates(&self, updates: &TelegramUpdates) -> Result<Value, Error> {
        self.get_updates(&updates.to_payload()).await
    }

    /// Calls `sendMessage`. PHP: `Telegram::sendMessage()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on validation, transport, or API failure.
    pub async fn send_message(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendMessage", params).await
    }

    /// Calls `send<StudlyType>` with form parameters. PHP: `Telegram::sendFile($params, $type, false)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on invalid type, transport, or API failure.
    pub async fn send_file(&self, params: &Payload, file_type: FileType) -> Result<Value, Error> {
        self.send_form(file_type.send_method(), params).await
    }

    /// Calls `send<StudlyType>` using a string file type (e.g. `"video_note"` -> `sendVideoNote`).
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on invalid method name, transport, or API failure.
    pub async fn send_file_by_type(&self, params: &Payload, file_type: &str) -> Result<Value, Error> {
        let method = studly_file_method(file_type)?;
        self.send_form(&method, params).await
    }

    /// Calls `send<StudlyType>` with multipart parts. PHP: `Telegram::sendFile($params, $type, true)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_file_multipart(
        &self,
        parts: &[MultipartPart],
        file_type: FileType,
    ) -> Result<Value, Error> {
        self.send_multipart(file_type.send_method(), parts).await
    }

    /// Calls `sendRichMessage`. PHP: `Telegram::sendRichMessage()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_rich_message(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendRichMessage", params).await
    }

    /// Calls `sendRichMessageDraft`. PHP: `Telegram::sendRichMessageDraft()`.
    ///
    /// This low-level method forwards raw parameters directly. Use [`Client::send`] with a
    /// [`crate::TelegramRichMessageDraft`] envelope for typed `draft_id` validation.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_rich_message_draft(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendRichMessageDraft", params).await
    }

    /// Calls `sendPoll`. PHP: `Telegram::sendPoll()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_poll(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendPoll", params).await
    }

    /// Calls `sendContact`. PHP: `Telegram::sendContact()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_contact(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendContact", params).await
    }

    /// Calls `getUpdates`. PHP: `Telegram::getUpdates()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn get_updates(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("getUpdates", params).await
    }

    /// Calls `sendLocation`. PHP: `Telegram::sendLocation()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_location(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendLocation", params).await
    }

    /// Calls `sendVenue`. PHP: `Telegram::sendVenue()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_venue(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendVenue", params).await
    }

    /// Calls `sendDice`. PHP: `Telegram::sendDice()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_dice(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendDice", params).await
    }

    /// Calls `sendMediaGroup` with form parameters. PHP: `Telegram::sendMediaGroup($params, false)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_media_group(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendMediaGroup", params).await
    }

    /// Calls `sendMediaGroup` with multipart parts. PHP: `Telegram::sendMediaGroup($params, true)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_media_group_multipart(&self, parts: &[MultipartPart]) -> Result<Value, Error> {
        self.send_multipart("sendMediaGroup", parts).await
    }

    /// Calls `sendChatAction`. PHP: `Telegram::sendChatAction()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn send_chat_action(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("sendChatAction", params).await
    }

    /// Calls `editMessageText`. PHP: `Telegram::editMessageText()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn edit_message_text(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("editMessageText", params).await
    }

    /// Calls `editMessageCaption`. PHP: `Telegram::editMessageCaption()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn edit_message_caption(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("editMessageCaption", params).await
    }

    /// Calls `editMessageMedia` with form parameters. PHP: `Telegram::editMessageMedia($params, false)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn edit_message_media(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("editMessageMedia", params).await
    }

    /// Calls `editMessageMedia` with multipart parts. PHP: `Telegram::editMessageMedia($params, true)`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn edit_message_media_multipart(&self, parts: &[MultipartPart]) -> Result<Value, Error> {
        self.send_multipart("editMessageMedia", parts).await
    }

    /// Calls `editMessageReplyMarkup`. PHP: `Telegram::editMessageReplyMarkup()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn edit_message_reply_markup(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("editMessageReplyMarkup", params).await
    }

    /// Calls `stopPoll`. PHP: `Telegram::stopPoll()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn stop_poll(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("stopPoll", params).await
    }

    /// Calls `deleteMessage`. PHP: `Telegram::deleteMessage()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn delete_message(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("deleteMessage", params).await
    }

    /// Calls `deleteMessages`. PHP: `Telegram::deleteMessages()`.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on transport or API failure.
    pub async fn delete_messages(&self, params: &Payload) -> Result<Value, Error> {
        self.send_form("deleteMessages", params).await
    }

    /// Sends a form-urlencoded `POST` request to an arbitrary validated Bot API method.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on invalid method, missing token, transport failure, or API error.
    pub async fn send_form(&self, method: &str, params: &Payload) -> Result<Value, Error> {
        self.send_form_with_token(method, params, None).await
    }

    /// Sends a multipart `POST` request to an arbitrary validated Bot API method.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] on invalid method, missing token, transport failure, or API error.
    pub async fn send_multipart(&self, method: &str, parts: &[MultipartPart]) -> Result<Value, Error> {
        self.send_multipart_with_token(method, parts, None).await
    }

    async fn send_form_with_token(
        &self,
        method: &str,
        params: &Payload,
        token_override: Option<&BotToken>,
    ) -> Result<Value, Error> {
        validate_method_name(method)?;
        let body = encode_form_params(params)?;
        self.execute(
            method,
            "application/x-www-form-urlencoded".to_owned(),
            body,
            token_override,
        )
        .await
    }

    async fn send_multipart_with_token(
        &self,
        method: &str,
        parts: &[MultipartPart],
        token_override: Option<&BotToken>,
    ) -> Result<Value, Error> {
        validate_method_name(method)?;
        let (content_type, body) = encode_multipart(parts);
        self.execute(method, content_type, body, token_override).await
    }

    async fn execute(
        &self,
        method: &str,
        content_type: String,
        body: Vec<u8>,
        token_override: Option<&BotToken>,
    ) -> Result<Value, Error> {
        let token = token_override
            .or(self.token.as_ref())
            .ok_or(Error::MissingToken)?;
        let raw_token = token.expose_secret();
        let url = format!("{}/bot{raw_token}/{method}", self.endpoint.as_str());

        let mut attempts: u32 = 0;

        loop {
            let request = HttpRequest {
                url: url.clone(),
                headers: vec![("Content-Type".to_owned(), content_type.clone())],
                body: body.clone(),
            };

            let response = self.transport.send(request).await.map_err(|err| {
                Error::Communication(sanitize_transport_message(&err.to_string(), raw_token))
            })?;

            if response.body.len() > MAX_RESPONSE_BYTES {
                return Err(Error::ResponseTooLarge {
                    limit: MAX_RESPONSE_BYTES,
                });
            }

            if response.status >= 400 {
                if let Some(delay) = parse_retry_after(&response)
                    && attempts < MAX_RATE_LIMIT_RETRIES
                {
                    attempts += 1;
                    self.sleeper.sleep(Duration::from_secs(delay)).await;
                    continue;
                }
                return Err(parse_api_error(&response, raw_token));
            }

            if response.status >= 300 {
                return Err(Error::Communication(format!(
                    "unexpected redirect status {}",
                    response.status
                )));
            }

            let decoded = decode_response(&response.body, raw_token)?;
            validate_bot_api_envelope(&decoded, response.status, raw_token)?;
            return Ok(decoded);
        }
    }
}

/// Validates that a 2xx Telegram Bot API response is a JSON object with `"ok": true`.
fn validate_bot_api_envelope(decoded: &Value, http_status: u16, token: &str) -> Result<(), Error> {
    let Some(obj) = decoded.as_object() else {
        return Err(Error::InvalidResponse(
            "expected a JSON object response from Telegram".to_owned(),
        ));
    };
    match obj.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(()),
        Some(false) => {
            let description = obj.get("description").and_then(Value::as_str).map_or_else(
                || "no description given".to_owned(),
                |desc| sanitize_peer_description(desc, token),
            );
            let retry_after = obj
                .get("parameters")
                .and_then(|p| p.get("retry_after"))
                .and_then(Value::as_u64);
            Err(Error::Api {
                status: http_status,
                description,
                retry_after,
            })
        }
        None => Err(Error::InvalidResponse(
            "Telegram response missing boolean `ok` field".to_owned(),
        )),
    }
}

/// Decodes a Telegram Bot API JSON response body without echoing raw untrusted body text in errors.
///
/// PHP: `Telegram::decodeResponse()`.
///
/// # Errors
///
/// Returns [`Error::ResponseTooLarge`] if `body.len() > MAX_RESPONSE_BYTES`, or
/// [`Error::InvalidResponse`] if `body` is not valid JSON.
pub fn decode_response(body: &[u8], _token: &str) -> Result<Value, Error> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(Error::ResponseTooLarge {
            limit: MAX_RESPONSE_BYTES,
        });
    }
    serde_json::from_slice::<Value>(body)
        .map_err(|_| Error::InvalidResponse("response body is not valid JSON".to_owned()))
}

/// Extracts the retry delay (in seconds) for a 429 response, matching PHP's `Telegram::retryAfter()`.
///
/// Returns `None` if status is not 429 or `retry_after` is a positive integer exceeding
/// [`MAX_RETRY_AFTER`] (60 seconds), including arbitrarily large integers above `i64::MAX`/`u64::MAX`.
/// Defaults to `1` second when `parameters.retry_after` is missing, non-integer, or negative.
#[must_use]
pub fn parse_retry_after(response: &HttpResponse) -> Option<u64> {
    if response.status != 429 {
        return None;
    }

    let parsed = match serde_json::from_slice::<Value>(&response.body) {
        Ok(v) => v,
        Err(_) => {
            // If JSON parsing failed (for example an overflowing `retry_after` like `1e400`),
            // fail fast rather than retrying with a 1-second default when `retry_after` is present.
            if String::from_utf8_lossy(&response.body).contains("\"retry_after\"") {
                return None;
            }
            return Some(1);
        }
    };
    let raw_delay = parsed.get("parameters").and_then(|p| p.get("retry_after"));

    let retry_after = match raw_delay {
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                u
            } else if n.as_i64().is_some_and(|i| i < 0) {
                1
            } else {
                let f = n.as_f64()?;
                if f > (MAX_RETRY_AFTER as f64) && f.fract() == 0.0 {
                    return None;
                }
                1
            }
        }
        _ => 1,
    };

    (retry_after <= MAX_RETRY_AFTER).then_some(retry_after)
}

/// Parses a 4xx/5xx Telegram error response into [`Error::Api`], sanitizing `description` fail-closed.
#[must_use]
pub fn parse_api_error(response: &HttpResponse, token: &str) -> Error {
    let parsed = serde_json::from_slice::<Value>(&response.body).ok();
    let description = parsed
        .as_ref()
        .and_then(|v| v.get("description"))
        .and_then(Value::as_str)
        .map_or_else(
            || "no description given".to_owned(),
            |desc| sanitize_peer_description(desc, token),
        );
    let retry_after = parsed
        .as_ref()
        .and_then(|v| v.get("parameters"))
        .and_then(|p| p.get("retry_after"))
        .and_then(Value::as_u64);

    Error::Api {
        status: response.status,
        description,
        retry_after,
    }
}
