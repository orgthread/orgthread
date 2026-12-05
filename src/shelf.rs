//! The catalog as a chat sees it, through the tool `catalog` and the commands
//! `orgthread catalog --list <folder>` and `orgthread catalog --file <path>`.
//!
//! It only reads the rows that the live loop and the night compare keep in the
//! store. It never writes, and never asks the storage. Each row is checked again
//! against the limits of the door and the catalog rules before it shows, so a
//! closed path never shows, also while its old row is still in the store. A
//! file that is not shown gets one plain line, the same for every reason, so a
//! closed path stays closed. Every answer ends with one line on how fresh the
//! catalog is.

use crate::catalog::{Row, Rules};
use crate::refresh::{Open, admits, join};
use crate::store::{Store, key};
use crate::write::exit;
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The lines of a folder by default.
pub const MAX: usize = 200;
/// The most lines of one answer.
pub const MOST: usize = 1_000;
/// A folder line shows this many characters of the summary.
const SHOWN: usize = 200;

/// The answer for a file that is not shown, the same for every reason.
pub const NOT_IN: &str = "not in the catalog: only .md and .org files that are open to search \
     are in it; use list or read";

/// Where the catalog is read.
pub struct Shelf<'a> {
    pub store: &'a Store,
    /// The folder of the catalog, from the root, empty for the root itself.
    pub folder: &'a str,
    pub rules: &'a Rules,
    pub open: Open<'a>,
    pub zone: TimeZone,
}

/// A path from the root of the Dropbox, with or without its first `/`, as a
/// path from the root with no `/` at either end: empty for the root itself.
pub fn from_root(given: &str) -> Result<String, String> {
    let inside = given.trim().trim_start_matches('/').trim_end_matches('/');
    let bad = !inside.is_empty()
        && inside
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..");
    if bad {
        return Err(format!("{given} is not a clean path"));
    }
    Ok(inside.to_string())
}

/// True when the last part of a path looks like a file name, such as `a.md`:
/// it holds a dot after its first sign. The tool asks for one file then.
pub fn names_a_file(given: &str) -> bool {
    let last = given.trim().trim_end_matches('/').rsplit('/').next();
    last.is_some_and(|name| name.char_indices().any(|(i, c)| c == '.' && i > 0))
}

/// What `catalog --list` or `catalog --file` asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Ask {
    /// A folder from the root, and the most lines.
    List(String, usize),
    /// One file from the root.
    File(String),
}

/// The arguments of `catalog --list <folder> [--max <n>]` and
/// `catalog --file <path>`. The value after a flag is always its value, also
/// when it looks like an option.
pub fn parse(args: &[String]) -> Result<Ask, String> {
    let mut list = None;
    let mut file = None;
    let mut max = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--list" => list = Some(rest.next().ok_or("--list needs a folder")?.clone()),
            "--file" => file = Some(rest.next().ok_or("--file needs a path")?.clone()),
            "--max" => {
                let most = MOST;
                let wrong = || format!("--max needs a number from 1 to {most}");
                let value = rest.next().ok_or_else(wrong)?;
                max = match value.parse::<usize>() {
                    Ok(n) if (1..=most).contains(&n) => Some(n),
                    _ => return Err(wrong()),
                };
            }
            other => return Err(format!("catalog --list and --file take no {other}")),
        }
    }
    match (list, file) {
        (Some(folder), None) => Ok(Ask::List(from_root(&folder)?, max.unwrap_or(MAX))),
        (None, Some(path)) if max.is_none() => {
            let path = from_root(&path)?;
            if path.is_empty() {
                return Err("--file needs a path to a file".into());
            }
            Ok(Ask::File(path))
        }
        (None, Some(_)) => Err("--max goes with --list, not with --file".into()),
        _ => Err("catalog takes --list or --file, not both".into()),
    }
}

/// The text on one line, cut at `most` characters with `…`.
fn one_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let cut: String = line.chars().take(most - 1).collect();
    cut.trim_end().to_string() + "…"
}

