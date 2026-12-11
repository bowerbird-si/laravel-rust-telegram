# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case through
`laravel-notification-channels/telegram` 8.0.0 and writes deterministic JSON fixtures to `fixtures/`.
The Rust tests compare the package's output against these fixtures and name the case `id` on any mismatch.

```text
conformance/
├── php/           Composer project pinning laravel-notification-channels/telegram 8.0.0
│   └── generate.php  generates all fixtures with a Guzzle MockHandler and synthetic token
├── fixtures/      PHP's generated output, committed with manifest.json provenance
└── generate.sh    regeneration command named in parity.toml
```

## Nothing reaches Telegram

- Every case uses synthetic bot tokens (`123456:SYNTHETIC-TEST-TOKEN`, `999999:OVERRIDE-TOKEN`) and
  synthetic chat ids (`12345`, `67890`).
- Every HTTP request is intercepted by Guzzle's `MockHandler`; no socket is opened.
- Unqualified `sleep()` calls in `NotificationChannels\Telegram` are intercepted by `generate.php` so
  chunking and 429 retry delays are recorded without waiting.

## Counting rule

A case is one object with an `"id"` inside `cases[]` in any fixture file except `manifest.json`.
`parity.toml` records the total under `[fixtures] count` and `manifest.json` repeats it as `cases`.
The Go port (`laravel-go-telegram`) syncs these fixtures via `scripts/kit parity sync`.

## Regenerate

```sh
scripts/kit parity regenerate
scripts/kit parity check
```

Never edit fixture files by hand.
