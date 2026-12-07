//! The command zip on a local folder, with invented files.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

struct Place {
    root: PathBuf,
}

impl Place {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("orgthread-zip-{}-{n}", std::process::id()));
        fs::create_dir_all(root.join(".locks")).unwrap();
        fs::create_dir_all(root.with_extension("outside")).unwrap();
        let p = Place {
            root: fs::canonicalize(root).unwrap(),
        };
        p.put("org/a.md", b"# Root note\n");
        p.put("org/notes/x.md", b"water the tomatoes\n");
        p.put("org/notes/photo.png", b"\x89PNG picture bytes");
        p.put("org/notes/odd.txt", b"a\0b");
        p.put("org/private/s.md", b"secret diary\n");
        p.put("org/private/shared/ok.md", b"open again\n");
        p.put("org/.obsidian/app.json", b"{}\n");
        p
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn path(&self, name: &str) -> String {
        self.root.join(name).to_str().unwrap().to_string()
    }
    fn outside(&self, name: &str) -> PathBuf {
        self.root.with_extension("outside").join(name)
    }
    fn log(&self) -> String {
        fs::read_to_string(self.outside("writes.log")).unwrap_or_default()
    }
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orgthread"));
        c.args(args)
            .env("ORGTHREAD_ROOT", &self.root)
            .env("ORGTHREAD_LOCK_DIR", self.root.join(".locks"))
            .env("ORGTHREAD_LOG", self.outside("writes.log"))
            .env("ORGTHREAD_READS", self.outside("reads"))
            .env("ORGTHREAD_VERSIONS", self.outside("versions"))
            .env_remove("ORGTHREAD_ZIP_MB")
            .env_remove("ORGTHREAD_DENY")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            c.env(name, value);
        }
        c.output().unwrap()
    }
    fn zip(&self, folder: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let folder = self.path(folder);
        let mut args = vec!["zip", folder.as_str(), "--who", "chat a"];
        args.extend(extra);
        self.run(&args, env)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(self.root.with_extension("outside"));
    }
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

/// The files of a zip, by name, with their bytes.
fn unzipped(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut files = BTreeMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).unwrap();
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        files.insert(file.name().unwrap().to_string(), content);
    }
    files
}

#[test]
fn text_comes_in_full_and_anything_else_as_an_empty_stand_in() {
    let p = Place::new();
    let o = p.zip("org", &[], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let files = unzipped(&o.stdout);
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "org/a.md",
            "org/notes/odd.txt",
            "org/notes/photo.png",
            "org/notes/x.md",
            "org/private/s.md",
            "org/private/shared/ok.md",
        ]
    );
    assert_eq!(files["org/a.md"], b"# Root note\n");
    assert_eq!(files["org/notes/x.md"], b"water the tomatoes\n");
    assert!(files["org/notes/photo.png"].is_empty());
    assert!(files["org/notes/odd.txt"].is_empty());
    let summary = said(&o);
    assert!(
        summary.contains(
            "4 files in full, 2 empty stand-ins (1 a picture, a PDF or another file that is never text, 1 not text)"
        ),
        "{summary}"
    );
    // Only the stand-in that can surprise is named: not the picture.
    assert!(
        summary.contains("notes/odd.txt  empty stand-in: not text\n"),
        "{summary}"
    );
    assert!(!summary.contains("photo.png"), "{summary}");
}

#[test]
fn each_file_keeps_its_time_of_change() {
    let p = Place::new();
    let file = fs::File::options()
        .write(true)
        .open(p.root.join("org/a.md"))
        .unwrap();
    // 2026-11-07 10:00:00 UTC.
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_794_045_600);
    file.set_modified(time).unwrap();
    drop(file);
    let o = p.zip("org", &[], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(o.stdout)).unwrap();
    let entry = archive.by_name("org/a.md").unwrap();
    let t = entry.last_modified().unwrap();
    assert_eq!(
        (t.year(), t.month(), t.day(), t.hour(), t.minute()),
        (2026, 11, 7, 10, 0)
    );
}

#[test]
fn closed_paths_stay_out_and_an_opened_path_comes_only_by_its_full_name() {
    let p = Place::new();
    let deny = [("ORGTHREAD_DENY", "org/private,!org/private/shared")];
    let o = p.zip("org", &[], &deny);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let files = unzipped(&o.stdout);
    // As for list: the folder around an opened path stays closed.
    assert!(!files.keys().any(|n| n.contains("private")), "{files:?}");
    assert!(!files.values().any(|b| b.starts_with(b"secret")));
    // The opened folder by its full name works.
    let o = p.zip("org/private/shared", &[], &deny);
    assert_eq!(code(&o), 0, "{}", said(&o));
    assert_eq!(unzipped(&o.stdout)["shared/ok.md"], b"open again\n");
    // The closed folder itself is refused.
    let o = p.zip("org/private", &[], &deny);
    assert_eq!(code(&o), 2, "{}", said(&o));
    assert!(o.stdout.is_empty());
}

