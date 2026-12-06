//! The one list of all settings, and the only place that reads them.
//!
//! Each setting is a line `ORGTHREAD_<NAME>=<value>`, in the environment or in
//! the file `.env` beside the program. A name that the environment holds wins
//! over `.env`. The list below gives each setting its kind of value, its
//! default, the doors that use it, its group on the screen, whether it is a
//! secret, and its help line. `--help`, `docs/settings.md`, the screen of
//! `orgthread config`, `config --check` and the check at start all come from it.
//!
//! No other file of `src/` reads an `ORGTHREAD_` setting: each reader below
//! keeps the exact meaning that the code had before this list, value by value.
//! The tests at the end hold the old code and prove it.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The start of every setting name.
pub const PREFIX: &str = "ORGTHREAD_";

pub const ROOT: &str = "ORGTHREAD_ROOT";
pub const LOCK_DIR: &str = "ORGTHREAD_LOCK_DIR";
pub const LOG: &str = "ORGTHREAD_LOG";
pub const READS: &str = "ORGTHREAD_READS";
pub const VERSIONS: &str = "ORGTHREAD_VERSIONS";
pub const OWNER: &str = "ORGTHREAD_OWNER";
pub const ALLOW: &str = "ORGTHREAD_ALLOW";
pub const DENY: &str = "ORGTHREAD_DENY";
pub const READ_ONLY: &str = "ORGTHREAD_READ_ONLY";
pub const BINARY_ALLOW: &str = "ORGTHREAD_BINARY_ALLOW";
pub const DELETE_ALLOW: &str = "ORGTHREAD_DELETE_ALLOW";
pub const MOVE_ALLOW: &str = "ORGTHREAD_MOVE_ALLOW";
pub const FIXED_FOLDERS: &str = "ORGTHREAD_FIXED_FOLDERS";
pub const DOWNLOAD_MB: &str = "ORGTHREAD_DOWNLOAD_MB";
pub const UPLOAD_MB: &str = "ORGTHREAD_UPLOAD_MB";
pub const SEARCH_MB: &str = "ORGTHREAD_SEARCH_MB";
pub const ZIP_MB: &str = "ORGTHREAD_ZIP_MB";
pub const STORAGE: &str = "ORGTHREAD_STORAGE";
pub const DROPBOX_APP_KEY: &str = "ORGTHREAD_DROPBOX_APP_KEY";
pub const DROPBOX_API: &str = "ORGTHREAD_DROPBOX_API";
pub const DROPBOX_CONTENT: &str = "ORGTHREAD_DROPBOX_CONTENT";
pub const PUBLIC_URL: &str = "ORGTHREAD_PUBLIC_URL";
pub const LOGINS: &str = "ORGTHREAD_LOGINS";
pub const LISTEN_ANYWHERE: &str = "ORGTHREAD_LISTEN_ANYWHERE";
pub const DROPBOX_TOKEN: &str = "ORGTHREAD_DROPBOX_TOKEN";
pub const DROPBOX_REFRESH: &str = "ORGTHREAD_DROPBOX_REFRESH";
pub const DROPBOX_APP_SECRET: &str = "ORGTHREAD_DROPBOX_APP_SECRET";
pub const LOGIN_HASH: &str = "ORGTHREAD_LOGIN_HASH";
pub const DEVICE_APP: &str = "ORGTHREAD_DEVICE_APP";
pub const DEVICE_READ: &str = "ORGTHREAD_DEVICE_READ";
pub const DEVICE_PATCH: &str = "ORGTHREAD_DEVICE_PATCH";
pub const DEVICE_LIST: &str = "ORGTHREAD_DEVICE_LIST";
pub const DEVICE_CAPPED: &str = "ORGTHREAD_DEVICE_CAPPED";
pub const DEVICE_CAP_HOUR: &str = "ORGTHREAD_DEVICE_CAP_HOUR";
pub const DEVICE_CAP_DAY: &str = "ORGTHREAD_DEVICE_CAP_DAY";
pub const DEVICE_NOTIFY: &str = "ORGTHREAD_DEVICE_NOTIFY";
pub const DEVICE_DOWNLOAD: &str = "ORGTHREAD_DEVICE_DOWNLOAD";
pub const DEVICE_UPLOAD: &str = "ORGTHREAD_DEVICE_UPLOAD";
pub const DEVICE_TRASH: &str = "ORGTHREAD_DEVICE_TRASH";
pub const DEVICE_FILE_MB: &str = "ORGTHREAD_DEVICE_FILE_MB";
pub const DEVICE_CAP_MB_DAY: &str = "ORGTHREAD_DEVICE_CAP_MB_DAY";
pub const DEVICES: &str = "ORGTHREAD_DEVICES";
pub const DROPBOX_NOTIFY: &str = "ORGTHREAD_DROPBOX_NOTIFY";
pub const EMBED_URL: &str = "ORGTHREAD_EMBED_URL";
pub const EMBED_MODEL: &str = "ORGTHREAD_EMBED_MODEL";
pub const EMBED_KEY: &str = "ORGTHREAD_EMBED_KEY";
pub const CATALOG_FOLDER: &str = "ORGTHREAD_CATALOG_FOLDER";
pub const CATALOG_FILE: &str = "ORGTHREAD_CATALOG_FILE";
pub const CATALOG_SKIP: &str = "ORGTHREAD_CATALOG_SKIP";
pub const CATALOG_SUMMARY: &str = "ORGTHREAD_CATALOG_SUMMARY";
pub const MEANING_DB: &str = "ORGTHREAD_MEANING_DB";

/// The kind of value a setting takes. It decides what a right value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A path of a file or a folder. It may not be empty.
    Path,
    /// Folders or files, separated by commas.
    Paths,
    /// The folders or files of `ORGTHREAD_DENY`, separated by commas. A rule
    /// that starts with `!` opens a path inside a closing rule.
    Deny,
    /// A whole number of MB of 1,000,000 bytes. Empty means the default.
    Megabytes,
    /// A name on one line. Empty means the default.
    Name,
    /// `dropbox` or `local`. Empty means a local folder.
    Storage,
    /// `yes` or `no`. Empty means no.
    YesNo,
    /// An address that starts with `https://`. Empty means not set.
    PublicAddress,
    /// An address that starts with `http://` or `https://`.
    Address,
    /// The 64 signs that `orgthread password-hash` gives. Empty means not set.
    Hash,
    /// Any text on one line. Empty means not set.
    Text,
    /// Folders of a device door, each from the root with `/` at both ends.
    Folders,
    /// Files of a device door, each from the root, where `*` stands for any
    /// part of a name.
    Files,
    /// A whole number from 1. Empty means the default.
    Count,
    /// One folder or file from the root, starting with `/`. Empty means not set.
    StoragePath,
    /// An address that starts with `http://` or `https://`. Empty means off.
    AddressOrOff,
}

impl Kind {
    /// The fixed values of a kind, chosen with up and down in place of typing.
    /// Empty for a kind that is typed.
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Kind::Storage => &["local", "dropbox"],
            Kind::YesNo => &["yes", "no"],
            _ => &[],
        }
    }

    /// What a right value looks like, in a few words.
    pub fn rule(self) -> &'static str {
        match self {
            Kind::Path => "a path, not empty",
            Kind::Paths => "paths, separated by commas",
            Kind::Deny => "paths, separated by commas, ! in front opens a path inside one",
            Kind::Megabytes => "a whole number",
            Kind::Name => "a name on one line",
            Kind::Storage => "dropbox or local",
            Kind::YesNo => "yes or no",
            Kind::PublicAddress => "an address that starts with https://",
            Kind::Address => "an address that starts with http:// or https://",
            Kind::Hash => "the 64 signs of orgthread password-hash",
            Kind::Text => "text on one line",
            Kind::Folders => "folders from the root, with / at both ends",
            Kind::Files => "files from the root, * for any part of a name",
            Kind::Count => "a whole number from 1",
            Kind::StoragePath => "one path from the root that starts with /",
            Kind::AddressOrOff => "an address that starts with http:// or https://, or empty",
        }
    }
}

/// The doors that read a setting: the local folder on the Mac, the Dropbox API
/// on a server, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doors {
    Both,
    Local,
    Dropbox,
}

impl Doors {
    /// True when a door with this storage reads the setting: `dropbox` is the
    /// value of `ORGTHREAD_STORAGE` in effect.
    pub fn fits(self, dropbox: bool) -> bool {
        match self {
            Doors::Both => true,
            Doors::Local => !dropbox,
            Doors::Dropbox => dropbox,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Doors::Both => "both",
            Doors::Local => "local folder",
            Doors::Dropbox => "Dropbox",
        }
    }
}

/// The groups of the screen, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Basics,
    FoldersAndLogs,
    Limits,
    Sizes,
    Dropbox,
    Server,
    Device,
    Meaning,
    Secrets,
}

impl Group {
    pub const ALL: [Group; 9] = [
        Group::Basics,
        Group::FoldersAndLogs,
        Group::Limits,
        Group::Sizes,
        Group::Dropbox,
        Group::Server,
        Group::Device,
        Group::Meaning,
        Group::Secrets,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Basics => "Basics",
            Group::FoldersAndLogs => "Folders and logs",
            Group::Limits => "Limits",
            Group::Sizes => "Sizes",
            Group::Dropbox => "Dropbox",
            Group::Server => "Server",
            Group::Device => "Device door",
            Group::Meaning => "Search by meaning",
            Group::Secrets => "Secrets",
        }
    }
}

/// How a chat sees a setting through the MCP tool `config`, and the terminal
/// through `config --check`. Each entry of the list names one: there is no
/// default, so a new entry without a mark does not compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chat {
    /// The value shows as it is.
    Shown,
    /// The value shows with its private parts masked: the home folder of a
    /// path as `~`, and the user, the password and the query of an address.
    /// A wrong value never repeats the value.
    Masked,
    /// Only `set` or `not set` shows. Every secret is hidden.
    Hidden,
}

