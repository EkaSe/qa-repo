//! Metadata-only standalone execution. Markdown is read when creating or adding membership.
use crate::{
    Catalog, ExecutionSource, Identity, ResultStatus, RunError, RunState, ValidationMode,
    error::{Error, error},
    local_identity::{Attribution, now},
    result_policy,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;

mod history;
pub use history::case_history;

const SCHEMA: &str = "
    CREATE TABLE runs (
        id TEXT PRIMARY KEY NOT NULL,
        name TEXT,
        created_at TEXT NOT NULL,
        closed_at TEXT,
        commit_id TEXT,
        binding_revision INTEGER NOT NULL DEFAULT 0 CHECK (binding_revision >= 0)
    ) STRICT;
    CREATE TABLE members (
        run_id TEXT NOT NULL REFERENCES runs(id),
        case_id TEXT NOT NULL,
        label TEXT NOT NULL,
        original_path TEXT NOT NULL,
        included INTEGER NOT NULL DEFAULT 1 CHECK (included IN (0, 1)),
        PRIMARY KEY (run_id, case_id)
    ) STRICT;
    CREATE TABLE results (
        run_id TEXT NOT NULL,
        case_id TEXT NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('not_run','passed','failed','skipped','blocked')),
        details TEXT,
        revision INTEGER NOT NULL CHECK (revision > 0),
        execution_source TEXT CHECK (execution_source IN ('manual','agent','automation')),
        attribution TEXT NOT NULL,
        PRIMARY KEY (run_id, case_id),
        FOREIGN KEY (run_id, case_id) REFERENCES members(run_id, case_id),
        CHECK ((status = 'not_run') = (execution_source IS NULL))
    ) STRICT;
    PRAGMA application_id = 1363235377;
";
const CASE_ATTRIBUTES_SCHEMA: &str = "
    CREATE TABLE case_attributes (
        case_id TEXT NOT NULL,
        source TEXT NOT NULL CHECK (source IN ('automation', 'agent')),
        enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
        PRIMARY KEY (case_id, source)
    ) STRICT;
    PRAGMA user_version = 5;
";
const APPLICATION_ID: i32 = 1363235377; // QAR1
const SCHEMA_VERSION: i32 = 5;

#[derive(Clone, Copy)]
pub enum CaseAttribute {
    Automated,
    AgentExecuted,
}

impl CaseAttribute {
    fn source(self) -> &'static str {
        match self {
            Self::Automated => "automation",
            Self::AgentExecuted => "agent",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CaseAttributes {
    pub automated: bool,
    pub agent_executed: bool,
}

#[derive(Debug)]
pub enum CreateError {
    InvalidCatalog(Box<Catalog>),
    Failed(Error),
}

impl From<Error> for CreateError {
    fn from(value: Error) -> Self {
        Self::Failed(value)
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RunSummary {
    pub id: Uuid,
    pub name: Option<String>,
    pub created_at: String,
    pub closed_at: Option<String>,
    pub state: RunState,
    pub case_count: i64,
    pub completed: i64,
    pub counts: Counts,
    pub commit_id: Option<String>,
    #[serde(
        serialize_with = "serialize_revision",
        deserialize_with = "deserialize_revision"
    )]
    pub binding_revision: u64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Counts {
    pub passed: i64,
    pub failed: i64,
    pub skipped: i64,
    pub blocked: i64,
    pub not_run: i64,
}

#[derive(Debug, Serialize)]
pub struct ExecutionCounts {
    pub manual: i64,
    pub agent: i64,
    pub automation: i64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Case {
    pub id: String,
    pub label: String,
    pub original_path: String,
    pub result: Option<Result>,
    pub included: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Result {
    pub status: ResultStatus,
    pub details: Option<Value>,
    #[serde(
        serialize_with = "serialize_revision",
        deserialize_with = "deserialize_revision"
    )]
    pub revision: u64,
    pub execution_source: Option<ExecutionSource>,
    pub attribution: Attribution,
}

fn serialize_revision<S: serde::Serializer>(
    revision: &u64,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(revision)
}

fn deserialize_revision<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<u64, D::Error> {
    let revision = String::deserialize(deserializer)?;
    revision.parse().map_err(serde::de::Error::custom)
}

type Outcome<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Change {
    Record {
        status: ResultStatus,
        source: ExecutionSource,
        details: Option<Value>,
    },
    Overwrite {
        expected: u64,
        status: ResultStatus,
        source: ExecutionSource,
        details: Option<Value>,
    },
    SetStatus {
        expected: u64,
        status: ResultStatus,
        source: ExecutionSource,
    },
    Comment {
        expected: u64,
        comment: Option<String>,
    },
    Reset {
        expected: u64,
    },
}

fn sql_error(cause: rusqlite::Error) -> Error {
    let code = match cause.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
            "storage_busy"
        }
        _ => "storage_error",
    };
    error(code, cause.to_string())
}

fn io_error(cause: std::io::Error) -> Error {
    error("storage_error", cause.to_string())
}

fn encode(value: &impl Serialize) -> Outcome<String> {
    serde_json::to_string(value).map_err(|cause| error("storage_error", cause.to_string()))
}

fn decode<T: serde::de::DeserializeOwned>(stored: String) -> rusqlite::Result<T> {
    serde_json::from_str(&stored).map_err(|cause| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(cause))
    })
}