/// A size as a person reads it: `512 B`, `12 KB`, `1.4 MB`.
pub fn size(bytes: u64) -> String {
    const K: u64 = 1024;
    if bytes < K {
        format!("{bytes} B")
    } else if bytes < K * K {
        format!("{} KB", (bytes + K / 2) / K)
    } else {
        format!("{:.1} MB", bytes as f64 / (K * K) as f64)
    }
}

impl Shelf<'_> {
    /// A time in seconds since 1970 as `HH:MM` when it is today, else with
    /// its date, in the zone of the door.
    fn when(&self, time: Timestamp, now: Timestamp) -> String {
        let then = time.to_zoned(self.zone.clone());
        if then.date() == now.to_zoned(self.zone.clone()).date() {
            then.strftime("%H:%M").to_string()
        } else {
            then.strftime("%Y-%m-%d %H:%M").to_string()
        }
    }

    /// The change time of a row, in the zone of the door: `2026-12-02 18:40`.
    fn changed(&self, row: &Row) -> String {
        match row.modified.parse::<Timestamp>() {
            Ok(time) => time
                .to_zoned(self.zone.clone())
                .strftime("%Y-%m-%d %H:%M")
                .to_string(),
            Err(_) => row.modified.clone(),
        }
    }

    /// The line on how fresh the catalog is, such as `catalog as of 15:42`:
    /// the end of its last finished check, not of its last change.
    pub fn freshness(&self, now: Timestamp) -> String {
        let checked = self
            .store
            .meta(key::CHECKED)
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(|s| Timestamp::from_second(s).ok());
        match checked {
            Some(time) => format!("catalog as of {}", self.when(time, now)),
            None => "catalog not checked yet".to_string(),
        }
    }

    /// The folder to show, from the catalog folder: `None` for all of it.
    fn narrow(&self, folder: &str) -> Result<Option<String>, (i32, String)> {
        let shown = format!("/{folder}");
        if !folder.is_empty() && !(self.open)(folder, false) {
            return Err((exit::USAGE, format!("{shown} is closed to this door")));
        }
        let catalog = self.folder;
        if folder == catalog || folder.is_empty() || catalog.starts_with(&format!("{folder}/")) {
            return Ok(None);
        }
        if catalog.is_empty() {
            return Ok(Some(folder.to_string()));
        }
        match folder.strip_prefix(&format!("{catalog}/")) {
            Some(inside) => Ok(Some(inside.to_string())),
            None => Err((
                exit::USAGE,
                format!("{shown} is outside the folder of the catalog, /{catalog}"),
            )),
        }
    }

    /// The path from the catalog folder of a path from the root, if it lies
    /// inside the catalog folder.
    fn inside<'p>(&self, path: &'p str) -> Option<&'p str> {
        if self.folder.is_empty() {
            return Some(path);
        }
        path.strip_prefix(self.folder)?.strip_prefix('/')
    }

    /// The files of a folder from the root, at every depth, sorted by path,
    /// one line each, at most `max`, and then the freshness line.
    pub fn list(&self, folder: &str, max: usize, now: Timestamp) -> Result<String, (i32, String)> {
        let below = self.narrow(folder)?;
        let rows = self.store.rows().map_err(|e| (exit::FAILED, e))?;
        let shown: Vec<Row> = rows
            .into_iter()
            .filter(|row| match &below {
                None => true,
                Some(b) => row.path.starts_with(&format!("{b}/")),
            })
            // The check at the answer: the limits and the rules of today.
            .filter(|row| admits(self.folder, self.rules, self.open, &row.path))
            .collect();
        let mut out = String::new();
        for row in shown.iter().take(max) {
            let mut parts = vec![
                format!("/{}", join(self.folder, &row.path)),
                self.changed(row),
                size(row.bytes),
            ];
            if !row.title.trim().is_empty() {
                parts.push(one_line(&row.title, SHOWN));
            }
            if let Some(summary) = row.summary.as_deref().filter(|s| !s.trim().is_empty()) {
                parts.push(one_line(summary, SHOWN));
            }
            out.push_str(&parts.join("  "));
            out.push('\n');
        }
        if shown.len() > max {
            let more = shown.len() - max;
            out.push_str(&format!("{more} more: name a smaller folder\n"));
        }
        if shown.is_empty() {
            out = format!("no files of the catalog in /{folder}\n");
        }
        Ok(format!("{out}\n{}\n", self.freshness(now)))
    }

    /// The full row of one file from the root, and then the freshness line.
    /// A file that is not shown gets the line `NOT_IN`, for every reason.
    pub fn file(&self, path: &str, now: Timestamp) -> Result<String, (i32, String)> {
        let fresh = self.freshness(now);
        let Some(inside) = self
            .inside(path)
            .filter(|inside| admits(self.folder, self.rules, self.open, inside))
        else {
            return Ok(format!("{NOT_IN}\n\n{fresh}\n"));
        };
        let known = self
            .store
            .known_one(inside)
            .map_err(|e| (exit::FAILED, e))?;
        let Some(known) = known else {
            return Ok(format!("{NOT_IN}\n\n{fresh}\n"));
        };
        let row = &known.row;
        let or_none = |text: String| {
            if text.trim().is_empty() {
                "none".to_string()
            } else {
                text
            }
        };
        let block = |items: &[String]| {
            if items.is_empty() {
                " none\n".to_string()
            } else {
                items
                    .iter()
                    .map(|i| format!("\n  {}", one_line(i, SHOWN)))
                    .collect::<String>()
                    + "\n"
            }
        };
        let vectors = match (&known.embedded, known.embedded_at) {
            (None, _) => "none yet".to_string(),
            (Some(model), Some(at)) => match Timestamp::from_second(at) {
                Ok(time) => format!("{model}, made {}", self.when(time, now)),
                Err(_) => format!("{model}, made at a time not kept"),
            },
            (Some(model), None) => format!("{model}, made at a time not kept"),
        };
        let mut out = format!("/{path}\n");
        out.push_str(&format!("title: {}\n", or_none(row.title.clone())));
        out.push_str(&format!("tags: {}\n", or_none(row.tags.join(", "))));
        out.push_str(&format!(
            "date: {}\n",
            or_none(row.date.clone().unwrap_or_default())
        ));
        out.push_str(&format!("changed: {}\n", self.changed(row)));
        out.push_str(&format!("size: {}, {} bytes\n", size(row.bytes), row.bytes));
        out.push_str(&format!("headings:{}", block(&row.headings)));
        out.push_str(&format!("links:{}", block(&row.links)));
        out.push_str(&format!(
            "summary: {}\n",
            or_none(row.summary.clone().unwrap_or_default())
        ));
        out.push_str(&format!("vectors: {vectors}\n"));
        Ok(format!("{out}\n{fresh}\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Facts;
    use std::path::PathBuf;

    /// A test SQLite file in a temporary folder, removed at the end.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Place {
            let dir =
                std::env::temp_dir().join(format!("orgthread-shelf-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Place(dir)
        }
        fn store(&self) -> Store {
            Store::open(&self.0.join("meaning.sqlite")).unwrap()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 2026-12-04 15:00 UTC.
    const NOW: i64 = 1_796_396_400;

    fn now() -> Timestamp {
        Timestamp::from_second(NOW).unwrap()
    }

    fn put(store: &Store, path: &str, title: &str, bytes: u64) {
        let facts = Facts {
            title: title.into(),
            tags: vec!["garden".into()],
            headings: vec!["Water".into(), "Soil".into()],
            links: vec!["soil".into()],
        };
        let row = Row::new(path, facts, "2026-12-02T18:40:00Z", bytes);
        store.put_file(&row, "h").unwrap();
    }

    fn checked_at(store: &Store, second: i64) {
        store.set_meta(key::CHECKED, &second.to_string()).unwrap();
    }

    fn shelf<'a>(store: &'a Store, rules: &'a Rules, open: Open<'a>) -> Shelf<'a> {
        Shelf {
            store,
            folder: "org",
            rules,
            open,
            zone: TimeZone::UTC,
        }
    }

    #[test]
    fn a_folder_gives_its_rows_at_every_depth_sorted_in_the_line_form() {
        let place = Place::new("depth");
        let store = place.store();
        put(&store, "garden/deep/down/roots.md", "Roots", 300);
        put(&store, "garden/water.md", "Water", 12_345);
        put(&store, "garden/beds.org", "Beds", 2_048);
        put(&store, "kitchen/bread.md", "Bread", 10);
        let mut summaries = std::collections::HashMap::new();
        summaries.insert(
            "garden/water.md".to_string(),
            "When and how to water".to_string(),
        );
        store.set_summaries(&summaries).unwrap();
        checked_at(&store, NOW - 60);
        let rules = Rules::default();
        let open = |_: &str, _: bool| true;
        let answer = shelf(&store, &rules, &open)
            .list("org/garden", MAX, now())
            .unwrap();
        assert_eq!(
            answer,
            "/org/garden/beds.org  2026-12-02 18:40  2 KB  Beds\n\
             /org/garden/deep/down/roots.md  2026-12-02 18:40  300 B  Roots\n\
             /org/garden/water.md  2026-12-02 18:40  12 KB  Water  When and how to water\n\
             \n\
             catalog as of 14:59\n"
        );
        // The root, or the catalog folder, gives all of it.
        let all = shelf(&store, &rules, &open).list("", MAX, now()).unwrap();
        assert_eq!(all.lines().filter(|l| l.starts_with('/')).count(), 4);
        let empty = shelf(&store, &rules, &open)
            .list("org/attic", MAX, now())
            .unwrap();
        assert!(empty.starts_with("no files of the catalog in /org/attic\n"));
    }

    #[test]
    fn a_closed_path_a_path_outside_the_limits_and_a_skipped_folder_never_show() {
        let place = Place::new("closed");
        let store = place.store();
        // Old rows, still in the table, of paths that are closed today.
        put(&store, "private/secret.md", "Secret", 10);
        put(&store, "journal/day.md", "Day", 10);
        put(&store, "garden/water.md", "Water", 10);
        let rules = Rules::new("journal", "");
        // ORGTHREAD_DENY closes org/private, and ORGTHREAD_ALLOW holds only org.
        let open =
            |path: &str, _: bool| path.starts_with("org") && !path.starts_with("org/private");
        let shelf = shelf(&store, &rules, &open);
        let all = shelf.list("org", MAX, now()).unwrap();
        assert!(all.contains("/org/garden/water.md"), "{all}");
        assert!(!all.contains("secret") && !all.contains("journal"), "{all}");
        assert_eq!(
            shelf.list("org/private", MAX, now()).unwrap_err().0,
            exit::USAGE
        );
        assert_eq!(shelf.list("other", MAX, now()).unwrap_err().0, exit::USAGE);
        let skipped = shelf.list("org/journal", MAX, now()).unwrap();
        assert!(skipped.starts_with("no files of the catalog"), "{skipped}");
        for path in ["org/private/secret.md", "org/journal/day.md"] {
            let answer = shelf.file(path, now()).unwrap();
            assert!(answer.starts_with(NOT_IN), "{answer}");
        }
    }

    #[test]
    fn two_hundred_lines_by_default_and_a_line_for_the_rest() {
        let place = Place::new("max");
        let store = place.store();
        for n in 0..1_005 {
            put(&store, &format!("many/{n:04}.md"), "N", 1);
        }
        let rules = Rules::default();
        let open = |_: &str, _: bool| true;
        let shelf = shelf(&store, &rules, &open);
        let count = |text: &str| text.lines().filter(|l| l.starts_with('/')).count();
        let default = shelf.list("org/many", MAX, now()).unwrap();
        assert_eq!(count(&default), 200);
        assert!(
            default.contains("\n805 more: name a smaller folder\n"),
            "{default}"
        );
        let most = shelf.list("org/many", MOST, now()).unwrap();
        assert_eq!(count(&most), 1_000);
        assert!(most.contains("\n5 more: name a smaller folder\n"));
        let few = shelf.list("org/many", 1_005, now()).unwrap();
        assert!(!few.contains("more:"));
    }

    #[test]
    fn one_file_gives_its_full_row_and_any_other_the_same_plain_line() {
        let place = Place::new("file");
        let store = place.store();
        put(&store, "garden/water.md", "Water", 12_345);
        put(&store, "journal/day.md", "Day", 10);
        put(&store, "private/secret.md", "Secret", 10);
        checked_at(&store, NOW - 60);
        let rules = Rules::new("journal", "");
        let open = |path: &str, _: bool| !path.starts_with("org/private");
        let shelf = shelf(&store, &rules, &open);
        let answer = shelf.file("org/garden/water.md", now()).unwrap();
        assert_eq!(
            answer,
            "/org/garden/water.md\n\
             title: Water\n\
             tags: garden\n\
             date: none\n\
             changed: 2026-12-02 18:40\n\
             size: 12 KB, 12345 bytes\n\
             headings:\n  Water\n  Soil\n\
             links:\n  soil\n\
             summary: none\n\
             vectors: none yet\n\
             \n\
             catalog as of 14:59\n"
        );
        // Missing, skipped, closed, outside, not .md or .org: the same line.
        let expected = format!("{NOT_IN}\n\ncatalog as of 14:59\n");
        for path in [
            "org/garden/gone.md",
            "org/journal/day.md",
            "org/private/secret.md",
            "other/a.md",
            "org/garden/photo.jpg",
        ] {
            assert_eq!(shelf.file(path, now()).unwrap(), expected, "{path}");
        }
    }

    #[test]
    fn the_full_row_says_when_its_vectors_were_made() {
        let place = Place::new("vectors");
        let store = place.store();
        put(&store, "garden/water.md", "Water", 10);
        store
            .put_pieces("garden/water.md", "m1", &[], true)
            .unwrap();
        let rules = Rules::default();
        let open = |_: &str, _: bool| true;
        let shelf = shelf(&store, &rules, &open);
        let later = Timestamp::now();
        let answer = shelf.file("org/garden/water.md", later).unwrap();
        let line = answer.lines().find(|l| l.starts_with("vectors:")).unwrap();
        assert!(line.starts_with("vectors: m1, made "), "{line}");
        assert!(!line.contains("not kept"), "{line}");
    }

    #[test]
    fn the_freshness_line_shows_the_time_today_and_the_date_on_another_day() {
        let place = Place::new("fresh");
        let store = place.store();
        let rules = Rules::default();
        let open = |_: &str, _: bool| true;
        let shelf = shelf(&store, &rules, &open);
        assert_eq!(shelf.freshness(now()), "catalog not checked yet");
        // The time of the last check, not of the last change.
        store.set_meta(key::AS_OF, "1796000000").unwrap();
        checked_at(&store, NOW - 3_600);
        assert_eq!(shelf.freshness(now()), "catalog as of 14:00");
        checked_at(&store, NOW - 2 * 86_400);
        assert_eq!(shelf.freshness(now()), "catalog as of 2026-12-02 15:00");
    }

    #[test]
    fn a_path_is_cleaned_and_a_file_name_is_told_from_a_folder() {
        assert_eq!(from_root("/org/health/").unwrap(), "org/health");
        assert_eq!(from_root("/").unwrap(), "");
        assert!(from_root("/org/../x").is_err());
        assert!(names_a_file("/org/health/afib.md"));
        assert!(names_a_file("/org/a.pdf"));
        assert!(!names_a_file("/org/health"));
        assert!(!names_a_file("/org/.hidden"));
        assert!(!names_a_file("/"));
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_terminal_forms_take_a_folder_with_max_up_to_1000_or_one_file() {
        assert_eq!(
            parse(&args(&["--list", "/org/health"])).unwrap(),
            Ask::List("org/health".into(), MAX)
        );
        assert_eq!(
            parse(&args(&["--list", "/org", "--max", "1000"])).unwrap(),
            Ask::List("org".into(), MOST)
        );
        assert!(parse(&args(&["--list", "/org", "--max", "1001"])).is_err());
        assert!(parse(&args(&["--list", "/org", "--max", "0"])).is_err());
        assert_eq!(
            parse(&args(&["--file", "/org/a.md"])).unwrap(),
            Ask::File("org/a.md".into())
        );
        assert!(parse(&args(&["--file", "/"])).is_err());
        assert!(parse(&args(&["--list", "/a", "--file", "/b.md"])).is_err());
        assert!(parse(&args(&["--list"])).is_err());
        // A folder named like an option stays a folder.
        assert_eq!(
            parse(&args(&["--list", "--compare"])).unwrap(),
            Ask::List("--compare".into(), MAX)
        );
    }
}