impl Chat {
    pub fn word(self) -> &'static str {
        match self {
            Chat::Shown => "shown",
            Chat::Masked => "masked",
            Chat::Hidden => "hidden",
        }
    }
}

/// One setting of the list. Each entry names its chat view mark: with it, an
/// entry compiles,
///
/// ```
/// use orgthread::settings::{Chat, Doors, Group, Kind, Setting};
/// let _ = Setting { name: "ORGTHREAD_NEW", kind: Kind::Name, default: "", doors: Doors::Both,
///     group: Group::Basics, secret: false, chat: Chat::Shown, help: "" };
/// ```
///
/// and without it, it does not:
///
/// ```compile_fail
/// use orgthread::settings::{Doors, Group, Kind, Setting};
/// let _ = Setting { name: "ORGTHREAD_NEW", kind: Kind::Name, default: "", doors: Doors::Both,
///     group: Group::Basics, secret: false, help: "" };
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: &'static str,
    pub kind: Kind,
    /// The value or the place that holds when the setting is not there, in words.
    pub default: &'static str,
    pub doors: Doors,
    pub group: Group,
    /// A secret is never shown: only "set" or "not set".
    pub secret: bool,
    /// How a chat and `config --check` see the value.
    pub chat: Chat,
    /// One sentence or two: what the setting does.
    pub help: &'static str,
}

const fn setting(
    name: &'static str,
    kind: Kind,
    default: &'static str,
    doors: Doors,
    group: Group,
    chat: Chat,
    help: &'static str,
) -> Setting {
    Setting {
        name,
        kind,
        default,
        doors,
        group,
        secret: false,
        chat,
        help,
    }
}

const fn secret(
    name: &'static str,
    kind: Kind,
    doors: Doors,
    chat: Chat,
    help: &'static str,
) -> Setting {
    // A secret marked otherwise stops the build.
    assert!(matches!(chat, Chat::Hidden), "a secret is always hidden");
    Setting {
        name,
        kind,
        default: "none",
        doors,
        group: Group::Secrets,
        secret: true,
        chat,
        help,
    }
}

use Chat::{Hidden, Masked, Shown};
use Doors::{Both, Dropbox as DropboxDoor, Local};
use Group::{
    Basics, Device, Dropbox as DropboxGroup, FoldersAndLogs, Limits, Meaning, Server, Sizes,
};

/// Every setting, in the order of the screen.
pub const ALL: [Setting; 51] = [
    setting(
        OWNER,
        Kind::Name,
        "owner",
        Both,
        Basics,
        Shown,
        "Your name, for the log lines of a revert in watch and of a change in config: <name> (watch), <name> (config).",
    ),
    setting(
        STORAGE,
        Kind::Storage,
        "local",
        Both,
        Basics,
        Shown,
        "dropbox: use the Dropbox API, with paths from its root, such as /org/a.md. It keeps no copies on the disk. local: a folder on this machine.",
    ),
    setting(
        ROOT,
        Kind::Path,
        "~/Library/CloudStorage/Dropbox",
        Local,
        FoldersAndLogs,
        Masked,
        "The folder that all paths live in.",
    ),
    setting(
        LOCK_DIR,
        Kind::Path,
        ".locks beside the program",
        Both,
        FoldersAndLogs,
        Masked,
        "The locks of orgthread, on this machine only. A path that does not start with / starts at the folder of the program. For a local folder, keep it on the same disk as ORGTHREAD_ROOT.",
    ),
    setting(
        LOG,
        Kind::Path,
        "state/writes.log beside the program",
        Both,
        FoldersAndLogs,
        Masked,
        "The log file: one line per write, refusal and change of a setting, never a text. The sign-in log of serve --http goes into its folder, one file per month: door-YYYY-MM.log.",
    ),
    setting(
        READS,
        Kind::Path,
        "state/reads beside the program",
        Both,
        FoldersAndLogs,
        Masked,
        "The notes of what each name read.",
    ),
    setting(
        VERSIONS,
        Kind::Path,
        "state/versions beside the program",
        Local,
        FoldersAndLogs,
        Masked,
        "A copy of each version written, for 30 days, for the diff screen and the revert of watch.",
    ),
    setting(
        ALLOW,
        Kind::Paths,
        "all",
        Both,
        Limits,
        Shown,
        "Comma-separated folders or files that a door may touch.",
    ),
    setting(
        DENY,
        Kind::Deny,
        "none",
        Both,
        Limits,
        Shown,
        "Comma-separated folders or files that a door may not touch. A path with ! in front opens a path inside them again. The rule with the most parts wins.",
    ),
    setting(
        READ_ONLY,
        Kind::Paths,
        "none",
        Both,
        Limits,
        Shown,
        "Comma-separated folders or files that a door may only read.",
    ),
    setting(
        BINARY_ALLOW,
        Kind::Paths,
        "none",
        Both,
        Limits,
        Shown,
        "Comma-separated folders where a file that is not text may go, by upload, copy or move.",
    ),
    setting(
        DELETE_ALLOW,
        Kind::Paths,
        "none, so every delete is refused",
        Both,
        Limits,
        Shown,
        "Comma-separated folders where delete may remove a file.",
    ),
    setting(
        MOVE_ALLOW,
        Kind::Paths,
        "not set, so move has only the other limits",
        Both,
        Limits,
        Shown,
        "Comma-separated folders. When set, move needs both names in them.",
    ),
    setting(
        FIXED_FOLDERS,
        Kind::Paths,
        "not set, so any new folder is made",
        Both,
        Limits,
        Shown,
        "Comma-separated folders: no new folder may appear directly inside them, for write, upload, copy and move. Deeper new folders are fine. / stands for the root.",
    ),
    setting(
        DOWNLOAD_MB,
        Kind::Megabytes,
        "250",
        Both,
        Sizes,
        Shown,
        "The largest download, in MB of 1,000,000 bytes.",
    ),
    setting(
        UPLOAD_MB,
        Kind::Megabytes,
        "20",
        Both,
        Sizes,
        Shown,
        "The largest upload, in MB of 1,000,000 bytes.",
    ),
    setting(
        SEARCH_MB,
        Kind::Megabytes,
        "25",
        Both,
        Sizes,
        Shown,
        "With Dropbox, the largest zip of a search, in MB. With a local folder, the largest file that a search reads.",
    ),
    setting(
        ZIP_MB,
        Kind::Megabytes,
        "50",
        Both,
        Sizes,
        Shown,
        "The largest zip of the tool zip, in MB. With Dropbox, also the largest zip of one folder that Dropbox gives for it.",
    ),
    setting(
        DROPBOX_API,
        Kind::Address,
        "https://api.dropboxapi.com",
        DropboxDoor,
        DropboxGroup,
        Masked,
        "The address of the Dropbox API. Change it only for a test.",
    ),
    setting(
        DROPBOX_CONTENT,
        Kind::Address,
        "https://content.dropboxapi.com",
        DropboxDoor,
        DropboxGroup,
        Masked,
        "The address of the Dropbox content API. Change it only for a test.",
    ),
    setting(
        DROPBOX_NOTIFY,
        Kind::Address,
        "https://notify.dropboxapi.com",
        DropboxDoor,
        DropboxGroup,
        Masked,
        "The address of the Dropbox long poll, which tells serve --http that a file changed. Change it only for a test.",
    ),
    setting(
        PUBLIC_URL,
        Kind::PublicAddress,
        "none, required by serve --http",
        Both,
        Server,
        Masked,
        "The public address of serve --http, with its secret path. The screen and config --check show its host and the length of the path, never the path.",
    ),
    setting(
        LOGINS,
        Kind::Path,
        "state/logins.json beside the program",
        Both,
        Server,
        Masked,
        "The logins of a door over a restart: hashes of its tokens, no raw token and no text of a note.",
    ),
    setting(
        LISTEN_ANYWHERE,
        Kind::YesNo,
        "no: only 127.0.0.1, [::1] and localhost",
        Both,
        Server,
        Shown,
        "yes: let serve --http listen on an address that others can reach, with no encryption.",
    ),
    setting(
        DEVICE_APP,
        Kind::Name,
        "none, required by serve --http --device",
        Both,
        Device,
        Shown,
        "The app of a device door, such as reader: small letters, digits and -. Each app gets its own door, in its own folder with its own .env. A token is for one app on one device.",
    ),
    setting(
        DEVICE_READ,
        Kind::Folders,
        "none",
        Both,
        Device,
        Shown,
        "Comma-separated folders that a device may read and list, with all they hold. Each from the root, with / at both ends, such as /books/. * stands for any part of one folder name: /books/*/ opens each folder in /books/, but no file directly in it, and a list of /books/ shows only its folders. Capitals count.",
    ),
    setting(
        DEVICE_PATCH,
        Kind::Files,
        "none",
        Both,
        Device,
        Shown,
        "Comma-separated files that a device may read and patch, never make. Each from the root, such as /notes/progress-*.md, where * stands for any part of one name. Capitals count.",
    ),
    setting(
        DEVICE_LIST,
        Kind::Folders,
        "none",
        Both,
        Device,
        Shown,
        "Comma-separated folders that a device may only list: the names, sizes, times and fingerprints of what they hold, never the text of a file. In the form of ORGTHREAD_DEVICE_READ, such as /lessons/. A read or a patch of a file in them is refused, also where ORGTHREAD_DEVICE_READ or ORGTHREAD_DEVICE_PATCH names it.",
    ),
    setting(
        DEVICE_CAPPED,
        Kind::Files,
        "every read",
        Both,
        Device,
        Shown,
        "Comma-separated files whose reads count for the read cap, in the form of ORGTHREAD_DEVICE_PATCH, such as /books/*/chapter-*.txt.",
    ),
    setting(
        DEVICE_CAP_HOUR,
        Kind::Count,
        "8",
        Both,
        Device,
        Shown,
        "The most capped reads of one device in 60 minutes. Above it the door refuses, logs capped and runs ORGTHREAD_DEVICE_NOTIFY.",
    ),
    setting(
        DEVICE_CAP_DAY,
        Kind::Count,
        "40",
        Both,
        Device,
        Shown,
        "The most capped reads of one device in 24 hours.",
    ),
    setting(
        DEVICE_DOWNLOAD,
        Kind::Folders,
        "none, so download is refused",
        Both,
        Device,
        Shown,
        "Comma-separated folders from which a device may download any file as exact bytes, at any depth, in the form of ORGTHREAD_DEVICE_READ, such as /notes/. A file in a .trash folder is refused. A download does not count for the read cap, but for ORGTHREAD_DEVICE_CAP_MB_DAY.",
    ),
    setting(
        DEVICE_UPLOAD,
        Kind::Folders,
        "none, so upload is refused",
        Both,
        Device,
        Shown,
        "Comma-separated folders to which a device may upload any file as exact bytes, at any depth, in the form of ORGTHREAD_DEVICE_READ. The device sends the fingerprint it last saw, or none for a new file, and a file that changed since is never replaced. A file that is not text also needs ORGTHREAD_BINARY_ALLOW.",
    ),
    setting(
        DEVICE_TRASH,
        Kind::Folders,
        "none, so trash is refused",
        Both,
        Device,
        Shown,
        "Comma-separated folders in which a device may move a file to the trash: into .trash/YYYY-MM-DD/ of the folder of the rule, with the rest of its path, never over a file. In the form of ORGTHREAD_DEVICE_READ.",
    ),
    setting(
        DEVICE_FILE_MB,
        Kind::Megabytes,
        "20",
        Both,
        Device,
        Shown,
        "The largest file of a device download or upload, in MB.",
    ),
    setting(
        DEVICE_CAP_MB_DAY,
        Kind::Megabytes,
        "200",
        Both,
        Device,
        Shown,
        "The most MB of downloads and uploads together of one device in 24 hours. Above it the door refuses, logs capped and runs ORGTHREAD_DEVICE_NOTIFY.",
    ),
    setting(
        DEVICE_NOTIFY,
        Kind::Path,
        "none: the log only",
        Both,
        Device,
        Masked,
        "A program that sends you a push, when a device reaches its read cap or its cap in MB, or pairs. It gets one line of text as its only argument: the device and what happened, never a path or a text of a file.",
    ),
    setting(
        DEVICES,
        Kind::Path,
        "state/devices.json beside the program",
        Both,
        Device,
        Masked,
        "The tokens and the pairing codes of a device door: hashes only, never a raw token.",
    ),
    setting(
        CATALOG_FOLDER,
        Kind::StoragePath,
        "none: no catalog and no vectors",
        Both,
        Meaning,
        Shown,
        "The folder that the catalog covers, from the root, such as /notes: one line of facts per .md and .org file. serve --http keeps it up to date as files change, and with ORGTHREAD_EMBED_URL also the vectors, and lists the tool catalog. Only paths open to this door get a line.",
    ),
    setting(
        CATALOG_FILE,
        Kind::StoragePath,
        "none: the catalog stays in ORGTHREAD_MEANING_DB",
        Both,
        Meaning,
        Shown,
        "The plain copy of the catalog, a JSON Lines file from the root, such as /notes/index/catalog.jsonl. It is written with the rules of write, after each change. Its folder must exist.",
    ),
    setting(
        CATALOG_SKIP,
        Kind::Paths,
        "none: only names that start with a dot, and files that are not .md or .org",
        Both,
        Meaning,
        Shown,
        "Comma-separated folders or files of ORGTHREAD_CATALOG_FOLDER, named from that folder, such as journal, that get no line and no vectors, and never leave this machine.",
    ),
    setting(
        CATALOG_SUMMARY,
        Kind::Text,
        "none: no summaries",
        Both,
        Meaning,
        Shown,
        "The end of the name of an index file, such as -index.md. A list line of such a file that links a file below it, such as - [[a]]: the summary, gives that file its summary.",
    ),
    setting(
        EMBED_URL,
        Kind::AddressOrOff,
        "none: search by meaning is off",
        Both,
        Meaning,
        Masked,
        "The address of an embedder that speaks the common form POST <address>/embeddings, such as https://api.mistral.ai/v1, or a local one. With none, no text leaves this machine for vectors, and serve --http does not list the tool meaning. The local door never lists it.",
    ),
    setting(
        EMBED_MODEL,
        Kind::Name,
        "mistral-embed",
        Both,
        Meaning,
        Shown,
        "The model of the embedder. After a change, a second set of vectors is built beside the first, and the first answers until the second is complete.",
    ),
    setting(
        MEANING_DB,
        Kind::Path,
        "state/meaning.sqlite beside the program",
        Both,
        Meaning,
        Masked,
        "The SQLite file of the catalog and the vectors, mode 600. Delete it, and serve --http builds it again from the files.",
    ),
    secret(
        DROPBOX_TOKEN,
        Kind::Text,
        DropboxDoor,
        Hidden,
        "A Dropbox token. With none, ORGTHREAD_DROPBOX_REFRESH, ORGTHREAD_DROPBOX_APP_KEY and ORGTHREAD_DROPBOX_APP_SECRET get a fresh one for each command.",
    ),
    secret(
        DROPBOX_REFRESH,
        Kind::Text,
        DropboxDoor,
        Hidden,
        "The refresh token of the Dropbox app.",
    ),
    secret(
        DROPBOX_APP_KEY,
        Kind::Text,
        DropboxDoor,
        Hidden,
        "The app key of the Dropbox app. With ORGTHREAD_DROPBOX_REFRESH and ORGTHREAD_DROPBOX_APP_SECRET, it gets a fresh token for each command.",
    ),
    secret(
        DROPBOX_APP_SECRET,
        Kind::Text,
        DropboxDoor,
        Hidden,
        "The app secret of the Dropbox app.",
    ),
    secret(
        EMBED_KEY,
        Kind::Text,
        Both,
        Hidden,
        "The key of the embedder of ORGTHREAD_EMBED_URL, sent only to it. A local embedder may need none.",
    ),
    secret(
        LOGIN_HASH,
        Kind::Hash,
        Both,
        Hidden,
        "The hash of the password of serve --http, from orgthread password-hash.",
    ),
];

