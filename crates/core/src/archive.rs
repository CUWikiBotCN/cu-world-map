use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

use zip::ZipArchive;

use crate::error::ExportError;

/// Bounds protect the browser from zip bombs and malformed archives.
const MAX_ENTRIES: usize = 8192;
const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PATH_BYTES: usize = 512;

#[derive(Debug)]
enum Source {
    Zip(Vec<u8>),
    #[cfg(not(target_arch = "wasm32"))]
    Directory(PathBuf),
}

/// Read access to the files of one export, either a zip or a plain directory.
#[derive(Debug)]
pub struct ExportArchive {
    source: Source,
    sizes: BTreeMap<String, u64>,
    files: RefCell<BTreeMap<String, Vec<u8>>>,
}

impl ExportArchive {
    pub fn from_zip_bytes(bytes: &[u8]) -> Result<Self, ExportError> {
        let mut zip = ZipArchive::new(Cursor::new(bytes))?;
        if zip.len() > MAX_ENTRIES {
            return Err(ExportError::Format(format!(
                "archive has {} entries, at most {MAX_ENTRIES} are supported",
                zip.len()
            )));
        }

        let mut sizes = BTreeMap::new();
        for index in 0..zip.len() {
            let file = zip.by_index(index)?;
            let path = file.name()?.into_owned();
            check_relative_path(&path)?;
            if file.size() > MAX_ENTRY_BYTES {
                return Err(ExportError::FileTooLarge(path));
            }
            if sizes.insert(path.clone(), file.size()).is_some() {
                return Err(ExportError::Format(format!(
                    "archive contains duplicate entry {path}"
                )));
            }
        }

        Ok(Self {
            source: Source::Zip(bytes.to_vec()),
            sizes,
            files: RefCell::new(BTreeMap::new()),
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_directory(root: PathBuf) -> Result<Self, ExportError> {
        if !root.is_dir() {
            return Err(ExportError::Format(format!(
                "{} is not a directory",
                root.display()
            )));
        }
        Ok(Self {
            source: Source::Directory(root),
            sizes: BTreeMap::new(),
            files: RefCell::new(BTreeMap::new()),
        })
    }

    pub fn contains(&self, path: &str) -> bool {
        match &self.source {
            Source::Zip(_) => self.sizes.contains_key(path),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Directory(root) => root.join(path).is_file(),
        }
    }

    pub fn entry_size(&self, path: &str) -> Option<u64> {
        match &self.source {
            Source::Zip(_) => self.sizes.get(path).copied(),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Directory(root) => std::fs::metadata(root.join(path))
                .ok()
                .filter(|meta| meta.is_file())
                .map(|meta| meta.len()),
        }
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, ExportError> {
        if path.ends_with(".png") {
            return self.read_uncached(path);
        }
        if let Some(cached) = self.files.borrow().get(path) {
            return Ok(cached.clone());
        }
        let data = self.read_uncached(path)?;
        self.files
            .borrow_mut()
            .insert(path.to_owned(), data.clone());
        Ok(data)
    }

    pub(crate) fn read_uncached(&self, path: &str) -> Result<Vec<u8>, ExportError> {
        check_relative_path(path)?;
        match &self.source {
            Source::Zip(bytes) => {
                let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice()))?;
                let mut file = match zip.by_name(path) {
                    Ok(file) => file,
                    Err(zip::result::ZipError::FileNotFound) => {
                        return Err(ExportError::MissingFile(path.to_owned()));
                    }
                    Err(error) => return Err(error.into()),
                };
                if file.size() > MAX_ENTRY_BYTES {
                    return Err(ExportError::FileTooLarge(path.to_owned()));
                }
                let mut data = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut data)
                    .map_err(|source| ExportError::Io {
                        path: path.into(),
                        source,
                    })?;
                Ok(data)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Source::Directory(root) => std::fs::read(root.join(path)).map_err(|source| {
                if source.kind() == std::io::ErrorKind::NotFound {
                    ExportError::MissingFile(path.to_owned())
                } else {
                    ExportError::Io {
                        path: root.join(path),
                        source,
                    }
                }
            }),
        }
    }
}

fn check_relative_path(path: &str) -> Result<(), ExportError> {
    if path.is_empty()
        || path.len() > MAX_PATH_BYTES
        || path.starts_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(ExportError::UnsafePath(path.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_paths_that_leave_the_export() {
        for path in [
            "",
            "/manifest.json",
            "../manifest.json",
            "a/../../b",
            "a//b",
            "a\\b",
        ] {
            assert!(check_relative_path(path).is_err(), "{path}");
        }
        assert!(check_relative_path("sprites/abc.png").is_ok());
    }
}
