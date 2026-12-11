//! Form-urlencoded and multipart/form-data wire encoders for the Telegram Bot API.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use url::form_urlencoded;

use crate::error::Error;
use crate::types::{MultipartPart, Payload};

static BOUNDARY_SEQ: AtomicU64 = AtomicU64::new(1);

/// Encodes a [`Payload`] as `application/x-www-form-urlencoded`, matching PHP's `Telegram::formParams()`.
///
/// Array and object values are JSON-encoded strings; `null` values are omitted
/// (matching PHP's `http_build_query`); booleans serialize as `"1"`/`"0"`.
///
/// # Errors
///
/// Returns [`Error::Serialization`] if a structured value fails to serialize as JSON.
pub fn encode_form_params(payload: &Payload) -> Result<Vec<u8>, Error> {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    for (key, value) in payload {
        match value {
            Value::Null => {}
            Value::Bool(b) => {
                serializer.append_pair(key, if *b { "1" } else { "0" });
            }
            Value::Number(n) => {
                serializer.append_pair(key, &n.to_string());
            }
            Value::String(s) => {
                serializer.append_pair(key, s);
            }
            Value::Array(_) | Value::Object(_) => {
                let encoded =
                    serde_json::to_string(value).map_err(|e| Error::Serialization(e.to_string()))?;
                serializer.append_pair(key, &encoded);
            }
        }
    }
    Ok(serializer.finish().into_bytes())
}

/// Encodes [`MultipartPart`] slices into a `multipart/form-data` body and returns `(content_type, body)`.
///
/// Matches Guzzle's `MultipartStream`:
/// - Uses basename-only filenames in `Content-Disposition` (sanitized against CR/LF/quotes).
/// - Emits a per-part `Content-Type` header when a filename is present.
/// - Picks a boundary guaranteed not to collide with any part's bytes.
#[must_use]
pub fn encode_multipart(parts: &[MultipartPart]) -> (String, Vec<u8>) {
    let boundary = choose_boundary(parts);
    let mut body = Vec::new();

    for part in parts {
        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
        body.extend_from_slice(sanitize_header_param(&part.name).as_bytes());
        body.push(b'"');

        if let Some(filename) = &part.filename {
            let basename = Path::new(filename)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(filename);
            let safe_name = sanitize_header_param(basename);
            body.extend_from_slice(b"; filename=\"");
            body.extend_from_slice(safe_name.as_bytes());
            body.push(b'"');

            let mime = mime_for_filename(basename);
            body.extend_from_slice(b"\r\nContent-Type: ");
            body.extend_from_slice(mime.as_bytes());
        }

        body.extend_from_slice(b"\r\n\r\n");
        body.extend_from_slice(part.as_bytes());
        body.extend_from_slice(b"\r\n");
    }

    body.extend_from_slice(b"--");
    body.extend_from_slice(boundary.as_bytes());
    body.extend_from_slice(b"--\r\n");

    let content_type = format!("multipart/form-data; boundary={boundary}");
    (content_type, body)
}

fn mime_for_filename(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("pdf") => "application/pdf",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("ogg" | "oga") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("m4a") => "audio/mp4",
        Some("txt") => "text/plain",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        Some("gz") => "application/gzip",
        Some("tar") => "application/x-tar",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

fn sanitize_header_param(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\r' | '\n' | '\0' => {}
            '"' => out.push_str("%22"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

fn choose_boundary(parts: &[MultipartPart]) -> String {
    // Mix a monotonic sequence and content-length fingerprint so collision is virtually impossible
    // on the first pass while still verifying safety.
    let total_len: usize = parts.iter().map(|p| p.as_bytes().len()).sum();
    let seq = BOUNDARY_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut salt: u64 = seq
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(total_len as u64);

    loop {
        let candidate = format!("----LaravelRustTelegramBnd{salt:016x}");
        let needle = candidate.as_bytes();
        let collides = parts
            .iter()
            .any(|p| p.as_bytes().windows(needle.len()).any(|w| w == needle));
        if !collides {
            return candidate;
        }
        salt = salt.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn multipart_sanitizes_headers_uses_basename_and_emits_content_type() {
        let parts = vec![
            MultipartPart::text("chat_id\r\nX-Injected: yes", "12345"),
            MultipartPart::bytes(
                "document",
                b"%PDF-1.4".to_vec(),
                Some("/tmp/dir/report.pdf".to_owned()),
            ),
        ];
        let (ct, body) = encode_multipart(&parts);
        assert!(ct.starts_with("multipart/form-data; boundary="));
        let text = String::from_utf8_lossy(&body);
        assert!(!text.contains("\r\nX-Injected:"));
        assert!(text.contains("name=\"chat_idX-Injected: yes\""));
        assert!(text.contains("filename=\"report.pdf\""));
        assert!(!text.contains("/tmp/dir/"));
        assert!(text.contains("Content-Type: application/pdf\r\n\r\n"));
    }

    #[test]
    fn form_params_json_encodes_nested_values_and_omits_null() {
        let mut payload = Payload::new();
        payload.insert("chat_id".to_owned(), json!(12345));
        payload.insert("reply_parameters".to_owned(), json!({"message_id": 99}));
        payload.insert("empty".to_owned(), Value::Null);
        let encoded = String::from_utf8(encode_form_params(&payload).unwrap()).unwrap();
        assert_eq!(
            encoded,
            "chat_id=12345&reply_parameters=%7B%22message_id%22%3A99%7D"
        );
    }
}
