//! Query governance: decides whether a statement may run under a connection's policy.
//!
//! The decision is structural, made on the parsed statements (see [`crate::core::safety`]), so
//! comments and string literals cannot hide a forbidden statement. A script that cannot be
//! parsed is treated as destructive and modifying, so it is refused by the read-only and
//! destructive rules.

use crate::core::appdb::ConnectionPolicy;
use crate::core::safety::{analyze_script, RiskLevel, SqlDialect};
use crate::core::sql_identifier::StatementKind;

/// Statement kinds an administrator may block, in the order the UI lists them.
pub const BLOCKABLE_STATEMENTS: &[StatementKind] = &[
    StatementKind::Insert,
    StatementKind::Update,
    StatementKind::Delete,
    StatementKind::Merge,
    StatementKind::Truncate,
    StatementKind::Copy,
    StatementKind::Exec,
    StatementKind::AnonBlock,
    StatementKind::Grant,
    StatementKind::Revoke,
    StatementKind::CreateTable,
    StatementKind::AlterTable,
    StatementKind::DropTable,
    StatementKind::DropView,
    StatementKind::DropIndex,
    StatementKind::DropSchema,
    StatementKind::DropDatabase,
    StatementKind::CreateFunction,
    StatementKind::CreateProcedure,
    StatementKind::Set,
];

/// Checks `sql` against `policy`, returning the reason it is refused.
pub fn check(policy: &ConnectionPolicy, sql: &str, dialect: SqlDialect) -> Result<(), String> {
    if policy.is_unrestricted() || sql.trim().is_empty() {
        return Ok(());
    }
    // Destructive risk is judged without read-only mode, which would rate every write critical.
    let analysis = analyze_script(sql, dialect, false);
    if policy.read_only && !analysis.is_read_only_safe() {
        let what = analysis
            .statements
            .iter()
            .find(|s| !s.parsed || s.access != crate::core::safety::StatementAccess::ReadOnly)
            .map(|s| s.kind.as_str())
            .unwrap_or("UNKNOWN");
        return Err(format!(
            "Blocked by connection policy: this connection is read-only ({what} is not allowed)."
        ));
    }
    if let Some(s) = analysis.statements.iter().find(|s| {
        policy
            .blocked_statements
            .iter()
            .any(|b| b == s.kind.as_str())
    }) {
        return Err(format!(
            "Blocked by connection policy: {} statements are not allowed on this connection.",
            s.kind
        ));
    }
    if policy.block_destructive {
        if let Some(s) = analysis
            .statements
            .iter()
            .find(|s| s.risk == RiskLevel::Critical)
        {
            return Err(format!(
                "Blocked by connection policy: destructive statements are not allowed. {}",
                s.reason.clone().unwrap_or_default()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(f: impl FnOnce(&mut ConnectionPolicy)) -> ConnectionPolicy {
        let mut p = ConnectionPolicy {
            connection_id: "c".into(),
            ..Default::default()
        };
        f(&mut p);
        p
    }
    fn run(p: &ConnectionPolicy, sql: &str) -> Result<(), String> {
        check(p, sql, SqlDialect::Generic)
    }

    #[test]
    fn unrestricted_policy_allows_everything() {
        assert!(run(&policy(|_| {}), "DROP TABLE t").is_ok());
    }

    #[test]
    fn read_only_allows_selects_and_refuses_writes_even_when_hidden() {
        let p = policy(|p| p.read_only = true);
        assert!(run(&p, "SELECT 1; -- DELETE FROM t").is_ok());
        assert!(run(&p, "SELECT 'DROP TABLE t'").is_ok());
        for sql in [
            "DELETE FROM t WHERE id = 1",
            "SELECT 1; INSERT INTO t VALUES (1)",
            "totally not sql",
        ] {
            let err = run(&p, sql).unwrap_err();
            assert!(err.contains("read-only"), "{sql}: {err}");
        }
    }

    #[test]
    fn destructive_rule_allows_scoped_writes_only() {
        let p = policy(|p| p.block_destructive = true);
        assert!(run(&p, "UPDATE t SET a = 1 WHERE id = 2").is_ok());
        assert!(run(&p, "INSERT INTO t VALUES (1)").is_ok());
        for sql in [
            "DELETE FROM t",
            "UPDATE t SET a = 1",
            "TRUNCATE t",
            "DROP TABLE t",
            "garbage ;;; (",
        ] {
            assert!(run(&p, sql).unwrap_err().contains("destructive"), "{sql}");
        }
    }

    #[test]
    fn blocked_statement_kinds_are_matched_by_parsed_kind() {
        let p = policy(|p| p.blocked_statements = vec!["DROP_TABLE".into(), "GRANT".into()]);
        assert!(run(&p, "SELECT 'drop table x'").is_ok());
        assert!(run(&p, "DELETE FROM t WHERE id = 1").is_ok());
        assert!(run(&p, "/* hi */ drop table t")
            .unwrap_err()
            .contains("DROP_TABLE"));
        assert!(run(&p, "SELECT 1; GRANT ALL ON t TO bob")
            .unwrap_err()
            .contains("GRANT"));
    }

    #[test]
    fn every_blockable_statement_has_a_distinct_label() {
        let mut labels: Vec<_> = BLOCKABLE_STATEMENTS.iter().map(|k| k.as_str()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), BLOCKABLE_STATEMENTS.len());
        assert!(!labels.contains(&"UNKNOWN"));
    }
}
