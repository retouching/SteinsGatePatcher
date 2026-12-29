//! A translation on disk: the folder where it is written, with a `patch.toml`, or the `.sgpatch` file that the players
//! get. This file is a zip with the same files. Any zip of such a folder reads the same way, whatever its name is.

use std::cell::RefCell;
use std::fs::{self, File, Metadata};
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

use crate::edition::Edition;
use crate::error::{At, Error, Result};
use crate::install::write_whole;
use crate::snapshot::{Stamp, size_and_date};

/// Extension of the files for the players.
pub const EXTENSION: &str = "sgpatch";
pub const MANIFEST: &str = "patch.toml";
/// Version of the file structure, raised when an older patcher can no longer read it. This one is for a translation with
/// lines in the videos.
const FORMAT: i64 = 3;
/// The one of a translation made for the English version of the game: the first patchers know no other.
const FIRST_FORMAT: i64 = 1;
/// The one of a translation made for another version.
const SECOND_FORMAT: i64 = 2;

/// A repository can hold several translations, and a zip of it adds a folder of its own.
const DEPTH: usize = 2;
/// Limits that no translation reaches, to stay responsive when given the wrong folder or file.
const MAX_FOLDERS: usize = 500;
const MAX_FILES: usize = 20_000;
const MAX_MANIFEST: u64 = 1 << 20;
const MAX_FILE: u64 = 64 << 20;

/// What `patch.toml` says about the translation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Info {
    pub name: String,
    /// Language code, such as `fr` or `pt-BR`.
    pub language: String,
    pub version: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    /// The version of the game that it translates.
    #[serde(default, rename = "game_language", skip_serializing_if = "Edition::is_english")]
    pub edition: Edition,
}

impl Info {
    fn parse(file: &Path, text: &str) -> Result<Self> {
        let bad = |reason: String| Error::BadTranslation { file: file.display().to_string(), reason };
        // On one line: the library also draws the place of the mistake, for a terminal.
        let mistake = |error: toml::de::Error| {
            let before = error.span().and_then(|span| text.get(..span.start));
            let line = before.map(|before| format!("line {}: ", before.matches('\n').count() + 1));
            bad(line.unwrap_or_default() + &error.message().replace('\n', ", "))
        };
        let mut table: toml::Table = text.parse().map_err(mistake)?;
        match table.remove("format") {
            Some(toml::Value::Integer(FIRST_FORMAT..=FORMAT)) => {}
            Some(toml::Value::Integer(newer)) if newer > FORMAT => return Err(Error::NewerFormat(file.to_owned())),
            _ => return Err(bad(format!("the first line must be `format = {FIRST_FORMAT}`"))),
        }
        let info = table.try_into().map_err(mistake)?;
        let info = Self::tidy(info);
        for (key, value) in [("name", &info.name), ("language", &info.language), ("version", &info.version)] {
            if value.is_empty() {
                return Err(bad(format!("`{key}` is empty")));
            }
        }
        Ok(info)
    }

    /// Anyone writes these texts: keeps them to what a window can show.
    fn tidy(self) -> Self {
        let cut = |text: &str, most| text.chars().filter(|c| !c.is_control() || *c == '\n').take(most).collect();
        let line = |text: &str| -> String { cut(&text.split_whitespace().collect::<Vec<_>>().join(" "), 100) };
        Self {
            name: line(&self.name),
            language: line(&self.language),
            version: line(&self.version),
            authors: self
                .authors
                .iter()
                .map(|author| line(author))
                .filter(|author| !author.is_empty())
                .take(50)
                .collect(),
            // Few fonts have the narrow space.
            description: cut(self.description.trim(), 3000).replace('\u{202F}', "\u{A0}"),
            website: self.website.map(|address| web_address(&line(&address))).filter(|address| !address.is_empty()),
            edition: self.edition,
        }
    }

