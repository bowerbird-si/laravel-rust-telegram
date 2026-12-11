//! Form-urlencoded and multipart/form-data wire encoders for the Telegram Bot API.

use serde_json::Value;
use url::form_urlencoded;

use crate::error::Error;
use crate::types::{MultipartPart, Payload};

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
/// Sanitizes field names and filenames to strip CR/LF and escape quotes, preventing
/// multipart header injection. Picks a boundary guaranteed not to collide with any part's bytes.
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
            body.extend_from_slice(b"; filename=\"");
            body.extend_from_slice(sanitize_header_param(filename).as_bytes());
            body.push(b'"');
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
    let mut counter: u64 = 0;
    loop {
        let candidate = if counter == 0 {
            "----LaravelRustTelegramBoundary7MA4YWxkTrZu0gW".to_owned()
        } else {
            format!("----LaravelRustTelegramBoundary7MA4YWxkTrZu0gW{counter}")
        };
        let needle = candidate.as_bytes();
        let collides = parts
            .iter()
            .any(|p| p.as_bytes().windows(needle.len()).any(|w| w == needle));
        if !collides {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn multipart_sanitizes_header_injection_and_avoids_boundary_collision() {
        let colliding = b"----LaravelRustTelegramBoundary7MA4YWxkTrZu0gW".to_vec();
        let parts = vec![
            MultipartPart::text("chat_id\r\nX-Injected: yes", "12345"),
            MultipartPart::bytes("document", colliding, Some("evil\"\r\nname=\"x.txt".to_owned())),
        ];
        let (ct, body) = encode_multipart(&parts);
        assert!(ct.starts_with("multipart/form-data; boundary="));
        assert!(ct.ends_with('1'));
        let text = String::from_utf8_lossy(&body);
        assert!(!text.contains("\r\nX-Injected:"));
        assert!(text.contains("name=\"chat_idX-Injected: yes\""));
        assert!(text.contains("filename=\"evil%22name=%22x.txt\""));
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
