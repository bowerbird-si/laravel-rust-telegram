//! Location, venue, contact, dice, poll, and updates builders.
//!
//! PHP: `TelegramLocation`, `TelegramVenue`, `TelegramContact`, `TelegramDice`,
//! `TelegramPoll`, and `TelegramUpdates`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::shared::{SharedFields, impl_shared_methods};
use crate::types::{Coordinate, HorizontalAccuracy, ParseModeInput, Payload};

/// Builds a location message sent via `sendLocation`.
///
/// PHP: `NotificationChannels\Telegram\TelegramLocation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramLocation {
    shared: SharedFields,
}

impl Default for TelegramLocation {
    fn default() -> Self {
        Self::create("", "")
    }
}

impl TelegramLocation {
    /// Creates a new location message with latitude and longitude.
    ///
    /// PHP: `TelegramLocation::create($latitude = '', $longitude = '')`.
    #[must_use]
    pub fn create(latitude: impl Into<Coordinate>, longitude: impl Into<Coordinate>) -> Self {
        Self {
            shared: SharedFields::default(),
        }
        .latitude(latitude)
        .longitude(longitude)
    }

    /// Sets `latitude`. PHP: `TelegramLocation::latitude()`.
    #[must_use]
    pub fn latitude(mut self, latitude: impl Into<Coordinate>) -> Self {
        self.shared
            .payload
            .insert("latitude".to_owned(), latitude.into().to_json_value());
        self
    }

    /// Sets `longitude`. PHP: `TelegramLocation::longitude()`.
    #[must_use]
    pub fn longitude(mut self, longitude: impl Into<Coordinate>) -> Self {
        self.shared
            .payload
            .insert("longitude".to_owned(), longitude.into().to_json_value());
        self
    }

    /// Sets `horizontal_accuracy` in meters (0–1500). PHP: `TelegramLocation::horizontalAccuracy()`.
    #[must_use]
    pub fn horizontal_accuracy(mut self, accuracy: impl Into<HorizontalAccuracy>) -> Self {
        self.shared
            .payload
            .insert("horizontal_accuracy".to_owned(), accuracy.into().to_json_value());
        self
    }

    /// Sets `live_period` in seconds. PHP: `TelegramLocation::livePeriod()`.
    #[must_use]
    pub fn live_period(mut self, seconds: i64) -> Self {
        self.shared
            .payload
            .insert("live_period".to_owned(), Value::from(seconds));
        self
    }

    /// Sets `heading` in degrees (1–360). PHP: `TelegramLocation::heading()`.
    #[must_use]
    pub fn heading(mut self, degrees: i64) -> Self {
        self.shared
            .payload
            .insert("heading".to_owned(), Value::from(degrees));
        self
    }

    /// Sets `proximity_alert_radius` in meters. PHP: `TelegramLocation::proximityAlertRadius()`.
    #[must_use]
    pub fn proximity_alert_radius(mut self, meters: i64) -> Self {
        self.shared
            .payload
            .insert("proximity_alert_radius".to_owned(), Value::from(meters));
        self
    }

    /// Returns the complete payload map. PHP: `TelegramLocation::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }
}

impl_shared_methods!(TelegramLocation, shared);

/// Builds a venue message sent via `sendVenue`.
///
/// PHP: `NotificationChannels\Telegram\TelegramVenue`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramVenue {
    shared: SharedFields,
}

impl Default for TelegramVenue {
    fn default() -> Self {
        Self::create("", "", "", "")
    }
}

impl TelegramVenue {
    /// Creates a new venue message.
    ///
    /// PHP: `TelegramVenue::create($latitude = '', $longitude = '', $title = '', $address = '')`.
    #[must_use]
    pub fn create(
        latitude: impl Into<Coordinate>,
        longitude: impl Into<Coordinate>,
        title: impl Into<String>,
        address: impl Into<String>,
    ) -> Self {
        Self {
            shared: SharedFields::default(),
        }
        .latitude(latitude)
        .longitude(longitude)
        .title(title)
        .address(address)
    }

    /// Sets `latitude`. PHP: `TelegramVenue::latitude()`.
    #[must_use]
    pub fn latitude(mut self, latitude: impl Into<Coordinate>) -> Self {
        self.shared
            .payload
            .insert("latitude".to_owned(), latitude.into().to_json_value());
        self
    }

    /// Sets `longitude`. PHP: `TelegramVenue::longitude()`.
    #[must_use]
    pub fn longitude(mut self, longitude: impl Into<Coordinate>) -> Self {
        self.shared
            .payload
            .insert("longitude".to_owned(), longitude.into().to_json_value());
        self
    }

