# The MCP tools

The tools of both MCP servers, their refusals, and examples. To start a server and add it to a client, see [mcp.md](mcp.md).

The device door offers only `list`, `read` and `patch`, with no `who`, and `list` goes one level down. Its rules and refusals are in [device-door.md](device-door.md).

## The tools

| Tool | Field | What it holds |
|---|---|---|
| `read` | `file` | The full path of the file |
| | `who` | The name of this chat, on one line, the same one each time |
| `write` | `file` | The full path of the file |
| | `who` | The name of this chat, on one line, the same one each time |
| | `text` | The whole new text |
| `patch` | `file` | The full path of the file |
| | `who` | The name of this chat, the same one as for the read |
| | `edits` | Optional: a list of changes, each with `old` and `new`, and an optional `line` |
| | `append` | Optional: lines to add at the end. A patch needs an edit, an append or both |
| `delete` | `file` | The full path of the file |
| | `who` | The name of this chat, the same one as for the read |
| | `expect` | Optional: the fingerprint of the version to delete, for example from `list` with `fingerprint`. Needed when this name has not read the file |
| | `check` | Optional: `true` only checks the rules and the version, and deletes nothing. The default is `false` |
| `copy` | `pairs` | A list of 1 to 25 pairs. Each pair has `from`, the full path of the source, and `to`, the full path of the new file. An optional `fingerprint` is the version the source must have |
| | `who` | The name of this chat, the same one each time |
| `move` | `pairs` | A list of 1 to 100 pairs. Each pair has `from`, the full path of the file, and `to`, the full path of its new name. An optional `fingerprint` is the version the file must have |
| | `who` | The name of this chat, the same one each time |
| `list` | `folders` | A list of full paths of folders, at least one |
| | `depth` | Optional: how many levels down, a number from 1, or `"all"`. The default is 1. A number in text, such as `"2"`, works too |
| | `all` | Optional: `true` also shows the names that start with a dot. The default is `false` |
| | `fingerprint` | Optional: `true` also shows the fingerprint of each file. The default is `false` |
| `search` | `text` | The text to find, on one line. Plain text, and case does not count |
| | `folder` | The full path of the folder. Its folders are searched too |
| | `who` | The name of this chat, the same one each time |
| | `names` | Optional: `true` matches only the names of files and folders. The default is `false` |
| | `max` | Optional: the most hits to show, from 1 to 1000. The default is 100. A number in text, such as `"20"`, works too |
| | `all` | Optional: `true` also searches the names that start with a dot. The default is `false` |
| `meaning` | `question` | The question or the topic, in any language. Remote server only, with an embedder set |
| | `who` | The name of this chat, the same one each time |
| | `folder` | Optional: only this folder and its folders. The default is the whole catalog |
| | `max` | Optional: the most hits to show, from 1 to 50. The default is 10. A number in text works too |
| `catalog` | `who` | The name of this chat, the same one each time. Remote server only, with a catalog folder set |
| | `path` | Optional: a folder, or one `.md` or `.org` file. The default is the whole catalog |
| | `max` | Optional: the most lines of a folder, from 1 to 1000. The default is 200. A number in text works too |
| `download` | `files` | A list of 1 to 25 full paths of files. Remote server only |
| | `who` | The name of this chat, the same one each time |
| `upload` | `files` | A list of 1 to 25 full paths, where the files will go. Remote server only |
| | `who` | The name of this chat, the same one each time |
| `zip` | `folder` | The full path of the folder. Its folders are packed too. Remote server only |
| | `who` | The name of this chat, the same one each time |
| | `all` | Optional: `true` also packs the names that start with a dot. The default is `false` |
| `config` | | No fields |
| `watch` | `max` | Optional: the most rows to show, from 1 to 200. The default is 30. A number in text works too |
| `version` | | No fields |

The fields of `read` and `write` are all required, `file` and `who` of `patch` and `delete`, `pairs` and `who` of `copy` and `move`, with `from` and `to` in each pair, `text`, `folder` and `who` of `search`, `question` and `who` of `meaning`, `who` of `catalog`, and `folder` and `who` of `zip`. With the local folder, `file` and each folder must lie inside `ORGTHREAD_ROOT`. With Dropbox, they start at the root of the Dropbox: `/org/a.md`, or `org/a.md` as the log and `orgthread watch` show it. Both name the same file. A list may name the root itself: `/`.

`read` gives the exact text of the file, and notes what this name read.

`config` and `watch` only read, on the local server and on the remote server, and never on the device door. They take no `who`, as they read no file of the notes:

