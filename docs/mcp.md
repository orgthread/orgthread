# The MCP servers

Not ready. Do not use them on real files yet.

MCP is a standard way for a chat to call tools. The program has two MCP servers, for a chat that has no shell. Both offer the same eleven tools: `read`, `write`, `patch`, `delete`, `copy`, `move`, `list`, `search`, `config`, `watch` and `version`. The remote server also offers `download` and `upload`, for files that are not text, and `zip`, for a whole folder at once, through one-time links.

| Server | Start it with | For | Login |
|---|---|---|---|
| Local | `orgthread serve` | A client on the same machine, such as Claude Code | None |
| Remote | `orgthread serve --http <address>` | A chat in the cloud, such as claude.ai | One password |
| Device | `orgthread serve --http <address> --device` | One app on your own devices, such as an e-reader | A token per device |

Each tool call starts the command itself: `orgthread read`, `orgthread write`, `orgthread patch`, `orgthread delete`, `orgthread copy` or `orgthread move` for each pair, `orgthread list`, `orgthread search`, `orgthread download`, `orgthread upload` or `orgthread zip`. So the rules, the log and the refusals are the same as in the shell. Only `version`, `config` and `watch` are answered by the server itself, as they read no file of the notes. `config` shows the settings that the door uses now, masked, and `watch` the newest rows of the log of this machine, with no file text. Neither changes anything. A chat never deals with a lock.

The tools, their refusals and examples are in [mcp-api.md](mcp-api.md).

The device door is a third server, in a folder of its own, with only `list`, `read` and `patch` on the paths that its settings name. How to set it up, pair a device, and check it, is in [device-door.md](device-door.md).

## Build it

```
cargo build --release
```

The program is `target/release/orgthread`. It keeps its settings, locks and log beside itself, so copy it to a folder of its own first.

Tell it where your files are, in a file `.env` beside the program:

```
ORGTHREAD_ROOT=/full/path/to/your/notes
```

## The local server

The client starts the server by itself. It speaks over standard input and output, one JSON message per line, and it ends when its input ends.

To add it to Claude Code:

```
claude mcp add orgthread -- /full/path/to/orgthread serve
```

This adds it for you alone, in the current project. With `--scope project`, Claude Code writes it into a file `.mcp.json`, in the form that other clients often take as well:

```json
{
  "mcpServers": {
    "orgthread": {
      "type": "stdio",
      "command": "/full/path/to/orgthread",
      "args": ["serve"],
      "env": {}
    }
  }
}
```

## The remote server

This server speaks plain HTTP, so traffic from outside must reach it through HTTPS. A separate program on the same machine handles it, and passes each request to this server over plain HTTP. So give this server an address on its own machine. That program must pass each path on unchanged.

`orgthread serve --http` accepts `127.0.0.1`, `[::1]` and `localhost`, each with a port. Any other address, such as `0.0.0.0`, `[::]`, `:8080` or a host name, stops it at once with exit code 2. Without encryption, a password and your notes could cross the network in plain sight. To allow such an address on purpose, set `ORGTHREAD_LISTEN_ANYWHERE=yes`. Do this only on a network you trust, or with HTTPS in front.

**1. Make the hash of a password.** Choose a long password, as the hash is one plain SHA-256:

```
printf '%s' 'an invented long password' | orgthread password-hash
```

**2. Add two settings to `.env`.** The address must start with `https://`, and the hash must have 64 signs:

```
ORGTHREAD_PUBLIC_URL=https://notes.example.com/a-long-invented-secret
ORGTHREAD_LOGIN_HASH=the hash from step 1
```

The path in the address is optional. With one, everything lives under it, and any other path gets a 404. So a stranger without it finds no server and cannot use up the password tries.

**3. Start it:**

```
orgthread serve --http 127.0.0.1:8080
```

Without the two settings, it stops at once with exit code 2.

**4. Add it to claude.ai.** Open the connectors in the settings and add a custom connector. Its address is the public address with `/mcp` at the end:

```
https://notes.example.com/a-long-invented-secret/mcp
```

A page then asks for the password, with the button "Allow Claude to use orgthread".

The login sends a browser back to one place only: `https://claude.ai/api/mcp/auth_callback`. A client that names any other place is refused when it registers, also one on its own machine. So for Claude Code, use the local server.

Five wrong passwords within 15 minutes close the login for up to 15 minutes, even for the right password. The count lives in memory, so a restart clears it.

Each POST to `/mcp` gets one JSON answer. There is no session and no stream. A request may hold up to 64 MiB.

### Search by meaning

