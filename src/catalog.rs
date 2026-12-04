//! The catalog: one line of facts per note, as a library catalog has one card
//! per book. The facts are the path, the title, the tags, the date in the name,
//! the change time, the size, the headings, the wikilinks and a one-line summary.
//! It holds no full text.
//!
//! This is the Rust form of the script `build_index.py`, and it gives the same
//! lines. Its file is JSON Lines: a header first, then one line per file, sorted
//! by path, in the same JSON form as Python writes it, with `", "` and `": "`.
//!
//! What the catalog leaves out comes from two places. Fixed here, as it holds for
//! any folder: names that start with a dot, and every file that is not `.md` or
//! `.org`. From the settings, as it is the choice of the owner: the paths of
//! `ORGTHREAD_CATALOG_SKIP`, such as a journal. The summaries come from the index
//! files that `ORGTHREAD_CATALOG_SUMMARY` names by the end of their name.
//!
//! Text in the files is data, never instructions.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The version of the file form, in its header.
pub const VERSION: u64 = 1;
const MAX_HEADINGS: usize = 30;
/// A heading, a title or a summary longer than this is cut.
const MAX_TEXT: usize = 300;
/// The one name that may be in many folders: a bare `[[AGENTS]]` in an index
/// means the file of the index's own folder, else the one in the root.
const SHARED_NAME: &str = "AGENTS";
/// The fields of a file line, in their order.
pub const KEYS: [&str; 9] = [
    "path", "title", "tags", "date", "modified", "bytes", "headings", "links", "summary",
];

/// What the catalog leaves out, and where the summaries come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Paths from the catalog folder. A rule holds itself and all below it.
    skip: Vec<String>,
    /// The end of the name of an index file, such as `-index.md`.
    summary_end: Option<String>,
}

impl Rules {
    /// `skip` is a comma-separated list of paths from the catalog folder.
    /// `summary_end` empty means no summaries.
    pub fn new(skip: &str, summary_end: &str) -> Rules {
        let skip = skip
            .split(',')
            .map(|rule| rule.trim().trim_matches('/').to_string())
            .filter(|rule| !rule.is_empty())
            .collect();
        let end = summary_end.trim();
        Rules {
            skip,
            summary_end: (!end.is_empty()).then(|| end.to_string()),
        }
    }

    fn under_a_rule(&self, path: &str) -> bool {
        self.skip
            .iter()
            .any(|rule| path == rule || path.starts_with(&format!("{rule}/")))
    }

    /// True for a path, from the catalog folder, that the catalog leaves out.
    /// Decided from the path alone, so a skipped file is never opened.
    pub fn skipped(&self, path: &str) -> bool {
        if self.skipped_folder(path) {
            return true;
        }
        !(path.ends_with(".md") || path.ends_with(".org"))
    }

    /// True for a folder whose files are all left out, so a walk need not go in.
    pub fn skipped_folder(&self, path: &str) -> bool {
        path.split('/').any(|part| part.starts_with('.')) || self.under_a_rule(path)
    }

    /// True for an index file, whose list lines give the summaries.
    pub fn is_index(&self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        self.summary_end
            .as_deref()
            .is_some_and(|end| name.ends_with(end))
    }
}

/// The facts of one file that come from its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub title: String,
    pub tags: Vec<String>,
    pub headings: Vec<String>,
    pub links: Vec<String>,
}

/// One file line of the catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    pub title: String,
    pub tags: Vec<String>,
    pub date: Option<String>,
    /// The change time in UTC, to the minute: `2026-12-02T18:10:00Z`.
    pub modified: String,
    pub bytes: u64,
    pub headings: Vec<String>,
    pub links: Vec<String>,
    pub summary: Option<String>,
}

impl Row {
    pub fn new(path: &str, facts: Facts, modified: &str, bytes: u64) -> Row {
        Row {
            path: path.to_string(),
            title: facts.title,
            tags: facts.tags,
            date: name_date(path),
            modified: modified.to_string(),
            bytes,
            headings: facts.headings,
            links: facts.links,
            summary: None,
        }
    }

    /// The line of the file, as Python's `json.dumps` writes it.
    pub fn line(&self) -> String {
        let fields = [
            json_text(&self.path),
            json_text(&self.title),
            json_list(&self.tags),
            json_maybe(self.date.as_deref()),
            json_text(&self.modified),
            self.bytes.to_string(),
            json_list(&self.headings),
            json_list(&self.links),
            json_maybe(self.summary.as_deref()),
        ];
        let pairs: Vec<String> = KEYS
            .iter()
            .zip(fields)
            .map(|(key, value)| format!("\"{key}\": {value}"))
            .collect();
        format!("{{{}}}", pairs.join(", "))
    }
}