fn decode_enum<T: serde::de::DeserializeOwned>(stored: String) -> rusqlite::Result<T> {
    T::deserialize(Value::String(stored)).map_err(|cause| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(cause))
    })
}

fn regular_file(path: &Path) -> Outcome<bool> {
    // SQLite journals can disappear between reads. Inspect existence and type once.
    match crate::filesystem::inspect(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Err(crate::CatalogReadError {
            kind: crate::CatalogReadErrorKind::Io(cause),
            ..
        }) => {
            if cause.kind() == std::io::ErrorKind::NotFound {
                Ok(false)
            } else {
                Err(io_error(cause))
            }
        }
        _ => Err(error(
            "unsafe_path",
            format!("Expected a regular file at {}", path.display()),
        )),
    }
}

fn database_path(root: &Path, create: bool) -> Outcome<Option<PathBuf>> {
    let parent = root.join(".qar");
    if !create
        && matches!(fs::symlink_metadata(&parent), Err(cause) if cause.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(None);
    }
    if create {
        // Treat AlreadyExists as a concurrent creator; inspect before opening anything.
        match fs::create_dir(&parent) {
            Ok(()) => (),
            Err(cause) if cause.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(cause) => return Err(io_error(cause)),
        }
    }
    let parent = crate::storage_fs::checked_directory(&parent)?;
    let path = parent.join("runs.db");
    let exists = regular_file(&path)?;
    for sidecar in ["runs.db-journal", "runs.db-wal", "runs.db-shm"] {
        regular_file(&parent.join(sidecar))?;
    }
    if create {
        let ignore = parent.join(".gitignore");
        if !regular_file(&ignore)? {
            use std::io::Write;
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(ignore)
            {
                Ok(mut file) => file
                    .write_all(b"/.gitignore\n/runs.db\n/runs.db-*\n")
                    .map_err(io_error)?,
                Err(cause) if cause.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(cause) => return Err(io_error(cause)),
            }
        }
    }
    Ok((create || exists).then_some(path))
}

fn open(root: &Path, create: bool) -> Outcome<Option<Connection>> {
    let Some(path) = database_path(root, create)? else {
        return Ok(None);
    };
    // Queries may need to recover a hot rollback journal after an interrupted write.
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let mut connection = Connection::open_with_flags(path, flags).map_err(sql_error)?;
    connection
        .busy_timeout(Duration::from_secs(2))
        .map_err(sql_error)?;
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(sql_error)?;
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(sql_error)?;
    let identify = |db: &Connection| -> rusqlite::Result<(i32, i32)> {
        db.query_row("SELECT application_id, user_version FROM pragma_application_id(), pragma_user_version()", [],
            |r| Ok((r.get(0)?, r.get(1)?)))
    };
    let mut identity = identify(&connection).map_err(sql_error)?;
    if create && identity == (0, 0) {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        identity = identify(&tx).map_err(sql_error)?;
        if identity == (0, 0) {
            let empty = tx
                .query_row("SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)", [], |r| {
                    r.get::<_, bool>(0)
                })
                .map_err(sql_error)?;
            if empty {
                tx.execute_batch(SCHEMA).map_err(sql_error)?;
                tx.execute_batch(CASE_ATTRIBUTES_SCHEMA)
                    .map_err(sql_error)?;
                identity = (APPLICATION_ID, SCHEMA_VERSION);
            }
        }
        tx.commit().map_err(sql_error)?;
    }
    if identity == (APPLICATION_ID, 1) {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        if identify(&tx).map_err(sql_error)? == (APPLICATION_ID, 1) {
            tx.execute_batch(
                "ALTER TABLE members ADD COLUMN included INTEGER NOT NULL DEFAULT 1 CHECK (included IN (0, 1));
                 PRAGMA user_version = 2;",
            ).map_err(sql_error)?;
        }
        identity = identify(&tx).map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
    }
    if identity == (APPLICATION_ID, 2) {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        if identify(&tx).map_err(sql_error)? == (APPLICATION_ID, 2) {
            tx.execute_batch("ALTER TABLE runs ADD COLUMN starting_commit TEXT;
                ALTER TABLE runs ADD COLUMN bound_commit TEXT;
                ALTER TABLE runs ADD COLUMN binding_revision INTEGER NOT NULL DEFAULT 0 CHECK (binding_revision >= 0);
                PRAGMA user_version = 3;").map_err(sql_error)?;
        }
        identity = identify(&tx).map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
    }
    if identity == (APPLICATION_ID, 3) {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        if identify(&tx).map_err(sql_error)? == (APPLICATION_ID, 3) {
            tx.execute_batch(
                "UPDATE runs SET bound_commit = coalesce(bound_commit, starting_commit);
                ALTER TABLE runs DROP COLUMN starting_commit;
                ALTER TABLE runs RENAME COLUMN bound_commit TO commit_id;
                PRAGMA user_version = 4;",
            )
            .map_err(sql_error)?;
        }
        identity = identify(&tx).map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
    }
    if identity == (APPLICATION_ID, 4) {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql_error)?;
        if identify(&tx).map_err(sql_error)? == (APPLICATION_ID, 4) {
            tx.execute_batch(CASE_ATTRIBUTES_SCHEMA)
                .map_err(sql_error)?;
            tx.execute(
                "INSERT INTO case_attributes (case_id, source, enabled)
                 SELECT DISTINCT case_id, execution_source, 1 FROM results
                 WHERE execution_source IN ('automation', 'agent')",
                [],
            )
            .map_err(sql_error)?;
        }
        identity = identify(&tx).map_err(sql_error)?;
        tx.commit().map_err(sql_error)?;
    }
    if identity != (APPLICATION_ID, SCHEMA_VERSION) {
        return Err(error(
            "unsupported_run_database",
            format!("Expected a qar run database with schema version {SCHEMA_VERSION}"),
        ));
    }
    Ok(Some(connection))
}

