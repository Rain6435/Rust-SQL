//! Process-wide opt-in for the in-memory dialect emulator.
//!
//! Only PostgreSQL, Redshift, and SQLite have live drivers. MySQL, MariaDB, SQL Server, and
//! Cassandra can only be emulated, and only after the user opts in with `--emulate` or the
//! `emulateUnsupportedDialects` config setting. Without the opt-in, connecting to those
//! dialects fails with [`DbCoreError::LiveConnectionNotImplemented`](crate::core::errors::DbCoreError).

use std::sync::atomic::{AtomicBool, Ordering};

static EMULATION_ENABLED: AtomicBool = AtomicBool::new(false);

/// Enables or disables emulation for dialects that have no live driver.
pub fn set_emulation_enabled(enabled: bool) {
    EMULATION_ENABLED.store(enabled, Ordering::SeqCst);
}

/// Returns whether the user has opted in to emulation for dialects without a live driver.
pub fn emulation_enabled() -> bool {
    EMULATION_ENABLED.load(Ordering::SeqCst)
}

/// Returns whether `adapter_key` connects to a real server (never to the emulator).
pub fn has_live_driver(adapter_key: &str) -> bool {
    matches!(
        adapter_key,
        "postgresql" | "redshift" | "sqlite" | "mysql" | "mariadb" | "sqlserver" | "cassandra"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_dialects_have_live_drivers() {
        for key in [
            "postgresql",
            "redshift",
            "sqlite",
            "mysql",
            "mariadb",
            "sqlserver",
            "cassandra",
        ] {
            assert!(has_live_driver(key), "{key} should be live");
        }
        assert!(!has_live_driver("custom"), "custom should not be live");
    }
}
