//! The answer of `orgthread zip`: one zip of a folder, so that a chat with a
//! sandbox fetches a whole folder in one go, for example to check it with a
//! script of its own.
//!
//! The zip holds every text file in full. Any other file, such as a picture or
//! a PDF, comes as an empty stand-in with its name, so a check that a file
//! exists still finds it. Closed paths never come in, and never into memory:
//! with Dropbox, a folder that holds a closed path is never zipped as a whole,
//! but split into its folders and files. Names that start with a dot come in
//! only with `all`.
//!
//! Like a mover who packs a house room by room: a room with nothing private
//! goes into one box, and a room with a locked cupboard is packed item by item,
//! around the cupboard.

use crate::list::{Limits, join, named};
use crate::storage::{Entry, Storage, Walked};
use crate::transfer::named_binary;
use crate::write::exit;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, Write};

/// The setting of the largest zip, in MB.
pub use crate::settings::ZIP_MB;

/// At most this many names of stand-ins that are no picture or PDF go into the
/// summary, so that the answer stays short.
pub const NAMED: usize = 25;

/// The largest zip, in bytes: 50 MB unless the settings say otherwise. With
/// Dropbox it is also the largest zip that Dropbox may give for one folder.
pub fn zip_limit() -> Result<u64, String> {
    crate::settings::megabytes(ZIP_MB)
}

/// What to pack, and how.
pub struct Options {
    /// Also the names that start with a dot, and all they hold.
    pub all: bool,
    /// The most bytes of the zip, and of one fetch of the storage.
    pub limit: u64,
    /// True when the storage fetches a folder as one zip, as Dropbox does. Then a
    /// folder that holds a closed path is split, and so is a folder above `limit`.
    /// False when the storage reads one file at a time, as a local folder does.
    pub whole_folders: bool,
}

/// Why a file came as an empty stand-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its name says that it is never text, such as `.png` or `.pdf`.
    NamedBinary,
    /// Its bytes are not text: not UTF-8, or with a NUL sign.
    NotText,
    /// It has more bytes than the limit.
    TooLarge,
    /// The storage did not give it, for example as it changed during the zip.
    NotFetched,
}

impl Why {
    fn words(self) -> &'static str {
        match self {
            Why::NamedBinary => "a picture, a PDF or another file that is never text",
            Why::NotText => "not text",
            Why::TooLarge => "above the limit",
            Why::NotFetched => "could not be fetched",
        }
    }
}

/// A packed folder: the bytes of the zip, and what it holds.
#[derive(Debug)]
pub struct Packed {
    pub zip: Vec<u8>,
    /// The number of files in full.
    pub full: usize,
    /// Each stand-in, by its path from the folder, with the reason.
    pub stand_ins: Vec<(String, Why)>,
}

impl Packed {
    /// The summary for a person or a chat: the counts, then up to `NAMED`
    /// stand-ins that are not a picture or a PDF, as those can surprise.
    /// Closed paths and hidden names are not named, as list does not show them.
    pub fn summary(&self, limit: u64) -> String {
        let count = |why: Why| self.stand_ins.iter().filter(|(_, w)| *w == why).count();
        let plural =
            |n: usize, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
        let mut text = format!(
            "{} bytes, {} in full, {}",
            self.zip.len(),
            plural(self.full, "file", "files"),
            plural(self.stand_ins.len(), "empty stand-in", "empty stand-ins")
        );
        let parts: Vec<String> = [
            Why::NamedBinary,
            Why::NotText,
            Why::TooLarge,
            Why::NotFetched,
        ]
        .into_iter()
        .filter(|why| count(*why) > 0)
        .map(|why| match why {
            Why::TooLarge => format!(
                "{} above the limit of {}",
                count(why),
                crate::transfer::megabytes(limit)
            ),
            _ => format!("{} {}", count(why), why.words()),
        })
        .collect();
        if !parts.is_empty() {
            text.push_str(&format!(" ({})", parts.join(", ")));
        }
        text.push_str(". Closed paths are left out.\n");
        let odd: Vec<&(String, Why)> = self
            .stand_ins
            .iter()
            .filter(|(_, why)| *why != Why::NamedBinary)
            .collect();
        for (path, why) in odd.iter().take(NAMED) {
            text.push_str(&format!("{path}  empty stand-in: {}\n", why.words()));
        }
        if odd.len() > NAMED {
            text.push_str(&format!("and {} more stand-ins\n", odd.len() - NAMED));
        }
        text
    }
}