- `config` gives the text of `orgthread config --check`: the settings of this door in groups, each value and where it comes from, and what is wrong. Each setting has a chat view mark, so secrets show only as set or not set, a path shows the home folder as `~`, and an address never shows a user, a password, a query or the secret path. The marks are in [settings.md](settings.md). The server answers it itself, so it shows the values that the door uses now. When `.env` differs from them, one line names those settings: the door uses the file only after a restart. A wrong value is no failed call: `isError` is false, and the text says what is wrong.
- `watch` gives the newest writes and refusals of this machine, as `orgthread watch` shows them, newest first: per row the date and time in Vienna, how long ago, the change word, the size, the path, the source of a copy or the old name of a move, and who did it. The who text shows at most 80 signs. It also gives the locks held now, each with its age, and the count of the files that a write left in the lock folder, never their names. It never gives the text of a file: for that, use `read`. A row stays out when the limits of the door close its path, the source of a copy, or the old name of a move, as for `read`. This holds for an old row from before the rule too. A lock name writes each `/` as `--`, so `notes/a.md` also reads as `notes--a.md`. A lock stays out when any reading of its name is closed, or outside `ORGTHREAD_ALLOW`. The second line names the door and whose writes it shows. Each machine keeps its own log, so the local server shows only the writes of the Mac, and the remote server only those of the server. `watch` builds no revert and never changes a file. A wrong `ORGTHREAD_OWNER` stops the door at start with exit code 2, so `watch` never runs with one.

Each answer of the two tools holds the text first, and the same rows as data in `structuredContent`, for a card in the chat. A chat with no card shows the text as it is. The whole answer, as it is sent, is at most 64 KB. `watch` leaves out the oldest rows that do not fit, and a line says how many. When the text fits but the text and the rows do not, the answer has no rows as data, and its last line is `cut: the rows as data are left out, as the answer is longer than 64 KB`. A text that is too long alone is cut on a line, with the last line `cut: the answer is longer than 64 KB`, and has no rows as data.

`write` replaces the whole file. To change a file, read it first with the same name. A new file needs no read. After a write, the same name may write again with no new read. A write answers like this:

```
written: notes/a.md, 4 bytes
```

The path in the answer is the path from the root.

`write`, `upload`, `copy` and `move` make every missing folder of the path, with no limit on the number of levels. There is no separate tool for a new folder. The answer names each new folder, the outer one first:

```
written: notes/2026/11/a.md, 4 bytes, new folders: notes/2026, notes/2026/11
```

- The log gets one line per new folder, with the word `made-folder`, the folder, the name of the chat, and `-` for the other three fields. These lines come right before the line of the file. A folder made by hand gets no line.
- If the file fails after its folders were made, the folders stay, and the log shows them before the line of the failure.
- When the owner set `ORGTHREAD_FIXED_FOLDERS`, no new folder may appear directly inside one of its folders. With `/org` there, `/org/garden/a.md` is refused with code 2 when `/org/garden` does not exist, and nothing is made. `/org/notes/2026/a.md` is fine when `/org/notes` exists, and so is `/org/a.md`, as it makes no folder.
- A new folder that `ORGTHREAD_DENY` closes is refused with code 2, and nothing is made. So is the folder that a rule with `!` opens, such as `/notes/private/shared` in `ORGTHREAD_DENY=/notes/private,!/notes/private/shared`: only the owner makes it, by hand. New folders inside it are fine. See [mcp.md](mcp.md).
- With Dropbox, a new file costs one look at each folder up to the first that exists. A change to a file that exists costs no extra look.
- On a server, a new folder means one that was missing right before the call. Another writer may make the same folder in between, as the lock is the one of the file.

`patch` changes part of a file, so that a large file need not be sent whole. Each edit replaces its exact `old` text with its `new` text:

- `old` must be whole lines, with their newlines, and it must occur once in the file. A match never starts or ends in the middle of a line.
- If `old` occurs more than once, the patch is refused, and the refusal names the lines. Add a line before or after it that differs, such as the heading of the section, or give `line`, the number of the line where it starts. `line` only picks between equal matches, and it must pick exactly.
- An empty `new` deletes the old text. To insert, take the line before as `old`, and that line plus the new lines as `new`.
- `append` adds lines at the end, after the edits. A missing newline before or after them is added.
- All edits are applied, or none. Two edits must not touch the same lines.
- This name must have read the file once. A change elsewhere in the file since the read does no harm, as the exact text is the check. After a patch, the same name may write or patch again with no new read.
- A file that does not exist yet is made with `write`.

A patch answers like this:

```
patched: notes/walks.csv, 1 edit, 1 append, 120 bytes
```

If a `line` was given for a text that occurs once, at another line, the edit is applied, and a line `note: edit 1 found at line 14, not 12` follows.

A task that may send the same patch twice, for example after a lost answer, puts its new lines into an edit, with the lines before them as `old`, and not into `append`. A second try of such an edit is refused with code 11 and the words "may have gone through already". A second `append` would add the lines twice.

`list` gives one group per folder. The header is the folder as given, then a colon. Each line is the size in bytes, the time and the name. A folder name ends with `/`, and a folder shows `-` for its size and its time. To read a file, join the header and the name. The sort order is by name, and capitals do not count.

