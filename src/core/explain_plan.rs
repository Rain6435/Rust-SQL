//! Visual `EXPLAIN` plan parser for PostgreSQL (`EXPLAIN (FORMAT JSON)`) and SQLite
//! (`EXPLAIN QUERY PLAN`) into a structured cost/row tree with slow-node detection (Issue #52).

use crate::common::types::QueryRowResult;
use crate::common::utils::value_to_string;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// Structured node in a visual query execution plan tree.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplainNode {
    /// Execution operator (`Seq Scan`, `Index Scan`, `Hash Join`, `SEARCH`, `SCAN`, etc.).
    pub node_type: String,
    /// Target table or index name, if applicable.
    pub relation: Option<String>,
    /// Planner startup cost.
    pub startup_cost: Option<f64>,
    /// Planner total cost.
    pub total_cost: Option<f64>,
    /// Percentage of root total cost (`0.0..=100.0`).
    pub cost_pct: f64,
    /// Planner estimated row count.
    pub plan_rows: Option<u64>,
    /// Actual rows produced (when `EXPLAIN ANALYZE` was run).
    pub actual_rows: Option<u64>,
    /// Actual execution time in ms (when `EXPLAIN ANALYZE` was run).
    pub actual_time_ms: Option<f64>,
    /// Whether this node is flagged as slow or a full table scan.
    pub is_slow: bool,
    /// Extra detail (filter predicate, join condition, SQLite detail line).
    pub detail: Option<String>,
    /// Child operator nodes.
    pub children: Vec<ExplainNode>,
}