/// The setting of this name, if the list has one.
pub fn find(name: &str) -> Option<&'static Setting> {
    ALL.iter().find(|s| s.name == name)
}

// The readers. Each one takes the value in effect from the environment, which
// the loader filled from `.env` at start. The `_from` forms take any lookup, so
// the tests can compare them with the old code without the real environment.

/// A lookup of one name: the value, or `None` when the name is not there.
pub type Get<'a> = &'a dyn Fn(&str) -> Option<OsString>;

fn env_get(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

/// The home folder of the user that runs the program, so that a path in
/// `config --check` and in the tool `config` can show it as `~`. The root
/// folder `/` alone masks nothing.
pub fn home_to_mask() -> Option<PathBuf> {
    home().ok().filter(|h| h.components().count() > 1)
}

/// The names that the loader took from `.env` at the start, with the values
/// that this process uses now. With `from_environment`, they are the values
/// in effect.
pub fn taken_from_file() -> Vec<(String, OsString)> {
    FROM_FILE
        .get()
        .into_iter()
        .flatten()
        .filter_map(|name| Some((name.clone(), std::env::var_os(name)?)))
        .collect()
}

/// The value as text, or `None` when it is not there or not UTF-8, as the old
/// `env::var(name).ok()`.
fn text_from(get: Get, name: &str) -> Option<String> {
    get(name).and_then(|v| v.into_string().ok())
}

fn dropbox_from(get: Get) -> bool {
    text_from(get, STORAGE).is_some_and(|v| v == "dropbox")
}

/// True when the door uses the Dropbox API, with `ORGTHREAD_STORAGE=dropbox`.
pub fn dropbox() -> bool {
    dropbox_from(&env_get)
}

fn path_from(get: Get, name: &str) -> Option<PathBuf> {
    get(name).map(PathBuf::from)
}

/// The value of a path setting, if set.
fn path(name: &str) -> Option<PathBuf> {
    path_from(&env_get, name)
}

/// The home folder, for the default root.
pub fn home() -> Result<PathBuf, String> {
    // HOME is not a setting of orgthread, but the default of one.
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())
}

/// The root of a local folder, before it is checked: the setting, else the
/// Dropbox folder in the home folder.
pub fn root() -> Result<PathBuf, String> {
    match path(ROOT) {
        Some(root) => Ok(root),
        None => Ok(home()?.join("Library/CloudStorage/Dropbox")),
    }
}

fn lock_dir_from(get: Get, folder: &Path) -> PathBuf {
    match get(LOCK_DIR) {
        Some(dir) => folder.join(dir),
        None => folder.join(".locks"),
    }
}

/// The folder of the locks. A path that does not start with `/` starts at the
/// folder of the program.
pub fn lock_dir(folder: &Path) -> PathBuf {
    lock_dir_from(&env_get, folder)
}

fn state_from(get: Get, name: &str, folder: &Path, default: &str) -> PathBuf {
    match path_from(get, name) {
        Some(path) => path,
        None => folder.join("state").join(default),
    }
}

/// The log file. A path that does not start with `/` starts at the folder the
/// command runs in, as before.
pub fn log(folder: &Path) -> PathBuf {
    state_from(&env_get, LOG, folder, "writes.log")
}

/// The notes of what each name read.
pub fn reads(folder: &Path) -> PathBuf {
    state_from(&env_get, READS, folder, "reads")
}

/// The copies of each version written, on a local folder.
pub fn versions(folder: &Path) -> PathBuf {
    state_from(&env_get, VERSIONS, folder, "versions")
}

/// The file of the logins, if the setting names one. With none, the caller
/// makes `state` beside the program and uses `logins.json` in it.
pub fn logins() -> Option<PathBuf> {
    path(LOGINS)
}

fn list_from(get: Get, name: &str) -> String {
    text_from(get, name).unwrap_or_default()
}

