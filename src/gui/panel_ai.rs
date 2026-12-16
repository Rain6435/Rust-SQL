//! Optional, disabled-by-default AI SQL Assistant panel (BYOK OpenAI/Anthropic or local Ollama)
//! with schema-only context controls and non-executing editor draft insertion (Issue #49).

use crate::core::ai_assistant::{
    extract_sql_draft, run_ai_task, AiAssistantConfig, AiProviderKind, AiTask, SchemaContextSummary,
};
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::{badge_pill, subtle_button};
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};
use std::sync::mpsc::{self, Receiver};

/// UI state for the optional AI SQL Assistant panel.
#[derive(Default)]
pub struct AiPanelState {
    /// Whether the AI Assistant window is open.
    pub open: bool,
    /// User configuration (disabled by default).
    pub config: AiAssistantConfig,
    /// Natural language prompt input.
    pub prompt: String,
    /// Latest assistant response text.
    pub response: String,
    /// Latest error message.
    pub error: Option<String>,
    /// Whether an async AI request is currently in flight.
    pub loading: bool,
    /// Background completion channel.
    pub rx: Option<Receiver<Result<String, String>>>,
}

impl RustSqlGuiApp {
    fn collect_schema_context_only(&self) -> SchemaContextSummary {
        let db = self.store.current_database().unwrap_or_default();
        let tables = self
            .store
            .tables
            .items_by_database
            .get(&db)
            .cloned()
            .unwrap_or_default();
        let cols_by_table = self
            .store
            .columns
            .columns_by_table
            .get(&db)
            .cloned()
            .unwrap_or_default();
        let mut summary = SchemaContextSummary::default();
        for t in tables.iter().take(40) {
            let cols = cols_by_table
                .get(&t.name)
                .map(|v| {
                    v.iter()
                        .map(|c| (c.name.clone(), c.data_type.clone()))
                        .collect()
                })
                .unwrap_or_default();
            summary.tables.push((t.name.clone(), cols));
        }
        summary
    }

    fn spawn_ai_task(&mut self, task: AiTask) {
        let cfg = self.ai_panel.config.clone();
        let dialect = self
            .store
            .connections
            .server
            .as_ref()
            .map(|s| s.client.clone())
            .unwrap_or_else(|| "sql".to_string());
        let schema = cfg
            .include_schema_metadata
            .then(|| self.collect_schema_context_only());
        let (tx, rx) = mpsc::channel();
        self.ai_panel.rx = Some(rx);
        self.ai_panel.loading = true;
        self.ai_panel.error = None;
        self.rt.spawn(async move {
            let res = run_ai_task(&cfg, &dialect, schema.as_ref(), &task).await;
            let _ = tx.send(res);
        });
    }

