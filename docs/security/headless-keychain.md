# Headless Linux Keychain Fallback

By default, Rust-SQL stores its 256-bit credential encryption master key in the
operating system keychain (macOS Keychain, Windows Credential Manager, or Linux
D-Bus Secret Service) and fails closed if the keychain is unreachable.

For headless Linux servers, SSH jumpboxes, and Docker/Kubernetes containers
without a running D-Bus Secret Service, operators can explicitly opt in to one
of two alternatives:

## Option 1: Environment Variable (`RUST_SQL_MASTER_KEY`)

Provide a 256-bit key as 64 hex characters or 32-byte base64:

```bash
export RUST_SQL_MASTER_KEY="$(openssl rand -hex 32)"
Rust-SQL --web --bind 127.0.0.1:8080
```

## Option 2: `0600` Keyfile (`RUST_SQL_KEYFILE`)

Point Rust-SQL to a dedicated keyfile path. If the file does not exist, Rust-SQL
creates it atomically with `0600` permissions; if it exists with looser
permissions (group/world readable), Rust-SQL refuses to load it:

```bash
export RUST_SQL_KEYFILE="/var/lib/rust-sql/master.key"
Rust-SQL --web --bind 127.0.0.1:8080
```

## Precedence

1. `RUST_SQL_MASTER_KEY` (if set and non-empty)
2. `RUST_SQL_KEYFILE` (if set and non-empty)
3. OS Keychain (`OsKeychainProvider`, default fail-closed behavior)