/// The text of a list setting, empty when it is not there.
fn list(name: &str) -> String {
    list_from(&env_get, name)
}

pub fn allow() -> String {
    list(ALLOW)
}

pub fn deny() -> String {
    list(DENY)
}

pub fn read_only() -> String {
    list(READ_ONLY)
}

pub fn binary_allow() -> String {
    list(BINARY_ALLOW)
}

pub fn delete_allow() -> String {
    list(DELETE_ALLOW)
}

pub fn move_allow() -> String {
    list(MOVE_ALLOW)
}

pub fn fixed_folders() -> String {
    list(FIXED_FOLDERS)
}

/// The default of a setting of MB, from the list.
fn default_mb(name: &str) -> u64 {
    find(name)
        .and_then(|s| s.default.parse().ok())
        .unwrap_or_default()
}

fn megabytes_from(get: Get, name: &str) -> Result<u64, String> {
    match text_from(get, name) {
        Some(value) if !value.trim().is_empty() => value
            .trim()
            .parse::<u64>()
            .ok()
            .and_then(|mb| mb.checked_mul(1_000_000))
            .ok_or_else(|| format!("{name} needs a whole number of MB, not {value}")),
        _ => Ok(default_mb(name) * 1_000_000),
    }
}

/// A limit in bytes, from a setting in MB. A MB here is 1,000,000 bytes.
pub fn megabytes(name: &str) -> Result<u64, String> {
    megabytes_from(&env_get, name)
}

/// The value of `ORGTHREAD_OWNER`, as it stands.
pub fn owner() -> Option<String> {
    text_from(&env_get, OWNER)
}

/// The name for the log: the owner on one line, trimmed, or `owner`.
pub fn name_of(owner: Option<&str>) -> Result<String, String> {
    let owner = owner.map(str::trim).filter(|o| !o.is_empty());
    let owner = owner.unwrap_or(default_of(OWNER));
    if owner.chars().any(char::is_control) {
        return Err(format!("{OWNER} must be a name on one line"));
    }
    Ok(owner.to_string())
}

fn default_of(name: &str) -> &'static str {
    find(name).map_or("", |s| s.default)
}

fn listen_anywhere_from(get: Get) -> bool {
    text_from(get, LISTEN_ANYWHERE).is_some_and(|v| v == "yes")
}

/// True when `serve --http` may listen on any address.
pub fn listen_anywhere() -> bool {
    listen_anywhere_from(&env_get)
}

/// The public address of `serve --http`, empty when it is not there.
pub fn public_url() -> String {
    list(PUBLIC_URL)
}

/// The hash of the password of `serve --http`, empty when it is not there.
pub fn login_hash() -> String {
    list(LOGIN_HASH)
}

/// The app of a device door, empty when it is not there.
pub fn device_app() -> String {
    list(DEVICE_APP).trim().to_string()
}

/// The folders a device may read and list, as a comma-separated list.
pub fn device_read() -> String {
    list(DEVICE_READ)
}

/// The files a device may read and patch, as a comma-separated list.
pub fn device_patch() -> String {
    list(DEVICE_PATCH)
}

/// The folders a device may only list, as a comma-separated list.
pub fn device_list() -> String {
    list(DEVICE_LIST)
}

/// The files whose reads count for the cap. `None` when not set or empty:
/// then every read counts.
pub fn device_capped() -> Option<String> {
    text_from(&env_get, DEVICE_CAPPED).filter(|v| !v.trim().is_empty())
}

fn count_from(get: Get, name: &str) -> Result<u64, String> {
    match text_from(get, name) {
        Some(value) if !value.trim().is_empty() => value
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| format!("{name} needs a whole number from 1, not {value}")),
        _ => Ok(default_of(name).parse().unwrap_or(1)),
    }
}

/// The most capped reads of one device in 60 minutes.
pub fn device_cap_hour() -> Result<u64, String> {
    count_from(&env_get, DEVICE_CAP_HOUR)
}

/// The most capped reads of one device in 24 hours.
pub fn device_cap_day() -> Result<u64, String> {
    count_from(&env_get, DEVICE_CAP_DAY)
}

/// The folders a device may download from, as a comma-separated list.
pub fn device_download() -> String {
    list(DEVICE_DOWNLOAD)
}

/// The folders a device may upload to, as a comma-separated list.
pub fn device_upload() -> String {
    list(DEVICE_UPLOAD)
}

/// The folders in which a device may move a file to the trash.
pub fn device_trash() -> String {
    list(DEVICE_TRASH)
}

/// The largest file of a device download or upload, in bytes.
pub fn device_file_limit() -> Result<u64, String> {
    megabytes(DEVICE_FILE_MB)
}

/// The most bytes of downloads and uploads of one device in 24 hours.
pub fn device_cap_bytes_day() -> Result<u64, String> {
    megabytes(DEVICE_CAP_MB_DAY)
}

/// The program that sends the owner a push, if set.
pub fn device_notify() -> Option<PathBuf> {
    path(DEVICE_NOTIFY).filter(|p| !p.as_os_str().is_empty())
}

/// The file of the tokens and codes of a device door, if the setting names
/// one. With none, the caller uses `state/devices.json` beside the program.
pub fn devices() -> Option<PathBuf> {
    path(DEVICES)
}

fn address_from(get: Get, name: &str) -> String {
    text_from(get, name).unwrap_or(default_of(name).to_string())
}

/// The address of the Dropbox API.
pub fn dropbox_api() -> String {
    address_from(&env_get, DROPBOX_API)
}

/// The address of the Dropbox content API.
pub fn dropbox_content() -> String {
    address_from(&env_get, DROPBOX_CONTENT)
}

/// The address of the Dropbox long poll.
pub fn dropbox_notify() -> String {
    address_from(&env_get, DROPBOX_NOTIFY)
}

/// A path from the root as the storage names it: no `/` at either end, and
/// empty for the root. `None` unless it starts with `/` and has no empty part,
/// no `.` and no `..`.
pub fn storage_path_from(text: &str) -> Option<String> {
    let inside = text.trim().strip_prefix('/')?.trim_end_matches('/');
    if inside.is_empty() {
        return Some(String::new());
    }
    let bad = inside
        .split('/')
        .any(|part| part.trim().is_empty() || part == "." || part == "..");
    (!bad).then(|| inside.to_string())
}

/// The value of a setting of one path from the root, if set and right.
fn storage_path(name: &str) -> Option<String> {
    text_from(&env_get, name)
        .filter(|v| !v.trim().is_empty())
        .and_then(|v| storage_path_from(&v))
}

/// The folder of the catalog, from the root and empty for the root itself, if set.
pub fn catalog_folder() -> Option<String> {
    storage_path(CATALOG_FOLDER)
}

/// The file of the plain copy of the catalog, from the root, if set.
pub fn catalog_file() -> Option<String> {
    storage_path(CATALOG_FILE).filter(|file| !file.is_empty())
}

/// The paths the catalog leaves out, as a comma-separated list.
pub fn catalog_skip() -> String {
    list(CATALOG_SKIP)
}

/// The end of the name of an index file, empty when not set.
pub fn catalog_summary() -> String {
    list(CATALOG_SUMMARY).trim().to_string()
}

/// The address of the embedder, if set. With none, search by meaning is off.
pub fn embed_url() -> Option<String> {
    text_from(&env_get, EMBED_URL)
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
}

/// The model of the embedder.
pub fn embed_model() -> String {
    let model = list(EMBED_MODEL).trim().to_string();
    if model.is_empty() {
        default_of(EMBED_MODEL).to_string()
    } else {
        model
    }
}

/// The key of the embedder, empty when not set.
pub fn embed_key() -> String {
    list(EMBED_KEY).trim().to_string()
}

/// The SQLite file of the catalog and the vectors, if the setting names one.
/// With none, the caller uses `state/meaning.sqlite` beside the program.
pub fn meaning_db() -> Option<PathBuf> {
    path(MEANING_DB)
}

fn dropbox_token_from(get: Get) -> Option<String> {
    text_from(get, DROPBOX_TOKEN).filter(|t| !t.is_empty())
}

/// The Dropbox token, when it is there and not empty.
pub fn dropbox_token() -> Option<String> {
    dropbox_token_from(&env_get)
}

/// The three values that get a fresh token, each empty when not there.
pub const REFRESH: [&str; 3] = [DROPBOX_REFRESH, DROPBOX_APP_KEY, DROPBOX_APP_SECRET];

pub fn dropbox_refresh() -> [String; 3] {
    REFRESH.map(list)
}

fn secret_values_from(get: Get) -> Vec<String> {
    ALL.iter()
        .filter(|s| s.secret)
        .filter_map(|s| text_from(get, s.name))
        .collect()
}

/// The values of the secrets that are there, to take out of a message. The
/// names come from the one list: every setting marked as a secret.
pub fn secret_values() -> Vec<String> {
    secret_values_from(&env_get)
}

// The check of each value.

