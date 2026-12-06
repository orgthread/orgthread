# Settings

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

### Basics

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_OWNER` | Your name, for the log lines of a revert in watch and of a change in config: <name> (watch), <name> (config). | a name on one line | owner | both | shown |
| `ORGTHREAD_STORAGE` | dropbox: use the Dropbox API, with paths from its root, such as /org/a.md. It keeps no copies on the disk. local: a folder on this machine. | dropbox or local | local | both | shown |

### Folders and logs

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_ROOT` | The folder that all paths live in. | a path, not empty | ~/Library/CloudStorage/Dropbox | local folder | masked |
| `ORGTHREAD_LOCK_DIR` | The locks of orgthread, on this machine only. A path that does not start with / starts at the folder of the program. For a local folder, keep it on the same disk as ORGTHREAD_ROOT. | a path, not empty | .locks beside the program | both | masked |
| `ORGTHREAD_LOG` | The log file: one line per write, refusal and change of a setting, never a text. The sign-in log of serve --http goes into its folder, one file per month: door-YYYY-MM.log. | a path, not empty | state/writes.log beside the program | both | masked |
| `ORGTHREAD_READS` | The notes of what each name read. | a path, not empty | state/reads beside the program | both | masked |
| `ORGTHREAD_VERSIONS` | A copy of each version written, for 30 days, for the diff screen and the revert of watch. | a path, not empty | state/versions beside the program | local folder | masked |

### Limits

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_ALLOW` | Comma-separated folders or files that a door may touch. | paths, separated by commas | all | both | shown |
| `ORGTHREAD_DENY` | Comma-separated folders or files that a door may not touch. A path with ! in front opens a path inside them again. The rule with the most parts wins. | paths, separated by commas, ! in front opens a path inside one | none | both | shown |
| `ORGTHREAD_READ_ONLY` | Comma-separated folders or files that a door may only read. | paths, separated by commas | none | both | shown |
| `ORGTHREAD_BINARY_ALLOW` | Comma-separated folders where a file that is not text may go, by upload, copy or move. | paths, separated by commas | none | both | shown |
| `ORGTHREAD_DELETE_ALLOW` | Comma-separated folders where delete may remove a file. | paths, separated by commas | none, so every delete is refused | both | shown |
| `ORGTHREAD_MOVE_ALLOW` | Comma-separated folders. When set, move needs both names in them. | paths, separated by commas | not set, so move has only the other limits | both | shown |
| `ORGTHREAD_FIXED_FOLDERS` | Comma-separated folders: no new folder may appear directly inside them, for write, upload, copy and move. Deeper new folders are fine. / stands for the root. | paths, separated by commas | not set, so any new folder is made | both | shown |

### Sizes

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_DOWNLOAD_MB` | The largest download, in MB of 1,000,000 bytes. | a whole number | 250 | both | shown |
| `ORGTHREAD_UPLOAD_MB` | The largest upload, in MB of 1,000,000 bytes. | a whole number | 20 | both | shown |
| `ORGTHREAD_SEARCH_MB` | With Dropbox, the largest zip of a search, in MB. With a local folder, the largest file that a search reads. | a whole number | 25 | both | shown |
| `ORGTHREAD_ZIP_MB` | The largest zip of the tool zip, in MB. With Dropbox, also the largest zip of one folder that Dropbox gives for it. | a whole number | 50 | both | shown |

### Dropbox

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_DROPBOX_API` | The address of the Dropbox API. Change it only for a test. | an address that starts with http:// or https:// | https://api.dropboxapi.com | Dropbox | masked |
| `ORGTHREAD_DROPBOX_CONTENT` | The address of the Dropbox content API. Change it only for a test. | an address that starts with http:// or https:// | https://content.dropboxapi.com | Dropbox | masked |
| `ORGTHREAD_DROPBOX_NOTIFY` | The address of the Dropbox long poll, which tells serve --http that a file changed. Change it only for a test. | an address that starts with http:// or https:// | https://notify.dropboxapi.com | Dropbox | masked |

### Server

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_PUBLIC_URL` | The public address of serve --http, with its secret path. The screen and config --check show its host and the length of the path, never the path. | an address that starts with https:// | none, required by serve --http | both | masked |
| `ORGTHREAD_LOGINS` | The logins of a door over a restart: hashes of its tokens, no raw token and no text of a note. | a path, not empty | state/logins.json beside the program | both | masked |
| `ORGTHREAD_LISTEN_ANYWHERE` | yes: let serve --http listen on an address that others can reach, with no encryption. | yes or no | no: only 127.0.0.1, [::1] and localhost | both | shown |

