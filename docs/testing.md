# Testing

Intercept Telegram notifications in tests with `testing::fake()`, assert recorded payloads and failures, or run end-to-end HTTP tests against a local loopback mock server.

## Using `testing::fake()`

Install the fake inside an `APP_ENV=testing` application scope. It requires no `TELEGRAM_BOT_TOKEN` and performs no network I/O.

```rust
use laravel::notification;
use laravel_rust_telegram::testing::{self, Failure};
use laravel_rust_telegram::{TelegramChat, TelegramMessage};

async fn verify_sending() -> laravel::Result<()> {
    let fake = testing::fake().await?;
    fake.assert_nothing_sent();

    let telegram = (*laravel::resolve::<laravel_rust_telegram::Telegram>().await?).clone();
    telegram
        .send(TelegramMessage::create("Hello test").to(12345))
        .await?;

    fake.assert_sent_times(1);
    fake.assert_sent_to(12345, |m| {
        m.method == "sendMessage" && m.payload["text"] == "Hello test"
    });

    // Queue a simulated Telegram API failure for the next send.
    fake.fail_next(Failure::bot_blocked());
    let err = telegram
        .send(TelegramMessage::create("Will fail").to(12345))
        .await
        .expect_err("expected simulated 403");
    assert!(err.to_string().contains("403"));

    fake.reset().assert_nothing_sent();
    testing::restore().await?;
    Ok(())
}
```

### Environment guard

`testing::fake()` refuses to install whenever `APP_ENV` is not `testing`. Attempting to call it in `local`, `staging`, or `production` returns an error so production code can never silently drop Telegram alerts.

## Testing `getUpdates`

Provide a canned JSON payload for `Telegram::updates`:

```rust
use laravel_rust_telegram::{Telegram, TelegramUpdates, testing};
use serde_json::json;

async fn verify_updates() -> laravel::Result<()> {
    let fake = testing::fake().await?;
    fake.respond_updates(json!({ "ok": true, "result": [{ "update_id": 101 }] }));

    let telegram = (*laravel::resolve::<Telegram>().await?).clone();
    let updates = telegram.updates(&TelegramUpdates::create().latest()).await?;
    assert_eq!(updates["result"][0]["update_id"], 101);
    Ok(())
}
```

## Testing against a local mock HTTP server

Point `TELEGRAM_BASE_URI` at an `http://127.0.0.1:<port>` or `http://[::1]:<port>` server (for example with `axum`) and use a synthetic token such as `123456:SYNTHETIC-TEST-TOKEN`. `TelegramTransport` sends loopback HTTP requests directly without proxies so ambient `HTTP_PROXY` variables cannot interfere. Never use real bot tokens or call `https://api.telegram.org` in tests.
