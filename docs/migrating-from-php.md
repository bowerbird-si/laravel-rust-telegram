# Migrating from PHP

Map classes, methods, configuration keys, and deliberate differences from `laravel-notification-channels/telegram` 8.0.0 to `laravel-rust-telegram`.

## Before and after

PHP (`laravel-notification-channels/telegram` 8.0.0):

```php
public function toTelegram($notifiable): TelegramMessage
{
    return TelegramMessage::create()
        ->line('Hello there!')
        ->line('Your invoice has been *PAID*.')
        ->button('View Invoice', $this->url)
        ->buttonWithCallback('Download', 'download_42', style: 'primary');
}
```

Rust (`laravel-rust-telegram`):

```rust
use laravel::notification::ToChannel;
use laravel_rust_telegram::{InlineButton, TelegramChannel, TelegramEnvelope, TelegramMessage};

impl ToChannel<TelegramChannel, User> for InvoicePaid {
    fn message(&self, _user: &User) -> laravel::Result<impl Into<TelegramEnvelope>> {
        Ok(TelegramMessage::create("")
            .line("Hello there!")
            .line("Your invoice has been *PAID*.")
            .button("View Invoice", &self.url)
            .inline_button(
                InlineButton::callback("Download", "download_42").style("primary"),
                2,
            ))
    }
}
```

## API and configuration mapping

| PHP (`laravel-notification-channels/telegram` 8.0.0) | Rust (`laravel-rust-telegram`) |
| --- | --- |
| `services.telegram.token` / `services.telegram-bot-api.token` | `TELEGRAM_BOT_TOKEN` (fallback `TELEGRAM_TOKEN`) |
| `services.telegram.base_uri` / `services.telegram-bot-api.base_uri` | `TELEGRAM_BASE_URI` |
| `services.telegram.http.timeout` | `TELEGRAM_TIMEOUT` (seconds, default `30`) |
| `services.telegram.http.connect_timeout` | `TELEGRAM_CONNECT_TIMEOUT` (seconds, default `10`) |
| `TelegramChannel` | `TelegramChannel` (`#[notification::channel(name = "telegram")]`) |
| `routeNotificationFor('telegram')` | `Receives<TelegramChannel>` returning `Option<TelegramRoute>` |
| `Notification::route('telegram', $id)` | `notification::to(&TelegramChat::new(id))` |
| `TelegramMessage`, `TelegramFile`, `TelegramLocation`, `TelegramVenue`, `TelegramContact`, `TelegramPoll`, `TelegramDice`, `TelegramMediaGroup`, `TelegramRichMessage`, `TelegramRichMessageDraft`, `TelegramUpdates` | Same names exported from `laravel_rust_telegram` and `laravel_rust_telegram_core` |
| `ParseMode::HTML` | `ParseMode::Html` |
| `FileType::toArray()` | `FileType::to_array()` |
| `CouldNotSendNotification` | `Error` (`#[non_exhaustive]`) |
| `NotificationFailed` event | `NotificationFailed` (`#[derive(Event)]`) |
| `Telegram::sendMessage(...)` (facade) | `laravel::resolve::<Telegram>().await?.client()?.send_message(&params).await?` |

## Deliberate differences from PHP

Every intentional difference recorded as `diverged` in [`parity.toml`](../parity.toml):

1. **`onError(callable)` (`shared.on_error`):** Laravel for Rust serializes notification payloads when queueing deliveries, so message structs cannot hold closures. Listen for `NotificationFailed` with a `#[listener]` or handle the `Result` returned by `Telegram::send(...)` directly.
2. **`view($view, $data)` (`message.view`):** Notification builders do not couple to a view engine. Render your template first (for example with `oxblade` or `laravel::view`) and pass the rendered string to `.content(...)` or `.html(...)`.
3. **Static `Telegram` facade (`facade.telegram`):** Laravel for Rust uses container resolution (`laravel::resolve::<Telegram>().await?`) instead of static facades.

## Migration traps

- **Plain HTTP endpoints:** PHP allows any `http://` URL in `base_uri`. Rust requires `https://` everywhere except numeric loopback IP literals (`http://127.0.0.1` or `http://[::1]`). `http://localhost` is rejected so DNS resolution cannot divert a bot token in clear.
- **Validation happens early:** `.token(...)`, `.draft_id(0)`, `.media(invalid_id, ...)`, and `.file(...)` return `Result<Self, Error>` immediately instead of throwing inside `send()`.
- **Per-message token isolation:** PHP mutates `$message->telegram->setToken($message->token)` on the resolved client. Rust applies the per-message token only to that request so concurrent sends never overwrite each other's token.