### Device door

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_DEVICE_APP` | The app of a device door, such as reader: small letters, digits and -. Each app gets its own door, in its own folder with its own .env. A token is for one app on one device. | a name on one line | none, required by serve --http --device | both | shown |
| `ORGTHREAD_DEVICE_READ` | Comma-separated folders that a device may read and list, with all they hold. Each from the root, with / at both ends, such as /books/. * stands for any part of one folder name: /books/*/ opens each folder in /books/, but no file directly in it, and a list of /books/ shows only its folders. Capitals count. | folders from the root, with / at both ends | none | both | shown |
| `ORGTHREAD_DEVICE_PATCH` | Comma-separated files that a device may read and patch, never make. Each from the root, such as /notes/progress-*.md, where * stands for any part of one name. Capitals count. | files from the root, * for any part of a name | none | both | shown |
| `ORGTHREAD_DEVICE_LIST` | Comma-separated folders that a device may only list: the names, sizes, times and fingerprints of what they hold, never the text of a file. In the form of ORGTHREAD_DEVICE_READ, such as /lessons/. A read or a patch of a file in them is refused, also where ORGTHREAD_DEVICE_READ or ORGTHREAD_DEVICE_PATCH names it. | folders from the root, with / at both ends | none | both | shown |
| `ORGTHREAD_DEVICE_CAPPED` | Comma-separated files whose reads count for the read cap, in the form of ORGTHREAD_DEVICE_PATCH, such as /books/*/chapter-*.txt. | files from the root, * for any part of a name | every read | both | shown |
| `ORGTHREAD_DEVICE_CAP_HOUR` | The most capped reads of one device in 60 minutes. Above it the door refuses, logs capped and runs ORGTHREAD_DEVICE_NOTIFY. | a whole number from 1 | 8 | both | shown |
| `ORGTHREAD_DEVICE_CAP_DAY` | The most capped reads of one device in 24 hours. | a whole number from 1 | 40 | both | shown |
| `ORGTHREAD_DEVICE_DOWNLOAD` | Comma-separated folders from which a device may download any file as exact bytes, at any depth, in the form of ORGTHREAD_DEVICE_READ, such as /notes/. A file in a .trash folder is refused. A download does not count for the read cap, but for ORGTHREAD_DEVICE_CAP_MB_DAY. | folders from the root, with / at both ends | none, so download is refused | both | shown |
| `ORGTHREAD_DEVICE_UPLOAD` | Comma-separated folders to which a device may upload any file as exact bytes, at any depth, in the form of ORGTHREAD_DEVICE_READ. The device sends the fingerprint it last saw, or none for a new file, and a file that changed since is never replaced. A file that is not text also needs ORGTHREAD_BINARY_ALLOW. | folders from the root, with / at both ends | none, so upload is refused | both | shown |
| `ORGTHREAD_DEVICE_TRASH` | Comma-separated folders in which a device may move a file to the trash: into .trash/YYYY-MM-DD/ of the folder of the rule, with the rest of its path, never over a file. In the form of ORGTHREAD_DEVICE_READ. | folders from the root, with / at both ends | none, so trash is refused | both | shown |
| `ORGTHREAD_DEVICE_FILE_MB` | The largest file of a device download or upload, in MB. | a whole number | 20 | both | shown |
| `ORGTHREAD_DEVICE_CAP_MB_DAY` | The most MB of downloads and uploads together of one device in 24 hours. Above it the door refuses, logs capped and runs ORGTHREAD_DEVICE_NOTIFY. | a whole number | 200 | both | shown |
| `ORGTHREAD_DEVICE_NOTIFY` | A program that sends you a push, when a device reaches its read cap or its cap in MB, or pairs. It gets one line of text as its only argument: the device and what happened, never a path or a text of a file. | a path, not empty | none: the log only | both | masked |
| `ORGTHREAD_DEVICES` | The tokens and the pairing codes of a device door: hashes only, never a raw token. | a path, not empty | state/devices.json beside the program | both | masked |

### Search by meaning

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_CATALOG_FOLDER` | The folder that the catalog covers, from the root, such as /notes: one line of facts per .md and .org file. serve --http keeps it up to date as files change, and with ORGTHREAD_EMBED_URL also the vectors, and lists the tool catalog. Only paths open to this door get a line. | one path from the root that starts with / | none: no catalog and no vectors | both | shown |
| `ORGTHREAD_CATALOG_FILE` | The plain copy of the catalog, a JSON Lines file from the root, such as /notes/index/catalog.jsonl. It is written with the rules of write, after each change. Its folder must exist. | one path from the root that starts with / | none: the catalog stays in ORGTHREAD_MEANING_DB | both | shown |
| `ORGTHREAD_CATALOG_SKIP` | Comma-separated folders or files of ORGTHREAD_CATALOG_FOLDER, named from that folder, such as journal, that get no line and no vectors, and never leave this machine. | paths, separated by commas | none: only names that start with a dot, and files that are not .md or .org | both | shown |
| `ORGTHREAD_CATALOG_SUMMARY` | The end of the name of an index file, such as -index.md. A list line of such a file that links a file below it, such as - [[a]]: the summary, gives that file its summary. | text on one line | none: no summaries | both | shown |
| `ORGTHREAD_EMBED_URL` | The address of an embedder that speaks the common form POST <address>/embeddings, such as https://api.mistral.ai/v1, or a local one. With none, no text leaves this machine for vectors, and serve --http does not list the tool meaning. The local door never lists it. | an address that starts with http:// or https://, or empty | none: search by meaning is off | both | masked |
| `ORGTHREAD_EMBED_MODEL` | The model of the embedder. After a change, a second set of vectors is built beside the first, and the first answers until the second is complete. | a name on one line | mistral-embed | both | shown |
| `ORGTHREAD_MEANING_DB` | The SQLite file of the catalog and the vectors, mode 600. Delete it, and serve --http builds it again from the files. | a path, not empty | state/meaning.sqlite beside the program | both | masked |