    /// Sets `title`. PHP: `TelegramVenue::title()`.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("title".to_owned(), Value::from(title.into()));
        self
    }

    /// Sets `address`. PHP: `TelegramVenue::address()`.
    #[must_use]
    pub fn address(mut self, address: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("address".to_owned(), Value::from(address.into()));
        self
    }

    /// Sets `foursquare_id`. PHP: `TelegramVenue::foursquareId()`.
    #[must_use]
    pub fn foursquare_id(mut self, id: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("foursquare_id".to_owned(), Value::from(id.into()));
        self
    }

    /// Sets `foursquare_type`. PHP: `TelegramVenue::foursquareType()`.
    #[must_use]
    pub fn foursquare_type(mut self, kind: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("foursquare_type".to_owned(), Value::from(kind.into()));
        self
    }

    /// Sets `google_place_id`. PHP: `TelegramVenue::googlePlaceId()`.
    #[must_use]
    pub fn google_place_id(mut self, id: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("google_place_id".to_owned(), Value::from(id.into()));
        self
    }

    /// Sets `google_place_type`. PHP: `TelegramVenue::googlePlaceType()`.
    #[must_use]
    pub fn google_place_type(mut self, kind: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("google_place_type".to_owned(), Value::from(kind.into()));
        self
    }

    /// Returns the complete payload map. PHP: `TelegramVenue::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }
}

impl_shared_methods!(TelegramVenue, shared);

/// Builds a contact message sent via `sendContact`.
///
/// PHP: `NotificationChannels\Telegram\TelegramContact`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramContact {
    shared: SharedFields,
}

impl Default for TelegramContact {
    fn default() -> Self {
        Self::create("")
    }
}

impl TelegramContact {
    /// Creates a new contact message with a phone number.
    ///
    /// PHP: `TelegramContact::create(string $phoneNumber = '')`.
    #[must_use]
    pub fn create(phone_number: impl Into<String>) -> Self {
        Self {
            shared: SharedFields::default(),
        }
        .phone_number(phone_number)
    }

    /// Sets `phone_number`. PHP: `TelegramContact::phoneNumber()`.
    #[must_use]
    pub fn phone_number(mut self, phone_number: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("phone_number".to_owned(), Value::from(phone_number.into()));
        self
    }

    /// Sets `first_name`. PHP: `TelegramContact::firstName()`.
    #[must_use]
    pub fn first_name(mut self, first_name: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("first_name".to_owned(), Value::from(first_name.into()));
        self
    }

    /// Sets `last_name`. PHP: `TelegramContact::lastName()`.
    #[must_use]
    pub fn last_name(mut self, last_name: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("last_name".to_owned(), Value::from(last_name.into()));
        self
    }

    /// Sets `vcard`. PHP: `TelegramContact::vCard()`.
    #[must_use]
    pub fn vcard(mut self, vcard: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("vcard".to_owned(), Value::from(vcard.into()));
        self
    }

    /// Returns the complete payload map. PHP: `TelegramContact::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }
}

impl_shared_methods!(TelegramContact, shared);

/// Builds an animated dice message sent via `sendDice`.
///
/// PHP: `NotificationChannels\Telegram\TelegramDice`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramDice {
    shared: SharedFields,
}

impl TelegramDice {
    /// Creates a new dice message; if `emoji` is non-empty, sets `emoji`.
    ///
    /// PHP: `TelegramDice::create(string $emoji = '')`.
    #[must_use]
    pub fn create(emoji: impl Into<String>) -> Self {
        let emoji = emoji.into();
        let builder = Self::default();
        if emoji.is_empty() {
            builder
        } else {
            builder.emoji(emoji)
        }
    }

    /// Sets the dice `emoji` (for example `🎲`, `🎯`, `🏀`, `⚽`, `🎳`, `🎰`).
    ///
    /// PHP: `TelegramDice::emoji()`.
    #[must_use]
    pub fn emoji(mut self, emoji: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("emoji".to_owned(), Value::from(emoji.into()));
        self
    }

    /// Returns the complete payload map. PHP: `TelegramDice::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }
}

impl_shared_methods!(TelegramDice, shared);

/// A single choice entry for [`TelegramPoll::choices`]: plain text or a raw `InputPollOption` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum PollChoice {
    /// Plain option text (serialized as `{"text": "..."}`).
    Text(String),
    /// Structured `InputPollOption` JSON value.
    Option(Value),
}

impl PollChoice {
    /// Converts this choice into its Bot API JSON object.
    #[must_use]
    pub fn to_json_value(self) -> Value {
        match self {
            Self::Text(text) => {
                let mut m = Map::new();
                m.insert("text".to_owned(), Value::from(text));
                Value::Object(m)
            }
            Self::Option(v) => v,
        }
    }
}

