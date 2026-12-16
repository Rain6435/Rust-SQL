//! Embedded single-page frontend served by the `--web` server.
//!
//! The files live in `web/` and are compiled in with `include_str!`, so there is no build step
//! and nothing is read from disk at run time. The page signs in through `/api/login`, keeps the
//! CSRF token in memory only, and sends it as `X-CSRF-Token` on every IPC call. It connects by
//! saved connection ID and never sees a password. Query parameters are sent as a JSON object, so
//! numbers, booleans, and null keep their types; the server binds them through prepared
//! statements. Values from the server or the database are inserted as text, never as HTML.
//! Autocomplete, tabs, and import live in [`crate::web::assets_editor`].
//!
//! `web/tokens.css` mirrors the desktop palettes in `src/gui/theme_palette.rs`; a test in the
//! GUI theme module keeps the two in step.

/// Single-page application shell served at `/`.
pub const RUST_SQL_WEB_HTML: &str = include_str!("../../web/index.html");
/// Design tokens (colours, spacing, radii) shared with the desktop GUI.
pub const RUST_SQL_WEB_TOKENS_CSS: &str = include_str!("../../web/tokens.css");
/// Layout and component styles.
pub const RUST_SQL_WEB_APP_CSS: &str = include_str!("../../web/app.css");
/// Session, connection, and workspace script.
pub const RUST_SQL_WEB_APP_JS: &str = include_str!("../../web/app.js");
/// Administrator views (audit log).
pub const RUST_SQL_WEB_ADMIN_JS: &str = include_str!("../../web/admin.js");
/// Administrator views (users, grants, sessions).
pub const RUST_SQL_WEB_ADMIN_USERS_JS: &str = include_str!("../../web/admin_users.js");
/// Administrator views (query policies).
pub const RUST_SQL_WEB_ADMIN_POLICIES_JS: &str = include_str!("../../web/admin_policies.js");
/// Administrator views (saved connections).
pub const RUST_SQL_WEB_ADMIN_SERVERS_JS: &str = include_str!("../../web/admin_servers.js");
/// Result grid script.
pub const RUST_SQL_WEB_RESULTS_JS: &str = include_str!("../../web/results.js");

/// Looks up an embedded static asset by its file name under `/assets/`.
pub fn asset(name: &str) -> Option<(&'static str, &'static str)> {
    use crate::web::assets_editor::RUST_SQL_WEB_EDITOR_JS;
    const JS: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    match name {
        "tokens.css" => Some((CSS, RUST_SQL_WEB_TOKENS_CSS)),
        "app.css" => Some((CSS, RUST_SQL_WEB_APP_CSS)),
        "app.js" => Some((JS, RUST_SQL_WEB_APP_JS)),
        "admin.js" => Some((JS, RUST_SQL_WEB_ADMIN_JS)),
        "admin_users.js" => Some((JS, RUST_SQL_WEB_ADMIN_USERS_JS)),
        "admin_policies.js" => Some((JS, RUST_SQL_WEB_ADMIN_POLICIES_JS)),
        "admin_servers.js" => Some((JS, RUST_SQL_WEB_ADMIN_SERVERS_JS)),
        "results.js" => Some((JS, RUST_SQL_WEB_RESULTS_JS)),
        "editor.js" => Some((JS, RUST_SQL_WEB_EDITOR_JS)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_asset_the_page_references_is_served() {
        for name in [
            "tokens.css",
            "app.css",
            "app.js",
            "admin.js",
            "admin_users.js",
            "admin_policies.js",
            "admin_servers.js",
            "results.js",
            "editor.js",
        ] {
            let (_, body) = asset(name).unwrap_or_else(|| panic!("{name} not embedded"));
            assert!(!body.is_empty(), "{name} is empty");
            assert!(
                RUST_SQL_WEB_HTML.contains(&format!("/assets/{name}")),
                "index.html does not reference {name}"
            );
        }
        assert!(asset("../Cargo.toml").is_none());
    }

    #[test]
    fn page_keeps_the_hooks_automation_relies_on() {
        for hook in ["statement-timeout", "emulated-banner", "logout-btn"] {
            assert!(RUST_SQL_WEB_HTML.contains(hook), "{hook} missing");
        }
        for hook in [
            "connect-button",
            "query-editor",
            "db-item-Table",
            "query-params",
            "load-more",
            "page-info",
        ] {
            assert!(
                RUST_SQL_WEB_APP_JS.contains(hook) || RUST_SQL_WEB_RESULTS_JS.contains(hook),
                "{hook} missing"
            );
        }
    }
}
