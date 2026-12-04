//! Search by meaning: the paragraphs of the notes closest in meaning to a
//! question, in any language the model knows. A question in German can find an
//! English note on the same topic, as both get close vectors.
//!
//! The question goes to the embedder with the model whose vectors answer, then
//! the store compares its vector with every vector of that model. Each hit is
//! checked again against the limits of the door and the catalog rules before it
//! is shown, so a closed path never shows, also while its rows are still there.
//! Every answer ends with one line on how fresh the vectors are.

use crate::catalog::Rules;
use crate::embed::Embedder;
use crate::refresh::{Open, admits, join};
use crate::store::{Store, key};
use crate::write::exit;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::collections::BTreeSet;

/// The hits of an answer by default.
pub const MAX: usize = 10;
/// The most hits of one answer.
pub const MOST: usize = 50;
/// The longest question, in characters.
pub const LONGEST: usize = 2_000;
/// A hit shows this many characters of its paragraph.
const SHOWN: usize = 300;

/// One question.
pub struct Question {
    pub text: String,
    /// A folder from the root to search in, if not the whole catalog.
    pub folder: Option<String>,
    pub max: usize,
}

/// Where a question is answered.
pub struct Search<'a> {
    pub store: &'a Store,
    /// The folder of the catalog, from the root, empty for the root itself.
    pub folder: &'a str,
    pub rules: &'a Rules,
    pub open: Open<'a>,
    /// The model of the settings. Another model may still answer, until the
    /// vectors of this one are complete.
    pub model: &'a str,
    pub zone: TimeZone,
}

/// An answer, and the number of files it names, for the log.
#[derive(Debug)]
pub struct Found {
    pub text: String,
    pub files: usize,
}

/// The text on one line, cut at 300 characters with `…`.
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SHOWN {
        return line;
    }
    let cut: String = line.chars().take(SHOWN - 1).collect();
    cut.trim_end().to_string() + "…"
}