- Names that start with a dot, such as `.DS_Store`, stay out unless `all` is `true`.
- A path that the limits close stays out, always. A read-only path gets `(read only)` after its name.
- A folder that a rule with `!` opens stays out of the list of the folder around it, as that folder is closed. With `ORGTHREAD_DENY=/notes/private,!/notes/private/shared`, a list of `/notes` does not show `private/`, and a list of `/notes/private` is refused with code 2. List `/notes/private/shared` by its full name.
- With a `depth` above 1, each subfolder gets its own group, with its full path as the header.
- A file in place of a folder shows under its own folder.
- A list shows at most 1000 entries. After that, a last line says `more entries not shown: list a smaller folder or a lower depth`.
- The time is in the time zone of the machine that runs the server, with the day name. On a server, set `TZ`, for example `TZ=Europe/Vienna`.
- With `fingerprint` set to `true`, each line gets the fingerprint of the file before its name: the content hash that Dropbox reports, 64 hex signs. It is the same as `orgthread fingerprint` gives. A folder shows `-`. With Dropbox, the fingerprint comes with the list, so it costs no more web calls. With a local folder, the server reads each file for it, so a large folder takes longer. A task can compare it with the fingerprint from an earlier run, to find the files that changed, and read only those.

A list notes nothing, so it needs no `who`.

`search` finds a text in the files of one folder and of all its folders. It matches plain text, and case does not count. There is no regex.

- A content hit is the path, the number of the line and the line: `/org/notes/a.md:14: the line`. The path is the folder as given, then the path inside it. A line longer than 300 characters is cut, with `…` at the end.
- With `names` set to `true`, it matches only the names of files and folders, and a hit is the path alone. A folder ends with `/`. Pictures and PDFs are found this way too.
- An answer shows 100 hits, or up to `max`. When more were found, the last line says how many are left out: `1118 more hits not shown: search a smaller folder or a longer text`. There is no next page.
- No hit is no refusal: the answer is `no hits in` and the folder, with exit code 0.
- The rules of `list` hold: a closed path stays out, a hit in a read-only path gets `(read only)` at the end of its line, and names that start with a dot stay out, with all they hold, unless `all` is `true`. A file that is not text, such as a picture or a PDF, is skipped for content. A folder is always needed.
- The hits come in the order of their paths, and capitals do not count. The lines of one file stay in their order.
- With a local folder, each file is read at the time of the search. A file above `ORGTHREAD_SEARCH_MB`, 25 MB by default, is skipped.
- With Dropbox, a content search fetches the folder as one zip, with one call. The zip stays in the memory of that one command for the time of the search, and never goes to the disk. A zip above `ORGTHREAD_SEARCH_MB` is refused with code 2: search a smaller folder. A content search of a folder that holds a closed path, such as `/`, is refused with code 2 too, as the zip would bring the closed files into memory. A rule with `!` closes nothing, so it does not count: the folder that it opens can be searched, unless a closing rule lies inside it. With `names`, the server lists the folder and fetches no file, so that works for such a folder.
- The log gets one line `searched`, with the folder, the name of the chat, and the number of files with a hit in the size field. The search text and the hits never go to the log or to any file, as a search text can be health data. They go only to the chat that asked.

`meaning` finds the paragraphs closest in meaning to a question. Only the remote server gives it, and only when the owner set `ORGTHREAD_EMBED_URL` and `ORGTHREAD_CATALOG_FOLDER`. The local server never gives it. How it works and how to turn it on is in [meaning.md](meaning.md).

- A hit is two lines: the score, the path and the heading above the paragraph, then the start of the paragraph, up to 300 characters. A score near 1 means very close.
- A question in another language finds the notes too: a question in German finds an English note on the same topic.
- An answer shows 10 hits, or up to `max`, at most 50. No hit is no refusal: the answer is `no hits in` and the folder.
- The last line says how fresh the vectors are: `vectors as of 15:42`, with the date when it is not today. A note saved after that time is not in the answer yet.
- Closed paths stay out. Each hit is checked again against the limits of today before it shows. A folder that is closed, or outside the folder of the catalog, is refused with code 2.
- For an exact word, use `search`. `meaning` finds the topic, not the letters.
- The log gets one line `searched-meaning`, with the folder, the name of the chat, and the number of files in the answer. The question never goes to the log, as it can be health data. It goes to the embedder, as it must become a vector.

`catalog` shows the catalog that search by meaning keeps: one row of facts per note. Only the remote server gives it, and only when the owner set `ORGTHREAD_CATALOG_FOLDER`. It needs no embedder, as the catalog holds no vectors. The local server never gives it.

- It only reads the rows that the server keeps up to date. It never writes, and never asks the storage. So it is 2 to 3 minutes behind a change, and a full compare each night catches what was missed.
- A folder gives one line per file below it, at every depth, sorted by path: the path, the date of change, the size, the title and the summary. With no `path`, it gives the whole catalog.
- 200 lines by default, or up to `max`, at most 1000. When there are more, the last line says how many, such as `612 more: name a smaller folder`.
- A `path` whose last part has a dot, such as `/notes/garden/water.md`, names one file. It gives the full row of that file: the title, the tags, the date, the change time, the size, the headings, the links, the summary, and when its vectors were made.
- Only `.md` and `.org` files are in the catalog, and never the paths of `ORGTHREAD_CATALOG_SKIP`. Each row is checked again against the limits of today before it shows, so a closed path never shows, also while its old row is still there. A folder that is closed, or outside the folder of the catalog, is refused with code 2.
- A file that is not in the catalog gets one line, `not in the catalog: only .md and .org files that are open to search are in it; use list or read`, with code 0. The line is the same for every reason, so it never says whether a path is closed.
- The last line says how fresh the catalog is: `catalog as of 15:42`, with the date when it is not today. It is the time of the last finished check of the catalog, not of the last change, so a quiet folder is still fresh.
- For files that are not `.md` or `.org`, use `list`. For the text of a file, use `read`.
- It writes no log line, as it reads only the copy on the server.

