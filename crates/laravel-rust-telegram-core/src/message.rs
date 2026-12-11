//! Text message builder, Markdown escaping, and UTF-8 message chunking.
//!
//! PHP: `NotificationChannels\Telegram\TelegramMessage`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::DEFAULT_CHUNK_SIZE;
use crate::shared::{SharedFields, impl_shared_methods};
use crate::types::{ParseMode, Payload};

/// Builds a text notification sent via the Telegram `sendMessage` endpoint.
///
/// Defaults `parse_mode` to [`ParseMode::Markdown`], matching PHP's `TelegramMessage::__construct()`.
/// PHP: `NotificationChannels\Telegram\TelegramMessage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramMessage {
    shared: SharedFields,
    chunk_size: usize,
}

impl Default for TelegramMessage {
    fn default() -> Self {
        Self::create("")
    }
}

impl TelegramMessage {
    /// Creates a new text message with optional initial content and `parse_mode = "Markdown"`.
    ///
    /// PHP: `TelegramMessage::create(string $content = '')` / `new TelegramMessage($content)`.
    #[must_use]
    pub fn create(content: impl Into<String>) -> Self {
        let mut shared = SharedFields::default();
        shared
            .payload
            .insert("text".to_owned(), Value::from(content.into()));
        shared.set_parse_mode(ParseMode::Markdown);
        Self {
            shared,
            chunk_size: 0,
        }
    }

    /// Creates an empty text message.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Escapes MarkdownV2 special characters (`_*[]()~`>#+-=|{}.!`).
    ///
    /// Matches PHP's `TelegramMessage::escapeMarkdown(string $content)` and does not escape
    /// backslashes (`\`). For untrusted input in `MarkdownV2` mode, escape `\` to `\\` first
    /// or use [`escaped_line`](Self::escaped_line), which escapes backslashes automatically.
    #[must_use]
    pub fn escape_markdown(content: &str) -> String {
        let mut out = String::with_capacity(content.len());
        for ch in content.chars() {
            if matches!(
                ch,
                '_' | '*'
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '~'
                    | '`'
                    | '>'
                    | '#'
                    | '+'
                    | '-'
                    | '='
                    | '|'
                    | '{'
                    | '}'
                    | '.'
                    | '!'
            ) {
                out.push('\\');
            }
            out.push(ch);
        }
        out
    }

    /// Escapes legacy Markdown special characters (`_`, `*`, `` ` ``, `[`).
    ///
    /// PHP: `TelegramMessage::escapeLegacyMarkdown(string $content)`.
    #[must_use]
    pub fn escape_legacy_markdown(content: &str) -> String {
        let mut out = String::with_capacity(content.len());
        for ch in content.chars() {
            if matches!(ch, '_' | '*' | '`' | '[') {
                out.push('\\');
            }
            out.push(ch);
        }
        out
    }

