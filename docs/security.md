# Security

Understand how `laravel-rust-telegram` protects bot tokens, validates URLs and methods, bounds untrusted network replies, and separates application responsibilities.

See the [security policy](../SECURITY.md) for how to report vulnerabilities privately and [threat-model.md](../design/threat-model.md) for the maintainer threat model.

## Bot token protection

Telegram requires the bot token in the request URL path (`/bot<token>/<method>`). The package enforces the following controls:
- **Validation before URL assembly:** `BotToken::new` accepts only 1–256 ASCII bytes in `[A-Za-z0-9:._-]` with no `..`, blocking path traversal, query/fragment injection, userinfo (`@`), percent-encoding, and whitespace.
- **Memory zeroization:** `BotToken` stores the secret in `zeroize::Zeroizing<String>`.
- **No serialization of raw tokens:** `BotToken` intentionally implements neither `Display` nor `serde::Serialize`, and prints `BotToken([redacted])` in `Debug`. Serializing a message that carries a per-message `.token(...)` override strips the raw token and records `token_redacted: true` so Laravel's built-in `notification::fake()` assertion summaries never print the token and deserialized queued deliveries fail closed rather than silently using the default bot. Use named bots (`TelegramConfig::bot` + `.bot(name)`) for queued multi-bot notifications.
- **Safe diagnostics:** `Endpoint::Debug` and `Client::Debug` print only scheme, host, and optional port (never custom paths). `TelegramConfig`, `Telegram`, `SharedFields`, and `HttpRequest` omit or redact tokens in `Debug`. `TelegramTransport` maps `reqwest::Error` to fixed local messages, `decode_response` never echoes raw response bytes, and `sanitize_peer_description` withholds any Telegram error description that contains URLs, `/bot`, percent-encoding, bot-token shapes, or fragments of the active token.
- **No shared mutation:** Per-message `.token(...)` overrides apply only to that request and never mutate the shared `Client`.

## Endpoint, redirect, and proxy rules

- **HTTPS by default:** `Endpoint::parse` allows `https://` URLs without userinfo, query strings, fragments, whitespace, or `/bot` path segments, plus `http://` strictly on numeric loopback IP literals (`127.0.0.0/8` and `[::1]`). Plain HTTP hostnames such as `http://localhost` are rejected.
- **Endpoint-bound transport:** `TelegramTransport` verifies every outbound `HttpRequest::url` against its configured `Endpoint` (matching scheme, host, port, and `/bot` prefix) before sending.
- **No redirects:** `TelegramTransport` sets `redirect::Policy::none()` and `Client` rejects `3xx` responses, so a peer cannot redirect a request carrying the bot token in its URL path to another host.
- **No proxies on loopback HTTP:** Requests to `http://127.0.0.0/8` or `http://[::1]` use a separate `no_proxy()` client so ambient proxy environment variables cannot intercept local test traffic.
- **Method allowlist syntax:** Every Bot API method name is validated against `^[A-Za-z][A-Za-z0-9]{0,63}$`.
- **Envelope verification:** HTTP 2xx responses must be JSON objects with `"ok": true`; an HTTP 200 carrying `"ok": false` returns `Error::Api` and dispatches `NotificationFailed`.

## Untrusted response and upload limits

- **Response cap:** `TelegramTransport` stops reading once `MAX_RESPONSE_BYTES` (1 MiB) is exceeded and `Client` returns `Error::ResponseTooLarge`.
- **Bounded upload read:** Reading a local file opens the descriptor once, verifies `metadata.is_file()` on that handle, and reads at most `MAX_UPLOAD_BYTES + 1` bytes (50 MiB cap), rejecting larger or growing files.
- **Multipart header sanitization:** `encode_multipart` uses basename-only filenames, strips `\r`, `\n`, and `\0`, escapes quotes and backslashes in part `name` and `filename` parameters, emits per-part `Content-Type`, and chooses a non-colliding boundary.

## Application responsibilities

- **Do not pass untrusted input to `TelegramFile::file()`:** Because `file()` uploads readable local paths, passing user-controlled strings lets an attacker read files accessible to the process. Use `file_id()` or `url()` for untrusted remote identifiers, or `bytes()` for in-memory buffers.
- **Escape untrusted text per parse mode:**
  - In `ParseMode::MarkdownV2`, use `escaped_line()` (which escapes `\` first, then all 18 MarkdownV2 special characters). If you call `TelegramMessage::escape_markdown()` directly on untrusted text, escape `\` to `\\` first because `escape_markdown()` mirrors PHP and does not escape existing backslashes.
  - In `ParseMode::Markdown` (legacy), use `escaped_line()` or `TelegramMessage::escape_legacy_markdown()`.
  - In `ParseMode::Html`, `escaped_line()` passes text through unchanged (matching PHP); escape `&`, `<`, `>` (and `"` in attribute values) before passing untrusted input.
  - When formatting is not needed, call `.normal()` to disable Telegram markup parsing.
- **Avoid putting secrets into message text or `options`:** `NotificationFailed.request` excludes the dedicated per-message token override field, but preserves caller-supplied message parameters.
- **Custom `Transport` implementations:** If you implement `Transport` yourself on `laravel-rust-telegram-core`, treat `HttpRequest::url` as secret and never log it verbatim.
