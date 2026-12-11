//! Testing fake for Telegram notifications (`APP_ENV=testing` only).
//!
//! Each test application holds its own [`Telegram`] service, so faking never leaks across tests.
//! Calling [`fake()`] outside `APP_ENV=testing` returns an error so production code can never
//! accidentally silence Telegram delivery.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use laravel::config::app::Environment;
use laravel_rust_telegram_core::{
    ChatId, Error, Payload, SendOutput, TelegramEnvelope, TelegramRichMessageDraft, TelegramUpdates,
};
use serde_json::{Value, json};

use crate::service::Telegram;

/// A recorded message captured by [`TelegramFake`].
///
/// Never exposes any bot token; records only whether a per-message token override or named bot
/// profile was selected.
#[derive(Debug, Clone, PartialEq)]
pub struct SentMessage {
    /// Telegram Bot API method that would have been called (for example `"sendMessage"`).
    pub method: String,
    /// Target chat ID, if present.
    pub chat_id: Option<ChatId>,
    /// Payload map produced by the builder (excludes the dedicated per-message token override).
    pub payload: Payload,
    /// Whether the message carried a per-message raw token override.
    pub used_token_override: bool,
    /// Named bot profile selected via `.bot(name)`, if any.
    pub bot_name: Option<String>,
    /// For chunked `TelegramMessage`s, the individual text chunks that would have been sent.
    pub chunks: Option<Vec<String>>,
}

/// Scripted failure returned by [`TelegramFake`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Failure {
    /// Simulates a Telegram Bot API HTTP error (`status - description`).
    Api {
        /// HTTP status code (for example `400`, `403`, `429`).
        status: u16,
        /// Error description text.
        description: String,
        /// Optional `retry_after` seconds (populated on 429 rate limits).
        retry_after: Option<u64>,
    },
    /// Simulates a transport/network failure.
    Communication(String),
}

impl Failure {
    /// Simulates `400 - chat not found`.
    #[must_use]
    pub fn chat_not_found() -> Self {
        Self::Api {
            status: 400,
            description: "Bad Request: chat not found".to_owned(),
            retry_after: None,
        }
    }

    /// Simulates `403 - bot was blocked by the user`.
    #[must_use]
    pub fn bot_blocked() -> Self {
        Self::Api {
            status: 403,
            description: "Forbidden: bot was blocked by the user".to_owned(),
            retry_after: None,
        }
    }

    /// Simulates `429 - Too Many Requests` with `retry_after` populated on [`Error::Api`].
    #[must_use]
    pub fn rate_limited(retry_after: u64) -> Self {
        Self::Api {
            status: 429,
            description: format!("Too Many Requests: retry after {retry_after}"),
            retry_after: Some(retry_after),
        }
    }

    fn into_error(self) -> Error {
        match self {
            Self::Api {
                status,
                description,
                retry_after,
            } => Error::Api {
                status,
                description,
                retry_after,
            },
            Self::Communication(msg) => Error::Communication(msg),
        }
    }
}

#[derive(Debug, Default)]
struct Record {
    sent: Vec<SentMessage>,
    queued_failures: VecDeque<Failure>,
    updates_response: Option<Value>,
    next_message_id: i64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct FakeState {
    record: Arc<Mutex<Record>>,
}

impl FakeState {
    pub(crate) fn record_send(&self, envelope: &TelegramEnvelope) -> Result<SendOutput, Error> {
        envelope.validate()?;

        let mut rec = self
            .record
            .lock()
            .map_err(|_| Error::Communication("telegram fake lock poisoned".to_owned()))?;

        let chunks = match envelope {
            TelegramEnvelope::Message(m) if m.should_chunk() => Some(
                laravel_rust_telegram_core::TelegramMessage::split_chunks(m.text(), m.chunk_size()),
            ),
            _ => None,
        };

        rec.sent.push(SentMessage {
            method: envelope.method_name().to_owned(),
            chat_id: envelope.chat_id(),
            payload: envelope.to_payload(),
            used_token_override: envelope.token_override().is_some(),
            bot_name: envelope.bot_name().map(str::to_owned),
            chunks: chunks.clone(),
        });

        if let Some(failure) = rec.queued_failures.pop_front() {
            return Err(failure.into_error());
        }

        if let Some(chunk_list) = chunks {
            let mut results = Vec::with_capacity(chunk_list.len());
            for _ in chunk_list {
                rec.next_message_id += 1;
                results.push(json!({
                    "ok": true,
                    "result": { "message_id": rec.next_message_id }
                }));
            }
            Ok(SendOutput::Chunked(results))
        } else if matches!(envelope, TelegramEnvelope::RichMessageDraft(_)) {
            Ok(SendOutput::Single(json!({
                "ok": true,
                "result": true
            })))
        } else {
            rec.next_message_id += 1;
            Ok(SendOutput::Single(json!({
                "ok": true,
                "result": { "message_id": rec.next_message_id }
            })))
        }
    }

    pub(crate) fn record_finalize(&self, draft: &TelegramRichMessageDraft) -> Result<Value, Error> {
        if draft.token_was_omitted_on_serialize() {
            return Err(Error::InvalidToken(
                "per-message raw token overrides cannot be serialized for queued delivery; configure a named bot instead",
            ));
        }
        let mut rec = self
            .record
            .lock()
            .map_err(|_| Error::Communication("telegram fake lock poisoned".to_owned()))?;
        rec.sent.push(SentMessage {
            method: "sendRichMessage".to_owned(),
            chat_id: draft.chat_id(),
            payload: draft.finalize_payload(),
            used_token_override: draft.token_override().is_some(),
            bot_name: draft.bot_name().map(str::to_owned),
            chunks: None,
        });
        if let Some(failure) = rec.queued_failures.pop_front() {
            return Err(failure.into_error());
        }
        rec.next_message_id += 1;
        Ok(json!({
            "ok": true,
            "result": { "message_id": rec.next_message_id }
        }))
    }

