//! TUI rendering for the top bar, server list, server add/edit form, server removal prompt,
//! and database selection list.

use crate::tui::{TuiApp, TuiRoute};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, List, ListItem, Paragraph},
};

impl TuiApp {
    /// Renders the complete TUI frame for the active [`TuiRoute`].
    pub fn render(&self, f: &mut ratatui::Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(5),
                Constraint::Length(2),
            ])
            .split(f.area());

        let th = &self.theme;
        let crumb = match &self.route {
            TuiRoute::ServerList => "Servers",
            TuiRoute::ServerSave(_) => "Servers › Save",
            TuiRoute::ServerRemove(_) => "Servers › Remove",
            TuiRoute::Database { .. } => "Workspace",
            TuiRoute::DatabaseList { .. } => "Databases",
        };
        let mut bar = vec![
            Span::styled(" Rust-SQL ", th.accent().add_modifier(Modifier::REVERSED)),
            Span::raw(format!("  {crumb}")),
        ];
        if !self.store.status.is_empty() {
            bar.push(Span::styled(
                format!("  ·  Status: {}", self.store.status),
                th.muted(),
            ));
        }
        let top_bar = Paragraph::new(Line::from(bar)).style(th.bar());
        f.render_widget(top_bar, chunks[0]);

        match &self.route {
            TuiRoute::ServerList => self.render_server_list(f, chunks[1], chunks[2]),
            TuiRoute::ServerSave(_) => self.render_server_save(f, chunks[1], chunks[2]),
            TuiRoute::ServerRemove(id) => self.render_server_remove(f, chunks[1], chunks[2], id),
            TuiRoute::Database { database, .. } => {
                self.render_database(f, chunks[1], chunks[2], database)
            }
            TuiRoute::DatabaseList { .. } => self.render_database_list(f, chunks[1], chunks[2]),
        }
        self.render_host_key_prompt(f, chunks[1], chunks[2]);
    }

    pub(crate) fn render_server_list(&self, f: &mut ratatui::Frame, area: Rect, footer: Rect) {
        let items: Vec<ListItem> = self
            .store
            .servers
            .items
            .iter()
            .enumerate()
            .map(|(i, srv)| {
                let active = i == self.selected_server_idx;
                let host = srv
                    .host
                    .as_deref()
                    .or(srv.database.as_deref())
                    .unwrap_or("localhost");
                let th = &self.theme;
                let item = ListItem::new(Line::from(vec![
                    Span::styled(if active { " ▌ " } else { "   " }, th.accent()),
                    Span::styled(
                        srv.name.clone(),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!("  {}", srv.client), th.info()),
                    Span::styled(format!("  {host}"), th.muted()),
                ]));
                if active {
                    item.style(th.selected())
                } else {
                    item
                }
            })
            .collect();

        let list = List::new(items).block(self.theme.panel(" Servers (/server/list) ", true));
        f.render_widget(list, area);

        let shortcuts = Paragraph::new(self.theme.key_hints(
            " [Enter] Connect  [a] Add Server  [e] Edit Server  [d] Remove Server  [q] Quit",
        ));
        f.render_widget(shortcuts, footer);
    }

    pub(crate) fn render_server_save(&self, f: &mut ratatui::Frame, area: Rect, footer: Rect) {
        let fields = [
            ("Name", self.form_draft.name.as_str()),
            (
                "Client (postgresql/mysql/sqlite/sqlserver/cassandra)",
                self.form_draft.client.as_str(),
            ),
            ("Host", self.form_draft.host.as_str()),
            ("Port", self.form_draft.port.as_str()),
            ("User", self.form_draft.user.as_str()),
            ("Password", self.form_draft.password.as_str()),
            ("Database", self.form_draft.database.as_str()),
        ];

        let lines: Vec<Line> = fields
            .iter()
            .enumerate()
            .map(|(idx, (label, val))| {
                let active = idx == self.form_field_idx;
                let th = &self.theme;
                let marker = if active { " ▌ " } else { "   " };
                let shown = if *label == "Password" {
                    "•".repeat(val.chars().count())
                } else {
                    (*val).to_string()
                };
                let cursor = if active { "█" } else { "" };
                let line = Line::from(vec![
                    Span::styled(marker, th.accent()),
                    Span::styled(format!("{label}: "), th.muted()),
                    Span::styled(
                        format!("{shown}{cursor}"),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                ]);
                if active {
                    line.style(th.selected())
                } else {
                    line
                }
            })
            .collect();

        let block =
            Paragraph::new(lines).block(self.theme.panel(" Save Server (/server/add) ", true));
        f.render_widget(block, area);

        let shortcuts = Paragraph::new(
            self.theme
                .key_hints(" [Tab/↑/↓] Next/Prev Field  [Enter] Save  [Esc] Cancel"),
        );
        f.render_widget(shortcuts, footer);
    }

    pub(crate) fn render_server_remove(
        &self,
        f: &mut ratatui::Frame,
        area: Rect,
        footer: Rect,
        id: &str,
    ) {
        let name = self
            .store
            .servers
            .items
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.as_str())
            .unwrap_or(id);
        let msg = Paragraph::new(format!(
            "\n  Are you sure you want to remove server '{name}'?\n\n  Press [y] to confirm or [n] / [Esc] to cancel."
        ))
        .block(self.theme.panel(" Remove Server ", true));
        f.render_widget(Clear, area);
        f.render_widget(msg, area);

        let shortcuts = Paragraph::new(self.theme.key_hints(" [y] Confirm Remove  [n/Esc] Cancel"))
            .style(self.theme.err());
        f.render_widget(shortcuts, footer);
    }

    pub(crate) fn render_database_list(&self, f: &mut ratatui::Frame, area: Rect, footer: Rect) {
        let items: Vec<ListItem> = self
            .store
            .databases
            .items
            .iter()
            .enumerate()
            .map(|(i, db)| {
                let active = i == self.selected_db_idx;
                let item = ListItem::new(Line::from(vec![
                    Span::styled(if active { " ▌ " } else { "   " }, self.theme.accent()),
                    Span::raw(db.name.clone()),
                ]));
                if active {
                    item.style(self.theme.selected())
                } else {
                    item
                }
            })
            .collect();

        let list = List::new(items).block(self.theme.panel(" Select Database ", true));
        f.render_widget(list, area);

        let shortcuts = Paragraph::new(
            self.theme
                .key_hints(" [Enter] Select Database  [Esc] Cancel"),
        );
        f.render_widget(shortcuts, footer);
    }
}
