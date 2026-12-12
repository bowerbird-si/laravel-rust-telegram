#![allow(clippy::unwrap_used, clippy::expect_used)]

//! End-to-end integration tests for the Laravel for Rust adapter against a real loopback `axum` server
//! and `conformance/fixtures/channel.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use laravel::Application;
use laravel::event::fake as event_fake;
use laravel::notification::{self, Notification, Receives, ToChannel};
use laravel_rust_telegram::{
    ChatId, NotificationFailed, Telegram, TelegramChannel, TelegramChat, TelegramConfig, TelegramEnvelope,
    TelegramFile, TelegramMediaGroup, TelegramMessage, TelegramRichMessageDraft, TelegramRoute,
    TelegramServiceProvider, TelegramUpdates, testing,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const SYNTHETIC_TOKEN: &str = "123456:SYNTHETIC-TEST-TOKEN";
const OVERRIDE_TOKEN: &str = "999999:OVERRIDE-TOKEN";

#[derive(Debug, Clone)]
struct RecordedRequest {
    bot_segment: String,
    method: String,
    content_type: String,
    body: Vec<u8>,
}

type MockResponse = (StatusCode, Vec<u8>);

#[derive(Clone, Default)]
struct MockServerState {
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    responses: Arc<Mutex<Vec<MockResponse>>>,
}
impl MockServerState {
    fn push_response(&self, status: StatusCode, body: impl Into<Vec<u8>>) {
        self.responses.lock().unwrap().push((status, body.into()));
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

async fn handle_telegram(
    State(state): State<MockServerState>,
    Path((bot_segment, method)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let content_type = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    state.requests.lock().unwrap().push(RecordedRequest {
        bot_segment,
        method,
        content_type,
        body: body.to_vec(),
    });

    let mut q = state.responses.lock().unwrap();
    if q.is_empty() {
        (
            StatusCode::OK,
            br#"{"ok":true,"result":{"message_id":10}}"#.to_vec(),
        )
    } else {
        q.remove(0)
    }
}

async fn spawn_mock_server() -> (String, MockServerState) {
    let state = MockServerState::default();
    let app = Router::new()
        .route("/{bot_segment}/{method}", post(handle_telegram))
        .with_state(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state)
}

fn parse_form(body: &[u8]) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(body)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn load_channel_fixtures() -> BTreeMap<String, Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/fixtures/channel.json");
    let raw = fs::read_to_string(path).unwrap();
    let root: Value = serde_json::from_str(&raw).unwrap();
    root["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_str().unwrap().to_owned(), c.clone()))
        .collect()
}

fn base_app(envs: &[(&str, &str)]) -> laravel::foundation::ApplicationBuilder {
    let mut env_pairs: Vec<(&str, &str)> = vec![("APP_ENV", "testing")];
    env_pairs.extend_from_slice(envs);
    Application::configure()
        .with_providers(|providers| {
            providers.add(TelegramServiceProvider::new());
        })
        .with_envs(env_pairs)
}

struct RoutedUser(i64);
impl Receives<TelegramChannel> for RoutedUser {
    fn route(&self) -> Option<TelegramRoute> {
        Some(TelegramRoute::chat(self.0))
    }
}

struct UnroutedUser;
impl Receives<TelegramChannel> for UnroutedUser {
    fn route(&self) -> Option<TelegramRoute> {
        Some(TelegramRoute::FromMessage)
    }
}

struct PlainStringNotif(&'static str);
impl Notification<RoutedUser> for PlainStringNotif {
    type Channels = TelegramChannel;
}
impl ToChannel<TelegramChannel, RoutedUser> for PlainStringNotif {
    fn message(&self, _: &RoutedUser) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(self.0)
    }
}

struct EnvelopeNotif(TelegramEnvelope);
impl Notification<RoutedUser> for EnvelopeNotif {
    type Channels = TelegramChannel;
}
impl ToChannel<TelegramChannel, RoutedUser> for EnvelopeNotif {
    fn message(&self, _: &RoutedUser) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(self.0.clone())
    }
}
impl Notification<UnroutedUser> for EnvelopeNotif {
    type Channels = TelegramChannel;
}
impl ToChannel<TelegramChannel, UnroutedUser> for EnvelopeNotif {
    fn message(&self, _: &UnroutedUser) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(self.0.clone())
    }
}
impl Notification<TelegramChat> for EnvelopeNotif {
    type Channels = TelegramChannel;
}
impl ToChannel<TelegramChannel, TelegramChat> for EnvelopeNotif {
    fn message(&self, _: &TelegramChat) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(self.0.clone())
    }
}

#[tokio::test]
async fn channel_conformance_matches_php_fixtures() {
    let fixtures = load_channel_fixtures();
    let (base_uri, server) = spawn_mock_server().await;

    let app = base_app(&[
        ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN),
        ("TELEGRAM_BASE_URI", &base_uri),
    ])
    .try_create()
    .unwrap();
    app.boot().await.unwrap();

    app.scope(async || {
        let events = event_fake();
        // 1. Plain string + routed recipient
        let c1 = &fixtures["channel:plain-string-and-route"];
        notification::to(&RoutedUser(67890))
            .send(PlainStringNotif("Hello from a plain string!"))
            .await
            .unwrap();
        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].bot_segment, format!("bot{SYNTHETIC_TOKEN}"));
        assert_eq!(reqs[0].method, "sendMessage");
        let form = parse_form(&reqs[0].body);
        for (k, v) in c1["request"]["form"].as_object().unwrap() {
            assert_eq!(form.get(k).map(String::as_str), v.as_str());
        }

        // 2. sendWhen(false) skips sending
        notification::to(&RoutedUser(67890))
            .send(EnvelopeNotif(
                TelegramMessage::create("Skipped")
                    .to(12345)
                    .send_when(false)
                    .into(),
            ))
            .await
            .unwrap();
        assert_eq!(server.requests().len(), 1);

        // 3. No recipient skips sending
        notification::to(&UnroutedUser)
            .send(EnvelopeNotif(TelegramMessage::create("Orphan").into()))
            .await
            .unwrap();
        assert_eq!(server.requests().len(), 1);

        // 4. Per-message token override
        notification::to(&RoutedUser(67890))
            .send(EnvelopeNotif(
                TelegramMessage::create("Custom bot")
                    .to(12345)
                    .token(OVERRIDE_TOKEN)
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();
        let reqs = server.requests();
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[1].bot_segment, format!("bot{OVERRIDE_TOKEN}"));
        assert_eq!(parse_form(&reqs[1].body)["chat_id"], "12345");

        // 5. Failure dispatches NotificationFailed and rethrows
        let c5 = &fixtures["channel:failure-dispatches-event-and-rethrows"];
        server.push_response(
            StatusCode::BAD_REQUEST,
            br#"{"ok":false,"description":"chat not found"}"#.to_vec(),
        );
        let err = notification::to(&RoutedUser(67890))
            .send(EnvelopeNotif(TelegramMessage::create("Boom").to(12345).into()))
            .await
            .unwrap_err();
        assert!(
            err.to_string()
                .contains(c5["outcome"]["message"].as_str().unwrap()),
            "unexpected error: {err}"
        );
        let captured = events.dispatched::<NotificationFailed>();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].to, Some(ChatId::Id(12345)));
        assert_eq!(captured[0].method, "sendMessage");
        assert_eq!(captured[0].status_code(), Some(400));
        assert_eq!(
            serde_json::to_value(&captured[0].request).unwrap(),
            c5["events"][0]["request"]
        );
        assert_eq!(
            captured[0].error.to_string(),
            c5["events"][0]["exception_message"].as_str().unwrap()
        );
    })
    .await;
}