`delete` removes one file, and only the version that this name saw:

- The version is the one this name read, or the one given as `expect`. If the file changed since, or this name has not read it and no `expect` is given, it is refused with code 4, and nothing is deleted.
- It never removes a folder. One file per call.
- It works only in the folders that the owner opened for deletes, with `ORGTHREAD_DELETE_ALLOW`. With that setting empty, the default, every delete is refused with code 2. The other limits still count: a closed or read-only path is refused too. In a folder that a rule with `!` opens, `ORGTHREAD_DELETE_ALLOW` must hold that folder as well.
- There is a way back. The local door keeps the last version beside the program, as for every write. With Dropbox, the file stays in its Deleted files, and the answer and the log line give its rev.
- After a delete, the name that deleted the file can make a new file under the same name, with `write` or `upload`, as for any new file. Another name that read the file before the delete is refused with code 6, as the file is gone since its read.
- With Dropbox, a read notes the rev of the file next to its fingerprint. The delete is then one web call, and Dropbox checks the version at the same moment as it deletes. With `expect` and no read, the server first looks up the rev.

A delete answers like this, on a local door:

```
deleted: notes/old-plan.md, 17 bytes. The last version is kept.
```

With Dropbox, the answer ends with `Dropbox keeps it in Deleted files, rev <rev>.` in place of the last sentence.

`copy` makes new files with the exact bytes of their sources, one pair at a time, in the order given:

- Up to 25 pairs in one call. For more, call again with the rest. 26 pairs are wrong use: a JSON-RPC error with the code -32602, and nothing is copied. The same holds for a pair with no `from` or `to`.
- It never replaces a file. If anything is at `to`, a file or a folder, that pair is refused with code 5.
- It makes the missing folders of `to`, and the answer names each new folder.
- The source must be open to read, and `to` open to write, as for `read` and `write`. A file that is not text may go only to the folders that the owner allowed. On the server, only the names tell this, as for `upload`: a picture whose name has no extension passes. The local door also reads the bytes.
- With `fingerprint`, a source of another version is refused with code 4. Without it, the copy takes the source as it is.
- After the copy, the fingerprint of the new file must be the one of the source. If not, the copy is removed again, code 7 and the log word `removed`, or 9 and `not-removed` if the removal fails.
- With Dropbox, the copy is made inside Dropbox: one look at the source, one look at each folder of `to` up to the first that exists, and the copy. No byte passes the server. If Dropbox gives no answer, one more look at `to` tells whether the copy is there. If something other than the source is there, it is never removed, as it may be older than the copy.
- Each pair gives one line: `copied:`, the source, the new name, the size, the fingerprint and any new folders, or `refused, exit code N:` and the reason. The pairs that passed stay copied, and the next pairs still run. With a refusal, the text starts with `exit code N` of the first pair that failed.

```
exit code 5
copied: notes/plan.md -> archive/2026/plan.md, 17 bytes, 4c79418b76038c58388a702c49afa45be960cf0b6430a2461fd57450b6647f62, new folders: archive, archive/2026
/tmp/claude/example-copy/root/notes/plan.md -> /tmp/claude/example-copy/root/notes/taken.md  refused, exit code 5: refused, nothing copied. notes/taken.md exists, and a copy never replaces a file. Name a new copy.
```

The log line of a copy has 8 fields: the time, `copied`, the new name, the name of the chat, `-`, the fingerprint, the size, and the source with a `/` at its start, for example `/notes/plan.md`. A refused copy has the same 8th field, so `orgthread watch` names it as a copy, never as a delete.

`move` moves files to new names, one pair at a time, in the order given. A rename is a move in the same folder:

- Up to 100 pairs in one call. For more, call again with the rest. 101 pairs are wrong use: a JSON-RPC error with the code -32602, and nothing moves. The same holds for a pair with no `from` or `to`.
- It never replaces a file. If anything is at `to`, a file or a folder, that pair is refused with code 5.
- It makes the missing folders of `to`, and the answer names each new folder.
- Only a file moves. A folder as `from` is refused with code 2.
- Both names must be open to write, as for `write`: the old name goes, and the new one comes. When the owner set `ORGTHREAD_MOVE_ALLOW`, both names must lie in its folders, else the pair is refused with code 2. A file that is not text may go only to the folders that the owner allowed, as for `copy`.
- With `fingerprint`, a file of another version is refused with code 4. Without it, the file moves as it is. With it, a file that changed during the move goes back to its old name, code 7 and the log word `moved-back`, or 9 and `move-unexpected` if that fails.
- When the name of a `.md` file changes, the answer adds a line that wikilinks to the old name break.
- With Dropbox, the move is made inside Dropbox: one look at the file, one look at each folder of `to` up to the first that exists, and the move. No byte passes the server. If Dropbox gives no answer, one look at each name tells whether the file moved.
- The local door puts a hard link at the new name and then removes the old name. If the old name cannot go, the new link goes again, and nothing moved.
- Each pair gives one line: `moved:`, the old name, the new name, the size, the fingerprint and any new folders, or `refused, exit code N:` and the reason. The pairs that passed stay moved, and the next pairs still run. With a refusal, the text starts with `exit code N` of the first pair that failed.