pub fn create(root: &Path, name: Option<&str>) -> std::result::Result<RunSummary, CreateError> {
    if name.is_some_and(|name| name.trim().is_empty() || name.chars().any(char::is_control)) {
        return Err(error("invalid_name", "Run name must be a nonempty single line").into());
    }
    let members = catalog_members(root, None)?;
    let commit_id = crate::git::working_state(root)
        .ok()
        .and_then(|state| state.head);
    let id = Uuid::new_v4();
    let mut connection = open(root, true)?.expect("creation always opens storage");
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    tx.execute(
        "INSERT INTO runs (id, name, created_at, commit_id) VALUES (?1, ?2, ?3, ?4)",
        params![id.to_string(), name, now(), commit_id],
    )
    .map_err(sql_error)?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO members (run_id, case_id, label, original_path) VALUES (?1, ?2, ?3, ?4)",
        ).map_err(sql_error)?;
        for (case_id, label, path) in members {
            insert
                .execute(params![id.to_string(), case_id, label, path])
                .map_err(sql_error)?;
        }
    }
    let summary = summary(&tx, id)?;
    tx.commit().map_err(sql_error)?;
    Ok(summary)
}

fn catalog_members(
    root: &Path,
    selected: Option<&str>,
) -> std::result::Result<Vec<(String, String, String)>, CreateError> {
    let config = crate::read_repository_config(root)
        .map_err(|cause| error(cause.code, cause.to_string()))?;
    let managed = config
        .as_ref()
        .map_or(Path::new("cases"), |c| c.managed_directory());
    if managed
        .components()
        .next()
        .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(".qar"))
    {
        return Err(error(
            "invalid_managed_directory",
            "The .qar directory is reserved for local run storage",
        )
        .into());
    }
    let mut catalog = crate::read_catalog(root, managed)
        .map_err(|cause| error("catalog_load_failed", cause.to_string()))?;
    if let Some(selected) = selected {
        if catalog.diagnostics.iter().any(|issue| {
            matches!(
                issue.kind,
                crate::CatalogDiagnosticKind::Document(
                    crate::DiagnosticKind::MalformedMetadata
                        | crate::DiagnosticKind::MisplacedMetadata
                        | crate::DiagnosticKind::MultipleMetadata
                )
            )
        }) {
            return Err(error(
                "ambiguous_catalog",
                "Fix metadata that can hide case identities before selecting a saved case",
            )
            .into());
        }
        let occurrences = catalog
            .documents
            .iter()
            .flat_map(|document| {
                document.parsed.cases.iter().filter(|case| {
                    case.id_range
                        .as_ref()
                        .is_some_and(|range| &document.source[range.clone()] == selected)
                })
            })
            .count();
        if occurrences != 1 {
            return Err(error(
                if occurrences == 0 {
                    "unknown_case"
                } else {
                    "ambiguous_case"
                },
                "This action requires one saved case with the selected ID",
            )
            .into());
        }
    } else {
        catalog.validate(ValidationMode::Publish);
        if !catalog.diagnostics.is_empty() {
            return Err(CreateError::InvalidCatalog(Box::new(catalog)));
        }
    }
    let mut members = Vec::new();
    for document in catalog.documents {
        let original_path = document
            .path
            .components()
            .map(|component| component.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| error("invalid_case_path", "Case paths must be UTF-8"))?
            .join("/");
        for candidate in document.parsed.cases {
            if selected.is_some_and(
                |selected| !matches!(&candidate.identity, Identity::Assigned(id) if id == selected),
            ) {
                continue;
            }
            let label = candidate.label(&document.source, &document.parsed.items);
            let Identity::Assigned(id) = candidate.identity else {
                return Err(error("invalid_catalog", "A case has no unique assigned ID").into());
            };
            members.push((id, label, original_path.clone()));
        }
    }

    Ok(members)
}

