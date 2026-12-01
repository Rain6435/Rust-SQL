//! Mermaid `erDiagram` parser for the interactive ERD canvas (Issue #52).

use super::erd_canvas::{ErdRelation, ErdTableNode};

/// Parses a Mermaid `erDiagram` string into structured [`ErdTableNode`]s and [`ErdRelation`]s.
pub fn parse_mermaid_erd(mermaid: &str) -> (Vec<ErdTableNode>, Vec<ErdRelation>) {
    let mut tables: Vec<ErdTableNode> = Vec::new();
    let mut relations: Vec<ErdRelation> = Vec::new();
    let mut current: Option<ErdTableNode> = None;

    for raw in mermaid.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("erDiagram") {
            continue;
        }
        if let Some(ref mut node) = current {
            if line == "}" {
                tables.push(current.take().unwrap());
            } else {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    let ty = parts[0].to_string();
                    let col = parts[1].to_string();
                    let badge = parts.get(2).map(|s| (*s).to_string());
                    node.columns.push((ty, col, badge));
                }
            }
            continue;
        }
        if line.ends_with('{') {
            let name = line.trim_end_matches('{').trim().to_string();
            if !name.is_empty() {
                current = Some(ErdTableNode {
                    name,
                    columns: Vec::new(),
                });
            }
        } else if line.contains("--") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let from_table = parts[0].to_string();
                let to_table = parts[2].to_string();
                let label = line
                    .split_once(':')
                    .map(|(_, l)| l.trim().trim_matches('"').to_string())
                    .unwrap_or_default();
                relations.push(ErdRelation {
                    from_table,
                    to_table,
                    label,
                });
            }
        }
    }
    if let Some(node) = current {
        tables.push(node);
    }
    (tables, relations)
}
