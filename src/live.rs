//! The live loop of `serve --http`: it keeps the catalog and the vectors in line
//! with the files, from any writer, a few minutes after each save.
//!
//! It listens to a feed of changes. With Dropbox, that is the long poll: one
//! open request that Dropbox answers when something changed after a bookmark,
//! the cursor, which the loop keeps in the SQLite file. A changed file waits
//! until it has been quiet for 2 minutes, so a file saved 10 times is read once.
//! A full compare runs at the start, each night after 03:00 in the zone of TZ,
//! and 15 minutes after a refresh that could not make all vectors: the safety
//! net for anything the feed missed.

use crate::catalog::Rules;
use crate::dropbox::Dropbox;
use crate::embed::Embedder;
use crate::refresh::{Counts, Open, Refresh};
use crate::storage::{Entry, Storage};
use crate::store::{Store, key};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

/// A file waits this many seconds after its last change.
pub const QUIET: i64 = 120;
/// The hour, in the zone of TZ, after which the night compare runs.
const NIGHT_HOUR: i8 = 3;
/// After a refresh with failed vectors, a full compare runs this much later.
const RETRY: i64 = 15 * 60;
/// The longest wait for news in one turn.
pub const WAIT: Duration = Duration::from_secs(30);

/// One change of a file, by its path from the catalog folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new or changed file, with what the storage says of it.
    File(String, Entry),
    /// A file or a folder that is gone, with all it held.
    Gone(String),
}

impl Change {
    pub fn path(&self) -> &str {
        match self {
            Change::File(path, _) | Change::Gone(path) => path,
        }
    }
}

/// What a feed says after a wait.
#[derive(Debug, PartialEq, Eq)]
pub enum News {
    Quiet,
    /// These changes, and the bookmark after them.
    Changes(Vec<Change>, Option<String>),
    /// The feed cannot say what changed: only a full compare is sure.
    Unknown,
}

/// Where the news of changes comes from.
pub trait Feed {
    /// The bookmark of now, taken right before a full compare, so a change
    /// during the compare is seen after it. `None` for a feed with no bookmark.
    fn bookmark(&self) -> Result<Option<String>, String>;
    /// Waits about `wait` at most for the changes after `cursor`.
    fn news(&self, cursor: Option<&str>, wait: Duration) -> Result<News, String>;
}

/// The feed of Dropbox: the long poll, then the changes after the cursor.
pub struct DropboxFeed {
    /// The folder of the catalog, from the root.
    pub folder: String,
    /// Makes a client with a fresh token, as a token lasts a few hours only.
    pub connect: Box<dyn Fn() -> Result<Dropbox, String> + Send>,
}

impl Feed for DropboxFeed {
    fn bookmark(&self) -> Result<Option<String>, String> {
        let dropbox = (self.connect)()?;
        let cursor = dropbox
            .latest_cursor(&self.folder)
            .map_err(|e| format!("could not take the bookmark of Dropbox: {e}"))?;
        Ok(Some(cursor))
    }

    fn news(&self, cursor: Option<&str>, wait: Duration) -> Result<News, String> {
        let Some(cursor) = cursor else {
            return Ok(News::Unknown);
        };
        let polled = Dropbox::longpoll(cursor, wait.as_secs().clamp(30, 480))
            .map_err(|e| format!("the long poll of Dropbox failed: {e}"))?;
        if let Some(seconds) = polled.backoff {
            std::thread::sleep(Duration::from_secs(seconds.min(600)));
        }
        if !polled.changes {
            return Ok(News::Quiet);
        }
        let dropbox = (self.connect)()?;
        match dropbox.changes_since(&self.folder, cursor) {
            Ok(Some((changes, cursor))) => Ok(News::Changes(changes, Some(cursor))),
            Ok(None) => Ok(News::Unknown),
            Err(e) => Err(format!("could not get the changes from Dropbox: {e}")),
        }
    }
}

