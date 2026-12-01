//! Multi-server tab creation and transaction-state helpers for [`AppStore`].

use crate::common::types::QueryRowResult;
use crate::core::params::{bind_for_display, extract_query_parameters, QueryParams};
use crate::state::AppStore;
use std::time::Instant;

impl AppStore {
    /// Appends `sql` on a new line in the active query tab.
    pub fn append_query(&mut self, sql: &str) {
        let Some(current) = self.current_query_mut() else {
            return;
        };
        if current.is_executing {
            return;
        }
        current.query = if current.query.is_empty() {
            sql.to_string()
        } else {
            format!("{}\n{}", current.query, sql)
        };
        current.selected_query.clear();
        current.copied = Some(false);
    }

    /// Typed values for the placeholders in `query_text`, taken from [`AppStore::query_params`].
    ///
    /// Inputs for parameters the query does not use are ignored. A placeholder with no input
    /// is left for the driver layer, which reports it by name.
    pub fn params_for_query(&self, query_text: &str) -> Result<QueryParams, String> {
        extract_query_parameters(query_text)
            .into_iter()
            .filter_map(|name| {
                let input = self.query_params.get(&name)?;
                Some(input.to_value(&name).map(|v| (name, v)))
            })
            .collect()
    }

    /// Executes `query_text` in the active tab, recording audit history and invalidating affected DDL slices.
    pub async fn execute_query_if_needed(
        &mut self,
        query_text: &str,
        is_default_select: bool,
    ) -> Result<Vec<QueryRowResult>, String> {
        let Some(query_id) = self.queries.current_query_id else {
            return Err("No active query tab".to_string());
        };
        let (db_name, is_executing) = {
            let q = self.queries.queries_by_id.get(&query_id).unwrap();
            (q.database.clone(), q.is_executing)
        };
        if is_executing {
            return Ok(Vec::new());
        }

        let safety = self.analyze_safety(query_text);
        let enforce = self.db.set_read_only(self.read_only_mode).await;
        if safety.is_blocked() || enforce.is_err() {
            let reason = match enforce {
                Err(e) => format!("Read-Only mode could not be enforced by the database: {e}"),
                Ok(()) => safety
                    .blocked_reason()
                    .unwrap_or_else(|| "Query blocked by Read-Only mode".to_string()),
            };
            if let Some(q) = self.queries.queries_by_id.get_mut(&query_id) {
                q.results = None;
                q.is_executing = false;
                q.error = Some(reason.clone());
            }
            return Err(reason);
        }

        let params = match self.params_for_query(query_text) {
            Ok(p) => p,
            Err(reason) => {
                if let Some(q) = self.queries.queries_by_id.get_mut(&query_id) {
                    q.results = None;
                    q.error = Some(reason.clone());
                }
                return Err(reason);
            }
        };
        let client = self
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_default();
        let policy = self.history_policy();
        let display_sql = (!params.is_empty() && policy.store_bound_values)
            .then(|| bind_for_display(query_text, &params, &client));

        let start = Instant::now();
        if let Some(q) = self.queries.queries_by_id.get_mut(&query_id) {
            q.copied = Some(false);
            q.is_executing = true;
            q.is_default_select = is_default_select;
            q.did_invalidate = false;
            q.execution_time = None;
            if !policy.excluded {
                q.query_history.push(query_text.to_string());
            }
        }
        self.status = "Executing query...".to_string();

        let (exec_res, page) = self
            .run_tab_query(&db_name, query_id, query_text, &params)
            .await;

        let elapsed_ms = start.elapsed().as_millis() as u64;
        self.status.clear();

        match exec_res {
            Ok(results) => {
                let total_rows: usize = results.iter().map(|r| r.rows.len()).sum();
                self.record_execution(
                    policy,
                    &db_name,
                    query_text,
                    display_sql,
                    elapsed_ms,
                    Ok(total_rows),
                );
                if let Some(q) = self.queries.queries_by_id.get_mut(&query_id) {
                    q.error = None;
                    q.is_executing = false;
                    q.results = Some(std::sync::Arc::new(results.clone()));
                    q.execution_time = Some(elapsed_ms);
                    q.page = page;
                }
                for r in &results {
                    match r.command.as_str() {
                        "CREATE_DATABASE" | "DROP_DATABASE" => self.databases.did_invalidate = true,
                        "CREATE_SCHEMA" | "DROP_SCHEMA" => self.schemas.did_invalidate = true,
                        "CREATE_TABLE" | "DROP_TABLE" => self.tables.did_invalidate = true,
                        _ => {}
                    }
                }
                Ok(results)
            }
            Err(err) => {
                self.record_execution(
                    policy,
                    &db_name,
                    query_text,
                    display_sql,
                    elapsed_ms,
                    Err(err.clone()),
                );
                if let Some(q) = self.queries.queries_by_id.get_mut(&query_id) {
                    q.results = None;
                    q.is_executing = false;
                    q.error = Some(err.clone());
                    q.page = None;
                }
                Err(err)
            }
        }
    }
}
