#![no_main]

use laravel_rust_telegram_core::TelegramMessage;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    let limit = usize::from(data[0]).saturating_mul(20);
    let text = String::from_utf8_lossy(&data[1..]);

    let chunks = TelegramMessage::split_chunks(&text, limit);
    assert!(!chunks.is_empty());
    let cap = limit.clamp(1, laravel_rust_telegram_core::DEFAULT_CHUNK_SIZE);
    for chunk in &chunks {
        assert!(chunk.chars().count() <= cap);
    }

    let _ = TelegramMessage::escape_markdown(&text);
    let _ = TelegramMessage::escape_legacy_markdown(&text);
});
