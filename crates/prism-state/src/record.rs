// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::name::{Actor, Key, Kind, OfferId, Origin, Subject};

/// The largest body a version may carry, serialized.
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// The most keys one version may carry.
pub const MAX_KEYS: usize = 64;
/// The most offers one version may carry.
pub const MAX_OFFERS: usize = 8;

/// What a version did to its record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The record came into being. Only the first version.
    Issued,
    /// The content changed: body, keys or offers.
    Superseded,
    /// A person took one of the open offers. The content stays as it was.
    Acted,
    /// The subject ended the ordinary way (a position closed, an episode over).
    Resolved,
    /// Its time passed without an ending.
    Expired,
    /// It was wrong and is withdrawn.
    Retracted,
}

impl Event {
    /// After a final event nothing more happens to the record and every offer is closed.
    pub fn is_final(self) -> bool {
        matches!(self, Self::Resolved | Self::Expired | Self::Retracted)
    }
}

/// An action a record offers, open until `until` (exclusive) or, without one, until the record ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub id: OfferId,
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub until: Option<OffsetDateTime>,
}

impl Offer {
    fn open_at(&self, at: OffsetDateTime) -> bool {
        self.until.is_none_or(|until| at < until)
    }
}

/// Who took which offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub offer: OfferId,
    pub actor: Actor,
}

/// One step in a record's life. Versions are numbered from 1 without gaps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub number: u32,
    pub event: Event,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub by: Origin,
    pub body: Map<String, Value>,
    pub keys: Vec<Key>,
    pub offers: Vec<Offer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
}

/// What a caller asks to happen next. Content left `None` carries over from the previous version.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    pub body: Option<Map<String, Value>>,
    pub keys: Option<Vec<Key>>,
    pub offers: Option<Vec<Offer>>,
    pub action: Option<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecordError {
    #[error("a record starts with exactly one issued version")]
    NotIssuedFirst,
    #[error("version numbers must count up from 1 without gaps")]
    Numbering,
    #[error("the record has ended; nothing more can happen to it")]
    Ended,
    #[error("time must be in UTC and must not go backwards")]
    Time,
    #[error("the body is larger than {MAX_BODY_BYTES} bytes")]
    BodyTooLarge,
    #[error("at most {MAX_KEYS} keys, sorted and each once")]
    Keys,
    #[error("at most {MAX_OFFERS} offers, each named once")]
    Offers,
    #[error("a superseding version must change the body, the keys or the offers")]
    NothingChanged,
    #[error("only an acted version carries an action, and it changes nothing else")]
    ActionShape,
    #[error("the offer is not open")]
    OfferClosed,
    #[error("this actor has already taken this offer")]
    AlreadyActed,
}

/// Whether the record is still live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    Resolved,
    Expired,
    Retracted,
}

/// The record as it stands now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Current<'a> {
    pub version: u32,
    pub status: Status,
    pub body: &'a Map<String, Value>,
    pub keys: &'a [Key],
    /// Offers still open at the time asked about.
    pub offers: Vec<&'a Offer>,
}

/// A record: what it is, what it is about, and every version it has had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, try_from = "Unchecked")]
pub struct Record {
    kind: Kind,
    subject: Subject,
    versions: Vec<Version>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    kind: Kind,
    subject: Subject,
    versions: Vec<Version>,
}

impl TryFrom<Unchecked> for Record {
    type Error = RecordError;

    fn try_from(raw: Unchecked) -> Result<Self, RecordError> {
        Self::from_versions(raw.kind, raw.subject, raw.versions)
    }
}

impl Record {
    /// A new record with its issued version.
    pub fn issue(
        kind: Kind,
        subject: Subject,
        at: OffsetDateTime,
        by: Origin,
        body: Map<String, Value>,
        keys: Vec<Key>,
        offers: Vec<Offer>,
    ) -> Result<Self, RecordError> {
        let first = Version {
            number: 1,
            event: Event::Issued,
            at,
            by,
            body,
            keys: normalize(keys),
            offers,
            action: None,
        };
        Self::from_versions(kind, subject, vec![first])
    }

