//! Schema-grouped database object tree model and extended PostgreSQL catalog queries
//! (Materialized Views, Sequences, Enums/Custom Types, Extensions, Partitions, Roles)
//! (Issue #51).

use crate::common::types::{ListRoutineResult, ListTableResult, ListViewResult};
use std::collections::BTreeMap;

/// Extended catalog object categories beyond basic tables/views/routines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogObjectKind {
    /// PostgreSQL `MATERIALIZED VIEW` (`relkind = 'm'`).
    MaterializedView,
    /// Database `SEQUENCE` (`relkind = 'S'`).
    Sequence,
    /// Enum or custom composite/domain type (`pg_type`).
    EnumType,
    /// Installed database extension (`pg_extension`).
    Extension,
    /// Table partition child (`pg_inherits` / `relispartition`).
    Partition,
    /// Database role / user (`pg_roles`).
    Role,
}

/// Single extended catalog object entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogObject {
    /// Owning schema (if schema-scoped; `None` for database/cluster-wide objects like Extensions/Roles).
    pub schema: Option<String>,
    /// Object name.
    pub name: String,
    /// Catalog category.
    pub kind: CatalogObjectKind,
    /// Optional detail string (e.g. parent table for partitions, version for extensions).
    pub detail: Option<String>,
}

/// All objects belonging to a single schema node in the sidebar tree.
#[derive(Debug, Clone, Default)]
pub struct SchemaObjectGroup {
    /// Tables in this schema.
    pub tables: Vec<ListTableResult>,
    /// Views in this schema.
    pub views: Vec<ListViewResult>,
    /// Functions and procedures in this schema.
    pub routines: Vec<ListRoutineResult>,
    /// Materialized views in this schema.
    pub materialized_views: Vec<CatalogObject>,
    /// Sequences in this schema.
    pub sequences: Vec<CatalogObject>,
    /// Enums and custom types in this schema.
    pub enum_types: Vec<CatalogObject>,
    /// Table partitions in this schema.
    pub partitions: Vec<CatalogObject>,
}

/// Returns `true` if `schema` is a built-in system schema that should be hidden by default.
pub fn is_system_schema(schema: &str) -> bool {
    let lower = schema.to_lowercase();
    matches!(
        lower.as_str(),
        "pg_catalog"
            | "information_schema"
            | "pg_toast"
            | "mysql"
            | "performance_schema"
            | "sys"
            | "system"
            | "system_schema"
    ) || lower.starts_with("pg_temp_")
        || lower.starts_with("pg_toast_temp_")
}

/// Returns `true` when an optional table schema names a built-in system schema.
pub fn is_system_table_schema(schema: Option<&str>) -> bool {
    schema.is_some_and(is_system_schema)
}

/// Groups tables, views, routines, and extended catalog objects under their owning schema,
/// optionally hiding system schemas (`pg_catalog`, `information_schema`, etc.).
pub fn group_objects_by_schema(
    tables: &[ListTableResult],
    views: &[ListViewResult],
    routines: &[ListRoutineResult],
    catalog: &[CatalogObject],
    hide_system_schemas: bool,
) -> (
    BTreeMap<String, SchemaObjectGroup>,
    Vec<CatalogObject>,
    Vec<CatalogObject>,
) {
    let mut by_schema: BTreeMap<String, SchemaObjectGroup> = BTreeMap::new();
    let mut extensions = Vec::new();
    let mut roles = Vec::new();

    let norm_schema = |s: &Option<String>| -> String {
        s.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("public")
            .to_string()
    };

    for t in tables {
        let sc = norm_schema(&t.schema);
        if hide_system_schemas && is_system_schema(&sc) {
            continue;
        }
        by_schema.entry(sc).or_default().tables.push(t.clone());
    }
    for v in views {
        let sc = norm_schema(&v.schema);
        if hide_system_schemas && is_system_schema(&sc) {
            continue;
        }
        by_schema.entry(sc).or_default().views.push(v.clone());
    }
    for r in routines {
        let sc = norm_schema(&r.schema);
        if hide_system_schemas && is_system_schema(&sc) {
            continue;
        }
        by_schema.entry(sc).or_default().routines.push(r.clone());
    }
    for obj in catalog {
        match obj.kind {
            CatalogObjectKind::Extension => extensions.push(obj.clone()),
            CatalogObjectKind::Role => roles.push(obj.clone()),
            _ => {
                let sc = norm_schema(&obj.schema);
                if hide_system_schemas && is_system_schema(&sc) {
                    continue;
                }
                let group = by_schema.entry(sc).or_default();
                match obj.kind {
                    CatalogObjectKind::MaterializedView => {
                        group.materialized_views.push(obj.clone())
                    }
                    CatalogObjectKind::Sequence => group.sequences.push(obj.clone()),
                    CatalogObjectKind::EnumType => group.enum_types.push(obj.clone()),
                    CatalogObjectKind::Partition => group.partitions.push(obj.clone()),
                    CatalogObjectKind::Extension | CatalogObjectKind::Role => {}
                }
            }
        }
    }

    (by_schema, extensions, roles)
}

/// PostgreSQL query listing materialized views (`schema, name`).
pub const PG_MATERIALIZED_VIEWS_SQL: &str =
    "SELECT schemaname::text, matviewname::text FROM pg_catalog.pg_matviews ORDER BY 1, 2";

/// PostgreSQL query listing sequences (`schema, name`).
pub const PG_SEQUENCES_SQL: &str =
    "SELECT schemaname::text, sequencename::text FROM pg_catalog.pg_sequences ORDER BY 1, 2";

/// PostgreSQL query listing user-defined enums and custom types (`schema, name, kind`).
pub const PG_ENUM_TYPES_SQL: &str = "SELECT n.nspname::text, t.typname::text, t.typtype::text \
     FROM pg_catalog.pg_type t \
     JOIN pg_catalog.pg_namespace n ON n.oid = t.typnamespace \
     WHERE t.typtype IN ('e', 'd') \
       AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
     ORDER BY 1, 2";

/// PostgreSQL query listing installed extensions (`name, version`).
pub const PG_EXTENSIONS_SQL: &str =
    "SELECT extname::text, extversion::text FROM pg_catalog.pg_extension ORDER BY 1";

/// PostgreSQL query listing table partitions (`schema, partition_name, parent_name`).
pub const PG_PARTITIONS_SQL: &str = "SELECT n.nspname::text, c.relname::text, p.relname::text \
     FROM pg_catalog.pg_inherits i \
     JOIN pg_catalog.pg_class c ON c.oid = i.inhrelid \
     JOIN pg_catalog.pg_class p ON p.oid = i.inhparent \
     JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
     WHERE c.relispartition \
     ORDER BY 1, 2";

/// PostgreSQL query listing database roles (`rolname, attributes`).
pub const PG_ROLES_SQL: &str =
    "SELECT rolname::text, CASE WHEN rolsuper THEN 'SUPERUSER' WHEN rolcanlogin THEN 'LOGIN' ELSE 'GROUP' END \
     FROM pg_catalog.pg_roles ORDER BY 1";
