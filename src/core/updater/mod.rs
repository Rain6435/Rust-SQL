//! Self-updater for `Rust-SQL` using GitHub Releases, Ed25519-signed `SHA256SUMS.txt`
//! verification, and atomic binary replacement.
//!
//! The downloaded archive's digest alone is not a real integrity check: both it and the
//! archive come from the same unauthenticated GitHub Releases API. Trust instead comes from a
//! detached Ed25519 signature over the release's `SHA256SUMS.txt`, produced offline by a key
//! that never touches GitHub's infrastructure (see `.github/workflows/release.yml` and
//! `src/bin/sign_release.rs`). Both the manifest and its signature are required; a release
//! missing either is refused.

pub mod archive;
pub mod release_info;

use crate::common::utils::version_compare;
use archive::{extract_binary_from_tar_gz, extract_binary_from_zip, verify_release_signature};
pub use release_info::{
    current_binary_name, current_target_triple, ReleaseInfo, UpdateCheckResult,
};
use release_info::{find_matching_assets, normalize_version, GithubRelease};
use tempfile::TempDir;

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Rain6435/Rust-SQL/releases/latest";

/// Standard-base64-encoded 32-byte Ed25519 public key that signs each release's
/// `SHA256SUMS.txt`. The matching private key is held offline by the maintainer and is never
/// checked into this repository; see `.github/workflows/release.yml` for how it's used in CI.
///
/// TODO(maintainer): replace this placeholder with the real public key before relying on this
/// check in production. Until it is replaced, every signature verification will fail closed
/// (self-update will refuse to apply any release, since no real release is signed by a key
/// matching this placeholder).
const RELEASE_SIGNING_PUBLIC_KEY_B64: &str = "REPLACE_WITH_REAL_ED25519_PUBLIC_KEY_BASE64";

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("Rust-SQL/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

async fn fetch_text(client: &reqwest::Client, url: &str, what: &str) -> Result<String, String> {
    client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download {what}: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download error for {what}: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read {what}: {e}"))
}

/// Queries GitHub Releases for the latest version and compares it with `CARGO_PKG_VERSION`.
pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let target = current_target_triple().ok_or_else(|| {
        format!(
            "Self-update is not supported on {}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let client = build_http_client()?;
    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to check for updates: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub Releases API returned HTTP {}",
            resp.status()
        ));
    }
    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest_norm = normalize_version(&release.tag_name);
    if version_compare(latest_norm, &current) <= 0 {
        return Ok(UpdateCheckResult::UpToDate { current });
    }
    let info = find_matching_assets(&release, target)?;
    Ok(UpdateCheckResult::UpdateAvailable(info))
}

/// Downloads `info`, verifies the Ed25519-signed `SHA256SUMS.txt` covers this exact archive,
/// extracts the binary, and replaces the current executable. A release missing
/// `SHA256SUMS.txt` or its signature, or one whose signature does not verify, is refused.
pub async fn perform_self_update(info: &ReleaseInfo) -> Result<String, String> {
    let sums_url = info.sha256sums_url.as_deref().ok_or_else(|| {
        "This release does not publish a signed SHA256SUMS.txt; refusing to self-update."
            .to_string()
    })?;
    let sig_url = info.sha256sums_sig_url.as_deref().ok_or_else(|| {
        "This release's SHA256SUMS.txt has no detached signature; refusing to self-update."
            .to_string()
    })?;

    let client = build_http_client()?;
    let sums_text = fetch_text(&client, sums_url, "SHA256SUMS.txt").await?;
    let sig_b64 = fetch_text(&client, sig_url, "SHA256SUMS.txt.sig").await?;
    verify_release_signature(&sums_text, &sig_b64, RELEASE_SIGNING_PUBLIC_KEY_B64)?;

    let archive_bytes = client
        .get(&info.asset_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download {}: {e}", info.asset_name))?
        .error_for_status()
        .map_err(|e| format!("Download error for {}: {e}", info.asset_name))?
        .bytes()
        .await
        .map_err(|e| format!("Failed to read archive bytes: {e}"))?;
    archive::verify_sha256_in_sums(&archive_bytes, &sums_text, &info.asset_name)?;

    let tmp = TempDir::new().map_err(|e| e.to_string())?;
    let bin_name = current_binary_name();
    let extracted_bin = if info.asset_name.ends_with(".zip") {
        extract_binary_from_zip(&archive_bytes, bin_name, tmp.path())?
    } else {
        extract_binary_from_tar_gz(&archive_bytes, bin_name, tmp.path())?
    };

    self_replace::self_replace(&extracted_bin).map_err(|e| {
        format!(
            "Failed to replace executable ({e}). If Rust-SQL is installed in a system or package-manager directory, upgrade via your package manager or download from {}",
            info.html_url
        )
    })?;

    Ok(format!(
        "Successfully updated Rust-SQL to {} ({})",
        info.tag_name, info.asset_name
    ))
}

/// Runs the synchronous CLI `--check-update` / `--update` flow and prints status to stdout.
pub fn run_update_cli(apply_update: bool) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        match check_for_updates().await? {
            UpdateCheckResult::UpToDate { current } => {
                println!("Rust-SQL v{current} is already up to date.");
                Ok(())
            }
            UpdateCheckResult::UpdateAvailable(info) if apply_update => {
                println!(
                    "Updating Rust-SQL to {} ({})...",
                    info.tag_name, info.asset_name
                );
                let msg = perform_self_update(&info).await?;
                println!("{msg}");
                Ok(())
            }
            UpdateCheckResult::UpdateAvailable(info) => {
                println!("Update available: {} ({})", info.tag_name, info.html_url);
                println!("Run `Rust-SQL --update` to install.");
                Ok(())
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use release_info::{GithubAsset, SHA256SUMS_NAME, SHA256SUMS_SIG_NAME};

    fn release_info_without_signing(sha256sums_url: Option<&str>) -> ReleaseInfo {
        ReleaseInfo {
            tag_name: "v1.40.0".to_string(),
            version: "1.40.0".to_string(),
            html_url: "https://example.com/release".to_string(),
            asset_name: "Rust-SQL-v1.40.0-x86_64-unknown-linux-gnu.tar.gz".to_string(),
            asset_url: "https://example.com/archive.tar.gz".to_string(),
            sha256sums_url: sha256sums_url.map(str::to_string),
            sha256sums_sig_url: None,
        }
    }

    #[tokio::test]
    async fn perform_self_update_refuses_a_release_missing_the_signed_manifest() {
        // Both checks run before any network call, so this needs no live server.
        let err = perform_self_update(&release_info_without_signing(None))
            .await
            .unwrap_err();
        assert!(err.contains("SHA256SUMS.txt"), "{err}");

        let err = perform_self_update(&release_info_without_signing(Some(
            "https://example.com/SHA256SUMS.txt",
        )))
        .await
        .unwrap_err();
        assert!(err.contains("signature"), "{err}");
    }

    #[test]
    fn release_assets_carry_the_checksum_manifest_names() {
        let asset = GithubAsset {
            name: SHA256SUMS_NAME.to_string(),
            browser_download_url: "https://example.com/SHA256SUMS.txt".to_string(),
        };
        assert_eq!(asset.name, SHA256SUMS_NAME);
        assert_eq!(SHA256SUMS_SIG_NAME, "SHA256SUMS.txt.sig");
    }
}
