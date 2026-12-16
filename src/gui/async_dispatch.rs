//! Non-blocking Tokio task dispatchers for connections, disconnection, connection testing,
//! and application updates in [`RustSqlGuiApp`].

use crate::adapters::{DatabaseFacade, CLIENTS};
use crate::common::types::{ConnectionMode, Password, Server, EMULATED_BANNER};
use crate::core::servers::{self, discover_local_databases};
use crate::core::updater::{check_for_updates, perform_self_update, ReleaseInfo};
use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::RustSqlGuiApp;

impl RustSqlGuiApp {
    /// Spawns a non-blocking server connection (or reconnect) onto the Tokio runtime.
    pub(crate) fn spawn_connect(
        &mut self,
        server_id: &str,
        database_name: Option<&str>,
        reconnecting: bool,
        ssh_passphrase: Option<String>,
    ) {
        let all_servers = match servers::get_all_sync() {
            Ok(s) => s,
            Err(e) => {
                self.store.connections.error = Some(e);
                return;
            }
        };
        let Some(server) = all_servers.into_iter().find(|s| s.id == server_id) else {
            self.store.connections.error = Some("Server configuration not found".to_string());
            return;
        };
        let mut decrypted = match servers::decrypt_secrets(&server, self.store.key_provider()) {
            Ok(s) => s,
            Err(e) => {
                self.store.connections.error = Some(e);
                return;
            }
        };

        let db_client = CLIENTS.iter().find(|c| c.key == decrypted.client);
        let default_db = db_client.and_then(|c| c.default_database.clone());
        let target_db = database_name
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| decrypted.database.clone().filter(|s| !s.is_empty()))
            .or(default_db)
            .unwrap_or_else(|| "postgres".to_string());

        if reconnecting {
            self.store.set_connecting();
        }
        if database_name.is_none() {
            self.store.reset_metadata_for_server_connection();
        }
        self.store.connections.server = Some(decrypted.clone());
        self.store.connections.disabled_features = db_client
            .map(|c| c.disabled_features.clone())
            .unwrap_or_default();
        self.store.connections.connected = false;
        self.store.connections.connecting = true;
        self.store.connections.error = None;
        self.store.status = "Connecting to database...".to_string();

        if let Some(ref mut ssh) = decrypted.ssh {
            let saved = ssh.passphrase.as_ref().is_some_and(|p| !p.is_empty());
            if let Some(typed) = ssh_passphrase {
                ssh.passphrase = Some(Password::plain(typed));
            } else if ssh.private_key_with_passphrase == Some(true) && !saved {
                self.store.connections.waiting_private_key_passphrase = true;
                self.store.connections.connecting = false;
                return;
            }
        }

        let was_already_connected = !self.store.connections.databases.is_empty();
        self.store.connections.host_key_prompt = None;
        self.store.connections.host_key_retry_server_id = None;

        let db_arc = self.async_ops.db.clone();
        let keys = self.store.keys.clone();
        let read_only = self.store.read_only_mode;
        let server_id_owned = server_id.to_string();
        let explicit_db = database_name.is_some();
        let rt = self.rt.clone();

