#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Security, validation, redaction, and edge-case tests for `laravel-rust-telegram-core`.

use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Wake};
use std::time::Duration;

use laravel_rust_telegram_core::{
    BotToken, Client, Endpoint, Error, HttpRequest, HttpResponse, MAX_RESPONSE_BYTES, MultipartPart, Payload,
    Sleeper, StdSleeper, TelegramEnvelope, TelegramFile, TelegramMessage, TelegramRichMessageDraft,
    Transport, TransportError, WITHHELD_DESCRIPTION, is_loopback_endpoint, is_valid_url, parse_retry_after,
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

#[test]
fn endpoint_and_client_debug_hide_custom_paths_and_reject_bot_segments() {
    let ep = Endpoint::parse("https://proxy.example.com:8443/secret/prefix///").unwrap();
    assert_eq!(ep.as_str(), "https://proxy.example.com:8443/secret/prefix");
    let ep_dbg = format!("{ep:?}");
    assert!(ep_dbg.contains("https://proxy.example.com:8443"), "{ep_dbg}");
    assert!(
        !ep_dbg.contains("secret"),
        "Endpoint Debug leaked custom path: {ep_dbg}"
    );

    let client = Client::new(None, ScriptedTransport::ok(200, b"{}".to_vec())).with_endpoint(ep);
    let client_dbg = format!("{client:?}");
    assert!(
        !client_dbg.contains("secret"),
        "Client Debug leaked custom path: {client_dbg}"
    );

    for bad in [
        "https://api.telegram.org/bot123456:SECRET",
        "https://api.telegram.org/BOT123:SECRET/sub",
        "https://api.telegram.org ",
        "https:api.telegram.org",
    ] {
        assert!(
            Endpoint::parse(bad).is_err(),
            "expected Endpoint::parse to reject `{bad}`"
        );
    }

    assert!(!is_valid_url("https:example.com"));
    assert!(!is_valid_url("https://example.com/a b"));
    assert!(!is_valid_url("https://example.com/a "));
    assert!(is_valid_url("https://example.com/a%20b"));
}

#[tokio::test]
async fn http_200_ok_false_and_non_object_json_return_errors() {
    let token = BotToken::new("123456:SYNTHETIC-TEST-TOKEN").unwrap();

    let ok_false = Client::new(
        Some(token.clone()),
        ScriptedTransport::ok(
            200,
            br#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#.to_vec(),
        ),
    );
    let err = ok_false.send_message(&Payload::new()).await.unwrap_err();
    assert!(matches!(err, Error::Api { status: 200, .. }), "{err:?}");

    let scalar = Client::new(Some(token), ScriptedTransport::ok(200, b"123".to_vec()));
    let err = scalar.send_message(&Payload::new()).await.unwrap_err();
    assert!(matches!(err, Error::InvalidResponse(_)), "{err:?}");
}

#[test]
fn oversized_retry_after_fails_fast_instead_of_defaulting_to_one() {
    for body in [
        br#"{"ok":false,"parameters":{"retry_after":10000000000000000000}}"#.as_slice(),
        br#"{"ok":false,"parameters":{"retry_after":99999999999999999999999999}}"#.as_slice(),
    ] {
        let resp = HttpResponse {
            status: 429,
            headers: Vec::new(),
            body: body.to_vec(),
        };
        assert_eq!(parse_retry_after(&resp), None);
    }
}

#[tokio::test]
async fn peer_error_with_partial_or_encoded_token_is_withheld() {
    let secret = "123456:SYNTHETIC-SECRET-TOKEN";
    let token = BotToken::new(secret).unwrap();

    for desc in [
        "failed on SYNTHETIC-SECRET-TOKEN",
        "failed on 123456:%53YNTHETIC-SECRET-TOKEN",
        "other 987654:ANOTHER-BOT-TOKEN-XYZ",
    ] {
        let body = format!(r#"{{"ok":false,"description":"{desc}"}}"#);
        let client = Client::new(Some(token.clone()), ScriptedTransport::ok(400, body.into_bytes()));
        let err = client.send_message(&Payload::new()).await.unwrap_err();
        let text = err.to_string();
        assert!(text.contains(WITHHELD_DESCRIPTION), "{text}");
        assert!(!text.contains("SYNTHETIC-SECRET-TOKEN"), "{text}");
        assert!(!text.contains("ANOTHER-BOT-TOKEN"), "{text}");
    }
}

#[tokio::test]
async fn serialized_envelope_strips_raw_token_and_fails_closed() {
    let secret = "123456:SYNTHETIC-SECRET-TOKEN";
    let envelope: TelegramEnvelope = TelegramMessage::create("Hi")
        .to(12345)
        .token(secret)
        .unwrap()
        .into();
    let serialized = serde_json::to_string(&envelope).unwrap();
    assert!(!serialized.contains(secret), "token leaked in JSON: {serialized}");
    assert!(!serialized.contains("SYNTHETIC-SECRET-TOKEN"));

    let roundtripped: TelegramEnvelope = serde_json::from_str(&serialized).unwrap();
    assert!(roundtripped.token_was_omitted_on_serialize());
    let client = Client::new(
        Some(BotToken::new("111111:DEFAULT-TOKEN").unwrap()),
        ScriptedTransport::ok(200, br#"{"ok":true}"#.to_vec()),
    );
    let err = client.send(&roundtripped).await.unwrap_err();
    assert!(matches!(err, Error::InvalidToken(_)), "{err:?}");
}

#[tokio::test]
async fn zero_draft_id_from_options_or_deserialization_and_getters_match_contract() {
    let msg = TelegramMessage::create("hello");
    assert_eq!(msg.get_payload_value("text"), Some(&json!("hello")));
    assert_eq!(msg.get_payload_value("chat_id"), None);

    let mut opts = Payload::new();
    opts.insert("chat_id".to_owned(), serde_json::Value::Null);
    let msg_null = TelegramMessage::create("hello").options(opts);
    assert_eq!(
        msg_null.get_payload_value("chat_id"),
        Some(&serde_json::Value::Null)
    );
    assert!(msg_null.to_not_given());

    let mut bad_draft_opts = Payload::new();
    bad_draft_opts.insert("draft_id".to_owned(), json!(0));
    let bad_draft = TelegramRichMessageDraft::create("Hi")
        .to(12345)
        .map_rich_message(|m| m.options(bad_draft_opts));
    assert!(matches!(
        bad_draft.checked_draft_payload(),
        Err(Error::InvalidRichMessageDraftId(0))
    ));
    let env = TelegramEnvelope::from(bad_draft);
    assert!(matches!(env.validate(), Err(Error::InvalidRichMessageDraftId(0))));

    let encoded = serde_json::to_string(&env).unwrap();
    let decoded: TelegramEnvelope = serde_json::from_str(&encoded).unwrap();
    let transport = ScriptedTransport::ok(200, br#"{"ok":true,"result":true}"#.to_vec());
    let client = Client::new(
        Some(BotToken::new("111111:DEFAULT-TOKEN").unwrap()),
        transport.clone(),
    );
    assert!(matches!(
        client.send(&decoded).await,
        Err(Error::InvalidRichMessageDraftId(0))
    ));
    assert!(transport.last_request.lock().unwrap().is_none());
}

#[test]
fn std_sleeper_yields_and_wakes_the_executor() {
    struct NotifyExecutor(mpsc::Sender<()>);

    impl Wake for NotifyExecutor {
        fn wake(self: Arc<Self>) {
            let _ = self.0.send(());
        }
    }

    let (wake_tx, wake_rx) = mpsc::channel();
    let waker = Arc::new(NotifyExecutor(wake_tx)).into();
    let mut cx = Context::from_waker(&waker);

    let mut sleep = StdSleeper.sleep(Duration::from_millis(250));
    assert!(sleep.as_mut().poll(&mut cx).is_pending());
    // Poll again only after the timer notifies the executor.
    wake_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(sleep.as_mut().poll(&mut cx).is_ready());
}

#[tokio::test]
async fn concurrent_sends_preserve_per_message_token_overrides() {
    #[derive(Clone, Default)]
    struct RecordingTransport {
        urls: Arc<Mutex<Vec<String>>>,
    }
    impl Transport for RecordingTransport {
        async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
            tokio::task::yield_now().await;
            self.urls.lock().unwrap().push(request.url);
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: br#"{"ok":true}"#.to_vec(),
            })
        }
    }

    let transport = RecordingTransport::default();
    let client = Arc::new(Client::new(
        Some(BotToken::new("111111:DEFAULT-TOKEN").unwrap()),
        transport.clone(),
    ));

    let m1 = TelegramEnvelope::from(
        TelegramMessage::create("A")
            .to(1)
            .token("222222:BOT-ALPHA")
            .unwrap(),
    );
    let m2 = TelegramEnvelope::from(
        TelegramMessage::create("B")
            .to(2)
            .token("333333:BOT-BETA")
            .unwrap(),
    );
    let m3 = TelegramEnvelope::from(TelegramMessage::create("C").to(3));

    let (r1, r2, r3) = tokio::join!(client.send(&m1), client.send(&m2), client.send(&m3));
    r1.unwrap();
    r2.unwrap();
    r3.unwrap();

    let urls = transport.urls.lock().unwrap();
    assert!(
        urls.iter()
            .any(|u| u.contains("/bot222222:BOT-ALPHA/sendMessage"))
    );
    assert!(urls.iter().any(|u| u.contains("/bot333333:BOT-BETA/sendMessage")));
    assert!(
        urls.iter()
            .any(|u| u.contains("/bot111111:DEFAULT-TOKEN/sendMessage"))
    );
}

#[test]
fn unicode_token_sanitizers_legacy_token_deser_and_extra_edge_cases() {
    // Unicode token must never panic in sanitizers, and interior fragments are withheld.
    let safe = laravel_rust_telegram_core::sanitize_peer_description("chat not found", "aaaaaébbbbbb");
    assert_eq!(safe, "chat not found");
    let withheld = laravel_rust_telegram_core::sanitize_peer_description(
        "leaked interior THETIC fragment",
        "123456:SYNTHETIC-TOKEN",
    );
    assert_eq!(withheld, WITHHELD_DESCRIPTION);

    // Case-insensitive parse_mode escaping
    let escaped = TelegramMessage::create("")
        .parse_mode("markdownv2")
        .escaped_line("a_b! \\x");
    assert_eq!(escaped.text(), "a\\_b\\! \\\\x\n");

    // Malformed URLs & percent-encoded /bot segment rejected
    assert!(Endpoint::parse("https:///example.com").is_err());
    assert!(Endpoint::parse("https://example.com/\u{00A0}x").is_err());
    assert!(Endpoint::parse("https://example.com/%62ot123").is_err());
    assert!(!is_valid_url("https:///example.com"));
    assert!(!is_valid_url("https://example.com/\u{00A0}x"));

    // HttpRequest Debug hides custom base path
    let req = HttpRequest {
        url: "https://proxy.example.com/secret-prefix/bot123:ABC/sendMessage".to_owned(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    let dbg = format!("{req:?}");
    assert!(!dbg.contains("secret-prefix"), "{dbg}");
    assert!(!dbg.contains("123:ABC"), "{dbg}");

    // Endpoint::matches_request_url blocks traversal and missing method
    let ep = Endpoint::parse("https://proxy.example.com/prefix").unwrap();
    assert!(ep.matches_request_url("https://proxy.example.com/prefix/bot123:ABC/sendMessage"));
    assert!(!ep.matches_request_url("https://proxy.example.com/prefix/bot123:ABC"));
    assert!(!ep.matches_request_url("https://proxy.example.com/prefix/bot123:ABC/../../other"));

    // Legacy serialized `token` field fails closed on deserialization
    let legacy_json = r#"{"Message":{"shared":{"payload":{"text":"Hi","chat_id":1},"keyboards":[],"buttons":[],"ephemeral_parameters":{},"reply_markup":{},"force_reply":null,"token":"999999:LEGACY-SECRET","send_condition":null},"chunk_size":0}}"#;
    let legacy_env: TelegramEnvelope = serde_json::from_str(legacy_json).unwrap();
    assert!(legacy_env.token_was_omitted_on_serialize());
    assert!(matches!(legacy_env.validate(), Err(Error::InvalidToken(_))));

    // Overflowing retry_after (1e400 causes JSON parse failure) fails fast
    let overflow_resp = HttpResponse {
        status: 429,
        headers: Vec::new(),
        body: br#"{"ok":false,"parameters":{"retry_after":1e400}}"#.to_vec(),
    };
    assert_eq!(parse_retry_after(&overflow_resp), None);

    // Multipart flattens nested options and maps xlsx MIME
    let mut p = Payload::new();
    p.insert("custom".to_owned(), json!({"flag": 1}));
    let parts = laravel_rust_telegram_core::payload_to_multipart(&p);
    assert_eq!(parts[0].name, "custom[flag]");
    assert_eq!(String::from_utf8_lossy(parts[0].as_bytes()), "1");
    let (_, body) = laravel_rust_telegram_core::encode_multipart(&[MultipartPart::bytes(
        "document",
        b"PK".to_vec(),
        Some("report.xlsx".to_owned()),
    )]);
    assert!(
        String::from_utf8_lossy(&body)
            .contains("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
}