    /// The text of a `patch.toml` where only what differs between two states has changed: the comments, and what
    /// someone else wrote in it, stay.
    pub(crate) fn rewrite(text: &str, old: &Self, new: &Self) -> Option<String> {
        let mut file: DocumentMut = text.parse().ok()?;
        let mut put = |key: &str, value: Option<Value>| {
            let Some(mut value) = value else {
                file.remove(key);
                return;
            };
            let item = &mut file[key];
            if let Some(known) = item.as_value() {
                // The comment at the end of the line.
                *value.decor_mut() = known.decor().clone();
            }
            *item = Item::Value(value);
        };
        let texts = [
            ("name", &old.name, &new.name),
            ("language", &old.language, &new.language),
            ("version", &old.version, &new.version),
            ("description", &old.description, &new.description),
        ];
        for (key, _, new) in texts.into_iter().filter(|(_, old, new)| old != new) {
            put(key, Some(new.as_str().into()));
        }
        if old.authors != new.authors {
            put("authors", Some(new.authors.iter().map(String::as_str).collect::<Array>().into()));
        }
        if old.website != new.website {
            put("website", new.website.as_deref().map(Into::into));
        }
        Some(file.to_string())
    }

    /// Usual name of the file for the players.
    pub fn file_name(&self) -> String {
        let plain = |text: &str| text.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "-");
        let [language, version] = [&self.language.to_lowercase(), &self.version].map(|text| plain(text));
        // The same translator can have one for each version of the game.
        let from = if self.edition.is_english() { String::new() } else { format!("-from-{}", self.edition.name()) };
        format!("steins-gate-{language}{from}-{version}.{EXTENSION}")
    }

    /// The texts of a version of the game are not those of another one.
    pub(crate) fn check_edition(&self, found: Edition) -> Result<()> {
        if self.edition == found { Ok(()) } else { Err(Error::WrongEdition { wanted: self.edition, found }) }
    }

    /// Whether a file has this translation, in any of its versions.
    pub fn is_in(&self, file: &Path) -> bool {
        let known = |info: &Self| (info.name.clone(), info.language.clone(), info.edition);
        let is_ours = |info: &Self| known(info) == known(self);
        find(file).is_ok_and(|found| found.iter().any(|(_, info)| info.as_ref().is_ok_and(is_ours)))
    }

    pub fn to_toml(&self) -> String {
        let format = if self.edition.is_english() { FIRST_FORMAT } else { SECOND_FORMAT };
        // Text and lists of text always have a TOML form.
        format!("format = {format}\n{}", toml::to_string(self).expect("plain values"))
    }
}

/// Where a translation is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Location {
    /// Its folder, or its file.
    pub path: PathBuf,
    /// The folder inside of its file, with a `/` at the end if it has a name.
    inside: Option<String>,
}

impl Location {
    /// A folder or a file taken as a whole, whatever it holds.
    pub fn new(path: PathBuf) -> Self {
        Self { path, inside: None }
    }

    /// A folder inside of a file, with a `/` at the end if it has a name.
    pub(crate) fn in_a_file(path: PathBuf, folder: String) -> Self {
        Self { path, inside: Some(folder) }
    }

    /// A file for the players, whose folder is at its top.
    pub fn of_a_file(path: PathBuf) -> Self {
        Self::in_a_file(path, String::new())
    }

    /// What could not be read, or is gone.
    pub fn unread(path: PathBuf) -> Self {
        let is_named_so = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
        if is_named_so && !path.is_dir() || path.is_file() { Self::of_a_file(path) } else { Self::new(path) }
    }

    /// Whether it is a folder, whose files can be changed.
    pub fn is_folder(&self) -> bool {
        self.inside.is_none()
    }

    /// Name of the file or folder, for the translations that have no readable `patch.toml`.
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy().into_owned()
    }
}

/// Looks for translations in a folder or a file.
pub fn find(path: &Path) -> Result<Vec<(Location, Result<Info>)>> {
    let found = if fs::metadata(path).at(path)?.is_dir() { find_in_folder(path)? } else { find_in_zip(path)? };
    if found.is_empty() { Err(Error::NotATranslation(path.to_owned())) } else { Ok(found) }
}

