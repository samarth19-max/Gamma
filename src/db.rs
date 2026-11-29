//! SQLite persistence (rusqlite, bundled) — documents, analytics events, settings.

use crate::errors::{AppError, AppResult};
use crate::models::Document;
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocRow {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub theme: String,
    #[serde(skip)]
    pub data: String,
    #[serde(skip)]
    pub meta: String,
    pub created_at: String,
    pub updated_at: String,
    pub share_slug: Option<String>,
    pub share_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct DocPatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub data: Option<Document>,
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Io(e))?;
        }
        let conn = Connection::open(path).map_err(|e| AppError::Db(e.to_string()))?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "synchronous", "NORMAL").ok();
        conn.pragma_update(None, "foreign_keys", "ON").ok();

        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS documents (
                id           TEXT PRIMARY KEY,
                title        TEXT NOT NULL DEFAULT 'Untitled',
                kind         TEXT NOT NULL DEFAULT 'presentation',
                theme        TEXT NOT NULL DEFAULT 'aurora',
                data         TEXT NOT NULL DEFAULT '{}',
                meta         TEXT NOT NULL DEFAULT '{}',
                created_at   TEXT NOT NULL,
                updated_at   TEXT NOT NULL,
                deleted      INTEGER NOT NULL DEFAULT 0,
                share_slug   TEXT UNIQUE,
                share_enabled INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_docs_updated ON documents(deleted, updated_at DESC);
            CREATE TABLE IF NOT EXISTS events (
                id      INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id  TEXT NOT NULL,
                kind    TEXT NOT NULL,
                visitor TEXT NOT NULL,
                ts      TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_events_doc ON events(doc_id, ts);
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )
        .map_err(|e| AppError::Db(e.to_string()))?;

        Ok(Db { conn: Mutex::new(conn) })
    }

    fn now() -> String {
        Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    fn row_from(row: &rusqlite::Row) -> rusqlite::Result<DocRow> {
        Ok(DocRow {
            id: row.get(0)?,
            title: row.get(1)?,
            kind: row.get(2)?,
            theme: row.get(3)?,
            data: row.get(4)?,
            meta: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            share_slug: row.get(8)?,
            share_enabled: row.get::<_, i64>(9)? != 0,
        })
    }

    const COLS: &'static str =
        "id, title, kind, theme, data, meta, created_at, updated_at, share_slug, share_enabled";

    pub fn insert_doc(&self, id: &str, title: &str, kind: &str, theme: &str, data: &Document, meta: &serde_json::Value) -> AppResult<DocRow> {
        let now = Self::now();
        let data_json = serde_json::to_string(data).map_err(|e| AppError::Db(e.to_string()))?;
        let meta_json = serde_json::to_string(meta).unwrap_or_else(|_| "{}".into());
        self.conn.lock().unwrap().execute(
            "INSERT INTO documents (id, title, kind, theme, data, meta, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![id, title, kind, theme, data_json, meta_json, now],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        self.get_doc(id)
    }

    pub fn get_doc(&self, id: &str) -> AppResult<DocRow> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!("SELECT {} FROM documents WHERE id = ?1 AND deleted = 0", Self::COLS),
            params![id],
            Self::row_from,
        )
        .map_err(|_| AppError::NotFound(format!("document {id}")))
    }

    /// Includes trashed docs.
    pub fn get_doc_any(&self, id: &str) -> AppResult<DocRow> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!("SELECT {} FROM documents WHERE id = ?1", Self::COLS),
            params![id],
            Self::row_from,
        )
        .map_err(|_| AppError::NotFound(format!("document {id}")))
    }

    pub fn list_docs(&self, include_deleted: bool) -> AppResult<Vec<DocRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM documents WHERE deleted = ?1 ORDER BY updated_at DESC LIMIT 500",
                Self::COLS
            ))
            .map_err(|e| AppError::Db(e.to_string()))?;
        let rows = stmt
            .query_map(params![if include_deleted { -1 } else { 0 }], Self::row_from)
            .map_err(|e| AppError::Db(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(rows)
    }

    pub fn search_docs(&self, q: &str) -> AppResult<Vec<DocRow>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM documents WHERE deleted = 0 AND (title LIKE ?1 OR data LIKE ?1) ORDER BY updated_at DESC LIMIT 100",
                Self::COLS
            ))
            .map_err(|e| AppError::Db(e.to_string()))?;
        let pattern = format!("%{}%", q.replace('%', "").replace('_', ""));
        let rows = stmt
            .query_map(params![pattern], Self::row_from)
            .map_err(|e| AppError::Db(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(rows)
    }

    pub fn update_doc(&self, id: &str, patch: &DocPatch) -> AppResult<DocRow> {
        let existing = self.get_doc_any(id)?;
        let title = patch.title.clone().unwrap_or(existing.title);
        let kind = patch.kind.clone().unwrap_or(existing.kind);
        let theme = patch.theme.clone().unwrap_or(existing.theme);
        let data_json = match &patch.data {
            Some(d) => serde_json::to_string(d).map_err(|e| AppError::Db(e.to_string()))?,
            None => existing.data,
        };
        let meta_json = match &patch.meta {
            Some(m) => serde_json::to_string(m).unwrap_or_else(|_| "{}".into()),
            None => existing.meta,
        };
        self.conn.lock().unwrap().execute(
            "UPDATE documents SET title=?1, kind=?2, theme=?3, data=?4, meta=?5, updated_at=?6 WHERE id=?7",
            params![title, kind, theme, data_json, meta_json, Self::now(), id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        self.get_doc(id)
    }

    /// Touch updated_at without other changes (used by autosave fallback).
    pub fn touch(&self, id: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE documents SET updated_at=?1 WHERE id=?2",
            params![Self::now(), id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn trash_doc(&self, id: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE documents SET deleted=1, updated_at=?1 WHERE id=?2",
            params![Self::now(), id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn restore_doc(&self, id: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE documents SET deleted=0, updated_at=?1 WHERE id=?2",
            params![Self::now(), id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn delete_doc_forever(&self, id: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute("DELETE FROM documents WHERE id=?1", params![id])
            .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn set_share(&self, id: &str, enabled: bool, slug: &str) -> AppResult<DocRow> {
        self.conn.lock().unwrap().execute(
            "UPDATE documents SET share_enabled=?1, share_slug=?2, updated_at=?3 WHERE id=?4",
            params![if enabled { 1 } else { 0 }, slug, Self::now(), id],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        self.get_doc(id)
    }

    pub fn find_shared(&self, slug: &str) -> AppResult<DocRow> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!(
                "SELECT {} FROM documents WHERE share_slug=?1 AND share_enabled=1 AND deleted=0",
                Self::COLS
            ),
            params![slug],
            Self::row_from,
        )
        .map_err(|_| AppError::NotFound("shared page".into()))
    }

    // ---- analytics ----

    pub fn track_event(&self, doc_id: &str, kind: &str, visitor: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO events (doc_id, kind, visitor, ts) VALUES (?1, ?2, ?3, ?4)",
            params![doc_id, kind, visitor, Self::now()],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }

    pub fn analytics(&self, doc_id: &str) -> AppResult<serde_json::Value> {
        let conn = self.conn.lock().unwrap();
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM events WHERE doc_id=?1 AND kind='view'", params![doc_id], |r| r.get(0))
            .map_err(|e| AppError::Db(e.to_string()))?;
        let uniques: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT visitor) FROM events WHERE doc_id=?1 AND kind='view'",
                params![doc_id],
                |r| r.get(0),
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
        let exports: i64 = conn
            .query_row("SELECT COUNT(*) FROM events WHERE doc_id=?1 AND kind='export'", params![doc_id], |r| r.get(0))
            .map_err(|e| AppError::Db(e.to_string()))?;

        // Daily views for the last 30 days
        let mut stmt = conn
            .prepare(
                "SELECT substr(ts,1,10) AS day, COUNT(*) FROM events
                 WHERE doc_id=?1 AND kind='view' AND ts >= ?2 GROUP BY day ORDER BY day",
            )
            .map_err(|e| AppError::Db(e.to_string()))?;
        let since = (Utc::now() - chrono::Duration::days(30)).to_rfc3339();
        let daily = stmt
            .query_map(params![doc_id, since], |r| {
                Ok(serde_json::json!({ "day": r.get::<_, String>(0)?, "views": r.get::<_, i64>(1)? }))
            })
            .map_err(|e| AppError::Db(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Db(e.to_string()))?;

        Ok(serde_json::json!({
            "views": total,
            "unique_visitors": uniques,
            "exports": exports,
            "daily": daily,
        }))
    }

    // ---- settings ----

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn.lock().unwrap()
            .query_row("SELECT value FROM settings WHERE key=?1", params![key], |r| r.get(0))
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, value],
        )
        .map_err(|e| AppError::Db(e.to_string()))?;
        Ok(())
    }
}
