//! Native OS file picker dialogs backed by `rfd` for Open, Save, Export, Import,
//! SSH private keys, and TLS certificates (Issue #45).

use std::path::PathBuf;

/// Category of native file dialog to present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDialogKind {
    /// Open an existing `.sql` script.
    OpenSql,
    /// Save the current query as a `.sql` script.
    SaveSql,
    /// Export query results in the given format (`CSV`, `JSON`, `MARKDOWN`, `SQL`, `JSONL`).
    ExportResult(String),
    /// Open a CSV, TSV, JSON, or JSONL file for data import.
    ImportData,
    /// Select an SSH private key file (`id_ed25519`, `id_rsa`, `.pem`, `.key`).
    SshPrivateKey,
    /// Select a TLS/SSL certificate or key file (`.pem`, `.crt`, `.cer`, `.key`).
    TlsCertificate,
}

/// Filter specification `(label, extensions)` for a file dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilterSpec {
    /// Human-readable filter label.
    pub name: &'static str,
    /// Allowed file extensions (without leading dot).
    pub extensions: &'static [&'static str],
}

/// Returns the dialog window title for `kind`.
pub fn dialog_title(kind: &FileDialogKind) -> String {
    match kind {
        FileDialogKind::OpenSql => "Open SQL Query".to_string(),
        FileDialogKind::SaveSql => "Save SQL Query".to_string(),
        FileDialogKind::ExportResult(fmt) => format!("Export Results as {fmt}"),
        FileDialogKind::ImportData => "Select Data File to Import".to_string(),
        FileDialogKind::SshPrivateKey => "Select SSH Private Key".to_string(),
        FileDialogKind::TlsCertificate => "Select TLS Certificate / Key".to_string(),
    }
}

/// Returns the default filename suggestion for save/export dialogs.
pub fn default_filename(kind: &FileDialogKind) -> Option<String> {
    match kind {
        FileDialogKind::SaveSql => Some("query.sql".to_string()),
        FileDialogKind::ExportResult(fmt) => {
            let ext = match fmt.to_uppercase().as_str() {
                "CSV" => "csv",
                "JSON" => "json",
                "JSONL" => "jsonl",
                "MARKDOWN" | "MD" => "md",
                "SQL" => "sql",
                _ => "txt",
            };
            Some(format!("export.{ext}"))
        }
        _ => None,
    }
}

/// Returns the file extension filters associated with `kind`.
pub fn filters_for_kind(kind: &FileDialogKind) -> Vec<FileFilterSpec> {
    match kind {
        FileDialogKind::OpenSql | FileDialogKind::SaveSql => vec![FileFilterSpec {
            name: "SQL Scripts",
            extensions: &["sql", "ddl", "txt"],
        }],
        FileDialogKind::ExportResult(fmt) => match fmt.to_uppercase().as_str() {
            "CSV" => vec![FileFilterSpec {
                name: "CSV",
                extensions: &["csv", "tsv"],
            }],
            "JSON" => vec![FileFilterSpec {
                name: "JSON",
                extensions: &["json"],
            }],
            "JSONL" => vec![FileFilterSpec {
                name: "JSON Lines",
                extensions: &["jsonl", "ndjson"],
            }],
            "MARKDOWN" | "MD" => vec![FileFilterSpec {
                name: "Markdown",
                extensions: &["md", "markdown"],
            }],
            "SQL" => vec![FileFilterSpec {
                name: "SQL",
                extensions: &["sql"],
            }],
            _ => vec![],
        },
        FileDialogKind::ImportData => vec![FileFilterSpec {
            name: "Data Files (CSV, TSV, JSON, JSONL)",
            extensions: &["csv", "tsv", "json", "jsonl", "ndjson"],
        }],
        FileDialogKind::SshPrivateKey => vec![FileFilterSpec {
            name: "SSH Keys",
            extensions: &["pem", "key", "pub", "ppk"],
        }],
        FileDialogKind::TlsCertificate => vec![FileFilterSpec {
            name: "TLS Certificates & Keys",
            extensions: &["pem", "crt", "cer", "key", "ca-bundle"],
        }],
    }
}

/// Opens the native OS file picker for `kind` and returns the selected path, if any.
pub fn pick_native_path(kind: &FileDialogKind) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(dialog_title(kind));
    for spec in filters_for_kind(kind) {
        dialog = dialog.add_filter(spec.name, spec.extensions);
    }
    if let Some(name) = default_filename(kind) {
        dialog = dialog.set_file_name(name);
    }
    match kind {
        FileDialogKind::SaveSql | FileDialogKind::ExportResult(_) => dialog.save_file(),
        FileDialogKind::OpenSql
        | FileDialogKind::ImportData
        | FileDialogKind::SshPrivateKey
        | FileDialogKind::TlsCertificate => dialog.pick_file(),
    }
}
