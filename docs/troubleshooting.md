# Troubleshooting

Diagnose boot failures, Telegram Bot API errors, HTTP 429 rate limits, and file upload issues.

## Application refuses to boot in production

- **Symptom:** Boot fails with `` `TELEGRAM_BOT_TOKEN` is not set (required in production) ``.
- **Cause:** `APP_ENV=production` is active and neither `TELEGRAM_BOT_TOKEN` nor `TELEGRAM_TOKEN` is set (or both are blank).
- **Fix:** Set `TELEGRAM_BOT_TOKEN` in your production environment. Outside production, the app boots without a token and reports `Error::MissingToken` only when a send runs.

## `TELEGRAM_BASE_URI` rejected on boot

- **Symptom:** Boot fails with `` `TELEGRAM_BASE_URI`: Invalid Telegram API base URI: plain http is only allowed on numeric loopback addresses (127.0.0.0/8 or ::1). ``
- **Cause:** A non-HTTPS address, `http://localhost`, whitespace, or a `/bot` path segment was configured.
- **Fix:** Use `https://...` for remote Bot API servers, or `http://127.0.0.1:<port>` / `http://[::1]:<port>` for local mock servers. Remove any username, password, query string, fragment, or `/bot` segment from the base URI.

## `Error::Api { status: 400, description: "Bad Request: can't parse entities..." }`

- **Symptom:** Telegram rejects a text or caption message with HTTP 400 entity parsing errors.
- **Cause:** `TelegramMessage` and `TelegramFile` default to `ParseMode::Markdown`, so unescaped `_`, `*`, `` ` ``, or `[` characters break Markdown parsing, or a chunk split landed inside an open Markdown span.
- **Fix:** Use `.escaped_line(...)`, call `TelegramMessage::escape_markdown(...)` (after escaping `\` to `\\` for `MarkdownV2`) or `TelegramMessage::escape_legacy_markdown(...)` (for `Markdown`), or disable Markdown parsing with `.normal()`.

## `Error::Api { status: 429, ... }` rate limiting

- **Symptom:** Requests fail with HTTP 429 (`Too Many Requests`).
- **Cause:** Telegram rate-limited the bot. The client retries once automatically when `parameters.retry_after <= 60` seconds (defaulting to 1 second if `retry_after` is missing, malformed, or negative), and fails fast when `retry_after` exceeds 60 seconds or when the retry also returns 429.
- **Fix:** Queue notifications so Laravel for Rust retries with backoff, and batch streaming draft updates to roughly one request every 0.5–1 second.

## `Error::InvalidFileIdentifier` on a file path

- **Symptom:** `TelegramFile::file(...)` returns `Error::InvalidFileIdentifier`.
- **Cause:** The path does not exist, is a directory, is unreadable, or is neither a valid URL nor a Telegram `file_id` (`^[a-zA-Z0-9_-]+$`).
- **Fix:** Verify the file exists and is readable, or use explicit constructors: `TelegramFile::bytes(...)`, `TelegramFile::file_id(...)`, or `TelegramFile::url(...)`.

## `Error::RichMessageDraftIdNotProvided` or `Error::InvalidRichMessageDraftId`

- **Symptom:** Sending a `TelegramRichMessageDraft` fails with a draft identifier error.
- **Cause:** `draft_id(n)` was not called with a non-zero integer, or a `0` draft ID was injected via `options` or deserialization.
- **Fix:** Call `.draft_id(non_zero_id)?` before sending a draft, or call `Telegram::finalize_draft(&draft)` if you want to send directly to `sendRichMessage`.

## `testing::fake()` returns an error

- **Symptom:** `testing::fake()` fails with `the Telegram fake can only be installed in the testing environment (APP_ENV=testing)`.
- **Cause:** `APP_ENV` is not set to `testing`.
- **Fix:** Set `APP_ENV=testing` in your test application builder.
