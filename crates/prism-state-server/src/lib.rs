// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! The Prism state service: records over HTTP, for the hub only.
//!
//! It listens on a Unix socket and nowhere else: whoever can open the socket file is the hub, so no
//! token exists to leak. The service stamps every version with its own clock; a time from a source
//! belongs in the body.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use prism_state::{Action, Change, Event, Key, Kind, Offer, Origin, Record, RecordError, Subject};
use prism_state_store::{Issued, RecordId, Store, StoreError};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use tokio::sync::Mutex;

/// A request body larger than this is refused before it is read.
pub const MAX_REQUEST_BYTES: usize = 128 * 1024;

pub type Clock = Arc<dyn Fn() -> OffsetDateTime + Send + Sync>;

#[derive(Clone)]
struct App {
    store: Arc<Mutex<Store>>,
    clock: Clock,
}

/// The routes. One store connection serves requests one at a time.
pub fn router(store: Store, clock: Clock) -> Router {
    let app = App {
        store: Arc::new(Mutex::new(store)),
        clock,
    };
    Router::new()
        .route("/healthz", get(|| async { Json(json!({"status": "ok"})) }))
        .route("/v1/records", post(issue).get(find))
        .route("/v1/records/{id}", get(load))
        .route("/v1/records/{id}/versions", post(append))
        .route("/v1/records/{id}/versions/{number}", get(load_version))
        .route("/v1/match", post(matching))
        .route("/v1/changes", get(changes))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(app)
}

/// The current time, to the microsecond PostgreSQL keeps.
pub fn system_clock() -> Clock {
    Arc::new(|| {
        let now = OffsetDateTime::now_utc();
        now.replace_nanosecond(now.nanosecond() / 1_000 * 1_000)
            .expect("a truncated nanosecond is valid")
    })
}

struct Failure(StatusCode, &'static str, String);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1, "message": self.2}))).into_response()
    }
}

impl From<StoreError> for Failure {
    fn from(error: StoreError) -> Self {
        let message = error.to_string();
        match error {
            StoreError::NotFound => Self(StatusCode::NOT_FOUND, "not_found", message),
            StoreError::Stale { .. } => Self(StatusCode::CONFLICT, "stale_version", message),
            StoreError::SubjectTaken(_) => Self(StatusCode::CONFLICT, "subject_taken", message),
            StoreError::Record(error) => error.into(),
            StoreError::Corrupt(_) | StoreError::Database(_) => {
                eprintln!("prism-state: {message}");
                Self(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "store_unavailable",
                    "the store cannot answer now".into(),
                )
            }
        }
    }
}

impl From<RecordError> for Failure {
    fn from(error: RecordError) -> Self {
        let code = match error {
            RecordError::OfferClosed => "offer_closed",
            RecordError::AlreadyActed => "already_acted",
            RecordError::Ended => "record_ended",
            _ => "invalid_version",
        };
        Self(StatusCode::UNPROCESSABLE_ENTITY, code, error.to_string())
    }
}

fn view(id: RecordId, record: &Record, at: OffsetDateTime) -> Value {
    json!({"id": id.0, "record": record, "current": record.current(at)})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueRequest {
    kind: Kind,
    subject: Subject,
    by: Origin,
    body: Map<String, Value>,
    #[serde(default)]
    keys: Vec<Key>,
    #[serde(default)]
    offers: Vec<Offer>,
}

async fn issue(
    State(app): State<App>,
    Json(request): Json<IssueRequest>,
) -> Result<Response, Failure> {
    let at = (app.clock)();
    let record = Record::issue(
        request.kind,
        request.subject,
        at,
        request.by,
        request.body,
        request.keys,
        request.offers,
    )?;
    let mut store = app.store.lock().await;
    let issued = store.issue(&record).await?;
    let stored = store.load(issued.id()).await?;
    let status = if matches!(issued, Issued::Created(_)) {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(view(issued.id(), &stored, at))).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindQuery {
    kind: Kind,
    subject: Subject,
}

async fn find(
    State(app): State<App>,
    Query(query): Query<FindQuery>,
) -> Result<Json<Value>, Failure> {
    let found = app
        .store
        .lock()
        .await
        .find(&query.kind, &query.subject)
        .await?;
    let (id, record) = found.ok_or(StoreError::NotFound)?;
    Ok(Json(view(id, &record, (app.clock)())))
}

async fn load(State(app): State<App>, Path(id): Path<i64>) -> Result<Json<Value>, Failure> {
    let record = app.store.lock().await.load(RecordId(id)).await?;
    Ok(Json(view(RecordId(id), &record, (app.clock)())))
}

/// Read exactly the version named by the change feed, not whatever is current now.
async fn load_version(
    State(app): State<App>,
    Path((id, number)): Path<(i64, u32)>,
) -> Result<Json<Value>, Failure> {
    let record = app.store.lock().await.load(RecordId(id)).await?;
    let version = record
        .versions()
        .iter()
        .find(|version| version.number == number)
        .ok_or(StoreError::NotFound)?;
    Ok(Json(json!({
        "id": id,
        "kind": record.kind(),
        "subject": record.subject(),
        "issued_by": &record.versions()[0].by,
        "version": version
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendRequest {
    expected: u32,
    event: Event,
    by: Origin,
    body: Option<Map<String, Value>>,
    keys: Option<Vec<Key>>,
    offers: Option<Vec<Offer>>,
    action: Option<Action>,
}

async fn append(
    State(app): State<App>,
    Path(id): Path<i64>,
    Json(request): Json<AppendRequest>,
) -> Result<Json<Value>, Failure> {
    let change = Change {
        body: request.body,
        keys: request.keys,
        offers: request.offers,
        action: request.action,
    };
    let at = (app.clock)();
    let version = app
        .store
        .lock()
        .await
        .append(
            RecordId(id),
            request.expected,
            request.event,
            at,
            request.by,
            change,
        )
        .await?;
    Ok(Json(json!({"id": id, "version": version})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatchRequest {
    keys: Vec<Key>,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    100
}

async fn matching(
    State(app): State<App>,
    Json(request): Json<MatchRequest>,
) -> Result<Json<Value>, Failure> {
    let ids = app
        .store
        .lock()
        .await
        .matching(&request.keys, request.limit)
        .await?;
    Ok(Json(
        json!({"records": ids.iter().map(|id| id.0).collect::<Vec<_>>()}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangesQuery {
    #[serde(default)]
    after: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

async fn changes(
    State(app): State<App>,
    Query(query): Query<ChangesQuery>,
) -> Result<Json<Value>, Failure> {
    let entries = app
        .store
        .lock()
        .await
        .changes(query.after, query.limit)
        .await?;
    let changes: Vec<Value> = entries
        .iter()
        .map(|entry| json!({"seq": entry.seq, "id": entry.record.0, "kind": entry.kind, "number": entry.number, "event": entry.event}))
        .collect();
    Ok(Json(json!({"changes": changes})))
}