/// The feed of a local folder: no bookmark, so a full compare after each wait.
/// A full compare reads only the files whose size or time changed.
pub struct PollFeed;

impl Feed for PollFeed {
    fn bookmark(&self) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn news(&self, _cursor: Option<&str>, wait: Duration) -> Result<News, String> {
        std::thread::sleep(wait);
        Ok(News::Unknown)
    }
}

/// Everything a refresh needs, for each turn of the loop.
pub struct Setup<'a> {
    /// Makes the storage, fresh each turn, as a Dropbox token lasts a few hours.
    pub storage: &'a dyn Fn() -> Result<Box<dyn Storage>, String>,
    pub store: &'a Store,
    pub folder: String,
    pub rules: Rules,
    pub open: Open<'a>,
    pub embedder: Option<&'a dyn Embedder>,
    pub copy: Option<String>,
    pub log: Option<PathBuf>,
    pub zone: TimeZone,
}

impl Setup<'_> {
    /// Runs `work` with a refresh over a fresh storage.
    pub fn with<T>(&self, work: impl FnOnce(&Refresh) -> Result<T, String>) -> Result<T, String> {
        let storage = (self.storage)()?;
        let refresh = Refresh {
            storage: storage.as_ref(),
            store: self.store,
            folder: self.folder.clone(),
            rules: self.rules.clone(),
            open: self.open,
            embedder: self.embedder,
            copy: self.copy.clone(),
            log: self.log.clone(),
        };
        work(&refresh)
    }
}

/// A time as the header of the catalog writes it.
fn stamp(now: Timestamp) -> String {
    now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Notes the end of a finished check of the catalog, for the freshness line of
/// the tool `catalog`. A quiet turn counts too: a quiet folder is still fresh.
pub fn checked(store: &crate::store::Store, now: Timestamp) -> Result<(), String> {
    store.set_meta(key::CHECKED, &now.as_second().to_string())
}

/// The loop and what it holds between its turns.
pub struct Live<'a> {
    setup: Setup<'a>,
    feed: &'a dyn Feed,
    /// The changes in their quiet wait, by path: the change and when it was
    /// last seen, in seconds since 1970.
    waiting: BTreeMap<String, (Change, i64)>,
    /// True until the first full compare, as at each start.
    start: bool,
    /// When a full compare is due after failed vectors.
    retry_at: Option<i64>,
}

impl<'a> Live<'a> {
    pub fn new(setup: Setup<'a>, feed: &'a dyn Feed) -> Self {
        Live {
            setup,
            feed,
            waiting: BTreeMap::new(),
            start: true,
            retry_at: None,
        }
    }

    /// True when a full compare is due: at the start, after failed vectors, or
    /// once a night after 03:00.
    fn full_due(&self, now: Timestamp) -> bool {
        let local = now.to_zoned(self.setup.zone.clone());
        let today = local.date().to_string();
        let night = local.hour() >= NIGHT_HOUR
            && self.setup.store.meta(key::LAST_FULL).as_deref() != Some(today.as_str());
        let retry = self.retry_at.is_some_and(|at| now.as_second() >= at);
        self.start || night || retry
    }

    fn full_compare(&mut self, now: Timestamp) -> Result<Counts, String> {
        let cursor = self.feed.bookmark()?;
        let counts = self.setup.with(|r| r.full_compare(&stamp(now)))?;
        let store = self.setup.store;
        if let Some(cursor) = cursor {
            store.set_meta(key::CURSOR, &cursor)?;
        }
        let today = now.to_zoned(self.setup.zone.clone()).date().to_string();
        store.set_meta(key::LAST_FULL, &today)?;
        self.waiting.clear();
        self.start = false;
        self.retry_at = (counts.failed > 0).then(|| now.as_second() + RETRY);
        Ok(counts)
    }

