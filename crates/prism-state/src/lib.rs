// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! Records of the operational state of Prism.
//!
//! A record is one piece of information that the family processes: a threat assessment, a trader's
//! position, anything a client brings. It never changes in place. Every step adds a version that says
//! what happened ([`Event`]), when, and which component did it (`by`), so anyone can tell from the
//! record alone what has already been done to it.
//!
//! A record also carries:
//! - **keys**, opaque strings a subscription can match (a grid cell, a trader code, anything); the
//!   family compares them and never interprets them;
//! - **offers**, the actions a person may take on it now, each with an optional deadline. Taking one
//!   adds an [`Event::Acted`] version instead of changing anything.
//!
//! The crate is pure: no clock, no storage, no network. Callers pass the time.

mod name;
mod record;

pub use name::{Actor, Key, Kind, NameError, OfferId, Origin, Subject};
pub use record::{
    Action, Change, Current, Event, MAX_BODY_BYTES, MAX_KEYS, MAX_OFFERS, Offer, Record,
    RecordError, Status, Version,
};
