# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.4.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.3
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-telegram = "0.3"
```

After:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-telegram = "0.4"
```

If you use only `laravel-rust-telegram-core`, update it to `"0.4"`. The core crate remains independent of Laravel.

## [0.3.0] - 2026-12-24

Requires `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install lines and requirement lines in `README.md` and the guides name the current versions.

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-telegram = "0.2"
```

After:

```toml
[dependencies]
laravel-rust = "0.5"
laravel-rust-telegram = "0.3"
```

If you use only `laravel-rust-telegram-core`, update it to `"0.3"`. The core crate remains independent of Laravel.

## [0.2.0] - 2026-12-17

Requires `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `laravel-rust` 0.4 (was 0.3).
- Framework 0.4 compatibility: fix(deps): enable rustls ring feature directly.

### Migration from 0.1

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
laravel-rust = "0.3"
laravel-rust-telegram = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.4"
laravel-rust-telegram = "0.2"
```

If you use only `laravel-rust-telegram-core`, update it to `"0.2"`. The core crate remains independent of Laravel.

## [0.1.1] - 2026-12-12

### Changed

- Test rejection of deserialized drafts with a zero draft ID and verify that the standalone sleeper wakes its executor.
- Compare complete form payloads and failure-event requests with the pinned PHP fixtures.
- Document raw draft forwarding and the Rust equivalents of PHP payload getters, conditional builders, routing fallback and HTTP client options.

## [0.1.0] - 2026-12-11

Requires `laravel-rust` 0.3 for `laravel-rust-telegram`; `laravel-rust-telegram-core` has no framework dependency.

### Added

- `laravel-rust-telegram-core`: framework-free builders for text (`TelegramMessage`), files (`TelegramFile`), locations (`TelegramLocation`), venues (`TelegramVenue`), contacts (`TelegramContact`), polls (`TelegramPoll`), dice (`TelegramDice`), media groups (`TelegramMediaGroup`), rich messages (`TelegramRichMessage`), streaming drafts (`TelegramRichMessageDraft`), and updates (`TelegramUpdates`), plus inline and reply keyboards, Markdown/MarkdownV2 escaping, UTF-8 chunking, multipart upload encoding, HTTP 429 retries, and fail-closed bot token redaction.
- `laravel-rust-telegram`: Laravel for Rust 0.3 `TelegramChannel`, `TelegramConfig` (default and named bots), `TelegramServiceProvider`, `Telegram` service, `TelegramTransport` (endpoint-bound, no redirects, no-proxy loopback client, 1 MiB response cap), `NotificationFailed` event, and `testing::fake()` guarded to `APP_ENV=testing`.
- PHP 8.5 conformance oracle for `laravel-notification-channels/telegram` 8.0.0 with 93 generated fixtures covering 28 covered abilities and 3 deliberate divergences.
- Threat model (`design/threat-model.md`), three `cargo-fuzz` targets, compiled `quickstart` example, and user documentation in `docs/`.
