//! TUI rendering for the connected database workspace (`TableList`, `QueryArea` with its
//! parameters, `QueryResults`).

use crate::common::types::{ConnectionMode, EMULATED_BANNER};
use crate::common::utils::value_to_string;
use crate::gui::grid_cell_kind::CellKind;
use crate::tui::{DatabaseFocus, TuiApp};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Cell, List, ListItem, Paragraph, Row, Table},
};
use serde_json::Value;

impl TuiApp {
    /// Renders the 3-pane database workspace view (tables list, SQL query box, and results grid).
    pub(crate) fn render_database(
        &self,
        f: &mut ratatui::Frame,
        area: Rect,
        footer: Rect,
        database: &str,
    ) {
        let emulated = self.store.connections.mode == Some(ConnectionMode::Emulated);
        let h_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(30), Constraint::Min(20)])
            .split(area);

        let r_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(8), Constraint::Min(5)])
            .split(h_chunks[1]);

        let tables = self.visible_tables(database);
        let table_items: Vec<ListItem> = tables
            .iter()
            .enumerate()
            .map(|(idx, t)| {
                let active = idx == self.selected_table_idx;
                let item = ListItem::new(Line::from(vec![
                    Span::styled(if active { " ▌ " } else { "   " }, self.theme.accent()),
                    Span::raw(t.name.clone()),
                ]));
                if active {
                    item.style(self.theme.selected())
                } else {
                    item
                }
            })
            .collect();

        let tbl_list = List::new(table_items).block(self.theme.panel(
            format!(
                " Tables ({database}){}{} ",
                if emulated { " [EMULATED]" } else { "" },
                if self.store.read_only_mode {
                    " [READ-ONLY]"
                } else {
                    ""
                }
            ),
            self.db_focus == DatabaseFocus::TableList,
        ));
        f.render_widget(tbl_list, h_chunks[0]);

        let query_focused = matches!(
            self.db_focus,
            DatabaseFocus::QueryArea | DatabaseFocus::Params
        );
        let query_box = Paragraph::new(self.query_box_text()).block(self.theme.panel(
            match self.store.statement_timeout_label() {
                Some(t) => format!(" Query ({t}) "),
                None => " Query ".to_string(),
            },
            query_focused,
        ));
        f.render_widget(query_box, r_chunks[0]);

        let results_title = if emulated {
            Line::from(Span::styled(
                format!(" {EMULATED_BANNER} "),
                self.theme.alert(),
            ))
        } else {
            let page = self.store.current_query().and_then(|q| q.page.as_ref());
            Line::from(
                match (
                    page,
                    self.store.current_query().and_then(|q| q.results.as_ref()),
                ) {
                    (Some(p), Some(r)) => format!(
                        " Query Results ({} rows loaded, page size {}{}) ",
                        r.first().map(|x| x.rows.len()).unwrap_or(0),
                        p.page_size,
                        if p.next.is_some() { ", [m] more" } else { "" }
                    ),
                    _ => " Query Results ".to_string(),
                },
            )
        };
        let results_block = self
            .theme
            .panel(results_title, self.db_focus == DatabaseFocus::QueryResults);

        if let Some(q) = self.store.current_query() {
            if let Some(ref err) = q.error {
                let err_p = Paragraph::new(format!("✖ {err}"))
                    .style(self.theme.err())
                    .wrap(ratatui::widgets::Wrap { trim: false })
                    .block(results_block);
                f.render_widget(err_p, r_chunks[1]);
            } else if let Some(Some(first)) = q.results.as_ref().map(|r| r.first()) {
                if !first.fields.is_empty() {
                    let th = &self.theme;
                    let kinds: Vec<CellKind> = first
                        .fields
                        .iter()
                        .map(|fld| {
                            let sample = first
                                .rows
                                .iter()
                                .find_map(|r| r.get(&fld.name))
                                .filter(|v| !v.is_null());
                            CellKind::classify(fld.data_type.as_deref(), sample)
                        })
                        .collect();
                    let align = |text: String, kind: CellKind| {
                        let line = Line::from(text);
                        if kind.right_aligned() {
                            line.right_aligned()
                        } else {
                            line
                        }
                    };
                    let header_cells = first.fields.iter().zip(&kinds).map(|(fld, k)| {
                        Cell::from(align(fld.name.clone(), *k)).style(th.grid_header())
                    });
                    let header = Row::new(header_cells).height(1);
                    let rows = first.rows.iter().enumerate().map(|(n, row_map)| {
                        let cells = first.fields.iter().zip(&kinds).map(|(fld, k)| {
                            let val = row_map.get(&fld.name).unwrap_or(&Value::Null);
                            let (text, style) = match (val, k) {
                                (Value::Null, _) => ("NULL".to_string(), th.muted()),
                                (v, CellKind::Number) => (value_to_string(v), th.number()),
                                (v, CellKind::Temporal) => (value_to_string(v), th.temporal()),
                                (v, CellKind::Bool) => (value_to_string(v), th.boolean()),
                                (v, _) => (value_to_string(v), Style::default()),
                            };
                            Cell::from(align(text, *k)).style(style)
                        });
                        let row = Row::new(cells).height(1);
                        if n % 2 == 1 {
                            row.style(th.stripe())
                        } else {
                            row
                        }
                    });
                    // Size each column to its header and first rows, within sensible bounds.
                    let widths: Vec<Constraint> = first
                        .fields
                        .iter()
                        .map(|fld| {
                            let longest = first
                                .rows
                                .iter()
                                .take(50)
                                .filter_map(|r| r.get(&fld.name))
                                .map(|v| value_to_string(v).chars().count())
                                .max()
                                .unwrap_or(0);
                            let w = longest.max(fld.name.chars().count()).clamp(4, 36);
                            Constraint::Length(w as u16)
                        })
                        .collect();
                    let table = Table::new(rows, widths)
                        .column_spacing(2)
                        .header(header)
                        .block(results_block);
                    f.render_widget(table, r_chunks[1]);
                } else {
                    let msg = Paragraph::new(format!(
                        "Command {} executed. Affected rows: {}",
                        first.command,
                        first.affected_rows.unwrap_or(0)
                    ))
                    .block(results_block);
                    f.render_widget(msg, r_chunks[1]);
                }
            } else {
                f.render_widget(
                    Paragraph::new("No query executed yet.").block(results_block),
                    r_chunks[1],
                );
            }
        } else {
            f.render_widget(Paragraph::new("").block(results_block), r_chunks[1]);
        }

        let shortcut_text = match self.db_focus {
            DatabaseFocus::TableList => {
                " [Enter] Select  [i] Import  [h] System tables  [c] Change database  [s] Servers  [Tab/C-e] Editor  [q] Quit"
            }
            DatabaseFocus::QueryArea => {
                " [C-x/F5] Execute  [C-Space] Complete  [C-u] Clear  [Tab/C-e] Switch Focus  [Esc] Tables"
            }
            DatabaseFocus::Params => {
                " [Up/Down] Parameter  [C-t] Type  [C-x/F5] Execute  [Tab] Results  [Esc] Editor"
            }
            DatabaseFocus::QueryResults => {
                " [m] More rows  [Tab/C-e] Editor  [Esc] Table List  [q] Quit"
            }
        };
        f.render_widget(Paragraph::new(self.theme.key_hints(shortcut_text)), footer);
        if self.db_focus == DatabaseFocus::QueryArea {
            self.render_completion(f, r_chunks[0]);
        }
        self.render_import(f, area);
    }
}

#[cfg(test)]
mod tests {
    use crate::common::types::{ConnectionMode, EMULATED_BANNER};
    use crate::tui::TuiApp;
    use ratatui::{backend::TestBackend, layout::Rect, Terminal};

    fn rendered_text(mode: Option<ConnectionMode>) -> String {
        let _cfg = crate::core::config::TEST_CONFIG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut app = TuiApp::new();
        app.store.connections.mode = mode;
        let mut terminal = Terminal::new(TestBackend::new(120, 20)).expect("terminal");
        terminal
            .draw(|f| {
                app.render_database(f, Rect::new(0, 0, 120, 19), Rect::new(0, 19, 120, 1), "db")
            })
            .expect("draw");
        let buffer = terminal.backend().buffer().clone();
        buffer.content().iter().map(|c| c.symbol()).collect()
    }

    #[test]
    fn emulated_session_shows_banner_over_results() {
        assert!(rendered_text(Some(ConnectionMode::Emulated)).contains(EMULATED_BANNER));
        assert!(!rendered_text(Some(ConnectionMode::Live)).contains("EMULATED"));
    }
}
