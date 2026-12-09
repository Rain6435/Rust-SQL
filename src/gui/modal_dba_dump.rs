//! Desktop GUI native Dump & Restore modal (Issue #39).

use crate::core::dba::{build_dump_command, build_restore_command, run_cli_command, DumpFormat};
use crate::gui::icons::{icon_primary_button, IconKind};
use crate::gui::theme::subtle_button;
use crate::gui::RustSqlGuiApp;
use eframe::egui::{self, RichText};

impl RustSqlGuiApp {
    pub(crate) fn render_dump_restore_modal(&mut self, ctx: &egui::Context) {
        if !self.dba.show_dump_restore {
            return;
        }
        let theme = self.current_theme();
        let mut open = self.dba.show_dump_restore;
        let mut run_clicked = false;
        let read_only = self.store.read_only_mode;

        crate::gui::modal_window::modal_window(ctx, "Database Dump & Restore")
            .open(&mut open)
            .default_width(500.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.dba.is_dump_mode, true, "Dump / Backup");
                    ui.selectable_value(&mut self.dba.is_dump_mode, false, "Restore");
                });
                ui.separator();
                if self.dba.is_dump_mode {
                    ui.horizontal(|ui| {
                        ui.label("Output Path:");
                        ui.text_edit_singleline(&mut self.dba.dump_opts.output_path);
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.dba.dump_opts.schema_only, "Schema Only");
                        ui.checkbox(&mut self.dba.dump_opts.data_only, "Data Only");
                    });
                    egui::ComboBox::from_label("Format")
                        .selected_text(self.dba.dump_opts.format.label())
                        .show_ui(ui, |ui| {
                            for fmt in [
                                DumpFormat::Plain,
                                DumpFormat::Custom,
                                DumpFormat::Tar,
                                DumpFormat::Directory,
                            ] {
                                ui.selectable_value(
                                    &mut self.dba.dump_opts.format,
                                    fmt,
                                    fmt.label(),
                                );
                            }
                        });
                } else {
                    if read_only {
                        ui.colored_label(
                            theme.semantic_warn,
                            "Restore is disabled in Read-Only mode.",
                        );
                    }
                    ui.horizontal(|ui| {
                        ui.label("Input Path:");
                        ui.text_edit_singleline(&mut self.dba.restore_opts.input_path);
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.dba.restore_opts.schema_only, "Schema Only");
                        ui.checkbox(&mut self.dba.restore_opts.data_only, "Data Only");
                        ui.checkbox(&mut self.dba.restore_opts.clean, "Clean before restore");
                    });
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let can_run = !self.dba.dump_running && (self.dba.is_dump_mode || !read_only);
                    if ui
                        .add_enabled_ui(can_run, |ui| {
                            icon_primary_button(
                                ui,
                                &theme,
                                IconKind::Play,
                                if self.dba.is_dump_mode {
                                    "Run Dump"
                                } else {
                                    "Run Restore"
                                },
                            )
                        })
                        .inner
                        .clicked()
                    {
                        run_clicked = true;
                    }
                    if self.dba.dump_running {
                        ui.spinner();
                        ui.label("Running...");
                    }
                    if ui.add(subtle_button(&theme, "Clear Output")).clicked() {
                        self.dba.dump_output = None;
                    }
                });
                if let Some(ref out) = self.dba.dump_output {
                    ui.separator();
                    let (color, text) = match out {
                        Ok(s) => (theme.semantic_ok, s.as_str()),
                        Err(e) => (theme.semantic_err, e.as_str()),
                    };
                    egui::ScrollArea::vertical()
                        .max_height(150.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(text).monospace().small().color(color));
                        });
                }
            });

        self.dba.show_dump_restore = open;
        if run_clicked {
            let Some(srv) = self.store.connections.server.clone() else {
                self.dba.dump_output = Some(Err("No active server connection".to_string()));
                return;
            };
            let db = self.store.current_database().unwrap_or_default();
            let spec_res = if self.dba.is_dump_mode {
                build_dump_command(&srv, &db, &self.dba.dump_opts)
            } else {
                build_restore_command(&srv, &db, &self.dba.restore_opts)
            };
            match spec_res {
                Ok(spec) => {
                    self.dba.dump_running = true;
                    let tx = self.dba.dump_tx.clone();
                    let ctx_opt = self.async_ops.ctx.clone();
                    self.rt.spawn(async move {
                        let res = run_cli_command(&spec).await;
                        let _ = tx.send(res);
                        if let Some(c) = ctx_opt {
                            c.request_repaint();
                        }
                    });
                }
                Err(e) => self.dba.dump_output = Some(Err(e)),
            }
        }
    }
}
