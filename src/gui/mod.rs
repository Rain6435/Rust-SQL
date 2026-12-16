//! Native cross-platform Desktop GUI powered by `eframe` / `egui`.

pub mod app_shell;
pub mod async_apply;
pub mod async_apply_meta;
pub mod async_dispatch;
pub mod async_dispatch_meta;
pub mod async_dispatch_query;
pub mod async_dispatch_tools;
pub mod async_ops;
pub mod cell_inspector;
pub mod cell_inspector_json;
pub mod completion;
pub mod connect_button;
pub mod engine_logos;
pub mod erd_canvas;
pub mod erd_parse;
pub mod explain_view;
pub mod file_dialog;
pub mod footer_bar;
pub mod grid_cell_kind;
pub mod grid_edit_ui;
pub mod grid_tools;
pub mod header_actions;
pub mod header_footer;
pub mod header_menus;
pub mod icons;
pub mod icons_buttons;
pub mod icons_engines;
pub mod icons_paint;
pub mod icons_paint_extra;
pub mod logo;
pub mod modal_dba;
pub mod modal_dba_dump;
pub mod modal_designer;
pub mod modal_diff;
pub mod modal_erd;
pub mod modal_escape;
pub mod modal_host_keys;
pub mod modal_import;
#[cfg(test)]
mod modal_import_tests;
pub mod modal_info;
pub mod modal_server;
pub mod modal_server_fields;
pub mod modal_server_ssh;
pub mod modal_settings;
pub mod modal_settings_theme;
pub mod modal_tx;
pub mod modal_window;
pub mod modals_files;
pub mod modals_safety;
pub mod modals_tools;
pub mod panel_ai;
pub mod query_editor;
pub mod query_editor_bars;
pub mod query_editor_tabs;
pub mod query_editor_toolbar;
pub mod query_results;
pub mod query_results_cell;
pub mod query_results_header;
pub mod query_results_table;
pub mod query_results_toolbar;
pub mod result_flash;
pub mod server_cards;
pub mod server_discovery;
pub mod server_draft;
pub mod server_draft_convert;
pub mod server_management;
pub mod settings_draft;
pub mod sidebar;
pub mod sidebar_objects;
pub mod sidebar_schemas;
pub mod sql_highlight;
pub mod sql_highlight_find;
pub mod tab_widget;
pub mod theme;
pub mod theme_apply;
pub mod theme_button;
pub mod theme_contrast;
pub mod theme_dialect;
pub mod theme_palette;
pub mod theme_tokens;
pub mod theme_web_tokens;
pub mod theme_widgets;
pub mod tree_row;

pub use server_draft::ServerFormDraft;
pub use settings_draft::SettingsFormDraft;

use crate::core::result_ops::{ColumnStats, SortDirection};
use crate::core::safety::QuerySafetyReport;
use crate::core::updater::UpdateCheckResult;
use crate::state::AppStore;
use eframe::egui;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::runtime::Runtime;

/// Top-level navigation route inside the Desktop GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveRoute {
    /// Server cards/list dashboard and connection manager.
    ServerManagement,
    /// Connected database explorer, multi-tab SQL editor, and result viewer for the given `server_id`.
    QueryBrowser(String),
}

