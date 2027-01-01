//! Finds editions on disk and reads their files.

use crate::library::{Document, Edition};
use directories::ProjectDirs;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Larger files are refused.
const MAX_FILE_SIZE: u64 = 100 * 1024 * 1024;

/// The editions that were found, in order of name.
#[derive(Debug, Default)]
pub struct Editions {
    pub editions: Vec<Arc<Edition>>,
    /// Descriptions and folders that couldn't be read, and why.
    pub problems: Vec<(PathBuf, String)>,
}

impl Editions {
    /// Reads each folder of editions in turn. An edition replaces one with the
    /// same id from an earlier folder. Folders that don't exist are passed over.
    #[must_use]
    pub fn load(folders: &[PathBuf]) -> Self {
        let mut editions = BTreeMap::new();
        let mut problems = Vec::new();
        for folder in folders {
            let entries = match fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => {
                    problems.push((folder.clone(), error.to_string()));
                    continue;
                }
            };
            for entry in entries {
                let path = match entry {
                    Ok(entry) => entry.path(),
                    Err(error) => {
                        problems.push((folder.clone(), error.to_string()));
                        continue;
                    }
                };
                let description = path.join("edition.toml");
                if !description.is_file() {
                    continue;
                }
                match read_edition(&path, &description) {
                    Ok(edition) => {
                        editions.insert(edition.id.clone(), Arc::new(edition));
                    }
                    Err(error) => problems.push((description, error)),
                }
            }
        }
        let mut editions: Vec<_> = editions.into_values().collect();
        editions.sort_by(|a, b| a.name.cmp(&b.name));
        problems.sort();
        Self { editions, problems }
    }

    #[must_use]
    pub fn by_id(&self, id: &str) -> Option<&Arc<Edition>> {
        self.editions.iter().find(|edition| edition.id == id)
    }
}

fn read_edition(folder: &Path, description: &Path) -> Result<Edition, String> {
    let id = folder
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("the folder's name is not valid Unicode")?;
    let toml = read(description)?.text;
    Edition::parse(id, folder, &toml).map_err(|error| error.to_string())
}

/// The folders to give to [`Editions::load`]: first the one that came with the
/// program, then the user's own.
#[must_use]
pub fn edition_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if cfg!(debug_assertions) {
        folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/editions"));
    } else if let Some(folder) = std::env::current_exe()
        .ok()
        // The program may be started through a link from elsewhere.
        .and_then(|program| program.canonicalize().ok())
        .as_deref()
        .and_then(Path::parent)
        .and_then(shipped_editions)
    {
        folders.push(folder);
    }
    folders.extend(user_editions());
    folders
}

/// Where the editions are, relative to the program's folder: beside it on Windows
/// or in an unpacked archive, in `share` on Linux, or in a macOS bundle.
fn shipped_editions(program_folder: &Path) -> Option<PathBuf> {
    [
        "editions",
        "../share/myriapla/editions",
        "../Resources/editions",
    ]
    .iter()
    .map(|relative| program_folder.join(relative))
    .find(|folder| folder.is_dir())
}

/// The user's own editions, such as `~/.local/share/myriapla/editions` on Linux.
#[must_use]
pub fn user_editions() -> Option<PathBuf> {
    Some(
        ProjectDirs::from("", "", "Myriapla")?
            .data_dir()
            .join("editions"),
    )
}

/// Reads a text file.
///
/// # Errors
/// Returns a message if the file can't be read, isn't UTF-8 or is over 100 MB.
pub fn read(path: &Path) -> Result<Document, String> {
    let fail = |error: io::Error| format!("{}: {error}", path.display());
    let mut text = String::new();
    fs::File::open(path)
        .map_err(fail)?
        .take(MAX_FILE_SIZE + 1)
        .read_to_string(&mut text)
        .map_err(fail)?;
    if text.len() as u64 > MAX_FILE_SIZE {
        return Err(format!("{}: larger than 100 MB", path.display()));
    }
    // Some editors on Windows put a byte order mark first.
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Ok(Document {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        text,
    })
}

/// Reads every `.txt` file directly in a folder.
///
/// # Errors
/// Returns a message if the folder or one of the files can't be read.
pub fn read_texts(folder: &Path) -> Result<Vec<Document>, String> {
    let fail = |error: io::Error| format!("{}: {error}", folder.display());
    let mut documents = Vec::new();
    for entry in fs::read_dir(folder).map_err(fail)? {
        let path = entry.map_err(fail)?.path();
        if path.extension().is_some_and(|extension| extension == "txt") {
            documents.push(read(&path)?);
        }
    }
    Ok(documents)
}