pub fn case_attributes(root: &Path) -> Outcome<BTreeMap<String, CaseAttributes>> {
    let Some(db) = open(root, false)? else {
        return Ok(BTreeMap::new());
    };
    let mut statement = db
        .prepare(
            "SELECT case_id,
                max(CASE WHEN source = 'automation' THEN enabled ELSE 0 END),
                max(CASE WHEN source = 'agent' THEN enabled ELSE 0 END)
         FROM case_attributes GROUP BY case_id",
        )
        .map_err(sql_error)?;
    statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                CaseAttributes {
                    automated: row.get(1)?,
                    agent_executed: row.get(2)?,
                },
            ))
        })
        .map_err(sql_error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql_error)
}

pub fn set_case_attribute(
    root: &Path,
    case_id: &str,
    attribute: CaseAttribute,
    enabled: bool,
) -> std::result::Result<(), CreateError> {
    if catalog_members(root, Some(case_id))?.is_empty() {
        return Err(error("unknown_case", "The case ID is not in the saved catalog").into());
    }
    let db = open(root, true)?.expect("creation always opens storage");
    db.execute(
        "INSERT INTO case_attributes (case_id, source, enabled) VALUES (?1, ?2, ?3)
         ON CONFLICT (case_id, source) DO UPDATE SET enabled = excluded.enabled",
        params![case_id, attribute.source(), enabled],
    )
    .map_err(sql_error)?;
    Ok(())
}

pub fn set_included(
    root: &Path,
    id: Uuid,
    case_id: &str,
    included: bool,
) -> std::result::Result<RunSummary, CreateError> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    if run_state(&db, id)? != RunState::Open {
        return Err(Error::from(RunError::Closed).into());
    }
    // Validate new members before taking the write lock. Existing excluded members
    // can be restored even when their original Markdown is no longer available.
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM members WHERE run_id = ?1 AND case_id = ?2)",
            params![id.to_string(), case_id],
            |row| row.get(0),
        )
        .map_err(sql_error)?;
    let candidate = if included && !exists {
        Some(
            catalog_members(root, Some(case_id))?
                .into_iter()
                .find(|(candidate, _, _)| candidate == case_id)
                .ok_or_else(|| error("unknown_case", "The case ID is not in the saved catalog"))?,
        )
    } else {
        None
    };
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    if run_state(&tx, id)? != RunState::Open {
        return Err(Error::from(RunError::Closed).into());
    }
    if let Some((case_id, label, path)) = candidate {
        tx.execute(
            "INSERT INTO members (run_id, case_id, label, original_path) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(run_id, case_id) DO NOTHING",
            params![id.to_string(), case_id, label, path],
        )
        .map_err(sql_error)?;
    }
    let changed = tx
        .execute(
            "UPDATE members SET included = ?3 WHERE run_id = ?1 AND case_id = ?2",
            params![id.to_string(), case_id, included],
        )
        .map_err(sql_error)?;
    if changed == 0 {
        return Err(error("unknown_case", "The case is not in this run").into());
    }
    let summary = summary(&tx, id)?;
    tx.commit().map_err(sql_error)?;
    Ok(summary)
}

const SUMMARIES: &str = "
    SELECT r.id, name, created_at, closed_at, count(m.case_id),
        count(CASE WHEN status = 'passed' THEN 1 END), count(CASE WHEN status = 'failed' THEN 1 END),
        count(CASE WHEN status = 'skipped' THEN 1 END), count(CASE WHEN status = 'blocked' THEN 1 END),
        r.commit_id, r.binding_revision
    FROM runs r LEFT JOIN members m ON r.id = m.run_id AND m.included = 1
    LEFT JOIN results o ON m.run_id = o.run_id AND m.case_id = o.case_id
    WHERE (?1 IS NULL OR r.id = ?1)
      AND (?2 IS NULL OR (closed_at IS NOT NULL) = ?2)
    GROUP BY r.id
    ORDER BY created_at DESC, r.id DESC
