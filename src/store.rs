//! The SQLite file of search by meaning, in `state/` beside the program, mode
//! 600, outside the notes. It is a copy: delete it, and the next refresh makes
//! it again from the files.
//!
//! Four tables:
//! - `files`: one row of the catalog per note, with the fingerprint of the text
//!   it was made from, and the model whose vectors of that text are complete.
//! - `pieces`: the paragraphs, each with its heading, its text, its fingerprint,
//!   the model, the number of dimensions, and its vector as a BLOB of 4-byte
//!   numbers.
//! - `index_texts`: the text of each index file, for the summaries.
//! - `meta`: small values, such as the model that answers and the time of the
//!   vectors.
//!
//! A search compares the question with every vector of the model in Rust, with
//! a dot product, as all vectors have length 1. A folder narrows it with SQL.

use crate::catalog::Row;
use crate::embed::{dot, from_bytes, to_bytes};
use crate::pieces::Piece;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Duration;

/// The keys of `meta`.
pub mod key {
    /// The model whose vectors answer a question.
    pub const MODEL: &str = "model";
    /// Seconds since 1970 UTC: every change seen before it is in the vectors.
    pub const AS_OF: &str = "as_of";
    /// The bookmark of the Dropbox long poll.
    pub const CURSOR: &str = "cursor";
    /// The day of the last full compare, in the zone of TZ: YYYY-MM-DD.
    pub const LAST_FULL: &str = "last_full";
    /// The fingerprint of the rows of the last plain copy written.
    pub const COPY: &str = "copy";
    /// Seconds since 1970 UTC: the end of the last finished check of the
    /// catalog, a turn of the live loop or a full compare. The tool `catalog`
    /// shows it. Older versions ignore it.
    pub const CHECKED: &str = "checked";
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    tags TEXT NOT NULL,
    date TEXT,
    modified TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    headings TEXT NOT NULL,
    links TEXT NOT NULL,
    summary TEXT,
    hash TEXT NOT NULL,
    embedded TEXT,
    embedded_at INTEGER
);
CREATE TABLE IF NOT EXISTS pieces (
    path TEXT NOT NULL,
    heading TEXT NOT NULL,
    text TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    vector BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS pieces_of_a_file ON pieces (path, model);
CREATE INDEX IF NOT EXISTS pieces_by_fingerprint ON pieces (fingerprint, model);
CREATE TABLE IF NOT EXISTS index_texts (path TEXT PRIMARY KEY, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// The SQL test for a path that is `?1` or lies inside it.
const AT_OR_BELOW: &str = "(path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/')";

/// What the store knows of one file, to decide whether to read it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub row: Row,
    /// The fingerprint of the text the row and the pieces were made from.
    pub hash: String,
    /// The model whose vectors of this text are complete, if any.
    pub embedded: Option<String>,
    /// When those vectors were complete, in seconds since 1970 UTC. `None`
    /// also for vectors made before this was kept.
    pub embedded_at: Option<i64>,
}

/// One piece found by a search.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: String,
    pub heading: String,
    pub text: String,
    /// The cosine: 1 is the same meaning, 0 nothing in common.
    pub score: f32,
}

pub struct Store {
    db: Connection,
}

/// The columns of `files` that make a `Known`, in the order of `known_of`.
const KNOWN: &str = "path, title, tags, date, modified, bytes, headings, links, summary, hash, \
     embedded, embedded_at";

fn known_of(r: &rusqlite::Row) -> rusqlite::Result<Known> {
    let row = Row {
        path: r.get(0)?,
        title: r.get(1)?,
        tags: list_of(&r.get::<_, String>(2)?),
        date: r.get(3)?,
        modified: r.get(4)?,
        bytes: r.get::<_, i64>(5)? as u64,
        headings: list_of(&r.get::<_, String>(6)?),
        links: list_of(&r.get::<_, String>(7)?),
        summary: r.get(8)?,
    };
    Ok(Known {
        row,
        hash: r.get(9)?,
        embedded: r.get(10)?,
        embedded_at: r.get(11)?,
    })
}

fn wrong(e: rusqlite::Error) -> String {
    format!("the SQLite file failed: {e}")
}

