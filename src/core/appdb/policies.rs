//! Per-connection query governance policies, edited by administrators.

use super::{now_rfc3339, AppDb, AppDbError};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Largest `max_rows` an administrator may set.
pub const MAX_ROWS_LIMIT: u32 = 10_000_000;

/// Rules applied to every web query run on one saved connection. The default (no row) allows all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectionPolicy {
    /// Saved connection (server profile) ID.
    pub connection_id: String,
    /// Only statements recognized as read-only may run.
    pub read_only: bool,
    /// Refuse statements the analyzer rates critical (`DELETE`/`UPDATE` without `WHERE`,
    /// `DROP TABLE`, `TRUNCATE`, anything it cannot parse).
    pub block_destructive: bool,
    /// Statement kind labels (for example `DROP_TABLE`) that may not run.
    pub blocked_statements: Vec<String>,
    /// Most rows one query may return, or unlimited when `None`.
    pub max_rows: Option<u32>,
    /// Account that last changed the policy.
    pub updated_by: Option<i64>,
    /// When it was last changed (RFC 3339, UTC).
    pub updated_at: String,
}

impl ConnectionPolicy {
    /// Whether the policy restricts nothing.
    pub fn is_unrestricted(&self) -> bool {
        !self.read_only
            && !self.block_destructive
            && self.blocked_statements.is_empty()
            && self.max_rows.is_none()
    }

    /// One-line summary for banners and audit details.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.read_only {
            parts.push("read-only".into());
        }
        if self.block_destructive {
            parts.push("destructive statements blocked".into());
        }
        if !self.blocked_statements.is_empty() {
            parts.push(format!("blocked: {}", self.blocked_statements.join(", ")));
        }
        if let Some(n) = self.max_rows {
            parts.push(format!("max {n} rows"));
        }
        if parts.is_empty() {
            "no restrictions".into()
        } else {
            parts.join("; ")
        }
    }
}

fn row_to_policy(r: &rusqlite::Row<'_>) -> rusqlite::Result<ConnectionPolicy> {
    let blocked: String = r.get(3)?;
    Ok(ConnectionPolicy {
        connection_id: r.get(0)?,
        read_only: r.get::<_, i64>(1)? != 0,
        block_destructive: r.get::<_, i64>(2)? != 0,
        blocked_statements: blocked
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        max_rows: r.get::<_, Option<i64>>(4)?.map(|n| n as u32),
        updated_by: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

const COLUMNS: &str =
    "connection_id, read_only, block_destructive, blocked_statements, max_rows, updated_by, updated_at";

impl AppDb {
    /// The policy for `connection_id`, if an administrator has set one.
    pub fn get_policy(&self, connection_id: &str) -> Result<Option<ConnectionPolicy>, AppDbError> {
        Ok(self
            .conn()?
            .query_row(
                &format!("SELECT {COLUMNS} FROM connection_policies WHERE connection_id = ?1"),
                [connection_id],
                row_to_policy,
            )
            .optional()?)
    }

    /// Every stored policy, ordered by connection ID.
    pub fn list_policies(&self) -> Result<Vec<ConnectionPolicy>, AppDbError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM connection_policies ORDER BY connection_id"
        ))?;
        let rows = stmt.query_map([], row_to_policy)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Stores `policy` (normalized and validated), or removes the row if it restricts nothing.
    pub fn set_policy(
        &self,
        policy: &ConnectionPolicy,
        by: Option<i64>,
    ) -> Result<ConnectionPolicy, AppDbError> {
        let id = policy.connection_id.trim();
        if id.is_empty() {
            return Err(AppDbError::Invalid("A connection ID is required".into()));
        }
        if let Some(n) = policy.max_rows {
            if n == 0 || n > MAX_ROWS_LIMIT {
                return Err(AppDbError::Invalid(format!(
                    "Maximum rows must be between 1 and {MAX_ROWS_LIMIT}"
                )));
            }
        }
        let mut blocked: Vec<String> = policy
            .blocked_statements
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(bad) = blocked
            .iter()
            .find(|s| !s.chars().all(|c| c.is_ascii_uppercase() || c == '_'))
        {
            return Err(AppDbError::Invalid(format!(
                "Invalid statement type: {bad}"
            )));
        }
        blocked.sort();
        blocked.dedup();
        let stored = ConnectionPolicy {
            connection_id: id.to_string(),
            blocked_statements: blocked,
            updated_by: by,
            updated_at: now_rfc3339(),
            ..policy.clone()
        };
        if stored.is_unrestricted() {
            self.conn()?.execute(
                "DELETE FROM connection_policies WHERE connection_id = ?1",
                [id],
            )?;
            return Ok(stored);
        }
        self.conn()?.execute(
            &format!(
                "INSERT INTO connection_policies ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(connection_id) DO UPDATE SET read_only = ?2, block_destructive = ?3,
                   blocked_statements = ?4, max_rows = ?5, updated_by = ?6, updated_at = ?7"
            ),
            params![
                stored.connection_id,
                stored.read_only as i64,
                stored.block_destructive as i64,
                stored.blocked_statements.join(","),
                stored.max_rows.map(i64::from),
                stored.updated_by,
                stored.updated_at,
            ],
        )?;
        Ok(stored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::appdb::test_db;

    #[test]
    fn round_trips_normalizes_and_clears_when_unrestricted() {
        let (_d, db) = test_db();
        assert_eq!(db.get_policy("c1").unwrap(), None);
        let p = ConnectionPolicy {
            connection_id: " c1 ".into(),
            read_only: true,
            blocked_statements: vec!["drop_table".into(), "TRUNCATE".into(), "DROP_TABLE".into()],
            max_rows: Some(500),
            ..Default::default()
        };
        let saved = db.set_policy(&p, Some(7)).unwrap();
        assert_eq!(saved.blocked_statements, ["DROP_TABLE", "TRUNCATE"]);
        let got = db.get_policy("c1").unwrap().unwrap();
        assert!(got.read_only && !got.block_destructive);
        assert_eq!((got.max_rows, got.updated_by), (Some(500), Some(7)));
        assert_eq!(db.list_policies().unwrap().len(), 1);
        db.set_policy(
            &ConnectionPolicy {
                connection_id: "c1".into(),
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(db.get_policy("c1").unwrap(), None);
    }

    #[test]
    fn rejects_bad_input() {
        let (_d, db) = test_db();
        let base = ConnectionPolicy {
            connection_id: "c".into(),
            read_only: true,
            ..Default::default()
        };
        for bad in [
            ConnectionPolicy {
                max_rows: Some(0),
                ..base.clone()
            },
            ConnectionPolicy {
                max_rows: Some(MAX_ROWS_LIMIT + 1),
                ..base.clone()
            },
            ConnectionPolicy {
                blocked_statements: vec!["DROP TABLE; --".into()],
                ..base.clone()
            },
            ConnectionPolicy {
                connection_id: "  ".into(),
                ..base.clone()
            },
        ] {
            assert!(db.set_policy(&bad, None).is_err(), "{bad:?}");
        }
    }
}