";

fn read_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<RunSummary> {
    let id = Uuid::parse_str(&row.get::<_, String>(0)?).map_err(|cause| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(cause))
    })?;
    let closed_at: Option<String> = row.get(3)?;
    let state = if closed_at.is_some() {
        RunState::Closed
    } else {
        RunState::Open
    };
    let (case_count, passed, failed, skipped, blocked) = (
        row.get::<_, i64>(4)?,
        row.get::<_, i64>(5)?,
        row.get::<_, i64>(6)?,
        row.get::<_, i64>(7)?,
        row.get::<_, i64>(8)?,
    );
    let completed = passed + failed + skipped + blocked;
    Ok(RunSummary {
        id,
        name: row.get(1)?,
        created_at: row.get(2)?,
        closed_at,
        state,
        case_count,
        completed,
        counts: Counts {
            passed,
            failed,
            skipped,
            blocked,
            not_run: case_count.saturating_sub(completed),
        },
        commit_id: row.get(9)?,
        binding_revision: row.get::<_, i64>(10)? as u64,
    })
}

fn unknown_run(id: Uuid) -> Error {
    error("unknown_run", format!("Run {id} is not in this checkout"))
}

fn summary(db: &Connection, id: Uuid) -> Outcome<RunSummary> {
    db.query_row(
        SUMMARIES,
        params![id.to_string(), None::<bool>],
        read_summary,
    )
    .optional()
    .map_err(sql_error)?
    .ok_or_else(|| unknown_run(id))
}

pub fn list(root: &Path, state: Option<RunState>) -> Outcome<Vec<RunSummary>> {
    let Some(db) = open(root, false)? else {
        return Ok(Vec::new());
    };
    let mut statement = db.prepare(SUMMARIES).map_err(sql_error)?;
    let rows = statement
        .query_map(
            params![None::<String>, state.map(|state| state == RunState::Closed)],
            read_summary,
        )
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

fn read_result(row: &rusqlite::Row<'_>, offset: usize) -> rusqlite::Result<Result> {
    Ok(Result {
        status: decode_enum(row.get(offset)?)?,
        details: row
            .get::<_, Option<String>>(offset + 1)?
            .map(decode)
            .transpose()?,
        revision: row.get::<_, i64>(offset + 2)? as u64,
        execution_source: row
            .get::<_, Option<String>>(offset + 3)?
            .map(decode_enum)
            .transpose()?,
        attribution: decode(row.get(offset + 4)?)?,
    })
}

pub fn cases(
    root: &Path,
    id: Uuid,
    case_id: Option<&str>,
    status: Option<ResultStatus>,
    file: Option<&str>,
) -> Outcome<(RunSummary, Vec<Case>)> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let tx = db.transaction().map_err(sql_error)?;
    let summary = summary(&tx, id)?;
    Ok((summary, read_cases(&tx, id, case_id, status, file)?))
}

pub fn editor_view(
    root: &Path,
    id: Uuid,
    detail_ids: &[String],
) -> Outcome<(RunSummary, Vec<Value>, ExecutionCounts)> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let tx = db.transaction().map_err(sql_error)?;
    let summary = summary(&tx, id)?;
    let execution_sources = tx
        .query_row(
            "SELECT count(*) FILTER (WHERE execution_source = 'manual'),
                    count(*) FILTER (WHERE execution_source = 'agent'),
                    count(*) FILTER (WHERE execution_source = 'automation')
             FROM results r JOIN members m ON r.run_id = m.run_id AND r.case_id = m.case_id
             WHERE r.run_id = ?1 AND m.included = 1",
            [id.to_string()],
            |row| {
                Ok(ExecutionCounts {
                    manual: row.get(0)?,
                    agent: row.get(1)?,
                    automation: row.get(2)?,
                })
            },
        )
        .map_err(sql_error)?;
    let mut statement = tx
        .prepare(
            "
        WITH requested AS (SELECT value AS id FROM json_each(?2))
        SELECT m.case_id, label, original_path, status,
            CASE WHEN requested.id IS NOT NULL THEN details END, revision, execution_source,
            CASE WHEN requested.id IS NOT NULL THEN attribution END, m.included
        FROM members m LEFT JOIN results r ON m.run_id = r.run_id AND m.case_id = r.case_id
        LEFT JOIN requested ON requested.id = m.case_id
        WHERE m.run_id = ?1
        ORDER BY original_path, length(m.case_id), m.case_id
    ",
        )
        .map_err(sql_error)?;
    let rows = statement.query_map(params![id.to_string(), encode(&detail_ids)?], |row| {
        let revision: Option<i64> = row.get(5)?;
        let attribution: Option<String> = row.get(7)?;
        let result = if let Some(revision) = revision {
            if attribution.is_some() {
                serde_json::json!(read_result(row, 3)?)
            } else {
                serde_json::json!({"status":row.get::<_, String>(3)?, "revision":revision.to_string(),
                    "execution_source":row.get::<_, Option<String>>(6)?})
            }
        } else {
            Value::Null
        };
        Ok(serde_json::json!({
            "id":row.get::<_, String>(0)?, "label":row.get::<_, String>(1)?,
            "original_path":row.get::<_, String>(2)?, "result":result,
            "included":row.get::<_, bool>(8)?,
        }))
    }).map_err(sql_error)?;
    Ok((
        summary,
        rows.collect::<rusqlite::Result<_>>().map_err(sql_error)?,
        execution_sources,
    ))
}

