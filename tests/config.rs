//! The settings as a person meets them: the check at start, `config --check`,
//! and `config` with no terminal. Each test runs a copy of the program in its
//! own folder, with its own `.env`, and an empty environment.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

struct Place {
    /// The folder of the copy of the program, with its `.env`.
    program: PathBuf,
    /// The notes.
    root: PathBuf,
}

impl Place {
    fn new(env: &str) -> Place {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let base =
            std::env::temp_dir().join(format!("orgthread-config-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("program")).unwrap();
        fs::create_dir_all(base.join("notes/org")).unwrap();
        fs::create_dir_all(base.join("home")).unwrap();
        let base = fs::canonicalize(base).unwrap();
        fs::copy(
            env!("CARGO_BIN_EXE_orgthread"),
            base.join("program/orgthread"),
        )
        .unwrap();
        let place = Place {
            program: base.join("program"),
            root: base.join("notes"),
        };
        place.write_env(env);
        place
    }

    fn write_env(&self, env: &str) {
        let text = env.replace("{root}", self.root.to_str().unwrap());
        fs::write(self.program.join(".env"), text).unwrap();
    }

    fn env_text(&self) -> String {
        fs::read_to_string(self.program.join(".env")).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(self.program.join("orgthread"));
        c.args(args)
            .env_clear()
            .env("HOME", self.root.with_file_name("home"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    fn run(&self, args: &[&str], input: &[u8]) -> Output {
        let mut child = self.command(args).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input);
        child.wait_with_output().unwrap()
    }

    fn note(&self) -> String {
        self.root.join("org/a.md").to_str().unwrap().to_string()
    }
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

const GOOD: &str = "ORGTHREAD_ROOT={root}\nORGTHREAD_OWNER=Ana\n";

#[test]
fn a_wrong_value_in_env_stops_every_command_with_code_2_and_names_it() {
    let p = Place::new(&format!("{GOOD}ORGTHREAD_UPLOAD_MB=abc\n"));
    let note = p.note();
    let commands: [&[&str]; 7] = [
        &["write", &note, "--who", "chat"],
        &["read", &note, "--who", "chat"],
        &["list", p.root.to_str().unwrap()],
        &["watch", "--once"],
        &["serve"],
        &["fingerprint", &note],
        &["password-hash"],
    ];
    for args in commands {
        let o = p.run(args, b"new\n");
        assert_eq!(code(&o), 2, "{args:?}: {o:?}");
        assert!(
            err(&o).contains("ORGTHREAD_UPLOAD_MB needs a whole number of MB, not abc"),
            "{args:?}: {}",
            err(&o)
        );
        assert!(err(&o).contains("orgthread config --check"), "{}", err(&o));
    }
    assert!(!p.root.join("org/a.md").exists(), "nothing was written");
    // Help and version read no setting, so they still run.
    for args in [["--help"], ["--version"]] {
        assert_eq!(code(&p.run(&args, b"")), 0, "{args:?}");
    }
}

#[test]
fn a_wrong_value_in_the_environment_stops_too() {
    let p = Place::new(GOOD);
    let o = p
        .command(&["read", &p.note(), "--who", "chat"])
        .env("ORGTHREAD_STORAGE", "Dropbox")
        .output()
        .unwrap();
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(err(&o).contains("ORGTHREAD_STORAGE needs dropbox or local, not Dropbox"));
}

#[test]
fn a_wrong_secret_is_named_but_never_shown() {
    let p = Place::new(&format!(
        "{GOOD}ORGTHREAD_LOGIN_HASH=invented-secret-hash\n"
    ));
    let o = p.run(&["list", p.root.to_str().unwrap()], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(err(&o).contains("ORGTHREAD_LOGIN_HASH"), "{}", err(&o));
    assert!(!err(&o).contains("invented-secret-hash"), "{}", err(&o));
    let o = p.run(&["config", "--check"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(!out(&o).contains("invented-secret-hash"), "{}", out(&o));
}

#[test]
fn right_values_in_env_work_as_before() {
    let p = Place::new(&format!(
        "{GOOD}ORGTHREAD_UPLOAD_MB=5\nORGTHREAD_READ_ONLY=org/fixed\nORGTHREAD_DENY=org/private\n# a comment\nORGTHREAD_OWNR=typo\n"
    ));
    let o = p.run(&["write", &p.note(), "--who", "chat"], b"new\n");
    assert_eq!(code(&o), 0, "{o:?}");
    assert_eq!(
        fs::read_to_string(p.root.join("org/a.md")).unwrap(),
        "new\n"
    );
    // The limits of .env hold, as before.
    fs::create_dir_all(p.root.join("org/fixed")).unwrap();
    let fixed = p.root.join("org/fixed/b.md");
    let o = p.run(&["write", fixed.to_str().unwrap(), "--who", "chat"], b"x\n");
    assert_eq!(code(&o), 2, "{o:?}");
    fs::create_dir_all(p.root.join("org/private")).unwrap();
    fs::write(p.root.join("org/private/c.md"), "closed\n").unwrap();
    let closed = p.root.join("org/private/c.md");
    let o = p.run(&["read", closed.to_str().unwrap(), "--who", "chat"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    // The environment wins over .env, as before.
    let o = p
        .command(&["read", closed.to_str().unwrap(), "--who", "chat"])
        .env("ORGTHREAD_DENY", "")
        .output()
        .unwrap();
    assert_eq!(code(&o), 0, "{o:?}");
    assert_eq!(out(&o), "closed\n");
}

#[test]
fn the_check_lists_the_settings_of_its_door_and_where_they_come_from() {
    let p = Place::new(&format!(
        "{GOOD}ORGTHREAD_DROPBOX_TOKEN=invented-token-55aa\nORGTHREAD_OWNR=typo\n"
    ));
    let o = p
        .command(&["config", "--check"])
        .env("ORGTHREAD_UPLOAD_MB", "30")
        .output()
        .unwrap();
    assert_eq!(code(&o), 0, "{o:?}");
    let text = out(&o);
    for name in [
        "ORGTHREAD_ROOT",
        "ORGTHREAD_LOCK_DIR",
        "ORGTHREAD_SEARCH_MB",
        "ORGTHREAD_LOGIN_HASH",
    ] {
        assert!(text.contains(name), "{name}: {text}");
    }
    // A local door shows no Dropbox setting, and counts the one that is set.
    assert!(!text.contains("ORGTHREAD_DROPBOX"), "{text}");
    assert!(
        text.contains("1 Dropbox setting is set but not used with local"),
        "{text}"
    );
    assert!(text.contains("Ana  (.env)"), "{text}");
    assert!(text.contains("30  (environment)"), "{text}");
    assert!(text.contains("250  (default)"), "{text}");
    assert!(!text.contains("invented-token"), "{text}");
    assert!(text.contains("ORGTHREAD_OWNR"), "{text}");
    assert!(
        text.ends_with("All settings of this door are fine.\n"),
        "{text}"
    );
    // It changes nothing.
    assert!(
        p.env_text()
            .contains("ORGTHREAD_DROPBOX_TOKEN=invented-token-55aa\n")
    );
    let names: Vec<_> = fs::read_dir(&p.program)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|n| !n.starts_with(".env.")),
        "no copy: {names:?}"
    );
}

/// Decision 5: a wrong value of the other door stops no command, and the
/// check names it as a warning, with code 0.
#[test]
fn a_wrong_value_of_the_other_door_stops_nothing() {
    let p = Place::new(&format!("{GOOD}ORGTHREAD_DROPBOX_API=ftp://invented\n"));
    let o = p.run(&["write", &p.note(), "--who", "chat"], b"new\n");
    assert_eq!(code(&o), 0, "{o:?}");
    let o = p.run(&["config", "--check"], b"");
    assert_eq!(code(&o), 0, "{o:?}");
    assert!(
        out(&o).contains("warning: ORGTHREAD_DROPBOX_API needs an address"),
        "{}",
        out(&o)
    );
    // With dropbox, the same value stops every command.
    p.write_env(
        "ORGTHREAD_STORAGE=dropbox\nORGTHREAD_DROPBOX_API=ftp://invented\nORGTHREAD_ROOT=\n",
    );
    let o = p.run(&["list", "/org"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(
        err(&o).contains("ORGTHREAD_DROPBOX_API needs an address"),
        "{}",
        err(&o)
    );
    // And the empty root of the local door is only a warning there.
    assert!(!err(&o).contains("ORGTHREAD_ROOT"), "{}", err(&o));
    let o = p.run(&["config", "--check"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(out(&o).contains("warning: ORGTHREAD_ROOT"), "{}", out(&o));
}

#[test]
fn the_check_ends_with_code_2_on_a_wrong_value() {
    let p = Place::new(&format!("{GOOD}ORGTHREAD_LISTEN_ANYWHERE=true\n"));
    let o = p.run(&["config", "--check"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
    let text = out(&o);
    assert!(
        text.contains("wrong: ORGTHREAD_LISTEN_ANYWHERE needs yes or no, not true"),
        "{text}"
    );
    assert!(text.contains("1 wrong."), "{text}");
}

#[test]
fn the_screen_needs_a_terminal_and_changes_nothing_without_one() {
    let p = Place::new(GOOD);
    let o = p.run(&["config"], b"s\nq\n");
    assert_eq!(code(&o), 2, "{o:?}");
    assert!(err(&o).contains("config needs a terminal"), "{}", err(&o));
    assert!(err(&o).contains("config --check"), "{}", err(&o));
    assert_eq!(
        p.env_text(),
        GOOD.replace("{root}", p.root.to_str().unwrap())
    );
    // The screen opens with a wrong value too, to fix it: no stop at start.
    p.write_env("ORGTHREAD_UPLOAD_MB=abc\n");
    let o = p.run(&["config"], b"");
    assert!(err(&o).contains("config needs a terminal"), "{}", err(&o));
    let o = p.run(&["config", "--wrong"], b"");
    assert_eq!(code(&o), 2, "{o:?}");
}

#[test]
fn the_help_lists_the_settings_from_the_list() {
    let p = Place::new(GOOD);
    let o = p.run(&["--help"], b"");
    assert_eq!(code(&o), 0, "{o:?}");
    let text = out(&o);
    for name in [
        "ORGTHREAD_ROOT",
        "ORGTHREAD_DROPBOX_API",
        "ORGTHREAD_DROPBOX_TOKEN",
        "ORGTHREAD_LOGIN_HASH",
    ] {
        assert!(text.contains(name), "{name}");
    }
    assert!(text.contains("orgthread config --check"), "{text}");
    assert!(text.contains("Folders and logs:"), "{text}");
    assert!(text.contains("Exit codes:"), "{text}");
}

/// The local door of this copy of the program, with HOME at the folder that
/// holds the program and the notes, so a path in it shows as `~`.
struct Door {
    child: std::process::Child,
    input: std::process::ChildStdin,
    output: std::io::BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Door {
    fn open(p: &Place) -> Door {
        let mut child = p
            .command(&["serve"])
            .env("HOME", p.program.parent().unwrap())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Door {
            input: child.stdin.take().unwrap(),
            output: std::io::BufReader::new(child.stdout.take().unwrap()),
            child,
            next: 0,
        }
    }

    fn call(&mut self, tool: &str, arguments: serde_json::Value) -> serde_json::Value {
        use std::io::BufRead;
        self.next += 1;
        let message = serde_json::json!({"jsonrpc": "2.0", "id": self.next, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}});
        writeln!(self.input, "{message}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn text(answer: &serde_json::Value) -> String {
    answer["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .to_string()
}

const HASH: &str = "4f1c0a9b8e7d6c5b4a39281706f5e4d3c2b1a0f9e8d7c6b5a4938271605f4e3d";

#[test]
fn the_tool_config_shows_the_values_in_effect_masked_and_names_a_changed_file() {
    let p = Place::new(&format!(
        "{GOOD}ORGTHREAD_DENY=org/private\n\
         ORGTHREAD_EMBED_URL=https://ana:pw1@embed.example.com/v1?key=k1\n\
         ORGTHREAD_EMBED_KEY=invented-key-77\n\
         ORGTHREAD_LOGIN_HASH={HASH}\n\
         ORGTHREAD_PUBLIC_URL=https://notes.example.com/invented-door-path\n\
         ORGTHREAD_DROPBOX_API=ftp://ana:pw1@api.example.com/?key=k2\n\
         ORGTHREAD_DROPBOX_TOKEN=invented-token-88\n"
    ));
    let base = p.program.parent().unwrap().to_str().unwrap().to_string();
    let mut door = Door::open(&p);
    let answer = door.call("config", serde_json::json!({}));
    let said = text(&answer);
    // A wrong value of the other door is no failed call.
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    assert!(
        said.contains("warning: ORGTHREAD_DROPBOX_API needs"),
        "{said}"
    );
    assert!(said.contains("settings of ~/program/.env"), "{said}");
    assert!(said.contains("~/notes  (.env)"), "{said}");
    assert!(said.contains("Ana  (.env)"), "{said}");
    assert!(said.contains("org/private  (.env)"), "{said}");
    assert!(said.contains("250  (default)"), "{said}");
    assert!(
        said.contains("https://<user and password>@embed.example.com/v1?<query>  (.env)"),
        "{said}"
    );
    assert!(said.contains("<secret path: 18 signs>"), "{said}");
    assert!(!said.contains("Differs"), "{said}");
    let all = answer.to_string();
    for secret in [
        base.as_str(),
        "ana:",
        "pw1",
        "k1",
        "k2",
        "invented-key",
        "invented-token",
        "invented-door-path",
        HASH,
    ] {
        assert!(!all.contains(secret), "{secret} in {all}");
    }
    let data = &answer["result"]["structuredContent"];
    assert_eq!(data["tool"], "config");
    assert!(data["rows"].as_array().unwrap().len() > 40, "{data}");

    // The owner opens the closed folder in .env. The door still uses the
    // old value, and says so.
    p.write_env(&p.env_text().replace("ORGTHREAD_DENY=org/private\n", ""));
    let said = text(&door.call("config", serde_json::json!({})));
    assert!(said.contains("org/private  (.env)"), "{said}");
    assert!(
        said.contains("Differs from .env: ORGTHREAD_DENY. Restart the door to use the file.\n"),
        "{said}"
    );
    // The terminal reads the file anew, and shows the same masks.
    let o = p
        .command(&["config", "--check"])
        .env("HOME", p.program.parent().unwrap())
        .output()
        .unwrap();
    let check = out(&o);
    assert!(check.contains("settings of ~/program/.env"), "{check}");
    let deny = check
        .lines()
        .find(|l| l.contains("ORGTHREAD_DENY"))
        .unwrap();
    assert!(deny.ends_with("(default)"), "{check}");
    assert!(!check.contains("pw1") && !check.contains(&base), "{check}");
}

/// A line of the write log, at a time in minutes before now.
fn log_line(minutes: u64, outcome: &str, path: &str, who: &str, eighth: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = now - minutes * 60;
    let (days, rest) = (at / 86_400, at % 86_400);
    // The days since 1970 to a date, as Howard Hinnant's civil_from_days.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let time = format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    );
    let tail = if eighth.is_empty() {
        String::new()
    } else {
        format!("\t{eighth}")
    };
    format!("{time}\t{outcome}\t{path}\t{who}\t-\tabc\t42{tail}\n")
}

#[test]
fn the_tool_watch_shows_the_rows_of_open_paths_and_never_a_file_text() {
    let p = Place::new(&format!("{GOOD}ORGTHREAD_DENY=org/private\n"));
    fs::write(p.root.join("org/a.md"), "invented file text 42\n").unwrap();
    let long_who = "w".repeat(120);
    let mut log = String::new();
    // An old row of a path that the rule closes now.
    log.push_str(&log_line(300, "written", "org/private/old.md", "chat", ""));
    for i in 0..35 {
        log.push_str(&log_line(
            100 - i,
            "written",
            &format!("org/n{i}.md"),
            "chat",
            "",
        ));
    }
    log.push_str(&log_line(
        9,
        "copied",
        "org/copy.md",
        "chat",
        "/org/private/source.md",
    ));
    log.push_str(&log_line(
        8,
        "move-done",
        "org/moved.md",
        "chat",
        "/org/private/old-name.md",
    ));
    log.push_str(&log_line(7, "changed", "org/private/c.md", "chat", ""));
    log.push_str(&log_line(2, "written", "org/a.md", &long_who, ""));
    fs::create_dir_all(p.program.join("state")).unwrap();
    fs::write(p.program.join("state/writes.log"), log).unwrap();
    let locks = p.program.join(".locks");
    fs::create_dir_all(&locks).unwrap();
    fs::write(locks.join("org--a.md.lock"), "orgthread chat now pid 1\n").unwrap();
    fs::write(
        locks.join("org--private--x.md.lock"),
        "orgthread chat now pid 2\n",
    )
    .unwrap();
    fs::write(locks.join("org--private--x.md.9.rescue"), "kept text\n").unwrap();

    let mut door = Door::open(&p);
    let answer = door.call("watch", serde_json::json!({}));
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let said = text(&answer);
    let lines: Vec<&str> = said.lines().collect();
    assert!(lines[0].contains(" · local folder"), "{said}");
    assert_eq!(lines[1], "door: local · writes of the Mac only");
    assert!(
        lines[2].starts_with("now: ") && lines[2].ends_with(" Vienna time"),
        "{said}"
    );
    assert!(said.contains("  org/a.md  held "), "{said}");
    assert!(said.contains("1 file left in the lock folder"), "{said}");
    assert!(
        said.contains("Latest writes and refusals: 30 of 36, newest first"),
        "{said}"
    );
    assert!(said.contains("2 min ago  written"), "{said}");
    let cut = format!("by {}…\n", "w".repeat(79));
    assert!(said.contains(&cut), "{said}");
    let all = answer.to_string();
    for hidden in [
        "private",
        "rescue",
        "kept text",
        "invented file text",
        "pid 1",
        &long_who,
        p.program.parent().unwrap().to_str().unwrap(),
    ] {
        assert!(!all.contains(hidden), "{hidden} in {all}");
    }
    let rows = answer["result"]["structuredContent"]["rows"]
        .as_array()
        .unwrap();
    assert_eq!(rows.len(), 30);
    assert_eq!(rows[0]["path"], "org/a.md");
    assert_eq!(rows[0]["color"], "blue");

    let all_rows = door.call("watch", serde_json::json!({"max": 200}));
    assert!(
        text(&all_rows).contains(": 36 of 36,"),
        "{}",
        text(&all_rows)
    );
    let refused = door.call("watch", serde_json::json!({"max": 201}));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    // The tool only reads: the log and the locks are as before.
    assert!(locks.join("org--private--x.md.lock").exists());
    assert!(
        fs::read_to_string(p.program.join("state/writes.log"))
            .unwrap()
            .lines()
            .count()
            == 40
    );
}
