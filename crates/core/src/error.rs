use std::path::PathBuf;

/// Everything that can go wrong while opening or reading an export.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("not a CUWE export: {0}")]
    Format(String),
    #[error("missing export file: {0}")]
    MissingFile(String),
    #[error("export path is not safe to read: {0}")]
    UnsafePath(String),
    #[error("export file is too large: {0}")]
    FileTooLarge(String),
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: String,
        source: serde_json::Error,
    },
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}
