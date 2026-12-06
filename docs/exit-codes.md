# Exit codes

Each command ends with an exit code. 0 means done. Every other code names one kind of refusal or failure, and the message on the error output says more. The codes are the same on the command line and in the MCP tools.

## The codes

| Code | Meaning | Given by | What to do |
|---|---|---|---|
| 0 | Done. For `write`, `patch` and `upload`: written, logged, and the lock is free again. For `delete`: deleted and logged, or with `--check`, all rules hold. For `copy`: copied, checked and logged. For `move`: moved, checked and logged. For `search`: searched and logged, also with no hits, when the answer is `no hits in` and the folder | All commands and tools | Nothing |
| 1 | Failed, and the file is unchanged. For example, the storage gave an error, the note of a read could not be kept, or the output could not be handed over. For `copy`: nothing was copied, or Dropbox gave no answer and the look after it found no copy, or something else at the new name that stays. For `move`: nothing moved, or Dropbox gave no answer and a look found the file still at its old name | All commands and tools, but not `password-hash` and the `version` tool | Read the reason. Try again when the cause is gone |
| 2 | Wrong use, or not allowed. For example: an unknown command or option, a missing setting, a wrong value of a setting, which stops every command at its start but `config`, `--help` and `--version`, a path outside the root, a path that is closed or read only for this door, a text that is empty, not UTF-8 or holds a NUL sign, a file over the size limit, a file that is not text outside the folders of `ORGTHREAD_BINARY_ALLOW`, a delete outside the folders of `ORGTHREAD_DELETE_ALLOW` or of a folder, a copy or a move of a folder, a move outside the folders of `ORGTHREAD_MOVE_ALLOW` when it is set, a new folder directly inside a folder of `ORGTHREAD_FIXED_FOLDERS` for `write`, `upload`, `copy` or `move`, an address that `serve --http` may not listen on. For `search`: no text, a text on more than one line, no folder, a file in place of a folder, `--max` outside 1 to 1000, and with Dropbox, a content search of a folder that holds a closed path, or a folder whose zip is above `ORGTHREAD_SEARCH_MB` or too large for Dropbox. For `zip`: no folder, a file in place of a folder, a closed folder, a zip above `ORGTHREAD_ZIP_MB`, or the output is a terminal | All commands and tools, but not the `version` tool | Read the reason, and change the call |
| 3 | Busy: another writer holds the lock of this file. For `copy`: of the new name. For `move`: of the old or the new name | `write`, `patch`, `upload`, `delete`, `copy`, `move` | Try again in a moment |
| 4 | Changed since this name read it. For `patch`: changed during the patch. For `delete`: the file is not the version this name read or `--expect` gave, or no fingerprint is known. Nothing is deleted. For `copy` and `move`: the file is not the version of `--fingerprint`. Nothing is copied or moved | `write`, `patch`, `upload`, `delete`, `copy`, `move` | Read it again and build the change from that text. For `patch`: send the same patch again. For `delete`: read it, look at it, and delete again only if it should still go. For `copy` and `move`: list it again, and copy or move only if this version should go |
| 5 | Exists, and this name has not read it. For `read --to` and `download --to`: the copy exists already. For `copy` and `move`: a file or folder is at the new name, and it stays | `write`, `patch`, `upload`, `read --to`, `download --to`, `copy`, `move` | Read it first with the same name. For `--to` and `copy`: name a new copy. For `move`: choose another new name |
| 6 | Missing: there is no such file or folder, or it is gone since the read | `read`, `download`, `list`, `search`, `zip`, `patch`, `write`, `upload`, `delete`, `copy`, `move`, `fingerprint` | Look for the file. A new file is made with `write`, not with `patch` |
| 7 | The check after the write failed, and the old state is back. For `copy`: the new file differed from the source, and it is removed again, with the log word `removed`. For `move`: the file changed during the move, and it is moved back to its old name, with the log word `moved-back` | `write`, `patch`, `upload`, `copy`, `move` | Read the reason. The file holds what it held before. For `copy`: try again. For `move`: look at the file, and move it again only if this version should go |
| 8 | Written, but a log line failed, also a `made-folder` line of a new folder. For `download`: sent, but the log line failed. For `delete`: deleted, but the log line failed. For `copy`: copied, but the log line failed. For `move`: moved, but the log line failed. For `search`: the hits were given, but the log line failed. For `zip`: the zip was given, but the log line failed | `write`, `patch`, `upload`, `download`, `delete`, `copy`, `move`, `search`, `zip` | The change is done. Look at the log file and its folder |
| 9 | The check after the write failed, and the old state is NOT back. For `delete`: the storage removed the path, but reports other bytes than expected. For `copy`: the new file differs from the source, and it could not be removed, with the log word `not-removed`. For `move`: the move ended in a state that needs a person, for example the file changed during the move and could not go back, with the log word `move-unexpected` | `write`, `patch`, `upload`, `delete`, `copy`, `move` | Look at the file now. Its old version is in the Dropbox history. For `delete`: the message names the rev in Deleted files, or where the file is kept. For `copy`: delete the new file once you looked at it. For `move`: the message names where the file is. Look at both names |
| 10 | Written, but the clean-up did not finish, or another writer may have been at work | `write`, `patch`, `upload`, `delete`, `copy`, `move` | Read the message. If it names another writer, check the file. If not, there is nothing to do: the file is free again within 15 minutes |
| 11 | An edit of a patch does not fit: its old text is not in the file, it occurs more than once with no fitting `line`, two edits overlap, or the new text drops the newline of the old text. Nothing is written | `patch` | Read the message. It names the edit and the lines. Fix the edit and send the patch again. No new read is needed |

