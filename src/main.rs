use jiff::tz::TimeZone;
use orgthread::catalog::{self, Rules};
use orgthread::copy;
use orgthread::delete;
use orgthread::device;
use orgthread::device_door::{self, DeviceDoor};
use orgthread::door_log::{self, DoorLog};
use orgthread::dropbox::Dropbox;
use orgthread::embed::{Embedder, WebEmbedder};
use orgthread::fingerprint::{Fingerprinter, fingerprint};
use orgthread::folder_zip;
use orgthread::list::{self, Options, Target};
use orgthread::live::{DropboxFeed, Feed, Live, PollFeed, Setup};
use orgthread::log;
use orgthread::login::Login;
use orgthread::meaning::{self, Question, Search};
use orgthread::mv;
use orgthread::patch::{self, Patch};
use orgthread::reads::Reads;
use orgthread::refresh::{self, Refresh};
use orgthread::screen;
use orgthread::search::{self, Query};
use orgthread::serve;
use orgthread::settings::{self, program_folder};
use orgthread::shelf;
use orgthread::stop;
use orgthread::storage::{Expect, LocalFolder, Storage, new_folders, still_there};
use orgthread::store::{Store, key};
use orgthread::transfer;
use orgthread::versions::Versions;
use orgthread::write::{self, Outcome, Refusal, exit};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
orgthread reads and writes a plain text file the same way every time.

For an agent:

  orgthread read <file> --who <name>             prints the exact text
  orgthread read <file> --who <name> --to <copy> saves an exact copy instead
  orgthread write <file> --who <name>            < the whole new text
  orgthread patch <file> --who <name>            < only the changes, as JSON
  orgthread list <folder>...                     the size, time and name of each entry
  orgthread search <text> <folder> --who <name>  each line that holds the text, in a folder
  orgthread meaning <question> --who <name>      the paragraphs closest in meaning, also in
                                                 another language, with --folder <f> and --max <n>
  orgthread download <file> --who <name> --to <copy>
                                                 any file, also not text, as exact bytes
  orgthread upload <file> --who <name>           < any file, with the rules of write
  orgthread zip <folder> --who <name> > <copy>   one zip of a folder: text files in full,
                                                 other files as empty stand-ins
  orgthread delete <file> --who <name>           one file, only the version this name saw
  orgthread copy <file> <new> --who <name>       one file to a new name, never over a file
  orgthread move <file> <new> --who <name>       one file to a new name, also a rename, never over a file

Give the same name each time. To change a file, read it first. A new file needs
no read. orgthread remembers what each name read, and it refuses a write when
the file changed since. The agent never handles anything else.

For a chat with no shell:

  orgthread serve                                the same read, write, patch, delete, copy, move, list and search, as MCP tools,
                                                 and version: the build, the door, the storage, the tools
  orgthread serve --http <address>               also download, upload and zip, through one-time links

For a device, such as an e-reader, through a door of its own:

  orgthread serve --http <address> --device      only list, read and patch, on the paths of
                                                 ORGTHREAD_DEVICE_READ and ORGTHREAD_DEVICE_PATCH,
                                                 and only list in ORGTHREAD_DEVICE_LIST, and
                                                 download, upload and trash only where
                                                 ORGTHREAD_DEVICE_DOWNLOAD, _UPLOAD and _TRASH say
  orgthread device pair <name>                   a code of 8 signs for the device, in a terminal only
  orgthread device list                          the paired devices, with no token
  orgthread device revoke <name>                 ends the token of a device at once

For a person:

  orgthread watch                                the screen; Enter shows a diff, r reverts after y
  orgthread watch --once                         the same screen, as plain text
  orgthread fingerprint <file>                   the content hash Dropbox reports
  orgthread serve [--http <address>]             the MCP tools, for a chat with no shell
  orgthread config                               the settings, on a screen
  orgthread config --check                       the settings, checked, as plain text
  orgthread catalog                              one full refresh of the catalog and its vectors
  orgthread catalog --list <folder>              the rows of the catalog in a folder, at every depth,
                                                 200 by default, with --max <n> up to 1000
  orgthread catalog --file <path>                the full row of one .md or .org file
  orgthread catalog --compare <file> <file>      the rows that differ in two catalog files

Options of write: --size <bytes> refuses text of any other length, so a cut-off
pipe cannot replace a whole file.

New folders: write, upload, copy and move make every missing folder of the
path. The answer names them, for example:
  written: new/deep/a.md, 3 bytes, new folders: new, new/deep
The log gets one line made-folder per new folder, the outer one first, right
before the line of the file. With ORGTHREAD_FIXED_FOLDERS set, a new folder
directly inside one of its folders is refused, code 2, and nothing is made.
Deeper new folders are fine. A new folder that ORGTHREAD_DENY closes, or the
folder that a rule with ! opens, is refused too, code 2, before any change.
The owner makes such a folder by hand. New folders inside the open folder are
fine.

Closed paths: a rule of ORGTHREAD_DENY with ! in front opens a path inside a
closing rule, for example /notes/private,!/notes/private/shared. Of all rules
that hold a path, the one with the most parts decides, and the order does not
count. So /notes/private/shared/secret in the list closes that folder again.
Capitals do not count. An opening rule must lie inside a closing rule, and may
not be the same path, be empty, or hold an empty part, . or .. A closing rule
inside an opening rule may not hold an empty part, . or .. either. Else every
command but config stops with code 2. The folder around it stays closed: a list
of /notes leaves out private/, and a list or search of /notes/private is
refused, code 2. So a chat reaches the open folder only by its full name.
ORGTHREAD_ALLOW is checked first, and ORGTHREAD_READ_ONLY after. Inside the
open folder, ORGTHREAD_BINARY_ALLOW, ORGTHREAD_DELETE_ALLOW and
ORGTHREAD_MOVE_ALLOW still count.

A patch is one JSON object: edits, a list of {old, new}, and append. Each edit
replaces its exact old text, whole lines with their newlines, which must occur
once. If it occurs more than once, add a line that differs, or give line, the
number where it starts. append adds lines at the end. All edits are applied, or
none. The name must have read the file once, and a change elsewhere in the file
needs no new read. patch takes --size too.

Options of list, also called ls: --depth <n> goes n levels down (default 1), and
--depth all to the bottom. --all also shows the names that start with a dot.
--fingerprint also shows the fingerprint of each file, before its name. With
Dropbox it costs nothing more. With a local folder, it reads each file.
After --, each word is a folder. A list shows at most 1000 entries, leaves out
closed paths, and marks read-only ones. The time is in the zone of TZ.

Options of search: the text is plain text, and case does not count. A hit is
path:line: text, and the line is cut at 300 characters, with … at the end.
--names matches only the names of files and folders, and a hit is the path.
--max <n> shows at most n hits, from 1 to 1000 (default 100). When more are
found, the last line says how many are left out. --all also searches the names
that start with a dot. After --, each word is the text or the folder. A folder
is required. Closed paths stay out, read-only hits are marked, and files that
are not text are skipped for content. No hits gives exit 0 and the answer: no
hits in <folder>. The log line, searched, names the folder and the number of
files with a hit: never the text and never a hit. With Dropbox, a content search
fetches the folder as one zip, in memory only. It is refused, code 2, above
ORGTHREAD_SEARCH_MB, and for a folder that holds a closed path. A rule with !
closes nothing, so it does not count. --names makes one listing and fetches no
file.

download without --to sends the bytes to its output, never to a terminal. It
notes what this name read, as read does. upload takes --size too. A text file
may go wherever write may write. A file that is not text may go only to the
folders of ORGTHREAD_BINARY_ALLOW. With --check, either one only checks the
rules and the size, and moves nothing. upload --expect <fingerprint> replaces
only that version, and upload --new only makes a new file, in place of the
version this name read.

zip sends one zip of a folder to its output, never to a terminal. Each text
file comes in full. Any other file, such as a picture or a PDF, and a file
above the limit, comes as an empty file with its name, so a check that a file
exists still finds it. Each file keeps its time of change, in UTC. Closed paths
stay out. --all also packs the names that start with a dot. The zip may have at
most ORGTHREAD_ZIP_MB, 50 by default, or it is refused, code 2. With Dropbox,
a folder that holds no closed path and fits the limit comes as one zip of
Dropbox. Any other folder is split into its folders and files, so a closed file
never comes into memory. The summary goes to the error output: the counts, and
up to 25 stand-ins that are not a picture or a PDF. The log line, zipped, names
the folder and the number of files in full. A zip does not count as a read: to
change a file after it, read the file first.

delete removes one file, never a folder, and only in the folders of
ORGTHREAD_DELETE_ALLOW. It needs the fingerprint of the version to delete: the
one this name read, or --expect <fingerprint>, for example from list
--fingerprint. If the file changed since, or no fingerprint is known, it is
refused as changed, code 4, and deletes nothing. The way back: a local folder keeps the last
version in ORGTHREAD_VERSIONS, and Dropbox keeps the file in Deleted files, with
its rev in the log. With --check, it only checks the rules and the version.

copy makes a new file with the exact bytes of one file, in the same storage.
With Dropbox the copy is made inside Dropbox, and no byte passes this program.
If anything is at the new name, it is refused, code 5, and nothing is replaced.
Missing folders of the new name are made, and the answer names them. The source must be open to read, the
new name open to write. A file that is not text may go only to the folders of
ORGTHREAD_BINARY_ALLOW: with Dropbox only the names tell this, so a picture
with no extension, such as a name with no dot, passes; a local folder also reads
the bytes. --fingerprint <hash> refuses a source of any other version, code 4.
After the copy, the fingerprint of the new file must be the one of the source.
If not, the copy is removed again, code 7 and the log word removed, or 9 and
not-removed if that fails. The log line of a copy has the source as its 8th
field.