/// `Ok` when `value` is right for `setting`, else the reason, which names the
/// setting. A secret, the hash and the public address never show their value,
/// and no setting that a chat sees masked or hidden does either.
pub fn check(setting: &Setting, value: &OsStr) -> Result<(), String> {
    let name = setting.name;
    // A path may hold any bytes, as before. Every other value is text.
    let text = match (setting.kind, value.to_str()) {
        (_, Some(text)) => text.to_string(),
        (Kind::Path, None) => value.to_string_lossy().into_owned(),
        (_, None) => return Err(format!("{name} is not valid UTF-8")),
    };
    if text.chars().any(char::is_control) {
        return Err(format!(
            "{name} must be on one line, with no tab and no control sign"
        ));
    }
    // Only a value that a chat may see in full goes into the reason.
    let open = !setting.secret && setting.chat == Chat::Shown;
    let shown = if open { text.as_str() } else { "" };
    let empty = text.trim().is_empty();
    let fits = match setting.kind {
        Kind::Path => !empty,
        Kind::Paths | Kind::Name | Kind::Text => true,
        Kind::Megabytes => megabytes_from(&|_: &str| Some(value.to_owned()), name).is_ok(),
        Kind::Storage => matches!(text.as_str(), "" | "dropbox" | "local"),
        Kind::YesNo => matches!(text.as_str(), "" | "yes" | "no"),
        Kind::PublicAddress => text.is_empty() || text.starts_with("https://"),
        Kind::Address => text.starts_with("https://") || text.starts_with("http://"),
        Kind::Hash => {
            text.is_empty() || (text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit()))
        }
        Kind::Deny => crate::write::check_deny(&text).is_ok(),
        Kind::Folders => crate::device::check_folders(&text).is_ok(),
        Kind::Files => crate::device::check_files(&text).is_ok(),
        Kind::Count => count_from(&|_: &str| Some(value.to_owned()), name).is_ok(),
        Kind::StoragePath => empty || storage_path_from(&text).is_some(),
        Kind::AddressOrOff => empty || text.starts_with("https://") || text.starts_with("http://"),
    };
    if fits {
        return Ok(());
    }
    Err(match setting.kind {
        Kind::Path => {
            format!("{name} needs a path, and it is empty. Remove the line for the default")
        }
        Kind::Megabytes if !open => format!("{name} needs a whole number of MB"),
        Kind::Megabytes => format!("{name} needs a whole number of MB, not {shown}"),
        Kind::Hash => format!("{name} needs the 64 signs that orgthread password-hash gives"),
        Kind::PublicAddress => format!("{name} needs an address that starts with https://"),
        Kind::Deny => match crate::write::check_deny(&text) {
            Err(why) => format!("{name}: {why}"),
            Ok(()) => format!("{name} needs {}", setting.kind.rule()),
        },
        Kind::Folders => match crate::device::check_folders(&text) {
            Err(why) => format!("{name}: {why}"),
            Ok(()) => format!("{name} needs {}", setting.kind.rule()),
        },
        Kind::Files => match crate::device::check_files(&text) {
            Err(why) => format!("{name}: {why}"),
            Ok(()) => format!("{name} needs {}", setting.kind.rule()),
        },
        Kind::Count if !open => format!("{name} needs a whole number from 1"),
        Kind::Count => format!("{name} needs a whole number from 1, not {shown}"),
        _ if empty => format!("{name} needs {}, and it is empty", setting.kind.rule()),
        _ if !open => format!("{name} needs {}", setting.kind.rule()),
        _ => format!("{name} needs {}, not {shown}", setting.kind.rule()),
    })
}

/// Each setting of this door whose value in effect is wrong, with the reason.
/// A setting of the other door has no effect here, so it stops nothing.
pub fn problems() -> Vec<String> {
    problems_from(&env_get, true)
}

/// Each setting of the other door whose value is wrong: a warning only.
pub fn warnings() -> Vec<String> {
    problems_from(&env_get, false)
}

/// The wrong values of the settings that this door reads, or with `used`
/// false, of those it does not read.
fn problems_from(get: Get, used: bool) -> Vec<String> {
    let dropbox = dropbox_from(get);
    ALL.iter()
        .filter(|s| s.doors.fits(dropbox) == used)
        .filter_map(|s| get(s.name).and_then(|value| check(s, &value).err()))
        .collect()
}

// The file `.env`.

/// The folder of this program, wherever it was started from.
pub fn program_folder() -> Result<PathBuf, String> {
    let program =
        std::env::current_exe().map_err(|e| format!("could not find this program: {e}"))?;
    fs::canonicalize(&program)
        .ok()
        .and_then(|real| real.parent().map(Path::to_path_buf))
        .ok_or_else(|| format!("could not find the folder of {}", program.display()))
}

/// The file `.env` beside the program.
pub fn env_file() -> Result<PathBuf, String> {
    Ok(program_folder()?.join(".env"))
}

/// The name and the value of a line of `.env`, when it names a setting. The
/// loader and the screen read a line the same way: the name is all before the
/// first `=`, after the spaces at the ends of the line are gone.
pub fn parse_line(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.trim().split_once('=')?;
    name.starts_with(PREFIX).then_some((name, value))
}

/// The names that the loader took from `.env`, so the screen can tell them
/// from the names that the environment holds.
static FROM_FILE: OnceLock<Vec<String>> = OnceLock::new();

/// True when the loader took this name from `.env`.
pub fn from_file(name: &str) -> bool {
    FROM_FILE
        .get()
        .is_some_and(|names| names.iter().any(|n| n == name))
}

/// Each `ORGTHREAD_` line of `file`, unless the environment holds that name
/// already. Any other name stays out. A missing file is fine.
///
/// Call it only as the first step of `main`, before any other thread exists.
pub fn load_file(file: &Path) -> io::Result<()> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut taken = Vec::new();
    for line in text.lines() {
        let Some((name, value)) = parse_line(line) else {
            continue;
        };
        if std::env::var_os(name).is_none() {
            // SAFETY: the first step of main, before any other thread exists.
            unsafe { std::env::set_var(name, value) };
            taken.push(name.to_string());
        }
    }
    let _ = FROM_FILE.set(taken);
    Ok(())
}

/// The names of the environment that the loader did not take from `.env`,
/// with their values: the settings that `.env` cannot change.
pub fn from_environment() -> Vec<(String, OsString)> {
    std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
        .filter(|(name, _)| name.starts_with(PREFIX) && !from_file(name))
        .collect()
}

// The help text and the docs, made from the list.

/// Breaks text at spaces to fit `width`. A longer word stays whole.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > width {
            rows.push(std::mem::take(&mut row));
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(word);
    }
    rows.push(row);
    rows
}

/// The part of `--help` on the settings.
pub fn help() -> String {
    const NAME: usize = 28;
    const WIDTH: usize = 80;
    let mut out = String::from(
        "Settings:
  Each setting comes from the environment, or from a file .env beside the
  program, with lines ORGTHREAD_NAME=value. The environment wins. A wrong value
  stops every command with code 2, and names the setting.

  orgthread config                               a screen to change .env, in a terminal
  orgthread config --check                       lists each setting and checks it, changes nothing
",
    );
    for group in Group::ALL {
        out.push_str(&format!("\n  {}:\n", group.title()));
        for s in ALL.iter().filter(|s| s.group == group) {
            let text = format!(
                "{} (default: {}; door: {})",
                s.help,
                s.default,
                s.doors.words()
            );
            let rows = wrap(&text, WIDTH - NAME);
            let head = format!("  {}", s.name);
            let mut rows = rows.into_iter();
            if head.chars().count() < NAME {
                let first = rows.next().unwrap_or_default();
                out.push_str(&format!("{head:<NAME$}{first}\n"));
            } else {
                out.push_str(&format!("{head}\n"));
            }
            for row in rows {
                out.push_str(&format!("{:NAME$}{row}\n", ""));
            }
        }
    }
    out
}