fn read_cases(
    db: &Connection,
    id: Uuid,
    case_id: Option<&str>,
    status: Option<ResultStatus>,
    file: Option<&str>,
) -> Outcome<Vec<Case>> {
    let mut statement = db.prepare("
        SELECT m.case_id, label, original_path, status, details, revision, execution_source, attribution, included
        FROM members m LEFT JOIN results r ON m.run_id = r.run_id AND m.case_id = r.case_id
        WHERE m.run_id = ?1 AND (?2 IS NULL OR m.case_id = ?2)
          AND (?3 IS NULL OR coalesce(status, 'not_run') = ?3)
          AND (?4 IS NULL OR original_path = ?4)
        ORDER BY original_path, length(m.case_id), m.case_id
    ").map_err(sql_error)?;
    let rows = statement
        .query_map(
            params![
                id.to_string(),
                case_id,
                status.map(ResultStatus::as_str),
                file
            ],
            |row| {
                Ok(Case {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    original_path: row.get(2)?,
                    result: if row.get::<_, Option<i64>>(5)?.is_some() {
                        Some(read_result(row, 3)?)
                    } else {
                        None
                    },
                    included: row.get(8)?,
                })
            },
        )
        .map_err(sql_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql_error)
}

const ARCHIVE_FORMAT: u32 = 3;

#[derive(Deserialize, Serialize)]
struct Archive<R, C> {
    format_version: u32,
    run: R,
    cases: C,
}

pub fn export(root: &Path, id: Uuid, destination: &Path) -> Outcome<RunSummary> {
    let (run, cases) = {
        let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
        let tx = db.transaction().map_err(sql_error)?;
        let run = summary(&tx, id)?;
        if run.state != RunState::Closed {
            return Err(error("run_open", "Close the run before exporting it"));
        }
        let cases = read_cases(&tx, id, None, None, None)?;
        (run, cases)
    };
    let output_error = |cause: std::io::Error| {
        let code = if cause.kind() == std::io::ErrorKind::AlreadyExists {
            "destination_exists"
        } else {
            "archive_io"
        };
        error(code, format!("{}: {cause}", destination.display()))
    };
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(output_error)?;
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        serde_json::to_writer_pretty(
            &mut writer,
            &Archive {
                format_version: ARCHIVE_FORMAT,
                run: &run,
                cases: &cases,
            },
        )
        .map_err(|cause| error("archive_io", cause.to_string()))?;
        writer.write_all(b"\n").map_err(output_error)?;
        writer.flush().map_err(output_error)?;
    }
    temporary.as_file().sync_all().map_err(output_error)?;
    temporary
        .persist_noclobber(destination)
        .map_err(|cause| output_error(cause.error))?;
    Ok(run)
}

fn run_state(db: &Connection, id: Uuid) -> Outcome<RunState> {
    let closed = db
        .query_row(
            "SELECT closed_at IS NOT NULL FROM runs WHERE id = ?1",
            [id.to_string()],
            |row| row.get::<_, bool>(0),
        )
        .optional()
        .map_err(sql_error)?
        .ok_or_else(|| unknown_run(id))?;
    Ok(if closed {
        RunState::Closed
    } else {
        RunState::Open
    })
}

pub fn close(root: &Path, id: Uuid) -> Outcome<RunSummary> {
    close_checked(root, id, None)
}

