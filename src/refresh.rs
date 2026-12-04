//! The refresh: it brings the catalog rows and the vectors in line with the
//! files. The live loop calls it with the files that changed, and the night
//! run, the start and `orgthread catalog` call it for a full compare.
//!
//! The limits hold at both ends. Here, at the build: a path gets a row and
//! vectors only while it is open to read for this door and not left out by the
//! catalog rules, so a closed path never reaches the embedder. `prune` removes
//! what the limits now close. The search checks each hit again.

use crate::catalog::{self, Row, Rules};
use crate::embed::{Embedder, embed_all};
use crate::fingerprint::fingerprint;
use crate::live::Change;
use crate::log;
use crate::pieces::{self, Piece};
use crate::storage::{Entry, Expect, Storage, Walked};
use crate::store::{Store, key};
use crate::write::{self, Outcome};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The test of the limits of the door: true when a path from the root is open
/// to read, or with `true` as the second value, to write.
pub type Open<'a> = &'a dyn Fn(&str, bool) -> bool;

/// Who the log names for a write of the plain copy.
const WHO: &str = "orgthread (catalog)";

/// The path from the root of a path from the catalog folder.
pub fn join(folder: &str, inside: &str) -> String {
    match (folder.is_empty(), inside.is_empty()) {
        (true, _) => inside.to_string(),
        (_, true) => folder.to_string(),
        _ => format!("{folder}/{inside}"),
    }
}

/// True when a path from the catalog folder may have a row and vectors: the
/// catalog rules keep it, and the limits of the door open it to read.
pub fn admits(folder: &str, rules: &Rules, open: Open, inside: &str) -> bool {
    !rules.skipped(inside) && open(&join(folder, inside), false)
}