        self.async_ops.spawn_event(&rt, async move {
            let mut db = db_arc.lock().await;
            if reconnecting {
                let _ = db.disconnect_server().await;
            }
            db.keys = keys;
            db.read_only = read_only;
            let result = match db
                .connect_checked(decrypted.clone(), Some(&target_db))
                .await
            {
                Ok(()) => {
                    let _ = db
                        .connect_named(&server_id_owned, decrypted.clone(), Some(&target_db))
                        .await;
                    Ok(db.connection_mode(&target_db).ok())
                }
                Err(e) => Err(e),
            };
            GuiAsyncEvent::Connected {
                server_id: server_id_owned,
                target_db,
                reconnecting,
                explicit_db,
                was_already_connected,
                server: decrypted,
                result,
            }
        });
    }

    /// Spawns a concurrent connection to `server_id` in a new tab without closing existing sessions.
    pub(crate) fn spawn_connect_tab(&mut self, server_id: &str, database_name: Option<&str>) {
        let Ok(all_servers) = servers::get_all_sync() else {
            return;
        };
        let Some(server) = all_servers.into_iter().find(|s| s.id == server_id) else {
            return;
        };
        let Ok(decrypted) = servers::decrypt_secrets(&server, self.store.key_provider()) else {
            return;
        };
        let db_client = CLIENTS.iter().find(|c| c.key == decrypted.client);
        let default_db = db_client.and_then(|c| c.default_database.clone());
        let target_db = database_name
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| decrypted.database.clone().filter(|s| !s.is_empty()))
            .or(default_db)
            .unwrap_or_else(|| "postgres".to_string());

        let server_id_owned = server_id.to_string();
        let server_name = decrypted.name.clone();
        let client = decrypted.client.clone();
        let db_arc = self.async_ops.db.clone();
        let keys = self.store.keys.clone();
        let read_only = self.store.read_only_mode;
        let rt = self.rt.clone();
        self.store.status = format!("Opening tab on {server_name} ({target_db})...");

        self.async_ops.spawn_event(&rt, async move {
            let mut db = db_arc.lock().await;
            db.keys = keys;
            db.read_only = read_only;
            let result = db
                .connect_named(&server_id_owned, decrypted, Some(&target_db))
                .await;
            GuiAsyncEvent::TabConnected {
                server_id: server_id_owned,
                server_name,
                client,
                target_db,
                result,
            }
        });
    }

    /// Cleanly closes a per-tab named session when no remaining tabs reference `server_id`.
    pub(crate) fn spawn_disconnect_session(&mut self, server_id: String) {
        let db_arc = self.async_ops.db.clone();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let mut db = db_arc.lock().await;
            db.disconnect_named(&server_id).await;
            GuiAsyncEvent::SessionDisconnected { server_id }
        });
    }

    /// Spawns a non-blocking disconnect of the active server session.
    pub(crate) fn spawn_disconnect(&mut self, return_to_servers: bool) {
        let db_arc = self.async_ops.db.clone();
        let cancels = self.async_ops.cancel_handles.clone();
        let rt = self.rt.clone();
        self.store.status = "Disconnecting...".to_string();
        self.async_ops.spawn_event(&rt, async move {
            if let Ok(mut map) = cancels.lock() {
                map.clear();
            }
            let mut db = db_arc.lock().await;
            let _ = db.disconnect_server().await;
            GuiAsyncEvent::Disconnected { return_to_servers }
        });
    }

    /// Spawns an isolated connection test for `server` from the Server modal.
    pub(crate) fn spawn_test_connection(&mut self, mut server: Server) {
        let db_client = CLIENTS.iter().find(|c| c.key == server.client);
        if server.database.as_deref().unwrap_or("").is_empty() {
            server.database = db_client.and_then(|c| c.default_database.clone());
        }
        self.store.connections.test_connected = false;
        self.store.connections.test_connecting = true;
        self.store.connections.test_server = Some(server.clone());
        self.store.connections.test_error = None;

        let keys = self.store.keys.clone();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let mut test_facade = DatabaseFacade::new();
            test_facade.keys = keys;
            let db_name = server.database.clone();
            let result = match test_facade.connect_checked(server, db_name.as_deref()).await {
                Ok(()) => {
                    let mode = test_facade.connection_mode(db_name.as_deref().unwrap_or("undefined"));
                    let _ = test_facade.disconnect_server().await;
                    if mode != Ok(ConnectionMode::Live) {
                        Err(Err(format!(
                            "Nothing was tested: this dialect has no live driver, so the connection \
                             would be emulated. {EMULATED_BANNER}"
                        )))
                    } else {
                        Ok(())
                    }
                }
                Err(e) => Err(Ok(e)),
            };
            GuiAsyncEvent::TestConnectionFinished { result }
        });
    }

    /// Spawns a non-blocking GitHub release update check.
    pub(crate) fn spawn_check_updates(&mut self) {
        self.update_apply_message = None;
        self.store.status = "Checking for updates...".to_string();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            GuiAsyncEvent::UpdateCheckFinished(check_for_updates().await)
        });
    }

    /// Spawns a non-blocking in-app self-update download and install.
    pub(crate) fn spawn_self_update(&mut self, info: ReleaseInfo) {
        self.store.status = "Downloading update...".to_string();
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            GuiAsyncEvent::SelfUpdateFinished(perform_self_update(&info).await)
        });
    }

    /// Spawns a non-blocking localhost probe for running database servers.
    pub(crate) fn spawn_discover_databases(&mut self, auto_preload: bool) {
        if self.store.servers.is_discovering {
            return;
        }
        self.store.servers.is_discovering = true;
        if !auto_preload {
            self.discovery_banner_dismissed = false;
            self.store.status = "Scanning for running local databases...".to_string();
        }
        let rt = self.rt.clone();
        self.async_ops.spawn_event(&rt, async move {
            let discovered = discover_local_databases().await;
            GuiAsyncEvent::DiscoveryFinished {
                auto_preload,
                discovered,
            }
        });
    }
}
