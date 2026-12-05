//! Search by meaning and the catalog, through the real program, on invented
//! notes, with a fake embedder on this machine. No call leaves the machine.

mod fake_embedder;

use fake_embedder::Fake;
use orgthread::store::Store;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

struct Place {
    root: PathBuf,
    fake: Fake,
}

impl Place {
    fn new() -> Place {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("orgthread-meaning-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["org/.locks", "org/notes/index", "state"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let place = Place {
            root: fs::canonicalize(root).unwrap(),
            fake: Fake::start(),
        };
        place.note(
            "garden/water.md",
            "# Watering\n\nWater the tomatoes at dawn, twice a week in summer.\n",
        );
        place.note("garden/soil.md", "# Soil\n\nLoose soil with compost.\n");
        place.note(
            "journal/2026-12-01.md",
            "A private day. I forgot to water the plants.\n",
        );
        place.note(
            "kitchen/bread.org",
            "#+title: Bread\n* Dough\nBread needs flour, water and time.\n",
        );
        place
    }
    fn note(&self, path: &str, text: &str) {
        let file = self.root.join("org/notes").join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    fn db(&self) -> PathBuf {
        self.root.join("state/meaning.sqlite")
    }
    fn command(&self, args: &[&str], with_embedder: bool) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orgthread"));
        c.args(args)
            .env("ORGTHREAD_ROOT", &self.root)
            .env("ORGTHREAD_LOCK_DIR", self.root.join("org/.locks"))
            .env("ORGTHREAD_LOG", self.root.join("state/writes.log"))
            .env("ORGTHREAD_READS", self.root.join("state/reads"))
            .env("ORGTHREAD_VERSIONS", self.root.join("state/versions"))
            .env("ORGTHREAD_MEANING_DB", self.db())
            .env("ORGTHREAD_CATALOG_FOLDER", "/org/notes")
            .env("ORGTHREAD_CATALOG_SKIP", "journal")
            .env("ORGTHREAD_CATALOG_FILE", "/org/notes/index/catalog.jsonl")
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .env_remove("ORGTHREAD_EMBED_URL")
            .env_remove("ORGTHREAD_DENY");
        if with_embedder {
            c.env("ORGTHREAD_EMBED_URL", &self.fake.url)
                .env("ORGTHREAD_EMBED_MODEL", "fake-1")
                .env("ORGTHREAD_EMBED_KEY", "an-invented-key");
        }
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args, true).output().unwrap()
    }
    fn ask(&self, question: &str) -> String {
        let out = self.run(&["meaning", question, "--who", "test"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn the_catalog_builds_rows_vectors_and_the_plain_copy_and_leaves_the_journal_out() {
    let p = Place::new();
    let out = p.run(&["catalog"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).starts_with("full compare: read=3 removed=0 vectors=3 failed=0 copy=written"),
        "{}",
        text(&out)
    );
    let sent = p.fake.texts().join("\n");
    assert!(sent.contains("Water the tomatoes"), "{sent}");
    assert!(
        !sent.contains("private day"),
        "the journal left the machine: {sent}"
    );
    let seen = p.fake.seen.lock().unwrap();
    assert!(
        seen.keys.iter().all(|k| k == "Bearer an-invented-key"),
        "{:?}",
        seen.keys
    );
    assert!(seen.models.iter().all(|m| m == "fake-1"));
    drop(seen);
    let copy = fs::read_to_string(p.root.join("org/notes/index/catalog.jsonl")).unwrap();
    assert!(
        copy.contains("\"path\": \"garden/water.md\", \"title\": \"Watering\""),
        "{copy}"
    );
    assert!(!copy.contains("journal/"), "{copy}");
    // A second run with nothing changed reads nothing and sends nothing.
    let before = p.fake.texts().len();
    let again = p.run(&["catalog"]);
    assert!(
        text(&again).starts_with("full compare: read=0 removed=0 vectors=0 failed=0 copy=same"),
        "{}",
        text(&again)
    );
    assert_eq!(p.fake.texts().len(), before);
}

#[test]
fn catalog_list_and_file_show_the_rows_and_never_refresh() {
    let p = Place::new();
    // Before any refresh there is no catalog, and --list makes none.
    let none = p.run(&["catalog", "--list", "/org/notes"]);
    assert!(none.status.success(), "{}", text(&none));
    assert!(text(&none).starts_with("no catalog yet"), "{}", text(&none));
    assert!(!p.db().exists());
    p.run(&["catalog"]);
    let sent = p.fake.texts().len();
    let list = p.run(&["catalog", "--list", "/org/notes"]);
    assert!(list.status.success(), "{}", text(&list));
    let answer = String::from_utf8(list.stdout).unwrap();
    let paths: Vec<&str> = answer
        .lines()
        .filter(|l| l.starts_with('/'))
        .map(|l| l.split("  ").next().unwrap())
        .collect();
    assert_eq!(
        paths,
        [
            "/org/notes/garden/soil.md",
            "/org/notes/garden/water.md",
            "/org/notes/kitchen/bread.org"
        ],
        "{answer}"
    );
    assert!(answer.contains("\ncatalog as of "), "{answer}");
    let file = p.run(&["catalog", "--file", "/org/notes/garden/water.md"]);
    let row = String::from_utf8(file.stdout).unwrap();
    assert!(row.contains("\ntitle: Watering\n"), "{row}");
    assert!(row.contains("\nvectors: fake-1, made "), "{row}");
    let journal = p.run(&["catalog", "--file", "/org/notes/journal/2026-12-01.md"]);
    assert!(journal.status.success());
    assert!(
        String::from_utf8_lossy(&journal.stdout).starts_with("not in the catalog: "),
        "{}",
        text(&journal)
    );
    let too_many = p.run(&["catalog", "--list", "/org/notes", "--max", "1001"]);
    assert_eq!(too_many.status.code(), Some(2), "{}", text(&too_many));
    // Neither form sent anything to the embedder, so neither refreshed.
    assert_eq!(p.fake.texts().len(), sent);
}

#[test]
fn a_question_in_german_finds_the_english_note_and_the_answer_ends_with_its_freshness() {
    let p = Place::new();
    p.run(&["catalog"]);
    let answer = p.ask("Wie oft soll ich die Tomaten gießen?");
    let first = answer.lines().next().unwrap();
    assert!(
        first.ends_with("/org/notes/garden/water.md  # Watering"),
        "{answer}"
    );
    assert!(
        answer
            .lines()
            .nth(1)
            .unwrap()
            .contains("Water the tomatoes at dawn"),
        "{answer}"
    );
    let last = answer.lines().last().unwrap();
    assert!(last.starts_with("vectors as of "), "{answer}");
    assert!(!answer.contains("journal"), "{answer}");
    // The log names the folder and the number of files, never the question.
    let log = fs::read_to_string(p.root.join("state/writes.log")).unwrap();
    let line = log
        .lines()
        .find(|l| l.contains("searched-meaning"))
        .unwrap();
    assert!(line.contains("\t/org/notes\ttest\t"), "{line}");
    assert!(!log.contains("Tomaten"), "{log}");
}

#[test]
fn a_note_is_findable_after_a_save() {
    let p = Place::new();
    p.run(&["catalog"]);
    assert!(!p.ask("Brot").lines().next().unwrap().contains("baking.md"));
    p.note(
        "kitchen/baking.md",
        "# Baking\n\nRye bread, bread, bread with sourdough.\n",
    );
    let out = p.run(&["catalog"]);
    assert!(
        text(&out).starts_with("full compare: read=1 removed=0 vectors=1"),
        "{}",
        text(&out)
    );
    let answer = p.ask("Brot");
    assert!(
        answer
            .lines()
            .next()
            .unwrap()
            .contains("/org/notes/kitchen/baking.md"),
        "{answer}"
    );
}

#[test]
fn a_folder_narrows_the_search_and_a_closed_folder_is_refused() {
    let p = Place::new();
    p.run(&["catalog"]);
    let kitchen = p.root.join("org/notes/kitchen");
    let out = p.run(&[
        "meaning",
        "water",
        "--who",
        "t",
        "--folder",
        kitchen.to_str().unwrap(),
    ]);
    let answer = String::from_utf8(out.stdout).unwrap();
    assert!(
        answer.starts_with("") && answer.contains("/org/notes/kitchen/bread.org"),
        "{answer}"
    );
    assert!(!answer.contains("garden"), "{answer}");
    let closed = p
        .command(
            &[
                "meaning",
                "water",
                "--who",
                "t",
                "--folder",
                kitchen.to_str().unwrap(),
            ],
            true,
        )
        .env("ORGTHREAD_DENY", "/org/notes/kitchen")
        .output()
        .unwrap();
    assert_eq!(closed.status.code(), Some(2), "{}", text(&closed));
}

#[test]
fn a_path_closed_by_deny_is_gone_after_a_restart_of_the_door() {
    let p = Place::new();
    p.run(&["catalog"]);
    let paths = || Store::open(&p.db()).unwrap().paths().unwrap();
    assert!(paths().contains(&"garden/water.md".to_string()));
    // The door starts with the garden closed. It deletes the rows before it answers.
    let port = 30_000 + (std::process::id() % 20_000) as u16;
    let mut door = p
        .command(&["serve", "--http", &format!("127.0.0.1:{port}")], true)
        .env("ORGTHREAD_PUBLIC_URL", "https://door.example.com")
        .env("ORGTHREAD_LOGIN_HASH", "0".repeat(64))
        .env("ORGTHREAD_LOGINS", p.root.join("state/logins.json"))
        .env("ORGTHREAD_DENY", "/org/notes/garden")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut up = false;
    for _ in 0..250 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            up = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = paths();
    let _ = door.kill();
    let _ = door.wait();
    assert!(up, "the door did not start");
    assert!(
        left.iter().all(|path| !path.starts_with("garden")),
        "{left:?}"
    );
    assert!(left.contains(&"kitchen/bread.org".to_string()), "{left:?}");
    // And a search with the garden closed never shows it.
    let answer = p
        .command(&["meaning", "water", "--who", "t"], true)
        .env("ORGTHREAD_DENY", "/org/notes/garden")
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&answer.stdout).contains("garden"));
}

#[test]
fn with_no_embedder_set_no_call_leaves_and_meaning_is_off() {
    let p = Place::new();
    let out = p.command(&["catalog"], false).output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).starts_with("full compare: read=3 removed=0 vectors=0 failed=0 copy=written"),
        "{}",
        text(&out)
    );
    assert!(p.fake.texts().is_empty());
    let off = p
        .command(&["meaning", "water", "--who", "t"], false)
        .output()
        .unwrap();
    assert_eq!(off.status.code(), Some(2));
    assert!(
        text(&off).contains("search by meaning is off: ORGTHREAD_EMBED_URL is not set"),
        "{}",
        text(&off)
    );
    assert!(p.fake.texts().is_empty());
}

