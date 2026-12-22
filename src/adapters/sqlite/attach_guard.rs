//! Blocks `ATTACH`/`VACUUM INTO` statements that target the application's own config or
//! credential database, regardless of connection policy.
//!
//! The safety analyzer (`core::safety`) rates these `Critical` and Read-Only mode blocks them,
//! but an unrestricted connection has no policy to check against. `ATTACH` opens a second,
//! independently-writable database handle inside an otherwise-constrained SQLite session, so a
//! user with query access to *any* SQLite connection could otherwise attach and overwrite
//! `rust-sql.db`/`rust-sql.json` directly. This is a narrow, path-specific backstop: it does not
//! sandbox `ATTACH` against arbitrary files, only against the app's own state.

use crate::core::appdb;
use crate::core::config::get_config_path;
use crate::core::errors::DbCoreError;
use std::path::{Path, PathBuf};

/// Returns the quoted path argument of an `ATTACH [DATABASE] '<path>' AS ...` or
/// `VACUUM ... INTO '<path>'` statement, if `stmt_text` (after leading/trailing whitespace is
/// trimmed) is one of those statements. Case-insensitive; tolerates `'`, `"`, or backtick
/// quoting, matching what SQLite itself accepts for a string literal here.
fn attach_or_vacuum_into_target(stmt_text: &str) -> Option<&str> {
    let trimmed = stmt_text.trim();
    let rest = if let Some(r) = strip_ci(trimmed, "ATTACH") {
        let r = strip_ci(r.trim_start(), "DATABASE").unwrap_or(r);
        r.trim_start()
    } else {
        let after_vacuum = strip_ci(trimmed, "VACUUM")?;
        let lower = after_vacuum.to_ascii_lowercase();
        let into_at = lower.find("into")?;
        // `INTO` must be a whole word, not part of a longer identifier.
        let before_ok = after_vacuum[..into_at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after_ok = after_vacuum[into_at + 4..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        if !before_ok || !after_ok {
            return None;
        }
        after_vacuum[into_at + 4..].trim_start()
    };
    let quote = rest.chars().next()?;
    if !matches!(quote, '\'' | '"' | '`') {
        return None;
    }
    let body = &rest[quote.len_utf8()..];
    let end = body.find(quote)?;
    Some(&body[..end])
}

fn strip_ci<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    if s.len() < word.len() || !s[..word.len()].eq_ignore_ascii_case(word) {
        return None;
    }
    match s[word.len()..].chars().next() {
        None => Some(&s[word.len()..]),
        Some(c) if !c.is_alphanumeric() && c != '_' => Some(&s[word.len()..]),
        _ => None,
    }
}

/// Resolves `path` the same way SQLite would from the process's current directory, without
/// requiring the file to exist (an `ATTACH` target is usually new).
fn lexically_normalize(path: &str) -> PathBuf {
    let path = Path::new(path);
    let base = std::env::current_dir().unwrap_or_default();
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn resolve(path: &str) -> PathBuf {
    let normalized = lexically_normalize(path);
    std::fs::canonicalize(&normalized).unwrap_or(normalized)
}

/// Returns an error if `stmt_text` is an `ATTACH`/`VACUUM INTO` naming the application's own
/// configuration file or database as its target. A no-op for every other statement, including
/// an `ATTACH`/`VACUUM INTO` whose path cannot be determined from the statement text (for
/// example, a bound parameter) — this guard only catches the path when it is a literal in the
/// SQL text.
pub fn reject_attach_on_app_state(stmt_text: &str) -> Result<(), DbCoreError> {
    let Some(target) = attach_or_vacuum_into_target(stmt_text) else {
        return Ok(());
    };
    if target.eq_ignore_ascii_case(":memory:") || target.is_empty() {
        return Ok(());
    }
    let resolved = resolve(target);
    let protected = [
        resolve(&get_config_path().to_string_lossy()),
        resolve(&appdb::default_path().to_string_lossy()),
    ];
    if protected.contains(&resolved) {
        return Err(DbCoreError::Message(
            "This statement would attach or vacuum into Rust-SQL's own configuration or \
             account database, which is not allowed from a SQL connection."
                .to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_attach_and_vacuum_into_targets() {
        assert_eq!(
            attach_or_vacuum_into_target("ATTACH DATABASE '/tmp/a.db' AS a"),
            Some("/tmp/a.db")
        );
        assert_eq!(
            attach_or_vacuum_into_target("attach '/tmp/a.db' as a"),
            Some("/tmp/a.db")
        );
        assert_eq!(
            attach_or_vacuum_into_target("VACUUM INTO '/tmp/copy.db'"),
            Some("/tmp/copy.db")
        );
        assert_eq!(
            attach_or_vacuum_into_target("VACUUM main INTO '/tmp/copy.db'"),
            Some("/tmp/copy.db")
        );
        assert_eq!(attach_or_vacuum_into_target("VACUUM"), None);
        assert_eq!(attach_or_vacuum_into_target("SELECT 1"), None);
        assert_eq!(attach_or_vacuum_into_target("SELECT INTO_THING()"), None);
    }

    #[test]
    fn blocks_attach_on_the_configured_app_paths() {
        crate::core::config::set_config_path_override(Some(std::path::PathBuf::from(
            "/tmp/rust-sql-attach-guard-test.json",
        )));
        let db_path = appdb::default_path();
        let sql = format!("ATTACH DATABASE '{}' AS a", db_path.display());
        assert!(reject_attach_on_app_state(&sql).is_err());
        assert!(reject_attach_on_app_state("ATTACH DATABASE '/tmp/other.db' AS a").is_ok());
        assert!(reject_attach_on_app_state("SELECT 1").is_ok());
        crate::core::config::set_config_path_override(None);
    }
}