    /// One turn: a full compare when it is due, then the news of one wait, then
    /// the changes whose quiet wait is over. The answer is a line for the log
    /// of the service, when something was done.
    pub fn turn(&mut self, now: Timestamp, wait: Duration) -> Result<Option<String>, String> {
        let store = self.setup.store;
        if self.full_due(now) {
            let counts = self.full_compare(now)?;
            store.set_meta(key::AS_OF, &now.as_second().to_string())?;
            checked(store, now)?;
            return Ok(Some(format!("full compare: {}", counts.line())));
        }
        let cursor = store.meta(key::CURSOR);
        match self.feed.news(cursor.as_deref(), wait)? {
            News::Quiet => {}
            News::Unknown => {
                self.start = true;
                return Ok(None);
            }
            News::Changes(changes, cursor) => {
                for change in changes {
                    let path = change.path().to_string();
                    self.waiting.insert(path, (change, now.as_second()));
                }
                if let Some(cursor) = cursor {
                    store.set_meta(key::CURSOR, &cursor)?;
                }
            }
        }
        let quiet_since = now.as_second() - QUIET;
        let due: Vec<String> = self
            .waiting
            .iter()
            .filter(|(_, (_, seen))| *seen <= quiet_since)
            .map(|(path, _)| path.clone())
            .collect();
        let changes: Vec<Change> = due
            .iter()
            .filter_map(|path| self.waiting.remove(path))
            .map(|(change, _)| change)
            .collect();
        // Every change seen before this time is in the vectors.
        let as_of = self
            .waiting
            .values()
            .map(|(_, seen)| *seen)
            .min()
            .unwrap_or(now.as_second());
        if changes.is_empty() {
            store.set_meta(key::AS_OF, &as_of.to_string())?;
            checked(store, now)?;
            return Ok(None);
        }
        let built = stamp(Timestamp::from_second(as_of).unwrap_or(now));
        let counts = self.setup.with(|r| r.apply(&changes, &built))?;
        if counts.failed > 0 && self.retry_at.is_none() {
            self.retry_at = Some(now.as_second() + RETRY);
        }
        store.set_meta(key::AS_OF, &as_of.to_string())?;
        checked(store, now)?;
        Ok(Some(format!(
            "{} changes: {}",
            changes.len(),
            counts.line()
        )))
    }