fn find_in_folder(root: &Path) -> Result<Vec<(Location, Result<Info>)>> {
    let mut found = Vec::new();
    let mut level = vec![root.to_owned()];
    for depth in 0..=DEPTH {
        let mut next = Vec::new();
        for folder in level.into_iter().take(MAX_FOLDERS) {
            let manifest = folder.join(MANIFEST);
            if manifest.is_file() {
                let info = read_limited(&mut File::open(&manifest).at(&manifest)?, MAX_MANIFEST, &manifest)
                    .and_then(|data| Info::parse(&manifest, &String::from_utf8_lossy(&data)));
                found.push((Location::new(folder), info));
            } else if depth < DEPTH {
                // A folder we may not open cannot hold a translation we could read.
                let children = fs::read_dir(&folder).into_iter().flatten().flatten();
                next.extend(children.map(|child| child.path()).filter(|path| path.is_dir() && !is_hidden(path)));
            }
        }
        next.sort();
        level = next;
    }
    Ok(found)
}

fn find_in_zip(path: &Path) -> Result<Vec<(Location, Result<Info>)>> {
    let mut zip = open_zip(path)?;
    let mut manifests: Vec<_> = (0..zip.len())
        .filter_map(|index| {
            let name = entry_name(&zip, index)?;
            let folder = name.strip_suffix(MANIFEST)?;
            let alone = folder.is_empty() || folder.ends_with('/');
            (alone && folder.matches('/').count() <= DEPTH).then(|| (folder.to_owned(), index))
        })
        .collect();
    manifests.sort();
    let read = |(folder, index): (String, usize)| {
        let info = read_entry(&mut zip, index, MAX_MANIFEST, path)
            .and_then(|data| Info::parse(&path.join(&folder).join(MANIFEST), &String::from_utf8_lossy(&data)));
        (Location::in_a_file(path.to_owned(), folder), info)
    };
    Ok(manifests.into_iter().map(read).collect())
}

/// The files of a translation, read one at a time.
pub struct Files {
    location: Location,
    zip: Option<RefCell<ZipArchive<BufReader<File>>>>,
    list: Vec<Listed>,
}

struct Listed {
    /// Path from the translation, with `/` between the folders.
    path: String,
    /// Place in the zip.
    entry: usize,
    /// What the file was when it was listed, for those of a folder.
    stamp: Stamp,
}

impl Files {
    pub fn open(location: &Location) -> Result<Self> {
        let mut list = Vec::new();
        let zip = if let Some(inside) = &location.inside {
            let zip = open_zip(&location.path)?;
            for entry in 0..zip.len() {
                let name = entry_name(&zip, entry).filter(|name| !name.ends_with('/'));
                if let Some(path) = name.as_deref().and_then(|name| name.strip_prefix(inside.as_str())) {
                    list.push(Listed { path: path.to_owned(), entry, stamp: None });
                }
            }
            Some(RefCell::new(zip))
        } else {
            walk(&location.path, &mut String::new(), &mut list)?;
            None
        };
        list.retain(|file| !file.path.split('/').any(|part| part.starts_with('.')));
        list.sort_by(|a, b| a.path.cmp(&b.path));
        list.truncate(MAX_FILES);
        Ok(Self { location: location.clone(), zip, list })
    }

    pub fn folder(&self) -> &Path {
        &self.location.path
    }

    /// What its `patch.toml` says.
    pub fn info(&self) -> Result<Info> {
        let text = self.read(MANIFEST)?;
        Info::parse(&self.location.path.join(MANIFEST), &String::from_utf8_lossy(&text))
    }

    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.list.iter().map(|file| file.path.as_str())
    }

    fn find(&self, path: &str) -> Option<&Listed> {
        let place = self.list.binary_search_by(|known| known.path.as_str().cmp(path));
        place.ok().map(|place| &self.list[place])
    }

    /// What a file of a folder was when it was listed. Nothing if it was not there.
    pub fn stamp(&self, path: &str) -> Stamp {
        self.find(path)?.stamp
    }

    /// Files of a folder and of its subfolders that have one of these extensions.
    pub fn list<'a>(&'a self, folder: &'a str, extensions: &'a [&str]) -> impl Iterator<Item = &'a str> {
        self.all().filter(move |path| {
            let inside = path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
            let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
            inside && extensions.iter().any(|wanted| wanted.eq_ignore_ascii_case(extension))
        })
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.open_one(path, |input, _, full| read_limited(input, MAX_FILE, full))
    }

    /// The first bytes of a file, unless the whole file is too large to be read later.
    pub fn read_start(&self, path: &str, length: u64) -> Result<Vec<u8>> {
        self.open_one(path, |input, size, full| match size {
            0..=MAX_FILE => read_limited(&mut input.take(length), length, full),
            _ => Err(too_large(full)),
        })
    }

    pub fn size(&self, path: &str) -> Result<u64> {
        self.open_one(path, |_, size, _| Ok(size))
    }

    /// Gives a file, its size and its whole path.
    fn open_one<T>(&self, path: &str, read: impl FnOnce(&mut dyn Read, u64, &Path) -> Result<T>) -> Result<T> {
        let full = self.location.path.join(path);
        match &self.zip {
            Some(zip) => {
                let listed = self.find(path).ok_or_else(|| Error::translation(path, "file not found"))?;
                let mut zip = zip.borrow_mut();
                let mut entry = zip.by_index(listed.entry).map_err(|error| bad_entry(&full, &error))?;
                let size = entry.size();
                read(&mut entry, size, &full)
            }
            None => {
                let mut file = File::open(&full).at(&full)?;
                let size = file.metadata().at(&full)?.len();
                read(&mut file, size, &full)
            }
        }
    }
}