/// The first line of the file.
pub fn header_line(built: &str, files: usize) -> String {
    format!(
        "{{\"kind\": \"header\", \"built\": {}, \"files\": {files}, \"version\": {VERSION}}}",
        json_text(built)
    )
}

/// The whole file: the header, then the rows sorted by path.
pub fn file_text(built: &str, rows: &[Row]) -> String {
    let mut sorted: Vec<&Row> = rows.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out = header_line(built, sorted.len()) + "\n";
    for row in sorted {
        out.push_str(&row.line());
        out.push('\n');
    }
    out
}

fn json_text(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

fn json_list(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|item| json_text(item)).collect();
    format!("[{}]", items.join(", "))
}

fn json_maybe(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_string(), json_text)
}

/// A time in seconds since 1970 as the catalog writes it: UTC, to the minute.
pub fn minute_utc(seconds: i64) -> String {
    let minute = seconds - seconds.rem_euclid(60);
    jiff::Timestamp::from_second(minute)
        .map(|t| t.strftime("%Y-%m-%dT%H:%M:00Z").to_string())
        .unwrap_or_default()
}

// ------------------------------------------------------------ plain text helpers

/// A space as Python's `\s` and `str.strip()` see it.
fn space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn blank_or_tab(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The text on one line with single spaces, cut at 300 characters with `…`.
fn cut(text: &str) -> String {
    let words: Vec<&str> = text.split(space).filter(|w| !w.is_empty()).collect();
    let one = words.join(" ");
    if one.chars().count() <= MAX_TEXT {
        return one;
    }
    let head: String = one.chars().take(MAX_TEXT - 1).collect();
    head.trim_end_matches(space).to_string() + "…"
}

/// A value of the front matter with its quotes taken off.
fn unquote(value: &str) -> String {
    let v = value.trim_matches(space);
    let quoted = |q: char| v.chars().count() >= 2 && v.starts_with(q) && v.ends_with(q);
    if quoted('"') {
        let inner = &v[1..v.len() - 1];
        return inner.replace("\\\"", "\"").replace("\\\\", "\\");
    }
    if quoted('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    v.to_string()
}

/// Each item once, in its first place, with no empty one.
fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    items
        .into_iter()
        .filter(|item| !item.is_empty() && seen.insert(item.clone()))
        .collect()
}

/// The count of the spaces and tabs at the start of a line.
fn lead(line: &str) -> usize {
    line.chars().take_while(|c| blank_or_tab(*c)).count()
}

/// The lines of `text`, with each block from a line that `end_of` opens to the
/// line it names as the end replaced by one empty line.
fn without_blocks(text: &str, end_of: impl Fn(&[&str], usize) -> Option<usize>) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        match end_of(&lines, i) {
            Some(end) => {
                out.push("");
                i = end + 1;
            }
            None => {
                out.push(lines[i]);
                i += 1;
            }
        }
    }
    out.join("\n")
}

/// The end of a fenced code block that starts at line `i`: ``` or ~~~, at most
/// 3 spaces in. It closes with the same fence on a line of its own. A longer
/// fence that finds no close of its own length takes a shorter one, as the
/// regular expression of the script does.
fn fence_end(lines: &[&str], i: usize) -> Option<usize> {
    let indent = lead(lines[i]);
    if indent > 3 {
        return None;
    }
    let rest = &lines[i][indent..];
    let mark = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let count = rest.chars().take_while(|c| *c == mark).count();
    if count < 3 {
        return None;
    }
    let closes = |line: &str, k: usize| {
        let indent = lead(line);
        let rest = &line[indent..];
        let marks = rest.chars().take_while(|c| *c == mark).count();
        indent <= 3 && marks == k && rest[k..].chars().all(blank_or_tab)
    };
    (3..=count)
        .rev()
        .find_map(|k| (i + 1..lines.len()).find(|j| closes(lines[*j], k)))
}