impl Search<'_> {
    /// The line on how fresh the vectors are, such as `vectors as of 15:42`.
    pub fn freshness(&self, now: Timestamp) -> String {
        let Some(active) = self.store.meta(key::MODEL) else {
            return "no vectors yet".to_string();
        };
        let as_of = self
            .store
            .meta(key::AS_OF)
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(|s| Timestamp::from_second(s).ok());
        let mut line = match as_of {
            Some(time) => {
                let then = time.to_zoned(self.zone.clone());
                let today = now.to_zoned(self.zone.clone()).date();
                if then.date() == today {
                    format!("vectors as of {}", then.strftime("%H:%M"))
                } else {
                    format!("vectors as of {}", then.strftime("%Y-%m-%d %H:%M"))
                }
            }
            None => "vectors of no known time".to_string(),
        };
        if active != self.model {
            line.push_str(&format!(
                ", of the model {active}: the vectors of {} are being built",
                self.model
            ));
        }
        line
    }

    /// The folder to search, from the catalog folder: `None` for all of it.
    fn narrow(&self, folder: &str) -> Result<Option<String>, (i32, String)> {
        let shown = format!("/{folder}");
        if !(self.open)(folder, false) {
            return Err((exit::USAGE, format!("{shown} is closed to this door")));
        }
        let catalog = self.folder;
        if folder == catalog || (!folder.is_empty() && catalog.starts_with(&format!("{folder}/"))) {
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

    /// The answer to a question. `embedder` makes the embedder of a model.
    pub fn answer(
        &self,
        question: &Question,
        embedder: &dyn Fn(&str) -> Box<dyn Embedder>,
        now: Timestamp,
    ) -> Result<Found, (i32, String)> {
        let inside = match &question.folder {
            Some(folder) => self.narrow(folder)?,
            None => None,
        };
        let fresh = self.freshness(now);
        let Some(active) = self.store.meta(key::MODEL) else {
            return Ok(Found {
                text: format!("no vectors yet: the first refresh has not made any\n\n{fresh}\n"),
                files: 0,
            });
        };
        let vectors = embedder(&active)
            .embed(std::slice::from_ref(&question.text))
            .map_err(|e| (exit::FAILED, format!("the embedder failed: {e}")))?;
        let vector = vectors
            .first()
            .ok_or((exit::FAILED, "the embedder gave no vector".to_string()))?;
        // More than asked for, as the check below may leave some out.
        let candidates = question.max * 10 + 20;
        let hits = self
            .store
            .nearest(&active, inside.as_deref(), vector, candidates)
            .map_err(|e| (exit::FAILED, e))?;
        let mut out = String::new();
        let mut files = BTreeSet::new();
        let mut shown = 0;
        for hit in hits {
            if shown == question.max {
                break;
            }
            // The check at the search: the limits and the rules of today.
            if !admits(self.folder, self.rules, self.open, &hit.path) {
                continue;
            }
            let path = format!("/{}", join(self.folder, &hit.path));
            let heading = if hit.heading.is_empty() {
                String::new()
            } else {
                format!("  # {}", one_line(&hit.heading))
            };
            out.push_str(&format!("{:.2}  {path}{heading}\n", hit.score));
            out.push_str(&format!("      {}\n", one_line(&hit.text)));
            files.insert(hit.path);
            shown += 1;
        }
        if shown == 0 {
            let place = question.folder.as_deref().unwrap_or(self.folder);
            out = format!("no hits in /{place}\n");
        }
        Ok(Found {
            text: format!("{out}\n{fresh}\n"),
            files: files.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Facts, Row};
    use crate::embed::unit;
    use crate::pieces::Piece;
    use std::io;

    /// A fake embedder: one number per word of a short list, so a text about
    /// water is close to a question about water. `Wasser` counts as water, as a
    /// real model knows German.
    struct Words(String);

    const WORDS: [&str; 4] = ["water", "soil", "journal", "sun"];

    impl Embedder for Words {
        fn model(&self) -> &str {
            &self.0
        }
        fn embed(&self, texts: &[String]) -> io::Result<Vec<Vec<f32>>> {
            texts
                .iter()
                .map(|t| {
                    let t = t.to_lowercase().replace("wasser", "water");
                    let mut v: Vec<f32> =
                        WORDS.iter().map(|w| t.matches(w).count() as f32).collect();
                    v.push(0.1);
                    unit(v)
                })
                .collect()
        }
    }

    fn store_with(notes: &[(&str, &str)]) -> (Store, std::path::PathBuf) {
        let file = std::env::temp_dir().join(format!(
            "orgthread-meaning-{}-{}.sqlite",
            std::process::id(),
            notes.len()
        ));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(&file).unwrap();
        let words = Words("m1".into());
        for (path, text) in notes {
            let facts = Facts {
                title: "T".into(),
                ..Facts::default()
            };
            store
                .put_file(&Row::new(path, facts, "2026-12-01T09:00:00Z", 1), "h")
                .unwrap();
            let piece = Piece {
                heading: "H".into(),
                text: text.to_string(),
            };
            let vector = words.embed(&[text.to_string()]).unwrap().remove(0);
            store
                .put_pieces(path, "m1", &[(piece, (*text).into(), vector)], true)
                .unwrap();
        }
        store.set_meta(key::MODEL, "m1").unwrap();
        store.set_meta(key::AS_OF, "1796376120").unwrap(); // 2026-12-04 09:22 UTC
        (store, file)
    }

    fn ask(search: &Search, text: &str, folder: Option<&str>) -> Result<Found, (i32, String)> {
        let question = Question {
            text: text.into(),
            folder: folder.map(str::to_string),
            max: 10,
        };
        let make = |model: &str| Box::new(Words(model.to_string())) as Box<dyn Embedder>;
        let now = Timestamp::from_second(1_796_396_400).unwrap(); // 15:00 the same day
        search.answer(&question, &make, now)
    }

    #[test]
    fn a_question_in_german_finds_the_note_on_water_first_and_ends_with_its_freshness() {
        let (store, file) = store_with(&[
            ("garden/soil.md", "Loose soil."),
            ("garden/water.md", "Water at dawn."),
        ]);
        let rules = Rules::new("journal", "");
        let open = |_: &str, _: bool| true;
        let search = Search {
            store: &store,
            folder: "org",
            rules: &rules,
            open: &open,
            model: "m1",
            zone: TimeZone::UTC,
        };
        let found = ask(&search, "Wann Wasser?", None).unwrap();
        let first = found.text.lines().next().unwrap();
        assert!(
            first.ends_with("/org/garden/water.md  # H"),
            "{}",
            found.text
        );
        assert!(
            found.text.ends_with("\nvectors as of 09:22\n"),
            "{}",
            found.text
        );
        assert_eq!(found.files, 2);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_hit_in_a_path_closed_now_never_shows() {
        let (store, file) = store_with(&[
            ("journal/day.md", "Water journal."),
            ("private/x.md", "Water."),
            ("garden/w.md", "Water."),
        ]);
        let rules = Rules::new("journal", "");
        let open = |path: &str, _: bool| !path.starts_with("org/private");
        let search = Search {
            store: &store,
            folder: "org",
            rules: &rules,
            open: &open,
            model: "m1",
            zone: TimeZone::UTC,
        };
        let found = ask(&search, "water", None).unwrap();
        assert!(
            !found.text.contains("journal") && !found.text.contains("private"),
            "{}",
            found.text
        );
        assert!(found.text.contains("/org/garden/w.md"));
        let refused = ask(&search, "water", Some("org/private")).unwrap_err();
        assert_eq!(refused.0, exit::USAGE);
        let outside = ask(&search, "water", Some("other")).unwrap_err();
        assert!(outside.1.contains("outside"), "{}", outside.1);
        let narrowed = ask(&search, "water", Some("org/garden")).unwrap();
        assert_eq!(narrowed.files, 1);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn with_no_vectors_the_answer_says_so_and_a_new_model_is_named() {
        let file = std::env::temp_dir().join(format!(
            "orgthread-meaning-empty-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&file);
        let store = Store::open(&file).unwrap();
        let rules = Rules::default();
        let open = |_: &str, _: bool| true;
        let search = Search {
            store: &store,
            folder: "",
            rules: &rules,
            open: &open,
            model: "m2",
            zone: TimeZone::UTC,
        };
        assert!(
            ask(&search, "x", None)
                .unwrap()
                .text
                .ends_with("no vectors yet\n")
        );
        store.set_meta(key::MODEL, "m1").unwrap();
        store.set_meta(key::AS_OF, "1796000000").unwrap();
        let line = search.freshness(Timestamp::from_second(1_796_396_400).unwrap());
        assert_eq!(
            line,
            "vectors as of 2026-11-30 00:53, of the model m1: the vectors of m2 are being built"
        );
        let _ = std::fs::remove_file(file);
    }
}