```
exit code 5
moved: notes/plan.md -> archive/2026/goal.md, 7 bytes, 87afb3039633ba948c38379fa4492c55e2643bec006a343599b34b66ddd6c2fe, new folders: archive, archive/2026
note: the file name changed, so wikilinks to [[plan]] break. Fix them to the new name.
/tmp/claude/example-move/root/notes/taken.md -> /tmp/claude/example-move/root/archive/2026/goal.md  refused, exit code 5: refused, nothing moved. archive/2026/goal.md exists, and a move never replaces a file. Choose another new name.
```

The log line of a move has 8 fields: the time, `moved`, the new name, the name of the chat, `-`, the fingerprint, the size, and the old name with a `/` at its start, for example `/notes/plan.md`. Every word of a move line starts with `move`, such as `move-exists` for a refusal, so `orgthread watch` names it as a move, never as a copy or a delete. The way back is a move from the new name to the old one.

`download` and `upload` give one line for each file, in the order given. A line that works gives the path, for a download the size, and the link last. A file that is refused gets `refused, exit code N:` and the reason, and the others still get their links. With a refusal, the text starts with `exit code N` of the first file that failed. Use each link at once in the code sandbox, and never show, store or log it:

```
curl -sS -o magazine-2026-11.pdf '<link>'
curl -sS -T p088-1.jpg '<link>'
```

- A download gives any file, also a text, as exact bytes, up to 250 MB. It notes what this name read, as `read` does.
- An upload keeps the rules of `write`, also for new folders: a new file needs no read, and a replace needs a download or a read by the same name first. A text file may go wherever `write` may write. A file that is not text may go only to the folders that the owner allowed. It may have up to 20 MB.
- The checks run when the tool makes the link, so that a refusal comes early, and again when the bytes arrive.

`zip` packs a whole folder into one zip at once, and gives one link to it, for example to run a check of your own over every file in the code sandbox. The answer gives the folder, the size and the link on its first line, then a summary. From a run on an invented folder with two notes, a picture and a file of data:

```
/org  515 bytes  https://notes.example.com/t/LINK
515 bytes, 2 files in full, 2 empty stand-ins (1 a picture, a PDF or another file that is never text, 1 not text). Closed paths are left out.
notes/export.dat  empty stand-in: not text
```

```
curl -sS -o org.zip '<link>'
unzip -q org.zip
```

- Each text file comes in full: UTF-8 with no NUL sign, as for `write`. Any other file comes as an empty file with its name: a picture or a PDF by its name, any other file by its bytes, and a file above the limit. So a check that a file exists still finds it.
- Each path starts with the name of the folder, so `unzip` makes that folder: `org/notes/plan.md`. Each file keeps its time of change, in UTC.
- Closed paths stay out, as in `list`: the folder around an opened path stays closed too, so the opened path comes in only when it is zipped by its own full name. Names that start with a dot come in only with `all`.
- The summary names up to 25 stand-ins that are not a picture or a PDF, as those can surprise. It never names a closed path.
- The zip may have at most `ORGTHREAD_ZIP_MB`, 50 MB by default. Above it, the tool refuses with exit code 2.
- With Dropbox, a folder that holds no closed path and fits the limit comes as one zip of Dropbox. Any other folder is split into its files and folders, so a closed file never comes into the memory of the server. A folder with only pictures and PDFs needs no fetch at all.
- The zip waits in the memory of the server until its link is used, for at most 5 minutes. At most 2 zips wait at one time.
- A zip does not count as a read: to change a file after it, read the file first. The log gets one line, `zipped`, with the folder and the number of files in full.

`version` gives four lines: the version and the commit, the door, the storage and the tools:

```
orgthread 0.x.y (abc1234)
door: remote
storage: Dropbox
tools: read, write, patch, delete, copy, move, list, search, download, upload, zip, config, watch, version
```

- The first line is the same as `orgthread --version`. A `+` after the commit means that the build had changes not yet committed.
- `door` is `local` for `orgthread serve` and `remote` for `orgthread serve --http`.
- `storage` is `local folder` or `Dropbox`.
- `tools` names the tools that this server gives now. If the list of tools of the chat lacks one of them, refresh that list in the client.
- The server itself answers, and starts no command. So the answer names the build that runs, also when a newer program is already on the disk and waits for a restart.
- The answer holds no path, no address, no setting and no limit. A list notes nothing, and neither does `version`.

`curl` prints what an upload answers: the same `written:` line as `write`, or `exit code N` and the refusal. The HTTP status says the same:

| Status | When |
|---|---|
| 200 | Done |
| 409 | Refused. The text starts with `exit code N`, as in [exit-codes.md](exit-codes.md) |
| 410 | The link waited more than 5 minutes. Ask the tool for a new one |
| 404 | No such link, or it was used already. The answer is empty, as for any wrong address |
| 405 | The link is for the other direction |

If `curl` says `CONNECT tunnel failed, response 403`, the request never reached the server: the host is not on the list of allowed websites of claude.ai. See [mcp.md](mcp.md).

