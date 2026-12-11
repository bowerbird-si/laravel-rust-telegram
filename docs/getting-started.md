# Getting started

Install `laravel-rust-telegram`, register `TelegramServiceProvider`, configure your bot token, and send a notification in five minutes.

## Prerequisites

- Rust 1.99 or newer (edition 2024).
- A Laravel for Rust 0.3 application (or use `laravel-rust-telegram-core` standalone without a framework).
- A Telegram bot token from [@BotFather](https://t.me/BotFather).

## Install

Add the crate to `Cargo.toml`:

```toml
[dependencies]
laravel-rust-telegram = { git = "https://github.com/bowerbird-si/laravel-rust-telegram" }
serde_json = "1"
```

To use only the builders and transport-agnostic client without Laravel for Rust:

```toml
[dependencies]
laravel-rust-telegram-core = { git = "https://github.com/bowerbird-si/laravel-rust-telegram" }
```

## Register the service provider

Add `TelegramServiceProvider` to your application bootstrap and set `TELEGRAM_BOT_TOKEN` in your environment:

```rust
use laravel::Application;
use laravel_rust_telegram::TelegramServiceProvider;

let _builder = Application::configure().with_providers(|providers| {
    providers.add(TelegramServiceProvider::new());
});
```

```shellscript
export TELEGRAM_BOT_TOKEN="123456:SYNTHETIC-TEST-TOKEN"
```

## Build a message

This standalone program builds a Markdown message with two inline buttons and prints the payload Telegram receives (also available in [`examples/quickstart.rs`](../crates/laravel-rust-telegram/examples/quickstart.rs)):

```rust
use laravel_rust_telegram::{InlineButton, ParseMode, TelegramMessage};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let message = TelegramMessage::create("")
        .to(12345)
        .parse_mode(ParseMode::Markdown)
        .line("Hello there!")
        .line("Your invoice has been *PAID*.")
        .line("Thank you!")
        .button("View Invoice", "https://example.com/invoices/42")
        .inline_button(
            InlineButton::callback("Download PDF", "download_invoice_42").style("primary"),
            2,
        );

    let json = serde_json::to_string_pretty(&message.to_payload())?;
    println!("{json}");

    Ok(())
}
```

## Send through a notification

Implement `Receives<TelegramChannel>` on your notifiable and `ToChannel<TelegramChannel, User>` on your notification:

```rust
use laravel::notification::{Notification, Receives, ToChannel};
use laravel_rust_telegram::{TelegramChannel, TelegramEnvelope, TelegramMessage, TelegramRoute};

pub struct User {
    pub telegram_chat_id: Option<i64>,
}

impl Receives<TelegramChannel> for User {
    fn route(&self) -> Option<TelegramRoute> {
        // Return `TelegramRoute::FromMessage` when the user has no stored chat ID
        // if your notifications may still set `.to(chat_id)` on the message itself.
        Some(
            self.telegram_chat_id
                .map_or(TelegramRoute::FromMessage, TelegramRoute::chat),
        )
    }
}

pub struct InvoicePaid {
    pub invoice_id: u64,
}

impl Notification<User> for InvoicePaid {
    type Channels = TelegramChannel;
}

impl ToChannel<TelegramChannel, User> for InvoicePaid {
    fn message(&self, _user: &User) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(TelegramMessage::create("")
            .line("Your invoice has been *PAID*.")
            .button(
                "View Invoice",
                format!("https://example.com/invoices/{}", self.invoice_id),
            ))
    }
}
```

To send to a chat or channel without a user model, implement `Notification<TelegramChat>` and `ToChannel<TelegramChannel, TelegramChat>` and pass `TelegramChat`:

```rust
use laravel::notification::{self, Notification, ToChannel};
use laravel_rust_telegram::{TelegramChannel, TelegramChat, TelegramEnvelope, TelegramMessage};

pub struct DeploymentFinished;

impl Notification<TelegramChat> for DeploymentFinished {
    type Channels = TelegramChannel;
}

impl ToChannel<TelegramChannel, TelegramChat> for DeploymentFinished {
    fn message(&self, _: &TelegramChat) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(TelegramMessage::create("Release deployed."))
    }
}

async fn notify_channel() -> laravel::Result<()> {
    notification::to(&TelegramChat::new("@alerts_channel"))
        .send(DeploymentFinished)
        .await
}
```

## Next

- Explore every builder in [Messages and builders](messages.md).
- Read [Configuration](configuration.md) for timeouts and custom Bot API base URIs.
- See [Testing](testing.md) to intercept notifications with `testing::fake()`.
