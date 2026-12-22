//! GitHub Release metadata: matching the host platform's archive asset, the release-wide
//! `SHA256SUMS.txt` and its detached signature, and version comparison helpers.

use serde::Deserialize;

/// Metadata for an available `Rust-SQL` GitHub Release matching the host platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Git tag name (e.g., `"v1.40.0"`).
    pub tag_name: String,
    /// Normalized semantic version without leading `v` (e.g., `"1.40.0"`).
    pub version: String,
    /// Web URL of the GitHub Release page.
    pub html_url: String,
    /// Archive asset filename for the current OS/architecture.
    pub asset_name: String,
    /// Direct download URL for the release archive.
    pub asset_url: String,
    /// Direct download URL for the release-wide `SHA256SUMS.txt`, if published.
    pub sha256sums_url: Option<String>,
    /// Direct download URL for `SHA256SUMS.txt`'s detached Ed25519 signature, if published.
    pub sha256sums_sig_url: Option<String>,
}

/// Outcome of checking GitHub Releases against the running binary version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    /// The running binary is already at or ahead of the latest published release.
    UpToDate {
        /// Current running version string.
        current: String,
    },
    /// A newer release is available on GitHub Releases.
    UpdateAvailable(ReleaseInfo),
}

#[derive(Debug, Deserialize)]
pub(super) struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct GithubRelease {
    pub tag_name: String,
    pub html_url: String,
    pub assets: Vec<GithubAsset>,
}

/// Name of the release-wide checksum manifest asset.
pub(super) const SHA256SUMS_NAME: &str = "SHA256SUMS.txt";
/// Name of the detached signature asset over [`SHA256SUMS_NAME`].
pub(super) const SHA256SUMS_SIG_NAME: &str = "SHA256SUMS.txt.sig";

/// Maps the current `(OS, ARCH)` to the target triple used by `release.yml`.
pub fn current_target_triple() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

/// Returns the expected release binary filename for the current platform (`Rust-SQL` or `Rust-SQL.exe`).
pub fn current_binary_name() -> &'static str {
    if cfg!(windows) {
        "Rust-SQL.exe"
    } else {
        "Rust-SQL"
    }
}

/// Strips a leading `'v'` or `'V'` prefix from a release tag.
pub fn normalize_version(tag: &str) -> &str {
    tag.trim().trim_start_matches(['v', 'V'])
}

/// Finds the per-target archive asset and the release-wide checksum manifest and signature.
pub(super) fn find_matching_assets(
    release: &GithubRelease,
    target: &str,
) -> Result<ReleaseInfo, String> {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    let expected_suffix = format!("-{target}.{ext}");

    let archive = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(&expected_suffix))
        .ok_or_else(|| {
            format!(
                "No release archive found for target '{target}' in {}",
                release.tag_name
            )
        })?;
    let find_asset = |name: &str| -> Option<String> {
        release
            .assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
    };

    Ok(ReleaseInfo {
        tag_name: release.tag_name.clone(),
        version: normalize_version(&release.tag_name).to_string(),
        html_url: release.html_url.clone(),
        asset_name: archive.name.clone(),
        asset_url: archive.browser_download_url.clone(),
        sha256sums_url: find_asset(SHA256SUMS_NAME),
        sha256sums_sig_url: find_asset(SHA256SUMS_SIG_NAME),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_matching_assets_and_version_normalize() {
        assert_eq!(normalize_version("v1.40.0"), "1.40.0");
        let release = GithubRelease {
            tag_name: "v1.41.0".to_string(),
            html_url: "https://example.com/release".to_string(),
            assets: vec![
                GithubAsset {
                    name: "Rust-SQL-v1.41.0-x86_64-unknown-linux-gnu.tar.gz".to_string(),
                    browser_download_url: "https://example.com/linux.tar.gz".to_string(),
                },
                GithubAsset {
                    name: SHA256SUMS_NAME.to_string(),
                    browser_download_url: "https://example.com/SHA256SUMS.txt".to_string(),
                },
                GithubAsset {
                    name: SHA256SUMS_SIG_NAME.to_string(),
                    browser_download_url: "https://example.com/SHA256SUMS.txt.sig".to_string(),
                },
            ],
        };
        let info = find_matching_assets(&release, "x86_64-unknown-linux-gnu").unwrap();
        assert_eq!(info.version, "1.41.0");
        assert!(info.sha256sums_url.is_some());
        assert!(info.sha256sums_sig_url.is_some());
    }

    #[test]
    fn test_missing_archive_for_target_errors() {
        let release = GithubRelease {
            tag_name: "v1.41.0".to_string(),
            html_url: "https://example.com/release".to_string(),
            assets: vec![],
        };
        assert!(find_matching_assets(&release, "x86_64-unknown-linux-gnu").is_err());
    }
}
