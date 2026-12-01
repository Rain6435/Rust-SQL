//! SQL query tab management, parameter binding, and query execution actions on [`AppStore`].

use crate::state::{AppStore, QueryTab};

impl AppStore {
    /// Creates and activates a new query tab for `database` (optionally named after `table`).
    pub fn add_new_query(&mut self, database: &str, table: Option<&str>) -> u64 {
        let (server_id, server_name, client) = self
            .connections
            .server
            .as_ref()
            .map(|s| {
                (
                    Some(s.id.clone()),
                    Some(s.name.clone()),
                    Some(s.client.clone()),
                )
            })
            .unwrap_or((None, None, None));
        self.add_new_query_inner(server_id, server_name, client, database, table)
    }

    /// Creates and activates a new query tab bound to a specific server and database.
    pub fn add_new_query_for_server(
        &mut self,
        server_id: &str,
        server_name: &str,
        client: &str,
        database: &str,
        table: Option<&str>,
    ) -> u64 {
        self.add_new_query_inner(
            Some(server_id.to_string()),
            Some(server_name.to_string()),
            Some(client.to_string()),
            database,
            table,
        )
    }

    fn add_new_query_inner(
        &mut self,
        server_id: Option<String>,
        server_name: Option<String>,
        client: Option<String>,
        database: &str,
        table: Option<&str>,
    ) -> u64 {
        let new_id = self.queries.last_created_id + 1;
        let name = match table.filter(|t| !t.is_empty()) {
            Some(t) => format!("{database} / {t} #{new_id}"),
            None => format!("{database} #{new_id}"),
        };
        let tab = QueryTab {
            id: new_id,
            database: database.to_string(),
            name,
            filename: None,
            is_executing: false,
            is_default_select: false,
            did_invalidate: true,
            query: String::new(),
            selected_query: String::new(),
            query_history: Vec::new(),
            results: None,
            error: None,
            copied: None,
            saved: None,
            is_canceling: false,
            result_items_per_page: self.queries.result_items_per_page,
            execution_time: None,
            page: None,
            server_id,
            server_name,
            client,
            in_transaction: false,
            tx_aborted: false,
            auto_commit: true,
        };
        self.queries.last_created_id = new_id;
        self.queries.current_query_id = Some(new_id);
        self.queries.query_ids.push(new_id);
        self.queries.queries_by_id.insert(new_id, tab);
        new_id
    }

    /// Creates a new untitled query tab for `database`.
    pub fn new_query(&mut self, database: &str) -> u64 {
        self.add_new_query(database, None)
    }

    /// Switches the active query tab to `id`.
    pub fn select_query(&mut self, id: u64) {
        if self.queries.queries_by_id.contains_key(&id) {
            self.queries.current_query_id = Some(id);
        }
    }

    /// Renames the currently active query tab to `name`.
    pub fn rename_query(&mut self, name: &str) {
        if !name.is_empty() {
            if let Some(q) = self.current_query_mut() {
                q.name = name.to_string();
            }
        }
    }

    /// Closes `query_id`, automatically creating a fresh tab if it was the last open tab.
    pub fn remove_query(&mut self, query_id: u64) {
        let Some(current_db) = self
            .queries
            .queries_by_id
            .get(&query_id)
            .map(|q| q.database.clone())
        else {
            return;
        };
        let index = self
            .queries
            .query_ids
            .iter()
            .position(|&id| id == query_id)
            .unwrap_or(0);
        self.queries.queries_by_id.remove(&query_id);
        self.queries.query_ids.retain(|&id| id != query_id);
        if self.queries.query_ids.is_empty() {
            self.add_new_query(&current_db, None);
        } else {
            let next_idx = index.saturating_sub(1);
            self.queries.current_query_id = self.queries.query_ids.get(next_idx).copied();
        }
    }

    /// Updates the SQL buffer and optional selection text of the active query tab.
    pub fn update_query_if_needed(
        &mut self,
        query: &str,
        selected_query: Option<&str>,
        table: Option<&str>,
    ) {
        let Some(current) = self.current_query_mut() else {
            return;
        };
        if current.is_executing {
            return;
        }
        current.query = query.to_string();
        current.selected_query = selected_query.unwrap_or("").to_string();
        current.copied = Some(false);
        if let Some(t) = table.filter(|t| !t.is_empty()) {
            current.name = format!("{} / {} #{}", current.database, t, current.id);
        }
    }
}
