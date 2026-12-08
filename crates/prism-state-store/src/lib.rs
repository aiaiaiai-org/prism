// © 2026 aiaiaiai · aiaiaiai.org
// SPDX-License-Identifier: Apache-2.0

//! PostgreSQL storage for records.
//!
//! Every write goes through the `prism-state` rules first: a version the contract refuses is never
//! stored, and every read rebuilds the record and checks it again. Writes to one record are
//! serialized by a row lock and guarded by the version the caller saw, so two writers never both win.

use prism_state::{
    Change, Event, Key, Kind, Origin, Record, RecordError, Status, Subject, Version,
};
use serde_json::Value;
use time::OffsetDateTime;
use tokio_postgres::{Client, NoTls, Transaction};

const SCHEMA: &str = "prism_state";
const MIGRATIONS: &[(i32, &str)] = &[(1, include_str!("../migrations/001_records.sql"))];
/// The most records one match or one page of changes returns.
pub const MAX_PAGE: i64 = 500;

/// The store's number for a record. Opaque to everyone else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordId(pub i64);

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Record(#[from] RecordError),
    #[error("no such record")]
    NotFound,
    #[error("the record is at version {actual}, not {expected}")]
    Stale { expected: u32, actual: u32 },
    #[error("another record already has this kind and subject")]
    SubjectTaken(RecordId),
    #[error("a stored version could not be read: {0}")]
    Corrupt(String),
    #[error("database: {0}")]
    Database(#[from] tokio_postgres::Error),
}

/// One version as it entered the store, in global order.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub seq: i64,
    pub record: RecordId,
    pub kind: Kind,
    pub number: u32,
    pub event: Event,
}

/// One version of a record, read on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredVersion {
    pub kind: Kind,
    pub subject: Subject,
    pub issued_by: Origin,
    pub version: Version,
}

/// What `issue` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issued {
    Created(RecordId),
    /// The same record was issued before; nothing changed.
    Existing(RecordId),
}

impl Issued {
    pub fn id(self) -> RecordId {
        match self {
            Self::Created(id) | Self::Existing(id) => id,
        }
    }
}

pub struct Store {
    client: Client,
}

impl Store {
    /// Connects and keeps the connection running on the current Tokio runtime.
    pub async fn connect(url: &str) -> Result<Self, StoreError> {
        Self::connect_with(&url.parse()?).await
    }

