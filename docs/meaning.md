# Search by meaning

`search` finds the letters you type. Search by meaning finds the topic. Ask "how often to water the tomatoes", and it finds the paragraph "Water the tomatoes at dawn, twice a week in summer", also when the question is in German.

It works like a map. Each paragraph of a note gets a point on a map of topics, its vector. A question gets a point on the same map. The answer is the paragraphs whose points lie closest to the question.

```
orgthread meaning "Wie oft soll ich die Tomaten gießen?" --who me --max 2
```

```
1.00  /notes/garden/water.md  # Watering
      Water the tomatoes at dawn, twice a week in summer.
0.45  /notes/kitchen/bread.org  # Dough
      Bread needs flour, water and time.

vectors as of 16:57
```

Each hit gives its score, the path, the heading above the paragraph, and the start of the paragraph. A score near 1 means very close. `--folder <folder>` searches one folder of the catalog only, and `--max <n>` shows up to 50 hits, 10 by default. The remote MCP server gives the same as the tool `meaning`. The tool and its fields are in [mcp-api.md](mcp-api.md).

## Turn it on

It is off by default. Then no text leaves the machine for vectors, and the tool list is the same as without this feature. Two settings turn it on:

```
ORGTHREAD_CATALOG_FOLDER=/notes
ORGTHREAD_EMBED_URL=https://embed.example.com/v1
ORGTHREAD_EMBED_KEY=an invented key
ORGTHREAD_EMBED_MODEL=mistral-embed
```

- `ORGTHREAD_CATALOG_FOLDER` is the folder the catalog covers, from the root.
- `ORGTHREAD_EMBED_URL` is the address of an embedder that speaks the common form: `POST <address>/embeddings`, with a model and a list of texts. Mistral, OpenAI and most local embedders speak it.
- `ORGTHREAD_EMBED_KEY` goes only to that address, in the header `Authorization`. It never goes into a log or an answer.
- `ORGTHREAD_EMBED_MODEL` names the model. The default is `mistral-embed`.

Then start the remote server, `orgthread serve --http <address>`. It builds the catalog and the vectors in the background, and keeps them up to date. Until the first vectors exist, the answer is `no vectors yet`. `orgthread catalog` makes one full refresh by hand.

Every setting is in [settings.md](settings.md).

## What leaves the machine

To make a vector, the embedder needs the text. So each paragraph goes to `ORGTHREAD_EMBED_URL`, with the title of its note and its heading. Each question goes there too. Nothing else leaves the machine, and nothing goes anywhere else.

Only paths that are open to the door get vectors:

- The limits of today: `ORGTHREAD_ALLOW` and `ORGTHREAD_DENY`. A closed path is never read for the catalog.
- `ORGTHREAD_CATALOG_SKIP`: folders or files of the catalog folder, named from it, such as `journal`. They get no row and no vector, and never leave the machine.
- Names that start with a dot, and files that are not `.md` or `.org`.

The limits hold at both ends. Each hit is checked again before it shows, so a path closed today never shows, also while its row is still in the store. And each time the remote server starts, before it answers, it deletes the rows and vectors of every path that is closed now. So after you close a folder with `ORGTHREAD_DENY`, a restart removes it from the store.

The question never goes to the log. The log line `searched-meaning` names the folder, the name of the chat and the number of files in the answer.

## How it stays fresh

The remote server follows the changes while it runs:

- With Dropbox, it asks Dropbox to tell it of changes in the catalog folder, with a long poll. A bookmark in the store says where it left off, so a restart misses nothing.
- After a save, it waits 2 minutes of quiet for that file. A file saved every few seconds while you type costs one refresh, not twenty.
- A paragraph keeps its vector as long as its text stays the same. So an edit of one paragraph of a long note costs one new vector, not all of them.
- Once each night after 03:00, in the time zone of `TZ`, it compares every file with the store. This is the safety net for a change that was missed.
- When the embedder fails, the row of the file stays, and a full compare tries again after 15 minutes.
- With a local folder, there is no long poll. It compares the folder every 30 seconds, and reads only the files whose size or time changed.

Every answer ends with the freshness line, such as `vectors as of 15:42`, with the date when it is not today. It is the time up to which every change is in the vectors.

## A new model

A change of `ORGTHREAD_EMBED_MODEL` builds a second set of vectors beside the first. The first set answers until the second is complete, and the freshness line says so: `vectors as of 15:42, of the model old-model: the vectors of new-model are being built`. Then the second set takes over, and the first is deleted. Vectors of two models are never compared with each other.

## The store

The catalog and the vectors live in one SQLite file, `state/meaning.sqlite` beside the program, or the file of `ORGTHREAD_MEANING_DB`. Its mode is 600. Delete it, and the next start builds it again from the files.

- One row per note: the path, the title, the tags, the date, the time and size, the headings, the links, the summary, and when its vectors were made.
- One vector per piece. A piece is about one paragraph, with the heading above it. Short paragraphs under one heading join up to about 1,200 characters, and a long one is cut at 2,000.
- A search compares the question with every vector of the model, in memory. With 20,000 pieces this reads about 80 MB from the store for each question.

## Show the catalog

The tool `catalog` of the remote server shows the rows of the catalog: for a folder, one line per file; for one file, its full row. It needs only `ORGTHREAD_CATALOG_FOLDER`, not the embedder. The same answers come from the command line, on the server:

```
orgthread catalog --list /notes
```

```
/notes/garden/garden-index.md  2026-12-05 19:30  54 B  Garden
/notes/garden/soil.md  2026-12-05 19:30  56 B  Soil
/notes/garden/water.md  2026-12-05 19:30  110 B  Watering  when and how to water the beds
/notes/kitchen/bread.org  2026-12-05 19:30  58 B  Bread

catalog as of 19:30
```

- `--list <folder>` gives the files below a folder, at every depth, sorted by path: the path, the date of change, the size, the title and the summary. 200 lines by default, `--max <n>` up to 1000. More files give a last line such as `612 more: name a smaller folder`.
- `--file <path>` gives the full row of one file: the title, the tags, the date, the change time, the size, the headings, the links, the summary, and when its vectors were made. A file that is not in the catalog gives one line, the same for every reason: `not in the catalog: only .md and .org files that are open to search are in it; use list or read`.
- Both only read the store. They never write and never ask the storage, so they never start a refresh. The plain `orgthread catalog` is the full refresh.
- Each row is checked again against the limits of today, as for `meaning`.
- The last line, such as `catalog as of 19:30`, is the time of the last finished check of the catalog: a turn of the live loop, a full compare, or `orgthread catalog`. A quiet folder is still fresh. Before the first refresh, the answer is `no catalog yet`.

The tool and its fields are in [mcp-api.md](mcp-api.md).

## The plain copy of the catalog

With `ORGTHREAD_CATALOG_FILE` set, such as `/notes/index/catalog.jsonl`, the catalog is also written as a plain file, one JSON line per note, after each change. It is written with the rules of `write`: the lock, the check after the write, and a log line with the name `orgthread (catalog)`. Its folder must exist.

`ORGTHREAD_CATALOG_SUMMARY`, such as `-index.md`, names the index files. A list line of such a file that links a note below it, such as `- [[soil]]: what the soil needs`, gives that note its summary.

To check the plain copy against another catalog file, such as one made by an older tool, compare the two:

```
orgthread catalog --compare /notes/index/catalog.jsonl /notes/index/other.jsonl
```

It prints one line per note that differs, such as `differs: garden/soil.md: title`, or `only in` and the file. The exit code is 0 when both hold the same rows, and 4 when they differ. The time of the header line does not count.
