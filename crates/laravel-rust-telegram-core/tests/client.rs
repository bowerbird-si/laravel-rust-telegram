#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Security, validation, redaction, and edge-case tests for `laravel-rust-telegram-core`.

use std::sync::{Arc, Mutex};

use laravel_rust_telegram_core::{
    BotToken, Client, Endpoint, Error, HttpRequest, HttpResponse, MAX_RESPONSE_BYTES, MultipartPart, Payload,
    TelegramEnvelope, TelegramFile, TelegramMessage, Transport, TransportError, is_loopback_endpoint,
    redact_token, validate_method_name,
};
use serde_json::json;

#[derive(Clone)]
struct ScriptedTransport {
    outcome: Arc<Mutex<Result<HttpResponse, TransportError>>>,
    last_request: Arc<Mutex<Option<HttpRequest>>>,
}

impl ScriptedTransport {
    fn ok(status: u16, body: Vec<u8>) -> Self {
        Self {
            outcome: Arc::new(Mutex::new(Ok(HttpResponse {
                status,
                headers: Vec::new(),
                body,
            }))),
            last_request: Arc::new(Mutex::new(None)),
        }
    }

    fn err(err: TransportError) -> Self {
        Self {
            outcome: Arc::new(Mutex::new(Err(err))),
            last_request: Arc::new(Mutex::new(None)),
        }
    }
}

impl Transport for ScriptedTransport {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        *self.last_request.lock().unwrap() = Some(request);
        self.outcome.lock().unwrap().clone()
    }
}

#[test]
fn endpoints_reject_unsafe_schemes_userinfo_query_and_non_numeric_loopback() {
    assert!(Endpoint::parse("https://api.telegram.org").is_ok());
    assert!(Endpoint::parse("https://telegram.internal:8443/prefix///").is_ok());
    assert!(Endpoint::parse("http://127.0.0.1:8080").is_ok());
    assert!(Endpoint::parse("http://[::1]:8080").is_ok());

    for bad in [
        "not a url",
        "http://api.telegram.org",
        "http://localhost:8080",
        "ftp://api.telegram.org",
        "https://user:secret-pass@api.telegram.org",
        "https://api.telegram.org?secret=1",
        "https://api.telegram.org#secret",
    ] {
        let err = Endpoint::parse(bad).unwrap_err();
        let msg = err.to_string();
        assert!(!msg.contains("secret"), "refused endpoint leaked secret: {msg}");
    }

    assert!(is_loopback_endpoint("http://127.0.0.1:8080/botX/sendMessage"));
    assert!(is_loopback_endpoint("http://[::1]:8080/botX/sendMessage"));
    assert!(!is_loopback_endpoint("http://localhost:8080/botX/sendMessage"));
    assert!(!is_loopback_endpoint("https://127.0.0.1:8080/botX/sendMessage"));
}

#[test]
fn method_validation_blocks_path_traversal_and_injection() {
    assert!(validate_method_name("sendMessage").is_ok());
    assert!(validate_method_name("getUpdates").is_ok());
    for bad in [
        "",
        "../other",
        "sendMessage?chat_id=1",
        "sendMessage#frag",
        "send/Message",
        "123send",
        "send_message",
        &"a".repeat(65),
    ] {
        assert!(validate_method_name(bad).is_err(), "expected error for {bad}");
    }
}