    /// Connects with a prepared configuration, e.g. a socket directory, a role and a database.
    pub async fn connect_with(config: &tokio_postgres::Config) -> Result<Self, StoreError> {
        let (client, connection) = config.connect(NoTls).await?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                eprintln!("prism-state-store: connection ended: {error}");
            }
        });
        Ok(Self { client })
    }

    /// Brings the schema to the latest version. Safe to run from several processes at once.
    pub async fn migrate(&mut self) -> Result<(), StoreError> {
        let tx = self.client.transaction().await?;
        tx.batch_execute(&format!(
            "SELECT pg_advisory_xact_lock(hashtext('{SCHEMA}.migrate'));
             CREATE SCHEMA IF NOT EXISTS {SCHEMA};
             CREATE TABLE IF NOT EXISTS {SCHEMA}.migrations (version integer PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now());"
        ))
        .await?;
        for (version, sql) in MIGRATIONS {
            let done = tx
                .query_opt(
                    &format!("SELECT 1 FROM {SCHEMA}.migrations WHERE version = $1"),
                    &[version],
                )
                .await?
                .is_some();
            if !done {
                tx.batch_execute(sql).await?;
                tx.execute(
                    &format!("INSERT INTO {SCHEMA}.migrations (version) VALUES ($1)"),
                    &[version],
                )
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Stores a new record. Issuing the same record again is harmless and returns the existing id;
    /// issuing a different first version for a taken kind and subject is refused.
    pub async fn issue(&mut self, record: &Record) -> Result<Issued, StoreError> {
        let first = record
            .versions()
            .first()
            .expect("a record always has its issued version")
            .clone();
        let record = Record::from_versions(
            record.kind().clone(),
            record.subject().clone(),
            vec![first.clone()],
        )?;
        let tx = self.client.transaction().await?;
        let inserted = tx
            .query_opt(
                &format!(
                    "INSERT INTO {SCHEMA}.records (kind, subject, version, status) VALUES ($1, $2, 1, 'open')
                     ON CONFLICT (kind, subject) DO NOTHING RETURNING id"
                ),
                &[&record.kind().as_str(), &record.subject().as_str()],
            )
            .await?;
        let Some(row) = inserted else {
            let (id, existing) = find_in(&tx, record.kind(), record.subject())
                .await?
                .ok_or(StoreError::NotFound)?;
            let original = &existing.versions()[0];
            // The server stamps each request. Compare the retry using the original issue time.
            let retry = Version {
                at: original.at,
                ..first
            };
            return if original == &retry {
                Ok(Issued::Existing(id))
            } else {
                Err(StoreError::SubjectTaken(id))
            };
        };
        let id = RecordId(row.get(0));
        insert_version(&tx, id, &first).await?;
        replace_keys(&tx, id, record.current(first.at).status, &first.keys).await?;
        tx.commit().await?;
        Ok(Issued::Created(id))
    }

    pub async fn load(&mut self, id: RecordId) -> Result<Record, StoreError> {
        let tx = self.client.transaction().await?;
        let record = load_in(&tx, id, false).await?;
        tx.commit().await?;
        Ok(record)
    }

    /// One stored version with what it belongs to, read by itself: the rest of the record's
    /// history is not loaded. `issued_by` is the origin the first version was written with.
    pub async fn load_version(
        &mut self,
        id: RecordId,
        number: u32,
    ) -> Result<StoredVersion, StoreError> {
        let Ok(number) = i32::try_from(number) else {
            return Err(StoreError::NotFound);
        };
        let row = self
            .client
            .query_opt(
                &format!(
                    "SELECT r.kind, r.subject, v.doc, f.doc -> 'by'
                     FROM {SCHEMA}.records r
                     JOIN {SCHEMA}.versions v ON v.record_id = r.id AND v.number = $2
                     JOIN {SCHEMA}.versions f ON f.record_id = r.id AND f.number = 1
                     WHERE r.id = $1"
                ),
                &[&id.0, &number],
            )
            .await?
            .ok_or(StoreError::NotFound)?;
        let corrupt = |error: &dyn std::fmt::Display| StoreError::Corrupt(error.to_string());
        Ok(StoredVersion {
            kind: Kind::new(row.get::<_, String>(0)).map_err(|error| corrupt(&error))?,
            subject: Subject::new(row.get::<_, String>(1)).map_err(|error| corrupt(&error))?,
            version: serde_json::from_value(row.get(2)).map_err(|error| corrupt(&error))?,
            issued_by: serde_json::from_value(row.get(3)).map_err(|error| corrupt(&error))?,
        })
    }

    pub async fn find(
        &mut self,
        kind: &Kind,
        subject: &Subject,
    ) -> Result<Option<(RecordId, Record)>, StoreError> {
        let tx = self.client.transaction().await?;
        let found = find_in(&tx, kind, subject).await?;
        tx.commit().await?;
        Ok(found)
    }

    /// Adds the next version, provided the record is still at `expected`.
    pub async fn append(
        &mut self,
        id: RecordId,
        expected: u32,
        event: Event,
        at: OffsetDateTime,
        by: Origin,
        change: Change,
    ) -> Result<Version, StoreError> {
        let tx = self.client.transaction().await?;
        let mut record = load_in(&tx, id, true).await?;
        let actual = record.versions().last().map_or(0, |version| version.number);
        if actual != expected {
            return Err(StoreError::Stale { expected, actual });
        }
        let version = record.append(event, at, by, change)?.clone();
        insert_version(&tx, id, &version).await?;
        let status = record.current(at).status;
        tx.execute(
            &format!("UPDATE {SCHEMA}.records SET version = $2, status = $3 WHERE id = $1"),
            &[&id.0, &(version.number as i32), &status_name(status)],
        )
        .await?;
        replace_keys(&tx, id, status, &version.keys).await?;
        tx.commit().await?;
        Ok(version)
    }

    /// Open records whose current keys include any of `keys`, oldest first.
    pub async fn matching(
        &mut self,
        keys: &[Key],
        limit: i64,
    ) -> Result<Vec<RecordId>, StoreError> {
        let keys: Vec<&str> = keys.iter().map(Key::as_str).collect();
        let rows = self
            .client
            .query(
                &format!("SELECT DISTINCT record_id FROM {SCHEMA}.open_keys WHERE key = ANY($1) ORDER BY record_id LIMIT $2"),
                &[&keys, &limit.clamp(1, MAX_PAGE)],
            )
            .await?;
        Ok(rows.iter().map(|row| RecordId(row.get(0))).collect())
    }

    /// Every version stored after `after`, in the order it was stored.
    pub async fn changes(&mut self, after: i64, limit: i64) -> Result<Vec<Entry>, StoreError> {
        let rows = self
            .client
            .query(
                &format!(
                    "SELECT v.seq, v.record_id, r.kind, v.number, v.event FROM {SCHEMA}.versions v
                     JOIN {SCHEMA}.records r ON r.id = v.record_id
                     WHERE v.seq > $1 ORDER BY v.seq LIMIT $2"
                ),
                &[&after, &limit.clamp(1, MAX_PAGE)],
            )
            .await?;
        rows.iter()
            .map(|row| {
                let kind: String = row.get(2);
                let number: i32 = row.get(3);
                let event: String = row.get(4);
                Ok(Entry {
                    seq: row.get(0),
                    record: RecordId(row.get(1)),
                    kind: Kind::new(kind)
                        .map_err(|error| StoreError::Corrupt(error.to_string()))?,
                    number: u32::try_from(number)
                        .map_err(|error| StoreError::Corrupt(error.to_string()))?,
                    event: serde_json::from_value(Value::String(event))
                        .map_err(|error| StoreError::Corrupt(error.to_string()))?,
                })
            })
            .collect()
    }
}

async fn find_in(
    tx: &Transaction<'_>,
    kind: &Kind,
    subject: &Subject,
) -> Result<Option<(RecordId, Record)>, StoreError> {
    let row = tx
        .query_opt(
            &format!("SELECT id FROM {SCHEMA}.records WHERE kind = $1 AND subject = $2"),
            &[&kind.as_str(), &subject.as_str()],
        )
        .await?;
    match row {
        Some(row) => {
            let id = RecordId(row.get(0));
            Ok(Some((id, load_in(tx, id, false).await?)))
        }
        None => Ok(None),
    }
}

async fn load_in(tx: &Transaction<'_>, id: RecordId, lock: bool) -> Result<Record, StoreError> {
    let lock = if lock { " FOR UPDATE" } else { "" };
    let head = tx
        .query_opt(
            &format!("SELECT kind, subject FROM {SCHEMA}.records WHERE id = $1{lock}"),
            &[&id.0],
        )
        .await?
        .ok_or(StoreError::NotFound)?;
    let corrupt = |error: &dyn std::fmt::Display| StoreError::Corrupt(error.to_string());
    let kind = Kind::new(head.get::<_, String>(0)).map_err(|error| corrupt(&error))?;
    let subject = Subject::new(head.get::<_, String>(1)).map_err(|error| corrupt(&error))?;
    let versions = tx
        .query(
            &format!("SELECT doc FROM {SCHEMA}.versions WHERE record_id = $1 ORDER BY number"),
            &[&id.0],
        )
        .await?
        .iter()
        .map(|row| serde_json::from_value::<Version>(row.get(0)).map_err(|error| corrupt(&error)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Record::from_versions(kind, subject, versions)?)
}

async fn insert_version(
    tx: &Transaction<'_>,
    id: RecordId,
    version: &Version,
) -> Result<(), StoreError> {
    let doc =
        serde_json::to_value(version).map_err(|error| StoreError::Corrupt(error.to_string()))?;
    let event = serde_json::to_value(version.event)
        .map_err(|error| StoreError::Corrupt(error.to_string()))?;
    tx.execute(
        &format!("INSERT INTO {SCHEMA}.versions (record_id, number, event, at, doc) VALUES ($1, $2, $3, $4, $5)"),
        &[&id.0, &(version.number as i32), &event.as_str(), &version.at, &doc],
    )
    .await?;
    Ok(())
}

async fn replace_keys(
    tx: &Transaction<'_>,
    id: RecordId,
    status: Status,
    keys: &[Key],
) -> Result<(), StoreError> {
    tx.execute(
        &format!("DELETE FROM {SCHEMA}.open_keys WHERE record_id = $1"),
        &[&id.0],
    )
    .await?;
    if status == Status::Open && !keys.is_empty() {
        let keys: Vec<&str> = keys.iter().map(Key::as_str).collect();
        tx.execute(
            &format!(
                "INSERT INTO {SCHEMA}.open_keys (key, record_id) SELECT unnest($2::text[]), $1"
            ),
            &[&id.0, &keys],
        )
        .await?;
    }
    Ok(())
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Open => "open",
        Status::Resolved => "resolved",
        Status::Expired => "expired",
        Status::Retracted => "retracted",
    }
}
