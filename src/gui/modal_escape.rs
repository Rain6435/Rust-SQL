//! Escape-to-close handling for the tool and form modals, so every dialog dismisses the same way.

use crate::gui::RustSqlGuiApp;

impl RustSqlGuiApp {
    /// Closes the top-most tool or form modal, returning whether one was open.
    ///
    /// Order matters: nested confirmations close before the dialog that owns them.
    pub(crate) fn close_tool_modal_on_escape(&mut self) -> bool {
        if self.confirm_delete_server {
            self.confirm_delete_server = false;
        } else if self.import_modal.is_some() {
            self.import_modal = None;
        } else if self.grid_edit.show_sql_preview {
            self.grid_edit.show_sql_preview = false;
        } else if self.schema_tools.show_schema_diff {
            self.schema_tools.show_schema_diff = false;
        } else if self.schema_tools.show_table_designer {
            self.schema_tools.show_table_designer = false;
        } else if self.dba.show_dump_restore {
            self.dba.show_dump_restore = false;
        } else if self.dba.show_activity {
            self.dba.show_activity = false;
        } else if self.ai_panel.open {
            self.ai_panel.open = false;
        } else if self.store.servers.is_editing {
            self.store.finish_editing_server();
        } else if self.store.config.is_editing {
            self.store.finish_editing_config();
        } else {
            return false;
        }
        true
    }
}
