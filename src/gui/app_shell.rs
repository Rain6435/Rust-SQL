//! `RustSqlGuiApp` initialization, `eframe::App` frame loop, modal dispatcher, and native launcher.

use super::*;

impl RustSqlGuiApp {
    /// Creates a new [`RustSqlGuiApp`] and loads persistent configuration and workspace from disk.
    pub fn new(rt: Arc<Runtime>) -> Self {
        let mut store = AppStore::new();
        let _ = store.load_config();
        let persist_history = store
            .config
            .data
            .as_ref()
            .is_some_and(|c| c.persist_query_history);
        if let Ok(snap) =
            crate::core::workspace::load_workspace_from(&crate::core::workspace::workspace_path())
        {
            crate::core::workspace::apply_snapshot(
                snap,
                &mut store.bookmark_manager,
                &mut store.queries,
                persist_history,
            );
        }
        let settings_draft = SettingsFormDraft::from_store(&store);
        Self {
            rt,
            store,
            route: ActiveRoute::ServerManagement,
            server_filter: String::new(),
            server_draft: ServerFormDraft::default(),
            settings_draft,
            confirm_delete_server: false,
            sidebar_collapsed: false,
            db_search_filter: String::new(),
            db_obj_filters: HashMap::new(),
            expanded_databases: HashSet::new(),
            expanded_tables: HashSet::new(),
            renaming_tab_id: None,
            rename_tab_buffer: String::new(),
            wrap_contents: false,
            editor_font_size: 13.0,
            preview_cell_value: None,
            preview_mode: "plain".to_string(),
            show_client_info_modal: false,
            show_shortcuts_modal: false,
            ssh_passphrase_input: String::new(),
            show_host_keys_modal: false,
            file_dialog_path: String::new(),
            show_save_query_modal: false,
            show_open_query_modal: false,
            show_export_file_modal: None,
            result_filter_text: String::new(),
            result_sort_col: None,
            pending_safety_confirm: None,
            show_bookmarks_modal: false,
            bookmark_title_input: String::new(),
            bookmark_tags_input: String::new(),
            bookmark_search_input: String::new(),
            stats_modal_data: None,
            erd_modal_diagram: None,
            update_modal_state: None,
            update_apply_message: None,
            import_modal: None,
            completion: None,
            logo_texture: None,
            async_ops: async_ops::GuiAsyncBridge::new(),
            editor_cursor_char: None,
            pending_close_tx_tab: None,
            pending_disconnect_tx: false,
            dba: modal_dba::DbaUiState::default(),
            find_replace: sql_highlight::FindReplaceState::default(),
            grid_edit: grid_edit_ui::GridEditUiState::default(),
            cell_inspector: cell_inspector::CellInspectorState::default(),
            ai_panel: panel_ai::AiPanelState::default(),
            schema_tools: modal_designer::SchemaToolsUiState::default(),
            hide_system_schemas: true,
            catalog_by_db: HashMap::new(),
            erd_canvas: erd_canvas::ErdCanvasState::default(),
            startup_discovery_done: false,
            discovery_banner_dismissed: false,
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        self.render_server_modal(ctx);
        self.render_confirm_delete_modal(ctx);
        self.render_settings_modal(ctx);
        self.render_preview_modal(ctx);
        self.render_passphrase_and_info_modals(ctx);
        self.render_host_key_prompt(ctx);
        self.render_host_keys_manager(ctx);
        self.render_file_and_safety_modals(ctx);
        self.render_bookmarks_stats_erd_modals(ctx);
        self.render_import_modal(ctx);
        self.render_close_tx_tab_modal(ctx);
        self.render_dba_modals(ctx);
        self.render_grid_edit_modals(ctx);
        self.render_ai_assistant_modal(ctx);
        self.render_schema_tools_modals(ctx);
    }
    /// Returns the active [`theme::AppTheme`] resolved from the persisted mode, density and motion.
    pub fn current_theme(&self) -> theme::AppTheme {
        match self.store.config.data.as_ref() {
            Some(c) => theme::AppTheme::resolve(
                theme_tokens::ThemeMode::from_config(&c.theme_mode),
                theme_tokens::Density::from_config(&c.ui_density),
                c.reduce_motion,
            ),
            None => theme::AppTheme::from_dark(true),
        }
    }
}

type StyleKey = (
    (theme_tokens::ThemeMode, theme_tokens::Density, bool),
    Option<u32>,
);

impl eframe::App for RustSqlGuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_async_events(&ctx);
        let theme = self.current_theme();
        let zoom = self
            .store
            .config
            .data
            .as_ref()
            .map(|cfg| (cfg.zoom_factor as f32).clamp(0.4, 3.0));
        let key = (theme.style_key(), zoom.map(f32::to_bits));
        let cache_id = egui::Id::NULL.with("rust_sql_theme_zoom_applied");
        let applied: Option<StyleKey> = ctx.data(|d| d.get_temp(cache_id));
        if applied != Some(key) {
            theme.apply(&ctx);
            if let Some(z) = zoom {
                ctx.set_pixels_per_point(z);
            }
            ctx.data_mut(|d| d.insert_temp(cache_id, key));
        }

        self.handle_global_shortcuts(&ctx);

        let header_frame = egui::Frame::new()
            .fill(theme.bg_header)
            .stroke(egui::Stroke::new(1.0, theme.border_hairline))
            .inner_margin(egui::Margin::symmetric(10, 3));
        egui::Panel::top("rust_sql_header")
            .frame(header_frame)
            .exact_size(theme.metrics().control_height + 14.0)
            .show(ui, |ui| self.render_header(ui));

        let footer_frame = egui::Frame::new()
            .fill(theme.bg_surface)
            .stroke(egui::Stroke::new(1.0, theme.border_hairline))
            .inner_margin(egui::Margin::symmetric(12, 4));
        egui::Panel::bottom("rust_sql_footer")
            .frame(footer_frame)
            .exact_size(theme.metrics().row_height + 6.0)
            .show(ui, |ui| self.render_footer(ui));

        self.render_cell_inspector_panel(ui);

        let central_frame = egui::Frame::new()
            .fill(theme.bg_canvas)
            .inner_margin(egui::Margin::same(12));
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| match self.route.clone() {
                ActiveRoute::ServerManagement => self.render_server_management(ui),
                ActiveRoute::QueryBrowser(ref server_id) => {
                    self.render_query_browser(&ctx, ui, server_id)
                }
            });

        self.render_modals(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let persist_history = self
            .store
            .config
            .data
            .as_ref()
            .is_some_and(|c| c.persist_query_history);
        let snap = crate::core::workspace::build_snapshot(
            &self.store.bookmark_manager,
            &self.store.queries,
            persist_history,
        );
        let _ = crate::core::workspace::save_workspace_to(
            &crate::core::workspace::workspace_path(),
            &snap,
            persist_history,
        );
    }
}

/// Launches the native cross-platform `eframe` Desktop GUI window.
pub fn run_native_gui() -> Result<(), String> {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?,
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Rust-SQL")
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size([800.0, 550.0]);
    if let Some(icon) = logo::load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Rust-SQL",
        options,
        Box::new(move |_cc| Ok(Box::new(RustSqlGuiApp::new(rt)))),
    )
    .map_err(|e| e.to_string())
}