### Secrets

| Setting | What it does | A right value | Default | Doors | Chat view |
|---|---|---|---|---|---|
| `ORGTHREAD_DROPBOX_TOKEN` | A Dropbox token. With none, ORGTHREAD_DROPBOX_REFRESH, ORGTHREAD_DROPBOX_APP_KEY and ORGTHREAD_DROPBOX_APP_SECRET get a fresh one for each command. | text on one line | none | Dropbox | hidden |
| `ORGTHREAD_DROPBOX_REFRESH` | The refresh token of the Dropbox app. | text on one line | none | Dropbox | hidden |
| `ORGTHREAD_DROPBOX_APP_KEY` | The app key of the Dropbox app. With ORGTHREAD_DROPBOX_REFRESH and ORGTHREAD_DROPBOX_APP_SECRET, it gets a fresh token for each command. | text on one line | none | Dropbox | hidden |
| `ORGTHREAD_DROPBOX_APP_SECRET` | The app secret of the Dropbox app. | text on one line | none | Dropbox | hidden |
| `ORGTHREAD_EMBED_KEY` | The key of the embedder of ORGTHREAD_EMBED_URL, sent only to it. A local embedder may need none. | text on one line | none | both | hidden |
| `ORGTHREAD_LOGIN_HASH` | The hash of the password of serve --http, from orgthread password-hash. | the 64 signs of orgthread password-hash | none | both | hidden |
