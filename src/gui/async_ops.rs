//! Non-blocking async bridge between the `egui` UI thread and the Tokio runtime.
//!
//! Spawns database connections, queries, metadata fetches, paging, imports, and update
//! checks onto the shared Tokio runtime, streaming typed [`GuiAsyncEvent`]s back over
//! an `mpsc` channel and waking `egui` with [`egui::Context::request_repaint`].

use crate::adapters::{CancellableQuery, DatabaseFacade};
use crate::common::types::{
    ConnectionMode, ListRoutineResult, ListTableColumnsResult, ListTableResult, ListViewResult,
    QueryRowResult, Server,
};
use crate::core::errors::DbCoreError;
use crate::core::history::HistoryPolicy;
use crate::core::paging::PageCursor;
use crate::core::servers::DiscoveredDatabase;
use crate::core::updater::UpdateCheckResult;
use crate::state::{DbObjectType, ScriptActionType, TabPage};
use eframe::egui;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex as StdMutex};
use tokio::runtime::Runtime;
use tokio::sync::Mutex as AsyncMutex;

/// Asynchronous completion or progress message delivered from Tokio tasks to the GUI thread.
#[allow(clippy::large_enum_variant)]
pub enum GuiAsyncEvent {
    /// Result of connecting (or reconnecting) to a server and target database.
    Connected {
        /// Saved server ID.
        server_id: String,
        /// Target database name.
        target_db: String,
        /// Whether this was a reconnect.
        reconnecting: bool,
        /// Whether a database was explicitly requested.
        explicit_db: bool,
        /// Whether any database was already connected before this attempt.
        was_already_connected: bool,
        /// Decrypted server configuration used for the connection.
        server: Server,
        /// Connection outcome (`Ok(mode)` or typed `DbCoreError`).
        result: Result<Option<ConnectionMode>, DbCoreError>,
    },
    /// Completed server disconnect.
    Disconnected {
        /// Whether to navigate back to the server management screen.
        return_to_servers: bool,
    },
    /// Completed concurrent per-tab connection to an additional saved server/database.
    TabConnected {
        /// Saved server ID.
        server_id: String,
        /// Server display name.
        server_name: String,
        /// Adapter/dialect key.
        client: String,
        /// Target database name.
        target_db: String,
        /// Connection outcome.
        result: Result<(), DbCoreError>,
    },
    /// Completed disconnect of a single per-tab named session.
    SessionDisconnected {
        /// Server session ID that was closed.
        server_id: String,
    },
    /// Completed isolated connection test from the Server modal.
    TestConnectionFinished {
        /// `Ok(())` or typed/string error (may carry an SSH host-key challenge).
        result: Result<(), Result<DbCoreError, String>>,
    },
    /// Completed SQL query execution for a tab.
    QueryFinished {
        /// Tab ID.
        query_id: u64,
        /// Database name.
        db_name: String,
        /// Raw SQL executed.
        sql: String,
        /// Optional parameter-bound display SQL for history.
        display_sql: Option<String>,
        /// Captured history policy.
        policy: HistoryPolicy,
        /// Elapsed milliseconds.
        elapsed_ms: u64,
        /// Execution result.
        result: Result<Vec<QueryRowResult>, String>,
        /// Optional paging cursor state.
        page: Option<TabPage>,
    },
    /// Completed query cancellation request.
    QueryCanceled {
        /// Tab ID.
        query_id: u64,
        /// Cancel outcome.
        result: Result<(), String>,
    },
    /// Completed "Load more" result paging fetch.
    MoreRowsLoaded {
        /// Tab ID.
        query_id: u64,
        /// Appended rows and updated next cursor, or error.
        result: Result<
            (
                Vec<serde_json::Map<String, serde_json::Value>>,
                Option<PageCursor>,
            ),
            String,
        >,
    },
    /// Completed database list fetch.
    DatabasesLoaded(Result<Vec<String>, String>),
    /// Completed schema/table/view/routine metadata fetch for a database.
    DatabaseObjectsLoaded {
        /// Database name.
        db_name: String,
        /// Schemas.
        schemas: Result<Vec<String>, String>,
        /// Tables.
        tables: Result<Vec<ListTableResult>, String>,
        /// Views.
        views: Result<Vec<ListViewResult>, String>,
        /// Routines.
        routines: Result<Vec<ListRoutineResult>, String>,
    },
    /// Completed table child metadata fetch (columns, triggers, indexes).
    TableDetailsLoaded {
        /// Database name.
        db_name: String,
        /// Table name.
        table: String,
        /// Columns.
        columns: Result<Vec<ListTableColumnsResult>, String>,
        /// Triggers.
        triggers: Result<Vec<String>, String>,
        /// Indexes.
        indexes: Result<Vec<String>, String>,
    },
    /// Completed default `SELECT TOP N` generation, ready to execute in a tab.
    DefaultSelectPrepared {
        /// Database name.
        db_name: String,
        /// Table/view name.
        table: String,
        /// Generated SQL or error.
        result: Result<String, String>,
    },
    /// Completed DDL/DML script generation for a database object.
    ScriptLoaded {
        /// Database name.
        db_name: String,
        /// Object name.
        item: String,
        /// Script action type.
        action: ScriptActionType,
        /// Object kind.
        object_type: DbObjectType,
        /// Generated script or error.
        result: Result<String, String>,
    },
    /// Completed Mermaid ERD generation for a database.
    ErdLoaded(Result<String, String>),
    /// Completed background column fetch for SQL autocompletion.
    CompletionColumnsLoaded {
        /// Database name.
        db_name: String,
        /// Loaded `(table, columns)` pairs.
        loaded: Vec<(String, Vec<ListTableColumnsResult>)>,
        /// Editor buffer at request time.
        text: String,
        /// Cursor char index at request time.
        cursor: usize,
        /// Whether completion was explicitly requested (`Ctrl+Space`).
        explicit: bool,
    },
    /// Completed GitHub update check.
    UpdateCheckFinished(Result<UpdateCheckResult, String>),
    /// Completed in-app self-update download/install.
    SelfUpdateFinished(Result<String, String>),
    /// Completed table column lookup for the Import modal.
    ImportColumnsLoaded {
        /// Selected table.
        table: ListTableResult,
        /// Target column list or error.
        result: Result<Vec<ListTableColumnsResult>, String>,
    },
    /// Completed row import operation for the Import modal.
    ImportFinished(Result<String, String>),
    /// Completed background loopback database discovery scan.
    DiscoveryFinished {
        /// Whether detected databases should be auto-preloaded when no servers are saved yet.
        auto_preload: bool,
        /// Verified running local databases.
        discovered: Vec<DiscoveredDatabase>,
    },
}