/// Files that stay with the translators: their notes, and what the studio saved from the game.
pub const NOTES: &str = "notes.md";
const ORIGINALS: &str = "originals/";
/// What a translation is made of: the files that the patcher reads, and what goes with them, such as the license of a
/// font.
const KINDS: [&str; 7] = ["toml", "po", "png", "ttf", "otf", "md", "txt"];

impl Files {
    /// The files that go from the translators to the players, and back.
    pub fn shared(&self) -> impl Iterator<Item = &str> {
        self.all().filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);
            let is_known = |extension: &str| KINDS.iter().any(|kind| kind.eq_ignore_ascii_case(extension));
            let is_ours = name.rsplit_once('.').is_none_or(|(_, extension)| is_known(extension));
            is_ours && *path != NOTES && !path.starts_with(ORIGINALS) && is_plain(path)
        })
    }
}

/// Whether a path stays in its folder, with names that every system accepts.
fn is_plain(path: &str) -> bool {
    path.split('/').all(|name| {
        let is_refused = |c: char| c.is_control() || r#"<>:"|?*\"#.contains(c);
        !name.is_empty() && !name.ends_with(['.', ' ']) && !name.contains(is_refused)
    })
}

/// The address of a page, whole. Many people leave its start out, and it would not lead anywhere.
pub fn web_address(address: &str) -> String {
    let address = address.trim();
    if address.is_empty() || address.contains("://") { address.to_owned() } else { format!("https://{address}") }
}