/// Text as for a write: valid UTF-8 with no NUL sign.
fn is_text(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

/// The time of a zip entry from seconds since 1970-01-01 UTC. A zip has no time
/// zone, so the time stays UTC. A time the zip format cannot hold gives `None`.
fn zip_time(seconds: i64) -> Option<zip::DateTime> {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // The civil date of a day number, after Howard Hinnant's days_from_civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    zip::DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        month as u8,
        day as u8,
        (rest / 3_600) as u8,
        (rest % 3_600 / 60) as u8,
        (rest % 60) as u8,
    )
    .ok()
}

/// The folder part of a path from the packed folder: empty for a file at the top.
fn parent(inside: &str) -> &str {
    inside.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// True when `inside` lies in the folder `folder`, both from the packed folder.
/// The empty folder holds everything.
fn lies_in(inside: &str, folder: &str) -> bool {
    folder.is_empty()
        || (inside.len() > folder.len()
            && inside.as_bytes()[folder.len()] == b'/'
            && inside[..folder.len()].eq_ignore_ascii_case(folder))
}

/// The packing of one folder: what the walk found, and what came in.
struct Packer<'a> {
    storage: &'a dyn Storage,
    /// The packed folder, from the root, and empty for the root.
    path: &'a str,
    keep: &'a dyn Fn(&str, bool) -> bool,
    holds_closed: &'a dyn Fn(&str) -> bool,
    limit: u64,
    /// Each file that the rules let in, by its path from the packed folder.
    files: BTreeMap<String, Entry>,
    /// The files whose bytes are wanted, in lower case, as Dropbox ignores case.
    wanted: BTreeSet<String>,
    /// The bytes that came, by the path as the walk gave it.
    texts: BTreeMap<String, Vec<u8>>,
    /// The stand-ins known from the bytes.
    not_text: BTreeSet<String>,
    /// The path of each wanted file in lower case, to the path of the walk.
    spelled: BTreeMap<String, String>,
}