impl From<&str> for PollChoice {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<String> for PollChoice {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}

impl From<Value> for PollChoice {
    fn from(v: Value) -> Self {
        match v {
            Value::String(s) => Self::Text(s),
            other => Self::Option(other),
        }
    }
}

/// Builds a poll or quiz message sent via `sendPoll`.
///
/// PHP: `NotificationChannels\Telegram\TelegramPoll`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramPoll {
    shared: SharedFields,
}

impl Default for TelegramPoll {
    fn default() -> Self {
        Self::create("")
    }
}

impl TelegramPoll {
    /// Creates a new poll with the given question.
    ///
    /// PHP: `TelegramPoll::create(string $question = '')`.
    #[must_use]
    pub fn create(question: impl Into<String>) -> Self {
        Self {
            shared: SharedFields::default(),
        }
        .question(question)
    }

    /// Sets `question`. PHP: `TelegramPoll::question()`.
    #[must_use]
    pub fn question(mut self, question: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("question".to_owned(), Value::from(question.into()));
        self
    }

    /// Sets `options` as a JSON-encoded array of `InputPollOption` objects.
    ///
    /// PHP: `TelegramPoll::choices(array $choices)`.
    #[must_use]
    pub fn choices<I, C>(mut self, choices: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<PollChoice>,
    {
        let items: Vec<Value> = choices.into_iter().map(|c| c.into().to_json_value()).collect();
        let _ = self.shared.set_json_payload("options", &Value::Array(items));
        self
    }

    /// Sets `description`. PHP: `TelegramPoll::description()`.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("description".to_owned(), Value::from(description.into()));
        self
    }

    /// Sets `description_parse_mode`. PHP: `TelegramPoll::descriptionParseMode()`.
    #[must_use]
    pub fn description_parse_mode(mut self, mode: impl Into<ParseModeInput>) -> Self {
        self.shared.payload.insert(
            "description_parse_mode".to_owned(),
            Value::from(mode.into().as_str().to_owned()),
        );
        self
    }

    /// Sets `description_entities`. PHP: `TelegramPoll::descriptionEntities()`.
    #[must_use]
    pub fn description_entities(mut self, entities: Vec<Value>) -> Self {
        let _ = self
            .shared
            .set_json_payload("description_entities", &Value::Array(entities));
        self
    }

    /// Sets `explanation`. PHP: `TelegramPoll::explanation()`.
    #[must_use]
    pub fn explanation(mut self, explanation: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("explanation".to_owned(), Value::from(explanation.into()));
        self
    }

    /// Sets `explanation_parse_mode`. PHP: `TelegramPoll::explanationParseMode()`.
    #[must_use]
    pub fn explanation_parse_mode(mut self, mode: impl Into<ParseModeInput>) -> Self {
        self.shared.payload.insert(
            "explanation_parse_mode".to_owned(),
            Value::from(mode.into().as_str().to_owned()),
        );
        self
    }

    /// Sets `explanation_entities`. PHP: `TelegramPoll::explanationEntities()`.
    #[must_use]
    pub fn explanation_entities(mut self, entities: Vec<Value>) -> Self {
        let _ = self
            .shared
            .set_json_payload("explanation_entities", &Value::Array(entities));
        self
    }

    /// Sets `type` (`"regular"` or `"quiz"`). PHP: `TelegramPoll::type()`.
    #[must_use]
    pub fn poll_type(mut self, poll_type: impl Into<String>) -> Self {
        self.shared
            .payload
            .insert("type".to_owned(), Value::from(poll_type.into()));
        self
    }

    /// Configures a quiz poll with one or more 0-based correct choice indices.
    ///
    /// PHP: `TelegramPoll::quiz(int|array $correctOptionIds)`.
    #[must_use]
    pub fn quiz<I: IntoIterator<Item = i64>>(mut self, correct_option_ids: I) -> Self {
        let ids: Vec<Value> = correct_option_ids.into_iter().map(Value::from).collect();
        self = self.poll_type("quiz");
        let _ = self
            .shared
            .set_json_payload("correct_option_ids", &Value::Array(ids));
        self
    }

    /// Sets `allows_revoting`. PHP: `TelegramPoll::allowsRevoting()`.
    #[must_use]
    pub fn allows_revoting(mut self, allow: bool) -> Self {
        self.shared
            .payload
            .insert("allows_revoting".to_owned(), Value::from(allow));
        self
    }

    /// Sets `shuffle_options`. PHP: `TelegramPoll::shuffleOptions()`.
    #[must_use]
    pub fn shuffle_options(mut self, shuffle: bool) -> Self {
        self.shared
            .payload
            .insert("shuffle_options".to_owned(), Value::from(shuffle));
        self
    }

