# Security

Understand how `laravel-rust-telegram` protects bot tokens, validates URLs and methods, bounds untrusted network replies, and separates application responsibilities.

See the [security policy](../SECURITY.md) for how to report vulnerabilities privately and [threat-model.md](../design/threat-model.md) for the maintainer threat model.

## Bot token protection

Telegram requires the bot token in the request URL path (`/bot<token>/<method>`). The package enforces the following controls:

- **Validation before URL assembly:** `BotToken::new` accepts only 1–256 ASCII bytes in `[A-Za-z0-9:._-]` with no `..`, blocking path traversal, query/fragment injection, userinfo (`@`), percent-encoding, and whitespace.
- **Memory zeroization:** `BotToken` stores the secret in `zeroize::Zeroizing<String>`.
- **Redaction across outputs:** `BotToken` never implements `Display` and prints `BotToken([redacted])` in `Debug`. `TelegramConfig`, `Telegram`, `Client`, `SharedFields`, and `HttpRequest` omit or redact tokens in `Debug`. `redact_token` strips raw, percent-encoded (upper/lower hex), colon-encoded, and `/bot<segment>` forms from every `Error::Api`, `Error::Communication`, and `Error::InvalidResponse` message.
- **No shared mutation:** Per-message `.token(...)` overrides apply only to that request and never mutate the shared `Client`.

## Endpoint, redirect, and proxy rules

- **HTTPS by default:** `Endpoint::parse` allows `https://` URLs without userinfo, query strings, or fragments, plus `http://` strictly on numeric loopback IPs (`127.0.0.1` and `[::1]`). Plain HTTP hostnames such as `http://localhost` are rejected.
- **No redirects:** `TelegramTransport` sets `redirect::Policy::none()` and `Client` rejects `3xx` responses, so a peer cannot redirect a request carrying the bot token in its URL path to another host.
- **No proxies on loopback HTTP:** Requests to `http://127.0.0.1` or `http://[::1]` use a separate `no_proxy()` client so ambient proxy environment variables cannot intercept local test traffic.
- **Method allowlist syntax:** Every Bot API method name is validated against `^[A-Za-z][A-Za-z0-9]{0,63}$`.

## Untrusted response and upload limits

- **Response cap:** `TelegramTransport` stops reading once `MAX_RESPONSE_BYTES` (1 MiB) is exceeded and `Client` returns `Error::ResponseTooLarge`.
- **Upload cap:** Reading a local file checks `metadata.is_file()` and `metadata.len() <= MAX_UPLOAD_BYTES` (50 MiB, Telegram's Bot API upload limit).
- **Multipart header sanitization:** `encode_multipart` strips `\r`, `\n`, and `\0` and escapes quotes and backslashes in part `name` and `filename` parameters, and chooses a boundary that does not collide with part bytes.

## Application responsibilities

- **Do not pass untrusted input to `TelegramFile::file()`:** Because `file()` uploads readable local paths, passing user-controlled strings lets an attacker read files accessible to the process. Use `file_id()` or `url()` for untrusted remote identifiers, or `bytes()` for in-memory buffers.
- **Escape untrusted text in formatted messages:** Use `escaped_line()`, `escape_markdown()`, `escape_legacy_markdown()`, HTML escaping, or `.normal()` when inserting user-controlled text into Telegram messages.
- **Protect `APP_KEY` when queueing per-message token overrides:** Queued notifications are serialized and encrypted by Laravel for Rust using `APP_KEY`; prefer configuring the default bot token via `TELEGRAM_BOT_TOKEN` rather than per-message overrides whenever possible.
- **Custom `Transport` implementations:** If you implement `Transport` yourself on `laravel-rust-telegram-core`, treat `HttpRequest::url` as secret and never log it verbatim.
