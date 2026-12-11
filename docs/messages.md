# Messages and builders

Build every Telegram Bot API payload supported by `laravel-notification-channels/telegram` 8.0.0 using fluent Rust builders.

All builders share recipient, formatting, keyboard, notification, ephemeral, and conditional send methods and convert directly into `TelegramEnvelope`.

## Text messages (`TelegramMessage`)

`TelegramMessage::create(...)` defaults `parse_mode` to `ParseMode::Markdown`. Use `.normal()` to unset `parse_mode`, or `.parse_mode(ParseMode::MarkdownV2)` / `.parse_mode(ParseMode::Html)`.

```rust
use laravel_rust_telegram::{ParseMode, TelegramMessage};

let msg = TelegramMessage::create("")
    .to(12345)
    .parse_mode(ParseMode::MarkdownV2)
    .escaped_line("Order #42_beta (ready)!")
    .line_if(true, "*Shipped*")
    .chunk(4096);
```

- `escaped_line` escapes backslashes and all 18 MarkdownV2 special characters in `MarkdownV2` mode, `_ * \` [` in legacy `Markdown` mode, and leaves text unchanged in `HTML` or `normal()` mode.
- `chunk(limit)` splits long UTF-8 text by Unicode scalar count (clamped to 4096), preferring the last `\n`, then the last space, then a hard split. `reply_markup` is attached only to the final chunk, with a 1-second delay between chunks.

## Keyboards and buttons

- `.button(text, url)` — inline URL button (2 columns by default).
- `.button_with_callback(text, data)` — inline callback-data button.
- `.button_with_web_app(text, url)` — inline Web App button.
- `.disabled_button(text)` — disabled inline button (`"disabled": {}`).
- `.inline_button(InlineButton::url(...).style("danger").icon_custom_emoji_id("..."), columns)` — full control over style, custom emoji icon, and column count.
- `.keyboard(text)` / `.keyboard_button(KeyboardButton::new(text).request_contact(true), columns)` — reply keyboard with `one_time_keyboard: true` and `resize_keyboard: true`.
- `.force_reply(true)` — sets `force_reply` on `inline_keyboard` and `keyboard` markups (no effect without a button markup).

## Files (`TelegramFile`)

`TelegramFile` supports all 9 `FileType` variants (`Document`, `Photo`, `Audio`, `Video`, `Animation`, `Voice`, `VideoNote`, `Sticker`, `LivePhoto`) and resolves endpoints automatically (`sendDocument`, `sendPhoto`, `sendVideoNote`, `sendLivePhoto`, and so on).

```rust
use laravel_rust_telegram::{FileType, TelegramFile};

let remote = TelegramFile::create("Monthly report")
    .to(12345)
    .url("https://example.com/report.pdf", FileType::Document)?;

let upload = TelegramFile::create("Generated CSV")
    .to(12345)
    .bytes(b"id,total\n1,42\n".to_vec(), FileType::Document, "report.csv")?;
```

Captions are stripped automatically for `FileType::VideoNote` and `FileType::Sticker`, matching Telegram and PHP.

## Location, venue, contact, and dice

- `TelegramLocation::create(lat, lon)` — supports `horizontal_accuracy`, `live_period`, `heading`, and `proximity_alert_radius`.
- `TelegramVenue::create(lat, lon, title, address)` — supports `foursquare_id`, `foursquare_type`, `google_place_id`, and `google_place_type`.
- `TelegramContact::create(phone_number)` — supports `first_name`, `last_name`, and `vcard`.
- `TelegramDice::create("🎯")` — omits `emoji` when empty.

## Polls (`TelegramPoll`)

```rust
use laravel_rust_telegram::{ParseMode, TelegramPoll};

let quiz = TelegramPoll::create("2 + 2 = ?")
    .to(12345)
    .choices(["3", "4", "5"])
    .quiz([1])
    .explanation("Four is correct.")
    .explanation_parse_mode(ParseMode::Html)
    .is_anonymous(false);
```

Supports `description`, `description_parse_mode`, `description_entities`, `explanation_entities`, `allows_revoting`, `shuffle_options`, `allow_adding_options`, `hide_results_until_closes`, `members_only`, `country_codes`, `allows_multiple_answers`, `open_period`, `close_date`, `media`, and `explanation_media`.

## Media groups (`TelegramMediaGroup`)

Combine photos, videos, audio, documents, and live photos in one album via `sendMediaGroup`. Remote URLs and `file_id`s stay inline; uploaded files are attached as `attach://file0`, `attach://file1`, and sent via `multipart/form-data`. Only parameters accepted by Telegram's `sendMediaGroup` survive in `to_payload()`.

## Rich messages and streaming drafts

- `TelegramRichMessage` builds `InputRichMessage` JSON payloads (`markdown`, `html`, `rtl`, `skip_entity_detection`, validated `media(id, ...)` IDs, and all 22 block builders: `paragraph`, `heading`, `preformatted`, `footer`, `divider`, `math`, `anchor`, `blockquote`, `expandable_blockquote`, `pullquote`, `details`, `table`, `list_block`, `buttons`, `thinking`, `map`, `photo_block`, `video_block`, `audio_block`, `document_block`, `animation_block`, `voice_note_block`, and `block`).
- `TelegramRichMessageDraft` requires a non-zero `draft_id(...)` when sent via `sendRichMessageDraft` and can be converted into a permanent message via `Telegram::finalize_draft(&draft)` (calling `sendRichMessage` without `draft_id`, `can_stop`, or `keep_on_stop`).

## Fetching updates (`TelegramUpdates`)

```rust
use laravel_rust_telegram::{Telegram, TelegramUpdates};

async fn fetch_latest() -> laravel::Result<serde_json::Value> {
    let telegram = (*laravel::resolve::<Telegram>().await?).clone();
    telegram.updates(&TelegramUpdates::create().limit(10).latest()).await
}
```