A download sends the bytes in chunks. If it fails halfway, the last chunk never comes, so `curl` reports an error instead of a short file.

## Refusals

A refusal is a tool result with `isError` set to true. Its text starts with the exit code, followed by what the command said:

```
exit code 4
orgthread: refused, nothing written. notes/a.md changed since you read it. Read it again and build the change from that text.
```

Each code, the commands that give it and what to do are in [exit-codes.md](exit-codes.md).

So `isError` does not always mean that nothing changed. With 8 and 10, the text is written. With 9, the file may be damaged.

A list with several folders goes on after a folder that fails. That folder gets a line with the reason in its own group. The exit code is the code of the first folder that failed, and the text still holds the folders that worked.

A missing field or an unknown tool is no refusal. It gets a JSON-RPC error with the code -32602, and the server goes on. So does a `max` of `watch` above 200.

## Examples

These come from a real run of the local server, with `ORGTHREAD_ROOT=/tmp/claude/example`. The file `notes/a.md` held the line "First line", and the client had sent `initialize` first. Each message is one line of JSON.

### `read`

Request:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read","arguments":{"file":"/tmp/claude/example/notes/a.md","who":"chat a"}}}
```

Reply:

```json
{"id":2,"jsonrpc":"2.0","result":{"content":[{"text":"First line\n","type":"text"}],"isError":false}}
```

### `write`

This name has read the file, so the write goes through.

Request:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"write","arguments":{"file":"/tmp/claude/example/notes/a.md","who":"chat a","text":"First line\nSecond line\n"}}}
```

Reply:

```json
{"id":3,"jsonrpc":"2.0","result":{"content":[{"text":"written: notes/a.md, 23 bytes\n","type":"text"}],"isError":false}}
```

### A refusal

A person then changed the file, and the same name wrote again. The file kept the change of the person.

Request:

```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"write","arguments":{"file":"/tmp/claude/example/notes/a.md","who":"chat a","text":"Third try\n"}}}
```

Reply:

```json
{"id":4,"jsonrpc":"2.0","result":{"content":[{"text":"exit code 4\norgthread: refused, nothing written. notes/a.md changed since you read it. Read it again and build the change from that text.\n","type":"text"}],"isError":true}}
```

### `list`

Here the folder `notes` held the file `a.md`, the folder `drafts` with the file `b.md`, and a `.DS_Store`. The server ran with `TZ=Europe/Vienna`.

Request:

```json
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list","arguments":{"folders":["/tmp/claude/example/notes"]}}}
```

Reply:

```json
{"id":5,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example/notes:\n         11  2026-11-08 Sun 14:05  a.md\n          -  -                     drafts/\n","type":"text"}],"isError":false}}
```

### A list with fingerprints

The same folder, two levels down, with the fingerprints:

Request:

```json
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list","arguments":{"folders":["/tmp/claude/example/notes"],"depth":2,"fingerprint":true}}}
```

Reply:

```json
{"id":5,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example/notes:\n         11  2026-11-08 Sun 14:05  e56b9a770f9012640f47cafa3ae75b4fa504d84aed0268245c5b3b246070410d  a.md\n          -  -                     -                                                                 drafts/\n\n/tmp/claude/example/notes/drafts:\n          2  2026-11-09 Mon 09:03  c606dd677840d364890dce4afe87cfa83260633ed6020d197e8837f553dbbb89  b.md\n","type":"text"}],"isError":false}}
```

### A list that fails in part

Two levels down, with a second folder that does not exist:

Request:

```json
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"list","arguments":{"folders":["/tmp/claude/example/notes","/tmp/claude/example/tasks"],"depth":2}}}
```

Reply:

```json
{"id":6,"jsonrpc":"2.0","result":{"content":[{"text":"exit code 6\n/tmp/claude/example/notes:\n         11  2026-11-08 Sun 14:05  a.md\n          -  -                     drafts/\n\n/tmp/claude/example/notes/drafts:\n          6  2026-11-07 Sat 19:12  b.md\n\n/tmp/claude/example/tasks:\n  there is no file or folder /tmp/claude/example/tasks\n","type":"text"}],"isError":true}}
```

### `search`

Here `notes/a.md` held the lines "Walk in the park" and "walk again on Sunday", and `notes/drafts/b.md` the line "A long walk".

Request:

```json
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"search","arguments":{"text":"WALK","folder":"/tmp/claude/example/notes","who":"chat a"}}}
```

Reply:

```json
{"id":8,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example/notes/a.md:1: Walk in the park\n/tmp/claude/example/notes/a.md:2: walk again on Sunday\n/tmp/claude/example/notes/drafts/b.md:1: A long walk\n","type":"text"}],"isError":false}}
```

The same search with `max` as text, as some chats send it:

```json
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"search","arguments":{"text":"walk","folder":"/tmp/claude/example/notes","who":"chat a","max":"1"}}}
```

```json
{"id":9,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example/notes/a.md:1: Walk in the park\n2 more hits not shown: search a smaller folder or a longer text\n","type":"text"}],"isError":false}}
```

A search of the names:

```json
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"search","arguments":{"text":"b.md","folder":"/tmp/claude/example/notes","who":"chat a","names":true}}}
```