A device door runs from its own folder, with its own .env, log and tokens, and
with ORGTHREAD_DEVICE_APP, such as reader, and no ORGTHREAD_LOGIN_HASH. The
device types the code at POST /pair, as {\"code\": \"ABCD-EFGH\"}, within 5 minutes,
once, and gets {\"token\": \"...\", \"expires\": \"YYYY-MM-DD\"}. The token lasts 90
days, and the door keeps only its hash. A new code for the same name ends the
old token. The device sends the token as Authorization: Bearer <token> to /mcp.
Each path starts with /, has no //, no . and no .. part, and capitals count. A
read folder opens what it holds for read and list, one level at a time, and *
stands for one folder name: /books/*/ opens each folder in /books/, never a
file directly in /books/, and a list of /books/ shows its folders only. A patch
file opens for read and patch, never to make it. A list folder of
ORGTHREAD_DEVICE_LIST opens what it holds for list only, with fingerprint, and
a read or a patch of a file in it is refused, also where a read folder or a
patch file names it. A link is never followed. Anything else is refused, code
2, with the log word refused. Reads of the files
of ORGTHREAD_DEVICE_CAPPED count for the read cap: 8 in 60 minutes and 40 in 24
hours by default. Above it the door refuses, code 2, logs capped, and runs
ORGTHREAD_DEVICE_NOTIFY once an hour. Only with ORGTHREAD_DEVICE_DOWNLOAD,
ORGTHREAD_DEVICE_UPLOAD or ORGTHREAD_DEVICE_TRASH may a device download a file
at GET /download, upload one at PUT /upload, or move one into .trash/YYYY-MM-DD/
with the tool trash, never over a file. Each file has at most
ORGTHREAD_DEVICE_FILE_MB, 20 by default, and downloads and uploads together at
most ORGTHREAD_DEVICE_CAP_MB_DAY in 24 hours, 200 by default. Above it the door
refuses, code 2, and logs capped. No request or response body is logged.

move moves one file to a new name in the same storage. A rename is a move in
the same folder. If anything is at the new name, it is refused, code 5, and
nothing is replaced. Missing folders of the new name are made, and the answer
names them. Only a file moves: a folder is refused, code 2. Both names must be
open to write. If ORGTHREAD_MOVE_ALLOW names folders, both names must lie in
them, else it is refused, code 2. A file that is not text may go only to the
folders of ORGTHREAD_BINARY_ALLOW, as for copy. --fingerprint <hash> refuses a
file of any other version, code 4. With it, a file that changed during the
move is moved back, code 7, or 9 if that fails. When the name of a .md file
changes, the answer adds a line that wikilinks to the old name break. The log
word is moved, with the old name as the 8th field, and every word of a move
line starts with move. The way back is a move from the new name to the old one.

";

const CODES: &str = "\
Exit codes:
  0  done                    6  missing: this name read it, but it is gone
  1  failed, file unchanged  7  check failed, old state put back
  2  wrong use, or not text  8  written, but the log line failed
  3  busy: another writer   9  check failed, old state NOT put back
  4  changed: read it again  10 written, but its clean-up did not finish
  5  exists: read it first, or for --to, the copy exists
  11 an edit of a patch does not fit: nothing written
Each code and what to do: https://github.com/orgthread/orgthread/blob/main/docs/exit-codes.md
";

fn main() -> ExitCode {
    load_settings_file();
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = check_settings(&args) {
        return ExitCode::from(code as u8);
    }
    let code = match run(&args) {
        Ok(code) => code,
        Err(message) => {
            say(message);
            say("run orgthread --help for how to use it".to_string());
            exit::USAGE
        }
    };
    ExitCode::from(code as u8)
}

/// Each `ORGTHREAD_` line of the `.env` beside the program, unless the
/// environment holds that name already. Any other name stays out.
fn load_settings_file() {
    let Ok(file) = settings::env_file() else {
        return;
    };
    if let Err(e) = settings::load_file(&file) {
        say(format!("could not read {}: {e}", file.display()));
    }
}

/// The check at start: a wrong value stops any command with code 2, and the
/// message names the setting. `config` shows the wrong value so it can be
/// fixed, and `--help` and `--version` read no setting, so they still run.
fn check_settings(args: &[String]) -> Option<i32> {
    let free = ["config", "--help", "-h", "help", "--version", "-V"];
    if args.first().is_some_and(|a| free.contains(&a.as_str())) {
        return None;
    }
    let problems = settings::problems();
    if problems.is_empty() {
        return None;
    }
    for problem in problems {
        say(problem);
    }
    say("fix it in .env beside the program, or in the environment. orgthread config --check lists every setting".to_string());
    Some(exit::USAGE)
}

fn run(args: &[String]) -> Result<i32, String> {
    match args.first().map(String::as_str) {
        Some("fingerprint") => cmd_fingerprint(&args[1..]),
        Some("read") => cmd_read(&args[1..]),
        Some("write") => cmd_write(&args[1..]),
        Some("patch") => cmd_patch(&args[1..]),
        Some("list" | "ls") => cmd_list(&args[1..]),
        Some("search") => cmd_search(&args[1..]),
        Some("meaning") => cmd_meaning(&args[1..]),
        Some("catalog") => cmd_catalog(&args[1..]),
        Some("download") => cmd_download(&args[1..]),
        Some("upload") => cmd_upload(&args[1..]),
        Some("zip") => cmd_zip(&args[1..]),
        Some("delete") => cmd_delete(&args[1..]),
        Some("copy") => cmd_copy(&args[1..]),
        Some("move") => cmd_move(&args[1..]),
        Some("watch") => cmd_watch(&args[1..]),
        Some("serve") => cmd_serve(&args[1..]),
        Some("device") => cmd_device(&args[1..]),
        Some("config") => cmd_config(&args[1..]),
        Some("password-hash") => {
            let mut password = String::new();
            io::stdin()
                .read_line(&mut password)
                .map_err(|e| e.to_string())?;
            println!("{}", orgthread::login::password_hash(password.trim_end()));
            Ok(0)
        }
        Some("--help" | "-h" | "help") => {
            print!("{USAGE}{}\n{CODES}", settings::help());
            Ok(0)
        }
        Some("--version" | "-V") => {
            println!("orgthread {}", orgthread::VERSION);
            Ok(0)
        }
        Some(other) => Err(format!("there is no command {other}")),
        None => Err("name a command".into()),
    }
}

fn cmd_fingerprint(args: &[String]) -> Result<i32, String> {
    let [file] = args else {
        return Err("fingerprint takes one file".into());
    };
    match fs::read(file) {
        Ok(bytes) => {
            println!("{}", fingerprint(&bytes));
            Ok(0)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            eprintln!("orgthread: there is no file {file}");
            Ok(exit::MISSING)
        }
        Err(e) => {
            eprintln!("orgthread: could not read {file}: {e}");
            Ok(exit::FAILED)
        }
    }
}

struct ReadArgs {
    file: String,
    who: String,
    to: Option<String>,
}

fn parse_read(args: &[String], command: &str) -> Result<ReadArgs, String> {
    let mut file = None;
    let mut who = None;
    let mut to = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--who" => who = Some(rest.next().ok_or("--who needs a name")?.clone()),
            "--to" => to = Some(rest.next().ok_or("--to needs a file")?.clone()),
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => {
                if file.replace(other.to_string()).is_some() {
                    return Err(format!("{command} takes one file"));
                }
            }
        }
    }
    Ok(ReadArgs {
        file: file.ok_or(format!("{command} needs a file"))?,
        who: checked_who(who)?,
        to,
    })
}

fn checked_who(who: Option<String>) -> Result<String, String> {
    let who = who.ok_or("--who is required: give the same name of this agent each time")?;
    if who.trim().is_empty() || who.chars().any(char::is_control) {
        return Err("--who must be a name on one line".into());
    }
    Ok(who)
}

struct WriteArgs {
    file: String,
    who: String,
    size: Option<usize>,
}

fn parse_write(args: &[String], command: &str) -> Result<WriteArgs, String> {
    let mut file = None;
    let mut who = None;
    let mut size = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--size" => {
                let value = rest.next().ok_or("--size needs a number of bytes")?;
                let bytes = value
                    .parse()
                    .map_err(|_| format!("--size needs a number of bytes, not {value}"))?;
                size = Some(bytes);
            }
            "--who" => who = Some(rest.next().ok_or("--who needs a name")?.clone()),
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => {
                if file.replace(other.to_string()).is_some() {
                    return Err(format!("{command} takes one file"));
                }
            }
        }
    }
    Ok(WriteArgs {
        file: file.ok_or(format!("{command} needs a file"))?,
        who: checked_who(who)?,
        size,
    })
}

/// The path of the file from the root, with `/` between its parts. It follows
/// links first, so one file has one lock name, whichever way it is reached.
fn path_in_root(file: &str, root: &Path) -> Result<String, String> {
    let given = Path::new(file);
    let real = if fs::symlink_metadata(given).is_ok() {
        fs::canonicalize(given).map_err(|e| format!("could not find {file}: {e}"))?
    } else {
        let name = given
            .file_name()
            .ok_or_else(|| format!("{file} names no file"))?;
        let parent = match given.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::canonicalize(parent)
            .map_err(|e| format!("the folder of {file} does not exist: {e}"))?
            .join(name)
    };
    let inside = real
        .strip_prefix(root)
        .map_err(|_| format!("{file} is outside the folder {}", root.display()))?;
    inside
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| format!("the path of {file} is not valid UTF-8"))
}

struct ListArgs {
    folders: Vec<String>,
    depth: Option<usize>,
    all: bool,
    fingerprint: bool,
}

fn parse_list(args: &[String]) -> Result<ListArgs, String> {
    let mut folders = Vec::new();
    let mut depth = Some(1);
    let mut all = false;
    let mut fingerprint = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            // After --, each word is a folder, also one named like an option.
            "--" => folders.extend(rest.by_ref().cloned()),
            "--all" => all = true,
            "--fingerprint" => fingerprint = true,
            "--depth" => {
                let value = rest.next().ok_or("--depth needs a number from 1, or all")?;
                depth = match value.as_str() {
                    "all" => None,
                    n => match n.parse::<usize>() {
                        Ok(n) if n >= 1 => Some(n),
                        _ => return Err(format!("--depth needs a number from 1, or all, not {n}")),
                    },
                };
            }
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => folders.push(other.to_string()),
        }
    }
    if folders.is_empty() {
        return Err("list needs a folder".into());
    }
    Ok(ListArgs {
        folders,
        depth,
        all,
        fingerprint,
    })
}

/// The files and folders in each folder, one group per folder.
fn cmd_list(args: &[String]) -> Result<i32, String> {
    let ListArgs {
        folders,
        depth,
        all,
        fingerprint,
    } = parse_list(args)?;
    let settings = Settings::load()?;
    let storage = settings.storage()?;
    let targets: Vec<Target> = folders
        .iter()
        .map(|shown| Target {
            shown: shown.clone(),
            path: settings.folder_of(shown),
        })
        .collect();
    let options = Options {
        depth,
        all,
        fingerprint,
        zone: TimeZone::system(),
    };
    let limits = |path: &str, writing: bool| settings.limits(path, writing);
    let (text, code) = list::list(storage.as_ref(), &targets, &options, &limits);
    let mut out = io::stdout();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => Ok(code),
        Err(e) => {
            say(format!("could not hand over the list: {e}"));
            Ok(exit::FAILED)
        }
    }
}

struct SearchArgs {
    folder: String,
    who: String,
    query: Query,
}

fn parse_search(args: &[String]) -> Result<SearchArgs, String> {
    let mut words = Vec::new();
    let mut who = None;
    let mut names = false;
    let mut all = false;
    let mut max = search::MAX;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            // After --, each word is the text or the folder, also one named like an option.
            "--" => words.extend(rest.by_ref().cloned()),
            "--who" => who = Some(rest.next().ok_or("--who needs a name")?.clone()),
            "--names" => names = true,
            "--all" => all = true,
            "--max" => {
                let most = search::MOST;
                let value = rest
                    .next()
                    .ok_or(format!("--max needs a number from 1 to {most}"))?;
                max = match value.parse::<usize>() {
                    Ok(n) if (1..=most).contains(&n) => n,
                    _ => return Err(format!("--max needs a number from 1 to {most}")),
                };
            }
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => words.push(other.to_string()),
        }
    }
    // The messages never repeat the text: it can be health data.
    let [text, folder] = <[String; 2]>::try_from(words)
        .map_err(|_| "search needs a text and a folder, in this order".to_string())?;
    if text.trim().is_empty() {
        return Err("search needs a text that is not empty".into());
    }
    if text.contains(['\n', '\r']) {
        return Err("search needs a text on one line, as it matches one line".into());
    }
    if folder.is_empty() {
        return Err("search needs a folder".into());
    }
    let who = checked_who(who)?;
    Ok(SearchArgs {
        query: Query {
            text,
            names,
            max,
            all,
        },
        folder,
        who,
    })
}

/// The lines that hold a text in the files of one folder, or with --names, the
/// paths whose name holds it. The log line names the folder and the number of
/// files with a hit, never the text and never a hit.
fn cmd_search(args: &[String]) -> Result<i32, String> {
    let SearchArgs { folder, who, query } = parse_search(args)?;
    let settings = Settings::load()?;
    let path = match settings.folder_of(&folder) {
        Ok(path) => path,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let named = if path.is_empty() { "/" } else { path.as_str() };
    settings.limits(named, false)?;
    // A content search on a server fetches the whole folder as one zip.
    if settings.dropbox && !query.names {
        let deny = settings::deny();
        if let Some(reason) = search::holds_closed(&path, &deny) {
            return Err(reason);
        }
    }
    let limit = search::zip_limit()?;
    let storage = settings.storage()?;
    let limits = |path: &str, writing: bool| settings.limits(path, writing);
    let found = match search::search(storage.as_ref(), &folder, &path, &query, &limits, limit) {
        Ok(found) => found,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let mut out = io::stdout();
    if let Err(e) = out
        .write_all(found.text.as_bytes())
        .and_then(|()| out.flush())
    {
        say(format!("could not hand over the hits: {e}"));
        return Ok(exit::FAILED);
    }
    let now = log::utc_now();
    let files = found.files.to_string();
    let line = log::line(&[&now, "searched", named, &who, "", "", &files]);
    if let Err(e) = log::append(&settings.log, &line) {
        say(format!(
            "the log line failed, {}: {e}. The line: {line}",
            settings.log.display()
        ));
        return Ok(exit::NOT_LOGGED);
    }
    Ok(0)
}

/// True when the limits of this door let it reach a path from the root: the
/// same check as every command makes, as a yes or no.
fn door_opens(path: &str, writing: bool) -> bool {
    write::check_limits(
        path,
        writing,
        &settings::allow(),
        &settings::deny(),
        &settings::read_only(),
    )
    .is_ok()
}

/// The SQLite file of the catalog and the vectors: `state/meaning.sqlite`
/// beside the program, unless ORGTHREAD_MEANING_DB names another file.
fn meaning_db_file() -> Result<PathBuf, String> {
    match settings::meaning_db() {
        Some(file) => Ok(file),
        None => Ok(program_folder()?.join("state").join("meaning.sqlite")),
    }
}

/// Says why a command failed, with code 1: a failure, not wrong use.
fn failed(reason: String) -> Result<i32, String> {
    say(reason);
    Ok(exit::FAILED)
}

/// The rules of the catalog from the settings: what it leaves out, and which
/// files hold the summaries.
fn catalog_rules() -> Rules {
    Rules::new(&settings::catalog_skip(), &settings::catalog_summary())
}

/// The folder of the catalog, or the reason there is none.
fn catalog_folder_set() -> Result<String, String> {
    settings::catalog_folder().ok_or_else(|| {
        format!(
            "{} is not set, so there is no catalog. Set it to a folder from the root, such as /notes",
            settings::CATALOG_FOLDER
        )
    })
}

struct MeaningArgs {
    question: Question,
    who: String,
}

fn parse_meaning(args: &[String]) -> Result<MeaningArgs, String> {
    let mut words = Vec::new();
    let mut who = None;
    let mut folder = None;
    let mut max = meaning::MAX;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--" => words.extend(rest.by_ref().cloned()),
            "--who" => who = Some(rest.next().ok_or("--who needs a name")?.clone()),
            "--folder" => folder = Some(rest.next().ok_or("--folder needs a folder")?.clone()),
            "--max" => {
                let most = meaning::MOST;
                let wrong = || format!("--max needs a number from 1 to {most}");
                let value = rest.next().ok_or_else(wrong)?;
                max = match value.parse::<usize>() {
                    Ok(n) if (1..=most).contains(&n) => n,
                    _ => return Err(wrong()),
                };
            }
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => words.push(other.to_string()),
        }
    }
    // The messages never repeat the question: it can be health data.
    let [text] = <[String; 1]>::try_from(words)
        .map_err(|_| "meaning needs one question, in quotes".to_string())?;
    if text.trim().is_empty() {
        return Err("meaning needs a question that is not empty".into());
    }
    if text.chars().count() > meaning::LONGEST {
        return Err(format!(
            "meaning needs a question of at most {} characters",
            meaning::LONGEST
        ));
    }
    let who = checked_who(who)?;
    Ok(MeaningArgs {
        question: Question { text, folder, max },
        who,
    })
}

/// The paragraphs closest in meaning to a question. The log line names the
/// folder and the number of files in the answer, never the question.
fn cmd_meaning(args: &[String]) -> Result<i32, String> {
    let MeaningArgs { mut question, who } = parse_meaning(args)?;
    let settings = Settings::load()?;
    let Some(url) = settings::embed_url() else {
        say(format!(
            "search by meaning is off: {} is not set",
            settings::EMBED_URL
        ));
        return Ok(exit::USAGE);
    };
    let folder = match catalog_folder_set() {
        Ok(folder) => folder,
        Err(reason) => {
            say(reason);
            return Ok(exit::USAGE);
        }
    };
    if let Some(given) = question.folder.take() {
        match settings.folder_of(&given) {
            Ok(path) => question.folder = Some(path),
            Err((code, reason)) => {
                say(reason);
                return Ok(code);
            }
        }
    }
    let store = match Store::open(&meaning_db_file()?) {
        Ok(store) => store,
        Err(reason) => return failed(reason),
    };
    let rules = catalog_rules();
    let model = settings::embed_model();
    let search = Search {
        store: &store,
        folder: &folder,
        rules: &rules,
        open: &door_opens,
        model: &model,
        zone: TimeZone::system(),
    };
    let key = settings::embed_key();
    let make = |model: &str| Box::new(WebEmbedder::new(&url, model, &key)) as Box<dyn Embedder>;
    let found = match search.answer(&question, &make, jiff::Timestamp::now()) {
        Ok(found) => found,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let mut out = io::stdout();
    if let Err(e) = out
        .write_all(found.text.as_bytes())
        .and_then(|()| out.flush())
    {
        say(format!("could not hand over the hits: {e}"));
        return Ok(exit::FAILED);
    }
    let named = format!("/{}", question.folder.as_deref().unwrap_or(&folder));
    let now = log::utc_now();
    let files = found.files.to_string();
    let line = log::line(&[&now, "searched-meaning", &named, &who, "", "", &files]);
    if let Err(e) = log::append(&settings.log, &line) {
        say(format!(
            "the log line failed, {}: {e}. The line: {line}",
            settings.log.display()
        ));
        return Ok(exit::NOT_LOGGED);
    }
    Ok(0)
}

/// One full refresh of the catalog now, or with --compare, the differences of
/// two catalog files, such as the one of build_index.py and the plain copy.
fn cmd_catalog(args: &[String]) -> Result<i32, String> {
    let settings = Settings::load()?;
    match args {
        [] => {}
        [flag, a, b] if flag == "--compare" => return compare_catalogs(&settings, a, b),
        [flag, ..] if flag == "--list" || flag == "--file" => {
            return show_catalog(shelf::parse(args)?);
        }
        _ => {
            return Err(
                "catalog takes nothing, --list <folder> [--max <n>], --file <path>, \
                 or --compare <file> <file>"
                    .into(),
            );
        }
    }
    let folder = match catalog_folder_set() {
        Ok(folder) => folder,
        Err(reason) => {
            say(reason);
            return Ok(exit::USAGE);
        }
    };
    let store = match Store::open(&meaning_db_file()?) {
        Ok(store) => store,
        Err(reason) => return failed(reason),
    };
    let storage = settings.storage()?;
    let embedder = WebEmbedder::from_settings(&settings::embed_model());
    let refresh = Refresh {
        storage: storage.as_ref(),
        store: &store,
        folder,
        rules: catalog_rules(),
        open: &door_opens,
        embedder: embedder.as_ref().map(|e| e as &dyn Embedder),
        copy: settings::catalog_file(),
        log: Some(settings.log.clone()),
    };
    let now = jiff::Timestamp::now();
    let built = now.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    let counts = match refresh.full_compare(&built) {
        Ok(counts) => counts,
        Err(reason) => return failed(reason),
    };
    if let Err(reason) = store
        .set_meta(key::AS_OF, &now.as_second().to_string())
        .and_then(|()| orgthread::live::checked(&store, now))
    {
        return failed(reason);
    }
    println!("full compare: {}", counts.line());
    Ok(if counts.failed > 0 { exit::FAILED } else { 0 })
}

/// The rows of the catalog for a folder, or the full row of one file. It only
/// reads the store: it never writes, and never asks the storage.
fn show_catalog(ask: shelf::Ask) -> Result<i32, String> {
    let folder = match catalog_folder_set() {
        Ok(folder) => folder,
        Err(reason) => {
            say(reason);
            return Ok(exit::USAGE);
        }
    };
    let file = meaning_db_file()?;
    if !file.exists() {
        println!("no catalog yet: the first refresh has not made it");
        return Ok(0);
    }
    let store = match Store::open(&file) {
        Ok(store) => store,
        Err(reason) => return failed(reason),
    };
    let rules = catalog_rules();
    let shelf = shelf::Shelf {
        store: &store,
        folder: &folder,
        rules: &rules,
        open: &door_opens,
        zone: TimeZone::system(),
    };
    let now = jiff::Timestamp::now();
    let answer = match &ask {
        shelf::Ask::List(folder, max) => shelf.list(folder, *max, now),
        shelf::Ask::File(path) => shelf.file(path, now),
    };
    let text = match answer {
        Ok(text) => text,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let mut out = io::stdout();
    if let Err(e) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        say(format!("could not hand over the catalog: {e}"));
        return Ok(exit::FAILED);
    }
    Ok(0)
}

/// The differences of two catalog files, one line each. Exit code 4 when
/// they differ, so a daily check can see it.
fn compare_catalogs(settings: &Settings, a: &str, b: &str) -> Result<i32, String> {
    let read = |given: &str| -> Result<String, (i32, String)> {
        let path = settings.path_of(given).map_err(|e| (exit::USAGE, e))?;
        settings
            .limits(&path, false)
            .map_err(|e| (exit::USAGE, e))?;
        let storage = settings.storage().map_err(|e| (exit::FAILED, e))?;
        match storage.read(&path) {
            Ok(Some(bytes)) => {
                String::from_utf8(bytes).map_err(|_| (exit::USAGE, format!("{given} is not text")))
            }
            Ok(None) => Err((exit::MISSING, format!("there is no file {given}"))),
            Err(e) => Err((exit::FAILED, format!("could not read {given}: {e}"))),
        }
    };
    let texts = read(a).and_then(|ta| read(b).map(|tb| (ta, tb)));
    let (ta, tb) = match texts {
        Ok(texts) => texts,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let lines = match catalog::compare(&ta, &tb, a, b) {
        Ok(lines) => lines,
        Err(reason) => {
            say(reason);
            return Ok(exit::USAGE);
        }
    };
    for line in &lines {
        println!("{line}");
    }
    if lines.is_empty() {
        println!("the same: {a} and {b}");
        return Ok(0);
    }
    Ok(exit::CHANGED)
}

/// Starts the live loop of the catalog beside the remote door, when the
/// settings name a catalog folder. First, and before the door answers, the
/// rows of every path that the limits or the rules close now are deleted.
fn start_catalog_loop(settings: &Settings) -> Result<(), String> {
    let Some(folder) = settings::catalog_folder() else {
        return Ok(());
    };
    let file = meaning_db_file()?;
    let store = Store::open(&file)?;
    let removed = refresh::prune(&store, &folder, &catalog_rules(), &door_opens)?;
    if removed > 0 {
        eprintln!("orgthread catalog: removed the rows of {removed} closed paths");
    }
    drop(store);
    let dropbox = settings.dropbox;
    let (root, locks, log) = (
        settings.root.clone(),
        settings.locks.clone(),
        settings.log.clone(),
    );
    std::thread::spawn(move || {
        let store = match Store::open(&file) {
            Ok(store) => store,
            Err(e) => return eprintln!("orgthread catalog: stopped: {e}"),
        };
        let storage_locks = locks.clone();
        let storage = move || -> Result<Box<dyn Storage>, String> {
            if dropbox {
                Ok(Box::new(Dropbox::new(&storage_locks)?))
            } else {
                Ok(Box::new(LocalFolder::new(&root, &storage_locks)))
            }
        };
        let embedder = WebEmbedder::from_settings(&settings::embed_model());
        let feed: Box<dyn Feed> = if dropbox {
            let folder = folder.clone();
            Box::new(DropboxFeed {
                folder,
                connect: Box::new(move || Dropbox::new(&locks)),
            })
        } else {
            Box::new(PollFeed)
        };
        let setup = Setup {
            storage: &storage,
            store: &store,
            folder,
            rules: catalog_rules(),
            open: &door_opens,
            embedder: embedder.as_ref().map(|e| e as &dyn Embedder),
            copy: settings::catalog_file(),
            log: Some(log),
            zone: TimeZone::system(),
        };
        Live::new(setup, feed.as_ref()).run();
    });
    Ok(())
}

/// The exact text, and a note of what this name read, from one single read.
fn cmd_read(args: &[String]) -> Result<i32, String> {
    let ReadArgs { file, who, to } = parse_read(args, "read")?;
    let (file, to) = (&file, to.as_ref());
    let settings = Settings::load()?;
    let path = settings.path_of(file)?;
    settings.limits(&path, false)?;
    let storage = settings.storage()?;
    // Dropbox gives the rev in the same reply, so that a delete can name it.
    let (bytes, rev) = match storage.read_rev(&path) {
        Ok(Some(read)) => read,
        Ok(None) => {
            say(format!("there is no file {path}"));
            return Ok(exit::MISSING);
        }
        Err(e) => {
            say(format!("could not read {path}: {e}"));
            return Ok(exit::FAILED);
        }
    };
    let rev = rev.as_deref();
    if !bytes.is_empty()
        && let Err(reason) = write::check_text(&bytes)
    {
        return Err(format!("{path}: {reason}"));
    }
    let reads = Reads::new(&settings.reads);
    reads.tidy();
    let mut out = io::stdout();
    let sent = match to {
        None => {
            if let Err(e) = reads.remember_rev(&who, &path, &fingerprint(&bytes), rev) {
                say(format!("could not note this read: {e}"));
                return Ok(exit::FAILED);
            }
            out.write_all(&bytes)
        }
        Some(to) => {
            let mut made = match new_copy(to, &settings)? {
                Ok(made) => made,
                Err(code) => return Ok(code),
            };
            // The note comes last: a failed copy must not count as read.
            made.write_all(&bytes)
                .and_then(|()| made.sync_all())
                .and_then(|()| reads.remember_rev(&who, &path, &fingerprint(&bytes), rev))
        }
    };
    match sent.and_then(|()| out.flush()) {
        Ok(()) => Ok(0),
        Err(e) => {
            say(format!("could not hand over {path}: {e}"));
            Ok(exit::FAILED)
        }
    }
}

/// A new working copy at `to`, never inside the root, where it would sync to
/// every device. An exit code when it cannot be made.
fn new_copy(to: &str, settings: &Settings) -> Result<Result<fs::File, i32>, String> {
    let copy = Path::new(to);
    let parent = match copy.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let parent =
        fs::canonicalize(parent).map_err(|e| format!("the folder of {to} does not exist: {e}"))?;
    if !settings.dropbox && parent.starts_with(&settings.root) {
        return Err(format!(
            "{to} is inside {}, where a working copy would sync to every device",
            settings.root.display()
        ));
    }
    let created = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(copy);
    match created {
        Ok(made) => Ok(Ok(made)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            say(format!("refused: {to} exists already. Name a new copy."));
            Ok(Err(exit::EXISTS))
        }
        Err(e) => {
            say(format!("could not make {to}: {e}"));
            Ok(Err(exit::FAILED))
        }
    }
}

struct Settings {
    root: PathBuf,
    locks: PathBuf,
    log: PathBuf,
    reads: PathBuf,
    versions: PathBuf,
    dropbox: bool,
}

impl Settings {
    fn storage(&self) -> Result<Box<dyn Storage>, String> {
        if self.dropbox {
            Ok(Box::new(Dropbox::new(&self.locks)?))
        } else {
            Ok(Box::new(LocalFolder::new(&self.root, &self.locks)))
        }
    }

    /// The path from the root. In Dropbox a file is named from there already.
    fn limits(&self, path: &str, writing: bool) -> Result<(), String> {
        write::check_limits(
            path,
            writing,
            &settings::allow(),
            &settings::deny(),
            &settings::read_only(),
        )
    }

    fn path_of(&self, file: &str) -> Result<String, String> {
        if self.dropbox {
            let inside = dropbox_path(file);
            let bad = inside.is_empty()
                || inside.ends_with('/')
                || inside
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..");
            if bad {
                return Err(format!("{file} names no file"));
            }
            return Ok(inside.to_string());
        }
        let path = path_in_root(file, &self.root)?;
        if fs::metadata(self.root.join(&path)).is_ok_and(|m| !m.is_file()) {
            return Err(format!("{file} is not a file"));
        }
        Ok(path)
    }
}

impl Settings {
    /// The path of a file to write, from the root. Its folders may not exist
    /// yet, as the write makes them. A path that is a folder is refused.
    fn file_of(&self, file: &str) -> Result<String, String> {
        let path = self.target_of(file)?;
        if !self.dropbox && fs::metadata(self.root.join(&path)).is_ok_and(|m| !m.is_file()) {
            return Err(format!("{file} is not a file"));
        }
        Ok(path)
    }

    /// The new folders a new file at `path` needs, the outer one first, after
    /// the guards of `ORGTHREAD_DENY` and `ORGTHREAD_FIXED_FOLDERS`. The error is
    /// an exit code and the reason, for a refusal before the lock: then nothing
    /// is made.
    fn new_folders_for(
        &self,
        storage: &dyn Storage,
        path: &str,
    ) -> Result<Vec<String>, (i32, String)> {
        let folders = new_folders(path, |folder| storage.exists(folder)).map_err(|e| {
            (
                exit::FAILED,
                format!("could not look at the folders of {path}: {e}"),
            )
        })?;
        // A folder inside an open folder may be new. Its closed parents may not.
        write::check_new_folders(&folders, &settings::deny())
            .map_err(|reason| (exit::USAGE, reason))?;
        let fixed = settings::fixed_folders();
        write::check_fixed(&folders, &fixed).map_err(|reason| (exit::USAGE, reason))?;
        Ok(folders)
    }

    /// One `made-folder` line per new folder, the outer one first, then `line`.
    /// Each line that fails gives its own message. None means all are logged.
    fn log_all(&self, now: &str, who: &str, folders: &[String], line: &str) -> Vec<String> {
        let mut lines: Vec<String> = folders
            .iter()
            .map(|folder| log::line(&[now, "made-folder", folder, who, "", "", ""]))
            .collect();
        lines.push(line.to_string());
        lines
            .iter()
            .filter_map(|line| {
                log::append(&self.log, line).err().map(|e| {
                    format!(
                        "the log line failed, {}: {e}. The line: {line}",
                        self.log.display()
                    )
                })
            })
            .collect()
    }

    /// The new name of a copy, from the root. Its folders may not exist yet, as
    /// the copy makes them. Locally the part that exists is followed as for any
    /// path, and each new part must be a plain name, never `..`.
    fn target_of(&self, file: &str) -> Result<String, String> {
        if self.dropbox {
            return self.path_of(file);
        }
        let mut base = PathBuf::from(file);
        let mut new_parts = Vec::new();
        while fs::symlink_metadata(&base).is_err() {
            let name = base
                .file_name()
                .ok_or_else(|| format!("{file} names no file"))?
                .to_owned();
            new_parts.push(name);
            base = match base.parent() {
                Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
                _ => PathBuf::from("."),
            };
        }
        if new_parts.is_empty() {
            return path_in_root(file, &self.root);
        }
        let mut real =
            fs::canonicalize(&base).map_err(|e| format!("could not find {file}: {e}"))?;
        for part in new_parts.iter().rev() {
            real.push(part);
        }
        let inside = real
            .strip_prefix(&self.root)
            .map_err(|_| format!("{file} is outside the folder {}", self.root.display()))?;
        inside
            .to_str()
            .map(str::to_string)
            .ok_or_else(|| format!("the path of {file} is not valid UTF-8"))
    }
}

impl Settings {
    /// `Some` with the reason when a file that is not text would go from `from`
    /// to `to`, outside the folders of `ORGTHREAD_BINARY_ALLOW`. Copy and move
    /// share it.
    fn not_text_to(&self, from: &str, to: &str) -> Option<String> {
        if transfer::binary_allowed(to) {
            return None;
        }
        // On a server, only the names count, as for upload --check: no byte of
        // the source passes this server. A local door also reads the real bytes.
        let binary = if transfer::named_binary(to) || transfer::named_binary(from) {
            true
        } else if self.dropbox {
            false
        } else {
            match fs::read(self.root.join(from)) {
                Ok(bytes) => std::str::from_utf8(&bytes).is_err() || bytes.contains(&0),
                Err(_) => false,
            }
        };
        binary.then(|| {
            format!(
                "{from} is not text, or has the name of a file that is not text, and such a file may go only to the folders of {}.",
                transfer::BINARY_ALLOW
            )
        })
    }
}

/// A path in Dropbox from the root. The log and the screen show it with no `/`
/// at its start, so both forms name the same file.
fn dropbox_path(given: &str) -> &str {
    given.strip_prefix('/').unwrap_or(given)
}

impl Settings {
    /// The path of a folder from the root, empty for the root itself. A path
    /// that names nothing gets exit code 6, and any other problem exit code 2.
    fn folder_of(&self, folder: &str) -> Result<String, (i32, String)> {
        if self.dropbox {
            if folder.is_empty() {
                return Err((exit::USAGE, "name a folder, or / for the root".to_string()));
            }
            let inside = dropbox_path(folder).trim_end_matches('/');
            let bad = !inside.is_empty()
                && inside
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..");
            if bad {
                return Err((exit::USAGE, format!("{folder} is not a clean path")));
            }
            return Ok(inside.to_string());
        }
        if fs::symlink_metadata(folder).is_err() {
            return Err((
                exit::MISSING,
                format!("there is no file or folder {folder}"),
            ));
        }
        path_in_root(folder, &self.root).map_err(|reason| (exit::USAGE, reason))
    }

    fn load() -> Result<Settings, String> {
        let dropbox = settings::dropbox();
        // Locks, log and notes live beside the program, and nowhere else.
        let folder = program_folder()?;
        let locks = settings::lock_dir(&folder);
        // The first run makes it. A failure shows when a write needs it.
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let _ = builder.create(&locks);
        let root = if dropbox {
            PathBuf::new()
        } else {
            let root = settings::root()?;
            fs::canonicalize(&root).map_err(|e| {
                format!(
                    "the folder {} does not exist: {e}. Set ORGTHREAD_ROOT to your folder, or ORGTHREAD_STORAGE=dropbox to use the Dropbox API, in the environment or in {}",
                    root.display(),
                    folder.join(".env").display()
                )
            })?
        };
        let log = settings::log(&folder);
        let reads = settings::reads(&folder);
        let versions = settings::versions(&folder);
        Ok(Settings {
            root,
            locks,
            log,
            reads,
            versions,
            dropbox,
        })
    }
}

fn cmd_watch(args: &[String]) -> Result<i32, String> {
    let settings = Settings::load()?;
    let locks = &settings.locks;
    // In Dropbox mode no text stays on the disk: the diff comes from the Dropbox
    // history, into memory only.
    let diffs = if settings.dropbox {
        screen::Diffs::Dropbox(orgthread::history::Remote::dropbox(locks.clone()))
    } else {
        screen::Diffs::Kept(Versions::new(&settings.versions))
    };
    let info = screen::Info::new(settings.dropbox, &settings.log);
    // Only the owner's r and y in this screen revert. A server keeps no copies
    // and writes in the background, so the screen never freezes.
    let who = orgthread::revert::who_of(settings::owner().as_deref())?;
    // A revert is a write, so the limits of the door hold for it too.
    let (allow, deny, read_only) = (settings::allow(), settings::deny(), settings::read_only());
    let limits: orgthread::revert::WriteLimits = std::sync::Arc::new(move |path: &str| {
        write::check_limits(path, true, &allow, &deny, &read_only)
    });
    let reverter = if settings.dropbox {
        let locks = locks.clone();
        let open: orgthread::revert::OpenStorage = std::sync::Arc::new(move || {
            Dropbox::new(&locks).map(|d| Box::new(d) as Box<dyn Storage>)
        });
        orgthread::revert::Reverter::new(open, who, settings.log.clone(), None, true)
            .with_limits(limits)
    } else {
        let (root, locks) = (settings.root.clone(), locks.clone());
        let open: orgthread::revert::OpenStorage = std::sync::Arc::new(move || {
            Ok(Box::new(LocalFolder::new(&root, &locks)) as Box<dyn Storage>)
        });
        orgthread::revert::Reverter::new(
            open,
            who,
            settings.log.clone(),
            Some(settings.versions.clone()),
            false,
        )
        .with_limits(limits)
    };
    let result = match args {
        [] => {
            if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
                return Err("watch needs a terminal. For plain text, use watch --once".into());
            }
            screen::run(locks, &settings.log, &diffs, &info, reverter)
        }
        [flag] if flag == "--once" => {
            screen::once(locks, &settings.log, &info, 110, 30).map(|text| {
                let _ = io::stdout().write_all(text.as_bytes());
            })
        }
        _ => return Err("watch takes only --once".into()),
    };
    match result {
        Ok(()) => Ok(0),
        Err(e) => {
            say(format!("the screen failed: {e}"));
            Ok(exit::FAILED)
        }
    }
}

/// The settings: a screen in a real terminal, or with --check, a list that
/// changes nothing and works anywhere.
fn cmd_config(args: &[String]) -> Result<i32, String> {
    let folder = program_folder()?;
    let file_path = folder.join(".env");
    let file = orgthread::envfile::EnvFile::read(&file_path)
        .map_err(|e| format!("could not read {}: {e}", file_path.display()))?;
    let env = settings::from_environment();
    match args {
        [flag] if flag == "--check" => {
            let (text, fine) = orgthread::config::check(&file, &env, &file_path);
            let mut out = io::stdout();
            if let Err(e) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
                say(format!("could not hand over the list: {e}"));
                return Ok(exit::FAILED);
            }
            Ok(if fine { 0 } else { exit::USAGE })
        }
        [] => {
            // Only a person at a terminal changes a setting: no script, no agent.
            if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
                return Err(
                    "config needs a terminal. To see the settings as text, use config --check"
                        .into(),
                );
            }
            let paths = orgthread::config::Paths {
                env: file_path,
                log: settings::log(&folder),
                dropbox: settings::dropbox(),
            };
            let config = orgthread::config::Config::new(file, env, settings::owner(), paths);
            match orgthread::config::run(config) {
                Ok(()) => Ok(0),
                Err(e) => {
                    say(format!("the screen failed: {e}"));
                    Ok(exit::FAILED)
                }
            }
        }
        _ => Err("config takes nothing, or --check".into()),
    }
}

/// Where the door keeps its logins over a restart: `state/logins.json` beside the
/// program, unless the settings name another file.
fn logins_file() -> Result<PathBuf, String> {
    if let Some(file) = settings::logins() {
        return Ok(file);
    }
    let state = program_folder()?.join("state");
    // The first run makes it. A failure only means that chats log in again.
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    let _ = builder.create(&state);
    Ok(state.join("logins.json"))
}

/// Where the claude.ai door keeps its sign-in log: the folder of the write log, so
/// `state` beside the program unless ORGTHREAD_LOG names another file.
fn door_log_folder() -> Result<PathBuf, String> {
    Ok(door_log::folder_of(&settings::log(&program_folder()?)))
}

/// Where the door may listen. It speaks plain HTTP, so only on this machine, unless
/// the settings say otherwise on purpose.
fn listen_addresses(address: &str) -> Result<Vec<std::net::SocketAddr>, String> {
    if let Some(addresses) = serve::local_addresses(address) {
        return Ok(addresses);
    }
    if settings::listen_anywhere() {
        return address
            .to_socket_addrs()
            .map(Iterator::collect)
            .map_err(|e| format!("could not use the address {address}: {e}"));
    }
    Err(format!(
        "refused to listen on {address}: this server speaks plain HTTP, so passwords and notes could cross the network unencrypted. Use an address of this machine, such as 127.0.0.1:8080, behind a program that handles HTTPS. To allow this address on purpose, set ORGTHREAD_LISTEN_ANYWHERE=yes"
    ))
}

fn cmd_serve(args: &[String]) -> Result<i32, String> {
    let exe = env::current_exe().map_err(|e| format!("could not find this program: {e}"))?;
    let result = match args {
        [] => serve::run(io::stdin().lock(), io::stdout(), &exe),
        [flag, address] if flag == "--http" => {
            if device_settings_set() {
                return Err(format!(
                    "{}, {}, {}, {}, {} or {} is set, so this folder holds a device door. Start it with serve --http <address> --device, or remove those settings",
                    settings::DEVICE_READ,
                    settings::DEVICE_PATCH,
                    settings::DEVICE_LIST,
                    settings::DEVICE_DOWNLOAD,
                    settings::DEVICE_UPLOAD,
                    settings::DEVICE_TRASH
                ));
            }
            let base = settings::public_url();
            let hash = settings::login_hash();
            if !base.starts_with("https://") || hash.len() != 64 {
                return Err("--http needs ORGTHREAD_PUBLIC_URL and ORGTHREAD_LOGIN_HASH".into());
            }
            let addresses = listen_addresses(address)?;
            let logins = logins_file()?;
            let log = DoorLog::new(&door_log_folder()?);
            let login = Login::with_file(&base, &hash, &logins).with_log(log);
            start_catalog_loop(&Settings::load()?)?;
            serve::run_http(&addresses, &login, &exe)
        }
        [flag, address, device] if flag == "--http" && device == "--device" => {
            let door = device_door()?;
            let addresses = listen_addresses(address)?;
            device_door::run(&addresses, &door, &exe)
        }
        _ => {
            return Err(
                "serve takes nothing, --http <address>, or --http <address> --device".into(),
            );
        }
    };
    match result {
        Ok(()) => Ok(0),
        Err(e) => {
            say(format!("the server stopped: {e}"));
            Ok(exit::FAILED)
        }
    }
}

/// True when a setting of a device door is set: then the full door refuses
/// to start in this folder, so the two doors never share their settings.
fn device_settings_set() -> bool {
    !settings::device_read().trim().is_empty()
        || !settings::device_patch().trim().is_empty()
        || !settings::device_list().trim().is_empty()
        || !settings::device_download().trim().is_empty()
        || !settings::device_upload().trim().is_empty()
        || !settings::device_trash().trim().is_empty()
}

/// The file of the tokens and codes: `state/devices.json` beside the program,
/// unless the settings name another file.
fn devices_file() -> Result<PathBuf, String> {
    match settings::devices() {
        Some(file) => Ok(file),
        None => Ok(program_folder()?.join("state").join("devices.json")),
    }
}

/// The app of this folder, checked.
fn device_app() -> Result<String, String> {
    let app = settings::device_app();
    if app.is_empty() {
        return Err(format!(
            "a device door needs {}, the name of its app, such as reader",
            settings::DEVICE_APP
        ));
    }
    device::check_name(&app).map_err(|e| format!("{}: {e}", settings::DEVICE_APP))?;
    Ok(app)
}

/// The settings of a device door, checked before it starts.
fn device_door() -> Result<DeviceDoor, String> {
    if !settings::login_hash().is_empty() {
        return Err(format!(
            "a device door has no password, and {} is set: give the device door its own folder, with its own .env",
            settings::LOGIN_HASH
        ));
    }
    let app = device_app()?;
    let rules = device::Rules::new(
        &settings::device_read(),
        &settings::device_patch(),
        &settings::device_list(),
    )
    .with_transfer(
        &settings::device_download(),
        &settings::device_upload(),
        &settings::device_trash(),
    );
    if rules.is_empty() {
        return Err(format!(
            "a device door needs {}, {} or {}, or one of {}, {} and {}: the paths a device may touch",
            settings::DEVICE_READ,
            settings::DEVICE_PATCH,
            settings::DEVICE_LIST,
            settings::DEVICE_DOWNLOAD,
            settings::DEVICE_UPLOAD,
            settings::DEVICE_TRASH
        ));
    }
    let cap = device::Cap {
        hour: settings::device_cap_hour()?,
        day: settings::device_cap_day()?,
    };
    let capped = settings::device_capped().map(|list| device::split(&list));
    let moved = device_door::Moved {
        file: settings::device_file_limit()?,
        day: settings::device_cap_bytes_day()?,
    };
    let base = settings::public_url();
    let prefix = match base.strip_prefix("https://") {
        Some(after) => after.find('/').map_or("", |i| &after[i..]).to_string(),
        None => String::new(),
    };
    let stored = Settings::load()?;
    let root = (!stored.dropbox).then(|| stored.root.clone());
    let store = device::Store::new(devices_file()?);
    // A broken file stops the door at its start, not at the first device.
    store
        .load()
        .map_err(|e| format!("could not read the tokens: {e}"))?;
    Ok(DeviceDoor::new(
        app,
        rules,
        capped,
        cap,
        store,
        settings::device_notify(),
        stored.log,
        root,
        prefix,
    )
    .with_moved(moved))
}

/// `orgthread device pair <name>`, `device list` and `device revoke <name>`.
fn cmd_device(args: &[String]) -> Result<i32, String> {
    let app = device_app()?;
    let store = device::Store::new(devices_file()?);
    let log_file = Settings::load()?.log;
    let now = device::now();
    let logged = |word: &str, name: &str| {
        let line = log::line(&[
            &log::utc_now(),
            word,
            "",
            &device::who(name, &app),
            "",
            "",
            "",
        ]);
        log::append(&log_file, &line).map_err(|e| {
            format!(
                "the log line failed, {}: {e}. The line: {line}",
                log_file.display()
            )
        })
    };
    match args {
        [what, name] if what == "pair" => {
            device::check_name(name)?;
            // The code is for the owner's eyes: never in the output of a script,
            // a pipe or an agent.
            if !io::stdout().is_terminal() {
                return Err(
                    "device pair shows its code only in a terminal, so that no agent and no log can catch it"
                        .into(),
                );
            }
            let code = match store.issue(name, now) {
                Ok(code) => code,
                Err(e) => {
                    say(format!("could not keep the code: {e}"));
                    return Ok(exit::FAILED);
                }
            };
            println!(
                "The pairing code for {}: {}
Type it on the device by {}. It works once.",
                device::who(name, &app),
                device::shown_code(&code),
                device::time_text(now + device::CODE_LIFE)
            );
            Ok(0)
        }
        [what] if what == "list" => {
            let devices = match store.list(now) {
                Ok(devices) => devices,
                Err(e) => {
                    say(format!("could not read the tokens: {e}"));
                    return Ok(exit::FAILED);
                }
            };
            print!("{}", device::list_text(&devices, now));
            Ok(0)
        }
        [what, name] if what == "revoke" => {
            device::check_name(name)?;
            match store.revoke(name, now) {
                Ok(true) => {
                    println!("revoked: {}", device::who(name, &app));
                    match logged("revoked", name) {
                        Ok(()) => Ok(0),
                        Err(e) => {
                            say(e);
                            Ok(exit::NOT_LOGGED)
                        }
                    }
                }
                Ok(false) => {
                    say(format!("there is no device {name} on this door"));
                    Ok(exit::MISSING)
                }
                Err(e) => {
                    say(format!("could not revoke {name}: {e}"));
                    Ok(exit::FAILED)
                }
            }
        }
        _ => Err("device takes pair <name>, list, or revoke <name>".into()),
    }
}

fn cmd_write(args: &[String]) -> Result<i32, String> {
    let args = parse_write(args, "write")?;
    let settings = Settings::load()?;
    let reads = Reads::new(&settings.reads);
    let path = settings.file_of(&args.file)?;
    settings.limits(&path, true)?;

    let text = read_input("the new text")?;
    write::check_text(&text)?;
    check_size(args.size, &text, "the new text")?;
    let Some(expect) = expected(&reads, &args.who, &path) else {
        return Ok(exit::FAILED);
    };
    write_whole(
        &settings,
        &reads,
        &path,
        &args.who,
        &expect,
        &text,
        Kind::Write,
    )
}

/// What this name read decides what must hold. An unread file must be new.
fn expected(reads: &Reads, who: &str, path: &str) -> Option<Expect> {
    match reads.recall(who, path) {
        Ok(Some(print)) => Some(Expect::Fingerprint(print)),
        Ok(None) => Some(Expect::Absent),
        Err(e) => {
            say(format!("could not look up what {who} read: {e}"));
            None
        }
    }
}

/// The write procedure for the whole new bytes, with its log line and answer.
fn write_whole(
    settings: &Settings,
    reads: &Reads,
    path: &str,
    who: &str,
    expect: &Expect,
    bytes: &[u8],
    kind: Kind,
) -> Result<i32, String> {
    let now = log::utc_now();
    let storage = settings.storage()?;
    // A file that exists has its folders, so a change costs no look.
    let folders = match expect {
        Expect::Absent => match settings.new_folders_for(storage.as_ref(), path) {
            Ok(folders) => folders,
            Err((code, reason)) => {
                say(refusal(code, "nothing written", &reason));
                return Ok(code);
            }
        },
        Expect::Fingerprint(_) => Vec::new(),
    };
    let lock_line = format!("orgthread {who} {now} pid {}", std::process::id());
    let Some(stop) = arm_stop() else {
        return Ok(exit::FAILED);
    };
    let report = write::write_into(
        storage.as_ref(),
        path,
        expect,
        bytes,
        &folders,
        &lock_line,
        &stop,
    );
    // A folder gets its log line only once it exists. A write that failed
    // after its folders were made leaves them, and the log says so.
    let made: Vec<String> = match &report.outcome {
        Outcome::Written { folders, .. } => folders.clone(),
        Outcome::Failed { .. } | Outcome::Restored { .. } | Outcome::NotRestored { .. } => {
            still_there(storage.as_ref(), folders)
        }
        _ => Vec::new(),
    };
    Ok(finish(
        settings, reads, path, who, &now, &report, kind, &made,
    ))
}

/// Takes `--check` out of the arguments, and says if it was there.
fn without_check(args: &[String]) -> (Vec<String>, bool) {
    let check = args.iter().any(|a| a == "--check");
    let rest = args.iter().filter(|a| *a != "--check").cloned().collect();
    (rest, check)
}

/// Bytes on their way out, counted and fingerprinted, and cut at the limit.
struct Counted<W: Write> {
    out: W,
    print: Fingerprinter,
    limit: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.print.size() + buf.len() as u64 > self.limit {
            return Err(io::Error::other("the file grew past the limit"));
        }
        let n = self.out.write(buf)?;
        self.print.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// Any file as exact bytes, in parts, so a large file never sits whole in memory.
fn cmd_download(args: &[String]) -> Result<i32, String> {
    let (args, check) = without_check(args);
    let ReadArgs { file, who, to } = parse_read(&args, "download")?;
    let settings = Settings::load()?;
    let path = settings.path_of(&file)?;
    settings.limits(&path, false)?;
    let limit = transfer::download_limit()?;
    let storage = settings.storage()?;
    let size = match storage.size(&path) {
        Ok(Some(size)) => size,
        Ok(None) => {
            say(format!("there is no file {path}"));
            return Ok(exit::MISSING);
        }
        Err(e) => {
            say(format!("could not look at {path}: {e}"));
            return Ok(exit::FAILED);
        }
    };
    if size > limit {
        say(format!(
            "refused: {path} has {size} bytes, more than the limit of {}",
            transfer::megabytes(limit)
        ));
        return Ok(exit::USAGE);
    }
    if check {
        println!("{size}");
        return Ok(0);
    }
    if to.is_none() && io::stdout().is_terminal() {
        return Err("download gives bytes, not text for a terminal: add --to <copy>".into());
    }
    let reads = Reads::new(&settings.reads);
    reads.tidy();
    let out: Box<dyn Write> = match &to {
        None => Box::new(io::stdout().lock()),
        Some(to) => match new_copy(to, &settings)? {
            Ok(made) => Box::new(made),
            Err(code) => return Ok(code),
        },
    };
    let mut counted = Counted {
        out,
        print: Fingerprinter::default(),
        limit,
    };
    let sent = storage
        .read_to(&path, &mut counted)
        .and_then(|found| counted.flush().map(|()| found));
    let failed = |reason: String| {
        if let Some(to) = &to {
            let _ = fs::remove_file(to);
        }
        say(reason);
    };
    match sent {
        Ok(true) => {}
        Ok(false) => {
            failed(format!("there is no file {path}"));
            return Ok(exit::MISSING);
        }
        Err(e) => {
            failed(format!("could not hand over {path}: {e}"));
            return Ok(exit::FAILED);
        }
    }
    let size = counted.print.size().to_string();
    let print = counted.print.finish();
    // The note comes last: a failed copy must not count as read.
    if let Err(e) = reads.remember(&who, &path, &print) {
        say(format!("could not note this download: {e}"));
        return Ok(exit::FAILED);
    }
    let now = log::utc_now();
    let line = log::line(&[&now, "downloaded", &path, &who, "", &print, &size]);
    if let Err(e) = log::append(&settings.log, &line) {
        say(format!(
            "the log line failed, {}: {e}. The line: {line}",
            settings.log.display()
        ));
        return Ok(exit::NOT_LOGGED);
    }
    Ok(0)
}

/// One zip of a folder, to the output. The summary goes to the error output, so
/// that a person who sends the zip to a file still sees it.
fn cmd_zip(args: &[String]) -> Result<i32, String> {
    let mut words = Vec::new();
    let mut who = None;
    let mut all = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--" => words.extend(rest.by_ref().cloned()),
            "--who" => who = Some(rest.next().ok_or("--who needs a name")?.clone()),
            "--all" => all = true,
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => words.push(other.to_string()),
        }
    }
    let [folder] =
        <[String; 1]>::try_from(words).map_err(|_| "zip needs one folder".to_string())?;
    if folder.is_empty() {
        return Err("zip needs a folder".into());
    }
    let who = checked_who(who)?;
    let settings = Settings::load()?;
    let path = match settings.folder_of(&folder) {
        Ok(path) => path,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let named = if path.is_empty() { "/" } else { path.as_str() };
    settings.limits(named, false)?;
    if io::stdout().is_terminal() {
        return Err("zip gives bytes, not text for a terminal: add > <copy>.zip".into());
    }
    let options = folder_zip::Options {
        all,
        limit: folder_zip::zip_limit()?,
        whole_folders: settings.dropbox,
    };
    let storage = settings.storage()?;
    let limits = |path: &str, writing: bool| settings.limits(path, writing);
    let deny = settings::deny();
    let holds_closed = |folder: &str| search::holds_closed(folder, &deny).is_some();
    let packed = match folder_zip::pack(storage.as_ref(), &path, &options, &limits, &holds_closed) {
        Ok(packed) => packed,
        Err((code, reason)) => {
            say(reason);
            return Ok(code);
        }
    };
    let mut out = io::stdout();
    if let Err(e) = out.write_all(&packed.zip).and_then(|()| out.flush()) {
        say(format!("could not hand over the zip: {e}"));
        return Ok(exit::FAILED);
    }
    eprint!("{}", packed.summary(options.limit));
    let now = log::utc_now();
    let full = packed.full.to_string();
    let line = log::line(&[&now, "zipped", named, &who, "", "", &full]);
    if let Err(e) = log::append(&settings.log, &line) {
        say(format!(
            "the log line failed, {}: {e}. The line: {line}",
            settings.log.display()
        ));
        return Ok(exit::NOT_LOGGED);
    }
    Ok(0)
}

/// Any file, with the rules of write. A file that is not text may go only to
/// the folders of ORGTHREAD_BINARY_ALLOW.
fn cmd_upload(args: &[String]) -> Result<i32, String> {
    let (args, check) = without_check(args);
    // --expect <fingerprint> or --new: the version the caller saw, in place
    // of the one this name read. The device door gives one of them.
    let mut given = None;
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        match arg.as_str() {
            "--expect" => {
                let print = words.next().ok_or("--expect needs a fingerprint")?;
                if print.trim().is_empty() {
                    return Err("--expect needs the fingerprint you saw, and it is empty".into());
                }
                if given.replace(Expect::Fingerprint(print.clone())).is_some() {
                    return Err("upload takes one of --expect and --new".into());
                }
            }
            "--new" => {
                if given.replace(Expect::Absent).is_some() {
                    return Err("upload takes one of --expect and --new".into());
                }
            }
            _ => rest.push(arg.clone()),
        }
    }
    let args = parse_write(&rest, "upload")?;
    let settings = Settings::load()?;
    let reads = Reads::new(&settings.reads);
    let path = settings.file_of(&args.file)?;
    settings.limits(&path, true)?;
    let limit = transfer::upload_limit()?;
    let expect = match given {
        Some(expect) => expect,
        None => match expected(&reads, &args.who, &path) {
            Some(expect) => expect,
            None => return Ok(exit::FAILED),
        },
    };
    if check {
        // Only what can be known before the bytes come: they are checked again then.
        if transfer::named_binary(&path) && !transfer::binary_allowed(&path) {
            say(format!(
                "refused, no link made. {path} has the name of a file that is not text, and such a file may go only to the folders of {}.",
                transfer::BINARY_ALLOW
            ));
            return Ok(exit::USAGE);
        }
        if expect == Expect::Absent {
            let storage = settings.storage()?;
            if let Err((code, reason)) = settings.new_folders_for(storage.as_ref(), &path) {
                say(refusal(code, "no link made", &reason));
                return Ok(code);
            }
            match storage.size(&path) {
                Ok(None) => {}
                Ok(Some(_)) => {
                    say(format!(
                        "refused: {path} exists, and {} has not read it. Download it first with the same name.",
                        args.who
                    ));
                    return Ok(exit::EXISTS);
                }
                Err(e) => {
                    say(format!("could not look at {path}: {e}"));
                    return Ok(exit::FAILED);
                }
            }
        }
        return Ok(0);
    }
    let mut bytes = Vec::new();
    io::stdin()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("could not read the new file: {e}"))?;
    if bytes.len() as u64 > limit {
        say(format!(
            "refused, nothing written. The new file has more than the limit of {}.",
            transfer::megabytes(limit)
        ));
        return Ok(exit::USAGE);
    }
    check_size(args.size, &bytes, "the new file")?;
    if bytes.is_empty() {
        return Err("the new file is empty, and an empty upload is refused".into());
    }
    let binary = write::check_text(&bytes).is_err();
    if binary && !transfer::binary_allowed(&path) {
        say(format!(
            "refused, nothing written. {path} is not text, and a file that is not text may go only to the folders of {}.",
            transfer::BINARY_ALLOW
        ));
        return Ok(exit::USAGE);
    }
    write_whole(
        &settings,
        &reads,
        &path,
        &args.who,
        &expect,
        &bytes,
        Kind::Upload { binary },
    )
}

/// One file, only the version this name saw. The steps live in `delete.rs`.
fn cmd_delete(args: &[String]) -> Result<i32, String> {
    let (args, check) = without_check(args);
    let mut expect = None;
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        if arg == "--expect" {
            expect = Some(words.next().ok_or("--expect needs a fingerprint")?.clone());
        } else {
            rest.push(arg.clone());
        }
    }
    let ReadArgs { file, who, to } = parse_read(&rest, "delete")?;
    if to.is_some() {
        return Err("there is no option --to for delete".into());
    }
    // An empty value is wrong use, never a version: refused before any lock or log.
    if expect
        .as_deref()
        .is_some_and(|print| print.trim().is_empty())
    {
        return Err("--expect needs the fingerprint you saw, and it is empty".into());
    }
    let settings = Settings::load()?;
    let path = settings.path_of(&file)?;
    settings.limits(&path, true)?;
    let allow = settings::delete_allow();
    if let Some(refused) = delete::gate(&path, &allow) {
        say(delete::message(&path, &who, &refused));
        // A check is a dry run and logs nothing; a real delete logs the refusal.
        if !check {
            let line = delete::log_line(&log::utc_now(), &path, &who, &refused);
            if let Err(e) = log::append(&settings.log, &line) {
                say(format!(
                    "the log line failed, {}: {e}. The line: {line}",
                    settings.log.display()
                ));
            }
        }
        return Ok(refused.code());
    }
    let reads = Reads::new(&settings.reads);
    let noted = reads
        .recall_rev(&who, &path)
        .map_err(|e| format!("could not look up what {who} read: {e}"))?;
    let known = delete::known(noted, expect.as_deref());
    let storage = settings.storage()?;
    if check {
        let outcome = delete::check(storage.as_ref(), &path, &known);
        let text = delete::message(&path, &who, &outcome);
        match outcome.code() {
            0 => println!("{text}"),
            _ => say(text),
        }
        return Ok(outcome.code());
    }
    let now = log::utc_now();
    let lock_line = format!("orgthread {who} {now} pid {}", std::process::id());
    let Some(stop) = arm_stop() else {
        return Ok(exit::FAILED);
    };
    // In Dropbox mode, on a server, no text may stay on the disk.
    let versions = Versions::new(&settings.versions);
    let keep = |bytes: &[u8]| versions.save(bytes);
    let keep: delete::Keep = (!settings.dropbox).then_some(&keep);
    let report = delete::delete(storage.as_ref(), &path, &known, keep, &lock_line, &stop);
    let line = delete::log_line(&now, &path, &who, &report.outcome);
    let logged = log::append(&settings.log, &line);
    let text = delete::message(&path, &who, &report.outcome);
    match report.outcome {
        delete::Outcome::Deleted { .. } => {
            println!("{text}");
            // The file is gone by this name's own delete: its note goes too, so
            // a new file under the same name is not "gone since you read it".
            if let Err(e) = reads.forget(&who, &path) {
                say(format!(
                    "could not clear the note of this delete, so a new {path} by {who} may be refused: {e}"
                ));
            }
        }
        _ => say(text),
    }
    if let Some(old) = &report.took_over {
        say(format!(
            "a writer that stopped over 15 minutes ago was cleared first: {old}"
        ));
    }
    if let Some(other) = &report.lock_lost {
        say(format!(
            "another writer may have been at work during this delete. Check {path}. That writer: {other}"
        ));
    }
    if let Err(e) = &logged {
        say(format!(
            "the log line failed, {}: {e}. The line: {line}",
            settings.log.display()
        ));
    }
    Ok(report.exit_code(logged.is_ok()))
}

/// The guards of new folders for the new name of a copy or a move, before the
/// lock, as `new_folders_for` has them. With no `ORGTHREAD_FIXED_FOLDERS` and
/// no opening rule in `ORGTHREAD_DENY` there is no guard and no look: then a
/// new folder is closed only where the new name is closed too, and the limits
/// refused that before. `Ok` holds the reason of a refusal, `Err` a look that
/// failed.
fn folder_refusal(
    settings: &Settings,
    storage: &dyn Storage,
    to: &str,
) -> Option<Result<String, String>> {
    if settings::fixed_folders().trim().is_empty() && !write::has_opening(&settings::deny()) {
        return None;
    }
    match settings.new_folders_for(storage, to) {
        Ok(_) => None,
        Err((code, reason)) if code == exit::USAGE => Some(Ok(reason)),
        Err((_, reason)) => Some(Err(reason)),
    }
}

/// One file to a new name. The steps live in `copy.rs`.
fn cmd_copy(args: &[String]) -> Result<i32, String> {
    let mut names = Vec::new();
    let mut who = None;
    let mut expect = None;
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        match arg.as_str() {
            "--who" => who = Some(words.next().ok_or("--who needs a name")?.clone()),
            "--fingerprint" => {
                expect = Some(
                    words
                        .next()
                        .ok_or("--fingerprint needs the fingerprint of the source")?
                        .clone(),
                );
            }
            // After --, each word is a path, also one that starts with --.
            "--" => names.extend(words.by_ref().cloned()),
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => names.push(other.to_string()),
        }
    }
    let [from, to] = names.as_slice() else {
        return Err("copy takes two files: the source, then the new name".into());
    };
    let who = checked_who(who)?;
    // An empty value is wrong use, never a version: refused before any lock or log.
    if expect
        .as_deref()
        .is_some_and(|print| print.trim().is_empty())
    {
        return Err("--fingerprint needs the fingerprint of the source, and it is empty".into());
    }
    let settings = Settings::load()?;
    let from = settings.path_of(from)?;
    let to = settings.target_of(to)?;
    let now = log::utc_now();
    let refuse = |outcome: copy::Outcome| {
        say(copy::message(&from, &to, &outcome));
        let line = copy::log_line(&now, &from, &to, &who, &outcome);
        if let Err(e) = log::append(&settings.log, &line) {
            say(format!(
                "the log line failed, {}: {e}. The line: {line}",
                settings.log.display()
            ));
        }
        Ok(outcome.code())
    };
    // The source must be open for reading, the target for writing.
    let limits = settings
        .limits(&from, false)
        .and_then(|()| settings.limits(&to, true));
    if let Err(reason) = limits {
        return refuse(copy::Outcome::NotAllowed { reason });
    }
    if let Some(reason) = settings.not_text_to(&from, &to) {
        return refuse(copy::Outcome::NotText { reason });
    }
    let storage = settings.storage()?;
    if let Some(refused) = folder_refusal(&settings, storage.as_ref(), &to) {
        return match refused {
            Ok(reason) => refuse(copy::Outcome::NotAllowed { reason }),
            Err(reason) => refuse(copy::Outcome::Failed { reason }),
        };
    }
    let lock_line = format!("orgthread {who} {now} pid {}", std::process::id());
    let Some(stop) = arm_stop() else {
        return Ok(exit::FAILED);
    };
    let report = copy::copy(
        storage.as_ref(),
        &from,
        &to,
        expect.as_deref(),
        &lock_line,
        &stop,
    );
    let line = copy::log_line(&now, &from, &to, &who, &report.outcome);
    let failures = settings.log_all(&now, &who, &report.folders, &line);
    let text = copy::message(&from, &to, &report.outcome);
    match report.outcome {
        copy::Outcome::Copied { .. } => println!("{text}"),
        _ => say(text),
    }
    if let Some(old) = &report.took_over {
        say(format!(
            "a writer that stopped over 15 minutes ago was cleared first: {old}"
        ));
    }
    if let Some(other) = &report.lock_lost {
        say(format!(
            "another writer may have been at work during this copy. Check {to}. That writer: {other}"
        ));
    }
    if !report.folders.is_empty() && !matches!(report.outcome, copy::Outcome::Copied { .. }) {
        say(format!(
            "these new folders were made, and they stay: {}",
            report.folders.join(", ")
        ));
    }
    for failure in &failures {
        say(failure.clone());
    }
    if let Some(reason) = &report.lock_left {
        say(format!(
            "the copy is made, but orgthread's clean-up did not finish: {reason}. There is nothing to do: {to} is free again within 15 minutes."
        ));
    }
    Ok(report.exit_code(failures.is_empty()))
}

/// One file to a new name, or a rename. The steps live in `mv.rs`.
fn cmd_move(args: &[String]) -> Result<i32, String> {
    let mut names = Vec::new();
    let mut who = None;
    let mut expect = None;
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        match arg.as_str() {
            "--who" => who = Some(words.next().ok_or("--who needs a name")?.clone()),
            "--fingerprint" => {
                expect = Some(
                    words
                        .next()
                        .ok_or("--fingerprint needs the fingerprint of the file")?
                        .clone(),
                );
            }
            // After --, each word is a path, also one that starts with --.
            "--" => names.extend(words.by_ref().cloned()),
            other if other.starts_with("--") => return Err(format!("there is no option {other}")),
            other => names.push(other.to_string()),
        }
    }
    let [from, to] = names.as_slice() else {
        return Err("move takes two files: the file, then its new name".into());
    };
    let who = checked_who(who)?;
    // An empty value is wrong use, never a version: refused before any lock or log.
    if expect
        .as_deref()
        .is_some_and(|print| print.trim().is_empty())
    {
        return Err("--fingerprint needs the fingerprint of the file, and it is empty".into());
    }
    let settings = Settings::load()?;
    // Locally a folder is no wrong path here: the move refuses it, and logs it.
    let from = if settings.dropbox {
        settings.path_of(from)?
    } else {
        path_in_root(from, &settings.root)?
    };
    let to = settings.target_of(to)?;
    let now = log::utc_now();
    let refuse = |outcome: mv::Outcome| {
        say(mv::message(&from, &to, &outcome));
        let line = mv::log_line(&now, &from, &to, &who, &outcome);
        if let Err(e) = log::append(&settings.log, &line) {
            say(format!(
                "the log line failed, {}: {e}. The line: {line}",
                settings.log.display()
            ));
        }
        Ok(outcome.code())
    };
    // The old name disappears and the new one appears: both are writes.
    let limits = settings
        .limits(&from, true)
        .and_then(|()| settings.limits(&to, true));
    if let Err(reason) = limits {
        return refuse(mv::Outcome::NotAllowed { reason });
    }
    let allow = settings::move_allow();
    if let Some(refused) = mv::gate(&from, &to, &allow) {
        return refuse(refused);
    }
    if let Some(reason) = settings.not_text_to(&from, &to) {
        return refuse(mv::Outcome::NotText { reason });
    }
    let storage = settings.storage()?;
    if let Some(refused) = folder_refusal(&settings, storage.as_ref(), &to) {
        return match refused {
            Ok(reason) => refuse(mv::Outcome::NotAllowed { reason }),
            Err(reason) => refuse(mv::Outcome::Failed { reason }),
        };
    }
    let lock_line = format!("orgthread {who} {now} pid {}", std::process::id());
    let Some(stop) = arm_stop() else {
        return Ok(exit::FAILED);
    };
    let report = mv::move_file(
        storage.as_ref(),
        &from,
        &to,
        expect.as_deref(),
        &lock_line,
        &stop,
    );
    let line = mv::log_line(&now, &from, &to, &who, &report.outcome);
    let failures = settings.log_all(&now, &who, &report.folders, &line);
    let text = mv::message(&from, &to, &report.outcome);
    match report.outcome {
        mv::Outcome::Moved { .. } => println!("{text}"),
        _ => say(text),
    }
    if let Some(old) = &report.took_over {
        say(format!(
            "a writer that stopped over 15 minutes ago was cleared first: {old}"
        ));
    }
    if let Some(other) = &report.lock_lost {
        say(format!(
            "another writer may have been at work during this move. Check {from} and {to}. That writer: {other}"
        ));
    }
    if !report.folders.is_empty() && !matches!(report.outcome, mv::Outcome::Moved { .. }) {
        say(format!(
            "these new folders were made, and they stay: {}",
            report.folders.join(", ")
        ));
    }
    for failure in &failures {
        say(failure.clone());
    }
    if let Some(reason) = &report.lock_left {
        say(format!(
            "the move is done, but orgthread's clean-up did not finish: {reason}. There is nothing to do: both names are free again within 15 minutes."
        ));
    }
    Ok(report.exit_code(failures.is_empty()))
}

fn cmd_patch(args: &[String]) -> Result<i32, String> {
    let args = parse_write(args, "patch")?;
    let settings = Settings::load()?;
    let reads = Reads::new(&settings.reads);
    let path = settings.path_of(&args.file)?;
    settings.limits(&path, true)?;

    let input = read_input("the patch")?;
    check_size(args.size, &input, "the patch")?;
    let patch = Patch::parse(&input)?;

    let now = log::utc_now();
    // The exact text of each edit is the check, but this name must know the file.
    match reads.recall(&args.who, &path) {
        Ok(Some(_)) => {}
        Ok(None) => {
            let line = log::line(&[&now, "not-read", &path, &args.who, "", "", ""]);
            let logged = log::append(&settings.log, &line);
            say(format!(
                "refused, nothing written. {} has not read {path}. Read it first with: orgthread read <file> --who <same name>",
                args.who
            ));
            if let Err(e) = &logged {
                say(format!(
                    "the log line failed, {}: {e}. The line: {line}",
                    settings.log.display()
                ));
            }
            return Ok(exit::EXISTS);
        }
        Err(e) => {
            say(format!("could not look up what {} read: {e}", args.who));
            return Ok(exit::FAILED);
        }
    }

    let storage = settings.storage()?;
    let lock_line = format!("orgthread {} {now} pid {}", args.who, std::process::id());
    let Some(stop) = arm_stop() else {
        return Ok(exit::FAILED);
    };
    let build = |old: &[u8]| -> Result<(Vec<u8>, Vec<String>), Refusal> {
        let old = std::str::from_utf8(old)
            .map_err(|_| Refusal::NotText("the file is not valid UTF-8".into()))?;
        let applied = patch::apply(old, &patch).map_err(Refusal::Misfit)?;
        let text = applied.text.into_bytes();
        write::check_text(&text).map_err(|reason| {
            Refusal::NotText(reason.replace("the new text", "the text after the patch"))
        })?;
        Ok((text, applied.notes))
    };
    let report = write::patch_unless_stopped(storage.as_ref(), &path, &build, &lock_line, &stop);
    let kind = Kind::Patch {
        edits: patch.edits.len(),
        append: patch.append.is_some(),
    };
    Ok(finish(
        &settings,
        &reads,
        &path,
        &args.who,
        &now,
        &report,
        kind,
        &[],
    ))
}

/// The whole standard input.
fn read_input(what: &str) -> Result<Vec<u8>, String> {
    let mut input = Vec::new();
    io::stdin()
        .read_to_end(&mut input)
        .map_err(|e| format!("could not read {what}: {e}"))?;
    Ok(input)
}

/// With --size, a cut-off input is refused.
fn check_size(size: Option<usize>, input: &[u8], what: &str) -> Result<(), String> {
    match size {
        Some(size) if size != input.len() => Err(format!(
            "{what} has {} bytes, not the {size} of --size, so it may be cut off",
            input.len()
        )),
        _ => Ok(()),
    }
}

fn arm_stop() -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    match stop::arm() {
        Ok(stop) => Some(stop),
        Err(e) => {
            say(format!(
                "could not prepare for a stop, so nothing is written: {e}"
            ));
            None
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Write,
    Patch {
        edits: usize,
        append: bool,
    },
    /// A file that is not text gets no copy for the diff screen.
    Upload {
        binary: bool,
    },
}

/// The log lines, the answer and the exit code of a write or a patch. `made`
/// are the folders this write made: each gets a `made-folder` line first.
#[allow(clippy::too_many_arguments)]
fn finish(
    settings: &Settings,
    reads: &Reads,
    path: &str,
    who: &str,
    now: &str,
    report: &write::Report,
    kind: Kind,
    made: &[String],
) -> i32 {
    let patching = matches!(kind, Kind::Patch { .. });
    let (before, after, size) = match &report.outcome {
        Outcome::Written { old, new, size, .. } => (
            old.clone().unwrap_or_default(),
            new.clone(),
            size.to_string(),
        ),
        // A refusal for a changed file logs what was expected and what was found.
        Outcome::Changed { expected, found } => (expected.clone(), found.clone(), String::new()),
        _ => (String::new(), String::new(), String::new()),
    };
    let word = match (&report.outcome, patching) {
        (Outcome::Written { .. }, true) => "patched",
        (outcome, _) => outcome.word(),
    };
    let line = log::line(&[now, word, path, who, &before, &after, &size]);

    // First the log. A closed output must never hide what happened to the file.
    let failures = settings.log_all(now, who, made, &line);
    let saved = |rescued: &Option<String>| match rescued {
        Some(_) => " What the file held instead is kept for its owner: orgthread watch shows it.",
        None => "",
    };
    match &report.outcome {
        Outcome::Written {
            new,
            size,
            old_text,
            new_text,
            notes,
            ..
        } => {
            // Only for a person's diff, so a failure here does not fail the write.
            // In Dropbox mode, on a server, no text may stay on the disk.
            if !settings.dropbox && !matches!(kind, Kind::Upload { binary: true }) {
                let versions = Versions::new(&settings.versions);
                if let Err(e) = versions.keep(old_text.as_deref(), new_text) {
                    say(format!("could not keep a copy for the diff screen: {e}"));
                }
            }
            // A next write of this agent needs no new read: it knows this text.
            if let Err(e) = reads.remember(who, path, new) {
                say(format!(
                    "could not note this write, so read before the next one: {e}"
                ));
            }
            let mut out = io::stdout();
            let _ = match kind {
                Kind::Write | Kind::Upload { .. } if made.is_empty() => {
                    writeln!(out, "written: {path}, {size} bytes")
                }
                Kind::Write | Kind::Upload { .. } => writeln!(
                    out,
                    "written: {path}, {size} bytes, new folders: {}",
                    made.join(", ")
                ),
                Kind::Patch { edits, append } => {
                    let mut parts = Vec::new();
                    if edits > 0 {
                        parts.push(format!("{edits} edit{}", if edits == 1 { "" } else { "s" }));
                    }
                    if append {
                        parts.push("1 append".to_string());
                    }
                    writeln!(out, "patched: {path}, {}, {size} bytes", parts.join(", "))
                }
            };
            for note in notes {
                let _ = writeln!(out, "note: {note}");
            }
        }
        Outcome::Locked { holder, age } => say(format!(
            "refused, nothing written. {path} is busy since {} s with another writer: {holder}. Try again in a moment.",
            age.as_secs()
        )),
        Outcome::Changed { .. } if patching => say(format!(
            "refused, nothing written. {path} changed during the patch. Send the same patch again."
        )),
        Outcome::Changed { .. } => say(format!(
            "refused, nothing written. {path} changed since you read it. Read it again and build the change from that text."
        )),
        Outcome::Exists { .. } => say(format!(
            "refused, nothing written. {path} exists, and {who} has not read it. Read it first with: orgthread read <file> --who <same name>"
        )),
        Outcome::Missing { .. } if patching => say(format!(
            "refused, nothing written. There is no file {path}. A new file is made with write."
        )),
        Outcome::Missing { .. } => say(format!(
            "refused, nothing written. {path} is gone since you read it."
        )),
        Outcome::Misfit { reason } => say(format!("refused, nothing written. {reason}")),
        Outcome::NotText { reason } => say(format!("refused, nothing written. {path}: {reason}")),
        Outcome::Restored { reason, rescued } => say(format!(
            "the check after the write failed: {reason}. The old state of {path} is back.{}",
            saved(rescued)
        )),
        Outcome::NotRestored { reason, rescued } => say(format!(
            "DAMAGE POSSIBLE. The check after the write failed: {reason}. Look at {path} now. Its old version is in the Dropbox history.{}",
            saved(rescued)
        )),
        Outcome::Failed { reason } => say(format!("failed, {path} is unchanged: {reason}")),
    }
    if let Some(old) = &report.took_over {
        say(format!(
            "a writer that stopped over 15 minutes ago was cleared first: {old}"
        ));
    }
    if let Some(other) = &report.lock_lost {
        say(format!(
            "another writer may have been at work during this write. Check {path}. That writer: {other}"
        ));
    }
    if !made.is_empty() && !matches!(report.outcome, Outcome::Written { .. }) {
        say(format!(
            "these new folders were made, and they stay: {}",
            made.join(", ")
        ));
    }
    for failure in &failures {
        say(failure.clone());
    }
    if let Some(reason) = &report.lock_left {
        say(format!(
            "the file is written, but orgthread's clean-up did not finish: {reason}. There is nothing to do: {path} is free again within 15 minutes."
        ));
    }
    report.exit_code(failures.is_empty())
}

/// The words of a stop before the lock: a refusal for wrong use, else a failure.
fn refusal(code: i32, nothing: &str, reason: &str) -> String {
    if code == exit::USAGE {
        format!("refused, {nothing}. {reason}")
    } else {
        format!("failed, {nothing}: {reason}")
    }
}

/// A closed error output must not stop the command.
fn say(message: String) {
    let _ = writeln!(io::stderr(), "orgthread: {message}");
}