#[tokio::test]
async fn bot_token_is_redacted_from_transport_errors_api_errors_and_debug() {
    let secret = "123456:SYNTHETIC-SECRET-TOKEN";
    let token = BotToken::new(secret).unwrap();

    // 1. Transport error echoing full URL (raw and percent-encoded)
    let raw_err = format!(
        "error sending request for url (https://api.telegram.org/bot{secret}/sendMessage) token={secret} enc=123456%3ASYNTHETIC-SECRET-TOKEN"
    );
    let client = Client::new(
        Some(token.clone()),
        ScriptedTransport::err(TransportError::Connect(raw_err)),
    );
    let err = client.send_message(&Payload::new()).await.unwrap_err();
    let display = err.to_string();
    let debug = format!("{err:?}");
    assert!(!display.contains(secret), "token leaked in Display: {display}");
    assert!(
        !display.contains("SYNTHETIC-SECRET-TOKEN"),
        "token leaked in Display: {display}"
    );
    assert!(
        !debug.contains("SYNTHETIC-SECRET-TOKEN"),
        "token leaked in Debug: {debug}"
    );

    // 2. Telegram API error echoing token in description
    let body = format!(r#"{{"ok":false,"description":"bad token {secret} at /bot{secret}/sendMessage"}}"#);
    let client = Client::new(Some(token.clone()), ScriptedTransport::ok(401, body.into_bytes()));
    let err = client.send_message(&Payload::new()).await.unwrap_err();
    assert!(!err.to_string().contains("SYNTHETIC-SECRET-TOKEN"));
    assert!(err.is_permanent_client_error());

    // 3. Client, BotToken, TelegramMessage, and HttpRequest Debug redact token
    let msg = TelegramMessage::create("Hello").to(12345).token(secret).unwrap();
    assert!(!format!("{client:?}").contains("SYNTHETIC-SECRET-TOKEN"));
    assert!(!format!("{token:?}").contains("SYNTHETIC-SECRET-TOKEN"));
    assert!(!format!("{msg:?}").contains("SYNTHETIC-SECRET-TOKEN"));

    let req = HttpRequest {
        url: format!("https://api.telegram.org/bot{secret}/sendMessage"),
        headers: vec![("X-Test".to_owned(), secret.to_owned())],
        body: secret.as_bytes().to_vec(),
    };
    let req_dbg = format!("{req:?}");
    assert!(
        !req_dbg.contains("SYNTHETIC-SECRET-TOKEN"),
        "HttpRequest Debug leaked: {req_dbg}"
    );
}

#[tokio::test]
async fn oversized_responses_and_redirects_are_rejected() {
    let token = BotToken::new("123456:SYNTHETIC-TEST-TOKEN").unwrap();

    let too_big = Client::new(
        Some(token.clone()),
        ScriptedTransport::ok(200, vec![b'a'; MAX_RESPONSE_BYTES + 1]),
    );
    assert!(matches!(
        too_big.send_message(&Payload::new()).await,
        Err(Error::ResponseTooLarge { .. })
    ));

    let redirect = Client::new(Some(token), ScriptedTransport::ok(302, Vec::new()));
    assert!(matches!(
        redirect.send_message(&Payload::new()).await,
        Err(Error::Communication(_))
    ));
}

#[tokio::test]
async fn per_message_token_override_does_not_mutate_client() {
    let default_tok = BotToken::new("111111:DEFAULT-TOKEN").unwrap();
    let transport = ScriptedTransport::ok(200, br#"{"ok":true}"#.to_vec());
    let client = Client::new(Some(default_tok), transport.clone());

    let msg_override = TelegramMessage::create("One")
        .to(1)
        .token("222222:OVERRIDE-TOKEN")
        .unwrap();
    client.send(&TelegramEnvelope::from(msg_override)).await.unwrap();
    assert!(
        transport
            .last_request
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .url
            .contains("/bot222222:OVERRIDE-TOKEN/sendMessage")
    );

    let msg_default = TelegramMessage::create("Two").to(1);
    client.send(&TelegramEnvelope::from(msg_default)).await.unwrap();
    assert!(
        transport
            .last_request
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .url
            .contains("/bot111111:DEFAULT-TOKEN/sendMessage")
    );
}

#[tokio::test]
async fn multipart_file_and_edit_media_send_multipart_content_type() {
    let token = BotToken::new("123456:SYNTHETIC-TEST-TOKEN").unwrap();
    let transport = ScriptedTransport::ok(200, br#"{"ok":true}"#.to_vec());
    let client = Client::new(Some(token), transport.clone());

    let file = TelegramFile::create("Doc")
        .to(12345)
        .document("hello bytes", Some("hello.txt"))
        .unwrap();
    client.send(&TelegramEnvelope::from(file)).await.unwrap();
    {
        let req = transport.last_request.lock().unwrap();
        let req = req.as_ref().unwrap();
        assert!(req.url.ends_with("/sendDocument"));
        assert!(req.headers[0].1.starts_with("multipart/form-data; boundary="));
    }

    client
        .edit_message_media_multipart(&[
            MultipartPart::text("media", r#"{"type":"photo","media":"attach://file0"}"#),
            MultipartPart::bytes("file0", b"binary".to_vec(), Some("photo.jpg".to_owned())),
        ])
        .await
        .unwrap();
    {
        let req = transport.last_request.lock().unwrap();
        let req = req.as_ref().unwrap();
        assert!(req.url.ends_with("/editMessageMedia"));
        assert!(req.headers[0].1.starts_with("multipart/form-data; boundary="));
    }
}

#[test]
fn redact_token_handles_edge_cases() {
    assert_eq!(redact_token("plain text", ""), "plain text");
    assert_eq!(
        redact_token("GET https://api.telegram.org/bot999:ABC/getMe", ""),
        "GET https://api.telegram.org/bot[redacted]/getMe"
    );
    let mut payload = Payload::new();
    payload.insert("k".to_owned(), json!("v"));
    assert_eq!(payload["k"], "v");
}
