//! Staged inline data grid editing, transactional SQL diff generation,
//! rectangular range selection, and Foreign Key jump query helpers (Issue #44).

use crate::adapters::wrap_identifier_for_adapter;
use crate::common::types::FieldInfo;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Explicit cell edit value distinguishing SQL `NULL` from an empty string `""`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellEditValue {
    /// SQL `NULL`.
    Null,
    /// Literal text/number/boolean input.
    Value(String),
}

impl CellEditValue {
    /// Formats this edit value as a safely escaped SQL literal.
    pub fn to_sql_literal(&self) -> String {
        match self {
            Self::Null => "NULL".to_string(),
            Self::Value(s) => format!("'{}'", s.replace('\'', "''")),
        }
    }
}

/// Formats a JSON [`Value`] as a safely escaped SQL literal for `WHERE pk = ...` predicates.
pub fn json_to_sql_literal(v: &Value) -> String {
    match v {
        Value::Null => "NULL".to_string(),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

/// Local staged edits and rectangular selection for a result grid.
#[derive(Debug, Clone, Default)]
pub struct GridEditSession {
    /// Target table name.
    pub table: String,
    /// Optional schema name.
    pub schema: Option<String>,
    /// Identifying key column (`id`, `rowid`, `ctid`, or primary key column).
    pub pk_column: String,
    /// Dialect key for identifier quoting.
    pub dialect: String,
    /// Modified cells keyed by `(row_index, column_name)`.
    pub modified_cells: HashMap<(usize, String), CellEditValue>,
    /// Newly staged rows to be inserted.
    pub inserted_rows: Vec<Map<String, Value>>,
    /// Row indices staged for deletion.
    pub deleted_rows: HashSet<usize>,
    /// Rectangular multi-cell selection `(row_index, col_index)`.
    pub selected_cells: HashSet<(usize, usize)>,
}

impl GridEditSession {
    /// Creates a new [`GridEditSession`] for `table` keyed by `pk_column`.
    pub fn new(table: &str, schema: Option<&str>, pk_column: &str, dialect: &str) -> Self {
        Self {
            table: table.to_string(),
            schema: schema.map(str::to_string),
            pk_column: pk_column.to_string(),
            dialect: dialect.to_string(),
            ..Default::default()
        }
    }

    /// Returns the total count of staged changes (cell updates + inserts + deletes).
    pub fn staged_count(&self) -> usize {
        self.modified_cells.len() + self.inserted_rows.len() + self.deleted_rows.len()
    }

    /// Clears all staged modifications, inserts, and deletes.
    pub fn discard(&mut self) {
        self.modified_cells.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
    }

    /// Stages a cell edit at `(row_idx, col_name)`.
    pub fn stage_cell(&mut self, row_idx: usize, col_name: &str, value: CellEditValue) {
        self.modified_cells
            .insert((row_idx, col_name.to_string()), value);
    }

    /// Stages a duplicate of `source_row` (clearing the primary key column so a new key is generated).
    pub fn duplicate_row(&mut self, source_row: &Map<String, Value>) {
        let mut copy = source_row.clone();
        if !self.pk_column.is_empty() {
            copy.remove(&self.pk_column);
        }
        self.inserted_rows.push(copy);
    }

    /// Selects a rectangular range of cells from `(r0, c0)` to `(r1, c1)` inclusive.
    pub fn select_rect(&mut self, r0: usize, c0: usize, r1: usize, c1: usize) {
        self.selected_cells.clear();
        let (r_lo, r_hi) = (r0.min(r1), r0.max(r1));
        let (c_lo, c_hi) = (c0.min(c1), c0.max(c1));
        for r in r_lo..=r_hi {
            for c in c_lo..=c_hi {
                self.selected_cells.insert((r, c));
            }
        }
    }

    /// Copies the currently selected rectangular cell range as tab-separated values (TSV).
    pub fn copy_selection_tsv(&self, rows: &[Map<String, Value>], fields: &[FieldInfo]) -> String {
        if self.selected_cells.is_empty() {
            return String::new();
        }
        let mut by_row: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &(r, c) in &self.selected_cells {
            by_row.entry(r).or_default().push(c);
        }
        let mut lines = Vec::new();
        for (r, mut cols) in by_row {
            cols.sort_unstable();
            let Some(row) = rows.get(r) else { continue };
            let vals: Vec<String> = cols
                .into_iter()
                .filter_map(|c| fields.get(c))
                .map(|f| match row.get(&f.name) {
                    None | Some(Value::Null) => "NULL".to_string(),
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                })
                .collect();
            lines.push(vals.join("\t"));
        }
        lines.join("\n")
    }

    /// Generates a transactional SQL script (`BEGIN; ... COMMIT;`) for all staged changes.
    pub fn generate_sql_script(&self, rows: &[Map<String, Value>]) -> Result<String, String> {
        if self.staged_count() == 0 {
            return Ok(String::new());
        }
        if self.table.trim().is_empty() {
            return Err("Target table name is required to commit grid edits".to_string());
        }
        let q_ident = |s: &str| wrap_identifier_for_adapter(&self.dialect, s);
        let target = match self.schema.as_deref().filter(|s| !s.is_empty()) {
            Some(s) => format!("{}.{}", q_ident(s), q_ident(&self.table)),
            None => q_ident(&self.table),
        };
        let mut stmts = vec!["BEGIN;".to_string()];

        // 1. UPDATE statements grouped by row index
        let mut updates_by_row: BTreeMap<usize, Vec<(&String, &CellEditValue)>> = BTreeMap::new();
        for ((row_idx, col), val) in &self.modified_cells {
            if !self.deleted_rows.contains(row_idx) {
                updates_by_row.entry(*row_idx).or_default().push((col, val));
            }
        }
        for (row_idx, mut cols) in updates_by_row {
            cols.sort_by(|a, b| a.0.cmp(b.0));
            let row = rows
                .get(row_idx)
                .ok_or_else(|| format!("Row {row_idx} no longer exists"))?;
            let pk_val = row.get(&self.pk_column).ok_or_else(|| {
                format!(
                    "Cannot UPDATE row {row_idx}: primary key column '{}' is missing",
                    self.pk_column
                )
            })?;
            let sets: Vec<String> = cols
                .into_iter()
                .map(|(c, v)| format!("{} = {}", q_ident(c), v.to_sql_literal()))
                .collect();
            stmts.push(format!(
                "UPDATE {target} SET {} WHERE {} = {};",
                sets.join(", "),
                q_ident(&self.pk_column),
                json_to_sql_literal(pk_val)
            ));
        }

        // 2. INSERT statements for staged new rows
        for ins in &self.inserted_rows {
            if ins.is_empty() {
                continue;
            }
            let cols: Vec<String> = ins.keys().map(|k| q_ident(k)).collect();
            let vals: Vec<String> = ins.values().map(json_to_sql_literal).collect();
            stmts.push(format!(
                "INSERT INTO {target} ({}) VALUES ({});",
                cols.join(", "),
                vals.join(", ")
            ));
        }

        // 3. DELETE statements for staged deleted rows
        let mut del_indices: Vec<usize> = self.deleted_rows.iter().copied().collect();
        del_indices.sort_unstable();
        for row_idx in del_indices {
            let row = rows
                .get(row_idx)
                .ok_or_else(|| format!("Row {row_idx} no longer exists"))?;
            let pk_val = row.get(&self.pk_column).ok_or_else(|| {
                format!(
                    "Cannot DELETE row {row_idx}: primary key column '{}' is missing",
                    self.pk_column
                )
            })?;
            stmts.push(format!(
                "DELETE FROM {target} WHERE {} = {};",
                q_ident(&self.pk_column),
                json_to_sql_literal(pk_val)
            ));
        }

        stmts.push("COMMIT;".to_string());
        Ok(stmts.join("\n"))
    }
}

/// Builds a `SELECT` query to jump to a Foreign Key referenced row.
pub fn fk_jump_query(ref_table: &str, ref_col: &str, val: &Value, dialect: &str) -> String {
    let q_tbl = wrap_identifier_for_adapter(dialect, ref_table);
    let q_col = wrap_identifier_for_adapter(dialect, ref_col);
    format!(
        "SELECT * FROM {q_tbl} WHERE {q_col} = {} LIMIT 100;",
        json_to_sql_literal(val)
    )
}
