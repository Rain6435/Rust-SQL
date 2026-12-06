<p align="center">
  <img src="assets/logo.png" alt="Rust-SQL Logo" width="160" />
</p>

# Rust-SQL

[![CI](https://github.com/Rain6435/Rust-SQL/actions/workflows/ci.yml/badge.svg)](https://github.com/Rain6435/Rust-SQL/actions/workflows/ci.yml)
[![Release](https://github.com/Rain6435/Rust-SQL/actions/workflows/release.yml/badge.svg)](https://github.com/Rain6435/Rust-SQL/actions/workflows/release.yml)
[![Security Audit](https://github.com/Rain6435/Rust-SQL/actions/workflows/security-audit.yml/badge.svg)](https://github.com/Rain6435/Rust-SQL/actions/workflows/security-audit.yml)
[![Docs](https://github.com/Rain6435/Rust-SQL/actions/workflows/docs.yml/badge.svg)](https://rain6435.github.io/Rust-SQL/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

A fast, lightweight, security-first cross-database SQL client written in Rust — featuring a **Native Desktop GUI** (`eframe`/`egui`), **Terminal UI** (`ratatui`), **Multi-User Web UI** (`axum` + `rustls`), and **Headless CLI** batch runner.

---

## Documentation

Full guides, visual architecture diagrams, security model, configuration reference, and keyboard shortcuts live on the **[Rust-SQL Documentation Site](https://rain6435.github.io/Rust-SQL/)**:

- **[Quick Start](https://rain6435.github.io/Rust-SQL/getting-started/quick-start/)** & **[Installation](https://rain6435.github.io/Rust-SQL/getting-started/installation/)** (Binaries, `--update`, Source, Docker)
- **[Supported Databases & Drivers](https://rain6435.github.io/Rust-SQL/getting-started/databases/)**
- **[Interfaces](https://rain6435.github.io/Rust-SQL/interfaces/desktop-gui/)**: [Desktop GUI](https://rain6435.github.io/Rust-SQL/interfaces/desktop-gui/) · [Terminal UI](https://rain6435.github.io/Rust-SQL/interfaces/terminal-ui/) · [Multi-User Web UI](https://rain6435.github.io/Rust-SQL/interfaces/web-ui/) · [Headless CLI](https://rain6435.github.io/Rust-SQL/interfaces/cli-batch/)
- **[Security](https://rain6435.github.io/Rust-SQL/security/threat-model/)**: [AST Safety & Read-Only](https://rain6435.github.io/Rust-SQL/security/safety-and-readonly/) · [Encryption & Keychain](https://rain6435.github.io/Rust-SQL/security/encryption-and-keychain/) · [TLS & SSH Tunnels](https://rain6435.github.io/Rust-SQL/security/tls-and-ssh-tunnels/) · [Threat Model](https://rain6435.github.io/Rust-SQL/security/threat-model/)
- **[Reference](https://rain6435.github.io/Rust-SQL/reference/configuration/)**: [Configuration](https://rain6435.github.io/Rust-SQL/reference/configuration/) · [CLI Flags](https://rain6435.github.io/Rust-SQL/reference/cli-flags/) · [Keyboard Shortcuts](https://rain6435.github.io/Rust-SQL/reference/keyboard-shortcuts/) · [Web IPC API](https://rain6435.github.io/Rust-SQL/reference/web-ipc-api/)
- **[Architecture & Development](https://rain6435.github.io/Rust-SQL/development/architecture/)**

Run the documentation locally with Astro Starlight:

```bash
cd docs && npm ci && npm run dev
```

---

## Supported Databases (Built-In Live Drivers)

| Engine | Key | Default Port | Driver Crate | Capabilities |
| --- | --- | --- | --- | --- |
| **PostgreSQL** | `postgresql` | `5432` | `tokio-postgres` + `tokio-rustls` | TLS/mTLS, SSH tunnel, binary decoders, live DDL, JSON EXPLAIN |
| **Amazon Redshift** | `redshift` | `5432` | `tokio-postgres` + `tokio-rustls` | PostgreSQL wire protocol, TLS/mTLS, SSH tunnel, Redshift AST |
| **SQLite** | `sqlite` | File / `:memory:` | `rusqlite` (`bundled`, `3.54+`) | Zero external deps, `SQLITE_OPEN_READ_ONLY`, EXPLAIN QUERY PLAN |
| **MySQL** | `mysql` | `3306` | `mysql_async` (`rustls`) | Pooled async, TLS, SSH tunnel, `KILL QUERY`, live DDL |
| **MariaDB** | `mariadb` | `3306` | `mysql_async` (`rustls`) | Pooled async, TLS, SSH tunnel, InnoDB lock DBA diagnostics |
| **Microsoft SQL Server** | `sqlserver` | `1433` | `tiberius` (`tds73`, `rustls`) | TDS encryption, `@P1` params, SSH tunnel, `sys.dm_*` DBA views |
| **Apache Cassandra** | `cassandra` | `9042` | `scylla` (`rustls-023`) | Native CQL, keyspaces, prepared `?` statements |

*(An explicit opt-in in-memory emulator is also available via `--emulate` for offline prototyping.)*

---

## Quick Start

```bash
# Run all unit & integration tests
cargo test

# Launch Native Desktop GUI
cargo run -- --gui

# Launch Terminal UI (or with --read-only)
cargo run -- --tui

# Create the first web admin and start the Web UI (loopback dev HTTP)
cargo run -- users create --admin --username admin
cargo run -- --web --insecure-http --port 8080

# Execute a headless Read-Only query formatted as Markdown
cargo run -- --uri "postgres://localhost:5432/rust_sql" --read-only -e "SELECT * FROM users;" --format markdown

# Import CSV/JSON atomically or generate a Mermaid ER Diagram
cargo run -- --uri "postgres://localhost:5432/rust_sql" --import people.csv --table people
cargo run -- --uri "postgres://localhost:5432/rust_sql" --erd
```

---

## Community & License

- [Contributing Guide](CONTRIBUTING.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Security Policy](SECURITY.md)
- [Changelog](CHANGELOG.md)
- [MIT License](LICENSE)