    /// Replaces the message text content.
    ///
    /// PHP: `TelegramMessage::content(string $content)`.
    #[must_use]
    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.set_text(content.into());
        self
    }

    /// Replaces the message text content and sets the chunk limit in characters.
    ///
    /// PHP: `TelegramMessage::content(string $content, int $limit)`.
    #[must_use]
    pub fn content_with_limit(mut self, content: impl Into<String>, limit: usize) -> Self {
        self.set_text(content.into());
        self.chunk_size = limit;
        self
    }

    /// Appends a line followed by `\n`.
    ///
    /// PHP: `TelegramMessage::line(string $content)`.
    #[must_use]
    pub fn line(mut self, content: impl AsRef<str>) -> Self {
        let mut next = self.text().to_owned();
        next.push_str(content.as_ref());
        next.push('\n');
        self.set_text(next);
        self
    }

    /// Appends a line followed by `\n` only when `condition` is `true`.
    ///
    /// PHP: `TelegramMessage::lineIf(bool $condition, string $line)`.
    #[must_use]
    pub fn line_if(self, condition: bool, line: impl AsRef<str>) -> Self {
        if condition { self.line(line) } else { self }
    }

    /// Appends a line escaped according to the message's active `parse_mode`.
    ///
    /// - `MarkdownV2`: escapes `\` first, then all 18 MarkdownV2 special characters.
    /// - `Markdown`: escapes `_`, `*`, `` ` ``, `[`.
    /// - `HTML` or unset (`normal()`): appends untouched (escape HTML entities before calling in HTML mode).
    ///
    /// PHP: `TelegramMessage::escapedLine(string $content)`.
    #[must_use]
    pub fn escaped_line(self, content: impl AsRef<str>) -> Self {
        let raw = content.as_ref();
        let mode_lower = self
            .shared
            .get_payload_value("parse_mode")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase);
        let escaped = match mode_lower.as_deref() {
            Some("markdownv2") => {
                let with_bs = raw.replace('\\', "\\\\");
                Self::escape_markdown(&with_bs)
            }
            Some("markdown") => Self::escape_legacy_markdown(raw),
            _ => raw.to_owned(),
        };
        self.line(escaped)
    }

    /// Sets explicit `entities` (JSON-encoded array of `MessageEntity` objects).
    ///
    /// PHP: `TelegramMessage::entities(array $entities)`.
    #[must_use]
    pub fn entities(mut self, entities: Vec<Value>) -> Self {
        let _ = self.shared.set_json_payload("entities", &Value::Array(entities));
        self
    }

    /// Sets `link_preview_options` (JSON-encoded `LinkPreviewOptions` object).
    ///
    /// PHP: `TelegramMessage::linkPreviewOptions(array $linkPreviewOptions)`.
    #[must_use]
    pub fn link_preview_options(mut self, options: Value) -> Self {
        let _ = self.shared.set_json_payload("link_preview_options", &options);
        self
    }

    /// Enables message chunking with a maximum character count per chunk (clamped to 4096 on send).
    ///
    /// Passing `0` disables chunking.
    /// PHP: `TelegramMessage::chunk(int $limit = 4096)`.
    #[must_use]
    pub const fn chunk(mut self, limit: usize) -> Self {
        self.chunk_size = limit;
        self
    }

    /// Enables message chunking with Telegram's default 4096-character limit.
    #[must_use]
    pub const fn chunk_default(mut self) -> Self {
        self.chunk_size = DEFAULT_CHUNK_SIZE;
        self
    }

    /// Returns the configured chunk size (`0` when chunking is disabled).
    #[must_use]
    pub const fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    /// Returns `true` when chunking is enabled (`chunk_size > 0`).
    ///
    /// PHP: `TelegramMessage::shouldChunk()`.
    #[must_use]
    pub const fn should_chunk(&self) -> bool {
        self.chunk_size > 0
    }

    /// Returns the message text.
    #[must_use]
    pub fn text(&self) -> &str {
        self.shared
            .get_payload_value("text")
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    /// Returns the complete payload map (with `text` first, matching PHP `TelegramMessage::toArray()`).
    ///
    /// PHP: `TelegramMessage::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }

    /// Splits `value` into chunks of at most `min(limit, 4096)` Unicode scalar values.
    ///
    /// Prefers breaking at the last `\n` within the slice (position > 0), then the last `' '`
    /// (position > 0), and hard-splits at `limit` when neither delimiter is present. Drops the
    /// matched delimiter character.
    ///
    /// PHP: `TelegramMessage::chunkStrings()`.
    #[must_use]
    pub fn split_chunks(value: &str, limit: usize) -> Vec<String> {
        let limit = limit.clamp(1, DEFAULT_CHUNK_SIZE);
        let chars: Vec<char> = value.chars().collect();
        if chars.len() <= limit {
            return vec![value.to_owned()];
        }

        let mut chunks = Vec::new();
        let mut start = 0usize;

        while chars.len().saturating_sub(start) > limit {
            let slice = &chars[start..start + limit];

            let mut break_at: Option<usize> = None;
            for delim in ['\n', ' '] {
                if let Some(pos) = slice.iter().rposition(|&c| c == delim)
                    && pos > 0
                {
                    break_at = Some(pos);
                    break;
                }
            }

            match break_at {
                None => {
                    chunks.push(slice.iter().collect());
                    start += limit;
                }
                Some(pos) => {
                    chunks.push(slice[..pos].iter().collect());
                    start += pos + 1;
                }
            }
        }

        chunks.push(chars[start..].iter().collect());
        chunks
    }

    /// Produces the ordered per-chunk payloads for a chunked send.
    ///
    /// `reply_markup` is attached only to the final chunk, matching PHP's `sendChunkedMessage()`.
    #[must_use]
    pub fn chunked_payloads(&self) -> Vec<Payload> {
        let text = self.text();
        let parts = Self::split_chunks(text, self.chunk_size);
        let last = parts.len().saturating_sub(1);

        // Build template without cloning the full original text on every chunk.
        let mut base = Payload::with_capacity(self.shared.payload.len());
        let mut reply_markup = None;
        for (k, v) in &self.shared.payload {
            if k == "text" {
                continue;
            }
            if k == "reply_markup" {
                reply_markup = Some(v.clone());
                continue;
            }
            base.insert(k.clone(), v.clone());
        }

        parts
            .into_iter()
            .enumerate()
            .map(|(idx, chunk_text)| {
                let mut p = Payload::with_capacity(base.len() + 2);
                p.insert("text".to_owned(), Value::from(chunk_text));
                for (k, v) in &base {
                    p.insert(k.clone(), v.clone());
                }
                if idx == last
                    && let Some(rm) = &reply_markup
                {
                    p.insert("reply_markup".to_owned(), rm.clone());
                }
                p
            })
            .collect()
    }

    fn set_text(&mut self, text: String) {
        if let Some(slot) = self.shared.payload.get_mut("text") {
            *slot = Value::String(text);
        } else {
            let mut next = Payload::with_capacity(self.shared.payload.len() + 1);
            next.insert("text".to_owned(), Value::String(text));
            for (k, v) in std::mem::take(&mut self.shared.payload) {
                next.insert(k, v);
            }
            self.shared.payload = next;
        }
    }
}

impl_shared_methods!(TelegramMessage, shared);
