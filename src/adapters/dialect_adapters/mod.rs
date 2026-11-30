//! Multi-dialect database adapter supporting live PostgreSQL, Redshift, MySQL, MariaDB,
//! SQL Server, and Cassandra connections, plus explicit opt-in emulation.

pub mod adapter_impl;
pub mod executor;
pub mod live_cassandra;
pub mod live_cassandra_decode;
pub mod live_ddl;
pub mod live_ddl_other;
pub mod live_mssql;
pub mod live_mssql_meta;
pub mod live_mysql;
pub mod live_mysql_decode;
pub mod live_mysql_meta;
pub mod live_pg;
pub mod live_pg_decode;
#[cfg(test)]
mod live_pg_decode_tests;
pub mod live_pg_metadata;
pub mod live_pg_params;
pub mod live_pg_query;
pub mod live_pg_tls;
pub mod live_pg_tls_verify;
pub mod live_pg_types;
pub mod metadata;
pub mod query_dispatch;
pub mod scripts;
pub mod seed;
#[cfg(test)]
mod seed_tests;
pub mod sql_templates;

pub use executor::{execute_dialect_query_internal, DialectCancellableQuery};
pub use live_pg::{connect_live_postgres, LivePostgres};
pub use live_pg_params::execute_live_query_with_params;
pub use live_pg_query::PgCancellableQuery;
pub use metadata::{
    get_keys_for_adapter, get_references_for_adapter, list_columns_for_adapter,
    list_indexes_for_adapter, list_routines_for_adapter, list_schemas_for_adapter,
    list_tables_for_adapter, list_triggers_for_adapter, list_views_for_adapter,
};
pub use scripts::{
    get_routine_create_script_for_adapter, get_table_create_script_for_adapter,
    get_view_create_script_for_adapter,
};
pub use seed::{
    default_version_for_adapter, list_databases_for_emulator, seed_default_dialect_schema,
    DialectAdapter,
};