impl Packer<'_> {
    fn take(&mut self, inside: &str, bytes: &[u8]) {
        let low = inside.to_lowercase();
        if !self.wanted.contains(&low) {
            return;
        }
        let Some(path) = self.spelled.get(&low).cloned() else {
            return;
        };
        if is_text(bytes) {
            self.texts.insert(path, bytes.to_vec());
        } else {
            self.not_text.insert(path);
        }
    }

    /// The size of every file the walk found in `folder`, at any depth.
    fn size_in(&self, folder: &str) -> u64 {
        self.files
            .iter()
            .filter(|(inside, _)| lies_in(inside, folder))
            .map(|(_, e)| e.size.unwrap_or(0))
            .sum()
    }

    fn wanted_in(&self, folder: &str) -> bool {
        self.wanted
            .iter()
            .any(|low| lies_in(low, &folder.to_lowercase()))
    }

    /// Reads each wanted file one at a time, in one walk of the storage.
    fn one_by_one(&mut self) -> io::Result<()> {
        let path = self.path;
        let storage = self.storage;
        let limit = self.limit;
        let keep = self.keep;
        let wanted = self.wanted.clone();
        let only_wanted = |inside: &str, folder: bool| {
            keep(inside, folder) && (folder || wanted.contains(&inside.to_lowercase()))
        };
        let mut came: Vec<(String, Vec<u8>)> = Vec::new();
        storage.texts(path, limit, &only_wanted, &mut |inside, bytes| {
            came.push((inside.to_string(), bytes.to_vec()));
        })?;
        for (inside, bytes) in came {
            self.take(&inside, &bytes);
        }
        Ok(())
    }

    /// Fetches `folder`, from the packed folder, as one zip of the storage when
    /// it holds no closed path and fits the limit. Else each file at its top
    /// comes one at a time, and each folder in it goes the same way again.
    fn by_folder(&mut self, folder: &str) -> io::Result<()> {
        if !self.wanted_in(folder) {
            return Ok(());
        }
        let full = if folder.is_empty() {
            self.path.to_string()
        } else {
            join(self.path, folder)
        };
        if !(self.holds_closed)(&full) && self.size_in(folder) <= self.limit {
            let keep = self.keep;
            let wanted = self.wanted.clone();
            let low = folder.to_lowercase();
            let only_wanted = |inside: &str, is_folder: bool| {
                let from_top = join(folder, inside);
                keep(&from_top, is_folder)
                    && (is_folder || wanted.contains(&join(&low, &inside.to_lowercase())))
            };
            let mut came: Vec<(String, Vec<u8>)> = Vec::new();
            let fetched =
                self.storage
                    .texts(&full, self.limit, &only_wanted, &mut |inside, bytes| {
                        came.push((join(folder, inside), bytes.to_vec()));
                    });
            match fetched {
                Ok(_) => {
                    for (inside, bytes) in came {
                        self.take(&inside, &bytes);
                    }
                    return Ok(());
                }
                // Dropbox counts the files the walk left out too: split it.
                Err(e) if e.kind() == ErrorKind::FileTooLarge => {}
                Err(e) => return Err(e),
            }
        }
        let low = folder.to_lowercase();
        let top: Vec<String> = self
            .files
            .keys()
            .filter(|inside| parent(&inside.to_lowercase()) == low)
            .filter(|inside| self.wanted.contains(&inside.to_lowercase()))
            .cloned()
            .collect();
        for inside in top {
            if let Some(bytes) = self.storage.read(&join(self.path, &inside))? {
                self.take(&inside, &bytes);
            }
        }
        let mut folders = BTreeSet::new();
        for inside in self.files.keys() {
            if lies_in(inside, folder) {
                let rest = if folder.is_empty() {
                    inside.as_str()
                } else {
                    &inside[folder.len() + 1..]
                };
                if let Some((first, _)) = rest.split_once('/') {
                    folders.insert(join(folder, first).to_lowercase());
                }
            }
        }
        for sub in folders {
            // The spelling of the walk, for the paths of the zip.
            let spelled = self
                .files
                .keys()
                .find(|inside| lies_in(inside, &sub))
                .map(|inside| inside[..sub.len()].to_string())
                .unwrap_or(sub);
            self.by_folder(&spelled)?;
        }
        Ok(())
    }
}

