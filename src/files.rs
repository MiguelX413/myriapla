//! Finds editions on disk and reads their files.

use crate::book::Book;
use crate::library::{Document, Edition, Numbering};
use crate::versification::{PassageList, Versification, Versifications};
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

/// Reads the editions and versification files in [`data_folders`]. Problems with
/// either are listed with the editions.
#[must_use]
pub fn load(data_folders: &[PathBuf]) -> (Editions, Versifications) {
    let inside = |name| -> Vec<_> {
        (data_folders.iter())
            .map(|folder| folder.join(name))
            .collect()
    };
    let mut editions = Editions::load(&inside("editions"));
    let (versifications, problems) =
        load_versifications(&inside("versifications"), &editions.editions);
    editions.problems.extend(problems);
    (editions, versifications)
}

/// Reads the versification files in each of these folders and in the folders of the
/// editions. Files in later folders replace earlier ones. Also returns the files that
/// can't be used, and why.
#[must_use]
pub fn load_versifications(
    folders: &[PathBuf],
    editions: &[Arc<Edition>],
) -> (Versifications, Vec<(PathBuf, String)>) {
    let mut found = Versifications::default();
    let mut problems = Vec::new();
    for folder in folders {
        for (path, text) in book_files(&folder.join("passages"), &mut problems) {
            match PassageList::parse(&text) {
                Ok(list) if names_book(&path, list.book()) => found.add_list(list),
                Ok(list) => problems.push((path, wrong_name(list.book()))),
                Err(error) => problems.push((path, error.to_string())),
            }
        }
    }
    let mut add = |folder: &Path, name: &str, owner: &Numbering| {
        for (path, text) in book_files(folder, &mut problems) {
            let result = match Versification::parse(&text) {
                Err(error) => Err(error.to_string()),
                Ok(file) if file.name() != name => {
                    Err(format!("expected \"versification {name}\""))
                }
                Ok(file) if !names_book(&path, file.book()) => Err(wrong_name(file.book())),
                Ok(file) => found.add(owner.clone(), file).map_err(|problems| {
                    let more = problems.len() - 1;
                    let first = &problems[0];
                    match more {
                        0 => first.to_string(),
                        1 => format!("{first}, and 1 more problem"),
                        _ => format!("{first}, and {more} more problems"),
                    }
                }),
            };
            if let Err(error) = result {
                problems.push((path, error));
            }
        }
    };
    let mut numberings: Vec<_> = editions
        .iter()
        .filter_map(|edition| match edition.main_numbering() {
            Numbering::Shared(name) => Some(name),
            Numbering::Own(_) => None,
        })
        .collect();
    numberings.sort();
    numberings.dedup();
    for folder in folders {
        for name in &numberings {
            add(&folder.join(name), name, &Numbering::Shared(name.clone()));
        }
    }
    for edition in editions {
        add(
            &edition.folder.join("versification"),
            &edition.id,
            &Numbering::Own(edition.id.clone()),
        );
    }
    (found, problems)
}

/// The `.txt` files in a folder, in order of name. None if there is no such folder.
fn book_files(folder: &Path, problems: &mut Vec<(PathBuf, String)>) -> Vec<(PathBuf, String)> {
    if !folder.is_dir() {
        return Vec::new();
    }
    match read_texts(folder) {
        Ok(mut documents) => {
            documents.sort_by(|a, b| a.name.cmp(&b.name));
            documents
                .into_iter()
                .map(|document| (folder.join(document.name), document.text))
                .collect()
        }
        Err(error) => {
            problems.push((folder.to_owned(), error));
            Vec::new()
        }
    }
}

fn names_book(path: &Path, book: Book) -> bool {
    path.file_stem()
        .is_some_and(|stem| stem == book.to_string().as_str())
}

fn wrong_name(book: Book) -> String {
    format!("is about {book}, so it should be named {book}.txt")
}

/// The folders with the program's data, each with `editions` and `versifications`
/// in it: first the one that came with the program, then the user's own.
#[must_use]
pub fn data_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(folder) = std::env::current_exe()
        .ok()
        // The program may be started through a link from elsewhere.
        .and_then(|program| program.canonicalize().ok())
        .as_deref()
        .and_then(Path::parent)
        .and_then(shipped_data)
    {
        folders.push(folder);
    }
    folders.extend(user_data());
    folders
}

/// Where the data is, relative to the program's folder: beside it on Windows
/// or in an unpacked archive, in `share` on Linux, in a macOS bundle, or in the
/// repository when Cargo runs it.
fn shipped_data(program_folder: &Path) -> Option<PathBuf> {
    [".", "../share/myriapla", "../Resources", "../../data"]
        .iter()
        .map(|relative| program_folder.join(relative))
        .find(|folder| folder.join("editions").is_dir())
}

/// The user's own data, such as `~/.local/share/myriapla` on Linux.
fn user_data() -> Option<PathBuf> {
    Some(ProjectDirs::from("", "", "Myriapla")?.data_dir().to_owned())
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