/// Removes the rows and vectors of every path that the limits or the rules
/// close now. It runs at each start, before the door answers, so no hidden
/// copy stays. It needs no storage, so it works also with no network.
pub fn prune(store: &Store, folder: &str, rules: &Rules, open: Open) -> Result<usize, String> {
    let mut removed = 0;
    for path in store.paths()? {
        if !admits(folder, rules, open, &path) {
            store.remove(&path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// The counts of one refresh, for its one line of report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Files read again, as new or changed.
    pub read: usize,
    /// Paths whose rows went, as gone or closed.
    pub removed: usize,
    /// New vectors made by the embedder.
    pub embedded: usize,
    /// Files whose vectors failed: the next full compare tries again.
    pub failed: usize,
    /// The plain copy: `None` when the settings name none, else true when
    /// it was written and false when it was still the same.
    pub copied: Option<bool>,
}

impl Counts {
    pub fn line(&self) -> String {
        format!(
            "read={} removed={} vectors={} failed={} copy={}",
            self.read,
            self.removed,
            self.embedded,
            self.failed,
            match self.copied {
                None => "none",
                Some(true) => "written",
                Some(false) => "same",
            }
        )
    }
}

/// Everything a refresh works with.
pub struct Refresh<'a> {
    pub storage: &'a dyn Storage,
    pub store: &'a Store,
    /// The folder of the catalog, from the root, empty for the root itself.
    pub folder: String,
    pub rules: Rules,
    pub open: Open<'a>,
    /// With none, the rows are kept up to date but no vector is made.
    pub embedder: Option<&'a dyn Embedder>,
    /// The plain copy of the catalog, from the root, if any.
    pub copy: Option<String>,
    /// The log of writes, for the line of the plain copy.
    pub log: Option<PathBuf>,
}

impl Refresh<'_> {
    /// The path from the root of a path from the catalog folder.
    pub fn full(&self, inside: &str) -> String {
        join(&self.folder, inside)
    }

    /// True when a path from the catalog folder may have a row and vectors.
    pub fn admits(&self, inside: &str) -> bool {
        admits(&self.folder, &self.rules, self.open, inside)
    }

    pub fn prune(&self) -> Result<usize, String> {
        prune(self.store, &self.folder, &self.rules, self.open)
    }

    /// The full compare: lists every file, reads the new and the changed ones,
    /// and removes the rows of the files that are gone. A folder that the rules
    /// or the limits close is never entered.
    pub fn full_compare(&self, built: &str) -> Result<Counts, String> {
        let keep = |inside: &str, folder: bool| {
            if folder {
                !self.rules.skipped_folder(inside) && (self.open)(&self.full(inside), false)
            } else {
                self.admits(inside)
            }
        };
        let mut listed: BTreeMap<String, Entry> = BTreeMap::new();
        let walked = self
            .storage
            .files(&self.folder, &keep, &mut |inside, entry| {
                listed.insert(inside.to_string(), entry.clone());
            })
            .map_err(|e| format!("could not list the catalog folder: {e}"))?;
        if walked != Walked::Done {
            return Err(format!(
                "the catalog folder /{} is not a folder that exists",
                self.folder
            ));
        }
        let mut counts = Counts {
            removed: self.prune()?,
            ..Counts::default()
        };
        for path in self.store.known()?.keys() {
            if !listed.contains_key(path) {
                self.store.remove(path)?;
                counts.removed += 1;
            }
        }
        for (path, entry) in &listed {
            self.update(path, entry, &mut counts)?;
        }
        self.after(built, &mut counts)?;
        if counts.failed == 0 {
            self.swap_model()?;
        }
        Ok(counts)
    }

    /// The changes the live loop saw, each one after its quiet wait.
    pub fn apply(&self, changes: &[Change], built: &str) -> Result<Counts, String> {
        let mut counts = Counts::default();
        let known = self.store.known()?;
        for change in changes {
            match change {
                Change::File(path, entry) if self.admits(path) => {
                    self.update(path, entry, &mut counts)?;
                }
                Change::File(path, _) | Change::Gone(path) => {
                    // Dropbox may name a gone path in other capitals.
                    let lower = path.to_lowercase();
                    let below = format!("{lower}/");
                    for old in known.keys() {
                        let old_lower = old.to_lowercase();
                        if old_lower == lower || old_lower.starts_with(&below) {
                            self.store.remove(old)?;
                            counts.removed += 1;
                        }
                    }
                }
            }
        }
        self.after(built, &mut counts)?;
        Ok(counts)
    }

    /// One file: read it again only when it is new, its text changed, or its
    /// vectors of the model are not complete. An unchanged file costs nothing.
    fn update(&self, path: &str, entry: &Entry, counts: &mut Counts) -> Result<(), String> {
        let modified = catalog::minute_utc(entry.modified.unwrap_or_default());
        let size = entry.size.unwrap_or_default();
        let known = self.store.known_one(path)?;
        let model = self.embedder.map(|e| e.model().to_string());
        let vectors_due = |embedded: &Option<String>| model.is_some() && *embedded != model;
        if let Some(k) = &known {
            let same_text = match &entry.hash {
                Some(hash) => *hash == k.hash,
                None => k.row.bytes == size && k.row.modified == modified,
            };
            if same_text && !vectors_due(&k.embedded) {
                if k.row.bytes != size || k.row.modified != modified {
                    self.store.touch(path, &modified, size)?;
                }
                return Ok(());
            }
        }
        let full = self.full(path);
        let bytes = match self.storage.read(&full) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                self.store.remove(path)?;
                counts.removed += 1;
                return Ok(());
            }
            Err(e) => return Err(format!("could not read /{full}: {e}")),
        };
        let hash = fingerprint(&bytes);
        if known
            .as_ref()
            .is_some_and(|k| k.hash == hash && !vectors_due(&k.embedded))
        {
            self.store.touch(path, &modified, bytes.len() as u64)?;
            return Ok(());
        }
        counts.read += 1;
        let text = String::from_utf8_lossy(&bytes);
        let row = Row::new(
            path,
            catalog::parse(path, &text),
            &modified,
            bytes.len() as u64,
        );
        self.store.put_file(&row, &hash)?;
        let index_text = self.rules.is_index(path).then_some(text.as_ref());
        self.store.put_index_text(path, index_text)?;
        if let Some(embedder) = self.embedder {
            match self.embed(path, &text, &row.title, embedder) {
                Ok(made) => counts.embedded += made,
                Err(e) => {
                    counts.failed += 1;
                    eprintln!("orgthread: no vectors for /{full} this time: {e}");
                }
            }
        }
        Ok(())
    }

    /// The pieces of one file with their vectors. A piece whose fingerprint the
    /// store knows keeps its vector: only new text goes to the embedder.
    fn embed(
        &self,
        path: &str,
        text: &str,
        title: &str,
        embedder: &dyn Embedder,
    ) -> Result<usize, String> {
        let model = embedder.model();
        let pieces: Vec<Piece> = pieces::split(path, text, title);
        let inputs: Vec<String> = pieces.iter().map(|p| p.input(title)).collect();
        let prints: Vec<String> = inputs.iter().map(|i| pieces::fingerprint(i)).collect();
        let mut vectors = self.store.vectors_for(model, &prints)?;
        let missing: Vec<usize> = (0..pieces.len())
            .filter(|i| !vectors.contains_key(&prints[*i]))
            .collect();
        let texts: Vec<String> = missing.iter().map(|i| inputs[*i].clone()).collect();
        let made = embed_all(embedder, &texts).map_err(|e| e.to_string())?;
        for (i, vector) in missing.iter().zip(made) {
            vectors.insert(prints[*i].clone(), vector);
        }
        let rows: Vec<(Piece, String, Vec<f32>)> = pieces
            .into_iter()
            .zip(prints)
            .filter_map(|(piece, print)| {
                let vector = vectors.get(&print)?.clone();
                Some((piece, print, vector))
            })
            .collect();
        self.store.put_pieces(path, model, &rows, true)?;
        if self.store.meta(key::MODEL).is_none() {
            self.store.set_meta(key::MODEL, model)?;
        }
        Ok(missing.len())
    }

    /// After a full compare with no failure, a new model takes over from the
    /// old one: its vectors are complete now. The old vectors go.
    fn swap_model(&self) -> Result<(), String> {
        let Some(embedder) = self.embedder else {
            return Ok(());
        };
        let model = embedder.model();
        if self.store.meta(key::MODEL).as_deref() != Some(model) {
            self.store.set_meta(key::MODEL, model)?;
        }
        self.store.keep_only(model)
    }

    /// The summaries from the index files, and the plain copy when a row changed.
    fn after(&self, built: &str, counts: &mut Counts) -> Result<(), String> {
        let rows = self.store.rows()?;
        let paths = rows.iter().map(|r| r.path.clone()).collect();
        let found = catalog::summaries(&self.store.index_texts()?, &paths);
        self.store.set_summaries(&found)?;
        let Some(copy) = &self.copy else {
            return Ok(());
        };
        counts.copied = Some(false);
        let rows = self.store.rows()?;
        let body: String = rows.iter().map(|r| r.line() + "\n").collect();
        let print = fingerprint(body.as_bytes());
        if self.store.meta(key::COPY).as_deref() == Some(print.as_str()) {
            return Ok(());
        }
        self.write_copy(copy, &catalog::file_text(built, &rows))?;
        self.store.set_meta(key::COPY, &print)?;
        counts.copied = Some(true);
        Ok(())
    }

    /// Writes the plain copy with the rules of write: the lock, the fingerprint
    /// check, the read-back and one log line.
    fn write_copy(&self, copy: &str, text: &str) -> Result<(), String> {
        if !(self.open)(copy, true) {
            return Err(format!("/{copy} is closed or read only for this door"));
        }
        if let Some((parent, _)) = copy.rsplit_once('/')
            && !self.storage.exists(parent).unwrap_or(false)
        {
            return Err(format!(
                "the folder /{parent} of the catalog copy does not exist"
            ));
        }
        let expect = match self.storage.read(copy) {
            Ok(Some(old)) => Expect::Fingerprint(fingerprint(&old)),
            Ok(None) => Expect::Absent,
            Err(e) => return Err(format!("could not read /{copy}: {e}")),
        };
        let now = log::utc_now();
        let lock = format!("{WHO} {now} pid {}", std::process::id());
        let report = write::write(self.storage, copy, &expect, text.as_bytes(), &lock);
        let (before, after, size) = match &report.outcome {
            Outcome::Written { old, new, size, .. } => (
                old.clone().unwrap_or_default(),
                new.clone(),
                size.to_string(),
            ),
            _ => Default::default(),
        };
        if let Some(log_file) = &self.log {
            let line = log::line(&[
                &now,
                report.outcome.word(),
                copy,
                WHO,
                &before,
                &after,
                &size,
            ]);
            if let Err(e) = log::append(log_file, &line) {
                eprintln!(
                    "orgthread: the log line failed, {}: {e}",
                    log_file.display()
                );
            }
        }
        match report.outcome {
            Outcome::Written { .. } => Ok(()),
            other => Err(format!(
                "the catalog copy /{copy} was not written: {}",
                other.word()
            )),
        }
    }
}
