//! Parser for PostgreSQL's default text-format `EXPLAIN` output (indented `->` tree).

use super::explain_plan::ExplainNode;

/// Pulls `key=` followed by a number out of a plan line such as `(cost=0.1..9.9 rows=3 ...)`.
fn number_after(line: &str, key: &str) -> Option<f64> {
    let rest = &line[line.find(key)? + key.len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    rest[..end].trim_end_matches('.').parse().ok()
}

fn parse_node_line(text: &str) -> ExplainNode {
    let head = text.split("  (").next().unwrap_or(text).trim();
    let (kind, relation) = match head.split_once(" on ") {
        Some((k, rel)) => (k, rel.split_whitespace().next()),
        None => (head, None),
    };
    let node_type = kind.split(" using ").next().unwrap_or(kind).to_string();
    let cost = text.find("cost=").map(|i| &text[i..]);
    let total_cost = cost.and_then(|c| number_after(c, ".."));
    let plan_rows = number_after(text, "rows=").map(|n| n as u64);
    let actual = text.find("(actual").map(|i| &text[i..]);
    ExplainNode {
        is_slow: node_type.contains("Seq Scan"),
        node_type,
        relation: relation.map(str::to_string),
        startup_cost: cost.and_then(|c| number_after(c, "cost=")),
        total_cost,
        cost_pct: 0.0,
        plan_rows,
        actual_rows: actual
            .and_then(|a| number_after(a, "rows="))
            .map(|n| n as u64),
        actual_time_ms: actual.and_then(|a| number_after(a, "..")),
        detail: None,
        children: Vec::new(),
    }
}

fn finish(node: &mut ExplainNode, root_cost: f64) {
    if let Some(c) = node.total_cost.filter(|_| root_cost > 0.0) {
        node.cost_pct = (c / root_cost * 100.0).clamp(0.0, 100.0);
    }
    node.is_slow |= node.actual_time_ms.is_some_and(|ms| ms >= 50.0);
    for child in &mut node.children {
        finish(child, root_cost);
    }
}

/// Builds a plan tree from text `EXPLAIN` lines, or `None` if they carry no cost estimates.
pub fn parse_pg_explain_text(lines: &[String]) -> Option<ExplainNode> {
    // Flat list of (indent, node); detail lines attach to the node above them.
    let mut flat: Vec<(usize, ExplainNode)> = Vec::new();
    for raw in lines {
        let indent = raw.len() - raw.trim_start().len();
        let text = raw.trim();
        if text.contains("(cost=") {
            let body = text.strip_prefix("->").unwrap_or(text).trim_start();
            flat.push((indent, parse_node_line(body)));
        } else if let Some((_, node)) = flat.last_mut() {
            if text.starts_with("Planning") || text.starts_with("Execution") {
                continue;
            }
            node.detail = Some(match node.detail.take() {
                Some(d) => format!("{d} · {text}"),
                None => text.to_string(),
            });
        }
    }
    if flat.is_empty() {
        return None;
    }
    let mut roots: Vec<ExplainNode> = Vec::new();
    let mut stack: Vec<(usize, ExplainNode)> = Vec::new();
    let close = |stack: &mut Vec<(usize, ExplainNode)>, roots: &mut Vec<ExplainNode>| {
        if let Some((_, done)) = stack.pop() {
            match stack.last_mut() {
                Some((_, parent)) => parent.children.push(done),
                None => roots.push(done),
            }
        }
    };
    for (indent, node) in flat {
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            close(&mut stack, &mut roots);
        }
        stack.push((indent, node));
    }
    while !stack.is_empty() {
        close(&mut stack, &mut roots);
    }
    let mut root = roots.into_iter().next()?;
    let root_cost = root.total_cost.unwrap_or(0.0);
    finish(&mut root, root_cost);
    Some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_string).collect()
    }

    #[test]
    fn builds_nested_tree_with_costs_and_details() {
        let plan = lines(
            "Hash Join  (cost=10.00..100.00 rows=50 width=8)\n  Hash Cond: (a.id = b.id)\n  ->  Seq Scan on a  (cost=0.00..60.00 rows=500 width=4)\n        Filter: (x > 1)\n  ->  Hash  (cost=5.00..5.00 rows=10 width=4)\n        ->  Index Scan using b_pkey on b  (cost=0.15..5.00 rows=10 width=4)",
        );
        let root = parse_pg_explain_text(&plan).unwrap();
        assert_eq!(root.node_type, "Hash Join");
        assert_eq!(root.children.len(), 2);
        let scan = &root.children[0];
        assert_eq!(
            (scan.node_type.as_str(), scan.relation.as_deref()),
            ("Seq Scan", Some("a"))
        );
        assert!(scan.is_slow);
        assert_eq!(scan.detail.as_deref(), Some("Filter: (x > 1)"));
        assert_eq!(scan.cost_pct.round() as i32, 60);
        assert_eq!(root.children[1].children[0].node_type, "Index Scan");
    }

    #[test]
    fn ignores_non_plan_text() {
        assert!(parse_pg_explain_text(&lines("not a plan")).is_none());
    }
}