    /// Turns for ever. A failed turn, such as no network, waits a minute and
    /// tries again: the freshness line then shows that the vectors are older.
    pub fn run(&mut self) {
        loop {
            match self.turn(Timestamp::now(), WAIT) {
                Ok(Some(line)) => eprintln!("orgthread catalog: {line}"),
                Ok(None) => {}
                Err(e) => {
                    eprintln!("orgthread catalog: {e}");
                    std::thread::sleep(Duration::from_secs(60));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::unit;
    use crate::storage::LocalFolder;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::fs;
    use std::io;
    use std::path::Path;

    /// A temporary folder with a root of notes and a state folder.
    struct Place(PathBuf);

    impl Place {
        fn new() -> Place {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let dir =
                std::env::temp_dir().join(format!("orgthread-live-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            for sub in ["root/org/index", "locks", "state"] {
                fs::create_dir_all(dir.join(sub)).unwrap();
            }
            Place(dir)
        }
        fn root(&self) -> PathBuf {
            self.0.join("root")
        }
        fn note(&self, path: &str, text: &str) {
            let file = self.root().join("org").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        fn gone(&self, path: &str) {
            fs::remove_file(self.root().join("org").join(path)).unwrap();
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A fake embedder that notes every text it was sent, and can fail.
    struct Recorder {
        model: String,
        sent: RefCell<Vec<String>>,
        fail: Cell<bool>,
    }

    impl Recorder {
        fn new(model: &str) -> Recorder {
            Recorder {
                model: model.into(),
                sent: RefCell::default(),
                fail: Cell::new(false),
            }
        }
        fn sent(&self) -> Vec<String> {
            self.sent.borrow().clone()
        }
    }

    impl Embedder for Recorder {
        fn model(&self) -> &str {
            &self.model
        }
        fn embed(&self, texts: &[String]) -> io::Result<Vec<Vec<f32>>> {
            if self.fail.get() {
                return Err(io::Error::other("the fake embedder is down"));
            }
            self.sent.borrow_mut().extend(texts.iter().cloned());
            texts
                .iter()
                .map(|t| unit(vec![t.len() as f32, 1.0]))
                .collect()
        }
    }

    /// A feed that gives what the test lines up, then quiet.
    #[derive(Default)]
    struct Script(RefCell<VecDeque<News>>);

    impl Feed for Script {
        fn bookmark(&self) -> Result<Option<String>, String> {
            Ok(Some("cursor-0".into()))
        }
        fn news(&self, _cursor: Option<&str>, _wait: Duration) -> Result<News, String> {
            Ok(self.0.borrow_mut().pop_front().unwrap_or(News::Quiet))
        }
    }

    fn at(seconds: i64) -> Timestamp {
        // 2026-12-04 10:00 UTC plus the seconds.
        Timestamp::from_second(1_796_378_400 + seconds).unwrap()
    }

    fn changed(place: &Place, path: &str) -> Change {
        let full = place.root().join("org").join(path);
        let meta = fs::metadata(&full).unwrap();
        let modified = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        let entry = Entry {
            name: path.rsplit('/').next().unwrap().into(),
            folder: false,
            size: Some(meta.len()),
            modified: Some(modified.as_secs() as i64),
            hash: None,
        };
        Change::File(path.into(), entry)
    }

    /// Runs `test` with a loop over the place, with the rules of the owner:
    /// journal is left out, and the limits close org/private.
    fn with_live(
        place: &Place,
        embedder: &Recorder,
        feed: &Script,
        test: impl FnOnce(&mut Live, &Store),
    ) {
        let store = Store::open(&place.0.join("state/meaning.sqlite")).unwrap();
        let root = place.root();
        let locks = place.0.join("locks");
        let make = move || Ok(Box::new(LocalFolder::new(&root, &locks)) as Box<dyn Storage>);
        let open = |path: &str, _writing: bool| !crate::write::is_under(path, "org/private");
        let setup = Setup {
            storage: &make,
            store: &store,
            folder: "org".into(),
            rules: Rules::new("journal", "-index.md"),
            open: &open,
            embedder: Some(embedder),
            copy: Some("org/index/catalog.jsonl".into()),
            log: Some(place.0.join("state/writes.log")),
            zone: TimeZone::UTC,
        };
        let mut live = Live::new(setup, feed);
        test(&mut live, &store);
    }

    fn paths(store: &Store) -> Vec<String> {
        store.known().unwrap().into_keys().collect()
    }

    #[test]
    fn the_start_builds_rows_and_vectors_of_open_paths_only() {
        let place = Place::new();
        place.note(
            "garden/water.md",
            "# Water\n\nWater the tomatoes at dawn.\n",
        );
        place.note("journal/2026.md", "A private day.\n");
        place.note("private/x.md", "A closed note.\n");
        place.note("photo.jpg", "not a note");
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            let line = live.turn(at(0), WAIT).unwrap().unwrap();
            assert!(
                line.starts_with("full compare: read=1 removed=0 vectors=1"),
                "{line}"
            );
            assert_eq!(paths(store), ["garden/water.md"]);
            assert_eq!(store.meta(key::MODEL).as_deref(), Some("m1"));
            assert_eq!(store.meta(key::CURSOR).as_deref(), Some("cursor-0"));
        });
        let sent = embedder.sent().join("\n");
        assert!(sent.contains("Water the tomatoes"));
        assert!(
            !sent.contains("private day") && !sent.contains("closed note"),
            "{sent}"
        );
        // The plain copy is the catalog, and the log names its write.
        let copy = fs::read_to_string(place.root().join("org/index/catalog.jsonl")).unwrap();
        assert!(copy.starts_with(
            "{\"kind\": \"header\", \"built\": \"2026-12-04T10:00:00Z\", \"files\": 1"
        ));
        assert!(copy.contains("\"path\": \"garden/water.md\", \"title\": \"Water\""));
        let log = fs::read_to_string(place.0.join("state/writes.log")).unwrap();
        assert!(
            log.contains("\twritten\torg/index/catalog.jsonl\torgthread (catalog)\t"),
            "{log}"
        );
    }

    #[test]
    fn each_finished_turn_notes_the_time_of_the_check_also_while_a_change_waits() {
        let place = Place::new();
        place.note("garden.md", "# Garden\n\nWater at dawn.\n");
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            live.turn(at(0), WAIT).unwrap();
            assert_eq!(
                store.meta(key::CHECKED),
                Some(at(0).as_second().to_string())
            );
            feed.0.borrow_mut().push_back(News::Changes(
                vec![changed(&place, "garden.md")],
                Some("cursor-1".into()),
            ));
            live.turn(at(10), WAIT).unwrap();
            // Quiet, with the change still in its wait: the check is noted, while
            // the vectors stay at the time the change was seen.
            live.turn(at(60), WAIT).unwrap();
            assert_eq!(
                store.meta(key::CHECKED),
                Some(at(60).as_second().to_string())
            );
            assert_eq!(store.meta(key::AS_OF), Some(at(10).as_second().to_string()));
        });
    }

    #[test]
    fn a_change_waits_2_quiet_minutes_and_only_its_new_paragraph_goes_out() {
        let place = Place::new();
        let long = "# Garden\n\nFirst paragraph, about the soil.\n\n## Water\n\nWater at dawn.\n";
        place.note("garden.md", long);
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            live.turn(at(0), WAIT).unwrap();
            let before = embedder.sent().len();
            place.note("garden.md", &long.replace("at dawn", "at dusk, gently"));
            feed.0.borrow_mut().push_back(News::Changes(
                vec![changed(&place, "garden.md")],
                Some("cursor-1".into()),
            ));
            assert_eq!(live.turn(at(10), WAIT).unwrap(), None);
            assert_eq!(
                store.meta(key::AS_OF).as_deref(),
                Some(at(10).as_second().to_string().as_str())
            );
            // Saved again 60 seconds later: the wait starts again.
            feed.0.borrow_mut().push_back(News::Changes(
                vec![changed(&place, "garden.md")],
                Some("cursor-2".into()),
            ));
            assert_eq!(live.turn(at(70), WAIT).unwrap(), None);
            assert_eq!(live.turn(at(150), WAIT).unwrap(), None);
            let line = live.turn(at(190), WAIT).unwrap().unwrap();
            assert_eq!(
                line,
                "1 changes: read=1 removed=0 vectors=1 failed=0 copy=written"
            );
            assert_eq!(store.meta(key::CURSOR).as_deref(), Some("cursor-2"));
            assert_eq!(
                store.meta(key::AS_OF),
                Some(at(190).as_second().to_string())
            );
            let new: Vec<String> = embedder.sent()[before..].to_vec();
            assert_eq!(new.len(), 1, "{new:?}");
            assert!(new[0].contains("at dusk"));
        });
    }

    #[test]
    fn a_gone_file_or_folder_takes_its_rows_and_vectors_with_it() {
        let place = Place::new();
        place.note("a/one.md", "One.\n");
        place.note("a/deep/two.md", "Two.\n");
        place.note("b.md", "B.\n");
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            live.turn(at(0), WAIT).unwrap();
            place.gone("a/one.md");
            place.gone("a/deep/two.md");
            // Dropbox names the gone folder, in other capitals.
            feed.0
                .borrow_mut()
                .push_back(News::Changes(vec![Change::Gone("A".into())], None));
            live.turn(at(10), WAIT).unwrap();
            live.turn(at(200), WAIT).unwrap();
            assert_eq!(paths(store), ["b.md"]);
            assert_eq!(store.paths().unwrap(), ["b.md"]);
        });
    }

