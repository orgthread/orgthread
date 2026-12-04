//! The pieces of a note: its paragraphs, each with the heading above it. Each
//! piece gets one vector, so a question finds the paragraph that answers it,
//! not only the file.
//!
//! A piece is about one paragraph. Short paragraphs under the same heading join
//! up to about 1,200 characters, and a long one is cut at line ends, at 2,000.
//! Each piece has a fingerprint: the SHA-256 of the exact text that goes to the
//! embedder. An unchanged piece keeps its vector, so a small edit of a long note
//! costs one new vector, not all of them.

use sha2::{Digest, Sha256};

/// Short paragraphs under one heading join up to this many characters.
const JOIN_UP_TO: usize = 1_200;
/// A piece never holds more characters than this.
const MOST: usize = 2_000;

/// One piece of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The heading above the paragraph, empty before the first one.
    pub heading: String,
    pub text: String,
}

impl Piece {
    /// The exact text that goes to the embedder: the title of the note and the
    /// heading first, as they tell what the paragraph is about.
    pub fn input(&self, title: &str) -> String {
        if self.heading.is_empty() || self.heading == title {
            format!("{title}\n\n{}", self.text)
        } else {
            format!("{title}\n{}\n\n{}", self.heading, self.text)
        }
    }
}

/// The fingerprint of the text that goes to the embedder.
pub fn fingerprint(input: &str) -> String {
    Sha256::digest(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The text of a heading line of Markdown (`#` to `######`) or org (`*`), or
/// `None` for another line.
fn heading_of(line: &str, org: bool) -> Option<String> {
    let mark = if org { '*' } else { '#' };
    let count = line.chars().take_while(|c| *c == mark).count();
    let rest = &line[count..];
    let fits = count >= 1 && (org || count <= 6) && rest.starts_with([' ', '\t']);
    fits.then(|| rest.trim().trim_end_matches('#').trim().to_string())
}

/// The body of a note: the front matter of Markdown and the `#+` lines of org
/// say nothing in words, so they go.
fn body_lines(text: &str, org: bool) -> Vec<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<&str> = text.lines().collect();
    if !org
        && lines.first() == Some(&"---")
        && let Some(end) = lines.iter().skip(1).position(|l| l.trim_end() == "---")
    {
        lines.drain(..end + 2);
    }
    if org {
        lines.retain(|l| !l.trim_start().starts_with("#+"));
    }
    lines
}

/// A text cut into parts of at most `MOST` characters, at line ends where it can.
fn cut_long(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut part = String::new();
    for line in text.lines() {
        if !part.is_empty() && part.chars().count() + 1 + line.chars().count() > MOST {
            out.push(std::mem::take(&mut part));
        }
        if !part.is_empty() {
            part.push('\n');
        }
        part.push_str(line);
        while part.chars().count() > MOST {
            let at = part.char_indices().nth(MOST).map_or(part.len(), |(i, _)| i);
            let rest = part.split_off(at);
            out.push(std::mem::replace(&mut part, rest));
        }
    }
    if !part.trim().is_empty() {
        out.push(part);
    }
    out
}

/// The pieces of a note, in order. A note with words in its title only gets
/// one piece with the title, so it can still be found.
pub fn split(path: &str, text: &str, title: &str) -> Vec<Piece> {
    let org = path.ends_with(".org");
    let mut paragraphs: Vec<Piece> = Vec::new();
    let mut heading = String::new();
    let mut lines: Vec<&str> = Vec::new();
    let flush = |heading: &str, lines: &mut Vec<&str>, out: &mut Vec<Piece>| {
        let text = lines.join("\n").trim().to_string();
        lines.clear();
        for part in cut_long(&text) {
            out.push(Piece {
                heading: heading.to_string(),
                text: part.trim().to_string(),
            });
        }
    };
    for line in body_lines(text, org) {
        if let Some(next) = heading_of(line, org) {
            flush(&heading, &mut lines, &mut paragraphs);
            heading = next;
        } else if line.trim().is_empty() {
            flush(&heading, &mut lines, &mut paragraphs);
        } else {
            lines.push(line);
        }
    }
    flush(&heading, &mut lines, &mut paragraphs);
    let mut pieces: Vec<Piece> = Vec::new();
    for p in paragraphs.into_iter().filter(|p| !p.text.is_empty()) {
        match pieces.last_mut() {
            Some(last)
                if last.heading == p.heading
                    && last.text.chars().count() + 2 + p.text.chars().count() <= JOIN_UP_TO =>
            {
                last.text.push_str("\n\n");
                last.text.push_str(&p.text);
            }
            _ => pieces.push(p),
        }
    }
    if pieces.is_empty() && !title.trim().is_empty() {
        pieces.push(Piece {
            heading: String::new(),
            text: title.to_string(),
        });
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_splits_into_paragraphs_under_their_headings() {
        let text = "---\ntitle: Garden\n---\n# Garden\n\nIntro.\n\n## Water\n\nEvery morning.\nAt dawn.\n\n## Soil\n\nLoose.\n";
        let pieces = split("g.md", text, "Garden");
        let shown: Vec<(&str, &str)> = pieces
            .iter()
            .map(|p| (p.heading.as_str(), p.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Garden", "Intro."),
                ("Water", "Every morning.\nAt dawn."),
                ("Soil", "Loose.")
            ]
        );
        assert_eq!(
            pieces[1].input("Garden"),
            "Garden\nWater\n\nEvery morning.\nAt dawn."
        );
        assert_eq!(pieces[0].input("Garden"), "Garden\n\nIntro.");
    }

    #[test]
    fn short_paragraphs_join_and_a_long_one_is_cut() {
        let text = format!("A.\n\nB.\n\n{}\n{}\n", "x".repeat(1_500), "y".repeat(1_500));
        let pieces = split("n.md", &text, "N");
        assert_eq!(pieces[0].text, "A.\n\nB.");
        assert_eq!(pieces[1].text, "x".repeat(1_500));
        assert_eq!(pieces[2].text, "y".repeat(1_500));
        let one_line = split("n.md", &"z".repeat(4_100), "N");
        let sizes: Vec<usize> = one_line.iter().map(|p| p.text.len()).collect();
        assert_eq!(sizes, [2_000, 2_000, 100]);
    }

    #[test]
    fn an_org_note_drops_its_keyword_lines() {
        let pieces = split(
            "t.org",
            "#+title: Tasks\n* TODO Water :garden:\nThe tomatoes.\n",
            "Tasks",
        );
        assert_eq!(
            pieces,
            [Piece {
                heading: "TODO Water :garden:".into(),
                text: "The tomatoes.".into()
            }]
        );
    }

    #[test]
    fn a_note_with_no_words_but_its_title_still_gets_one_piece() {
        assert_eq!(split("e.md", "# Only\n", "Only")[0].text, "Only");
        assert!(split("e.md", "", "").is_empty());
    }

    #[test]
    fn the_fingerprint_follows_the_exact_input() {
        let a = fingerprint("Garden\n\nIntro.");
        assert_eq!(a.len(), 64);
        assert_eq!(a, fingerprint("Garden\n\nIntro."));
        assert_ne!(a, fingerprint("Garden\n\nIntro!"));
    }
}