fn list_text(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_string())
}

fn list_of(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

/// A file made by 0.3.8 has no column `embedded_at`: it gets one, empty. The
/// column is new in 0.3.9, and 0.3.8 still works with it, as it names its
/// columns in each query.
fn add_embedded_at(db: &Connection) -> Result<(), String> {
    let has = db.prepare("SELECT embedded_at FROM files LIMIT 0").is_ok();
    if !has {
        db.execute_batch("ALTER TABLE files ADD COLUMN embedded_at INTEGER")
            .map_err(wrong)?;
    }
    Ok(())
}

impl Store {
    /// Opens the file, and makes it with mode 600 in a folder with mode 700 when
    /// it is not there. WAL mode lets a search read while the loop writes.
    pub fn open(file: &Path) -> Result<Store, String> {
        if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty()) {
            crate::log::private_dir(folder)
                .map_err(|e| format!("could not make {}: {e}", folder.display()))?;
        }
        let mut new = std::fs::OpenOptions::new();
        new.write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            new.mode(0o600);
        }
        new.open(file)
            .map_err(|e| format!("could not open {}: {e}", file.display()))?;
        let db = Connection::open(file).map_err(wrong)?;
        db.busy_timeout(Duration::from_secs(10)).map_err(wrong)?;
        db.pragma_update(None, "journal_mode", "WAL")
            .map_err(wrong)?;
        db.execute_batch(SCHEMA).map_err(wrong)?;
        add_embedded_at(&db)?;
        Ok(Store { db })
    }

    pub fn meta(&self, key: &str) -> Option<String> {
        self.db
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(wrong)
    }

    /// Every file the store knows, by path.
    pub fn known(&self) -> Result<BTreeMap<String, Known>, String> {
        let mut query = self
            .db
            .prepare(&format!("SELECT {KNOWN} FROM files"))
            .map_err(wrong)?;
        let rows = query.query_map([], known_of).map_err(wrong)?;
        let mut out = BTreeMap::new();
        for known in rows {
            let known = known.map_err(wrong)?;
            out.insert(known.row.path.clone(), known);
        }
        Ok(out)
    }

    /// What the store knows of one file, if anything.
    pub fn known_one(&self, path: &str) -> Result<Option<Known>, String> {
        self.db
            .query_row(
                &format!("SELECT {KNOWN} FROM files WHERE path = ?1"),
                [path],
                known_of,
            )
            .optional()
            .map_err(wrong)
    }

    /// The rows of the catalog, sorted by path.
    pub fn rows(&self) -> Result<Vec<Row>, String> {
        Ok(self.known()?.into_values().map(|k| k.row).collect())
    }

    /// Keeps the row of a file read now. Its summary stays until the next
    /// `set_summaries`. A new text has no complete vectors yet.
    pub fn put_file(&self, row: &Row, hash: &str) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO files (path, title, tags, date, modified, bytes, headings, links,
                                    summary, hash, embedded)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, NULL)
                 ON CONFLICT (path) DO UPDATE SET
                    title = excluded.title, tags = excluded.tags, date = excluded.date,
                    modified = excluded.modified, bytes = excluded.bytes,
                    headings = excluded.headings, links = excluded.links,
                    embedded = CASE WHEN files.hash = excluded.hash THEN files.embedded END,
                    embedded_at = CASE WHEN files.hash = excluded.hash
                                       THEN files.embedded_at END,
                    hash = excluded.hash",
                params![
                    row.path,
                    row.title,
                    list_text(&row.tags),
                    row.date,
                    row.modified,
                    row.bytes as i64,
                    list_text(&row.headings),
                    list_text(&row.links),
                    hash,
                ],
            )
            .map(|_| ())
            .map_err(wrong)
    }

    /// A new change time and size for a file whose text is the same.
    pub fn touch(&self, path: &str, modified: &str, bytes: u64) -> Result<(), String> {
        self.db
            .execute(
                "UPDATE files SET modified = ?2, bytes = ?3 WHERE path = ?1",
                params![path, modified, bytes as i64],
            )
            .map(|_| ())
            .map_err(wrong)
    }

    /// The summary of each row: the one in `found`, or none.
    pub fn set_summaries(&self, found: &HashMap<String, String>) -> Result<(), String> {
        let tx = self.db.unchecked_transaction().map_err(wrong)?;
        let paths: Vec<(String, Option<String>)> = {
            let mut query = tx
                .prepare("SELECT path, summary FROM files")
                .map_err(wrong)?;
            query
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(wrong)?
                .collect::<Result<_, _>>()
                .map_err(wrong)?
        };
        for (path, old) in paths {
            let new = found.get(&path).cloned();
            if new != old {
                tx.execute(
                    "UPDATE files SET summary = ?2 WHERE path = ?1",
                    params![path, new],
                )
                .map_err(wrong)?;
            }
        }
        tx.commit().map_err(wrong)
    }

    /// Removes the rows, pieces and index texts of a path and of all below it,
    /// so a folder that is gone takes its files with it.
    pub fn remove(&self, path: &str) -> Result<(), String> {
        let tx = self.db.unchecked_transaction().map_err(wrong)?;
        for table in ["files", "pieces", "index_texts"] {
            tx.execute(&format!("DELETE FROM {table} WHERE {AT_OR_BELOW}"), [path])
                .map_err(wrong)?;
        }
        tx.commit().map_err(wrong)
    }

    /// Every path that has a row, a piece or an index text.
    pub fn paths(&self) -> Result<Vec<String>, String> {
        let mut query = self
            .db
            .prepare(
                "SELECT path FROM files UNION SELECT path FROM pieces
                 UNION SELECT path FROM index_texts",
            )
            .map_err(wrong)?;
        let paths = query
            .query_map([], |r| r.get(0))
            .map_err(wrong)?
            .collect::<Result<_, _>>()
            .map_err(wrong)?;
        Ok(paths)
    }

    pub fn put_index_text(&self, path: &str, text: Option<&str>) -> Result<(), String> {
        let done = match text {
            Some(text) => self.db.execute(
                "INSERT INTO index_texts (path, text) VALUES (?1, ?2)
                 ON CONFLICT (path) DO UPDATE SET text = excluded.text",
                params![path, text],
            ),
            None => self
                .db
                .execute("DELETE FROM index_texts WHERE path = ?1", [path]),
        };
        done.map(|_| ()).map_err(wrong)
    }

    pub fn index_texts(&self) -> Result<BTreeMap<String, String>, String> {
        let mut query = self
            .db
            .prepare("SELECT path, text FROM index_texts")
            .map_err(wrong)?;
        let texts = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(wrong)?
            .collect::<Result<_, _>>()
            .map_err(wrong)?;
        Ok(texts)
    }

    /// The vectors of `model` that the store has for these fingerprints, from any
    /// file: a moved or copied note costs no new vector.
    pub fn vectors_for(
        &self,
        model: &str,
        fingerprints: &[String],
    ) -> Result<HashMap<String, Vec<f32>>, String> {
        let mut query = self
            .db
            .prepare("SELECT vector FROM pieces WHERE fingerprint = ?1 AND model = ?2 LIMIT 1")
            .map_err(wrong)?;
        let mut out = HashMap::new();
        for print in fingerprints {
            let found: Option<Vec<u8>> = query
                .query_row(params![print, model], |r| r.get(0))
                .optional()
                .map_err(wrong)?;
            if let Some(vector) = found.and_then(|b| from_bytes(&b)) {
                out.insert(print.clone(), vector);
            }
        }
        Ok(out)
    }

    /// The pieces of `model` of one file, in place of those it had. With
    /// `complete`, its vectors of this text are complete.
    pub fn put_pieces(
        &self,
        path: &str,
        model: &str,
        pieces: &[(Piece, String, Vec<f32>)],
        complete: bool,
    ) -> Result<(), String> {
        let tx = self.db.unchecked_transaction().map_err(wrong)?;
        tx.execute(
            "DELETE FROM pieces WHERE path = ?1 AND model = ?2",
            params![path, model],
        )
        .map_err(wrong)?;
        for (piece, print, vector) in pieces {
            tx.execute(
                "INSERT INTO pieces (path, heading, text, fingerprint, model, dimensions, vector)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    path,
                    piece.heading,
                    piece.text,
                    print,
                    model,
                    vector.len() as i64,
                    to_bytes(vector)
                ],
            )
            .map_err(wrong)?;
        }
        let embedded = complete.then_some(model);
        let at = complete.then(|| jiff::Timestamp::now().as_second());
        tx.execute(
            "UPDATE files SET embedded = ?2, embedded_at = ?3 WHERE path = ?1",
            params![path, embedded, at],
        )
        .map_err(wrong)?;
        tx.commit().map_err(wrong)
    }

    /// Removes every vector of another model than `model`.
    pub fn keep_only(&self, model: &str) -> Result<(), String> {
        self.db
            .execute("DELETE FROM pieces WHERE model != ?1", [model])
            .map(|_| ())
            .map_err(wrong)
    }

    /// How many pieces of `model` the store holds.
    pub fn count(&self, model: &str) -> Result<u64, String> {
        self.db
            .query_row(
                "SELECT count(*) FROM pieces WHERE model = ?1",
                [model],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n as u64)
            .map_err(wrong)
    }

    /// The pieces of `model` closest to `question`, best first, at most `most`.
    /// With `folder`, only the pieces of the files at or below it.
    pub fn nearest(
        &self,
        model: &str,
        folder: Option<&str>,
        question: &[f32],
        most: usize,
    ) -> Result<Vec<Hit>, String> {
        let mut sql = String::from(
            "SELECT path, heading, text, vector FROM pieces WHERE model = ?2 AND dimensions = ?3",
        );
        if folder.is_some() {
            sql.push_str(&format!(" AND {AT_OR_BELOW}"));
        }
        let mut query = self.db.prepare(&sql).map_err(wrong)?;
        let dims = question.len() as i64;
        let found = query
            .query_map(params![folder.unwrap_or(""), model, dims], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Vec<u8>>(3)?,
                ))
            })
            .map_err(wrong)?;
        let mut hits = Vec::new();
        for item in found {
            let (path, heading, text, bytes) = item.map_err(wrong)?;
            let Some(vector) = from_bytes(&bytes) else {
                continue;
            };
            let score = dot(question, &vector);
            hits.push(Hit {
                path,
                heading,
                text,
                score,
            });
        }
        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.path.cmp(&b.path))
        });
        hits.truncate(most);
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Facts, Row};

    fn place() -> (tempfile_dir::Dir, std::path::PathBuf) {
        let dir = tempfile_dir::Dir::new();
        let file = dir.0.join("state").join("meaning.sqlite");
        (dir, file)
    }

    /// A temporary folder, removed at the end of the test.
    mod tempfile_dir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Dir {
                static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let dir = std::env::temp_dir()
                    .join(format!("orgthread-store-{}-{n}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).unwrap();
                Dir(dir)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn row(path: &str) -> Row {
        let facts = Facts {
            title: "T".into(),
            ..Facts::default()
        };
        Row::new(path, facts, "2026-12-01T09:00:00Z", 10)
    }

    fn piece(text: &str) -> Piece {
        Piece {
            heading: String::new(),
            text: text.into(),
        }
    }

    #[test]
    fn a_file_of_0_3_8_gets_the_new_column_and_keeps_its_rows() {
        let (_dir, file) = place();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let old = Connection::open(&file).unwrap();
        let schema_0_3_8 = SCHEMA.replace(",\n    embedded_at INTEGER", "");
        assert!(!schema_0_3_8.contains("embedded_at"));
        old.execute_batch(&schema_0_3_8).unwrap();
        old.execute(
            "INSERT INTO files (path, title, tags, modified, bytes, headings, links, hash, embedded)
             VALUES ('a.md', 'A', '[]', '2026-12-01T09:00:00Z', 1, '[]', '[]', 'h', 'm1')",
            [],
        )
        .unwrap();
        drop(old);
        let store = Store::open(&file).unwrap();
        let known = store.known_one("a.md").unwrap().unwrap();
        assert_eq!(known.embedded.as_deref(), Some("m1"));
        assert_eq!(known.embedded_at, None);
        store.put_pieces("a.md", "m1", &[], true).unwrap();
        assert!(
            store
                .known_one("a.md")
                .unwrap()
                .unwrap()
                .embedded_at
                .is_some()
        );
        // A new text has no vectors yet, and no time of them.
        let mut changed = row("a.md");
        changed.title = "B".into();
        store.put_file(&changed, "other").unwrap();
        assert_eq!(store.known_one("a.md").unwrap().unwrap().embedded_at, None);
    }

    #[test]
    fn the_file_is_made_private_and_in_wal_mode() {
        let (_dir, file) = place();
        let store = Store::open(&file).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let folder = std::fs::metadata(file.parent().unwrap()).unwrap();
            assert_eq!(folder.permissions().mode() & 0o777, 0o700);
        }
        let mode: String = store
            .db
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn a_search_ranks_by_the_dot_product_and_narrows_by_folder() {
        let (_dir, file) = place();
        let store = Store::open(&file).unwrap();
        for (path, vector) in [
            ("a/x.md", [1.0, 0.0]),
            ("a/y.md", [0.6, 0.8]),
            ("ab/z.md", [0.0, 1.0]),
        ] {
            store.put_file(&row(path), "h").unwrap();
            let pieces = [(piece(path), "fp".to_string() + path, vector.to_vec())];
            store.put_pieces(path, "m1", &pieces, true).unwrap();
        }
        let hits = store.nearest("m1", None, &[0.0, 1.0], 10).unwrap();
        let order: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(order, ["ab/z.md", "a/y.md", "a/x.md"]);
        assert!((hits[1].score - 0.8).abs() < 1e-6);
        // "a" holds a/x.md and a/y.md, but not ab/z.md.
        let in_a = store.nearest("m1", Some("a"), &[0.0, 1.0], 10).unwrap();
        assert_eq!(in_a.len(), 2);
        assert!(
            store
                .nearest("m2", None, &[0.0, 1.0], 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_new_text_clears_the_mark_of_complete_vectors_and_the_same_text_keeps_it() {
        let (_dir, file) = place();
        let store = Store::open(&file).unwrap();
        store.put_file(&row("n.md"), "h1").unwrap();
        store.put_pieces("n.md", "m1", &[], true).unwrap();
        assert_eq!(
            store.known().unwrap()["n.md"].embedded.as_deref(),
            Some("m1")
        );
        store.put_file(&row("n.md"), "h1").unwrap();
        assert_eq!(
            store.known().unwrap()["n.md"].embedded.as_deref(),
            Some("m1")
        );
        store.put_file(&row("n.md"), "h2").unwrap();
        assert_eq!(store.known().unwrap()["n.md"].embedded, None);
    }

    #[test]
    fn a_removed_folder_takes_all_below_it_and_nothing_beside_it() {
        let (_dir, file) = place();
        let store = Store::open(&file).unwrap();
        for path in ["k/a.md", "k/deep/b.md", "kb/c.md"] {
            store.put_file(&row(path), "h").unwrap();
            store.put_index_text(path, Some("text")).unwrap();
            let pieces = [(piece("p"), "fp".to_string(), vec![1.0])];
            store.put_pieces(path, "m1", &pieces, true).unwrap();
        }
        store.remove("k").unwrap();
        assert_eq!(store.paths().unwrap(), ["kb/c.md"]);
    }

    #[test]
    fn a_vector_is_found_again_by_its_fingerprint_and_its_model() {
        let (_dir, file) = place();
        let store = Store::open(&file).unwrap();
        store.put_file(&row("a.md"), "h").unwrap();
        let pieces = [(piece("p"), "fp1".to_string(), vec![0.6, 0.8])];
        store.put_pieces("a.md", "m1", &pieces, true).unwrap();
        let wanted = ["fp1".to_string(), "fp2".to_string()];
        let found = store.vectors_for("m1", &wanted).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found["fp1"], [0.6, 0.8]);
        assert!(store.vectors_for("m2", &wanted).unwrap().is_empty());
        store.set_meta(key::MODEL, "m1").unwrap();
        store.set_meta(key::MODEL, "m2").unwrap();
        assert_eq!(store.meta(key::MODEL).as_deref(), Some("m2"));
        store.keep_only("m2").unwrap();
        assert_eq!(store.count("m1").unwrap(), 0);
    }
}
