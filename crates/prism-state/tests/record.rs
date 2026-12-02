// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

use prism_state::{
    Action, Actor, Change, Event, Key, Kind, Offer, OfferId, Origin, Record, RecordError, Status,
    Subject,
};
use serde_json::{Map, Value, json};
use time::{Duration, OffsetDateTime, macros::datetime};

const T0: OffsetDateTime = datetime!(2026-12-02 08:00 UTC);

fn body(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

fn offer(id: &str, until: Option<OffsetDateTime>) -> Offer {
    Offer {
        id: OfferId::new(id).unwrap(),
        until,
    }
}

fn record() -> Record {
    Record::issue(
        Kind::new("example.position").unwrap(),
        Subject::new("trader-1/position-7").unwrap(),
        T0,
        Origin::new("client-a").unwrap(),
        body(json!({"side": "long"})),
        vec![
            Key::new("trader-1").unwrap(),
            Key::new("instrument-x").unwrap(),
            Key::new("trader-1").unwrap(),
        ],
        vec![offer("follow", Some(T0 + Duration::minutes(15)))],
    )
    .unwrap()
}

fn act(actor: &str) -> Change {
    Change {
        action: Some(Action {
            offer: OfferId::new("follow").unwrap(),
            actor: Actor::new(actor).unwrap(),
        }),
        ..Change::default()
    }
}

fn by(name: &str) -> Origin {
    Origin::new(name).unwrap()
}

#[test]
fn an_issued_record_is_open_with_its_offer_and_sorted_keys() {
    let record = record();
    let now = record.current(T0);
    assert_eq!((now.version, now.status), (1, Status::Open));
    assert_eq!(
        now.keys.iter().map(Key::as_str).collect::<Vec<_>>(),
        ["instrument-x", "trader-1"]
    );
    assert_eq!(now.offers.len(), 1);
    assert!(
        record.current(T0 + Duration::minutes(15)).offers.is_empty(),
        "an offer closes at its deadline"
    );
}

#[test]
fn acting_adds_a_version_once_per_actor_and_only_while_the_offer_is_open() {
    let mut record = record();
    let version = record
        .append(
            Event::Acted,
            T0 + Duration::minutes(1),
            by("prism-hub"),
            act("owner-a"),
        )
        .unwrap();
    assert_eq!((version.number, version.event), (2, Event::Acted));
    assert_eq!(
        record.append(
            Event::Acted,
            T0 + Duration::minutes(2),
            by("prism-hub"),
            act("owner-a")
        ),
        Err(RecordError::AlreadyActed)
    );
    record
        .append(
            Event::Acted,
            T0 + Duration::minutes(2),
            by("prism-hub"),
            act("owner-b"),
        )
        .unwrap();
    assert_eq!(
        record.append(
            Event::Acted,
            T0 + Duration::minutes(15),
            by("prism-hub"),
            act("owner-c")
        ),
        Err(RecordError::OfferClosed)
    );
    let mut changing = act("owner-d");
    changing.body = Some(body(json!({"side": "short"})));
    assert_eq!(
        record.append(
            Event::Acted,
            T0 + Duration::minutes(3),
            by("prism-hub"),
            changing
        ),
        Err(RecordError::ActionShape)
    );
}

#[test]
fn a_final_event_closes_offers_and_ends_the_record() {
    let mut record = record();
    record
        .append(
            Event::Superseded,
            T0 + Duration::minutes(1),
            by("processor"),
            Change {
                body: Some(body(json!({"side": "long", "size": 2}))),
                ..Change::default()
            },
        )
        .unwrap();
    let ended = record
        .append(
            Event::Resolved,
            T0 + Duration::hours(22),
            by("client-a"),
            Change::default(),
        )
        .unwrap();
    assert!(ended.offers.is_empty());
    let now = record.current(T0 + Duration::hours(22));
    assert_eq!(
        (now.status, now.body["size"].clone()),
        (Status::Resolved, json!(2))
    );
    assert_eq!(
        record.append(
            Event::Superseded,
            T0 + Duration::hours(23),
            by("client-a"),
            Change::default()
        ),
        Err(RecordError::Ended)
    );
    assert_eq!(
        record.append(
            Event::Acted,
            T0 + Duration::hours(23),
            by("prism-hub"),
            act("owner-a")
        ),
        Err(RecordError::Ended)
    );
}

#[test]
fn rules_on_time_issue_changes_and_shape() {
    let mut record = record();
    assert_eq!(
        record.append(
            Event::Superseded,
            T0 - Duration::seconds(1),
            by("x-y"),
            Change::default()
        ),
        Err(RecordError::Time)
    );
    assert_eq!(
        record.append(Event::Superseded, T0, by("x-y"), Change::default()),
        Err(RecordError::NothingChanged)
    );
    assert_eq!(
        record.append(Event::Issued, T0, by("x-y"), Change::default()),
        Err(RecordError::NotIssuedFirst)
    );
    let two = vec![offer("follow", None), offer("follow", None)];
    assert_eq!(
        record.append(
            Event::Superseded,
            T0,
            by("x-y"),
            Change {
                offers: Some(two),
                ..Change::default()
            }
        ),
        Err(RecordError::Offers)
    );
    let offset = T0.to_offset(time::macros::offset!(+2));
    assert_eq!(
        record.append(
            Event::Superseded,
            offset,
            by("x-y"),
            Change {
                keys: Some(vec![]),
                ..Change::default()
            }
        ),
        Err(RecordError::Time)
    );
    assert_eq!(
        record.append(Event::Superseded, T0, by("x-y"), act("owner-a")),
        Err(RecordError::ActionShape)
    );
    let big = body(json!({"blob": "x".repeat(prism_state::MAX_BODY_BYTES)}));
    assert_eq!(
        record.append(
            Event::Superseded,
            T0,
            by("x-y"),
            Change {
                body: Some(big),
                ..Change::default()
            }
        ),
        Err(RecordError::BodyTooLarge)
    );
}

#[test]
fn json_round_trips_and_stored_versions_are_checked_again() {
    let mut record = record();
    record
        .append(
            Event::Acted,
            T0 + Duration::minutes(1),
            by("prism-hub"),
            act("owner-a"),
        )
        .unwrap();
    let text = serde_json::to_string(&record).unwrap();
    assert!(text.contains(r#""event":"acted""#) && text.contains(r#""at":"2026-12-02T08:01:00Z""#));
    let back: Record = serde_json::from_str(&text).unwrap();
    assert_eq!(back, record);

    let mut tampered: Value = serde_json::from_str(&text).unwrap();
    tampered["versions"][1]["action"]["actor"] = json!("owner-a");
    let again = tampered["versions"][1].clone();
    tampered["versions"].as_array_mut().unwrap().push(again);
    tampered["versions"][2]["number"] = json!(3);
    assert!(
        serde_json::from_value::<Record>(tampered)
            .unwrap_err()
            .to_string()
            .contains("already taken")
    );
    assert!(
        serde_json::from_value::<Record>(json!({"kind": "x", "subject": "s", "versions": []}))
            .is_err(),
        "a kind needs two parts"
    );
    assert!(
        serde_json::from_value::<Record>(json!({"kind": "a.b", "subject": "s", "versions": []}))
            .is_err(),
        "a record needs its issued version"
    );
}

#[test]
fn names_reject_what_could_carry_meaning_or_break_matching() {
    assert!(Kind::new("market.position").is_ok());
    assert!(Kind::new("Market.Position").is_err());
    assert!(Key::new("has space").is_err());
    assert!(Key::new("").is_err());
    assert!(OfferId::new("follow-now").is_err());
    assert!(Origin::new("prism-signal").is_ok());
    assert!(Subject::new("x".repeat(129)).is_err());
}
