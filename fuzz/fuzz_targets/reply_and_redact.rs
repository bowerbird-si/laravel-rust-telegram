#![no_main]

use laravel_rust_telegram_core::{
    BotToken, HttpResponse, decode_response, parse_api_error, parse_retry_after, redact_token,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 4 {
        return;
    }

    let status = u16::from_le_bytes([data[0], data[1]]) % 600;
    let tok_len = (data[2] as usize).min(32).min(data.len().saturating_sub(3));
    let raw_tok = String::from_utf8_lossy(&data[3..3 + tok_len]).into_owned();
    let body = &data[3 + tok_len..];

    let token = BotToken::new(raw_tok.clone()).ok();
    let secret = token.as_ref().map_or("", BotToken::expose_secret);

    let response = HttpResponse {
        status,
        headers: Vec::new(),
        body: body.to_vec(),
    };

    let _ = parse_retry_after(&response);
    let api_err = parse_api_error(&response, secret);
    let _ = decode_response(body, secret);

    if secret.len() >= 8 {
        assert!(!api_err.to_string().contains(secret));
        let text = String::from_utf8_lossy(body);
        let redacted = redact_token(&text, secret);
        assert!(!redacted.contains(secret));
    }
});