/// Complete state of the `eframe` / `egui` native Desktop GUI application.
pub struct RustSqlGuiApp {
    /// Shared Tokio async runtime for executing database queries and SSH tunnels.
    pub rt: Arc<Runtime>,
    /// Central application state store and database facade.
    pub store: AppStore,
    /// Current screen route.
    pub route: ActiveRoute,
    /// Search filter text on the server management screen.
    pub server_filter: String,
    /// Editable draft state for the Server Add/Edit modal.
    pub server_draft: ServerFormDraft,
    /// Editable draft state for the Settings modal.
    pub settings_draft: SettingsFormDraft,
    /// Whether the server deletion confirmation dialog is open.
    pub confirm_delete_server: bool,
    /// Whether the left-hand database object sidebar is collapsed.
    pub sidebar_collapsed: bool,
    /// Search filter text for narrowing databases in the sidebar.
    pub db_search_filter: String,
    /// Per-database object search filters in the sidebar.
    pub db_obj_filters: HashMap<String, String>,
    /// Set of expanded database names in the sidebar tree.
    pub expanded_databases: HashSet<String>,
    /// Set of expanded `(database, table)` pairs in the sidebar tree.
    pub expanded_tables: HashSet<(String, String)>,
    /// Query tab ID currently being renamed inline, if any.
    pub renaming_tab_id: Option<u64>,
    /// Text buffer for inline tab renaming.
    pub rename_tab_buffer: String,
    /// Whether SQL editor text should wrap horizontally.
    pub wrap_contents: bool,
    /// Monospace font size in points for the SQL code editor.
    pub editor_font_size: f32,
    /// Cell value currently open in the content preview modal (`Plain Text` / `JSON`).
    pub preview_cell_value: Option<Value>,
    /// Active preview mode (`"plain"` or `"json"`).
    pub preview_mode: String,
    /// Whether the dialect query notes modal is open.
    pub show_client_info_modal: bool,
    /// Whether the keyboard shortcuts reference modal is open.
    pub show_shortcuts_modal: bool,
    /// Input buffer for interactive SSH private-key passphrase prompts.
    pub ssh_passphrase_input: String,
    /// Whether the trusted SSH host keys manager is open.
    pub show_host_keys_modal: bool,
    /// File path input buffer for Save/Open/Export dialogs.
    pub file_dialog_path: String,
    /// Whether the Save Query `.sql` modal is open.
    pub show_save_query_modal: bool,
    /// Whether the Open Query `.sql` modal is open.
    pub show_open_query_modal: bool,
    /// Active `(result_index, export_format)` tuple when the Export Result modal is open.
    pub show_export_file_modal: Option<(usize, String)>,
    /// Substring filter applied to result table rows.
    pub result_filter_text: String,
    /// Active `(column_name, SortDirection)` applied to result table rows.
    pub result_sort_col: Option<(String, SortDirection)>,
    /// Pending `(sql, QuerySafetyReport)` awaiting user confirmation for destructive queries.
    pub pending_safety_confirm: Option<(String, QuerySafetyReport)>,
    /// Whether the SQL Bookmarks & Execution Audit History modal is open.
    pub show_bookmarks_modal: bool,
    /// Input buffer for a new bookmark's title.
    pub bookmark_title_input: String,
    /// Input buffer for a new bookmark's comma-separated tags.
    pub bookmark_tags_input: String,
    /// Search filter inside the Bookmarks & History modal.
    pub bookmark_search_input: String,
    /// Computed column statistics displayed in the Column Stats modal.
    pub stats_modal_data: Option<Vec<ColumnStats>>,
    /// Generated Mermaid `erDiagram` displayed in the Schema ERD modal.
    pub erd_modal_diagram: Option<String>,
    /// Result of an interactive "Check for Updates" request, when the update modal is open.
    pub update_modal_state: Option<Result<UpdateCheckResult, String>>,
    /// Message displayed after an in-app self-update attempt.
    pub update_apply_message: Option<Result<String, String>>,
    /// Autocomplete suggestions shown under the SQL editor.
    pub completion: Option<crate::core::completion::Completions>,
    /// Data import modal state, while the modal is open.
    pub import_modal: Option<modal_import::ImportModalState>,
    /// Cached GPU texture handle for the application logo.
    pub logo_texture: Option<egui::TextureHandle>,
    /// Non-blocking channel bridge to background Tokio database tasks.
    pub async_ops: async_ops::GuiAsyncBridge,
    /// Last known character cursor index in the active SQL editor.
    pub editor_cursor_char: Option<usize>,
    /// Tab ID awaiting user confirmation to close while an uncommitted transaction is open.
    pub pending_close_tx_tab: Option<u64>,
    /// Whether a Disconnect action is awaiting confirmation due to open transactions.
    pub pending_disconnect_tx: bool,
    /// DBA Server Activity Monitor and Dump/Restore modal state.
    pub dba: modal_dba::DbaUiState,
    /// SQL editor Find & Replace bar state.
    pub find_replace: sql_highlight::FindReplaceState,
    /// Inline data grid editing and SQL diff preview state.
    pub grid_edit: grid_edit_ui::GridEditUiState,
    /// Server-side table browsing and side-panel rich cell/row inspector state.
    pub cell_inspector: cell_inspector::CellInspectorState,
    /// Optional, disabled-by-default AI SQL Assistant panel state.
    pub ai_panel: panel_ai::AiPanelState,
    /// Visual Table Designer and Schema Diff modal state.
    pub schema_tools: modal_designer::SchemaToolsUiState,
    /// Whether to hide built-in system schemas (`pg_catalog`, `information_schema`, etc.) by default.
    pub hide_system_schemas: bool,
    /// Extended catalog objects (Materialized Views, Sequences, Enums, Extensions, Partitions, Roles) per DB.
    pub catalog_by_db: HashMap<String, Vec<crate::core::catalog::CatalogObject>>,
    /// Interactive pan/zoom ERD canvas state.
    pub erd_canvas: erd_canvas::ErdCanvasState,
    /// Whether initial startup local database discovery has been triggered.
    pub startup_discovery_done: bool,
    /// Whether the user dismissed the detected local databases banner this session.
    pub discovery_banner_dismissed: bool,
}

pub use app_shell::run_native_gui;