/// Shared non-blocking async state owned by [`crate::gui::RustSqlGuiApp`].
pub struct GuiAsyncBridge {
    /// Live database facade accessed exclusively from background Tokio tasks.
    pub db: Arc<AsyncMutex<DatabaseFacade>>,
    /// Lock-free-from-DB registry of in-flight cancellable queries so Cancel never waits on `db`.
    pub cancel_handles: Arc<StdMutex<HashMap<u64, Arc<dyn CancellableQuery>>>>,
    /// Sender cloned into spawned Tokio tasks.
    pub tx: mpsc::Sender<GuiAsyncEvent>,
    /// Receiver drained once per `egui` frame.
    pub rx: mpsc::Receiver<GuiAsyncEvent>,
    /// Count of background tasks currently running.
    pub in_flight: usize,
    /// Captured `egui::Context` used by background tasks to wake the UI thread.
    pub ctx: Option<egui::Context>,
}

impl GuiAsyncBridge {
    /// Creates a new [`GuiAsyncBridge`] backed by an empty [`DatabaseFacade`].
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            db: Arc::new(AsyncMutex::new(DatabaseFacade::new())),
            cancel_handles: Arc::new(StdMutex::new(HashMap::new())),
            tx,
            rx,
            in_flight: 0,
            ctx: None,
        }
    }

    /// Sends `event` to the UI thread and wakes `egui` if a context has been captured.
    pub fn emit(
        tx: &mpsc::Sender<GuiAsyncEvent>,
        ctx: &Option<egui::Context>,
        event: GuiAsyncEvent,
    ) {
        let _ = tx.send(event);
        if let Some(c) = ctx {
            c.request_repaint();
        }
    }

    /// Spawns `fut` on `rt`, incrementing `in_flight` and delivering its resulting [`GuiAsyncEvent`].
    pub fn spawn_event<F>(&mut self, rt: &Arc<Runtime>, fut: F)
    where
        F: std::future::Future<Output = GuiAsyncEvent> + Send + 'static,
    {
        self.in_flight += 1;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        rt.spawn(async move {
            let ev = fut.await;
            Self::emit(&tx, &ctx, ev);
        });
    }
}

impl Default for GuiAsyncBridge {
    fn default() -> Self {
        Self::new()
    }
}