#[tokio::test]
async fn multipart_uploads_updates_draft_finalize_and_anonymous_chat_work_over_http() {
    let (base_uri, server) = spawn_mock_server().await;
    let app = base_app(&[
        ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN),
        ("TELEGRAM_BASE_URI", &base_uri),
    ])
    .try_create()
    .unwrap();
    app.boot().await.unwrap();
    app.scope(async || {
        // Anonymous TelegramChat notifiable
        notification::to(&TelegramChat::new("@alerts_channel"))
            .send(EnvelopeNotif(TelegramMessage::create("Hello channel").into()))
            .await
            .unwrap();

        let telegram = (*laravel::resolve::<Telegram>().await.unwrap()).clone();

        // Multipart file upload
        let file = TelegramFile::create("Invoice")
            .to(12345)
            .document("PDF-DATA", Some("invoice.pdf"))
            .unwrap();
        telegram.send(file).await.unwrap();

        // Multipart media group
        let group = TelegramMediaGroup::create()
            .to(12345)
            .photo("IMG-DATA", Some("Snap"), Some("snap.jpg"))
            .unwrap();
        telegram.send(group).await.unwrap();

        // getUpdates
        server.push_response(
            StatusCode::OK,
            br#"{"ok":true,"result":[{"update_id":42}]}"#.to_vec(),
        );
        let updates = telegram
            .updates(&TelegramUpdates::create().limit(5).latest())
            .await
            .unwrap();
        assert_eq!(updates["result"][0]["update_id"], 42);

        // RichMessageDraft send + finalize
        let draft = TelegramRichMessageDraft::create("Streaming")
            .to(12345)
            .draft_id(7)
            .unwrap()
            .can_stop(true);
        telegram.send(draft.clone()).await.unwrap();
        telegram.finalize_draft(&draft).await.unwrap();

        let reqs = server.requests();
        assert_eq!(reqs.len(), 6);
        assert_eq!(reqs[0].method, "sendMessage");
        assert_eq!(parse_form(&reqs[0].body)["chat_id"], "@alerts_channel");
        assert_eq!(reqs[1].method, "sendDocument");
        assert!(reqs[1].content_type.starts_with("multipart/form-data; boundary="));
        assert!(String::from_utf8_lossy(&reqs[1].body).contains("filename=\"invoice.pdf\""));
        assert_eq!(reqs[2].method, "sendMediaGroup");
        assert!(reqs[2].content_type.starts_with("multipart/form-data; boundary="));
        assert_eq!(reqs[3].method, "getUpdates");
        assert_eq!(parse_form(&reqs[3].body)["offset"], "-1");
        assert_eq!(reqs[4].method, "sendRichMessageDraft");
        assert_eq!(reqs[5].method, "sendRichMessage");
        assert!(!parse_form(&reqs[5].body).contains_key("draft_id"));
    })
    .await;
}