pub fn close_checked(root: &Path, id: Uuid, expected_binding: Option<u64>) -> Outcome<RunSummary> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    if let Some(expected) = expected_binding
        && summary(&tx, id)?.binding_revision != expected
    {
        return Err(error(
            "revision_conflict",
            "The run's commit binding changed before closure",
        ));
    }
    let changed = tx
        .execute(
            "UPDATE runs SET closed_at = ?2 WHERE id = ?1 AND closed_at IS NULL",
            params![id.to_string(), now()],
        )
        .map_err(sql_error)?;
    if changed == 0 {
        run_state(&tx, id)?;
        return Err(RunError::Closed.into());
    }
    tx.execute(
        "DELETE FROM results WHERE run_id = ?1 AND case_id IN
        (SELECT case_id FROM members WHERE run_id = ?1 AND included = 0)",
        [id.to_string()],
    )
    .map_err(sql_error)?;
    tx.execute(
        "DELETE FROM members WHERE run_id = ?1 AND included = 0",
        [id.to_string()],
    )
    .map_err(sql_error)?;
    let summary = summary(&tx, id)?;
    tx.commit().map_err(sql_error)?;
    Ok(summary)
}

#[derive(Serialize)]
pub struct GitStatus {
    pub run: RunSummary,
    pub head: Option<String>,
    pub dirty: Option<bool>,
    pub git_error: Option<String>,
    pub excluded_cases: i64,
}

pub fn inspect_git(root: &Path, id: Uuid) -> Outcome<GitStatus> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let (run, excluded_cases) = {
        let tx = db.transaction().map_err(sql_error)?;
        let run = summary(&tx, id)?;
        let excluded = tx
            .query_row(
                "SELECT count(*) FROM members WHERE run_id = ?1 AND included = 0",
                [id.to_string()],
                |row| row.get::<_, i64>(0),
            )
            .map_err(sql_error)?;
        (run, excluded)
    };
    Ok(match crate::git::working_state(root) {
        Ok(state) => GitStatus {
            run,
            head: state.head,
            dirty: Some(state.dirty),
            git_error: None,
            excluded_cases,
        },
        Err(cause) => GitStatus {
            run,
            head: None,
            dirty: None,
            git_error: Some(cause.to_string()),
            excluded_cases,
        },
    })
}

pub fn bind_commit(root: &Path, id: Uuid, commit: &str, expected: u64) -> Outcome<RunSummary> {
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    if run_state(&db, id)? != RunState::Open {
        return Err(RunError::Closed.into());
    }
    let state = crate::git::working_state(root)
        .map_err(|cause| error(cause.kind.code(), cause.to_string()))?;
    if state.dirty {
        return Err(error(
            "uncommitted_changes",
            "Commit or resolve local changes before binding a commit",
        ));
    }
    if state.head.as_deref() != Some(commit) {
        return Err(error(
            "git_head_changed",
            "Select the current local HEAD commit and retry",
        ));
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    if run_state(&tx, id)? != RunState::Open {
        return Err(RunError::Closed.into());
    }
    if expected >= i64::MAX as u64 {
        return Err(error(
            "revision_exhausted",
            "The commit binding revision cannot be incremented",
        ));
    }
    let changed = tx
        .execute(
            "UPDATE runs SET commit_id = ?2, binding_revision = binding_revision + 1
        WHERE id = ?1 AND binding_revision = ?3",
            params![id.to_string(), commit, expected as i64],
        )
        .map_err(sql_error)?;
    if changed == 0 {
        return Err(error(
            "revision_conflict",
            "The run's commit binding changed",
        ));
    }
    let run = summary(&tx, id)?;
    tx.commit().map_err(sql_error)?;
    Ok(run)
}

pub fn update(
    root: &Path,
    id: Uuid,
    case_id: &str,
    change: Change,
    mut attribution: Attribution,
) -> Outcome<Result> {
    attribution.validate()?;
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql_error)?;
    let run_id = id.to_string();
    let state = run_state(&tx, id)?;
    let prior = writable_result(&tx, &run_id, state, case_id)?;
    let expected = match &change {
        Change::Record { .. } => None,
        Change::Overwrite { expected, .. }
        | Change::SetStatus { expected, .. }
        | Change::Comment { expected, .. }
        | Change::Reset { expected } => Some(*expected),
    };
    let revision = result_policy::next_revision(
        prior.as_ref().map(|r| r.revision),
        expected,
        i64::MAX as u64,
    )?;
    let outcome = |status, source, details| {
        if status == ResultStatus::NotRun {
            return Err(error(
                "invalid_status",
                "Use reset to mark an existing result as not run",
            ));
        }
        Ok((status, Some(source), details))
    };
    let (status, source, details) = match change {
        Change::Record {
            status,
            source,
            details,
        }
        | Change::Overwrite {
            status,
            source,
            details,
            ..
        } => outcome(status, source, details)?,
        Change::SetStatus { status, source, .. } => outcome(
            status,
            source,
            prior.ok_or(RunError::ResultMissing)?.details,
        )?,
        Change::Comment { comment, .. } => {
            let prior = prior.ok_or(RunError::ResultMissing)?;
            let absent = matches!(prior.details, None | Some(Value::Null));
            let mut details = match prior.details {
                None | Some(Value::Null) => serde_json::Map::new(),
                Some(Value::Object(fields)) => fields,
                Some(_) => {
                    return Err(error(
                        "opaque_details",
                        "Comment editing requires JSON object details; use explicit overwrite to replace them",
                    ));
                }
            };
            match comment {
                Some(comment) => {
                    details.insert("comment".into(), Value::String(comment));
                }
                None => {
                    details.remove("comment");
                }
            }
            let details = if absent && details.is_empty() {
                None
            } else {
                Some(Value::Object(details))
            };
            (prior.status, prior.execution_source, details)
        }
        Change::Reset { .. } => (
            ResultStatus::NotRun,
            None,
            prior.ok_or(RunError::ResultMissing)?.details,
        ),
    };
    attribution.updated_at = now();
    let result = Result {
        status,
        details,
        revision,
        execution_source: source,
        attribution,
    };
    save_result(&tx, &run_id, case_id, &result)?;
    tx.commit().map_err(sql_error)?;
    Ok(result)
}