/// Packs the folder `path`, from the root and empty for the root. `limits` are
/// the limits of this door. `holds_closed` says if a folder from the root holds a
/// closed path. The error is an exit code and the reason.
pub fn pack(
    storage: &dyn Storage,
    path: &str,
    options: &Options,
    limits: Limits,
    holds_closed: &dyn Fn(&str) -> bool,
) -> Result<Packed, (i32, String)> {
    if let Err(reason) = limits(named(path), false) {
        return Err((exit::USAGE, reason));
    }
    let all = options.all;
    let keep = |inside: &str, _folder: bool| {
        if !all && inside.split('/').any(|part| part.starts_with('.')) {
            return false;
        }
        limits(&join(path, inside), false).is_ok()
    };
    let mut files = BTreeMap::new();
    let walked = storage.files(path, &keep, &mut |inside, entry| {
        files.insert(inside.to_string(), entry.clone());
    });
    let failed = |e: io::Error| (exit::FAILED, format!("could not walk {}: {e}", named(path)));
    match walked.map_err(failed)? {
        Walked::Done => {}
        Walked::Missing => {
            return Err((exit::MISSING, format!("there is no folder {}", named(path))));
        }
        Walked::NotFolder => {
            return Err((
                exit::USAGE,
                format!("{} is a file, and zip needs a folder", named(path)),
            ));
        }
    }
    let empty = empty_folders(storage, path, &keep, &files)
        .map_err(|e| (exit::FAILED, format!("could not walk {}: {e}", named(path))))?;
    let mut stand_ins: BTreeMap<String, Why> = BTreeMap::new();
    let mut wanted = BTreeSet::new();
    let mut spelled = BTreeMap::new();
    for (inside, entry) in &files {
        if named_binary(inside) {
            stand_ins.insert(inside.clone(), Why::NamedBinary);
        } else if entry.size.unwrap_or(0) > options.limit {
            stand_ins.insert(inside.clone(), Why::TooLarge);
        } else {
            wanted.insert(inside.to_lowercase());
            spelled.insert(inside.to_lowercase(), inside.clone());
        }
    }
    let mut packer = Packer {
        storage,
        path,
        keep: &keep,
        holds_closed,
        limit: options.limit,
        files,
        wanted,
        texts: BTreeMap::new(),
        not_text: BTreeSet::new(),
        spelled,
    };
    let fetched = if options.whole_folders {
        packer.by_folder("")
    } else {
        packer.one_by_one()
    };
    fetched.map_err(|e| {
        (
            exit::FAILED,
            format!("could not fetch {}: {e}", named(path)),
        )
    })?;
    for inside in packer.files.keys() {
        if stand_ins.contains_key(inside) || packer.texts.contains_key(inside) {
            continue;
        }
        let why = if packer.not_text.contains(inside) {
            Why::NotText
        } else {
            Why::NotFetched
        };
        stand_ins.insert(inside.clone(), why);
    }
    let zip = write_zip(path, &packer.files, &packer.texts, &empty, options.limit)?;
    Ok(Packed {
        zip,
        full: packer.texts.len(),
        stand_ins: stand_ins.into_iter().collect(),
    })
}

/// The folders under `path` that hold no file the walk kept, at any depth, and
/// no such folder either: the deepest empty ones. A zip holds only files, so
/// without an entry of its own an empty folder would be missing after unzip,
/// as `/org/.backup` was on 2026-12-06. A folder entry makes its parents too.
/// A storage that cannot list names gives none.
fn empty_folders(
    storage: &dyn Storage,
    path: &str,
    keep: &dyn Fn(&str, bool) -> bool,
    files: &BTreeMap<String, Entry>,
) -> io::Result<BTreeSet<String>> {
    let mut folders = BTreeSet::new();
    let walked = storage.names(path, keep, &mut |inside, is_dir| {
        if is_dir {
            folders.insert(inside.to_string());
        }
    });
    match walked {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::Unsupported => return Ok(BTreeSet::new()),
        Err(e) => return Err(e),
    }
    let holds_file = |folder: &str| files.keys().any(|f| lies_in(f, folder));
    let holds_folder = |folder: &str| folders.iter().any(|f| lies_in(f, folder));
    Ok(folders
        .iter()
        .filter(|f| !holds_file(f) && !holds_folder(f))
        .cloned()
        .collect())
}

