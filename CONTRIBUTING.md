# Contributing to Rust-SQL

First off, thank you for considering contributing to **Rust-SQL**! It's people like you that make open-source software a great community to be part of.

---

## Code of Conduct

This project and everyone participating in it is governed by our [Code of Conduct](CODE_OF_CONDUCT.md). By participating, you are expected to uphold this code.

---

## Architecture Overview

`Rust-SQL` is organized into clean, modular layers:

- **`src/common/`**: Shared data types (`Server`, `Config`, `QueryRowResult`, `AdapterInfo`), IPC event constants (`event.rs`), and string/version utilities (`utils.rs`).
- **`src/core/`**: Core business logic:
  - `crypto.rs` & `keys/`: XChaCha20-Poly1305 (`v2:`) credential encryption with HKDF-SHA256 subkeys derived from an OS Keychain (or opt-in `RUST_SQL_MASTER_KEY` / `0600` `RUST_SQL_KEYFILE`) master key.
  - `config/` & `servers/` & `validators/`: Configuration file lifecycle, server CRUD, and validation.
  - `sql_identifier/` & `sql_formatter/`: Multi-statement SQL parser/classifier and dialect-aware query formatter.
  - `safety/`: AST-based Read-Only guardrail and destructive query analyzer (`DELETE`/`UPDATE` without top-level `WHERE`, `DROP`, `TRUNCATE`, fail-closed unparseable SQL).
  - `params/`: Named (`:param`, `@param`) and positional (`$1`) query parameter extraction and prepared-statement binding.
  - `bookmarks.rs`, `history.rs`, `workspace.rs`: SQL bookmark library, privacy-preserving execution history, and persistent workspace snapshots.
  - `result_ops/`, `table_browse.rs`, `grid_edit.rs`: Filtering, sorting, column profiler, Mermaid ERD, keyset table browse, and inline staged grid editing.
  - `export/` & `import/`: Multi-format result exporter (`CSV`, `JSON`, `JSONL`, `MARKDOWN`, `SQL INSERT`) and atomic CSV/JSON importer.
  - `tunnel/`: `russh` SSH `direct-tcpip` bastion tunneling with encrypted TOFU host-key pins.
- **`src/adapters/`**: Database adapters (`sqlite/`, `dialect_adapters/`, `facade/`) providing live async drivers for PostgreSQL, Redshift, SQLite, MySQL, MariaDB, Microsoft SQL Server, and Apache Cassandra (plus opt-in `--emulate`).
- **`src/state/`**: State machine (`AppStore`) managing all 14 application slices.
- **`src/gui/`**: Native Desktop GUI (`eframe` / `egui`).
- **`src/tui/`**: Terminal UI (`ratatui` + `crossterm`).
- **`src/web/`**: Multi-user Web UI and IPC server (`axum` + `rustls`).

---

## Prerequisites

- **Rust**: Stable toolchain (`1.89+`, recommended via [rustup](https://rustup.rs/)).
- **Node.js**: `22+` (only needed when working on the Astro Starlight documentation site in `docs/`).
- **System Libraries (Linux)**:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    pkg-config libssl-dev \
    libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxkbcommon-dev libxkbcommon-x11-dev libgtk-3-dev \
    libgl1-mesa-dev libegl1-mesa-dev libfontconfig1-dev libfreetype-dev
  ```

---

## Development Workflow

1. **Fork and Clone the Repository**:
   ```bash
   git clone https://github.com/<your-username>/Rust-SQL.git
   cd Rust-SQL
   ```

2. **Run the Test Suite**:
   ```bash
   cargo test
   ```

3. **Run in Different Modes**:
   ```bash
   # Native Desktop GUI
   cargo run -- --gui

   # Terminal UI
   cargo run -- --tui

   # Web UI & IPC Server (loopback dev HTTP)
   cargo run -- users create --admin --username admin
   cargo run -- --web --insecure-http --port 8080

   # Headless CLI Batch Execution
   cargo run -- -e "SELECT sqlite_version();" --format markdown
   ```

4. **Preview Documentation Locally (`docs/`)**:
   ```bash
   cd docs && npm ci && npm run dev
   ```

5. **Formatting, Linting & Git Hooks**:
   Install the repository's commit and pre-push hooks so formatting, modularization (`<= 275` lines/file), Conventional Commits, Clippy, tests, and Rustdoc checks run automatically:
   ```bash
   make install-hooks
   # or: git config core.hooksPath .githooks
   ```
   You can also run the checks manually before opening a Pull Request:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

---

## Submitting a Pull Request

1. Create a descriptive feature branch (`git checkout -b feat/my-feature` or `fix/issue-description`).
2. Write unit or integration tests in `src/` or `tests/` covering your changes.
3. Update `CHANGELOG.md` under the `[Unreleased]` section and `docs/src/content/docs/` if the change is user-facing.
4. Open a Pull Request and complete the PR checklist.