#[test]
fn the_local_door_never_lists_meaning_also_with_an_embedder() {
    use std::io::Write;
    let p = Place::new();
    let mut child = p
        .command(&["serve"], true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let messages = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"meaning","arguments":{"question":"water","who":"t"}}}"#,
        "\n",
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(messages.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let list = said.lines().next().unwrap();
    assert!(
        list.contains("\"search\"") && !list.contains("\"meaning\""),
        "{list}"
    );
    assert!(
        said.lines()
            .nth(1)
            .unwrap()
            .contains("there is no tool meaning"),
        "{said}"
    );
    assert!(p.fake.texts().is_empty());
}

#[test]
fn compare_names_each_difference_of_two_catalog_files() {
    let p = Place::new();
    p.command(&["catalog"], false).output().unwrap();
    let copy = p.root.join("org/notes/index/catalog.jsonl");
    let other = p.root.join("org/notes/index/other.jsonl");
    fs::copy(&copy, &other).unwrap();
    let same = p.run(&[
        "catalog",
        "--compare",
        copy.to_str().unwrap(),
        other.to_str().unwrap(),
    ]);
    assert_eq!(same.status.code(), Some(0), "{}", text(&same));
    let changed = fs::read_to_string(&other)
        .unwrap()
        .replace("\"title\": \"Soil\"", "\"title\": \"Earth\"");
    fs::write(&other, changed).unwrap();
    let differs = p.run(&[
        "catalog",
        "--compare",
        copy.to_str().unwrap(),
        other.to_str().unwrap(),
    ]);
    assert_eq!(differs.status.code(), Some(4), "{}", text(&differs));
    assert!(
        text(&differs).contains("garden/soil.md"),
        "{}",
        text(&differs)
    );
}