#[tokio::test]
async fn provider_validates_config_production_token_and_redacts_secrets() {
    // Non-production boots without token; sending reports missing token.
    let dev_app = base_app(&[]).try_create().unwrap();
    dev_app.boot().await.unwrap();
    dev_app
        .scope(async || {
            let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
            let err = tg.send(TelegramMessage::create("Hi").to(1)).await.unwrap_err();
            assert!(err.to_string().contains("bot token"), "{err}");
        })
        .await;

    // Production refuses to boot without token.
    let prod_missing = Application::configure()
        .with_providers(|p| {
            p.add(TelegramServiceProvider::new());
        })
        .with_envs([("APP_ENV", "production")])
        .try_create()
        .unwrap();
    let boot_err = prod_missing.boot().await.expect_err("must fail boot");
    assert!(boot_err.to_string().contains("TELEGRAM_BOT_TOKEN"), "{boot_err}");

    // Production boots with valid token, and Debug never reveals the secret.
    let prod_ok = Application::configure()
        .with_providers(|p| {
            p.add(TelegramServiceProvider::new());
        })
        .with_envs([("APP_ENV", "production"), ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN)])
        .try_create()
        .unwrap();
    prod_ok.boot().await.unwrap();
    prod_ok
        .scope(async || {
            let cfg_dbg = format!("{:?}", *laravel::config().section::<TelegramConfig>());
            assert!(
                !cfg_dbg.contains(SYNTHETIC_TOKEN),
                "leaked in config Debug: {cfg_dbg}"
            );
            let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
            let svc_dbg = format!("{tg:?}");
            assert!(
                !svc_dbg.contains(SYNTHETIC_TOKEN),
                "leaked in service Debug: {svc_dbg}"
            );
        })
        .await;

    // Invalid base URI or invalid token stops boot without leaking the bad secret.
    for (k, v) in [
        ("TELEGRAM_BASE_URI", "http://api.telegram.org"),
        ("TELEGRAM_BASE_URI", "http://localhost:8080"),
        ("TELEGRAM_BOT_TOKEN", "123:SECRET/traversal"),
        ("TELEGRAM_TIMEOUT", "0"),
    ] {
        let bad = base_app(&[(k, v)]).try_create().unwrap();
        let err = bad.boot().await.expect_err("must reject invalid config");
        let msg = err.to_string();
        assert!(!msg.contains("SECRET"), "leaked secret in boot error: {msg}");
    }
}