    #[test]
    fn a_path_that_the_limits_close_after_a_restart_loses_its_rows_at_the_start() {
        let place = Place::new();
        place.note("private/x.md", "Secret.\n");
        let file = place.0.join("state/meaning.sqlite");
        {
            // Before: the limits were open, so the note got a row and vectors.
            let store = Store::open(&file).unwrap();
            let facts = crate::catalog::Facts::default();
            let row = crate::catalog::Row::new("private/x.md", facts, "2026-12-01T09:00:00Z", 8);
            store.put_file(&row, "h").unwrap();
        }
        let store = Store::open(&file).unwrap();
        let open = |path: &str, _: bool| !crate::write::is_under(path, "org/private");
        let removed = crate::refresh::prune(&store, "org", &Rules::default(), &open).unwrap();
        assert_eq!(removed, 1);
        assert!(store.paths().unwrap().is_empty());
    }

    #[test]
    fn a_new_model_builds_beside_the_old_one_and_takes_over_when_complete() {
        let place = Place::new();
        place.note("n.md", "Note.\n");
        let old = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &old, &feed, |live, _| {
            live.turn(at(0), WAIT).unwrap();
        });
        let new = Recorder::new("m2");
        with_live(&place, &new, &feed, |live, store| {
            // The old vectors still answer while the new ones are made.
            assert_eq!(store.meta(key::MODEL).as_deref(), Some("m1"));
            live.turn(at(10), WAIT).unwrap();
            assert_eq!(store.meta(key::MODEL).as_deref(), Some("m2"));
            assert_eq!(
                (store.count("m1").unwrap(), store.count("m2").unwrap()),
                (0, 1)
            );
        });
        assert_eq!(new.sent().len(), 1);
    }

    #[test]
    fn failed_vectors_keep_the_row_and_a_full_compare_tries_again_after_15_minutes() {
        let place = Place::new();
        place.note("n.md", "Note.\n");
        let embedder = Recorder::new("m1");
        embedder.fail.set(true);
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            let line = live.turn(at(0), WAIT).unwrap().unwrap();
            assert!(line.contains("failed=1"), "{line}");
            assert_eq!(store.known().unwrap()["n.md"].embedded, None);
            embedder.fail.set(false);
            assert_eq!(live.turn(at(60), WAIT).unwrap(), None);
            let line = live.turn(at(RETRY), WAIT).unwrap().unwrap();
            assert!(line.contains("vectors=1 failed=0"), "{line}");
        });
    }

    #[test]
    fn the_night_compare_runs_once_after_3_and_an_unchanged_folder_costs_nothing() {
        let place = Place::new();
        place.note("n.md", "Note.\n");
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, _| {
            live.turn(at(0), WAIT).unwrap();
            // The next day at 02:59 UTC: not yet. At 03:00: once.
            let next_day = 24 * 3600 - 7 * 3600;
            assert_eq!(live.turn(at(next_day - 60), WAIT).unwrap(), None);
            let line = live.turn(at(next_day), WAIT).unwrap().unwrap();
            assert_eq!(
                line,
                "full compare: read=0 removed=0 vectors=0 failed=0 copy=same"
            );
            assert_eq!(live.turn(at(next_day + 60), WAIT).unwrap(), None);
        });
        assert_eq!(embedder.sent().len(), 1);
    }

    #[test]
    fn a_feed_that_lost_its_bookmark_brings_a_full_compare() {
        let place = Place::new();
        place.note("n.md", "Note.\n");
        let embedder = Recorder::new("m1");
        let feed = Script::default();
        with_live(&place, &embedder, &feed, |live, store| {
            live.turn(at(0), WAIT).unwrap();
            place.note("m.md", "New.\n");
            feed.0.borrow_mut().push_back(News::Unknown);
            assert_eq!(live.turn(at(10), WAIT).unwrap(), None);
            assert!(
                live.turn(at(20), WAIT)
                    .unwrap()
                    .unwrap()
                    .starts_with("full compare: read=1")
            );
            assert_eq!(paths(store), ["m.md", "n.md"]);
        });
        let _ = Path::new("");
    }
}