    /// Sets `allow_adding_options`. PHP: `TelegramPoll::allowAddingOptions()`.
    #[must_use]
    pub fn allow_adding_options(mut self, allow: bool) -> Self {
        self.shared
            .payload
            .insert("allow_adding_options".to_owned(), Value::from(allow));
        self
    }

    /// Sets `hide_results_until_closes`. PHP: `TelegramPoll::hideResultsUntilCloses()`.
    #[must_use]
    pub fn hide_results_until_closes(mut self, hide: bool) -> Self {
        self.shared
            .payload
            .insert("hide_results_until_closes".to_owned(), Value::from(hide));
        self
    }

    /// Sets `members_only`. PHP: `TelegramPoll::membersOnly()`.
    #[must_use]
    pub fn members_only(mut self, members_only: bool) -> Self {
        self.shared
            .payload
            .insert("members_only".to_owned(), Value::from(members_only));
        self
    }

    /// Sets `country_codes` as a JSON-encoded list of two-letter ISO country codes.
    ///
    /// PHP: `TelegramPoll::countryCodes()`.
    #[must_use]
    pub fn country_codes<I, S>(mut self, codes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let arr: Vec<Value> = codes.into_iter().map(|s| Value::from(s.into())).collect();
        let _ = self.shared.set_json_payload("country_codes", &Value::Array(arr));
        self
    }

    /// Sets `is_anonymous`. PHP: `TelegramPoll::isAnonymous()`.
    #[must_use]
    pub fn is_anonymous(mut self, anonymous: bool) -> Self {
        self.shared
            .payload
            .insert("is_anonymous".to_owned(), Value::from(anonymous));
        self
    }

    /// Sets `allows_multiple_answers`. PHP: `TelegramPoll::allowsMultipleAnswers()`.
    #[must_use]
    pub fn allows_multiple_answers(mut self, allow: bool) -> Self {
        self.shared
            .payload
            .insert("allows_multiple_answers".to_owned(), Value::from(allow));
        self
    }

    /// Sets `open_period` in seconds. PHP: `TelegramPoll::openPeriod()`.
    #[must_use]
    pub fn open_period(mut self, seconds: i64) -> Self {
        self.shared
            .payload
            .insert("open_period".to_owned(), Value::from(seconds));
        self
    }

    /// Sets `close_date` as a Unix timestamp. PHP: `TelegramPoll::closeDate()`.
    #[must_use]
    pub fn close_date(mut self, timestamp: i64) -> Self {
        self.shared
            .payload
            .insert("close_date".to_owned(), Value::from(timestamp));
        self
    }

    /// Sets `media` (`InputPollMedia` object). PHP: `TelegramPoll::media()`.
    #[must_use]
    pub fn media(mut self, media: Value) -> Self {
        let _ = self.shared.set_json_payload("media", &media);
        self
    }

    /// Sets `explanation_media` (`InputPollMedia` object). PHP: `TelegramPoll::explanationMedia()`.
    #[must_use]
    pub fn explanation_media(mut self, media: Value) -> Self {
        let _ = self.shared.set_json_payload("explanation_media", &media);
        self
    }

    /// Returns the complete payload map. PHP: `TelegramPoll::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.shared.to_payload()
    }
}

impl_shared_methods!(TelegramPoll, shared);

/// Builds parameters for the Telegram Bot API `getUpdates` method.
///
/// PHP: `NotificationChannels\Telegram\TelegramUpdates`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelegramUpdates {
    payload: Payload,
}

impl TelegramUpdates {
    /// Creates an empty updates query. PHP: `TelegramUpdates::create()`.
    #[must_use]
    pub fn create() -> Self {
        Self::default()
    }

    /// Limits the number of updates retrieved (1–100). PHP: `TelegramUpdates::limit()`.
    #[must_use]
    pub fn limit(mut self, limit: i64) -> Self {
        self.payload.insert("limit".to_owned(), Value::from(limit));
        self
    }

    /// Requests only the latest update (`offset = -1`). PHP: `TelegramUpdates::latest()`.
    #[must_use]
    pub fn latest(mut self) -> Self {
        self.payload.insert("offset".to_owned(), Value::from(-1));
        self
    }

    /// Merges additional `getUpdates` options (such as `timeout`, `offset`, or `allowed_updates`).
    ///
    /// PHP: `TelegramUpdates::options()`.
    #[must_use]
    pub fn options(mut self, options: Payload) -> Self {
        for (k, v) in options {
            self.payload.insert(k, v);
        }
        self
    }

    /// Returns the payload map. PHP: `TelegramUpdates::toArray()`.
    #[must_use]
    pub fn to_payload(&self) -> Payload {
        self.payload.clone()
    }
}
