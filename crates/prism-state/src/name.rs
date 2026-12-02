// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! Validated names. Each is an opaque string with a narrow grammar, checked once at the boundary.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {what}: {reason}")]
pub struct NameError {
    pub what: &'static str,
    pub reason: &'static str,
}

fn lower_word(bytes: &[u8], extra: &[u8]) -> bool {
    !bytes.is_empty()
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || extra.contains(b))
}

fn kind_rule(value: &str) -> bool {
    value.split('.').count() >= 2
        && value
            .split('.')
            .all(|part| lower_word(part.as_bytes(), b"-"))
}

fn offer_rule(value: &str) -> bool {
    lower_word(value.as_bytes(), b"_")
}

fn origin_rule(value: &str) -> bool {
    lower_word(value.as_bytes(), b"-.")
}

fn visible(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic())
}

macro_rules! name {
    ($(#[$doc:meta])* $type:ident, $what:literal, $max:literal, $rule:expr, $reason:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $type(String);

        impl $type {
            pub fn new(value: impl Into<String>) -> Result<Self, NameError> {
                let value = value.into();
                if value.len() > $max {
                    return Err(NameError { what: $what, reason: concat!("longer than ", $max, " bytes") });
                }
                let rule: fn(&str) -> bool = $rule;
                if !rule(&value) {
                    return Err(NameError { what: $what, reason: $reason });
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
            }
        }
    };
}

name!(
    /// What a record is, as dot-separated lowercase words with at least two parts, e.g. `market.position`.
    /// A client chooses its kinds when it registers; the family attaches no meaning to them.
    Kind,
    "kind",
    64,
    kind_rule,
    "use two or more dot-separated lowercase words"
);
name!(
    /// What a record is about, unique within its kind. Opaque visible ASCII.
    Subject,
    "subject",
    128,
    visible,
    "use visible ASCII without spaces"
);
name!(
    /// A value a subscription can match. Opaque visible ASCII.
    Key,
    "key",
    128,
    visible,
    "use visible ASCII without spaces"
);
name!(
    /// One action a record offers, e.g. `follow`.
    OfferId,
    "offer",
    32,
    offer_rule,
    "use a lowercase word with digits or underscores"
);
name!(
    /// The component that produced a version, e.g. `prism-signal` or a client's registered name.
    Origin,
    "origin",
    64,
    origin_rule,
    "use a lowercase word with digits, dots or hyphens"
);
name!(
    /// Who took an action. An opaque reference the client owns; never a name or a chat id in clear.
    Actor,
    "actor",
    128,
    visible,
    "use visible ASCII without spaces"
);
