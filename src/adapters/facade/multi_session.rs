//! Multi-connection session management on [`DatabaseFacade`] (Issue #36).
//!
//! Allows multiple independent servers and databases to remain connected concurrently
//! across separate query tabs without tearing down other open connections.

use crate::adapters::facade::{create_server, DatabaseConnection, DatabaseFacade, ServerSession};
use crate::adapters::CancellableQuery;
use crate::common::types::{ConnectionMode, QueryRowResult, Server};
use crate::core::errors::DbCoreError;
use crate::core::params::QueryParams;
use std::sync::Arc;

impl DatabaseFacade {
    /// Connects (or reuses) a named session keyed by `session_key` (typically `server.id`)
    /// without disturbing other open sessions.
    pub async fn connect_named(
        &mut self,
        session_key: &str,
        server: Server,
        database: Option<&str>,
    ) -> Result<(), DbCoreError> {
        if !self.sessions_by_id.contains_key(session_key) {
            let sess = create_server(server)?;
            self.sessions_by_id.insert(session_key.to_string(), sess);
        }
        let session = self.sessions_by_id.get_mut(session_key).unwrap();
        let db_conn = session.create_connection(database);
        db_conn.read_only = self.read_only;
        db_conn.keys = self.keys.clone();
        if let Err(err) = db_conn.connect().await {
            let db_key = ServerSession::db_key(database);
            if let Some(mut removed) = session.databases.remove(&db_key) {
                removed.disconnect().await;
            }
            if session.databases.is_empty() {
                if let Some(mut empty_sess) = self.sessions_by_id.remove(session_key) {
                    empty_sess.end().await;
                }
            }
            return Err(err);
        }
        Ok(())
    }

    /// Cleanly disconnects and removes the named session `session_key`.
    pub async fn disconnect_named(&mut self, session_key: &str) {
        if let Some(mut session) = self.sessions_by_id.remove(session_key) {
            session.end().await;
        }
    }

    /// Resolves a [`DatabaseConnection`] for an optional `session_key` and `database`,
    /// falling back to the primary [`Self::server_session`] when `session_key` is `None`.
    pub(crate) fn get_db_for_session(
        &self,
        session_key: Option<&str>,
        database: &str,
    ) -> Result<&DatabaseConnection, String> {
        if let Some(key) = session_key {
            if let Some(session) = self.sessions_by_id.get(key) {
                if let Some(conn) = session.db(Some(database)).or_else(|| session.db(None)) {
                    return Ok(conn);
                }
            }
        }
        self.get_db(database)
    }

    /// Returns the adapter key for `session_key` (or the primary session).
    pub fn adapter_key_for_session(&self, session_key: Option<&str>) -> Option<&str> {
        session_key
            .and_then(|k| self.sessions_by_id.get(k))
            .map(|s| s.adapter_key.as_str())
            .or_else(|| self.adapter_key())
    }

    /// Returns the connection mode (`Live` vs `Emulated`) for `session_key` and `database`.
    pub fn connection_mode_for_session(
        &self,
        session_key: Option<&str>,
        database: &str,
    ) -> Result<ConnectionMode, String> {
        self.get_db_for_session(session_key, database)?
            .connection_mode()
            .map_err(|e| e.to_string())
    }

    /// Prepares a cancellable query handle scoped to `session_key` and `database`.
    pub fn prepare_cancellable_query_for_session(
        &self,
        session_key: Option<&str>,
        database: &str,
        query_text: &str,
        params: &QueryParams,
    ) -> Result<Arc<dyn CancellableQuery>, String> {
        self.get_db_for_session(session_key, database)?
            .query_with_params(query_text, params)
            .map_err(|e| e.to_string())
    }

    /// Executes `query_text` with `params` scoped to `session_key` and `database`.
    pub async fn execute_query_for_session(
        &self,
        session_key: Option<&str>,
        database: &str,
        query_text: &str,
        params: &QueryParams,
    ) -> Result<Vec<QueryRowResult>, String> {
        self.get_db_for_session(session_key, database)?
            .execute_query_with_params(query_text, params)
            .await
            .map_err(|e| e.to_string())
    }

    /// Returns the number of active named sessions currently held by this facade.
    pub fn active_named_session_count(&self) -> usize {
        self.sessions_by_id.len()
    }
}
