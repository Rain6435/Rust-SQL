//! SQL function signatures and CTE (`WITH ... AS`) name extraction for autocomplete.

pub(crate) const SQL_FUNCTION_SIGNATURES: &[&str] = &[
    "COUNT(*)",
    "SUM()",
    "AVG()",
    "MIN()",
    "MAX()",
    "COALESCE()",
    "NULLIF()",
    "ROW_NUMBER() OVER ()",
    "RANK() OVER ()",
    "DATE_TRUNC()",
    "LOWER()",
    "UPPER()",
    "NOW()",
];

/// Extracts Common Table Expression (CTE) names declared in `WITH [RECURSIVE] name AS (...)`.
pub fn extract_cte_names(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let re = regex::Regex::new(
        r"(?i)(?:\bWITH(?:\s+RECURSIVE)?|,)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*(?:\([^)]*\))?\s+AS\s*\(",
    )
    .ok();
    if let Some(re) = re {
        for cap in re.captures_iter(sql) {
            if let Some(m) = cap.get(1) {
                let name = m.as_str().to_string();
                if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&name)) {
                    out.push(name);
                }
            }
        }
    }
    out
}
