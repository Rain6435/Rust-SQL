//! Single sign-on identities: accounts created and matched by an identity provider's subject.
//!
//! An SSO account has no usable password (its stored hash is `!`, which no verification accepts).
//! Accounts are matched by `(provider, subject)` only, never by name, so an identity provider
//! cannot take over an existing local account by presenting the same username.

use super::users::USER_COLUMNS;
use super::{now_rfc3339, AppDb, AppDbError};
use rusqlite::{params, Connection, OptionalExtension};

/// The provider label stored for OpenID Connect accounts.
pub const OIDC_PROVIDER: &str = "oidc";

/// Adds the SSO columns to databases created before single sign-on existed.
pub(super) fn migrate(conn: &Connection) -> Result<(), AppDbError> {
    let has = |name: &str| -> Result<bool, AppDbError> {
        let mut stmt = conn.prepare("PRAGMA table_info(users)")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(1))?;
        for n in names {
            if n? == name {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if !has("auth_provider")? {
        conn.execute_batch(
            "ALTER TABLE users ADD COLUMN auth_provider TEXT NOT NULL DEFAULT 'local';",
        )?;
    }
    if !has("external_subject")? {
        conn.execute_batch("ALTER TABLE users ADD COLUMN external_subject TEXT;")?;
    }
    conn.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS users_external_identity
         ON users (auth_provider, external_subject) WHERE external_subject IS NOT NULL;",
    )?;
    Ok(())
}

impl AppDb {
    /// The account linked to `subject` at `provider`, if any.
    pub fn find_sso_user(
        &self,
        provider: &str,
        subject: &str,
    ) -> Result<Option<super::User>, AppDbError> {
        Ok(self
            .conn()?
            .query_row(
                &format!(
                    "SELECT {USER_COLUMNS} FROM users WHERE auth_provider = ?1 AND external_subject = ?2"
                ),
                params![provider, subject],
                |r| {
                    Ok(super::User {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        is_admin: r.get::<_, i64>(2)? != 0,
                        created_at: r.get(3)?,
                        auth_provider: r.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    /// Creates an SSO account for `subject`, choosing a free username based on `preferred`.
    ///
    /// A name already used by another account gets a numeric suffix; it is never linked to it.
    pub fn create_sso_user(
        &self,
        provider: &str,
        subject: &str,
        preferred: &str,
        is_admin: bool,
    ) -> Result<super::User, AppDbError> {
        let base = sanitize_username(preferred);
        let conn = self.conn()?;
        let mut name = base.clone();
        for n in 2..1000 {
            let taken: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE username = ?1)",
                [&name],
                |r| r.get(0),
            )?;
            if !taken {
                break;
            }
            let suffix = format!("-{n}");
            name = format!("{}{suffix}", &base[..base.len().min(64 - suffix.len())]);
        }
        conn.execute(
            "INSERT INTO users (username, password_hash, is_admin, created_at, auth_provider, external_subject)
             VALUES (?1, '!', ?2, ?3, ?4, ?5)",
            params![name, is_admin as i64, now_rfc3339(), provider, subject],
        )?;
        let id = conn.last_insert_rowid();
        drop(conn);
        self.user_by_id(id)?.ok_or(AppDbError::NotFound("User"))
    }
}

/// Reduces an identity-provider name to the characters usernames allow (`A-Za-z0-9._-@`).
pub fn sanitize_username(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-@".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "sso-user".into()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::appdb::test_db;

    #[test]
    fn sso_accounts_are_matched_by_subject_never_by_name() {
        let (_d, db) = test_db();
        let local = db
            .create_user("alice", "a-long-local-password", true)
            .unwrap();
        // An identity provider asserting the name "alice" gets a different account.
        let sso = db
            .create_sso_user(OIDC_PROVIDER, "sub-1", "alice", false)
            .unwrap();
        assert_ne!(sso.id, local.id);
        assert_eq!(sso.username, "alice-2");
        assert_eq!(sso.auth_provider, "oidc");
        assert_eq!(
            db.find_sso_user(OIDC_PROVIDER, "sub-1")
                .unwrap()
                .unwrap()
                .id,
            sso.id
        );
        assert!(db.find_sso_user(OIDC_PROVIDER, "other").unwrap().is_none());
        assert!(db.find_sso_user("local", "sub-1").unwrap().is_none());
        // Same subject twice violates the unique identity index.
        assert!(db
            .create_sso_user(OIDC_PROVIDER, "sub-1", "x", false)
            .is_err());
    }

    #[test]
    fn sso_accounts_cannot_log_in_with_a_password() {
        let (_d, db) = test_db();
        db.create_sso_user(OIDC_PROVIDER, "s", "carol", false)
            .unwrap();
        for guess in ["!", "", "anything at all 123"] {
            assert!(
                db.verify_login("carol", guess).unwrap().is_none(),
                "{guess:?}"
            );
        }
    }

    #[test]
    fn names_are_sanitized_and_old_databases_are_migrated() {
        assert_eq!(sanitize_username(" Jane Doe/<x> "), "Jane_Doe__x_");
        assert_eq!(sanitize_username(""), "sso-user");
        assert_eq!(sanitize_username(&"a".repeat(100)).len(), 64);
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("old.db");
        {
            let c = rusqlite::Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, username TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 password_hash TEXT NOT NULL, is_admin INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL);
                 INSERT INTO users (username, password_hash, is_admin, created_at) VALUES ('legacy', 'x', 1, 't');",
            )
            .unwrap();
        }
        let db = AppDb::open(&path).unwrap();
        let u = db.list_users().unwrap();
        assert_eq!(
            (u[0].username.as_str(), u[0].auth_provider.as_str()),
            ("legacy", "local")
        );
        AppDb::open(&path).unwrap(); // reopening is idempotent
    }
}