fn parse_pg_plan_node(obj: &Value, root_cost: f64) -> ExplainNode {
    let node_type = obj
        .get("Node Type")
        .and_then(|v| v.as_str())
        .unwrap_or("Plan")
        .to_string();
    let relation = obj
        .get("Relation Name")
        .or_else(|| obj.get("Index Name"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let startup_cost = obj.get("Startup Cost").and_then(|v| v.as_f64());
    let total_cost = obj.get("Total Cost").and_then(|v| v.as_f64());
    let cost_pct = match total_cost {
        Some(c) if root_cost > 0.0 => ((c / root_cost) * 100.0).clamp(0.0, 100.0),
        _ => 0.0,
    };
    let plan_rows = obj.get("Plan Rows").and_then(|v| v.as_u64());
    let actual_rows = obj.get("Actual Rows").and_then(|v| v.as_u64());
    let actual_time_ms = obj.get("Actual Total Time").and_then(|v| v.as_f64());
    let detail = obj
        .get("Filter")
        .or_else(|| obj.get("Index Cond"))
        .or_else(|| obj.get("Hash Cond"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let is_slow = cost_pct >= 35.0
        || node_type.contains("Seq Scan")
        || actual_time_ms.is_some_and(|ms| ms >= 50.0);

    let children = obj
        .get("Plans")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|child| parse_pg_plan_node(child, root_cost))
                .collect()
        })
        .unwrap_or_default();

    ExplainNode {
        node_type,
        relation,
        startup_cost,
        total_cost,
        cost_pct,
        plan_rows,
        actual_rows,
        actual_time_ms,
        is_slow,
        detail,
        children,
    }
}

/// Parses PostgreSQL `EXPLAIN (FORMAT JSON)` output into an [`ExplainNode`] tree.
pub fn parse_pg_explain_json(json_str: &str) -> Result<ExplainNode, String> {
    let val: Value =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid EXPLAIN JSON: {e}"))?;
    let plan = val
        .as_array()
        .and_then(|a| a.first())
        .and_then(|root| root.get("Plan"))
        .or_else(|| val.get("Plan"))
        .ok_or_else(|| "Missing \"Plan\" object in EXPLAIN JSON".to_string())?;
    let root_cost = plan
        .get("Total Cost")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    Ok(parse_pg_plan_node(plan, root_cost))
}

/// Parses SQLite `EXPLAIN QUERY PLAN` rows (`id`, `parent`, `detail`) into an [`ExplainNode`] tree.
pub fn parse_sqlite_explain_query_plan(rows: &[Map<String, Value>]) -> Option<ExplainNode> {
    if rows.is_empty() {
        return None;
    }
    let has_detail = rows
        .first()
        .is_some_and(|r| r.contains_key("detail") || r.contains_key("QUERY PLAN"));
    if !has_detail {
        return None;
    }

    let mut nodes: HashMap<i64, (i64, ExplainNode)> = HashMap::new();
    let mut order: Vec<i64> = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let id = row
            .get("id")
            .and_then(|v| v.as_i64())
            .unwrap_or(idx as i64 + 1);
        let parent = row.get("parent").and_then(|v| v.as_i64()).unwrap_or(0);
        let detail_str = row
            .get("detail")
            .or_else(|| row.get("QUERY PLAN"))
            .map(value_to_string)
            .unwrap_or_default();
        let upper = detail_str.to_uppercase();
        let node_type = if upper.starts_with("SCAN ") {
            "SCAN (Full Table)".to_string()
        } else if upper.contains("USING COVERING INDEX") {
            "COVERING INDEX SEARCH".to_string()
        } else if upper.contains("USING INDEX") || upper.contains("USING INTEGER PRIMARY KEY") {
            "INDEX SEARCH".to_string()
        } else if upper.contains("TEMP B-TREE") {
            "TEMP B-TREE SORT".to_string()
        } else {
            "QUERY PLAN STEP".to_string()
        };
        let is_slow = upper.starts_with("SCAN ") || upper.contains("TEMP B-TREE");
        nodes.insert(
            id,
            (
                parent,
                ExplainNode {
                    node_type,
                    relation: None,
                    startup_cost: None,
                    total_cost: None,
                    cost_pct: if is_slow { 75.0 } else { 20.0 },
                    plan_rows: None,
                    actual_rows: None,
                    actual_time_ms: None,
                    is_slow,
                    detail: Some(detail_str),
                    children: Vec::new(),
                },
            ),
        );
        order.push(id);
    }

    let mut children_map: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut roots = Vec::new();
    for &id in &order {
        let parent = nodes[&id].0;
        if parent == 0 || !nodes.contains_key(&parent) {
            roots.push(id);
        } else {
            children_map.entry(parent).or_default().push(id);
        }
    }

    fn build_tree(
        id: i64,
        nodes: &HashMap<i64, (i64, ExplainNode)>,
        children_map: &HashMap<i64, Vec<i64>>,
    ) -> ExplainNode {
        let mut node = nodes[&id].1.clone();
        if let Some(kids) = children_map.get(&id) {
            for &kid in kids {
                node.children.push(build_tree(kid, nodes, children_map));
            }
        }
        node
    }

    let root_nodes: Vec<ExplainNode> = roots
        .into_iter()
        .map(|id| build_tree(id, &nodes, &children_map))
        .collect();
    if root_nodes.len() == 1 {
        root_nodes.into_iter().next()
    } else {
        Some(ExplainNode {
            node_type: "QUERY PLAN".to_string(),
            relation: None,
            startup_cost: None,
            total_cost: None,
            cost_pct: 100.0,
            plan_rows: None,
            actual_rows: None,
            actual_time_ms: None,
            is_slow: false,
            detail: None,
            children: root_nodes,
        })
    }
}

/// Auto-detects and parses a PostgreSQL JSON `EXPLAIN` or SQLite `EXPLAIN QUERY PLAN` result.
pub fn parse_explain_result(res: &QueryRowResult) -> Option<ExplainNode> {
    if res.rows.is_empty() {
        return None;
    }
    let col = res
        .fields
        .first()
        .map(|f| f.name.as_str())
        .unwrap_or("QUERY PLAN");
    let joined: String = res
        .rows
        .iter()
        .filter_map(|r| r.get(col).map(value_to_string))
        .collect::<Vec<_>>()
        .join("\n");
    if joined.trim_start().starts_with('[') || joined.trim_start().starts_with('{') {
        if let Ok(tree) = parse_pg_explain_json(&joined) {
            return Some(tree);
        }
    }
    let lines: Vec<String> = joined.lines().map(str::to_string).collect();
    super::explain_text::parse_pg_explain_text(&lines)
        .or_else(|| parse_sqlite_explain_query_plan(&res.rows))
}