fn writable_result(
    db: &Connection,
    run_id: &str,
    state: RunState,
    case_id: &str,
) -> Outcome<Option<Result>> {
    let member = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM members WHERE run_id = ?1 AND case_id = ?2 AND included = 1)",
            params![run_id, case_id],
            |row| row.get(0),
        )
        .map_err(sql_error)?;
    result_policy::writable(state, member, case_id)?;
    db.query_row(
        "SELECT status, details, revision, execution_source, attribution FROM results WHERE run_id = ?1 AND case_id = ?2",
        params![run_id, case_id], |row| read_result(row, 0)
    ).optional().map_err(sql_error)
}

fn save_result(db: &Connection, run_id: &str, case_id: &str, result: &Result) -> Outcome<()> {
    db.execute("
        INSERT INTO results (run_id, case_id, status, details, revision, execution_source, attribution)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT (run_id, case_id) DO UPDATE SET status = excluded.status, details = excluded.details,
            revision = excluded.revision, execution_source = excluded.execution_source, attribution = excluded.attribution
    ", params![run_id, case_id, result.status.as_str(), result.details.as_ref().map(encode).transpose()?,
        result.revision as i64, result.execution_source.map(ExecutionSource::as_str), encode(&result.attribution)?])
        .map_err(sql_error)?;
    if let Some(source @ (ExecutionSource::Automation | ExecutionSource::Agent)) =
        result.execution_source
    {
        db.execute(
            "INSERT INTO case_attributes (case_id, source, enabled) VALUES (?1, ?2, 1)
             ON CONFLICT (case_id, source) DO NOTHING",
            params![case_id, source.as_str()],
        )
        .map_err(sql_error)?;
    }
    Ok(())
}

/// Record initial automation results atomically. An absent writer previews the same run and
/// result checks in a transaction without changing results.
pub fn record_automation(
    root: &Path,
    id: Uuid,
    outcomes: &BTreeMap<String, ResultStatus>,
    attribution: Option<Attribution>,
) -> Outcome<()> {
    if let Some(writer) = &attribution {
        writer.validate()?;
    }
    let mut db = open(root, false)?.ok_or_else(|| unknown_run(id))?;
    let tx = db
        .transaction_with_behavior(if attribution.is_some() {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })
        .map_err(sql_error)?;
    let run_id = id.to_string();
    let state = run_state(&tx, id)?;
    if state == RunState::Closed {
        return Err(RunError::Closed.into());
    }
    for (case_id, &status) in outcomes {
        if status == ResultStatus::NotRun {
            return Err(error(
                "invalid_status",
                "Automation results must have an outcome",
            ));
        }
        let prior = writable_result(&tx, &run_id, state, case_id)?;
        let revision = result_policy::next_revision(
            prior.map(|result| result.revision),
            None,
            i64::MAX as u64,
        )
        .map_err(|cause| {
            let mut failure: Error = cause.into();
            failure.message = format!("Case {case_id}: {}", failure.message);
            failure
        })?;
        if let Some(writer) = &attribution {
            save_result(
                &tx,
                &run_id,
                case_id,
                &Result {
                    status,
                    details: None,
                    revision,
                    execution_source: Some(ExecutionSource::Automation),
                    attribution: writer.clone(),
                },
            )?;
        }
    }
    tx.commit().map_err(sql_error)
}