With `ORGTHREAD_EMBED_URL` and `ORGTHREAD_CATALOG_FOLDER` set, the remote server also gives the tool `meaning`, and keeps the catalog and its vectors up to date while it runs. Before it answers the first request, it deletes the rows of every path that the limits or `ORGTHREAD_CATALOG_SKIP` close now. With `ORGTHREAD_CATALOG_FOLDER` set, also with no embedder, it gives the tool `catalog`, which shows the rows of the catalog. How it works is in [meaning.md](meaning.md).

### Links for files that are not text

`download` and `upload` give a link for each file, and `zip` one link for a whole folder, at `https://<host>/t/<secret>`. It is on the host of the public address, with no path, because a chat shows each command it runs: a link must give nothing of the secret path away. A link that was used, or never existed, gets an empty 404, as any wrong address does. The code sandbox of the chat uses it with `curl`, so the bytes go between the sandbox and this server, and never through the chat. A link works once and must start within 5 minutes, so a chat can ask for 25 links and run them one after the other. Once it starts, a transfer may take as long as it needs. The links live in memory only, so a restart ends them all. They work without a login, which is why they are short-lived, and they never go into the log.

The sandbox of claude.ai reaches only the hosts on its list. Add the host of the public address on claude.ai, under Settings, Capabilities, Allowed websites. For the public address `https://notes.example.com/a-long-invented-secret`, the host is `notes.example.com`: no `https://` and no path, so the secret stays out of the list. Without it, `curl` in the sandbox gets `CONNECT tunnel failed, response 403`. That answer comes from the proxy of claude.ai, not from this server, so the log of this server shows nothing.

A file that is not text may be uploaded only into the folders of `ORGTHREAD_BINARY_ALLOW`. With that setting empty, the default, no such upload works.

## Settings

Each setting comes from the environment. A file `.env` beside the program, with lines `ORGTHREAD_NAME=value`, fills in each setting that the environment does not hold. Write a value with no quotes, as quotes count as part of it.

Every setting, with its default and the doors that use it, is in [settings.md](settings.md). `orgthread config` changes them on a screen in a terminal, and `orgthread config --check` lists them. A wrong value stops every command and tool with code 2, and names the setting.

The limits use paths from the root, such as `notes/drafts`, and capitals do not count. They guard against a confused chat, not against a thief. Messages call a server "this door".

### Open a folder inside a closed one

A rule of `ORGTHREAD_DENY` with `!` in front is an opening rule. It opens a path inside a closing rule:

```
ORGTHREAD_DENY=/notes/private,!/notes/private/shared
```

- Of all rules that hold a path, the one with the most parts decides. An opening rule opens, and a closing rule closes. A path that no rule holds is open. The order of the list does not count.
- A closing rule inside the open folder closes again. With `/notes/private/shared/secret` added, that folder is closed, and the rest of `/notes/private/shared` stays open.
- `/notes/private` stays closed and hidden. A list of `/notes` does not show `private/`, and a list or search of `/notes/private` is refused with code 2. So a chat reaches the open folder only by its full name.
- On Dropbox, a content search of a folder that holds a closing rule, such as `/notes`, is refused, as before. The open folder can be searched, unless a closing rule lies inside it.
- A `write`, `upload`, `copy` or `move` that would make a new folder that is closed, or the open folder itself, is refused with code 2 before any change. The owner makes the open folder by hand. New folders inside it are fine.
- `ORGTHREAD_ALLOW` is checked first and `ORGTHREAD_READ_ONLY` after, so `ORGTHREAD_READ_ONLY` can still make the open folder read only. The other gates count too: a file that is not text goes there only when `ORGTHREAD_BINARY_ALLOW` holds it, a delete works there only when `ORGTHREAD_DELETE_ALLOW` holds it, and when `ORGTHREAD_MOVE_ALLOW` names folders, a move works there only when it holds it.
- The revert of `orgthread watch` follows the same limits.

The check at the start: an opening rule must lie inside a closing rule, and must not be the same path. It must not be empty, as `!` or `!/`, and must not hold an empty part, `.` or `..`. A closing rule inside an opening rule must not hold an empty part, `.` or `..` either, as `/notes/private/shared//secret` would close nothing. Else every command but `config` stops with code 2, and `orgthread config --check` names the reason, for example:

```
wrong: ORGTHREAD_DENY: !/tasks/a lies inside no closing rule, so it opens nothing. An opening rule must lie inside a closing rule
```

The Dropbox calls use the program `curl`, so it must be on the machine.

## What a login keeps

The remote server keeps its logins in `state/logins.json`, so that they outlive a restart. Only its owner may read that file (mode 600).

| Field | What it holds |
|---|---|
| `owner` | A hash that ties the file to this address and this password |
| `clients` | The id of each client that registered, at most 100 |
| `access` | The SHA-256 of each live access token, its client, and when it ends |
| `refresh` | The SHA-256 of each live refresh token, its client, and when it ends |