#[tokio::test]
async fn testing_fake_records_messages_simulates_failures_and_guards_environment() {
    let app = base_app(&[]).try_create().unwrap();
    app.boot().await.unwrap();
    app.scope(async || {
        let fake = testing::fake().await.unwrap();
        fake.assert_nothing_sent();

        notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(
                TelegramMessage::create("First\nSecond")
                    .chunk(7)
                    .token(OVERRIDE_TOKEN)
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();

        fake.assert_sent_times(1);
        fake.assert_sent_to(12345, |m| {
            m.method == "sendMessage"
                && m.used_token_override
                && m.chunks.as_deref() == Some(&["First".to_owned(), "Second".to_owned()][..])
        });

        // Scripted failure
        fake.fail_next(testing::Failure::bot_blocked());
        let err = notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(TelegramMessage::create("Blocked").into()))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("403"), "{err}");

        // Fake getUpdates
        fake.respond_updates(json!({"ok": true, "result": [{"update_id": 9}]}));
        let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
        let up = tg.updates(&TelegramUpdates::create().latest()).await.unwrap();
        assert_eq!(up["result"][0]["update_id"], 9);

        fake.reset().assert_nothing_sent();
        testing::restore().await.unwrap();
    })
    .await;

    // Outside testing env, testing::fake() refuses!
    let prod = Application::configure()
        .with_providers(|p| {
            p.add(TelegramServiceProvider::new());
        })
        .with_envs([("APP_ENV", "production"), ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN)])
        .try_create()
        .unwrap();
    prod.boot().await.unwrap();
    prod.scope(async || {
        let err = testing::fake().await.unwrap_err();
        assert!(err.to_string().contains("APP_ENV=testing"), "{err}");
    })
    .await;
}

#[tokio::test]
async fn transport_rejects_redirects_and_oversized_responses() {
    let (base_uri, server) = spawn_mock_server().await;
    let app = base_app(&[
        ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN),
        ("TELEGRAM_BASE_URI", &base_uri),
    ])
    .try_create()
    .unwrap();
    app.boot().await.unwrap();
    app.scope(async || {
        let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();

        server.push_response(StatusCode::FOUND, Vec::new());
        let err = tg.send(TelegramMessage::create("Hi").to(1)).await.unwrap_err();
        assert!(err.to_string().contains("302"), "{err}");

        server.push_response(
            StatusCode::OK,
            vec![b'x'; laravel_rust_telegram::MAX_RESPONSE_BYTES + 10],
        );
        let err = tg.send(TelegramMessage::create("Hi").to(1)).await.unwrap_err();
        assert!(err.to_string().contains("limit"), "{err}");
    })
    .await;
}

#[tokio::test]
async fn laravel_notification_fake_never_discloses_per_message_token() {
    let app = base_app(&[]).try_create().unwrap();
    app.boot().await.unwrap();

    app.scope(async || {
        let notif_fake = laravel::notification::fake();
        let secret = "999999:SYNTHETIC-NEVER-PRINT-ME";
        notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(
                TelegramMessage::create("Secret test")
                    .token(secret)
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();

        let fake_dbg = format!("{notif_fake:?}");
        assert!(
            !fake_dbg.contains(secret),
            "NotificationFake Debug leaked token: {fake_dbg}"
        );
        assert!(
            !fake_dbg.contains("SYNTHETIC-NEVER-PRINT-ME"),
            "NotificationFake Debug leaked token: {fake_dbg}"
        );
    })
    .await;
}

#[tokio::test]
async fn named_bots_blank_primary_fallback_and_transport_origin_enforcement() {
    let (base_uri, server) = spawn_mock_server().await;
    let (redirect_uri, redirect_server) = spawn_mock_server().await;

    // Blank TELEGRAM_BOT_TOKEN falls back to TELEGRAM_TOKEN and boots in production.
    let app = Application::configure()
        .with_providers(|p| {
            p.add(TelegramServiceProvider::new());
        })
        .with_config(|config, _env| {
            config
                .section_mut::<TelegramConfig>()
                .bot("billing", OVERRIDE_TOKEN);
        })
        .with_envs([
            ("APP_ENV", "production"),
            ("TELEGRAM_BOT_TOKEN", "   "),
            ("TELEGRAM_TOKEN", SYNTHETIC_TOKEN),
            ("TELEGRAM_BASE_URI", &base_uri),
        ])
        .try_create()
        .unwrap();
    app.boot().await.unwrap();

    app.scope(async || {
        let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
        // Named bot send works even after JSON serialization round-trip (queued path).
        let env: TelegramEnvelope = TelegramMessage::create("Bill").to(12345).bot("billing").into();
        let queued_roundtrip: TelegramEnvelope =
            serde_json::from_str(&serde_json::to_string(&env).unwrap()).unwrap();
        tg.send(queued_roundtrip).await.unwrap();

        let reqs = server.requests();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].bot_segment, format!("bot{OVERRIDE_TOKEN}"));

        // Direct TelegramTransport::send rejects mismatched origin / non-loopback plain HTTP.
        let cfg = laravel::config().section::<TelegramConfig>().clone();
        let ep = cfg.endpoint().unwrap();
        let transport = laravel_rust_telegram::TelegramTransport::new(&cfg, &ep).unwrap();
        let bad_req = laravel_rust_telegram::HttpRequest {
            url: format!("{redirect_uri}/bot{SYNTHETIC_TOKEN}/sendMessage"),
            headers: Vec::new(),
            body: Vec::new(),
        };
        let err = laravel_rust_telegram::Transport::send(&transport, bad_req)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("configured Telegram endpoint"), "{err}");
        assert!(redirect_server.requests().is_empty());
    })
    .await;
}

