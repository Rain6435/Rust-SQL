# Database Drivers & Roadmap

## Live Drivers (Built-In)

| Engine | Adapter Key | Driver Crate | Transport / TLS | Parameters | Cancellation |
| --- | --- | --- | --- | --- | --- |
| SQLite | `sqlite` | `rusqlite` (bundled) | Local file / `:memory:` | `?1`, `?2` | `interrupt_handle` |
| PostgreSQL | `postgresql` | `tokio-postgres` + `tokio-rustls` | TCP / SSH tunnel / rustls (`disable`, `prefer`, `require`, `verify-ca`, `verify-full`, mTLS) | `$1`, `$2` | `CancelToken` (TLS-aware) |
| Amazon Redshift | `redshift` | `tokio-postgres` + `tokio-rustls` | TCP / SSH tunnel / rustls | `$1`, `$2` | `CancelToken` (TLS-aware) |
| MySQL | `mysql` | `mysql_async` (`default-rustls-ring`) | TCP / SSH tunnel / rustls | `?` | `KILL QUERY <conn_id>` |
| MariaDB | `mariadb` | `mysql_async` (`default-rustls-ring`) | TCP / SSH tunnel / rustls | `?` | `KILL QUERY <conn_id>` |
| Microsoft SQL Server | `sqlserver` | `tiberius` (`tds73`, `rustls`) | TCP / SSH tunnel / rustls | `@P1`, `@P2` | Task/token cancel |
| Apache Cassandra / ScyllaDB | `cassandra` | `scylla` (`rustls-023`) | Native CQL / rustls | `?` | N/A (CQL protocol) |

## Planned Follow-On Engines & Cloud Authentication

1. **Analytical & Embedded Engines**
   - **DuckDB** (`duckdb` crate): local analytical `.duckdb` / Parquet / Arrow querying.
   - **ClickHouse** (`clickhouse` HTTP/native client): high-throughput OLAP queries and cluster tables.
   - **Snowflake** & **Google BigQuery**: REST/Arrow SQL APIs with OAuth2 / Workload Identity Federation.
2. **Enterprise & NoSQL Engines**
   - **Oracle Database** (`oracle` / `sibyl` via ODPI-C).
   - **Redis / Valkey** (`redis` async client) & **MongoDB** (`mongodb` driver) via a document/KV tab mode.
3. **Cloud IAM & Proxy Authentication**
   - AWS RDS IAM short-lived auth tokens (SigV4), GCP Cloud SQL Auth Proxy / IAM tokens, Azure Entra ID (MSI/OAuth2) for Azure PostgreSQL and Azure SQL.
