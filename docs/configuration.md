# Configuration

Configure the Telegram bot token, Bot API base URI, and HTTP timeouts through environment variables or `TelegramConfig`.

## Environment variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `TELEGRAM_BOT_TOKEN` | none | Bot token from BotFather. Read raw and redacted from `Debug` and errors. |
| `TELEGRAM_TOKEN` | none | Fallback variable checked when `TELEGRAM_BOT_TOKEN` is unset or blank. |
| `TELEGRAM_BASE_URI` | `https://api.telegram.org` | Custom Bot API server URI. Must be `https://`, or `http://` on numeric loopback (`127.0.0.1` or `[::1]`). |
| `TELEGRAM_TIMEOUT` | `30` | Whole-request HTTP timeout in seconds (must be greater than zero). |
| `TELEGRAM_CONNECT_TIMEOUT` | `10` | TCP connection timeout in seconds (must be greater than zero). |

## Code configuration

Override settings programmatically in your application bootstrap:

```rust
use std::time::Duration;

use laravel::Application;
use laravel_rust_telegram::{TelegramConfig, TelegramServiceProvider};

let _builder = Application::configure()
    .with_providers(|providers| {
        providers.add(TelegramServiceProvider::new());
    })
    .with_config(|config, _env| {
        let tg = config.section_mut::<TelegramConfig>();
        tg.timeout = Duration::from_secs(15).into();
        tg.connect_timeout = Duration::from_secs(5).into();
    });
```

## Boot-time validation

`TelegramServiceProvider::boot` checks `TelegramConfig::validate()` in every environment:

- Invalid `TELEGRAM_BASE_URI` (non-HTTPS, `http://localhost`, userinfo, query string, or fragment) stops boot immediately.
- Zero `TELEGRAM_TIMEOUT` or `TELEGRAM_CONNECT_TIMEOUT` stops boot immediately.
- Malformed `TELEGRAM_BOT_TOKEN` (whitespace, control characters, path separators, or over 256 bytes) stops boot immediately without echoing the token.
- Missing `TELEGRAM_BOT_TOKEN` stops boot when `APP_ENV=production`. In local and testing environments the app boots without a token and returns `Error::MissingToken` only if code attempts to send without a fake or per-message override.

## Multiple bots and per-message overrides

For synchronous or direct sends, attach `.token(...)` on a builder:

```rust
use laravel_rust_telegram::TelegramMessage;

let msg = TelegramMessage::create("Secondary bot alert")
    .to(12345)
    .token("999999:SYNTHETIC-OVERRIDE")?;
```

The override applies only to that send and never mutates the shared `Telegram` client. Raw per-message tokens are never serialized so they cannot appear in `laravel::notification::fake()` diagnostics. For queued multi-bot notifications, register named bots on `TelegramConfig` and select them with `.bot("billing")`:

```rust
use laravel::Application;
use laravel_rust_telegram::{TelegramConfig, TelegramMessage, TelegramServiceProvider};

let _builder = Application::configure()
    .with_providers(|p| { p.add(TelegramServiceProvider::new()); })
    .with_config(|config, _env| {
        config.section_mut::<TelegramConfig>().bot("billing", "999999:SYNTHETIC-BILLING");
    });

let _msg = TelegramMessage::create("Invoice paid").to(12345).bot("billing");
```
