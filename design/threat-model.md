# Telegram threat model

This package sends notifications through the Telegram Bot API (`https://api.telegram.org/bot<token>/<method>`).
Its primary secret is the bot token, which Telegram requires in the URL path of every request. Its untrusted
inputs are HTTP replies from the Bot API peer, user-supplied text and filenames placed in messages or uploads,
and environment configuration values.

## Trust boundaries

- **The bot token** comes from `TELEGRAM_BOT_TOKEN` (fallback `TELEGRAM_TOKEN`) or a per-message override via
  `.token(...)`. Anyone holding the token can send messages as the bot and read updates via `getUpdates`.
- **The Bot API endpoint** is a network peer reached over HTTPS (`https://api.telegram.org` by default) or
  plain HTTP strictly on numeric loopback (`127.0.0.1` or `[::1]`) for local test servers. Its responses
  (status codes, headers, JSON and non-JSON bodies) are treated as untrusted bytes.
- **Application inputs** supply chat IDs, message text, Markdown content, file paths or bytes, filenames, and
  arbitrary `options(...)` JSON values.
- **The environment** supplies `TELEGRAM_BOT_TOKEN`, `TELEGRAM_BASE_URI`, `TELEGRAM_TIMEOUT`,
  `TELEGRAM_CONNECT_TIMEOUT`, and any ambient `HTTP_PROXY`/`HTTPS_PROXY` variables.

## Assets

| Asset | Who may see it |
| --- | --- |
| Bot token (default or per-message) | Only the Telegram Bot API endpoint over TLS (or a numeric loopback `http://` server without proxies) and a custom `Transport` implementation. Never logs, errors, `Debug`, `Display`, or `NotificationFailed` events. |
| Chat IDs and message contents | Telegram and the application's notification pipeline (encrypted when queued by Laravel for Rust). |
| Local files uploaded by path | Read only when explicitly passed as a file input; never accessed by relative URL tricks. |

## Controls

### Bot token handling and redaction

- `BotToken` wraps a `zeroize::Zeroizing<String>`, never implements `Display`, and formats `Debug` as
  `BotToken([redacted])`.
- `BotToken::new` validates every token (1..=256 bytes, ASCII letters/digits/`:`/`_`/`-`/`.`, no `..`) so a
  malformed token cannot inject path separators (`/` or `\`), query strings (`?`), fragments (`#`), userinfo
  (`@`), percent-encoding, or whitespace into the request URL. Validation errors never repeat the token value.
- `TelegramConfig` reads `TELEGRAM_BOT_TOKEN` / `TELEGRAM_TOKEN` via a raw string reader (`read_token`) so
  typed environment parse errors can never print the token. `Debug` on `TelegramConfig`, `Telegram`,
  `SharedFields`, `Client`, and `HttpRequest` never prints the token.
- `redact_token` strips raw occurrences, uppercase/lowercase percent-encoded forms, colon-encoded forms, and
  any `/bot<segment>` URL path segment before constructing `Error::Communication`, `Error::Api`, or
  `Error::InvalidResponse`. `TelegramTransport` also runs `redact_bot_path_segments` on `reqwest::Error`
  messages at the transport boundary.
- Per-message token overrides apply only to that request (`token_override` parameter) and never mutate the
  shared `Client` state, preventing cross-request token leakage under concurrent sends.
- `NotificationFailed` carries `to`, `method`, `request` (from `to_payload()`, which excludes tokens), and
  the redacted `error`.

### URL, method, and transport safety

- `Endpoint::parse` rejects non-HTTPS schemes except `http://` on numeric loopback IP literals (`127.0.0.1`
  or `::1`; hostnames such as `localhost` are rejected on plain HTTP). It also rejects userinfo, query
  strings, and fragments, and never repeats a rejected URL in `Error::InvalidEndpoint`.
- `validate_method_name` enforces `^[A-Za-z][A-Za-z0-9]{0,63}$` on every Bot API method name before building
  the request URL.
- `TelegramTransport` uses a dedicated `reqwest::Client` isolated from the application's HTTP client, with
  redirects disabled (`Policy::none()`) and client-level retries disabled (`retry::never()`). Disabling
  redirects ensures a `3xx` response cannot forward the URL-embedded bot token to another origin.
- Requests to `http://` numeric loopback endpoints use a separate `no_proxy()` client so ambient proxy
  environment variables cannot intercept cleartext local test traffic.
- `Client` rejects `3xx` responses with `Error::Communication` rather than following them.

### Untrusted response and upload bounds

- `TelegramTransport` streams response chunks and stops reading once `MAX_RESPONSE_BYTES` (1 MiB) is
  exceeded; `Client` and `decode_response` fail closed with `Error::ResponseTooLarge`.
- Local file uploads via `FileInput::Path` / `FileInput::Auto` check `metadata.len() <= MAX_UPLOAD_BYTES`
  (50 MiB, matching Telegram's Bot API upload limit) and verify `metadata.is_file()` before reading.
- `encode_multipart` strips `\r`, `\n`, and `\0` and escapes `"` and `\` in `name` and `filename` header
  parameters, preventing multipart header injection, and picks a boundary that does not appear in any part's
  bytes.
- `TelegramRichMessage::media` validates media IDs against `^[A-Za-z0-9_-]{1,64}$`.
- `TelegramRichMessageDraft::draft_id` rejects `0`.
- HTTP 429 retries are bounded to at most 1 retry (`MAX_RATE_LIMIT_RETRIES = 1`) and fail fast without
  sleeping when `retry_after > 60` (`MAX_RETRY_AFTER`).

### Testing fake guard

- `testing::fake()` refuses to install unless `APP_ENV=testing` (`Environment::Testing`), preventing
  production or staging builds from silently dropping notifications.

## Residual risks and application responsibilities

- **Bot token in queued jobs:** When a notification carries a per-message `.token(...)` override and is
  queued, Laravel for Rust serializes and encrypts the job payload with `APP_KEY`. Rotate `APP_KEY` and
  protect queue storage accordingly, or prefer configuring the default token via `TELEGRAM_BOT_TOKEN`.
- **Markdown/HTML injection:** User-controlled text inserted into `Markdown`, `MarkdownV2`, or `HTML`
  messages should use `escaped_line()`, `escape_markdown()`, `escape_legacy_markdown()`, HTML escaping, or
  `normal()`.
- **Local file paths:** Never pass untrusted user input directly to `TelegramFile::file()` or
  `TelegramMediaGroup::add_media()` because readable local paths are uploaded from disk; use explicit
  `file_id()` or `url()` when accepting remote identifiers from untrusted sources.
- **Custom transports:** Code that supplies its own `Transport` implementation receives the full `HttpRequest`
  including the URL path containing the bot token and must not log raw request URLs.
