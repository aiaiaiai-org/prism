// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! Runs the routes against a disposable PostgreSQL named by PRISM_TEST_DATABASE_URL (it drops the
//! `prism_state` schema). Skipped locally without it; required in CI.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use prism_state_server::router;
use prism_state_store::Store;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime, macros::datetime};
use tower::ServiceExt;

static DATABASE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const T0: OffsetDateTime = datetime!(2026-12-02 08:00 UTC);

async fn app(now: OffsetDateTime) -> Option<axum::Router> {
    let Ok(url) = std::env::var("PRISM_TEST_DATABASE_URL") else {
        assert!(
            std::env::var_os("CI").is_none(),
            "PRISM_TEST_DATABASE_URL is required in CI"
        );
        eprintln!("skipped: set PRISM_TEST_DATABASE_URL to a disposable database");
        return None;
    };
    let (client, connection) = tokio_postgres::connect(&url, tokio_postgres::NoTls)
        .await
        .unwrap();
    tokio::spawn(connection);
    client
        .batch_execute("DROP SCHEMA IF EXISTS prism_state CASCADE")
        .await
        .unwrap();
    let mut store = Store::connect(&url).await.unwrap();
    store.migrate().await.unwrap();
    Some(router(store, Arc::new(move || now)))
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn opening() -> Value {
    json!({"kind": "example.position", "subject": "t-1/p-7", "by": "client-a", "body": {"side": "long"},
           "keys": ["t-1"], "offers": [{"id": "follow", "until": "2026-12-02T08:15:00Z"}]})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_record_is_issued_acted_on_once_and_followed_in_order() {
    let _lock = DATABASE.lock().await;
    let Some(app) = app(T0).await else { return };
    let (status, issued) = call(&app, "POST", "/v1/records", Some(opening())).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = issued["id"].as_i64().unwrap();
    assert_eq!(issued["current"]["status"], "open");
    assert_eq!(
        issued["record"]["versions"][0]["at"], "2026-12-02T08:00:00Z",
        "the service stamps the time"
    );
    assert_eq!(
        call(&app, "POST", "/v1/records", Some(opening())).await.0,
        StatusCode::OK,
        "issuing again is harmless"
    );

    let act = |actor: &str, expected: u32| json!({"expected": expected, "event": "acted", "by": "prism-hub", "action": {"offer": "follow", "actor": actor}});
    let (status, acted) = call(
        &app,
        "POST",
        &format!("/v1/records/{id}/versions"),
        Some(act("owner-a", 1)),
    )
    .await;
    assert_eq!(
        (status, acted["version"]["number"].clone()),
        (StatusCode::OK, json!(2))
    );
    let (status, stale) = call(
        &app,
        "POST",
        &format!("/v1/records/{id}/versions"),
        Some(act("owner-b", 1)),
    )
    .await;
    assert_eq!(
        (status, stale["error"].clone()),
        (StatusCode::CONFLICT, json!("stale_version"))
    );
    let (status, twice) = call(
        &app,
        "POST",
        &format!("/v1/records/{id}/versions"),
        Some(act("owner-a", 2)),
    )
    .await;
    assert_eq!(
        (status, twice["error"].clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, json!("already_acted"))
    );

    let (_, found) = call(
        &app,
        "GET",
        "/v1/records?kind=example.position&subject=t-1%2Fp-7",
        None,
    )
    .await;
    assert_eq!(found["id"].as_i64(), Some(id));
    let (_, matched) = call(
        &app,
        "POST",
        "/v1/match",
        Some(json!({"keys": ["t-1", "nothing"]})),
    )
    .await;
    assert_eq!(matched["records"], json!([id]));
    let (_, changes) = call(&app, "GET", "/v1/changes?after=0&limit=10", None).await;
    let events: Vec<_> = changes["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["event"].clone())
        .collect();
    assert_eq!(events, vec![json!("issued"), json!("acted")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_can_be_read_as_its_exact_immutable_version() {
    let _lock = DATABASE.lock().await;
    let Some(app) = app(T0).await else { return };
    let (_, issued) = call(&app, "POST", "/v1/records", Some(opening())).await;
    let id = issued["id"].as_i64().unwrap();
    let (status, _) = call(
        &app,
        "POST",
        &format!("/v1/records/{id}/versions"),
        Some(json!({"expected": 1, "event": "superseded", "by": "client-a", "body": {"side": "long", "size": "2"}})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, first) = call(&app, "GET", &format!("/v1/records/{id}/versions/1"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["kind"], "example.position");
    assert_eq!(first["subject"], "t-1/p-7");
    assert_eq!(first["issued_by"], "client-a");
    assert_eq!(first["version"], issued["record"]["versions"][0]);

    let (status, second) = call(&app, "GET", &format!("/v1/records/{id}/versions/2"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["version"]["event"], "superseded");
    assert_eq!(second["version"]["body"]["size"], "2");

    let (status, error) = call(
        &app,
        "GET",
        &format!("/v1/records/{}/versions/1", id + 1000),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"], "not_found");

    for number in [0, 3] {
        let (status, error) = call(
            &app,
            "GET",
            &format!("/v1/records/{id}/versions/{number}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["error"], "not_found");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_input_and_closed_offers_are_named() {
    let _lock = DATABASE.lock().await;
    let Some(app) = app(T0 + Duration::minutes(20)).await else {
        return;
    };
    let (_, issued) = call(&app, "POST", "/v1/records", Some(opening())).await;
    let id = issued["id"].as_i64().unwrap();
    assert_eq!(
        issued["current"]["offers"],
        json!([]),
        "the offer had already closed"
    );
    let act = json!({"expected": 1, "event": "acted", "by": "prism-hub", "action": {"offer": "follow", "actor": "owner-a"}});
    let (status, closed) = call(
        &app,
        "POST",
        &format!("/v1/records/{id}/versions"),
        Some(act),
    )
    .await;
    assert_eq!(
        (status, closed["error"].clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, json!("offer_closed"))
    );

    let mut wrong = opening();
    wrong["kind"] = json!("Position");
    assert_eq!(
        call(&app, "POST", "/v1/records", Some(wrong)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut extra = opening();
    extra["at"] = json!("2020-01-01T00:00:00Z");
    assert_eq!(
        call(&app, "POST", "/v1/records", Some(extra)).await.0,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a caller cannot set the time"
    );
    assert_eq!(
        call(&app, "GET", "/v1/records/999", None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(call(&app, "GET", "/healthz", None).await.0, StatusCode::OK);
}