    pub(crate) fn record_updates(&self, query: &TelegramUpdates) -> Result<Value, Error> {
        let mut rec = self
            .record
            .lock()
            .map_err(|_| Error::Communication("telegram fake lock poisoned".to_owned()))?;
        rec.sent.push(SentMessage {
            method: "getUpdates".to_owned(),
            chat_id: None,
            payload: query.to_payload(),
            used_token_override: false,
            bot_name: None,
            chunks: None,
        });
        if let Some(failure) = rec.queued_failures.pop_front() {
            return Err(failure.into_error());
        }
        Ok(rec
            .updates_response
            .clone()
            .unwrap_or_else(|| json!({"ok": true, "result": []})))
    }

    fn sent(&self) -> Vec<SentMessage> {
        self.record.lock().map(|r| r.sent.clone()).unwrap_or_default()
    }

    fn push_failure(&self, failure: Failure) {
        if let Ok(mut r) = self.record.lock() {
            r.queued_failures.push_back(failure);
        }
    }

    fn set_updates_response(&self, response: Value) {
        if let Ok(mut r) = self.record.lock() {
            r.updates_response = Some(response);
        }
    }

    fn clear(&self) {
        if let Ok(mut r) = self.record.lock() {
            r.sent.clear();
            r.queued_failures.clear();
            r.updates_response = None;
            r.next_message_id = 0;
        }
    }
}

/// Handle to the installed Telegram fake.
#[derive(Debug, Clone)]
pub struct TelegramFake {
    telegram: Telegram,
}

impl TelegramFake {
    /// Queues a scripted [`Failure`] for the next send attempt.
    pub fn fail_next(&self, failure: Failure) -> &Self {
        if let Some(state) = self.telegram.fake() {
            state.push_failure(failure);
        }
        self
    }

    /// Sets the canned JSON response returned by [`Telegram::updates`].
    pub fn respond_updates(&self, response: Value) -> &Self {
        if let Some(state) = self.telegram.fake() {
            state.set_updates_response(response);
        }
        self
    }

    /// Clears all recorded messages and queued failures.
    pub fn reset(&self) -> &Self {
        if let Some(state) = self.telegram.fake() {
            state.clear();
        }
        self
    }

    /// Returns all recorded messages in send order.
    #[must_use]
    pub fn sent(&self) -> Vec<SentMessage> {
        self.telegram.fake().map(|s| s.sent()).unwrap_or_default()
    }

    /// Returns recorded messages targeting `chat_id`.
    #[must_use]
    pub fn sent_to(&self, chat_id: impl Into<ChatId>) -> Vec<SentMessage> {
        let target = chat_id.into();
        self.sent()
            .into_iter()
            .filter(|m| m.chat_id.as_ref() == Some(&target))
            .collect()
    }

    /// Panics unless exactly `count` messages were recorded.
    #[track_caller]
    pub fn assert_sent_times(&self, count: usize) -> &Self {
        let sent = self.sent();
        assert_eq!(
            sent.len(),
            count,
            "expected {count} Telegram message(s), got {}: {sent:?}",
            sent.len()
        );
        self
    }

    /// Panics unless zero messages were recorded.
    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        self.assert_sent_times(0)
    }

    /// Panics unless at least one recorded message to `chat_id` satisfies `predicate`.
    #[track_caller]
    pub fn assert_sent_to(
        &self,
        chat_id: impl Into<ChatId>,
        predicate: impl Fn(&SentMessage) -> bool,
    ) -> &Self {
        let target = chat_id.into();
        let sent = self.sent_to(target.clone());
        assert!(
            sent.iter().any(predicate),
            "expected a Telegram message to {target:?} matching predicate, got: {sent:?}"
        );
        self
    }
}

/// Installs a fake on the current application's [`Telegram`] service.
///
/// Intercepts sends through [`crate::TelegramChannel`] and [`Telegram::send`] / [`Telegram::finalize_draft`] /
/// [`Telegram::updates`]. Direct calls on [`Telegram::client()`] still use the live transport.
/// Refuses outside `APP_ENV=testing` so production code cannot silence notifications.
///
/// # Errors
///
/// Returns an error if the service cannot be resolved or `APP_ENV` is not `testing`.
pub async fn fake() -> laravel::Result<TelegramFake> {
    let telegram = (*laravel::resolve::<Telegram>().await?).clone();
    if !matches!(laravel::config().app.env, Environment::Testing) {
        return Err(laravel::abort_with(
            500,
            "the Telegram fake can only be installed in the testing environment (APP_ENV=testing)",
        ));
    }
    telegram.set_fake(Some(FakeState::default()));
    Ok(TelegramFake { telegram })
}

/// Removes any installed fake so messages go to the real HTTP transport again.
///
/// # Errors
///
/// Returns an error if the service cannot be resolved.
pub async fn restore() -> laravel::Result<()> {
    let telegram = (*laravel::resolve::<Telegram>().await?).clone();
    telegram.set_fake(None);
    Ok(())
}
