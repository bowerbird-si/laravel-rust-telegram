//! Secret bot token wrapper and fail-closed redaction helpers.
//!
//! Telegram embeds the bot token directly in the request URL path
//! (`https://api.telegram.org/bot<token>/<method>`). This module validates tokens
//! before they reach any URL and prevents raw, partial, or encoded credentials from
//! appearing in errors, logs, debug output, or serialized notification summaries.

use std::fmt;

use zeroize::Zeroizing;

use crate::error::Error;

/// Maximum accepted length of a Telegram bot token in bytes.
const MAX_TOKEN_LEN: usize = 256;

/// Placeholder substituted whenever a bot token is redacted from a string or URL.
pub const REDACTED: &str = "[redacted]";

/// Safe diagnostic used when a peer-supplied error description contains credential-like text.
pub const WITHHELD_DESCRIPTION: &str = "error description withheld";

/// A validated Telegram Bot API token that redacts itself from [`fmt::Debug`]
/// and zeroizes its backing buffer on drop.
///
/// The token intentionally implements neither [`fmt::Display`] nor `serde::Serialize` so it
/// can never leak into logs, formatted strings, or serialized notification fake summaries.
/// Call [`BotToken::expose_secret`] only when constructing an outbound request.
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

    if token.contains(':') {
        let colon_upper = token.replace(':', "%3A");
        out = out.replace(&colon_upper, REDACTED);
        let colon_lower = token.replace(':', "%3a");
        out = out.replace(&colon_lower, REDACTED);
    }

    out
}

/// Sanitizes an untrusted peer-supplied Telegram API error description fail-closed.
///
/// Preserves short, plain printable Bot API descriptions (such as `"chat not found"` or
/// `"Too Many Requests: retry after 0"`), while replacing the entire description with
/// [`WITHHELD_DESCRIPTION`] whenever the text could disclose raw, partial, percent-encoded,
/// or other-bot credentials (URLs, `/bot`, percent-encoding, control characters, bot-token
/// shapes, or any significant fragment of `token`).
#[must_use]
pub fn sanitize_peer_description(raw: &str, token: &str) -> String {
    if raw.len() > 256 || raw.chars().any(char::is_control) {
        return WITHHELD_DESCRIPTION.to_owned();
    }

    // Decode any percent-encoded octets so obfuscated tokens like `%41` are caught too.
    let decoded = percent_decode_lossy(raw);
    for candidate in [raw, decoded.as_str()] {
        let lower = candidate.to_ascii_lowercase();
        if lower.contains("http://")
            || lower.contains("https://")
            || lower.contains("/bot")
            || contains_bot_token_shape(candidate)
            || contains_token_fragment(candidate, token)
        {
            return WITHHELD_DESCRIPTION.to_owned();
        }
    }

    if raw.contains('%') {
        return WITHHELD_DESCRIPTION.to_owned();
    }

    raw.to_owned()
}

/// Sanitizes transport error text from custom [`crate::Transport`] implementations.
///
/// Withholds the message whenever it contains URLs, `/bot` segments, percent-encoding,
/// bot-token shapes, or any significant fragment of `token`.
#[must_use]
pub fn sanitize_transport_message(raw: &str, token: &str) -> String {
    if raw.len() > 256 || raw.chars().any(char::is_control) {
        return "transport error (details withheld)".to_owned();
    }
    let redacted = redact_token(raw, token);
    let decoded = percent_decode_lossy(&redacted);
    let lower = decoded.to_ascii_lowercase();
    if raw.contains('%')
        || lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("/bot")
        || contains_token_fragment(&redacted, token)
        || contains_token_fragment(&decoded, token)
        || contains_bot_token_shape(&redacted)
        || contains_bot_token_shape(&decoded)
    {
        return "transport error (details withheld)".to_owned();
    }
    redacted
}

/// Redacts any `/bot<secret>` path segment from URL-like text, even if the caller
/// does not have the exact token handy.
#[must_use]
pub fn redact_bot_path_segments(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(pos) = find_ascii_case_insensitive(rest, "/bot") {
        result.push_str(&rest[..pos]);
        let prefix = &rest[pos..pos + 4];
        let after = &rest[pos + 4..];

        let seg_len = after
            .find(|c: char| {
                matches!(
                    c,
                    '/' | '?' | '#' | '"' | '\'' | '`' | ')' | ']' | '>' | ',' | ';'
                ) || c.is_whitespace()
            })
            .unwrap_or(after.len());

        let segment = &after[..seg_len];
        if !segment.is_empty() && segment != REDACTED {
            result.push_str(prefix);
            result.push_str(REDACTED);
            rest = &after[seg_len..];
        } else {
            result.push_str(prefix);
            rest = after;
        }
    }

    result.push_str(rest);
    result
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn contains_token_fragment(text: &str, token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    if text.contains(token) {
        return true;
    }
    if let Some((_, secret_part)) = token.split_once(':')
        && secret_part.chars().count() >= 6
        && text.contains(secret_part)
    {
        return true;
    }
    // Char-boundary-safe sliding window (6 chars) catches prefix, suffix, and interior fragments
    // without ever panicking on multi-byte UTF-8 input.
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 6 {
        let mut window = String::with_capacity(24);
        for slice in chars.windows(6) {
            window.clear();
            for &ch in slice {
                window.push(ch);
            }
            if text.contains(window.as_str()) {
                return true;
            }
        }
    }
    false
}

/// Detects Telegram bot token shapes (`<5+ digits>:<8+ token chars>`) in arbitrary peer text.
fn contains_bot_token_shape(text: &str) -> bool {
    let bytes = text.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b != b':' {
            continue;
        }
        let digits_before = bytes[..idx]
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let chars_after = bytes[idx + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            .count();
        if digits_before >= 5 && chars_after >= 8 {
            return true;
        }
    }
    false
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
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

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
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
    fn sanitize_peer_description_blocks_partial_encoded_and_other_bot_tokens() {
        let tok = "123456:SYNTHETIC-TEST-TOKEN";
        assert_eq!(sanitize_peer_description("chat not found", tok), "chat not found");
        assert_eq!(
            sanitize_peer_description("Too Many Requests: retry after 5", tok),
            "Too Many Requests: retry after 5"
        );
        // Partial secret
        assert_eq!(
            sanitize_peer_description("bad SYNTHETIC-TEST-TOKEN here", tok),
            WITHHELD_DESCRIPTION
        );
        // Percent-encoded character substitution
        assert_eq!(
            sanitize_peer_description("123456:%53YNTHETIC-TEST-TOKEN", tok),
            WITHHELD_DESCRIPTION
        );
        // Another bot's token shape
        assert_eq!(
            sanitize_peer_description("other bot 987654:OTHER-SECRET-VALUE", tok),
            WITHHELD_DESCRIPTION
        );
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
