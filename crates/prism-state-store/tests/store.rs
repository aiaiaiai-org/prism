// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! Runs against a disposable PostgreSQL named by PRISM_TEST_DATABASE_URL: it drops and rebuilds the
//! `prism_state` schema. Without the variable the tests are skipped locally and fail in CI.

use prism_state::{
    Action, Actor, Change, Event, Key, Kind, Offer, OfferId, Origin, Record, RecordError, Subject,
};
use prism_state_store::{Issued, Store, StoreError};
use serde_json::json;
use time::{Duration, OffsetDateTime, macros::datetime};
use tokio::sync::Mutex;

const T0: OffsetDateTime = datetime!(2026-12-02 08:00 UTC);
static DATABASE: Mutex<()> = Mutex::const_new(());

async fn store() -> Option<Store> {
    let Ok(url) = std::env::var("PRISM_TEST_DATABASE_URL") else {
        assert!(
            std::env::var_os("CI").is_none(),
            "PRISM_TEST_DATABASE_URL is required in CI"
        );
        eprintln!("skipped: set PRISM_TEST_DATABASE_URL to a disposable database");
        return None;
    };
    let mut store = Store::connect(&url).await.unwrap();
    let (client, connection) = tokio_postgres::connect(&url, tokio_postgres::NoTls)
        .await
        .unwrap();
    tokio::spawn(connection);
    client
        .batch_execute("DROP SCHEMA IF EXISTS prism_state CASCADE")
        .await
        .unwrap();
    store.migrate().await.unwrap();
    store.migrate().await.unwrap();
    Some(store)
}

fn record(subject: &str, keys: &[&str]) -> Record {
    record_at(subject, keys, T0)
}

fn record_at(subject: &str, keys: &[&str], at: OffsetDateTime) -> Record {
    Record::issue(
        Kind::new("example.position").unwrap(),
        Subject::new(subject).unwrap(),
        at,
        Origin::new("client-a").unwrap(),
        json!({"side": "long"}).as_object().cloned().unwrap(),
        keys.iter().map(|key| Key::new(*key).unwrap()).collect(),
        vec![Offer {
            id: OfferId::new("follow").unwrap(),
            until: None,
        }],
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

#[tokio::test]
async fn issue_is_idempotent_and_a_different_first_version_is_refused() {
    let _lock = DATABASE.lock().await;
    let Some(mut store) = store().await else {
        return;
    };
    let id = match store.issue(&record("s-1", &["a"])).await.unwrap() {
        Issued::Created(id) => id,
        other => panic!("expected a new record, got {other:?}"),
    };
    assert_eq!(
        store
            .issue(&record_at("s-1", &["a"], T0 + Duration::seconds(5)))
            .await
            .unwrap(),
        Issued::Existing(id)
    );
    assert!(
        matches!(store.issue(&record("s-1", &["b"])).await, Err(StoreError::SubjectTaken(taken)) if taken == id)
    );
    let (found, loaded) = store
        .find(
            &Kind::new("example.position").unwrap(),
            &Subject::new("s-1").unwrap(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!((found, loaded), (id, record("s-1", &["a"])));
}

#[tokio::test]
async fn appends_follow_the_contract_and_the_version_the_caller_saw() {
    let _lock = DATABASE.lock().await;
    let Some(mut store) = store().await else {
        return;
    };
    let id = store.issue(&record("s-2", &["a", "b"])).await.unwrap().id();
    let hub = Origin::new("prism-hub").unwrap();
    let acted = store
        .append(
            id,
            1,
            Event::Acted,
            T0 + Duration::minutes(1),
            hub.clone(),
            act("owner-a"),
        )
        .await
        .unwrap();
    assert_eq!(acted.number, 2);
    assert!(matches!(
        store
            .append(
                id,
                1,
                Event::Acted,
                T0 + Duration::minutes(2),
                hub.clone(),
                act("owner-b")
            )
            .await,
        Err(StoreError::Stale {
            expected: 1,
            actual: 2
        })
    ));
    assert!(matches!(
        store
            .append(
                id,
                2,
                Event::Acted,
                T0 + Duration::minutes(2),
                hub.clone(),
                act("owner-a")
            )
            .await,
        Err(StoreError::Record(RecordError::AlreadyActed))
    ));
    let loaded = store.load(id).await.unwrap();
    assert_eq!(loaded.versions().len(), 2);
    assert_eq!(
        loaded.versions()[1].action.as_ref().unwrap().actor.as_str(),
        "owner-a"
    );
}

#[tokio::test]
async fn only_open_records_match_their_current_keys_and_changes_come_in_order() {
    let _lock = DATABASE.lock().await;
    let Some(mut store) = store().await else {
        return;
    };
    let first = store
        .issue(&record("s-3", &["cell-1", "trader-1"]))
        .await
        .unwrap()
        .id();
    let second = store
        .issue(&record("s-4", &["trader-1"]))
        .await
        .unwrap()
        .id();
    let key = |value: &str| Key::new(value).unwrap();
    assert_eq!(
        store.matching(&[key("trader-1")], 10).await.unwrap(),
        vec![first, second]
    );
    assert_eq!(
        store
            .matching(&[key("cell-1"), key("none")], 10)
            .await
            .unwrap(),
        vec![first]
    );

    let client = Origin::new("client-a").unwrap();
    let moved = Change {
        keys: Some(vec![key("cell-2")]),
        ..Change::default()
    };
    store
        .append(
            first,
            1,
            Event::Superseded,
            T0 + Duration::minutes(1),
            client.clone(),
            moved,
        )
        .await
        .unwrap();
    assert_eq!(store.matching(&[key("cell-1")], 10).await.unwrap(), vec![]);
    assert_eq!(
        store.matching(&[key("cell-2")], 10).await.unwrap(),
        vec![first]
    );
    store
        .append(
            second,
            1,
            Event::Resolved,
            T0 + Duration::hours(1),
            client,
            Change::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        store.matching(&[key("trader-1")], 10).await.unwrap(),
        vec![]
    );

    let changes = store.changes(0, 10).await.unwrap();
    let seen: Vec<_> = changes
        .iter()
        .map(|entry| (entry.record, entry.number, entry.event))
        .collect();
    assert_eq!(
        seen,
        vec![
            (first, 1, Event::Issued),
            (second, 1, Event::Issued),
            (first, 2, Event::Superseded),
            (second, 2, Event::Resolved)
        ]
    );
    assert_eq!(store.changes(changes[1].seq, 10).await.unwrap().len(), 2);
    assert!(matches!(
        store.load(prism_state_store::RecordId(999)).await,
        Err(StoreError::NotFound)
    ));
}