    /// Renders the optional AI SQL Assistant window when open.
    pub(crate) fn render_ai_assistant_modal(&mut self, ctx: &egui::Context) {
        if let Some(ref rx) = self.ai_panel.rx {
            if let Ok(res) = rx.try_recv() {
                self.ai_panel.loading = false;
                self.ai_panel.rx = None;
                match res {
                    Ok(text) => {
                        self.ai_panel.response = text;
                        self.ai_panel.error = None;
                    }
                    Err(e) => {
                        self.ai_panel.error = Some(e);
                    }
                }
            }
        }
        if !self.ai_panel.open {
            return;
        }
        let theme = self.current_theme();
        let mut open = self.ai_panel.open;
        let mut pending_task: Option<AiTask> = None;
        let mut insert_draft = false;

        crate::gui::modal_window::modal_window(ctx, "AI SQL Assistant (Optional BYOK / Local)")
            .open(&mut open)
            .default_width(540.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.ai_panel.config.enabled, "Enable AI Assistant");
                    if self.ai_panel.config.enabled {
                        badge_pill(ui, "ENABLED", theme.semantic_ok);
                    } else {
                        badge_pill(ui, "DISABLED BY DEFAULT", theme.text_muted);
                    }
                });
                ui.checkbox(
                    &mut self.ai_panel.config.include_schema_metadata,
                    "Send schema metadata only (table/column names & types; never row data or credentials)",
                );
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("Provider:");
                    egui::ComboBox::from_id_salt("ai_provider_combo")
                        .selected_text(format!("{:?}", self.ai_panel.config.provider))
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut self.ai_panel.config.provider,
                                    AiProviderKind::Ollama,
                                    "Ollama (Local)",
                                )
                                .clicked()
                            {
                                self.ai_panel.config.endpoint = "http://127.0.0.1:11434".into();
                                self.ai_panel.config.model = "llama3.1".into();
                            }
                            if ui
                                .selectable_value(
                                    &mut self.ai_panel.config.provider,
                                    AiProviderKind::OpenAiCompatible,
                                    "OpenAI-Compatible",
                                )
                                .clicked()
                            {
                                self.ai_panel.config.endpoint = "https://api.openai.com".into();
                                self.ai_panel.config.model = "gpt-4o-mini".into();
                            }
                            if ui
                                .selectable_value(
                                    &mut self.ai_panel.config.provider,
                                    AiProviderKind::Anthropic,
                                    "Anthropic",
                                )
                                .clicked()
                            {
                                self.ai_panel.config.endpoint = "https://api.anthropic.com".into();
                                self.ai_panel.config.model = "claude-3-5-sonnet-latest".into();
                            }
                        });
                    ui.label("Model:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ai_panel.config.model)
                            .desired_width(150.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Endpoint:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ai_panel.config.endpoint)
                            .desired_width(240.0),
                    );
                    ui.label("API Key:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ai_panel.config.api_key)
                            .password(true)
                            .hint_text("(optional for local)")
                            .desired_width(130.0),
                    );
                });
                ui.separator();

                ui.label(RichText::new("Prompt (Natural Language → SQL):").small());
                ui.add(
                    egui::TextEdit::multiline(&mut self.ai_panel.prompt)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("e.g. Top 10 customers by total order value in the last 30 days"),
                );

                let enabled = self.ai_panel.config.enabled && !self.ai_panel.loading;
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        if icon_primary_button(ui, &theme, IconKind::Play, "Generate SQL").clicked()
                            && !self.ai_panel.prompt.trim().is_empty()
                        {
                            pending_task = Some(AiTask::GenerateSql {
                                prompt: self.ai_panel.prompt.clone(),
                            });
                        }
                        if ui.add(subtle_button(&theme, "Explain Error")).clicked() {
                            let sql = self
                                .store
                                .current_query()
                                .map(|q| q.query.clone())
                                .unwrap_or_default();
                            let error = self
                                .store
                                .current_query()
                                .and_then(|q| q.error.clone())
                                .unwrap_or_else(|| "No error in current tab".to_string());
                            pending_task = Some(AiTask::ExplainError { sql, error });
                        }
                        if ui
                            .add(subtle_button(&theme, "Explain / Optimize Query"))
                            .clicked()
                        {
                            let sql = self
                                .store
                                .current_query()
                                .map(|q| q.query.clone())
                                .unwrap_or_default();
                            pending_task = Some(AiTask::ExplainOptimize { sql });
                        }
                    });
                    if self.ai_panel.loading {
                        ui.spinner();
                    }
                });

                if let Some(ref err) = self.ai_panel.error {
                    ui.colored_label(theme.semantic_err, err);
                }

                if !self.ai_panel.response.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Assistant Draft (never auto-executed):").small());
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.ai_panel.response)
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                    });
                    if ui
                        .add(subtle_button(&theme, "Insert Draft into Editor"))
                        .clicked()
                    {
                        insert_draft = true;
                    }
                }
            });

        self.ai_panel.open = open;
        if let Some(task) = pending_task {
            self.spawn_ai_task(task);
        }
        if insert_draft {
            let draft = extract_sql_draft(&self.ai_panel.response);
            if let Some(q) = self.store.current_query_mut() {
                q.query = draft;
            }
            self.store.status = "Inserted AI SQL draft into editor (not executed)".to_string();
        }
    }
}