#[test]
fn hidden_names_come_in_only_with_all() {
    let p = Place::new();
    let o = p.zip("org", &[], &[]);
    assert!(!unzipped(&o.stdout).keys().any(|n| n.contains(".obsidian")));
    let o = p.zip("org", &["--all"], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    assert_eq!(unzipped(&o.stdout)["org/.obsidian/app.json"], b"{}\n");
}

#[test]
fn a_file_above_the_limit_is_a_stand_in_and_a_zip_above_it_is_refused() {
    let p = Place::new();
    p.put("org/notes/big.md", &vec![b'x'; 1_200_000]);
    let o = p.zip("org", &[], &[("ORGTHREAD_ZIP_MB", "1")]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    assert!(unzipped(&o.stdout)["org/notes/big.md"].is_empty());
    assert!(
        said(&o).contains("notes/big.md  empty stand-in: above the limit\n"),
        "{}",
        said(&o)
    );
    // Text that does not pack small: each file fits, the zip does not.
    let mut seed = 7u64;
    for name in ["r1.md", "r2.md", "r3.md"] {
        let text: Vec<u8> = (0..600_000)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                b'a' + (seed >> 59) as u8 % 26
            })
            .collect();
        p.put(&format!("org/notes/{name}"), &text);
    }
    let o = p.zip("org", &[], &[("ORGTHREAD_ZIP_MB", "1")]);
    assert_eq!(code(&o), 2, "{}", said(&o));
    assert!(o.stdout.is_empty());
    assert!(
        said(&o).contains("grew past the limit of 1 MB") && said(&o).contains("ORGTHREAD_ZIP_MB"),
        "{}",
        said(&o)
    );
}

#[test]
fn a_zip_writes_one_log_line_and_counts_as_no_read() {
    let p = Place::new();
    let o = p.zip("org/notes", &[], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let log = p.log();
    assert_eq!(log.lines().count(), 1, "{log}");
    let fields: Vec<&str> = log.lines().next().unwrap().split('\t').collect();
    assert_eq!(
        fields[1..],
        ["zipped", "org/notes", "chat a", "-", "-", "1"]
    );
    // A write after the zip, with no read, is refused: the zip noted no read.
    let mut c = Command::new(env!("CARGO_BIN_EXE_orgthread"));
    let write = c
        .args(["write", &p.path("org/notes/x.md"), "--who", "chat a"])
        .env("ORGTHREAD_ROOT", &p.root)
        .env("ORGTHREAD_LOCK_DIR", p.root.join(".locks"))
        .env("ORGTHREAD_LOG", p.outside("writes.log"))
        .env("ORGTHREAD_READS", p.outside("reads"))
        .env("ORGTHREAD_VERSIONS", p.outside("versions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut write.stdin.as_ref().unwrap(), b"new\n").unwrap();
    let o = write.wait_with_output().unwrap();
    assert_ne!(code(&o), 0, "{}", said(&o));
    assert_eq!(
        fs::read(p.root.join("org/notes/x.md")).unwrap(),
        b"water the tomatoes\n"
    );
}

#[test]
fn a_zip_of_a_file_or_of_nothing_is_refused() {
    let p = Place::new();
    let o = p.zip("org/a.md", &[], &[]);
    assert_eq!(code(&o), 2, "{}", said(&o));
    assert!(said(&o).contains("zip needs a folder"), "{}", said(&o));
    let o = p.zip("org/nothing", &[], &[]);
    assert_eq!(code(&o), 6, "{}", said(&o));
    let o = p.run(&["zip", "--who", "chat a"], &[]);
    assert_eq!(code(&o), 2, "{}", said(&o));
    assert!(p.log().is_empty());
}

#[test]
fn the_local_server_offers_no_zip_tool() {
    let p = Place::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_orgthread"))
        .arg("serve")
        .env("ORGTHREAD_ROOT", &p.root)
        .env("ORGTHREAD_LOCK_DIR", p.root.join(".locks"))
        .env("ORGTHREAD_LOG", p.outside("writes.log"))
        .env("ORGTHREAD_READS", p.outside("reads"))
        .env("ORGTHREAD_VERSIONS", p.outside("versions"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let folder = p.path("org");
    let calls = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}}\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{{\"name\":\"zip\",\"arguments\":{{\"folder\":\"{folder}\",\"who\":\"a\"}}}}}}\n"
    );
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), calls.as_bytes()).unwrap();
    let o = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(
        lines[0].contains("\"read\"") && !lines[0].contains("\"zip\""),
        "{out}"
    );
    assert!(lines[1].contains("there is no tool zip"), "{out}");
    assert!(p.log().is_empty());
}

#[test]
fn an_empty_folder_comes_as_a_folder_entry() {
    // Bug of 2026-12-06: /org/.backup was empty and /org/.locks held only an
    // empty .claude/, so neither came into the zip, and the org doctor said
    // that both were missing.
    let p = Place::new();
    fs::create_dir_all(p.root.join("org/.backup")).unwrap();
    fs::create_dir_all(p.root.join("org/.locks/.claude")).unwrap();
    fs::create_dir_all(p.root.join("org/empty/inner")).unwrap();
    let o = p.zip("org", &["--all"], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let files = unzipped(&o.stdout);
    for folder in ["org/.backup/", "org/.locks/.claude/", "org/empty/inner/"] {
        assert!(
            files.contains_key(folder),
            "{folder} is missing: {:?}",
            files.keys()
        );
        assert!(files[folder].is_empty());
    }
    // Only the deepest empty folder gets an entry, and a folder with a file gets none.
    assert!(!files.contains_key("org/empty/"), "{:?}", files.keys());
    assert!(!files.contains_key("org/notes/"), "{:?}", files.keys());
    // The files still come as before.
    assert_eq!(files["org/a.md"], b"# Root note\n");
}

#[test]
fn an_empty_hidden_folder_stays_out_without_all() {
    let p = Place::new();
    fs::create_dir_all(p.root.join("org/.backup")).unwrap();
    fs::create_dir_all(p.root.join("org/empty")).unwrap();
    let o = p.zip("org", &[], &[]);
    assert_eq!(code(&o), 0, "{}", said(&o));
    let files = unzipped(&o.stdout);
    assert!(
        !files.keys().any(|k| k.contains(".backup")),
        "{:?}",
        files.keys()
    );
    assert!(files.contains_key("org/empty/"), "{:?}", files.keys());
}
