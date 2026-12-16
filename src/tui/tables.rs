//! The table list shown in the workspace: system catalogs are hidden unless toggled with `h`.

use crate::common::types::ListTableResult;
use crate::core::catalog::is_system_table_schema;
use crate::tui::TuiApp;

impl TuiApp {
    /// Tables of `database` in display order, without system schemas unless they are shown.
    ///
    /// Selection indexes (`selected_table_idx`) always refer to this list.
    pub(crate) fn visible_tables(&self, database: &str) -> Vec<ListTableResult> {
        self.store
            .tables
            .items_by_database
            .get(database)
            .map(|all| {
                all.iter()
                    .filter(|t| {
                        self.show_system_tables || !is_system_table_schema(t.schema.as_deref())
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(schema: &str, name: &str) -> ListTableResult {
        ListTableResult {
            schema: Some(schema.into()),
            name: name.into(),
        }
    }

    #[test]
    fn system_tables_are_hidden_until_toggled() {
        let _cfg = crate::core::config::TEST_CONFIG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut app = TuiApp::new();
        app.store.tables.items_by_database.insert(
            "db".into(),
            vec![table("pg_catalog", "pg_class"), table("public", "orders")],
        );
        let names = |a: &TuiApp| -> Vec<String> {
            a.visible_tables("db").into_iter().map(|t| t.name).collect()
        };
        assert_eq!(names(&app), ["orders"]);
        app.show_system_tables = true;
        assert_eq!(names(&app), ["pg_class", "orders"]);
    }
}