/// The text of `docs/settings.md`.
pub fn markdown() -> String {
    let mut out = String::from(
        "# Settings

This file is made from the list in `src/settings.rs`. A test fails when it is out of date. To make it again, run `UPDATE_SETTINGS_DOC=1 cargo test settings_doc`.

Each setting is a line `ORGTHREAD_<NAME>=<value>`. It comes from the environment, or from the file `.env` beside the program. A name that the environment holds wins over `.env`. Write a value with no quotes, as quotes count as part of it. A line that starts with `#` is a comment.

A wrong value stops every command with code 2, wrong use, and the message names the setting. For example, `ORGTHREAD_UPLOAD_MB=abc` gives `ORGTHREAD_UPLOAD_MB needs a whole number of MB, not abc`. Only `orgthread config`, `--help` and `--version` still run. A setting of the other door has no effect, so its wrong value stops nothing: `config --check` names it as a warning.

## Change the settings

`orgthread config` opens a screen in the terminal, with the settings in groups. It works only in a real terminal, as `orgthread watch` does. No command for a script and no MCP tool changes a setting, so no agent can widen its own limits through orgthread.

| Key | What it does |
|---|---|
| `j`, `k` or the arrows | Choose a setting |
| Enter | Change the value, in a popup. Enter keeps it, Esc goes back. An empty value is the default. For `ORGTHREAD_STORAGE` and `ORGTHREAD_LISTEN_ANYWHERE`, up and down choose |
| `d` | Back to the default: the line goes from `.env` |
| `s` | Save |
| `?` | Help |
| `q` | Quit. With a change not saved, it asks first |

- The screen shows the settings of the door that `ORGTHREAD_STORAGE` names, and those of both doors. With `local`, the Dropbox settings are hidden. With `dropbox`, the settings of the local folder are hidden. A change of `ORGTHREAD_STORAGE` changes the rows at once, before the save. There is no key to show all: switch `ORGTHREAD_STORAGE` to see the other door.
- A hidden setting that is set stays in `.env`, untouched. One line at the bottom counts them, for example `2 Dropbox settings are set but not used with local`.
- Every change happens in a popup over the list, with an orange border: the name, the help line, the value now and the default, the field, and the keys. A wrong value keeps the popup open and says why.
- A secret shows only as `secret: set` or `secret: not set`. Enter replaces it. The typing shows nothing, not even its length. The old value is never shown, never logged and never listed.
- `ORGTHREAD_PUBLIC_URL` shows its host and the length of its secret path, never the path, for example `https://notes.example.com/<secret path: 40 signs>`. The path guards the door, on the remote door and on a device door alike. Enter starts with an empty field, the typing shows the same mask, and an empty Enter keeps the address. `.env` keeps the full address.
- A setting that the environment holds shows as `from the environment`, with the value in effect, and cannot be changed on the screen.
- A line that names no setting of the list, such as a typo `ORGTHREAD_OWNR`, shows at the bottom as `not used`. Such lines and the comments stay in place.
- `s` checks every value first: a wrong one saves nothing. If `.env` changed on the disk since the screen read it, it saves nothing either. Then it keeps the old file as `.env.before-config-<date>-<time>`, writes the new `.env` in one step, a temporary file and then a rename, and sets its rights to 600, so only the owner can read it. A new setting goes at the end. The log gets one line `configured` per changed setting, by `<owner> (config)`, with the name only, never the value.
- The screen shows the restart command, and does not run it. On a server: `systemctl --user restart orgthread.service`. On a Mac, each command reads `.env` again, and the local MCP server of the desktop app needs a restart of the app.
- The way back is the copy `.env.before-config-<date>-<time>`, by hand. The copies stay until you remove them.

`orgthread config --check` lists the settings of this door in the order of the screen, with the value and where it comes from. It adds the line on hidden settings that are set, and a warning for each wrong one. It changes nothing and works without a terminal. It ends with code 2 when a value of this door is wrong, else 0.

## What a chat sees

The MCP tool `config` gives a chat the same text as `config --check`, on the local door and on the remote door. Each setting has a chat view mark in the list below, and `config --check` follows it too:

- `shown`: the value shows as it is.
- `masked`: the value shows without its private parts. A path shows the home folder as `~`, for example `~/notes`. An address never shows a user, a password, a query or the part after `#`, for example `https://<user and password>@embed.example.com/v1?<query>`. `ORGTHREAD_PUBLIC_URL` also hides its path, for example `https://notes.example.com/<secret path: 40 signs>`. A wrong value never repeats the value: the message names the setting and the rule.
- `hidden`: only `secret: set` or `secret: not set` shows. Every secret is hidden.

The head line shows the path of `.env` with the home folder as `~` too. The tool shows the values that the door uses now. When `.env` differs from them, one line names those settings, for example `Differs from .env: ORGTHREAD_DENY. Restart the door to use the file.`

## The list

The list holds all settings, of both doors. The doors: `local folder` is the door on a Mac, which reads a folder on the disk. `Dropbox` is the door on a server, with `ORGTHREAD_STORAGE=dropbox`. `both` is both.
",
    );
    for group in Group::ALL {
        out.push_str(&format!(
            "\n### {}\n\n| Setting | What it does | A right value | Default | Doors | Chat view |\n|---|---|---|---|---|---|\n",
            group.title()
        ));
        for s in ALL.iter().filter(|s| s.group == group) {
            out.push_str(&format!(
                "| `{}` | {} | {} | {} | {} | {} |\n",
                s.name,
                s.help.replace('|', "\\|"),
                s.kind.rule(),
                s.default,
                s.doors.words(),
                s.chat.word()
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A lookup over a fixed map, in place of the environment.
    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |name: &str| map.get(name).cloned()
    }

    #[test]
    fn the_list_has_each_setting_once_with_a_prefix_and_a_help_line() {
        assert_eq!(ALL.len(), 51);
        for (i, s) in ALL.iter().enumerate() {
            assert!(s.name.starts_with(PREFIX), "{}", s.name);
            assert!(!s.help.is_empty() && !s.default.is_empty(), "{}", s.name);
            assert!(
                ALL[i + 1..].iter().all(|o| o.name != s.name),
                "{} twice",
                s.name
            );
        }
        // The screen shows the groups in their order, each setting once.
        let mut groups: Vec<Group> = ALL.iter().map(|s| s.group).collect();
        groups.dedup();
        assert_eq!(groups, Group::ALL.to_vec());
    }

    #[test]
    fn six_settings_are_secrets_and_all_sit_in_the_group_secrets() {
        let secrets: Vec<&str> = ALL.iter().filter(|s| s.secret).map(|s| s.name).collect();
        assert_eq!(
            secrets,
            [
                DROPBOX_TOKEN,
                DROPBOX_REFRESH,
                DROPBOX_APP_KEY,
                DROPBOX_APP_SECRET,
                EMBED_KEY,
                LOGIN_HASH
            ]
        );
        for s in &ALL {
            assert_eq!(s.secret, s.group == Group::Secrets, "{}", s.name);
        }
        // The app key is a secret of the Dropbox door: hidden with local.
        let key = find(DROPBOX_APP_KEY).unwrap();
        assert!(key.secret && key.doors == Doors::Dropbox);
        // Its wrong value never shows.
        let reason = check(key, OsStr::new("invented\tkey")).unwrap_err();
        assert!(!reason.contains("invented"), "{reason}");
    }

    #[test]
    fn each_setting_names_how_a_chat_sees_it() {
        // The full list, so that any change of a mark shows in the review.
        let marks: Vec<(&str, &str)> = ALL.iter().map(|s| (s.name, s.chat.word())).collect();
        assert_eq!(
            marks,
            [
                (OWNER, "shown"),
                (STORAGE, "shown"),
                (ROOT, "masked"),
                (LOCK_DIR, "masked"),
                (LOG, "masked"),
                (READS, "masked"),
                (VERSIONS, "masked"),
                (ALLOW, "shown"),
                (DENY, "shown"),
                (READ_ONLY, "shown"),
                (BINARY_ALLOW, "shown"),
                (DELETE_ALLOW, "shown"),
                (MOVE_ALLOW, "shown"),
                (FIXED_FOLDERS, "shown"),
                (DOWNLOAD_MB, "shown"),
                (UPLOAD_MB, "shown"),
                (SEARCH_MB, "shown"),
                (ZIP_MB, "shown"),
                (DROPBOX_API, "masked"),
                (DROPBOX_CONTENT, "masked"),
                (DROPBOX_NOTIFY, "masked"),
                (PUBLIC_URL, "masked"),
                (LOGINS, "masked"),
                (LISTEN_ANYWHERE, "shown"),
                (DEVICE_APP, "shown"),
                (DEVICE_READ, "shown"),
                (DEVICE_PATCH, "shown"),
                (DEVICE_LIST, "shown"),
                (DEVICE_CAPPED, "shown"),
                (DEVICE_CAP_HOUR, "shown"),
                (DEVICE_CAP_DAY, "shown"),
                (DEVICE_DOWNLOAD, "shown"),
                (DEVICE_UPLOAD, "shown"),
                (DEVICE_TRASH, "shown"),
                (DEVICE_FILE_MB, "shown"),
                (DEVICE_CAP_MB_DAY, "shown"),
                (DEVICE_NOTIFY, "masked"),
                (DEVICES, "masked"),
                (CATALOG_FOLDER, "shown"),
                (CATALOG_FILE, "shown"),
                (CATALOG_SKIP, "shown"),
                (CATALOG_SUMMARY, "shown"),
                (EMBED_URL, "masked"),
                (EMBED_MODEL, "shown"),
                (MEANING_DB, "masked"),
                (DROPBOX_TOKEN, "hidden"),
                (DROPBOX_REFRESH, "hidden"),
                (DROPBOX_APP_KEY, "hidden"),
                (DROPBOX_APP_SECRET, "hidden"),
                (EMBED_KEY, "hidden"),
                (LOGIN_HASH, "hidden"),
            ]
        );
        for s in &ALL {
            // A secret is always hidden, and only a secret is.
            assert_eq!(s.secret, s.chat == Chat::Hidden, "{}", s.name);
            // Every path on the disk and every address is masked, so the home
            // folder and the user part of an address never show.
            let private = matches!(
                s.kind,
                Kind::Path | Kind::Address | Kind::AddressOrOff | Kind::PublicAddress
            );
            assert_eq!(private, s.chat == Chat::Masked, "{}", s.name);
        }
    }

    #[test]
    fn a_wrong_value_of_a_masked_setting_never_shows_the_value() {
        for (name, value) in [
            (EMBED_URL, "ftp://ana:pw@embed.example.com/v1?key=k1"),
            (DROPBOX_API, "api.example.com/?key=k2"),
            (PUBLIC_URL, "http://ana:pw@notes.example.com/secret"),
        ] {
            let reason = check(find(name).unwrap(), OsStr::new(value)).unwrap_err();
            assert!(reason.starts_with(name), "{reason}");
            for part in ["ana", "pw", "key", "k1", "k2", "secret", "example"] {
                assert!(!reason.contains(part), "{name}: {reason}");
            }
        }
        // A setting that a chat sees in full still says what was wrong.
        let reason = check(find(UPLOAD_MB).unwrap(), OsStr::new("abc")).unwrap_err();
        assert!(reason.ends_with("not abc"), "{reason}");
    }

    #[test]
    fn the_secret_values_come_from_the_one_list() {
        let pairs: Vec<(&str, String)> = ALL
            .iter()
            .map(|s| (s.name, format!("value-of-{}", s.name)))
            .collect();
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let found = secret_values_from(&lookup(&pairs));
        let want: Vec<String> = [
            DROPBOX_TOKEN,
            DROPBOX_REFRESH,
            DROPBOX_APP_KEY,
            DROPBOX_APP_SECRET,
            EMBED_KEY,
            LOGIN_HASH,
        ]
        .iter()
        .map(|n| format!("value-of-{n}"))
        .collect();
        assert_eq!(found, want);
    }

    #[test]
    fn the_owner_and_the_storage_come_first_in_the_group_basics() {
        assert_eq!(Group::ALL[0], Group::Basics);
        assert_eq!((ALL[0].name, ALL[1].name), (OWNER, STORAGE));
        assert!(ALL[..2].iter().all(|s| s.group == Group::Basics));
        assert!(ALL[2..].iter().all(|s| s.group != Group::Basics));
    }

    #[test]
    fn the_doors_of_each_setting_are_as_in_the_spec() {
        let local: Vec<&str> = ALL
            .iter()
            .filter(|s| s.doors == Doors::Local)
            .map(|s| s.name)
            .collect();
        assert_eq!(local, [ROOT, VERSIONS]);
        let dropbox = ALL.iter().filter(|s| s.doors == Doors::Dropbox).count();
        assert_eq!(dropbox, 7);
        for s in &ALL {
            assert_eq!(s.doors.fits(false), s.doors != Doors::Dropbox, "{}", s.name);
            assert_eq!(s.doors.fits(true), s.doors != Doors::Local, "{}", s.name);
        }
    }

    #[test]
    fn search_by_meaning_is_off_until_its_address_is_set() {
        let empty = lookup(&[]);
        assert!(problems_from(&empty, true).is_empty());
        for name in [EMBED_URL, CATALOG_FOLDER, CATALOG_FILE] {
            assert_eq!(find(name).unwrap().default.split(':').next(), Some("none"));
        }
        let url = find(EMBED_URL).unwrap();
        for right in [
            "",
            "https://api.example.com/v1",
            "http://127.0.0.1:11434/v1",
        ] {
            assert_eq!(check(url, OsStr::new(right)), Ok(()), "{right}");
        }
        assert!(check(url, OsStr::new("api.example.com")).is_err());
        let folder = find(CATALOG_FOLDER).unwrap();
        for right in ["", "/", "/notes", "/notes/"] {
            assert_eq!(check(folder, OsStr::new(right)), Ok(()), "{right}");
        }
        for wrong in ["notes", "/notes/../x", "/a//b"] {
            assert!(check(folder, OsStr::new(wrong)).is_err(), "{wrong}");
        }
        assert_eq!(
            storage_path_from("/notes/index/"),
            Some("notes/index".into())
        );
        assert_eq!(storage_path_from("/"), Some(String::new()));
        assert_eq!(storage_path_from("notes"), None);
        // The key is a secret: its wrong value never shows.
        let key = find(EMBED_KEY).unwrap();
        let reason = check(key, OsStr::new("invented\tkey")).unwrap_err();
        assert!(!reason.contains("invented"), "{reason}");
    }

    #[test]
    fn a_wrong_value_of_the_other_door_stops_nothing_and_is_a_warning() {
        let local = lookup(&[(DROPBOX_API, "ftp://invented"), (UPLOAD_MB, "abc")]);
        let problems = problems_from(&local, true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(UPLOAD_MB), "{problems:?}");
        let warnings = problems_from(&local, false);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with(DROPBOX_API), "{warnings:?}");
        // With dropbox, the same value stops, and a wrong root does not.
        let dropbox = lookup(&[(STORAGE, "dropbox"), (DROPBOX_API, "ftp://x"), (ROOT, "")]);
        let problems = problems_from(&dropbox, true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with(DROPBOX_API), "{problems:?}");
        assert!(problems_from(&dropbox, false)[0].starts_with(ROOT));
    }

    #[test]
    fn storage_and_listen_anywhere_offer_their_choices() {
        assert_eq!(Kind::Storage.choices(), ["local", "dropbox"]);
        assert_eq!(Kind::YesNo.choices(), ["yes", "no"]);
        for s in &ALL {
            for choice in s.kind.choices() {
                assert_eq!(check(s, OsStr::new(choice)), Ok(()), "{}", s.name);
            }
        }
        let with_choices: Vec<&str> = ALL
            .iter()
            .filter(|s| !s.kind.choices().is_empty())
            .map(|s| s.name)
            .collect();
        assert_eq!(with_choices, [STORAGE, LISTEN_ANYWHERE]);
    }

    #[test]
    fn only_this_file_reads_the_environment() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if name == "settings.rs" || path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            // The tests may use invented names, such as a typo.
            let text = text.split("#[cfg(test)]").next().unwrap_or_default();
            for read in ["env::var(", "env::var_os(", "env::vars(", "env::vars_os("] {
                assert!(!text.contains(read), "{name} has {read}");
            }
            // Each name in the code is in the list, apart from the build value
            // ORGTHREAD_COMMIT and the names of the tests of the live Dropbox.
            for (at, _) in text.match_indices(PREFIX) {
                let word: String = text[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                    .collect();
                if word == PREFIX || word == "ORGTHREAD_COMMIT" || word == "ORGTHREAD_NAME" {
                    continue;
                }
                assert!(find(&word).is_some(), "{name}: {word} is not in the list");
            }
        }
    }

    // The old code of 0.2.21, each reader as it was, with `std::env::var` and
    // `var_os` turned into the lookup `get`. Each test compares the new reader
    // with it, value by value: so each door reads each setting as before.

    mod before {
        use super::*;

        pub fn storage(get: Get) -> bool {
            text_from(get, "ORGTHREAD_STORAGE").is_some_and(|v| v == "dropbox")
        }
        pub fn lock_dir(get: Get, folder: &Path) -> PathBuf {
            match get("ORGTHREAD_LOCK_DIR") {
                Some(dir) => folder.join(dir),
                None => folder.join(".locks"),
            }
        }
        pub fn state(get: Get, name: &str, folder: &Path, default: &str) -> PathBuf {
            let state = folder.join("state");
            match get(name) {
                Some(path) => PathBuf::from(path),
                None => state.join(default),
            }
        }
        pub fn var(get: Get, name: &str) -> String {
            text_from(get, name).unwrap_or_default()
        }
        pub fn limit(get: Get, name: &str, default_mb: u64) -> Result<u64, String> {
            match text_from(get, name) {
                Some(value) if !value.trim().is_empty() => value
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .and_then(|mb| mb.checked_mul(1_000_000))
                    .ok_or_else(|| format!("{name} needs a whole number of MB, not {value}")),
                _ => Ok(default_mb * 1_000_000),
            }
        }
        pub fn who_of(owner: Option<&str>) -> Result<String, String> {
            let owner = owner.map(str::trim).filter(|o| !o.is_empty());
            let owner = owner.unwrap_or("owner");
            if owner.chars().any(char::is_control) {
                return Err("ORGTHREAD_OWNER must be a name on one line".to_string());
            }
            Ok(format!("{owner} (watch)"))
        }
        pub fn listen(get: Get) -> bool {
            text_from(get, "ORGTHREAD_LISTEN_ANYWHERE").is_some_and(|v| v == "yes")
        }
        pub fn url(get: Get, name: &str, default: &str) -> String {
            text_from(get, name).unwrap_or(default.to_string())
        }
        pub fn token(get: Get) -> Option<String> {
            text_from(get, "ORGTHREAD_DROPBOX_TOKEN").filter(|t| !t.is_empty())
        }
        pub fn secrets(get: Get) -> Vec<String> {
            [
                "ORGTHREAD_DROPBOX_TOKEN",
                "ORGTHREAD_DROPBOX_REFRESH",
                "ORGTHREAD_DROPBOX_APP_KEY",
                "ORGTHREAD_DROPBOX_APP_SECRET",
            ]
            .into_iter()
            .filter_map(|name| text_from(get, name))
            .collect()
        }
    }

    /// The values each setting is tried with: not there, empty, spaces, a
    /// usual value, and odd ones.
    const VALUES: [Option<&str>; 9] = [
        None,
        Some(""),
        Some("  "),
        Some("dropbox"),
        Some("yes"),
        Some("20"),
        Some(" 7 "),
        Some("notes/drafts,private"),
        Some("/srv/an/invented/path"),
    ];

    fn with(name: &str, value: Option<&str>) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(&str, &str)> = value.map(|v| (name, v)).into_iter().collect();
        lookup(&pairs)
    }

    #[test]
    fn storage_reads_as_before() {
        for value in VALUES.into_iter().chain([Some("Dropbox"), Some("local")]) {
            let get = with(STORAGE, value);
            assert_eq!(dropbox_from(&get), before::storage(&get), "{value:?}");
        }
    }

    #[test]
    fn the_folders_of_the_program_read_as_before() {
        let folder = Path::new("/invented/program");
        for value in VALUES {
            let get = with(LOCK_DIR, value);
            assert_eq!(
                lock_dir_from(&get, folder),
                before::lock_dir(&get, folder),
                "{value:?}"
            );
            for (name, default) in [
                (LOG, "writes.log"),
                (READS, "reads"),
                (VERSIONS, "versions"),
            ] {
                let get = with(name, value);
                assert_eq!(
                    state_from(&get, name, folder, default),
                    before::state(&get, name, folder, default),
                    "{name} {value:?}"
                );
            }
            let get = with(ROOT, value);
            assert_eq!(path_from(&get, ROOT), get(ROOT).map(PathBuf::from));
            let get = with(LOGINS, value);
            assert_eq!(path_from(&get, LOGINS), get(LOGINS).map(PathBuf::from));
        }
    }

    #[test]
    fn the_limits_read_as_before() {
        let lists = [
            ALLOW,
            DENY,
            READ_ONLY,
            BINARY_ALLOW,
            DELETE_ALLOW,
            MOVE_ALLOW,
            FIXED_FOLDERS,
            PUBLIC_URL,
            LOGIN_HASH,
        ];
        for name in lists {
            for value in VALUES {
                let get = with(name, value);
                assert_eq!(
                    list_from(&get, name),
                    before::var(&get, name),
                    "{name} {value:?}"
                );
            }
        }
    }

    #[test]
    fn the_sizes_read_as_before() {
        for (name, default) in [
            (DOWNLOAD_MB, 250),
            (UPLOAD_MB, 20),
            (SEARCH_MB, 25),
            (ZIP_MB, 50),
        ] {
            let odd = [Some("abc"), Some("-1"), Some("1.5"), Some("99999999999999")];
            for value in VALUES.into_iter().chain(odd) {
                let get = with(name, value);
                assert_eq!(
                    megabytes_from(&get, name),
                    before::limit(&get, name, default),
                    "{name} {value:?}"
                );
            }
        }
    }

    #[test]
    fn the_owner_reads_as_before() {
        for value in VALUES.into_iter().chain([Some("Ana"), Some(" Ana\n")]) {
            let new = name_of(value).map(|n| format!("{n} (watch)"));
            assert_eq!(new, before::who_of(value), "{value:?}");
        }
    }

    #[test]
    fn the_server_and_dropbox_settings_read_as_before() {
        for value in VALUES.into_iter().chain([Some("no"), Some("YES")]) {
            let get = with(LISTEN_ANYWHERE, value);
            assert_eq!(listen_anywhere_from(&get), before::listen(&get));
            for (name, default) in [
                (DROPBOX_API, "https://api.dropboxapi.com"),
                (DROPBOX_CONTENT, "https://content.dropboxapi.com"),
            ] {
                let get = with(name, value);
                assert_eq!(
                    address_from(&get, name),
                    before::url(&get, name, default),
                    "{name} {value:?}"
                );
            }
            let get = with(DROPBOX_TOKEN, value);
            assert_eq!(dropbox_token_from(&get), before::token(&get));
            for name in REFRESH {
                let get = with(name, value);
                assert_eq!(list_from(&get, name), before::var(&get, name));
                assert_eq!(secret_values_from(&get), before::secrets(&get));
            }
        }
    }

    #[test]
    fn a_value_that_is_not_utf8_reads_as_before() {
        use std::os::unix::ffi::OsStrExt;
        let odd = OsStr::from_bytes(b"a\xffb").to_owned();
        for s in &ALL {
            let value = odd.clone();
            let name = s.name;
            let get = move |n: &str| (n == name).then(|| value.clone());
            assert_eq!(list_from(&get, name), before::var(&get, name));
        }
        let get = |_: &str| Some(odd.clone());
        assert_eq!(dropbox_from(&get), before::storage(&get));
        assert_eq!(
            megabytes_from(&get, UPLOAD_MB),
            before::limit(&get, UPLOAD_MB, 20)
        );
        assert_eq!(
            state_from(&get, LOG, Path::new("/p"), "writes.log"),
            before::state(&get, LOG, Path::new("/p"), "writes.log")
        );
    }

    #[test]
    fn the_defaults_of_the_sizes_come_from_the_list() {
        let none = |_: &str| None;
        assert_eq!(megabytes_from(&none, DOWNLOAD_MB), Ok(250_000_000));
        assert_eq!(megabytes_from(&none, UPLOAD_MB), Ok(20_000_000));
        assert_eq!(megabytes_from(&none, SEARCH_MB), Ok(25_000_000));
        assert_eq!(megabytes_from(&none, ZIP_MB), Ok(50_000_000));
    }

    fn checked(name: &str, value: &str) -> Result<(), String> {
        check(find(name).unwrap(), OsStr::new(value))
    }

    #[test]
    fn a_right_value_passes_the_check() {
        let right = [
            (ROOT, "/Users/you/notes"),
            (LOCK_DIR, ".locks"),
            (UPLOAD_MB, "20"),
            (UPLOAD_MB, ""),
            (UPLOAD_MB, " 7 "),
            (OWNER, "Ana"),
            (OWNER, ""),
            (ALLOW, "notes/drafts, private"),
            (DENY, "/notes/private"),
            (DENY, "notes//x, /, ./y"),
            (DENY, "/notes/private,!/notes/private/shared,/notes//old"),
            (DENY, "/notes/private,!/notes/private/shared"),
            (DENY, "!/notes/private/shared, /notes/private"),
            (
                DENY,
                "/notes/private,!/notes/private/shared,/notes/private/shared/secret",
            ),
            (STORAGE, "dropbox"),
            (STORAGE, "local"),
            (STORAGE, ""),
            (LISTEN_ANYWHERE, "yes"),
            (LISTEN_ANYWHERE, "no"),
            (
                PUBLIC_URL,
                "https://notes.example.com/a-long-invented-secret",
            ),
            (PUBLIC_URL, ""),
            (DROPBOX_API, "http://127.0.0.1:9"),
            (LOGIN_HASH, &"a1".repeat(32)),
            (LOGIN_HASH, ""),
            (DROPBOX_TOKEN, "an-invented-token"),
        ];
        for (name, value) in right {
            assert_eq!(checked(name, value), Ok(()), "{name}={value}");
        }
    }

    #[test]
    fn a_wrong_value_fails_the_check_and_names_the_setting() {
        let wrong = [
            (
                UPLOAD_MB,
                "abc",
                "ORGTHREAD_UPLOAD_MB needs a whole number of MB, not abc",
            ),
            (
                SEARCH_MB,
                "-1",
                "ORGTHREAD_SEARCH_MB needs a whole number of MB, not -1",
            ),
            (ROOT, "", "ORGTHREAD_ROOT needs a path, and it is empty"),
            (
                STORAGE,
                "Dropbox",
                "ORGTHREAD_STORAGE needs dropbox or local, not Dropbox",
            ),
            (
                LISTEN_ANYWHERE,
                "true",
                "ORGTHREAD_LISTEN_ANYWHERE needs yes or no, not true",
            ),
            (
                PUBLIC_URL,
                "http://example.com",
                "ORGTHREAD_PUBLIC_URL needs an address",
            ),
            (DROPBOX_API, "", "ORGTHREAD_DROPBOX_API needs an address"),
            (
                LOGIN_HASH,
                "short",
                "ORGTHREAD_LOGIN_HASH needs the 64 signs",
            ),
            (OWNER, "Ana\tB", "ORGTHREAD_OWNER must be on one line"),
            (DENY, "a\nb", "ORGTHREAD_DENY must be on one line"),
            (DENY, "/notes,!", "ORGTHREAD_DENY: ! opens no path"),
            (DENY, "/notes,!/", "ORGTHREAD_DENY: !/ opens no path"),
            (
                DENY,
                "/notes,!/notes//a",
                "ORGTHREAD_DENY: !/notes//a holds an empty part, . or ..",
            ),
            (
                DENY,
                "/notes,!/notes/../a",
                "ORGTHREAD_DENY: !/notes/../a holds an empty part, . or ..",
            ),
            (
                DENY,
                "/notes,!/notes/./a",
                "ORGTHREAD_DENY: !/notes/./a holds an empty part, . or ..",
            ),
            (
                DENY,
                "/notes/private,!/Notes/Private",
                "ORGTHREAD_DENY: !/Notes/Private opens the same path that /notes/private closes",
            ),
            (
                DENY,
                "/notes/private,!/tasks/shared",
                "ORGTHREAD_DENY: !/tasks/shared lies inside no closing rule",
            ),
            (
                DENY,
                "!/notes/private/shared",
                "ORGTHREAD_DENY: !/notes/private/shared lies inside no closing rule",
            ),
            (
                DENY,
                "/notes/private,!/notes/private/shared,/notes/private/shared//secret",
                "ORGTHREAD_DENY: /notes/private/shared//secret lies inside the opening rule !/notes/private/shared, and it holds an empty part",
            ),
        ];
        for (name, value, start) in wrong {
            let reason = checked(name, value).unwrap_err();
            assert!(reason.starts_with(start), "{name}={value}: {reason}");
        }
    }

    #[test]
    fn a_wrong_secret_never_shows_its_value() {
        let reason = checked(LOGIN_HASH, "invented-secret-hash").unwrap_err();
        assert!(!reason.contains("invented"), "{reason}");
        let reason = checked(DROPBOX_TOKEN, "invented\nsecret").unwrap_err();
        assert!(!reason.contains("invented"), "{reason}");
        let reason = checked(PUBLIC_URL, "http://example.com/invented-path").unwrap_err();
        assert!(!reason.contains("invented"), "{reason}");
    }

    #[test]
    fn the_problems_are_the_wrong_values_in_effect() {
        let get = lookup(&[(UPLOAD_MB, "abc"), (OWNER, "Ana"), ("ORGTHREAD_OWNR", "x")]);
        assert_eq!(
            problems_from(&get, true),
            ["ORGTHREAD_UPLOAD_MB needs a whole number of MB, not abc"]
        );
        assert!(problems_from(&|_| None, true).is_empty());
    }

    #[test]
    fn a_line_of_env_reads_as_the_loader_reads_it() {
        assert_eq!(
            parse_line("ORGTHREAD_OWNER=Ana"),
            Some(("ORGTHREAD_OWNER", "Ana"))
        );
        assert_eq!(
            parse_line("  ORGTHREAD_OWNER=Ana  "),
            Some(("ORGTHREAD_OWNER", "Ana"))
        );
        assert_eq!(parse_line("ORGTHREAD_A=b=c"), Some(("ORGTHREAD_A", "b=c")));
        assert_eq!(parse_line("ORGTHREAD_A="), Some(("ORGTHREAD_A", "")));
        assert_eq!(parse_line("# ORGTHREAD_OWNER=Ana"), None);
        assert_eq!(parse_line("export ORGTHREAD_OWNER=Ana"), None);
        assert_eq!(parse_line("PATH=/bin"), None);
        assert_eq!(parse_line("ORGTHREAD_OWNER"), None);
    }

    #[test]
    fn the_help_names_every_setting_with_its_help_and_default() {
        let help = help();
        let flat = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for s in &ALL {
            assert!(help.contains(&format!("  {}", s.name)), "{}", s.name);
            let default = format!("(default: {}; door: {})", s.default, s.doors.words());
            assert!(flat.contains(&default), "{}", s.name);
        }
        for line in help.lines() {
            assert!(line.chars().count() <= 100, "{line}");
        }
        assert!(help.contains("orgthread config --check"));
        // All 27, in the order of the list, each with its door.
        let mut at = 0;
        for s in &ALL {
            let found = help[at..].find(&format!("  {}", s.name));
            at += found.unwrap_or_else(|| panic!("{} is out of order", s.name));
            let door = format!("door: {})", s.doors.words());
            let flat_from: String = help[at..].split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(flat_from.contains(&door), "{}", s.name);
        }
        assert!(help.find("Basics:") < help.find("Folders and logs:"));
    }

    /// docs/settings.md is made from the list. To make it again:
    /// `UPDATE_SETTINGS_DOC=1 cargo test settings_doc`.
    #[test]
    fn settings_doc_is_up_to_date() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/settings.md");
        let made = markdown();
        if std::env::var_os("UPDATE_SETTINGS_DOC").is_some() {
            fs::write(&file, &made).unwrap();
        }
        let found = fs::read_to_string(&file).unwrap_or_default();
        assert!(
            found == made,
            "docs/settings.md is out of date: run UPDATE_SETTINGS_DOC=1 cargo test settings_doc"
        );
        for s in &ALL {
            assert!(made.contains(&format!("`{}`", s.name)), "{}", s.name);
        }
    }
}