/// The zip itself, in memory. Each path starts with the name of the packed
/// folder, as a zip of Dropbox does, so unzip makes that folder: `org/a.md`.
/// The root has no name, so its files sit at the top.
fn write_zip(
    path: &str,
    files: &BTreeMap<String, Entry>,
    texts: &BTreeMap<String, Vec<u8>>,
    empty: &BTreeSet<String>,
    limit: u64,
) -> Result<Vec<u8>, (i32, String)> {
    let top = path.rsplit('/').next().unwrap_or(path);
    let broken = |e: zip::result::ZipError| (exit::FAILED, format!("could not make the zip: {e}"));
    let too_large = || {
        (
            exit::USAGE,
            format!(
                "the zip of {} grew past the limit of {}. Zip a smaller folder, or raise {ZIP_MB}.",
                named(path),
                crate::transfer::megabytes(limit)
            ),
        )
    };
    let mut writer = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for (inside, entry) in files {
        let mut options = zip::write::SimpleFileOptions::default();
        if let Some(time) = entry.modified.and_then(zip_time) {
            options = options.last_modified_time(time);
        }
        let name = join(top, inside);
        match texts.get(inside) {
            Some(bytes) => {
                let options = options.compression_method(zip::CompressionMethod::Deflated);
                writer.start_file(name, options).map_err(broken)?;
                writer
                    .write_all(bytes)
                    .map_err(|e| (exit::FAILED, format!("could not make the zip: {e}")))?;
            }
            None => {
                let options = options.compression_method(zip::CompressionMethod::Stored);
                writer.start_file(name, options).map_err(broken)?;
            }
        }
        if writer.get_ref().map_or(0, |c| c.get_ref().len()) as u64 > limit {
            return Err(too_large());
        }
    }
    for inside in empty {
        let options = zip::write::SimpleFileOptions::default();
        writer
            .add_directory(format!("{}/", join(top, inside)), options)
            .map_err(broken)?;
    }
    let zip = writer.finish().map_err(broken)?.into_inner();
    if zip.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(zip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zip_time_is_the_utc_date_and_time() {
        // 2026-12-06 09:45:58 UTC.
        let time = zip_time(1_796_550_358).unwrap();
        assert_eq!((time.year(), time.month(), time.day()), (2026, 12, 6));
        assert_eq!((time.hour(), time.minute()), (9, 45));
        // 2024-02-29, a leap day.
        let time = zip_time(1_709_164_800).unwrap();
        assert_eq!((time.year(), time.month(), time.day()), (2024, 2, 29));
        // Before 1980 the zip format has no time.
        assert!(zip_time(0).is_none());
    }

    #[test]
    fn a_folder_holds_only_what_lies_in_it() {
        assert!(lies_in("a/b.md", "a"));
        assert!(lies_in("A/b.md", "a"));
        assert!(lies_in("a/b/c.md", "a/b"));
        assert!(!lies_in("ab/c.md", "a"));
        assert!(!lies_in("a", "a"));
        assert!(lies_in("a.md", ""));
    }

    #[test]
    fn text_is_utf8_with_no_nul() {
        assert!(is_text("Grüße\n".as_bytes()));
        assert!(is_text(b""));
        assert!(!is_text(b"a\0b"));
        assert!(!is_text(&[0xff, 0xfe]));
    }

    #[test]
    fn the_summary_names_only_the_stand_ins_that_can_surprise() {
        let packed = Packed {
            zip: vec![0; 10],
            full: 2,
            stand_ins: vec![
                ("p/a.png".into(), Why::NamedBinary),
                ("big.md".into(), Why::TooLarge),
                ("odd.txt".into(), Why::NotText),
            ],
        };
        let text = packed.summary(50_000_000);
        assert!(text.starts_with(
            "10 bytes, 2 files in full, 3 empty stand-ins (1 a picture, a PDF or another file that is never text, 1 not text, 1 above the limit of 50 MB). Closed paths are left out.\n"
        ), "{text}");
        assert!(text.contains("big.md  empty stand-in: above the limit\n"));
        assert!(text.contains("odd.txt  empty stand-in: not text\n"));
        assert!(!text.contains("p/a.png"));
    }

    #[test]
    fn the_summary_names_at_most_25_stand_ins() {
        let stand_ins = (0..30)
            .map(|i| (format!("f{i:02}.txt"), Why::NotText))
            .collect();
        let packed = Packed {
            zip: Vec::new(),
            full: 0,
            stand_ins,
        };
        let text = packed.summary(50_000_000);
        assert!(text.contains("f24.txt"));
        assert!(!text.contains("f25.txt"));
        assert!(text.ends_with("and 5 more stand-ins\n"), "{text}");
    }
}
