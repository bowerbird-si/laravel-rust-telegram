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
| Bot token (default, named, or per-message) | Only the Telegram Bot API endpoint over TLS (or a numeric loopback `http://` server without proxies) and a custom `Transport` implementation. Never logs, errors, `Debug`, `Display`, `laravel::notification::fake()` summaries, or `NotificationFailed` events. |
| Chat IDs and message contents | Telegram and the application's notification pipeline (encrypted when queued by Laravel for Rust). |
| Local files uploaded by path | Read only when explicitly passed as a file input; never accessed by relative URL tricks. |

## Controls

### Bot token handling and redaction

- `BotToken` wraps a `zeroize::Zeroizing<String>`, implements neither `Display` nor `serde::Serialize`, and
  formats `Debug` as `BotToken([redacted])`.
- Serializing a message carrying a per-message `.token(...)` override strips the raw token and writes
  `"token_redacted": true`, preventing Laravel's `notification::fake()` from printing credentials in
  assertion failures and ensuring deserialized queued deliveries fail closed rather than falling back to the
  default bot. Named bots (`TelegramConfig::bot` + `.bot(name)`) support multi-bot queued delivery safely.
- `BotToken::new` validates every token (1..=256 bytes, ASCII letters/digits/`:`/`_`/`-`/`.`, no `..`) so a
  malformed token cannot inject path separators (`/` or `\`), query strings (`?`), fragments (`#`), userinfo
  (`@`), percent-encoding, or whitespace into the request URL. Validation errors never repeat the token value.
- `TelegramConfig` reads `TELEGRAM_BOT_TOKEN` (falling back to `TELEGRAM_TOKEN` when blank) via a raw string
  reader (`read_token`) so typed environment parse errors can never print the token. `Debug` on
  `TelegramConfig`, `Telegram`, `SharedFields`, `Endpoint`, `Client`, and `HttpRequest` never prints tokens or
  custom endpoint paths.
- `TelegramTransport` maps `reqwest::Error` to fixed local messages so raw transport strings and URLs never
  surface in `Error::Communication`. `decode_response` returns a fixed message on invalid JSON without echoing
  peer bytes. `sanitize_peer_description` withholds any peer description containing URLs, `/bot`,
  percent-encoding, control characters, bot-token shapes, or fragments of the active token.
- Per-message token overrides apply only to that request (`token_override` parameter) and never mutate the
  shared `Client` state, preventing cross-request token leakage under concurrent sends.
- `NotificationFailed` carries `to`, `method`, `request` (from `to_payload()`, which excludes the dedicated
  token override field while preserving caller-supplied parameters), and the sanitized `error`.

### URL, method, and transport safety

- `Endpoint::parse` rejects non-HTTPS schemes except `http://` on numeric loopback IP literals (`127.0.0.0/8`
  or `::1`; hostnames such as `localhost` are rejected on plain HTTP). It also rejects whitespace, missing
  `://`, userinfo, query strings, fragments, and `/bot` path segments, stores the canonical parsed URL, and
  never repeats a rejected URL in `Error::InvalidEndpoint`.
- `validate_method_name` enforces `^[A-Za-z][A-Za-z0-9]{0,63}$` on every Bot API method name before building
  the request URL.
- `TelegramTransport` binds to one validated `Endpoint` and verifies every outbound `HttpRequest::url`
  against `endpoint.matches_request_url(...)` before sending. It uses a dedicated `reqwest::Client` isolated
  from the application's HTTP client, with redirects disabled (`Policy::none()`) and client-level retries
  disabled (`retry::never()`).
- Requests to `http://` numeric loopback endpoints use a separate `no_proxy()` client so ambient proxy
  environment variables cannot intercept cleartext local test traffic.
- `Client` rejects `3xx` responses with `Error::Communication` and validates that 2xx replies are JSON
  objects with `"ok": true` (routing `"ok": false` through `Error::Api`).

### Untrusted response and upload bounds

- `TelegramTransport` streams response chunks and stops reading once `MAX_RESPONSE_BYTES` (1 MiB) is
  exceeded; `Client` and `decode_response` fail closed with `Error::ResponseTooLarge`.
- Local file uploads open the file descriptor once, verify `metadata.is_file()` on that handle, and read at
  most `MAX_UPLOAD_BYTES + 1` bytes (50 MiB cap), rejecting oversized or growing files.
- `encode_multipart` uses basename-only filenames, strips `\r`, `\n`, and `\0`, escapes `"` and `\` in
  `name` and `filename` header parameters, emits per-part `Content-Type`, and selects a non-colliding
  boundary.
- `TelegramRichMessage::media` validates media IDs against `^[A-Za-z0-9_-]{1,64}$`.
- `TelegramRichMessageDraft` enforces non-zero `draft_id` both in `draft_id()` and at send time in
  `checked_draft_payload()` / `TelegramEnvelope::validate()`.
- HTTP 429 retries are bounded to at most 1 retry (`MAX_RATE_LIMIT_RETRIES = 1`) and fail fast without
  sleeping when `retry_after > 60` (`MAX_RETRY_AFTER`), including integers above `i64::MAX` / `u64::MAX`.

### Testing fake guard

- `testing::fake()` refuses to install unless `APP_ENV=testing` (`Environment::Testing`), preventing
  production or staging builds from silently dropping notifications.

## Residual risks and application responsibilities

- **Markdown/HTML injection:** Escape untrusted text per parse mode (`escaped_line()` in `MarkdownV2` or
  `Markdown`; HTML escaping in `HTML`, since `escaped_line()` passes HTML through unchanged; escape `\` before
  calling `escape_markdown()` directly; or call `.normal()`).
- **Local file paths:** Never pass untrusted user input directly to `TelegramFile::file()` or
  `TelegramMediaGroup::add_media()` because readable local paths are uploaded from disk; use explicit
  `file_id()`, `url()`, or `bytes()` when accepting untrusted inputs.
- **Caller-supplied payload values:** `NotificationFailed.request` preserves caller-supplied payload values,
  so applications should not place secrets in message text or `options`.
- **Custom transports:** Code that supplies its own `Transport` implementation receives the full `HttpRequest`
  including the URL path containing the bot token and must not log raw request URLs.