    /// Rebuilds a record from stored versions, checking every rule as if each were appended now.
    pub fn from_versions(
        kind: Kind,
        subject: Subject,
        versions: Vec<Version>,
    ) -> Result<Self, RecordError> {
        let mut record = Self {
            kind,
            subject,
            versions: Vec::with_capacity(versions.len()),
        };
        for version in versions {
            record.check(&version)?;
            record.versions.push(version);
        }
        if record.versions.is_empty() {
            return Err(RecordError::NotIssuedFirst);
        }
        Ok(record)
    }

    /// Adds the next version and returns it.
    pub fn append(
        &mut self,
        event: Event,
        at: OffsetDateTime,
        by: Origin,
        change: Change,
    ) -> Result<&Version, RecordError> {
        let last = self.last();
        let final_event = event.is_final();
        let version = Version {
            number: last.number + 1,
            event,
            at,
            by,
            body: change.body.unwrap_or_else(|| last.body.clone()),
            keys: change.keys.map_or_else(|| last.keys.clone(), normalize),
            offers: if final_event {
                Vec::new()
            } else {
                change.offers.unwrap_or_else(|| last.offers.clone())
            },
            action: change.action,
        };
        self.check(&version)?;
        if event == Event::Superseded
            && version.body == last.body
            && version.keys == last.keys
            && version.offers == last.offers
        {
            return Err(RecordError::NothingChanged);
        }
        self.versions.push(version);
        Ok(self.last())
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    pub fn subject(&self) -> &Subject {
        &self.subject
    }

    pub fn versions(&self) -> &[Version] {
        &self.versions
    }

    /// The record as it stands, with the offers still open at `at`.
    pub fn current(&self, at: OffsetDateTime) -> Current<'_> {
        let last = self.last();
        let status = match last.event {
            Event::Resolved => Status::Resolved,
            Event::Expired => Status::Expired,
            Event::Retracted => Status::Retracted,
            _ => Status::Open,
        };
        Current {
            version: last.number,
            status,
            body: &last.body,
            keys: &last.keys,
            offers: last
                .offers
                .iter()
                .filter(|offer| offer.open_at(at))
                .collect(),
        }
    }

    fn last(&self) -> &Version {
        self.versions
            .last()
            .expect("a record always has its issued version")
    }

    fn check(&self, next: &Version) -> Result<(), RecordError> {
        let previous = self.versions.last();
        if next.at.offset() != time::UtcOffset::UTC {
            return Err(RecordError::Time);
        }
        match previous {
            None if next.event != Event::Issued || next.number != 1 => {
                return Err(RecordError::NotIssuedFirst);
            }
            Some(_) if next.event == Event::Issued => return Err(RecordError::NotIssuedFirst),
            Some(last) if last.event.is_final() => return Err(RecordError::Ended),
            Some(last) if next.number != last.number + 1 => return Err(RecordError::Numbering),
            Some(last) if next.at < last.at => return Err(RecordError::Time),
            _ => {}
        }
        if serde_json::to_vec(&next.body).map_or(true, |bytes| bytes.len() > MAX_BODY_BYTES) {
            return Err(RecordError::BodyTooLarge);
        }
        if next.keys.len() > MAX_KEYS || next.keys.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(RecordError::Keys);
        }
        let mut names: Vec<&OfferId> = next.offers.iter().map(|offer| &offer.id).collect();
        names.sort();
        names.dedup();
        if next.offers.len() > MAX_OFFERS
            || names.len() != next.offers.len()
            || (next.event.is_final() && !next.offers.is_empty())
        {
            return Err(RecordError::Offers);
        }
        match (next.event, &next.action, previous) {
            (Event::Acted, Some(action), Some(last)) => {
                if next.body != last.body || next.keys != last.keys || next.offers != last.offers {
                    return Err(RecordError::ActionShape);
                }
                if !last
                    .offers
                    .iter()
                    .any(|offer| offer.id == action.offer && offer.open_at(next.at))
                {
                    return Err(RecordError::OfferClosed);
                }
                if self
                    .versions
                    .iter()
                    .any(|version| version.action.as_ref() == Some(action))
                {
                    return Err(RecordError::AlreadyActed);
                }
            }
            (Event::Acted, _, _) | (_, Some(_), _) => return Err(RecordError::ActionShape),
            _ => {}
        }
        Ok(())
    }
}

/// Keys are a set: sorted, each once.
fn normalize(mut keys: Vec<Key>) -> Vec<Key> {
    keys.sort();
    keys.dedup();
    keys
}
