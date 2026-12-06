//! orgthread: one command that writes a plain text file the same way every time.

/// The version of this build and the commit it came from, with `+` after the
/// commit if the code had changes not yet committed.
pub const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("ORGTHREAD_COMMIT"),
    ")"
);

pub mod catalog;
pub mod config;
pub mod copy;
pub mod delete;
pub mod device;
pub mod device_door;
pub mod door_log;
pub mod dropbox;
pub mod embed;
pub mod envfile;
pub mod fingerprint;
pub mod folder_zip;
pub mod history;
pub mod list;
pub mod live;
pub mod log;
pub mod login;
pub mod meaning;
pub mod mv;
pub mod patch;
pub mod pieces;
pub mod reads;
pub mod refresh;
pub mod revert;
pub mod screen;
pub mod search;
pub mod serve;
pub mod settings;
pub mod shelf;
pub mod stop;
pub mod storage;
pub mod store;
pub mod transfer;
pub mod versions;
pub mod watch;
pub mod write;
