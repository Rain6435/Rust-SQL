//! Non-blocking Tokio task dispatchers for ERD generation, autocomplete column prefetching,
//! and table data import in [`RustSqlGuiApp`].

use crate::common::types::{ListTableColumnsResult, ListTableResult, TableKeysResult};
use crate::core::completion::referenced_tables;
use crate::core::import::ImportRequest;
use crate::core::result_ops::generate_mermaid_erd;
use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::RustSqlGuiApp;
use std::collections::HashMap;

impl RustSqlGuiApp {
    /// Spawns Mermaid ERD generation for `db_name`.
    pub(crate) fn spawn_generate_erd(&mut self, db_name: &str) {
        let tables = self
            .store
            .tables
            .items_by_database
            .get(db_name)
            .cloned()
            .unwrap_or_default();
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let rt = self.rt.clone();
        self.store.status = "Generating schema ERD...".to_string();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let tables = if tables.is_empty() {
                db.list_tables(&db_owned, None).await.unwrap_or_default()
            } else {
                tables
            };
            let mut cols_map: HashMap<String, Vec<ListTableColumnsResult>> = HashMap::new();
            let mut keys_map: HashMap<String, Vec<TableKeysResult>> = HashMap::new();
            for tbl in tables {
                if crate::core::catalog::is_system_table_schema(tbl.schema.as_deref()) {
                    continue;
                }
                let cols = db
                    .list_table_columns(&db_owned, &tbl.name, tbl.schema.as_deref())
                    .await
                    .unwrap_or_default();
                let keys = db
                    .get_table_keys(&db_owned, &tbl.name, tbl.schema.as_deref())
                    .await
                    .unwrap_or_default();
                cols_map.insert(tbl.name.clone(), cols);
                keys_map.insert(tbl.name, keys);
            }
            GuiAsyncEvent::ErdLoaded(Ok(generate_mermaid_erd(&cols_map, &keys_map)))
        });
    }

    /// Spawns background column prefetching for uncached tables referenced in `text`.
    pub(crate) fn spawn_load_completion_columns(
        &mut self,
        db_name: &str,
        text: &str,
        cursor: usize,
        explicit: bool,
    ) {
        let known = self
            .store
            .tables
            .items_by_database
            .get(db_name)
            .cloned()
            .unwrap_or_default();
        let missing: Vec<(String, Option<String>)> = referenced_tables(text)
            .into_iter()
            .filter_map(|(name, _)| {
                let t = known.iter().find(|t| t.name.eq_ignore_ascii_case(&name))?;
                let cached = self
                    .store
                    .columns
                    .columns_by_table
                    .get(db_name)
                    .is_some_and(|m| m.contains_key(&t.name));
                (!cached).then(|| (t.name.clone(), t.schema.clone()))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let text_owned = text.to_string();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let mut loaded = Vec::new();
            for (table, schema) in missing {
                if let Ok(cols) = db
                    .list_table_columns(&db_owned, &table, schema.as_deref())
                    .await
                {
                    loaded.push((table, cols));
                }
            }
            GuiAsyncEvent::CompletionColumnsLoaded {
                db_name: db_owned,
                loaded,
                text: text_owned,
                cursor,
                explicit,
            }
        });
    }

    /// Spawns target table column lookup for the Import modal.
    pub(crate) fn spawn_import_columns(&mut self, db_name: &str, table: ListTableResult) {
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let result = db
                .list_table_columns(&db_owned, &table.name, table.schema.as_deref())
                .await;
            GuiAsyncEvent::ImportColumnsLoaded { table, result }
        });
    }

    /// Spawns row import execution for the Import modal.
    pub(crate) fn spawn_import_run(&mut self, db_name: &str) {
        let Some(st) = self.import_modal.as_ref() else {
            return;
        };
        let (Some(data), Some(table)) = (st.data.clone(), st.table.clone()) else {
            return;
        };
        let mappings = st.mappings();
        let confirmed = st.confirmed;
        let db_arc = self.async_ops.db.clone();
        let db_owned = db_name.to_string();
        let rt = self.rt.clone();
        self.store.status = format!("Importing into {}...", table.name);
        self.async_ops.spawn_event(&rt, async move {
            let db = db_arc.lock().await;
            let req = ImportRequest {
                table: &table.name,
                schema: table.schema.as_deref(),
                mappings: &mappings,
                data: &data,
                confirmed,
            };
            let res = db
                .import_rows(&db_owned, req)
                .await
                .map(|r| format!("Imported {} rows into {}.", r.rows_inserted, table.name));
            GuiAsyncEvent::ImportFinished(res)
        });
    }
}
