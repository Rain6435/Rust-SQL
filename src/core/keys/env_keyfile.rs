//! Explicit opt-in headless Linux master-key provider (`EnvKeyProvider` and `KeyfileProvider`)
//! for servers/containers without a running D-Bus Secret Service (Issue #48).
//!
//! Neither provider is ever used silently: the operator must explicitly set either:
//! - `RUST_SQL_MASTER_KEY` (64-character hex string or base64 encoding 32 bytes), or
//! - `RUST_SQL_KEYFILE` (path to a `0600` file holding 32 raw bytes or 64 hex chars; created
//!   atomically with `0600` permissions on first use if it does not yet exist).

use super::{KeyError, KeyProvider, MasterKey, MASTER_KEY_LEN};
use base64::Engine;
use std::path::{Path, PathBuf};

/// Environment variable supplying a 256-bit master key (hex or base64).
pub const ENV_MASTER_KEY: &str = "RUST_SQL_MASTER_KEY";
/// Environment variable supplying the path to a `0600` master-key file.
pub const ENV_KEYFILE: &str = "RUST_SQL_KEYFILE";

/// Decodes a 32-byte master key from raw bytes, 64-char hex, or base64.
pub fn decode_master_key_bytes(raw: &[u8]) -> Result<MasterKey, KeyError> {
    if raw.len() == MASTER_KEY_LEN {
        let mut out = [0u8; MASTER_KEY_LEN];
        out.copy_from_slice(raw);
        return Ok(MasterKey::from_bytes(out));
    }
    let text = std::str::from_utf8(raw).map(str::trim).map_err(|_| {
        KeyError::Unavailable("key material is neither 32 raw bytes nor valid UTF-8".into())
    })?;
    if text.len() == MASTER_KEY_LEN * 2 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = [0u8; MASTER_KEY_LEN];
        for (i, chunk) in text.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
            let lo = (chunk[1] as char).to_digit(16).unwrap_or(0) as u8;
            out[i] = (hi << 4) | lo;
        }
        return Ok(MasterKey::from_bytes(out));
    }
    if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(text) {
        if decoded.len() == MASTER_KEY_LEN {
            let mut out = [0u8; MASTER_KEY_LEN];
            out.copy_from_slice(&decoded);
            return Ok(MasterKey::from_bytes(out));
        }
    }
    Err(KeyError::Unavailable(format!(
        "master key must be {MASTER_KEY_LEN} raw bytes, 64 hex characters, or 32-byte base64"
    )))
}

/// Provider that reads a 256-bit master key from an environment variable value.
pub struct EnvKeyProvider {
    raw_value: String,
}

impl EnvKeyProvider {
    /// Creates an [`EnvKeyProvider`] from the raw environment variable value.
    pub fn new(raw_value: String) -> Self {
        Self { raw_value }
    }
}

impl KeyProvider for EnvKeyProvider {
    fn master_key(&self) -> Result<MasterKey, KeyError> {
        decode_master_key_bytes(self.raw_value.as_bytes())
    }
}

/// Provider that loads (or atomically creates with `0600` permissions) a 256-bit keyfile on disk.
pub struct KeyfileProvider {
    path: PathBuf,
}

impl KeyfileProvider {
    /// Creates a [`KeyfileProvider`] backed by `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Reads the keyfile if it exists, or atomically generates a new `0600` keyfile.
    pub fn load_or_create_at(path: &Path) -> Result<MasterKey, KeyError> {
        if path.exists() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(path)
                    .map_err(|e| KeyError::Unavailable(format!("cannot stat keyfile: {e}")))?
                    .permissions()
                    .mode()
                    & 0o777;
                if mode & 0o077 != 0 {
                    return Err(KeyError::Unavailable(format!(
                        "keyfile {} has overly permissive mode {mode:04o}; expected 0600",
                        path.display()
                    )));
                }
            }
            let bytes = std::fs::read(path)
                .map_err(|e| KeyError::Unavailable(format!("cannot read keyfile: {e}")))?;
            return decode_master_key_bytes(&bytes);
        }

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| KeyError::Unavailable(format!("cannot create keyfile dir: {e}")))?;
        }
        let fresh = MasterKey::generate();
        let hex: String = fresh
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                .map_err(|e| KeyError::Unavailable(format!("cannot create keyfile: {e}")))?;
            file.write_all(hex.as_bytes())
                .map_err(|e| KeyError::Unavailable(format!("cannot write keyfile: {e}")))?;
        }
        #[cfg(not(unix))]
        {
            std::fs::write(path, hex.as_bytes())
                .map_err(|e| KeyError::Unavailable(format!("cannot write keyfile: {e}")))?;
        }
        Ok(fresh)
    }
}

impl KeyProvider for KeyfileProvider {
    fn master_key(&self) -> Result<MasterKey, KeyError> {
        Self::load_or_create_at(&self.path)
    }
}