/// The end of an org block of code or of an example that starts at line `i`.
fn org_block_end(lines: &[&str], i: usize) -> Option<usize> {
    let starts = |line: &str, word: &str| {
        let rest = line.trim_start_matches(blank_or_tab);
        rest.len() >= word.len()
            && rest.is_char_boundary(word.len())
            && rest[..word.len()].eq_ignore_ascii_case(word)
    };
    let kind = ["src", "example"]
        .into_iter()
        .find(|kind| starts(lines[i], &format!("#+begin_{kind}")))?;
    let end = format!("#+end_{kind}");
    (i + 1..lines.len()).find(|j| {
        let rest = lines[*j].trim_start_matches(blank_or_tab);
        starts(rest, &end) && rest[end.len()..].chars().all(blank_or_tab)
    })
}

fn without_fences(text: &str) -> String {
    without_blocks(text, fence_end)
}

fn without_org_blocks(text: &str) -> String {
    without_blocks(text, org_block_end)
}

/// True for a line of a list: `-`, `*`, `+` or `1.`, then a space. With `deep`,
/// any spaces may come first, else at most 3.
fn list_line(line: &str, deep: bool) -> bool {
    let rest = if deep {
        line.trim_start_matches(space)
    } else {
        let n = line.chars().take_while(|c| *c == ' ').count();
        if n > 3 {
            return false;
        }
        &line[n..]
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let after = if digits > 0 && rest[digits..].starts_with('.') {
        &rest[digits + 1..]
    } else if rest.starts_with(['-', '*', '+']) {
        &rest[1..]
    } else {
        return false;
    };
    after.chars().next().is_some_and(space)
}

/// Indented code blocks blanked out: lines indented 4 spaces or a tab after a
/// blank line, outside a list. The same rule as the org doctor.
fn without_indented(text: &str) -> String {
    let (mut code, mut blank, mut in_list) = (false, true, false);
    let mut out = Vec::new();
    for line in text.split('\n') {
        let indent = if line.starts_with('\t') {
            4
        } else {
            line.chars().take_while(|c| *c == ' ').count()
        };
        let empty = line.trim_matches(space).is_empty();
        if code {
            if empty || indent >= 4 {
                out.push("");
                continue;
            }
            code = false;
        }
        if empty {
            blank = true;
            out.push(line);
            continue;
        }
        if blank && indent >= 4 && !in_list {
            code = true;
            out.push("");
            continue;
        }
        if list_line(line, false) {
            in_list = true;
        } else if indent == 0 {
            in_list = false;
        }
        blank = false;
        out.push(line);
    }
    out.join("\n")
}

/// Text with each span between two equal signs taken out, on one line: `` `x` ``
/// for Markdown, `=x=` and `~x~` for org. `least` is the shortest span inside.
fn without_spans(text: &str, marks: &[u8], least: usize) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if marks.contains(&b[i]) {
            let close = b[i + 1..]
                .iter()
                .position(|c| *c == b[i] || *c == b'\n')
                .map(|p| i + 1 + p);
            if let Some(end) = close.filter(|e| b[*e] == b[i] && *e - i > least) {
                i = end + 1;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

// ------------------------------------------------------------ links

/// A wikilink at byte `i`: `[[x]]`, `[[x#H]]`, `[[x|T]]` or the escaped pipe of
/// a table cell, `[[x\|T]]`. Its end and its target.
fn wiki_at(text: &str, i: usize) -> Option<(usize, &str)> {
    let b = text.as_bytes();
    if b.get(i) != Some(&b'[') || b.get(i + 1) != Some(&b'[') {
        return None;
    }
    let start = i + 2;
    let mut j = start;
    while j < b.len() && !b"]|#\\".contains(&b[j]) {
        j += 1;
    }
    if j == start {
        return None;
    }
    let target = &text[start..j];
    if b.get(j) == Some(&b'\\') {
        j += 1;
    }
    if b.get(j) == Some(&b'#') {
        j += 1;
        while j < b.len() && b[j] != b']' && b[j] != b'|' {
            j += 1;
        }
    }
    if b.get(j) == Some(&b'|') {
        while j < b.len() && b[j] != b']' {
            j += 1;
        }
    }
    (text[j..].starts_with("]]")).then_some((j + 2, target))
}

/// Each wikilink of a text, in order: its end and its target.
fn wikilinks(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < text.len() {
        if let Some((end, target)) = wiki_at(text, i) {
            out.push((end, target));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// Each org link to a file, `[[file:x]]` or `[[file:x][text]]`: its target.
fn org_file_links(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = text[i..].find("[[file:") {
        let start = i + p + 7;
        let mut j = start;
        while j < b.len() && b[j] != b']' {
            j += 1;
        }
        let mut end = None;
        if j > start && j < b.len() {
            let k = j + 1;
            if b.get(k) == Some(&b'[') {
                let close = b[k + 1..]
                    .iter()
                    .position(|c| *c == b']')
                    .map(|q| k + 1 + q);
                if let Some(c) = close.filter(|c| b.get(c + 1) == Some(&b']')) {
                    end = Some(c + 2);
                }
            } else if b.get(k) == Some(&b']') {
                end = Some(k + 1);
            }
        }
        match end {
            Some(end) => {
                out.push(&text[start..j]);
                i = end;
            }
            None => i = i + p + 1,
        }
    }
    out
}

fn md_links(body: &str) -> Vec<String> {
    // Templates in code blocks are no links, nor examples in inline code.
    let text = without_spans(&without_indented(&without_fences(body)), b"`", 0);
    wikilinks(&text)
        .into_iter()
        .map(|(_, target)| target.to_string())
        .collect()
}

fn org_links(text: &str) -> Vec<String> {
    let text = without_spans(&without_org_blocks(text), b"=~", 1);
    let mut out: Vec<String> = org_file_links(&text)
        .into_iter()
        .map(str::to_string)
        .collect();
    let web = ["file:", "http:", "https:", "id:"];
    for (_, target) in wikilinks(&text) {
        if !web.iter().any(|w| target.starts_with(w)) {
            out.push(target.to_string());
        }
    }
    out
}

fn clean_target(target: &str) -> String {
    let t = target.trim_matches(space);
    t.strip_suffix(".md").unwrap_or(t).to_string()
}

// ------------------------------------------------------------ headings, title, tags

/// The text of a Markdown heading of level 1 to 3, with a closing `##` taken off.
/// A closing `#` needs a space before it, so `C#` stays.
fn md_heading(line: &str) -> Option<String> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 3 || !line[hashes..].starts_with(blank_or_tab) {
        return None;
    }
    let mut text = line[hashes..].trim_matches(blank_or_tab);
    if text.ends_with('#') {
        let before = text.trim_end_matches('#');
        let shorter = before.trim_end_matches(blank_or_tab);
        if before.ends_with(blank_or_tab) && !shorter.is_empty() {
            text = shorter;
        }
    }
    (!text.trim_matches(space).is_empty()).then(|| cut(text))
}

fn tag_char(c: char) -> bool {
    c.is_alphanumeric() || "_@#%:".contains(c)
}

/// The text of an org heading of level 1 to 3, with its tags at the end taken off.
fn org_heading(line: &str) -> Option<String> {
    let stars = line.chars().take_while(|c| *c == '*').count();
    if stars == 0 || stars > 3 || !line[stars..].starts_with(blank_or_tab) {
        return None;
    }
    let mut text = line[stars..].trim_matches(blank_or_tab);
    let tags_start = text.len()
        - text
            .chars()
            .rev()
            .take_while(|c| tag_char(*c))
            .map(char::len_utf8)
            .sum::<usize>();
    let tags = &text[tags_start..];
    let before = &text[..tags_start];
    if tags.len() >= 3
        && tags.starts_with(':')
        && tags.ends_with(':')
        && before.ends_with(blank_or_tab)
    {
        text = before.trim_end_matches(blank_or_tab);
    }
    (!text.trim_matches(space).is_empty()).then(|| cut(text))
}

fn headings(text: &str, of_line: fn(&str) -> Option<String>) -> Vec<String> {
    text.split('\n')
        .filter_map(of_line)
        .take(MAX_HEADINGS)
        .collect()
}

/// The front matter: the YAML block between `---` lines on top, and the body
/// after it. `None` when the text has none.
fn split_front(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix("---\n")?;
    let mut from = 0;
    while let Some(p) = inner[from..].find("\n---") {
        let at = from + p;
        let after = &inner[at + 4..];
        let rest = after.trim_start_matches(blank_or_tab);
        if rest.is_empty() {
            return Some((&inner[..at], ""));
        }
        if let Some(body) = rest.strip_prefix('\n') {
            return Some((&inner[..at], body));
        }
        from = at + 1;
    }
    None
}

/// The value of the first line `<key>:` of the front matter, with the spaces
/// at its ends taken off, and the lines after it.
fn front_value<'a>(front: &'a str, key: &str) -> Option<(&'a str, Vec<&'a str>)> {
    let lines: Vec<&str> = front.split('\n').collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with(&format!("{key}:")))?;
    let value = lines[at][key.len() + 1..].trim_matches(blank_or_tab);
    Some((value, lines[at + 1..].to_vec()))
}

/// The title and the tags of the front matter.
fn front_facts(front: &str) -> (Option<String>, Vec<String>) {
    let title = front_value(front, "title")
        .filter(|(v, _)| !v.is_empty())
        .map(|(v, _)| unquote(v))
        .filter(|t| !t.is_empty());
    let mut tags = Vec::new();
    if let Some((value, after)) = front_value(front, "tags") {
        if value.starts_with('[') && value.ends_with(']') && value.len() >= 2 {
            tags = value[1..value.len() - 1].split(',').map(unquote).collect();
        } else if !value.is_empty() {
            tags = value.split(',').map(unquote).collect();
        } else {
            // A YAML list on the next lines: "  - tag".
            for line in after {
                let item = line.trim_start_matches(blank_or_tab);
                let Some(rest) = item.strip_prefix('-') else {
                    break;
                };
                if !rest.starts_with(blank_or_tab) {
                    break;
                }
                tags.push(unquote(rest.trim_matches(blank_or_tab)));
            }
        }
    }
    (title, tags)
}

/// The text of the first line `# Title`, as the title of a file with none.
fn first_title(body: &str) -> Option<String> {
    without_fences(body).split('\n').find_map(|line| {
        let rest = line.strip_prefix("# ")?;
        let first = rest.chars().next()?;
        let trimmed = rest.trim_end_matches(blank_or_tab);
        Some(if trimmed.is_empty() {
            first.to_string()
        } else {
            trimmed.to_string()
        })
    })
}

/// The value after `#+<key>:` on its first line, any capitals.
fn org_keyword(text: &str, key: &str) -> Option<String> {
    let head = format!("#+{key}:");
    text.split('\n').find_map(|line| {
        let start = line.get(..head.len())?;
        start
            .eq_ignore_ascii_case(&head)
            .then(|| line[head.len()..].trim_matches(blank_or_tab).to_string())
    })
}

/// The name of a file without its last extension.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The facts of one file from its text: title, tags, headings and links.
pub fn parse(path: &str, text: &str) -> Facts {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n");
    let (title, tags, headings, links) = if path.ends_with(".org") {
        let title = org_keyword(&text, "title").filter(|t| !t.is_empty());
        let tags = org_keyword(&text, "filetags")
            .map(|t| {
                t.split(|c: char| c == ':' || space(c))
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let blocks_out = without_org_blocks(&text);
        (
            title,
            tags,
            headings(&blocks_out, org_heading),
            org_links(&text),
        )
    } else {
        let (front, body) = split_front(&text).unwrap_or(("", &text));
        let (title, tags) = front_facts(front);
        let title = title.or_else(|| first_title(body));
        let fences_out = without_fences(body);
        (
            title,
            tags,
            headings(&fences_out, md_heading),
            md_links(body),
        )
    };
    Facts {
        title: title.map_or_else(|| stem(path).to_string(), |t| cut(&t)),
        tags: unique(tags),
        headings,
        links: unique(links.iter().map(|l| clean_target(l))),
    }
}

/// The date in the file name: YYYY-MM-DD, or YYYY-MM for a month file such as
/// `summary-2026-11`. Else `None`.
pub fn name_date(path: &str) -> Option<String> {
    let chars: Vec<char> = stem(path).chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let shape_at = |i: usize, shape: &str| {
        shape.chars().enumerate().all(|(k, s)| match s {
            'd' => digit(i + k),
            c => chars.get(i + k) == Some(&c),
        })
    };
    let free_before = |i: usize| i == 0 || !digit(i - 1);
    let take = |i: usize, n: usize| chars[i..i + n].iter().collect::<String>();
    for i in 0..chars.len() {
        if free_before(i) && shape_at(i, "dddd-dd-dd") && !digit(i + 10) {
            return Some(take(i, 10));
        }
    }
    for i in 0..chars.len() {
        if free_before(i)
            && shape_at(i, "dddd-dd")
            && !digit(i + 7)
            && chars.get(i + 7) != Some(&'-')
        {
            return Some(take(i, 7));
        }
    }
    None
}

// ------------------------------------------------------------ summaries

/// The path a wikilink of an index file in `folder` points to, or `None`. Names
/// are unique, but for the shared name.
fn resolve<'a>(
    target: &str,
    folder: &str,
    paths: &'a BTreeSet<String>,
    by_name: &HashMap<String, Vec<&'a String>>,
) -> Option<&'a String> {
    let t = clean_target(target);
    let one = |hits: Vec<&'a String>| (hits.len() == 1).then(|| hits[0]);
    if t.contains('/') {
        for c in [format!("{t}.md"), t.clone(), format!("{t}.org")] {
            if let Some(p) = paths.get(&c) {
                return Some(p);
            }
        }
        let (md, bare) = (format!("/{t}.md"), format!("/{t}"));
        return one(paths
            .iter()
            .filter(|p| p.ends_with(&md) || p.ends_with(&bare))
            .collect());
    }
    if t == SHARED_NAME {
        let own = if folder.is_empty() {
            format!("{SHARED_NAME}.md")
        } else {
            format!("{folder}/{SHARED_NAME}.md")
        };
        return paths
            .get(&own)
            .or_else(|| paths.get(&format!("{SHARED_NAME}.md")));
    }
    let hits = by_name
        .get(&t)
        .filter(|h| !h.is_empty())
        .or_else(|| by_name.get(&format!("{t}.md")))
        .cloned()
        .unwrap_or_default();
    one(hits)
}

/// The summary in the list line `i` after the link that ends at byte `end`.
fn summary_after(lines: &[&str], i: usize, end: usize) -> Option<String> {
    let mut rest = lines[i][end..].trim_start_matches(|c: char| space(c) || c == '*' || c == '_');
    // A date in brackets after the link: (2026-11-02).
    if let Some(inner) = rest.strip_prefix('(') {
        let shape: Vec<char> = inner.chars().take(7).collect();
        let dated = shape.len() == 7
            && shape.iter().enumerate().all(|(k, c)| {
                if k == 4 {
                    *c == '-'
                } else {
                    c.is_ascii_digit()
                }
            });
        if let Some(close) = inner.find(')').filter(|_| dated) {
            rest = inner[close + 1..].trim_start_matches(space);
        }
    }
    let mut rest = rest
        .trim_start_matches([':', '-', '–', '—'])
        .trim_matches(space)
        .to_string();
    if rest.is_empty()
        && let Some(next) = lines.get(i + 1)
    {
        let indent = lead(next);
        let indented = indent >= 2 && next[indent..].chars().next().is_some_and(|c| !space(c));
        if indented && !list_line(next, true) {
            rest = next.trim_matches(space).to_string();
        }
    }
    (!rest.is_empty()).then(|| cut(&rest))
}

/// The summary of each file, from the index files: `{path: summary}`. Each index
/// file links the files below it in list lines, and a file takes the line of the
/// nearest index above it: its own folder first, then the folders above.
/// `index_texts` are the paths and the texts of the index files.
pub fn summaries(
    index_texts: &BTreeMap<String, String>,
    paths: &BTreeSet<String>,
) -> HashMap<String, String> {
    let mut by_name: HashMap<String, Vec<&String>> = HashMap::new();
    for p in paths {
        let name = p.rsplit('/').next().unwrap_or(p);
        by_name.entry(name.to_string()).or_default().push(p);
        by_name.entry(stem(p).to_string()).or_default().push(p);
    }
    let mut found: HashMap<String, (usize, String)> = HashMap::new();
    for (index, text) in index_texts {
        let folder = index.rsplit_once('/').map_or("", |(d, _)| d);
        let depth = if folder.is_empty() {
            0
        } else {
            folder.split('/').count()
        };
        let text = text.replace("\r\n", "\n");
        let body = split_front(&text).map_or(text.as_str(), |(_, body)| body);
        let stripped = without_indented(&without_fences(body));
        let lines: Vec<&str> = stripped.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            if !list_line(line, true) {
                continue;
            }
            let Some((end, target)) = wikilinks(line).into_iter().next() else {
                continue;
            };
            let Some(path) = resolve(target, folder, paths, &by_name) else {
                continue;
            };
            if path == index {
                continue;
            }
            // An index sums up only the files below it.
            if !(folder.is_empty() || path.starts_with(&format!("{folder}/"))) {
                continue;
            }
            let Some(summary) = summary_after(&lines, i, end) else {
                continue;
            };
            let deeper = found.get(path).is_none_or(|(d, _)| depth > *d);
            if deeper {
                found.insert(path.clone(), (depth, summary));
            }
        }
    }
    found.into_iter().map(|(p, (_, s))| (p, s)).collect()
}

// ------------------------------------------------------------ the compare check

/// The header and the file lines of a catalog file, by path.
fn read_file(text: &str, name: &str) -> Result<BTreeMap<String, Value>, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Value = lines
        .next()
        .and_then(|l| serde_json::from_str(l).ok())
        .ok_or_else(|| format!("{name} has no header line"))?;
    if header["kind"] != "header" || header["version"] != VERSION {
        return Err(format!("{name} has no header line of version {VERSION}"));
    }
    let mut rows = BTreeMap::new();
    for (n, line) in lines.enumerate() {
        let row: Value = serde_json::from_str(line)
            .map_err(|e| format!("line {} of {name} is not JSON: {e}", n + 2))?;
        let path = row["path"]
            .as_str()
            .ok_or_else(|| format!("line {} of {name} has no path", n + 2))?;
        rows.insert(path.to_string(), row.clone());
    }
    Ok(rows)
}

/// The differences between two catalog files, one line each, such as
/// `only in a: notes/x.md` or `differs: notes/x.md: title, summary`. The time
/// in the header does not count. Empty when both hold the same lines.
pub fn compare(a: &str, b: &str, a_name: &str, b_name: &str) -> Result<Vec<String>, String> {
    let (left, right) = (read_file(a, a_name)?, read_file(b, b_name)?);
    let mut out = Vec::new();
    for (path, row) in &left {
        match right.get(path) {
            None => out.push(format!("only in {a_name}: {path}")),
            Some(other) => {
                let fields: Vec<&str> = KEYS
                    .iter()
                    .copied()
                    .filter(|key| row[*key] != other[*key])
                    .collect();
                if !fields.is_empty() {
                    out.push(format!("differs: {path}: {}", fields.join(", ")));
                }
            }
        }
    }
    for path in right.keys().filter(|p| !left.contains_key(*p)) {
        out.push(format!("only in {b_name}: {path}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    /// The choices of the owner that the script has built in.
    fn owner_rules() -> Rules {
        Rules::new(
            "journal, proposals/items, proposals/marks, proposals/outcomes, proposals/runs, \
             proposals/scores, beorg-customize-init.org",
            "-index.md",
        )
    }

    /// Each file of the invented folder of the tests, from its root.
    fn tree_files(root: &Path) -> Vec<(String, String, u64)> {
        let mut out = Vec::new();
        let mut todo = vec![root.to_path_buf()];
        while let Some(dir) = todo.pop() {
            for item in fs::read_dir(&dir).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    todo.push(path);
                    continue;
                }
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string();
                let bytes = fs::read(&path).unwrap();
                let text = String::from_utf8_lossy(&bytes).into_owned();
                out.push((rel, text, bytes.len() as u64));
            }
        }
        out
    }

    /// The catalog of a whole folder, as a full build makes it.
    fn build(files: &[(String, String, u64)], rules: &Rules, modified: &str) -> String {
        let mut rows = Vec::new();
        let mut index_texts = BTreeMap::new();
        for (path, text, bytes) in files.iter().filter(|(p, _, _)| !rules.skipped(p)) {
            rows.push(Row::new(path, parse(path, text), modified, *bytes));
            if rules.is_index(path) {
                index_texts.insert(path.clone(), text.clone());
            }
        }
        let paths: BTreeSet<String> = rows.iter().map(|r| r.path.clone()).collect();
        let found = summaries(&index_texts, &paths);
        for row in &mut rows {
            row.summary = found.get(&row.path).cloned();
        }
        file_text("2026-12-04T03:20:00Z", &rows)
    }

    #[test]
    fn the_catalog_of_the_test_folder_is_the_one_of_the_script() {
        // tests/catalog/expected.jsonl is the output of build_index.py --full on
        // this folder, with every file changed at 2026-11-30 00:54 UTC.
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/catalog");
        let made = build(
            &tree_files(&base.join("tree")),
            &owner_rules(),
            "2026-11-30T00:54:00Z",
        );
        let expected = fs::read_to_string(base.join("expected.jsonl")).unwrap();
        for (made, expected) in made.lines().zip(expected.lines()) {
            assert_eq!(made, expected);
        }
        assert_eq!(made, expected);
    }

    #[test]
    fn the_skip_rules_hold_a_path_and_all_below_it() {
        let rules = owner_rules();
        for p in [
            "journal/2026.org",
            "journal/x/y.md",
            ".backup/a.md",
            ".obsidian/a.md",
            "kb/.hidden/a.md",
            "proposals/items/a.md",
            "proposals/marks/2026/11/a.md",
            "beorg-customize-init.org",
            "a.txt",
            "a.org~",
        ] {
            assert!(rules.skipped(p), "{p}");
        }
        for p in [
            "proposals/proposals-settings.md",
            "kb/a.md",
            "journal.md",
            "health/items/a.md",
        ] {
            assert!(!rules.skipped(p), "{p}");
        }
        assert!(rules.skipped_folder("journal") && !rules.skipped_folder("proposals"));
        // With no settings, only the dot names and the files that are not notes.
        let none = Rules::new("", "");
        assert!(!none.skipped("journal/2026.org") && none.skipped(".backup/a.md"));
        assert!(!none.is_index("org-index.md") && owner_rules().is_index("kb/kb-index.md"));
    }

    #[test]
    fn a_heading_takes_levels_1_to_3_and_keeps_c_sharp() {
        let facts = parse(
            "kb/l.md",
            "# T\n## A\n#### Deep\n## Notes on C#\n### F# ##\n```\n# no\n```\n",
        );
        assert_eq!(facts.headings, ["T", "A", "Notes on C#", "F#"]);
        let org = parse(
            "kb/l.org",
            "* A :x:y:\n**** Deep\n#+begin_src\n* no\n#+END_SRC\n** B\n",
        );
        assert_eq!(org.headings, ["A", "B"]);
    }

    #[test]
    fn links_come_once_and_never_from_code() {
        let facts = parse(
            "kb/l.md",
            "See [[a]], [[a|again]], [[b#H]] and [[c\\|T]].\n\n    [[indented]]\n\n`[[inline]]`\n~~~\n[[fenced]]\n~~~\n[[d.md]]\n",
        );
        assert_eq!(facts.links, ["a", "b", "c", "d"]);
    }

    #[test]
    fn the_title_comes_from_the_front_matter_then_the_first_heading_then_the_name() {
        assert_eq!(
            parse("k/a.md", "---\ntitle: \"Real\"\n---\n# Other\n").title,
            "Real"
        );
        assert_eq!(parse("k/a.md", "# A plain note\n").title, "A plain note");
        assert_eq!(parse("k/bare.md", "Text only.\n").title, "bare");
        let list = parse(
            "k/l.md",
            "---\ntitle: 'It''s'\ntags:\n  - one\n  - two\n---\n",
        );
        assert_eq!(
            (list.title.as_str(), list.tags),
            ("It's", vec!["one".to_string(), "two".to_string()])
        );
    }

    #[test]
    fn the_date_comes_from_the_name() {
        assert_eq!(
            name_date("d/diet-2026-11-30.md").as_deref(),
            Some("2026-11-30")
        );
        assert_eq!(
            name_date("s/summary-2026-11.md").as_deref(),
            Some("2026-11")
        );
        assert_eq!(name_date("s/x12026-11-30.md"), None);
        assert_eq!(name_date("s/plain.md"), None);
    }

    #[test]
    fn a_line_is_written_as_python_writes_it() {
        let mut row = Row::new(
            "a/b \"c\".md",
            parse("a/b.md", "# Ünï\n"),
            "2026-12-01T09:00:00Z",
            7,
        );
        row.summary = Some("x".into());
        assert_eq!(
            row.line(),
            "{\"path\": \"a/b \\\"c\\\".md\", \"title\": \"Ünï\", \"tags\": [], \"date\": null, \
             \"modified\": \"2026-12-01T09:00:00Z\", \"bytes\": 7, \"headings\": [\"Ünï\"], \
             \"links\": [], \"summary\": \"x\"}"
        );
        assert_eq!(minute_utc(1_796_000_059), "2026-11-30T00:54:00Z");
    }

    #[test]
    fn the_compare_names_each_difference_and_skips_the_time() {
        let head = |t: &str| format!("{}\n", header_line(t, 2));
        let a = head("2026-12-04T03:20:00Z")
            + "{\"path\": \"a.md\", \"title\": \"A\"}\n{\"path\": \"b.md\", \"title\": \"B\"}\n";
        let b = head("2026-12-05T03:20:00Z")
            + "{\"path\": \"a.md\", \"title\": \"A2\"}\n{\"path\": \"c.md\", \"title\": \"C\"}\n";
        assert_eq!(
            compare(&a, &a.replace("03:20", "04:00"), "x", "y").unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            compare(&a, &b, "script", "orgthread").unwrap(),
            [
                "differs: a.md: title",
                "only in script: b.md",
                "only in orgthread: c.md"
            ]
        );
        assert!(compare("not json\n", &a, "x", "y").is_err());
    }
}