/// Puts a translation in one file for the players.
pub fn pack(folder: &Path, file: &Path) -> Result<()> {
    let files = Files::open(&Location::new(folder.to_owned()))?;
    let failed = |error: zip::result::ZipError| Error::Io { path: file.to_owned(), source: error.into() };
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // What the translation is comes first.
    let others = files.shared().filter(|&path| path != MANIFEST);
    for path in std::iter::once(MANIFEST).chain(others) {
        // The pictures are already compressed: once more would only take time.
        let is_a_picture = Path::new(path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
        let method = if is_a_picture { CompressionMethod::Stored } else { CompressionMethod::Deflated };
        zip.start_file(path, SimpleFileOptions::default().compression_method(method)).map_err(failed)?;
        let mut content = files.read(path)?;
        if path == MANIFEST && files.list("videos", &["toml"]).next().is_some() {
            content = raised(content);
        }
        zip.write_all(&content).at(file)?;
    }
    write_whole(zip.finish().map_err(failed)?.into_inner().as_slice(), file)
}

/// A `patch.toml` that the older patchers refuse: they would leave the lines of the videos out without a word.
fn raised(manifest: Vec<u8>) -> Vec<u8> {
    let file = str::from_utf8(&manifest).ok().and_then(|text| text.parse::<DocumentMut>().ok());
    let Some(mut file) = file else { return manifest };
    if let Some(Item::Value(value)) = file.get_mut("format") {
        let mut format = Value::from(FORMAT);
        *format.decor_mut() = value.decor().clone();
        *value = format;
    }
    file.to_string().into_bytes()
}

/// Lists the files below a folder.
fn walk(folder: &Path, prefix: &mut String, list: &mut Vec<Listed>) -> Result<()> {
    const MAX_DEPTH: usize = 8;
    for child in fs::read_dir(folder).at(folder)?.flatten() {
        let (path, name) = (child.path(), child.file_name());
        // Every file the patcher reads has a plain name.
        let Some(name) = name.to_str() else { continue };
        // Windows gives it with the name. Asked for each file, it would take most of the time.
        let found = child.metadata().and_then(|found| if found.is_symlink() { fs::metadata(&path) } else { Ok(found) });
        let length = prefix.len();
        prefix.push_str(name);
        if !found.as_ref().is_ok_and(Metadata::is_dir) {
            list.push(Listed { path: prefix.clone(), entry: 0, stamp: found.ok().as_ref().map(size_and_date) });
        } else if prefix.matches('/').count() < MAX_DEPTH && !is_hidden(&path) && list.len() < MAX_FILES {
            prefix.push('/');
            walk(&path, prefix, list)?;
        }
        prefix.truncate(length);
    }
    Ok(())
}

fn is_hidden(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

fn open_zip(path: &Path) -> Result<ZipArchive<BufReader<File>>> {
    /// First bytes of every zip file.
    const SIGNATURE: &[u8] = b"PK";
    let mut file = BufReader::new(File::open(path).at(path)?);
    let is_zip = file.fill_buf().is_ok_and(|start| start.starts_with(SIGNATURE));
    ZipArchive::new(file).map_err(|error| {
        // Most often a download that was cut short.
        if is_zip {
            Error::BadTranslation { file: path.display().to_string(), reason: error.to_string() }
        } else {
            Error::NotATranslation(path.to_owned())
        }
    })
}

/// Path of a zip entry. Some Windows tools write it with `\`.
fn entry_name(zip: &ZipArchive<BufReader<File>>, index: usize) -> Option<String> {
    Some(zip.name_for_index(index)?.ok()?.replace('\\', "/"))
}

fn read_entry(zip: &mut ZipArchive<BufReader<File>>, index: usize, limit: u64, path: &Path) -> Result<Vec<u8>> {
    read_limited(&mut zip.by_index(index).map_err(|error| bad_entry(path, &error))?, limit, path)
}

fn bad_entry(path: &Path, error: &zip::result::ZipError) -> Error {
    Error::BadTranslation { file: path.display().to_string(), reason: error.to_string() }
}

fn read_limited(input: &mut (impl Read + ?Sized), limit: u64, path: &Path) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(limit + 1).read_to_end(&mut data).at(path)?;
    if data.len() as u64 > limit { Err(too_large(path)) } else { Ok(data) }
}

fn too_large(path: &Path) -> Error {
    Error::BadTranslation { file: path.display().to_string(), reason: "file too large".into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    const INFO: &str = "format = 1\nname = \"Test\"\nlanguage = \"fr\"\nversion = \"1.0\"\nauthors = [\"A\", \"B\"]\n";

    fn zip(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn names(found: &[(Location, Result<Info>)]) -> Vec<String> {
        found.iter().map(|(_, info)| info.as_ref().map_or("broken".into(), |info| info.name.clone())).collect()
    }

    #[test]
    fn reads_the_manifest() {
        let info = Info::parse(Path::new(MANIFEST), INFO).unwrap();
        assert_eq!((info.name.as_str(), info.authors.len(), info.website.is_none()), ("Test", 2, true));
        assert_eq!(Info::parse(Path::new(MANIFEST), &info.to_toml()).unwrap(), info);
        // An address that someone wrote as people say it still opens.
        for (address, whole) in [
            ("example.org/fr", "https://example.org/fr"),
            ("http://example.org", "http://example.org"),
            ("https://example.org", "https://example.org"),
        ] {
            let text = format!("{INFO}website = \"{address}\"\n");
            assert_eq!(Info::parse(Path::new(MANIFEST), &text).unwrap().website.as_deref(), Some(whole));
        }

        let reason = |text: &str| Info::parse(Path::new(MANIFEST), text).unwrap_err().to_string();
        assert!(reason(&INFO.replace("version", "verison")).contains("verison"));
        assert!(reason("name = \"Test\"").contains("format = 1"));
        let broken = reason("format = 1\nname = ");
        assert!(broken.contains("line 2: ") && !broken.contains('\n'), "{broken}");
        assert!(reason(&INFO.replace("1.0", " ")).contains("`version` is empty"));
        let long = INFO.replace("Test", &format!("  A\\tname\\n {}", "x".repeat(5000)));
        let name = Info::parse(Path::new(MANIFEST), &long).unwrap().name;
        assert!(name.starts_with("A name x") && name.len() == 100);
        assert!(matches!(Info::parse(Path::new("p"), "format = 4\nnew = 1"), Err(Error::NewerFormat(_))));
    }

    #[test]
    fn tells_which_version_of_the_game_it_translates() {
        let info = Info::parse(Path::new(MANIFEST), INFO).unwrap();
        assert_eq!(info.edition, Edition::English);
        // The programs that only know the English version still read it.
        assert!(info.to_toml().starts_with("format = 1\n") && !info.to_toml().contains("game_language"));
        assert!(info.check_edition(Edition::English).is_ok());

        let info = Info { edition: Edition::Japanese, ..info };
        let text = info.to_toml();
        assert!(text.starts_with("format = 2\n") && text.contains("game_language = \"japanese\""), "{text}");
        assert_eq!(Info::parse(Path::new(MANIFEST), &text).unwrap(), info);
        assert_eq!(info.file_name(), "steins-gate-fr-from-japanese-1.0.sgpatch");
        let error = info.check_edition(Edition::English).unwrap_err();
        assert!(matches!(error, Error::WrongEdition { wanted: Edition::Japanese, found: Edition::English }));
    }

    #[test]
    fn changes_only_what_is_asked_in_the_manifest() {
        let long = "x".repeat(4000);
        let text = format!(
            "# Ask Mayuri before 1.0.\nformat = 1\nname = \"Test\" # for now\nlanguage = \"fr\"\nversion = \"0.9\"\n\
             authors = [\n  \"A\", # words\n  \"B\",\n]\ndescription = \"\"\"\n{long}\"\"\"\n"
        );
        let old = Info::parse(Path::new(MANIFEST), &text).unwrap();
        assert!(old.description.len() < long.len());
        assert_eq!(Info::rewrite(&text, &old, &old).as_ref(), Some(&text));

        let new = Info { name: "Essai".into(), website: Some("https://example.org".into()), ..old.clone() };
        let changed = Info::rewrite(&text, &old, &new).unwrap();
        let expected = text.replace("\"Test\"", "\"Essai\"") + "website = \"https://example.org\"\n";
        assert_eq!(changed, expected);
        assert_eq!(
            Info::rewrite(&changed, &new, &Info { website: None, ..new.clone() }).unwrap().len() + 32,
            changed.len()
        );
        assert_eq!(Info::rewrite("format = 1\nname = ", &old, &new), None, "nothing is known of a broken one");
    }

    #[test]
    fn finds_translations_in_folders() {
        let folder = Folder::temporary();
        folder.write("one/patch.toml", INFO);
        folder.write("one/text/names.po", "names");
        folder.write("one/text/.git/hidden.po", "");
        folder.write("many/fr/patch.toml", INFO);
        folder.write("many/es/patch.toml", "format = 1");
        folder.write("many/README.md", "");
        folder.write("empty/readme.txt", "");

        let found = find(&folder.path.join("one")).unwrap();
        assert_eq!(names(&found), ["Test"]);
        let files = Files::open(&found[0].0).unwrap();
        assert_eq!(files.list("text", &["po"]).collect::<Vec<_>>(), ["text/names.po"]);
        assert_eq!(files.read("text/names.po").unwrap(), b"names");
        assert_eq!(names(&find(&folder.path.join("many")).unwrap()), ["broken", "Test"]);
        assert!(matches!(find(&folder.path.join("empty")), Err(Error::NotATranslation(_))));
        assert!(matches!(find(&folder.path.join("nothing")), Err(Error::Io { .. })));
    }

    #[test]
    fn finds_translations_in_files() {
        let folder = Folder::temporary();
        let path = folder.path.join("fr.sgpatch");
        zip(
            &path,
            &[
                ("project-main/fr/patch.toml", INFO),
                ("project-main/fr/text\\story\\SG01_01.po", "scene"),
                ("project-main/README.md", ""),
                ("project-main/not-a-patch.toml", ""),
            ],
        );
        let found = find(&path).unwrap();
        assert_eq!(names(&found), ["Test"]);
        let files = Files::open(&found[0].0).unwrap();
        assert_eq!(files.list("text", &["po"]).collect::<Vec<_>>(), ["text/story/SG01_01.po"]);
        assert_eq!(files.read("text/story/SG01_01.po").unwrap(), b"scene");
        assert!(files.read("README.md").is_err());

        folder.write("not.sgpatch", "hello");
        assert!(matches!(find(&folder.path.join("not.sgpatch")), Err(Error::NotATranslation(_))));
        // A download that was cut short.
        let whole = folder.read("fr.sgpatch");
        folder.write("cut.sgpatch", &whole[..whole.len() * 9 / 10]);
        assert!(matches!(find(&folder.path.join("cut.sgpatch")), Err(Error::BadTranslation { .. })));
    }

    #[test]
    fn a_packed_translation_has_what_the_players_need() {
        let folder = Folder::temporary();
        for (path, text) in [
            ("fr/patch.toml", INFO),
            ("fr/text/names.po", "names"),
            ("fr/images/system/A.png", "picture"),
            ("fr/README.md", "hello"),
            ("fr/notes.md", "for us"),
            ("fr/originals/system/A.png", "from the game"),
            ("fr/text/names.po.tmp", "half"),
            ("fr/fr-0.9.sgpatch", ""),
            ("fr/.git/config", ""),
            ("fr/font/LICENSE", "free"),
        ] {
            folder.write(path, text);
        }
        let file = folder.path.join("fr-1.0.sgpatch");
        pack(&folder.path.join("fr"), &file).unwrap();
        let mut zip = open_zip(&file).unwrap();
        let files: Vec<_> = (0..zip.len()).map(|index| entry_name(&zip, index).unwrap()).collect();
        assert_eq!(files, ["patch.toml", "README.md", "font/LICENSE", "images/system/A.png", "text/names.po"]);
        // The pictures are as small as they can be.
        let mut method = |name: &str| zip.by_name(name).unwrap().compression();
        assert_eq!(method("images/system/A.png"), CompressionMethod::Stored);
        assert_eq!(method("text/names.po"), CompressionMethod::Deflated);
        let found = find(&file).unwrap();
        assert_eq!(names(&found), ["Test"]);
        assert_eq!(Files::open(&found[0].0).unwrap().read("text/names.po").unwrap(), b"names");
    }

    #[test]
    fn only_shares_what_stays_in_its_folder() {
        let folder = Folder::temporary();
        let path = folder.path.join("bad.sgpatch");
        let files = [
            ("patch.toml", INFO),
            ("text/names.po", "names"),
            ("../out.po", ""),
            ("text/../../out.po", ""),
            ("/out.po", ""),
            ("..\\out.po", ""),
            ("C:/out.po", ""),
            ("text/a:b.po", ""),
            ("text/run.exe", ""),
            ("desktop.ini", ""),
        ];
        zip(&path, &files);
        let files = Files::open(&find(&path).unwrap()[0].0).unwrap();
        assert_eq!(files.shared().collect::<Vec<_>>(), ["patch.toml", "text/names.po"]);
    }

    #[test]
    fn an_older_patcher_refuses_a_file_with_lines_in_the_videos() {
        let folder = Folder::temporary();
        let manifest = INFO.replace("format = 1", "# Mine.\nformat = 1 # the first");
        folder.write("fr/patch.toml", &manifest);
        let manifest_of = |file: &str| {
            pack(&folder.path.join("fr"), &folder.path.join(file)).unwrap();
            let found = find(&folder.path.join(file)).unwrap().remove(0);
            assert_eq!(found.1.unwrap().name, "Test");
            String::from_utf8(Files::open(&found.0).unwrap().read(MANIFEST).unwrap()).unwrap()
        };
        assert_eq!(manifest_of("a.sgpatch"), manifest);
        folder.write("fr/videos/op.toml", "[[line]]\nfrom = 1\nto = 2\ntext = \"Words\"\n");
        assert_eq!(manifest_of("b.sgpatch"), manifest.replace("format = 1", "format = 3"));
        assert_eq!(folder.read("fr/patch.toml"), manifest.as_bytes(), "the draft stays as it was");
    }
}
