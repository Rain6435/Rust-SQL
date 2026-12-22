//! SHA-256 verification, Ed25519 signature verification, and archive extraction helpers
//! (`.tar.gz` and `.zip`) for self-updating.

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tar::Archive;
use zip::ZipArchive;

/// Parses the leading lowercase hex SHA-256 digest from a `<hex>  <filename>` line.
fn parse_sha256_digest(checksum_text: &str) -> Result<String, String> {
    let token = checksum_text
        .split_whitespace()
        .next()
        .ok_or_else(|| "Empty SHA-256 checksum file".to_string())?;
    let normalized = token.trim().to_ascii_lowercase();
    if normalized.len() != 64 || !normalized.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("Invalid SHA-256 digest format: '{token}'"));
    }
    Ok(normalized)
}

/// Computes the lowercase hex SHA-256 digest of `bytes`.
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Verifies `sums_text` (the contents of `SHA256SUMS.txt`) was signed by the holder of
/// `public_key_b64` (a standard-base64 32-byte Ed25519 public key).
pub fn verify_release_signature(
    sums_text: &str,
    sig_b64: &str,
    public_key_b64: &str,
) -> Result<(), String> {
    let key_bytes: [u8; 32] = STANDARD
        .decode(public_key_b64.trim())
        .map_err(|e| format!("Invalid release signing public key: {e}"))?
        .try_into()
        .map_err(|_| "Release signing public key must be 32 bytes".to_string())?;
    let verifying_key =
        VerifyingKey::from_bytes(&key_bytes).map_err(|e| format!("Invalid public key: {e}"))?;

    let sig_bytes: [u8; 64] = STANDARD
        .decode(sig_b64.trim())
        .map_err(|e| format!("Invalid release signature encoding: {e}"))?
        .try_into()
        .map_err(|_| "Release signature must be 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&sig_bytes);

    verifying_key
        .verify_strict(sums_text.as_bytes(), &signature)
        .map_err(|_| {
            "SHA256SUMS.txt signature verification failed: it was not signed by the expected \
             release key, or has been tampered with"
                .to_string()
        })
}

/// Finds the digest for `asset_name` within `sums_text` (one `<hex>  <filename>` line per
/// asset, the `sha256sum`/`Get-FileHash` output format `SHA256SUMS.txt` is built from).
pub fn find_digest_for_asset(sums_text: &str, asset_name: &str) -> Result<String, String> {
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        let Some(digest) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else { continue };
        if name.trim_start_matches('*') == asset_name {
            return parse_sha256_digest(digest);
        }
    }
    Err(format!(
        "No checksum entry for '{asset_name}' in SHA256SUMS.txt"
    ))
}

/// Verifies that `archive_bytes` matches the digest found for `asset_name` in `sums_text`.
pub fn verify_sha256_in_sums(
    archive_bytes: &[u8],
    sums_text: &str,
    asset_name: &str,
) -> Result<(), String> {
    let expected = find_digest_for_asset(sums_text, asset_name)?;
    let actual = compute_sha256_hex(archive_bytes);
    if actual != expected {
        return Err(format!(
            "SHA-256 checksum mismatch for {asset_name}: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

/// Extracts `bin_name` from a `.tar.gz` archive into `dest_dir` and returns the extracted file path.
pub fn extract_binary_from_tar_gz(
    archive_bytes: &[u8],
    bin_name: &str,
    dest_dir: &Path,
) -> Result<PathBuf, String> {
    let gz = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(gz);
    let entries = archive.entries().map_err(|e| e.to_string())?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?;
        let is_target = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n == bin_name)
            .unwrap_or(false);
        if is_target && entry.header().entry_type().is_file() {
            let out_path = dest_dir.join(bin_name);
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
            set_executable_permissions(&out_path)?;
            return Ok(out_path);
        }
    }
    Err(format!(
        "Binary '{bin_name}' not found inside .tar.gz archive"
    ))
}

/// Extracts `bin_name` from a `.zip` archive into `dest_dir` and returns the extracted file path.
pub fn extract_binary_from_zip(
    archive_bytes: &[u8],
    bin_name: &str,
    dest_dir: &Path,
) -> Result<PathBuf, String> {
    let mut zip = ZipArchive::new(Cursor::new(archive_bytes)).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().map_err(|e| e.to_string())?;
        let is_target = Path::new(name.as_ref())
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case(bin_name))
            .unwrap_or(false);
        if is_target {
            let out_path = dest_dir.join(bin_name);
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut out_file).map_err(|e| e.to_string())?;
            set_executable_permissions(&out_path)?;
            return Ok(out_path);
        }
    }
    Err(format!("Binary '{bin_name}' not found inside .zip archive"))
}

#[cfg(unix)]
fn set_executable_permissions(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn set_executable_permissions(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn test_keypair(seed_byte: u8) -> (SigningKey, String) {
        let signing_key = SigningKey::from_bytes(&[seed_byte; 32]);
        let public_b64 = STANDARD.encode(signing_key.verifying_key().to_bytes());
        (signing_key, public_b64)
    }

    #[test]
    fn valid_signature_is_accepted_and_tampering_is_rejected() {
        let (signing_key, public_b64) = test_keypair(1);
        let sums = "deadbeef  Rust-SQL-v1.0.0-x86_64-unknown-linux-gnu.tar.gz\n";
        let sig_b64 = STANDARD.encode(signing_key.sign(sums.as_bytes()).to_bytes());

        assert!(verify_release_signature(sums, &sig_b64, &public_b64).is_ok());
        assert!(verify_release_signature("tampered\n", &sig_b64, &public_b64).is_err());

        let (_, other_public_b64) = test_keypair(2);
        assert!(verify_release_signature(sums, &sig_b64, &other_public_b64).is_err());
    }

    #[test]
    fn malformed_signature_or_key_is_rejected() {
        assert!(verify_release_signature("x", "not-base64!!", "also-not-base64!!").is_err());
        let (_, public_b64) = test_keypair(3);
        assert!(
            verify_release_signature("x", &STANDARD.encode(b"too short"), &public_b64).is_err()
        );
    }

    #[test]
    fn finds_and_verifies_the_digest_for_a_named_asset() {
        let data = b"rust-sql-release-binary";
        let hex = compute_sha256_hex(data);
        let sums = format!(
            "{hex}  Rust-SQL-v1.40.0-x86_64-unknown-linux-gnu.tar.gz\nabc123  other-file.zip\n"
        );
        assert_eq!(
            find_digest_for_asset(&sums, "Rust-SQL-v1.40.0-x86_64-unknown-linux-gnu.tar.gz")
                .unwrap(),
            hex
        );
        assert!(find_digest_for_asset(&sums, "missing.tar.gz").is_err());

        assert!(verify_sha256_in_sums(
            data,
            &sums,
            "Rust-SQL-v1.40.0-x86_64-unknown-linux-gnu.tar.gz"
        )
        .is_ok());
        assert!(verify_sha256_in_sums(b"tampered", &sums, "other-file.zip").is_err());
    }
}