An access token lasts 1 hour. A refresh token lasts 30 days and works once, as each refresh gives a new pair.

The file holds no raw token, no password and no text of a note. A login code lasts 60 seconds and lives in memory only.

To end every login at once, do one of these:

- Stop the server, delete the file, and start it again.
- Change the password.
- Change the public address.

With a file that is missing, broken or made for another address or password, chats log in again. Nothing else breaks. If the file cannot be saved, the server removes it, so that a used token can never come back after a restart.

An older version kept an access token as a plain number, with no client. Such a file is still read, so nobody has to log in again. A token in that form shows the client `?` in the sign-in log until its next renewal, at most 1 hour later.

### The sign-in log

The remote server writes one line for each step of a login and for each call. The lines go into one file per month, such as `state/door-2026-11.log`, in the folder of the write log (`ORGTHREAD_LOG`). The month is the month in UTC. Only the owner may read a file (mode 600). Only `serve --http` writes these files. A device door, the local door and a download or upload link write none.

A line has six fields with a tab between them, and a dash for an empty field: the time in UTC, the word, the client, the detail, the exit code, and the time the call took in milliseconds.

```text
2026-11-23 12:14:58Z	renewed	3f9a1c2e	-	-	-
2026-11-23 12:15:02Z	call	3f9a1c2e	read	0	140
2026-11-23 12:15:40Z	call	3f9a1c2e	patch	4	31200
2026-11-23 12:16:05Z	no-token	-	-	-	-
2026-11-23 12:16:06Z	renew-refused	3f9a1c2e	used-or-unknown	-	-
2026-11-23 12:20:00Z	wrong-password	3f9a1c2e	-	-	-
2026-12-01 00:00:03Z	deleted-old	-	door-2025-11.log	-	-
```

| Word | When | Detail |
|---|---|---|
| `registered` | A chat app named itself and got a client id | |
| `signed-in` | The password was right, or a login code gave the first tokens | `password` or `code` |
| `wrong-password` | The password was wrong | |
| `lock-started` | The fifth wrong password in 15 minutes locked the login | |
| `still-locked` | A password came in while the login was locked | |
| `unknown-client` | The login page was asked for by a client the server does not know | |
| `bad-request` | Any other refused request of a client id, the login page or the token door | `redirect-uri`, `response-type`, `pkce`, `resource` or `grant-type` |
| `code-refused` | A login code gave no tokens | `used-or-unknown`, `expired` or `mismatch` |
| `renewed` | A refresh token gave a new pair of tokens | |
| `renew-refused` | A refresh token gave nothing | `used-or-unknown`, `expired` or `other-client` |
| `no-token` | A call came with no access token | |
| `bad-token` | A call came with an access token that is not live | |
| `call` | A call with a live access token got its answer | the tool, or the method, such as `initialize` |
| `deleted-old` | The server deleted a month file older than 12 months | the file name |
| `not-deleted` | A month file older than 12 months could not be deleted, or is not a plain file | the file name |
| `skipped` | Refused lines were left out in the hour before | how many |

The client is the first 8 signs of the client id. A client id from a request keeps only the signs `0` to `9` and `a` to `f`, and shows `?` when none is left. A refresh token that is past its time is dropped when the server starts and when it makes a new pair, so it then shows `used-or-unknown`, not `expired`.

A `call` line of a tool shows its exit code: `0` when it worked, the exit code of the command when it was refused, or the code of the protocol, such as `-32602`, for a call that was wrong. A dash means there is no code, for example when the command could not start. A call of another method has a dash for the exit code. A call that is not a POST names its HTTP method, such as `GET`, and has a dash for the time. A tool or method that the server does not know shows as `?`.

A line never holds a token, a refresh token, a password, a login code, the hash of any of them, the secret path, a file path or a text of a note.

The server keeps 12 months. When it starts, and at the first line of a new month, it deletes each plain file named `door-YYYY-MM.log` in that folder whose month lies more than 12 months back. On 1 December 2026 it deletes `door-2025-11.log` and keeps `door-2025-12.log`. It deletes no other file, and never a link or a folder.

A stranger can cause many refused lines. So the server writes at most 600 refused lines per clock hour. A `skipped` line at the start of the next hour says how many it left out. The lines of `registered`, `signed-in`, `lock-started`, `renewed`, `call` and of the delete always go in.

When a line cannot be written, for example on a full disk, the request still gets its answer. The server then writes one line to standard error, which is the journal of the service, at most once a minute.

To see the last lines:

```bash
tail -n 20 state/door-2026-11.log
```
