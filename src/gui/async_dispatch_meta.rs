//! Non-blocking Tokio task dispatchers for metadata discovery, SQL scripts, ERD generation,
//! autocomplete column prefetching, and table data import in [`RustSqlGuiApp`].

use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::RustSqlGuiApp;
use crate::state::{DbObjectType, ScriptActionType};

impl RustSqlGuiApp {
    /// Spawns a non-blocking database list fetch.
    pub(crate) fn spawn_fetch_databases(&mut self) {
        let Some(db_name) = self.store.current_database() else {
            return;
        };
        let filter = self
            .store
            .connections
            .server
            .as_ref()
            .and_then(|s| s.filter.as_ref())
            .map(|f| f.to_database_filter());
        let db_arc = self.async_ops.db.clone();
        let rt = self.rt.clone();
        self.store.databases.is_fetching = true;
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let res = db.list_databases(&db_name, filter.as_ref()).await;
            GuiAsyncEvent::DatabasesLoaded(res)
        });
    }

    /// Spawns a non-blocking fetch of schemas, tables, views, and routines for `db_name`.
    pub(crate) fn spawn_fetch_database_objects(&mut self, db_name: &str) {
        let filter = self
            .store
            .connections
            .server
            .as_ref()
            .and_then(|s| s.filter.as_ref())
            .map(|f| f.to_schema_filter());
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let rt = self.rt.clone();
        self.store.tables.is_fetching = true;
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let schemas = db.list_schemas(&db_owned, filter.as_ref()).await;
            let tables = db.list_tables(&db_owned, filter.as_ref()).await;
            let views = db.list_views(&db_owned, filter.as_ref()).await;
            let routines = db.list_routines(&db_owned, filter.as_ref()).await;
            GuiAsyncEvent::DatabaseObjectsLoaded {
                db_name: db_owned,
                schemas,
                tables,
                views,
                routines,
            }
        });
    }

    /// Spawns a non-blocking fetch of columns, triggers, and indexes for `table`.
    pub(crate) fn spawn_fetch_table_details(
        &mut self,
        db_name: &str,
        table: &str,
        schema: Option<&str>,
    ) {
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let tbl_owned = table.to_string();
        let schema_owned = schema.map(str::to_string);
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let s = schema_owned.as_deref();
            let columns = db.list_table_columns(&db_owned, &tbl_owned, s).await;
            let triggers = db.list_table_triggers(&db_owned, &tbl_owned, s).await;
            let indexes = db.list_table_indexes(&db_owned, &tbl_owned, s).await;
            GuiAsyncEvent::TableDetailsLoaded {
                db_name: db_owned,
                table: tbl_owned,
                columns,
                triggers,
                indexes,
            }
        });
    }

    /// Spawns generation of the default `SELECT TOP N` query for `table` and executes it on arrival.
    pub(crate) fn spawn_default_select(
        &mut self,
        db_name: &str,
        table: &str,
        schema: Option<&str>,
    ) {
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let tbl_owned = table.to_string();
        let schema_owned = schema.map(str::to_string);
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let result = db
                .get_query_select_top(&db_owned, &tbl_owned, schema_owned.as_deref(), None)
                .await;
            GuiAsyncEvent::DefaultSelectPrepared {
                db_name: db_owned,
                table: tbl_owned,
                result,
            }
        });
    }

    /// Spawns DDL/DML script generation for `item`, or immediately appends if cached.
    pub(crate) fn spawn_sql_script(
        &mut self,
        db_name: &str,
        item: &str,
        action: ScriptActionType,
        object_type: DbObjectType,
        schema: Option<&str>,
    ) {
        if !self.store.sqlscripts.did_invalidate {
            if let Some(cached) = self
                .store
                .sqlscripts
                .scripts_by_object
                .get(db_name)
                .and_then(|m| m.get(item))
                .and_then(|s| s.get(action))
                .map(str::to_string)
            {
                self.store.append_query(&cached);
                return;
            }
        }
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let item_owned = item.to_string();
        let schema_owned = schema.map(str::to_string);
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let s = schema_owned.as_deref();
            let result = match (action, object_type) {
                (ScriptActionType::Create, DbObjectType::Table) => db
                    .get_table_create_script(&db_owned, &item_owned, s)
                    .await
                    .map(|v| v.join("\n")),
                (ScriptActionType::Select, DbObjectType::Table) => {
                    db.get_table_select_script(&db_owned, &item_owned, s).await
                }
                (ScriptActionType::Insert, DbObjectType::Table) => {
                    db.get_table_insert_script(&db_owned, &item_owned, s).await
                }
                (ScriptActionType::Update, DbObjectType::Table) => {
                    db.get_table_update_script(&db_owned, &item_owned, s).await
                }
                (ScriptActionType::Delete, DbObjectType::Table) => {
                    db.get_table_delete_script(&db_owned, &item_owned, s).await
                }
                (ScriptActionType::Create, DbObjectType::View) => db
                    .get_view_create_script(&db_owned, &item_owned, s)
                    .await
                    .map(|v| v.join("\n")),
                (ScriptActionType::Create, DbObjectType::Function) => db
                    .get_routine_create_script(&db_owned, &item_owned, "FUNCTION", s)
                    .await
                    .map(|v| v.join("\n")),
                (ScriptActionType::Create, DbObjectType::Procedure) => db
                    .get_routine_create_script(&db_owned, &item_owned, "PROCEDURE", s)
                    .await
                    .map(|v| v.join("\n")),
                _ => Err("Unsupported script action for object type".to_string()),
            };
            GuiAsyncEvent::ScriptLoaded {
                db_name: db_owned,
                item: item_owned,
                action,
                object_type,
                result,
            }
        });
    }
}
