//! Filtered, paged reads of the audit log for the admin viewer.

use super::audit::{AuditKind, AuditRecord};
use super::{AppDb, AppDbError};
use rusqlite::types::Value as SqlValue;
use serde::Deserialize;

impl AuditKind {
    /// Every kind, in the order the viewer lists them.
    pub const ALL: [AuditKind; 19] = [
        AuditKind::Login,
        AuditKind::LoginFailed,
        AuditKind::LoginRateLimited,
        AuditKind::Logout,
        AuditKind::ConnectionCreated,
        AuditKind::ConnectionUpdated,
        AuditKind::ConnectionDeleted,
        AuditKind::GrantAdded,
        AuditKind::GrantRemoved,
        AuditKind::UserCreated,
        AuditKind::UserUpdated,
        AuditKind::UserDeleted,
        AuditKind::SessionsRevoked,
        AuditKind::AccessDenied,
        AuditKind::QueryExecuted,
        AuditKind::HostKeyApproved,
        AuditKind::HostKeyDeleted,
        AuditKind::PolicyUpdated,
        AuditKind::ConnectionTested,
    ];
}

/// Optional filters for [`AppDb::list_audit_filtered`]. Empty strings count as unset.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AuditFilter {
    /// Exact event type label (see [`AuditKind::as_str`]).
    pub event_type: String,
    /// Exact outcome label.
    pub outcome: String,
    /// Exact account name.
    pub username: String,
    /// Text found in the detail, account, IP, or connection ID.
    pub search: String,
    /// Earliest `occurred_at` (RFC 3339, inclusive).
    pub since: String,
    /// Latest `occurred_at` (RFC 3339, inclusive).
    pub until: String,
    /// Only rows older than this ID, for paging.
    pub before_id: Option<i64>,
}

/// Escapes `%`, `_`, and `\` so user text matches literally inside `LIKE ... ESCAPE '\'`.
fn like_pattern(text: &str) -> String {
    let mut out = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

impl AppDb {
    /// Returns up to `limit` rows matching `filter`, newest first.
    pub fn list_audit_filtered(
        &self,
        filter: &AuditFilter,
        limit: u32,
    ) -> Result<Vec<AuditRecord>, AppDbError> {
        let mut clauses: Vec<&str> = Vec::new();
        let mut args: Vec<SqlValue> = Vec::new();
        let exact = [
            ("event_type = ?", &filter.event_type),
            ("outcome = ?", &filter.outcome),
            ("username = ?", &filter.username),
            ("occurred_at >= ?", &filter.since),
            ("occurred_at <= ?", &filter.until),
        ];
        for (clause, value) in exact {
            if !value.trim().is_empty() {
                clauses.push(clause);
                args.push(SqlValue::Text(value.trim().to_string()));
            }
        }
        if !filter.search.trim().is_empty() {
            clauses.push(
                "(COALESCE(detail,'') LIKE ? ESCAPE '\\' OR COALESCE(username,'') LIKE ? ESCAPE '\\'
                  OR COALESCE(source_ip,'') LIKE ? ESCAPE '\\' OR COALESCE(connection_id,'') LIKE ? ESCAPE '\\')",
            );
            let pattern = SqlValue::Text(like_pattern(filter.search.trim()));
            args.extend(std::iter::repeat_n(pattern, 4));
        }
        if let Some(id) = filter.before_id {
            clauses.push("id < ?");
            args.push(SqlValue::Integer(id));
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        args.push(SqlValue::Integer(i64::from(limit)));
        let sql = format!(
            "SELECT id, occurred_at, event_type, outcome, user_id, username, source_ip,
                    connection_id, statement_type, row_count, detail
             FROM audit_events {where_sql} ORDER BY id DESC LIMIT ?"
        );
        let conn = self.conn()?;
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
            Ok(AuditRecord {
                id: r.get(0)?,
                occurred_at: r.get(1)?,
                event_type: r.get(2)?,
                outcome: r.get(3)?,
                user_id: r.get(4)?,
                username: r.get(5)?,
                source_ip: r.get(6)?,
                connection_id: r.get(7)?,
                statement_type: r.get(8)?,
                row_count: r.get(9)?,
                detail: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::appdb::{AuditActor, AuditEvent};

    fn db_with_rows() -> (tempfile::TempDir, AppDb) {
        let (dir, db) = crate::core::appdb::test_db();
        let alice = AuditActor {
            user_id: Some(1),
            username: Some("alice".into()),
            source_ip: Some("10.0.0.5".into()),
        };
        let bob = AuditActor {
            username: Some("bob".into()),
            ..Default::default()
        };
        for (kind, who, detail) in [
            (AuditKind::Login, &alice, "ok"),
            (AuditKind::QueryExecuted, &alice, "DROP 100% of rows"),
            (AuditKind::AccessDenied, &bob, "no grant"),
            (AuditKind::QueryExecuted, &bob, "select 1"),
        ] {
            db.record_audit(&AuditEvent::new(kind, who).detail(detail))
                .unwrap();
        }
        (dir, db)
    }

    #[test]
    fn filters_combine_and_page() {
        let (_dir, db) = db_with_rows();
        let ids = |f: &AuditFilter| -> Vec<i64> {
            db.list_audit_filtered(f, 50)
                .unwrap()
                .iter()
                .map(|r| r.id)
                .collect()
        };
        assert_eq!(ids(&AuditFilter::default()), [4, 3, 2, 1]);
        let q = AuditFilter {
            event_type: "query_executed".into(),
            ..Default::default()
        };
        assert_eq!(ids(&q), [4, 2]);
        let by_user = AuditFilter {
            username: "alice".into(),
            ..q.clone()
        };
        assert_eq!(ids(&by_user), [2]);
        let older = AuditFilter {
            before_id: Some(4),
            ..q
        };
        assert_eq!(ids(&older), [2]);
    }

    #[test]
    fn search_is_literal_and_covers_several_columns() {
        let (_dir, db) = db_with_rows();
        let find = |s: &str| {
            let f = AuditFilter {
                search: s.into(),
                ..Default::default()
            };
            db.list_audit_filtered(&f, 50).unwrap().len()
        };
        assert_eq!(find("100%"), 1);
        assert_eq!(find("%"), 1, "percent must not act as a wildcard");
        assert_eq!(find("10.0.0.5"), 2);
        assert_eq!(find("bob"), 2);
        assert_eq!(find("_"), 0);
    }

    #[test]
    fn all_kinds_have_distinct_labels() {
        let mut labels: Vec<_> = AuditKind::ALL.iter().map(|k| k.as_str()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), AuditKind::ALL.len());
    }
}