So a code other than 0 does not always mean that nothing changed. With 8 and 10, the change is written, the file is deleted, the copy is made, or the file is moved. With 9, the file may be damaged.

The other commands give few codes. `watch` and `serve` give 0, 1 or 2. `device pair` and `device list` give 0, 1 or 2, and `device revoke` gives 0, 1, 2, 6 or 8. `config` gives 0, 1 or 2, and `config --check` gives 0, or 2 when a value is wrong. `fingerprint` gives 0, 1, 2 or 6. `meaning` gives 0, 1 when the embedder or the store failed, 2 for wrong use, a closed folder or when search by meaning is off, 6 for a missing folder, or 8 when the log line failed. `catalog` gives 0, 1 when a file got no vectors or the storage failed, or 2. `catalog --list` and `catalog --file` give 0, also for a file that is not in the catalog, 1 when the store failed, or 2 for wrong use, a closed folder, a folder outside the catalog, or no catalog folder set. `catalog --compare` gives 0 when the two files hold the same rows, 4 when they differ, or 1, 2 or 6. `password-hash` gives 0 or 2. `--help` and `--version` give 0.

## Several files or folders

A `list` with several folders goes on after a folder that fails. That folder gets a line with the reason in its own group. The exit code is the code of the first folder that failed.

The `copy` tool takes up to 25 pairs. It runs `copy` for each pair, in order. A pair that fails gets the line `refused, exit code N` and the reason, and the next pairs still run. The pairs that passed stay copied. The answer starts with the code of the first pair that failed.

The `move` tool takes up to 100 pairs, in the same way: it runs `move` for each pair, in order. A pair that fails gets its line, and the next pairs still run. The pairs that passed stay moved. 101 pairs, or a pair with no `from` or `to`, get a JSON-RPC error with the code -32602, and nothing moves.

The `download` and `upload` tools take up to 25 files. They check each file with `download --check` or `upload --check`, and make a link for each file that passes. A file that fails gets the line `refused, exit code N` and the reason. The answer starts with the code of the first file that failed. So these tools give 1, 2 or 6 for a download, and 1, 2 or 5 for an upload. The other codes can come later, when the link is used.

The `zip` tool runs `zip` at once and holds the zip until its link is used. So it gives 1, 2, 6 or 8, and its link only hands over the zip.

## In the MCP tools

A refusal is a tool result with `isError` set to true. Its text starts with `exit code N`, followed by what the command said:

```
exit code 4
orgthread: refused, nothing written. notes/a.md changed since you read it. Read it again and build the change from that text.
```

If the command was stopped before it could end, the text starts with `the command was stopped` and has no code.

A missing field or an unknown tool is no refusal. It gets a JSON-RPC error with the code -32602, and the server goes on.

How each tool is called is in [mcp-api.md](mcp-api.md).

## On the device door

The device door refuses with code 2 what its rules close: a tool other than `list`, `read` and `patch`, a path outside its rules, a path that is not clean, a patch in a read folder, a read or a patch in a folder of `ORGTHREAD_DEVICE_LIST`, and a read above the read cap. The text names the reason, and for the cap the time when reads open again. Its `/pair` answers with an HTTP status: see [device-door.md](device-door.md).

## The answers of a link

A link from the `download`, `upload` or `zip` tool answers with an HTTP status. `curl` shows the text of the answer.

| Status | When |
|---|---|
| 200 | Done. A download gives the bytes. An upload gives the same `written:` line as `write` |
| 404 | No such link, or it was used already. The answer is empty, as for any wrong address |
| 405 | The link is for the other direction, or the method is not `GET` or `PUT` |
| 409 | Refused. The text starts with `exit code N`, with a code from the table above |
| 410 | The link waited more than 5 minutes. Ask the tool for a new one |
| 411 | An upload without a `Content-Length`. `curl -T` gives one |
| 500 | The command could not start, or it was stopped |

A download sends the bytes in chunks. If it fails halfway, the last chunk never comes, so `curl` reports an error instead of a short file.

If `curl` says `CONNECT tunnel failed, response 403`, the request never reached orgthread. The 403 comes from the proxy of the claude.ai sandbox: the host, such as `files.example.com`, is not on the list of allowed websites of claude.ai. See [mcp.md](mcp.md).