#[tokio::test]
async fn redirect_with_location_header_does_not_hit_target_server() {
    let (target_uri, target_state) = spawn_mock_server().await;
    let location = format!("{target_uri}/botLEAK/sendMessage");

    let redirect_app = Router::new().route(
        "/{bot_segment}/{method}",
        post(move || {
            let loc = location.clone();
            async move { (StatusCode::FOUND, [("location", loc)], Vec::<u8>::new()) }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, redirect_app).await;
    });

    let app = base_app(&[
        ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN),
        ("TELEGRAM_BASE_URI", &format!("http://{addr}")),
    ])
    .try_create()
    .unwrap();
    app.boot().await.unwrap();

    app.scope(async || {
        let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
        let err = tg.send(TelegramMessage::create("Hi").to(1)).await.unwrap_err();
        assert!(err.to_string().contains("302"), "{err}");
        assert!(target_state.requests().is_empty());
    })
    .await;
}

#[tokio::test]
async fn draft_skip_failure_event_empty_chat_and_fake_shapes_match_contract() {
    let (base_uri, server) = spawn_mock_server().await;
    let app = base_app(&[
        ("TELEGRAM_BOT_TOKEN", SYNTHETIC_TOKEN),
        ("TELEGRAM_BASE_URI", &base_uri),
    ])
    .try_create()
    .unwrap();
    app.boot().await.unwrap();

    app.scope(async || {
        let events = event_fake();

        // Draft without draft_id skipped when send_when(false) or unaddressed FromMessage
        notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(
                TelegramRichMessageDraft::create("Skip").send_when(false).into(),
            ))
            .await
            .unwrap();
        notification::to(&UnroutedUser)
            .send(EnvelopeNotif(TelegramRichMessageDraft::create("NoChat").into()))
            .await
            .unwrap();
        assert!(events.dispatched::<NotificationFailed>().is_empty());

        // Addressed draft without draft_id fails AND dispatches NotificationFailed
        let err = notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(TelegramRichMessageDraft::create("Missing").into()))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("draftId"), "{err}");
        assert_eq!(events.dispatched::<NotificationFailed>().len(), 1);

        // HTTP 200 with ok:false fails and dispatches NotificationFailed
        server.push_response(
            StatusCode::OK,
            br#"{"ok":false,"error_code":400,"description":"Bad Request: chat_id is empty"}"#.to_vec(),
        );
        let err = notification::to(&UnroutedUser)
            .send(EnvelopeNotif(TelegramMessage::create("Empty chat").to("").into()))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("200"), "{err}");
        assert_eq!(server.requests().len(), 1);
        let failed_so_far = events.dispatched::<NotificationFailed>();
        assert_eq!(failed_so_far.len(), 2);
        assert_eq!(failed_so_far[1].status_code(), Some(200));

        // Fake returns result: true for drafts and preserves retry_after on rate_limited
        let fake = testing::fake().await.unwrap();
        let tg = (*laravel::resolve::<Telegram>().await.unwrap()).clone();
        let draft_out = tg
            .send(
                TelegramRichMessageDraft::create("Stream")
                    .to(12345)
                    .draft_id(1)
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(draft_out.as_single().unwrap()["result"], json!(true));

        fake.fail_next(testing::Failure::rate_limited(25));
        let err = notification::to(&RoutedUser(12345))
            .send(EnvelopeNotif(TelegramMessage::create("Limited").into()))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("429"), "{err}");
        let failed = events.dispatched::<NotificationFailed>();
        assert!(matches!(
            failed.last().unwrap().error,
            laravel_rust_telegram::Error::Api {
                status: 429,
                retry_after: Some(25),
                ..
            }
        ));
    })
    .await;
}
