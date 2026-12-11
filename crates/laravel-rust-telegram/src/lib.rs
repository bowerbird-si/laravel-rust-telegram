//! Rust port of laravel-notification-channels/telegram: telegram Bot API notification channel with fluent message builders, keyboards, chunking, media uploads and getUpdates.
//!
//! Upstream: <https://github.com/laravel-notification-channels/telegram>
//!
//! ```
//! assert_eq!(laravel_rust_telegram::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_telegram::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
