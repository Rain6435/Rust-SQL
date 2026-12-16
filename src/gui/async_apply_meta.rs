//! Applies completed metadata, script, ERD, completion, update, and import [`GuiAsyncEvent`]s
//! onto [`RustSqlGuiApp`].

use crate::gui::async_ops::GuiAsyncEvent;
use crate::gui::RustSqlGuiApp;
use crate::state::{ColumnItem, NamedItem, ObjectScripts, RoutineItem};

impl RustSqlGuiApp {
    pub(crate) fn apply_meta_and_tool_event(&mut self, ev: GuiAsyncEvent) {
        match ev {
            GuiAsyncEvent::DatabasesLoaded(res) => {
                self.store.databases.is_fetching = false;
                if let Ok(items) = res {
                    self.store.databases.did_invalidate = false;
                    self.store.databases.items =
                        items.into_iter().map(|name| NamedItem { name }).collect();
                }
            }
            GuiAsyncEvent::DatabaseObjectsLoaded {
                db_name,
                schemas,
                tables,
                views,
                routines,
            } => {
                self.store.tables.is_fetching = false;
                if let Ok(list) = schemas {
                    self.store.schemas.did_invalidate = false;
                    self.store.schemas.items_by_database.insert(
                        db_name.clone(),
                        list.into_iter().map(|name| NamedItem { name }).collect(),
                    );
                }
                if let Ok(list) = tables {
                    self.store.tables.did_invalidate = false;
                    self.store
                        .tables
                        .items_by_database
                        .insert(db_name.clone(), list);
                }
                if let Ok(list) = views {
                    self.store.views.did_invalidate = false;
                    self.store
                        .views
                        .views_by_database
                        .insert(db_name.clone(), list);
                }
                if let Ok(list) = routines {
                    self.store.routines.did_invalidate = false;
                    let mut funcs = Vec::new();
                    let mut procs = Vec::new();
                    for r in list {
                        let is_proc = r.routine_type.eq_ignore_ascii_case("PROCEDURE");
                        let item = RoutineItem {
                            schema: r.schema,
                            name: r.routine_name,
                            routine_definition: None,
                        };
                        if is_proc {
                            procs.push(item);
                        } else {
                            funcs.push(item);
                        }
                    }
                    self.store
                        .routines
                        .functions_by_database
                        .insert(db_name.clone(), funcs);
                    self.store
                        .routines
                        .procedures_by_database
                        .insert(db_name, procs);
                }
            }
            GuiAsyncEvent::TableDetailsLoaded {
                db_name,
                table,
                columns,
                triggers,
                indexes,
            } => {
                if let Ok(cols) = columns {
                    let mapped = cols
                        .into_iter()
                        .map(|c| ColumnItem {
                            name: c.column_name,
                            data_type: c.data_type,
                        })
                        .collect();
                    self.store
                        .columns
                        .columns_by_table
                        .entry(db_name.clone())
                        .or_default()
                        .insert(table.clone(), mapped);
                }
                if let Ok(trigs) = triggers {
                    let mapped = trigs.into_iter().map(|name| NamedItem { name }).collect();
                    self.store
                        .triggers
                        .triggers_by_table
                        .entry(db_name.clone())
                        .or_default()
                        .insert(table.clone(), mapped);
                }
                if let Ok(idxs) = indexes {
                    let mapped = idxs.into_iter().map(|name| NamedItem { name }).collect();
                    self.store
                        .indexes
                        .indexes_by_table
                        .entry(db_name)
                        .or_default()
                        .insert(table, mapped);
                }
            }
            GuiAsyncEvent::DefaultSelectPrepared {
                db_name,
                table,
                result,
            } => match result {
                Ok(sql) => {
                    let need_new = match self.store.current_query() {
                        Some(cur) => {
                            if cur.is_executing {
                                return;
                            }
                            cur.database != db_name
                                || (cur.query != sql && !cur.query.trim().is_empty())
                        }
                        None => true,
                    };
                    if need_new {
                        self.store.add_new_query(&db_name, Some(&table));
                    }
                    self.store
                        .update_query_if_needed(&sql, Some(""), Some(&table));
                    self.spawn_execute_query(&sql, true);
                }
                Err(e) => self.store.status = e,
            },
            GuiAsyncEvent::ScriptLoaded {
                db_name,
                item,
                action,
                object_type,
                result,
            } => match result {
                Ok(script) => {
                    let entry = self
                        .store
                        .sqlscripts
                        .scripts_by_object
                        .entry(db_name)
                        .or_default()
                        .entry(item)
                        .or_insert_with(|| ObjectScripts::new(object_type));
                    entry.set(action, script.clone());
                    self.store.sqlscripts.did_invalidate = false;
                    self.store.append_query(&script);
                }
                Err(e) => self.store.status = e,
            },
            GuiAsyncEvent::ErdLoaded(res) => {
                self.store.status.clear();
                match res {
                    Ok(erd) => self.erd_modal_diagram = Some(erd),
                    Err(e) => self.store.status = e,
                }
            }
            GuiAsyncEvent::CompletionColumnsLoaded {
                db_name,
                loaded,
                text,
                cursor,
                explicit,
            } => {
                for (table, cols) in loaded {
                    let mapped = cols
                        .into_iter()
                        .map(|c| ColumnItem {
                            name: c.column_name,
                            data_type: c.data_type,
                        })
                        .collect();
                    self.store
                        .columns
                        .columns_by_table
                        .entry(db_name.clone())
                        .or_default()
                        .insert(table, mapped);
                }
                let c = self.store.completions(&db_name, &text, cursor, explicit);
                self.completion = (!c.items.is_empty()).then_some(c);
            }
            GuiAsyncEvent::UpdateCheckFinished(res) => {
                self.store.status.clear();
                self.update_modal_state = Some(res);
            }
            GuiAsyncEvent::SelfUpdateFinished(res) => {
                self.store.status.clear();
                self.update_apply_message = Some(res);
            }
            GuiAsyncEvent::ImportColumnsLoaded { table, result } => {
                if let Some(st) = self.import_modal.as_mut() {
                    match result {
                        Ok(cols) => {
                            st.target_columns = cols.into_iter().map(|c| c.column_name).collect();
                        }
                        Err(e) => st.message = Some(Err(e)),
                    }
                    st.table = Some(table);
                    st.remap();
                }
            }
            GuiAsyncEvent::ImportFinished(res) => {
                self.store.status.clear();
                if let Some(st) = self.import_modal.as_mut() {
                    st.message = Some(res);
                }
            }
            GuiAsyncEvent::DiscoveryFinished {
                auto_preload,
                discovered,
            } => {
                self.store.servers.is_discovering = false;
                let unconfigured = crate::core::servers::filter_unconfigured(
                    discovered,
                    &self.store.servers.items,
                );
                if auto_preload && self.store.servers.items.is_empty() && !unconfigured.is_empty() {
                    match self.store.preload_discovered_servers(&unconfigured) {
                        Ok(added) if !added.is_empty() => {
                            let n = added.len();
                            self.store.status = format!(
                                "Preloaded {n} running local database{}",
                                if n == 1 { "" } else { "s" }
                            );
                        }
                        Ok(_) => {}
                        Err(e) => {
                            self.store.status = format!("Auto-preload failed: {e}");
                            self.store.servers.discovered = unconfigured;
                        }
                    }
                } else {
                    let count = unconfigured.len();
                    self.store.servers.discovered = unconfigured;
                    if !auto_preload {
                        self.store.status = if count == 0 {
                            "No new running local databases found".to_string()
                        } else {
                            format!(
                                "Discovered {count} running local database{}",
                                if count == 1 { "" } else { "s" }
                            )
                        };
                    }
                }
            }
            _ => {}
        }
    }
}
