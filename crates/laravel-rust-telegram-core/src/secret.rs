//! Secret bot token wrapper and fail-closed redaction helpers.
//!
//! Telegram embeds the bot token directly in the request URL path
//! (`https://api.telegram.org/bot<token>/<method>`). This module validates tokens
//! before they reach any URL and strips both exact and URL-encoded occurrences from
//! errors, logs, and debug representations.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroizing;

use crate::error::Error;

/// Maximum accepted length of a Telegram bot token in bytes.
const MAX_TOKEN_LEN: usize = 256;

/// Placeholder substituted whenever a bot token is redacted from a string or URL.
pub const REDACTED: &str = "[redacted]";

/// A validated Telegram Bot API token that redacts itself from [`fmt::Debug`]
/// and zeroizes its backing buffer on drop.
///
/// The token never implements [`fmt::Display`]. Call [`BotToken::expose_secret`]
/// only when constructing an outbound request.
#[derive(Clone, PartialEq, Eq)]
pub struct BotToken(Zeroizing<String>);

impl BotToken {
    /// Validates and wraps a Telegram bot token.
    ///
    /// Accepts non-empty ASCII tokens up to 256 bytes consisting only of letters,
    /// digits, `:`, `_`, `-`, and `.`. Rejects whitespace, control characters, path
    /// separators (`/` or `\`), query/fragment delimiters (`?`, `#`), `@`, and `%`
    /// so a token cannot alter URL structure.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingToken`] if the trimmed token is empty, or
    /// [`Error::InvalidToken`] if it exceeds length limits or contains disallowed characters.
    pub fn new(raw: impl Into<String>) -> Result<Self, Error> {
        let token = raw.into();
        validate_token(&token)?;
        Ok(Self(Zeroizing::new(token)))
    }

    /// Exposes the raw token string for outbound request construction.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for BotToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BotToken([redacted])")
    }
}

impl Serialize for BotToken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0.as_str())
    }
}

impl<'de> Deserialize<'de> for BotToken {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(raw).map_err(|err| serde::de::Error::custom(err.to_string()))
    }
}

/// Validates a bot token string without repeating it in the error.
pub(crate) fn validate_token(token: &str) -> Result<(), Error> {
    if token.trim().is_empty() {
        return Err(Error::MissingToken);
    }
    if token.len() > MAX_TOKEN_LEN {
        return Err(Error::InvalidToken("token exceeds 256 bytes"));
    }
    if !token
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-' | b'.'))
    {
        return Err(Error::InvalidToken(
            "token may only contain ASCII letters, digits, ':', '_', '-' and '.'",
        ));
    }
    if token.contains("..") {
        return Err(Error::InvalidToken("token must not contain '..'"));
    }
    Ok(())
}

/// Redacts all occurrences of `token` (raw, percent-encoded in upper/lower hex,
/// and any `/bot<segment>` URL path segment) from `text`.
///
/// Safe to call with any untrusted string and any token.
#[must_use]
pub fn redact_token(text: &str, token: &str) -> String {
    let mut out = redact_bot_path_segments(text);
    if token.is_empty() {
        return out;
    }

    out = out.replace(token, REDACTED);

    let encoded_upper = percent_encode_token(token, true);
    if encoded_upper != token {
        out = out.replace(&encoded_upper, REDACTED);
    }
    let encoded_lower = percent_encode_token(token, false);
    if encoded_lower != token && encoded_lower != encoded_upper {
        out = out.replace(&encoded_lower, REDACTED);
    }

    // Also redact form-urlencoded colon variants (`:` -> `%3A` / `%3a`) even when other chars stayed literal.
    if token.contains(':') {
        let colon_upper = token.replace(':', "%3A");
        out = out.replace(&colon_upper, REDACTED);
        let colon_lower = token.replace(':', "%3a");
        out = out.replace(&colon_lower, REDACTED);
    }

    out
}

/// Redacts any `/bot<secret>` path segment from URL-like text, even if the caller
/// does not have the exact token handy.
#[must_use]
pub fn redact_bot_path_segments(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(pos) = rest.find("/bot") {
        result.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];

        // Find end of path segment: `/`, `?`, `#`, whitespace, quotes, brackets, or closing parens.
        let seg_len = after
            .find(|c: char| {
                matches!(
                    c,
                    '/' | '?' | '#' | '"' | '\'' | '`' | ')' | ']' | '>' | ',' | ';'
                ) || c.is_whitespace()
            })
            .unwrap_or(after.len());

        let segment = &after[..seg_len];
        // Redact non-empty segments that look like a bot token (not already "[redacted]" and not bare "/bot/").
        if !segment.is_empty() && segment != REDACTED {
            result.push_str("/bot");
            result.push_str(REDACTED);
            rest = &after[seg_len..];
        } else {
            result.push_str("/bot");
            rest = after;
        }
    }

    result.push_str(rest);
    result
}

fn percent_encode_token(token: &str, upper: bool) -> String {
    let mut out = String::with_capacity(token.len());
    for b in token.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if upper {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("%{b:02X}"));
        } else {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("%{b:02x}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_tokens_are_accepted_and_redacted_in_debug() {
        let token = BotToken::new("123456:SYNTHETIC-TEST-TOKEN").unwrap();
        assert_eq!(token.expose_secret(), "123456:SYNTHETIC-TEST-TOKEN");
        let dbg = format!("{token:?}");
        assert_eq!(dbg, "BotToken([redacted])");
        assert!(!dbg.contains("SYNTHETIC"));
    }

    #[test]
    fn invalid_tokens_are_rejected_without_echoing_secret() {
        for bad in [
            "",
            "   ",
            "123:abc/evil",
            "123:abc?query=1",
            "123:abc#frag",
            "123:abc@host",
            "123:abc def",
            "123:abc\r\n",
            "123:abc..def",
            "123:abc%2Fdef",
        ] {
            let err = BotToken::new(bad).unwrap_err();
            let msg = err.to_string();
            assert!(!msg.contains("evil"), "leaked secret in error: {msg}");
        }
    }

    #[test]
    fn redact_token_strips_raw_encoded_and_path_segments() {
        let token = "123456:SYNTHETIC-TEST-TOKEN";
        let input = format!(
            "POST https://api.telegram.org/bot{token}/sendMessage failed for {token} and 123456%3ASYNTHETIC-TEST-TOKEN and 123456%3aSYNTHETIC-TEST-TOKEN"
        );
        let redacted = redact_token(&input, token);
        assert!(!redacted.contains(token));
        assert!(!redacted.contains("SYNTHETIC-TEST-TOKEN"));
        assert!(redacted.contains("/bot[redacted]/sendMessage"));
    }
}