```json
{"id":10,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example/notes/drafts/b.md\n","type":"text"}],"isError":false}}
```

The log got one line for each search, with no text and no hit. The first:

```
2026-11-10 17:41:33Z	searched	notes	chat a	-	-	2
```

### `meaning`

Here the catalog covered `/notes`. `notes/garden/water.md` held a paragraph on watering the tomatoes under the heading "Watering", and `notes/kitchen/bread.org` a paragraph on bread under "Dough".

```json
{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"meaning","arguments":{"question":"Wie oft soll ich die Tomaten gießen?","who":"chat a","max":2}}}
```

The text of the answer:

```
1.00  /notes/garden/water.md  # Watering
      Water the tomatoes at dawn, twice a week in summer.
0.45  /notes/kitchen/bread.org  # Dough
      Bread needs flour, water and time.

vectors as of 16:57
```

The log line:

```
2026-12-04 15:57:57Z	searched-meaning	/notes	chat a	-	-	2
```

### `catalog`

Here the catalog covered `/notes`, with `ORGTHREAD_CATALOG_SUMMARY=-index.md`. The index file `notes/garden/garden-index.md` gave the note on watering its summary.

```json
{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"catalog","arguments":{"path":"/notes","who":"chat a"}}}
```

The text of the answer:

```
/notes/garden/garden-index.md  2026-12-05 19:30  54 B  Garden
/notes/garden/soil.md  2026-12-05 19:30  56 B  Soil
/notes/garden/water.md  2026-12-05 19:30  110 B  Watering  when and how to water the beds
/notes/kitchen/bread.org  2026-12-05 19:30  58 B  Bread

catalog as of 19:30
```

With `"path":"/notes/garden/water.md"`, the text of the answer is the full row:

```
/notes/garden/water.md
title: Watering
tags: none
date: none
changed: 2026-12-05 19:30
size: 110 B, 110 bytes
headings:
  Watering
  Dry weeks
links:
  soil
summary: when and how to water the beds
vectors: none yet

catalog as of 19:30
```

### `config`

This comes from a run of the local server with `HOME` set to the folder that holds the program and the notes, and this `.env`, with `<folder>` for that folder:

```
ORGTHREAD_ROOT=<folder>/notes
ORGTHREAD_OWNER=Ana
ORGTHREAD_DENY=notes/private
ORGTHREAD_EMBED_URL=https://ana:pw@embed.example.com/v1?key=abc
```

```json
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"config","arguments":{}}}
```

The text of the answer, with the groups from Sizes to Device door left out here:

```
orgthread 0.x.y (abc1234) · settings of ~/program/.env

Basics
  ORGTHREAD_OWNER                Ana  (.env)
  ORGTHREAD_STORAGE              local  (default)

Folders and logs
  ORGTHREAD_ROOT                 ~/notes  (.env)
  ORGTHREAD_LOCK_DIR             .locks beside the program  (default)
  ORGTHREAD_LOG                  state/writes.log beside the program  (default)
  ORGTHREAD_READS                state/reads beside the program  (default)
  ORGTHREAD_VERSIONS             state/versions beside the program  (default)

Limits
  ORGTHREAD_ALLOW                all  (default)
  ORGTHREAD_DENY                 notes/private  (.env)
  ...

Search by meaning
  ...
  ORGTHREAD_EMBED_URL            https://<user and password>@embed.example.com/v1?<query>  (.env)
  ...

Secrets
  ORGTHREAD_EMBED_KEY            secret: not set  (default)
  ORGTHREAD_LOGIN_HASH           secret: not set  (default)

All settings of this door are fine.
```

The rows as data start like this:

```json
{"tool":"config","title":"orgthread 0.x.y (abc1234) · settings of ~/program/.env","storage":"local","rows":[{"group":"Basics","name":"ORGTHREAD_OWNER","value":"Ana","source":".env","wrong":null},...],"unused":[],"hidden":null,"warnings":[],"differs":[],"wrong":0}
```

### `watch`

From the same run, after one write of `notes/a.md` by `chat a`:

```json
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"watch","arguments":{"max":5}}}
```

The text of the answer:

```
orgthread 0.x.y (abc1234) · local folder
door: local · writes of the Mac only
now: 2026-12-05 21:10 Vienna time

Locks held now
  none

Latest writes and refusals: 1 of 1, newest first
  2026-12-05 21:10      0 s ago  written             11 B  notes/a.md  by chat a
```

The rows as data:

```json
{"tool":"watch","title":"orgthread 0.x.y (abc1234) · local folder","door":"door: local · writes of the Mac only","now":"2026-12-05 21:10 Vienna time","locks":[],"leftover":0,"total":1,"rows":[{"time":"2026-12-05 21:10","ago":"0 s","outcome":"written","color":"blue","size":"11","path":"notes/a.md","from":null,"who":"chat a"}],"cut":0,"problems":[]}
```

`color` is `blue` for `written`, `patched`, `reverted`, `copied`, `moved` and `configured`, and `orange` for every other word, the same rule as the screen of `orgthread watch`.

### `patch`

This comes from a second real run of the local server, with `ORGTHREAD_ROOT=/tmp/claude/example-patch`. The file `notes/walks.csv` held four lines, and this name had read it:

```
date,place,km,notes
2026-11-05,park,4.2,
2026-11-06,river,6.0,"windy, cold"
2026-11-07,park,3.8,
```

One edit corrects a row, and an append adds one.

Request:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"patch","arguments":{"file":"/tmp/claude/example-patch/notes/walks.csv","who":"chat a","edits":[{"old":"2026-11-07,park,3.8,\n","new":"2026-11-07,park,4.1,\n"}],"append":"2026-11-08,forest,7.5,\n"}}}
```

Reply:

```json
{"id":3,"jsonrpc":"2.0","result":{"content":[{"text":"patched: notes/walks.csv, 1 edit, 1 append, 120 bytes\n","type":"text"}],"isError":false}}
```

### A patch sent again

The same edit, sent a second time. Its old text is gone, and its new text is in the file.

Request:

```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"patch","arguments":{"file":"/tmp/claude/example-patch/notes/walks.csv","who":"chat a","edits":[{"old":"2026-11-07,park,3.8,\n","new":"2026-11-07,park,4.1,\n"}]}}}
```

Reply:

```json
{"id":4,"jsonrpc":"2.0","result":{"content":[{"text":"exit code 11\norgthread: refused, nothing written. Edit 1: the old text is not in the file. Its new text is at line 4, so this patch may have gone through already.\n","type":"text"}],"isError":true}}
```

### `delete`

These come from a run of the local server with `ORGTHREAD_ROOT=/tmp/claude/example-delete/root` and `ORGTHREAD_DELETE_ALLOW=notes`. The file `notes/old-plan.md` held the line "walk in the park".

First the delete came before any read, so it was refused:

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"delete","arguments":{"file":"/tmp/claude/example-delete/root/notes/old-plan.md","who":"chat a"}}}
```

```json
{"id":1,"jsonrpc":"2.0","result":{"content":[{"text":"exit code 4\norgthread: refused, nothing deleted. chat a has not read notes/old-plan.md, and no --expect was given. Read it first with: orgthread read <file> --who <same name>\n","type":"text"}],"isError":true}}
```

After a `read` by the same name, a check, then the delete:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"delete","arguments":{"file":"/tmp/claude/example-delete/root/notes/old-plan.md","who":"chat a","check":true}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"delete","arguments":{"file":"/tmp/claude/example-delete/root/notes/old-plan.md","who":"chat a"}}}
```

```json
{"id":3,"jsonrpc":"2.0","result":{"content":[{"text":"check passed, nothing deleted: notes/old-plan.md, 17 bytes\n","type":"text"}],"isError":false}}
{"id":4,"jsonrpc":"2.0","result":{"content":[{"text":"deleted: notes/old-plan.md, 17 bytes. The last version is kept.\n","type":"text"}],"isError":false}}
```

The log line of the delete has 8 fields: the time, `deleted`, the path, the name, the fingerprint before, `-`, the size, and the rev. A local folder has no rev, so the last field is `-`.

### `version`

From the same run of the local server, with the commit shown as `abc1234`:

Request:

```json
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"version","arguments":{}}}
```

Reply:

```json
{"id":7,"jsonrpc":"2.0","result":{"content":[{"text":"orgthread 0.x.y (abc1234)\ndoor: local\nstorage: local folder\ntools: read, write, patch, list, version\n","type":"text"}],"isError":false}}
```

### `download` and `upload`

These come from a real run of the remote server on the same machine, with `ORGTHREAD_ROOT=/tmp/claude/example-transfer`, `ORGTHREAD_BINARY_ALLOW=scans` and the invented public address `https://notes.example.com`. The secret of each link is shown as `LINK`. The file `scans/magazine-2026-11.pdf` held 18 bytes, and there was no file `scans/none.pdf`.

Request:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"download","arguments":{"files":["/tmp/claude/example-transfer/scans/magazine-2026-11.pdf","/tmp/claude/example-transfer/scans/none.pdf"],"who":"chat a"}}}
```

Reply. The second file is refused, and the first still gets its link:

```json
{"id":2,"jsonrpc":"2.0","result":{"content":[{"text":"exit code 6\n/tmp/claude/example-transfer/scans/magazine-2026-11.pdf  18 bytes  https://notes.example.com/t/LINK\n/tmp/claude/example-transfer/scans/none.pdf  refused, exit code 6: there is no file scans/none.pdf\n","type":"text"}],"isError":true}}
```

Request:

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"upload","arguments":{"files":["/tmp/claude/example-transfer/scans/p088-1.jpg"],"who":"chat a"}}}
```

Reply:

```json
{"id":3,"jsonrpc":"2.0","result":{"content":[{"text":"/tmp/claude/example-transfer/scans/p088-1.jpg  https://notes.example.com/t/LINK\n","type":"text"}],"isError":false}}
```

Then the download link fetched the file, and the upload link sent a picture of 48211 bytes. In this run on one machine, `curl` used the local address of the server in place of the public one:

```
$ curl -sS -o magazine-2026-11.pdf 'https://notes.example.com/t/LINK'
$ curl -sS -T p088-1.jpg 'https://notes.example.com/t/LINK'
written: scans/p088-1.jpg, 48211 bytes
```
