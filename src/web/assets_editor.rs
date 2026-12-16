//! Web UI script for SQL autocomplete, query tabs, read-only toggle, and file import, served at
//! `/assets/editor.js` (source: `web/editor.js`).
//!
//! Autocomplete calls `DB_COMPLETE` as you type (debounced) or on Ctrl+Space; Up/Down pick a
//! suggestion, Tab or a click inserts it, Esc hides the list. Cursor positions are sent as
//! Unicode code-point indexes, which is how the server counts characters.
//!
//! Import reads the chosen file in the browser, previews it through `DB_IMPORT_PREVIEW`, lets
//! the user map each source column to a table column (or skip it), and runs `DB_IMPORT_RUN`
//! through `/api/ipc/import`. Large imports need the confirmation checkbox. All values are
//! shown as text, never as HTML, and every call carries the CSRF token.

/// The editor script.
pub const RUST_SQL_WEB_EDITOR_JS: &str = include_str!("../../web/editor.js");
