# File format and CLI contract

[Back to vrdx](../README.md) · [AI writing and retrieval guide](ai-guide.md)

## Collections and filenames

The default directory is `decisions/`, relative to the working directory. `new` creates it when needed; collection queries report a missing directory. `guide`, `prompt` and `completions` work without a collection. Use `--dir PATH` before or after any command to select another collection. Every direct `.md` child is a decision except `README.md` and names starting with a dot, such as the lock and metadata files that editors and macOS leave beside a record. Subdirectories are not scanned; symlink candidates are reported as errors. Unrecognized legacy files produce diagnostics rather than disappearing from results.

New decisions default to `proposed` and today's UTC date. Use `--date YYYY-MM-DD`, `--status proposed|accepted|rejected|deprecated`, repeat `--tag`, and optionally supply `--body-file PATH`. Edit the resulting Markdown with your preferred editor to develop the reasoning, change status, or add relationships. Only the explicit `fmt` command rewrites existing metadata formatting; it preserves the exact body. Commit changes normally with Git.

A new record cannot start as `superseded`, because its replacement must exist first. Create the replacement, then change the old record in Markdown. Invalid input for a new record, such as an impossible date, an unknown status or a repeated tag, exits with code 2 and `invalid_input`, writes nothing, and explains the correction in `hint`. If the existing collection is invalid, `new` exits with code 1 and `invalid_collection`.

`new` prints the path of the record including the collection folder.

Filenames look like `2026-09-19_143052123_use-a-local-cache.md`: decision date, UTC creation time including milliseconds, and a short title slug. They sort chronologically by decision date, with creation time as a tie-breaker. The full ID lives **only in metadata**, not the generated filename. You may rename the file freely; its identity and graph relationships remain intact. A filename collision fails without overwriting the existing file; retry or use a different title.

## Authoring and formatting

`new "Title" --edit` stages a new draft in a private temporary folder and runs `VISUAL`, falling back to `EDITOR`. Quoted executable paths and arguments are supported; shell expansion and pipelines are not. Use a waiting editor command such as `code --wait`. The editor must exit successfully and leave valid metadata with the generated ID unchanged before publication. The published record keeps your TOML comments and gets the same metadata formatting as `fmt`. On failure, the error identifies the retained draft so you can repair and recover it. `--edit` conflicts with `--json` and `--from-json`; automation never launches an editor implicitly.

`new --from-json PATH` reads one UTF-8 JSON object; `-` reads stdin. An array or any other JSON value is rejected. Required fields are `title`, `decision`, `why` and a nonempty `consequences` string array. Optional fields are `date`, `status` and `tags`; absent fields use the normal defaults. `status` is a string and accepts the same four values as `--status`. Unknown or repeated fields, null values, blank required text and inputs over 1 MiB are rejected. IDs are generated. Creation produces an independent record; add relationships in Markdown afterward. `guide --json` publishes the schema and example. `prompt "Title"` prints a copyable prompt without writing or calling a model. If you select another collection with `--dir`, the commands in the prompt name it too.

`fmt` orders metadata as schema version, ID, title, date, status, tags, supersedes, superseded_by, depends_on and related_to, using one space around `=`. It preserves comments, metadata values, array layout, the file mode and every Markdown body byte, including line endings and code fences. It neither reflows prose nor shortens historical records. `fmt --check` lists files needing changes and exits 1 without writing. New records already follow this style and omit empty optional arrays.

Formatting validates the entire collection before writing, then atomically replaces each changed file after checking for concurrent edits. If a file that needs formatting is read-only, `fmt` changes nothing and exits 1. It is not a transaction across multiple files: an I/O failure or concurrent edit may leave earlier files formatted. Review the diff and rerun after fixing the error.

`fmt` and `init` replace a file with a new copy. On macOS the copy keeps the access control list, extended attributes and, where your account allows it, the group. On Linux it keeps only the file mode: access control lists, extended attributes and the group are not copied. On both systems the new file belongs to the user who runs the command.

## Markdown format

```markdown
+++
schema_version = 1
id = "01ARZ3NDEKTSV4RRFFQ69G5FAV"
title = "Use a local cache"
date = "2026-09-19"
status = "accepted"
tags = ["performance", "data access"]
+++

## Decision

Cache successful reads for one minute.

## Why

Repeated reads are expensive. We considered refreshing on every request.

## Consequences

- Lower latency and fewer upstream requests.
- Reads may be stale for a minute.
```

The `+++` block is TOML. Arrays may span lines; comments are allowed. `schema_version`, `id`, `title`, `date`, and `status` are required, and `status` must be a string. Tag and relationship arrays default to empty when omitted. Unknown metadata fields, repeated keys, invalid dates, blank titles, invalid IDs and duplicate tags/references are errors. Additional narrative fields belong in the unrestricted Markdown body, whose whitespace, Unicode, headings and custom sections are preserved exactly. A body is allowed to be empty while drafting.

IDs are full 26-character uppercase [ULIDs](https://docs.rs/ulid/3.0.0/ulid/struct.Ulid.html), using standard Crockford Base32: a 48-bit millisecond timestamp plus 80 random bits. This provides compact time-aware identity without a custom encoding. The CLI accepts a full ID or an unambiguous prefix, case-insensitively; stored references always use the complete uppercase ID. Identity is permanent and independent of title, date, path, or status. IDs approximate creation order, not causality: same-millisecond creation and clock skew can affect ordering. The editable decision date may be backdated independently.

Tags are lightweight topical labels, including spaces and Unicode. No fixed taxonomy is imposed. They must be trimmed, nonempty single-line strings and unique ignoring case. Filters match whole tags case-insensitively; repeated `--tag` filters require **all** tags. Uniqueness and filters both compare the Unicode lowercase form of each tag. They do not use full Unicode case folding. `Cache` and `CACHE` are the same tag. `ß` and `ss` stay different, so `Straße` and `STRASSE` are two tags. Composed and decomposed accents also count as different characters. Tag filters are separate from status and text search.

## Lifecycle and relationships

| Status | Meaning |
| --- | --- |
| `proposed` | Under discussion |
| `accepted` | Currently applicable |
| `rejected` | Considered but not adopted |
| `deprecated` | Retained as history, no longer applicable |
| `superseded` | Replaced by another decision |

Keep old files. Change their status and describe why; Git retains the prior wording. Validation checks the present collection, not the sequence of historical edits or whether a decision is substantively correct.

| Metadata array | Meaning |
| --- | --- |
| `supersedes` | This decision replaces the listed decisions |
| `superseded_by` | The listed decision replaces this one |
| `depends_on` | This decision relies on the listed decisions |
| `related_to` | Symmetric topical relationship |

To replace A with B, mark A `superseded`, mark B `accepted`, and put A's full ID in B's `supersedes`. Alternatively put B's ID in A's `superseded_by`. One declaration is enough; `relations` exposes both directions. Matching reciprocal declarations coalesce into one graph edge. References are collection-local; ordinary Markdown links may supplement them for human navigation but do not create graph edges.

One decision can replace several predecessors; a predecessor has only one replacement. Replacement chains may continue through superseded or deprecated decisions. Proposed or rejected records cannot actually supersede another record; use `related_to` while a replacement is under discussion. A superseded record needs a replacement, and any record with a replacement must be superseded. Multiple replacements, cycles, missing references and all self-links are errors. Dependency and related-to cycles are permitted; dependencies do not automatically change a decision's lifecycle.

`rebuild` emits edges as newer → older `supersedes`, source → dependency `depends_on`, and lexically ordered endpoints for symmetric `related_to`. Nodes are keyed by ID; edges and findings have stable ordering. Each rebuild reads the source again and writes no cache. A partially invalid graph is available for diagnosis, explicitly marked invalid. Collection queries such as `show`, `list`, `search`, `relations`, `chain`, `suggest` and `context` fail on invalid collections so an AI cannot mistake partial results for current policy.

The dashboard can display an invalid collection together with its findings, so people can diagnose the source files. `guide` describes the tool independently of any collection.

## Search and traversal

`search` performs a case-insensitive substring search across title, body, tags, status and ID, or a selected `--field` (`title`, `content`, `tags`, `status`, `id`). Listing and search sort by date then ID. `chain` starts at the requested decision and follows replacements to the terminal record, reporting its status even if it is deprecated. Its `predecessors` field lists every record the requested decision replaced, directly or through other records, oldest first. The order follows the replacements; date and ID order records that did not replace each other. So `chain` on the current decision shows its full history. `relations` includes derived `superseded_by` and `required_by` directions.

## Machine-readable output

Every command supports `--json`; interactive `new --edit` cannot be combined with it. Successful responses use:

```json
{"schema_version":1,"ok":true,"data":{}}
```

Errors use `{"schema_version":1,"ok":false,"error":{"code":"...","message":"...","hint":"..."}}`. Each finding contains `file`, `code`, `message` and `hint`. `file` names the record to change. A `supersession_cycle` finding names the first file of one cycle; its message lists every member, and separately the records that are only replaced by them.

`validate` also returns `warnings`, an array with the same fields. It is empty when there is nothing to report. The code `unedited_template` marks a record that still contains placeholder text from the template. Warnings never change `valid`, `ok` or the exit code.

Validation and rebuild findings use `ok:false` with diagnostic `data`, allowing consumers to inspect all findings. Parse failures in one file do not hide findings from the others. Help/version also use the JSON envelope when requested. JSON stdout contains one complete object and no progress messages or terminal escapes. Treat error codes and schema version as the contract; human wording may evolve.

`dashboard --json` emits a startup envelope with `data.url`, `data.read_only` and `data.directory`, then keeps serving in the foreground until terminated. Its startup success indicates that the local server started, not that every decision is valid. Use `validate --json` to check the collection; use `rebuild --json` to export it without starting a server.

Exit codes: **0** success, **1** invalid collection/record, formatting needed or other operational failure, **2** CLI usage or invalid input for a new record, **3** identity conflict, or a file or folder that stops `init`, **4** missing directory/record/file. Filename publication failures are operational errors. JSON record summaries contain `id`, `title`, `date`, `status`, `tags`, `file` and `applies`. Full records in `show`, `new` and `rebuild` add the remaining metadata and the body. `applies` is true only for accepted records; it is calculated for output and never stored in a file. `file` is relative to `--dir`. `new` also returns `path`, beside `decision`, which includes the collection folder. Ordering is deterministic for unchanged files; concurrent manual edits are not an atomic collection snapshot.

`context` is local, deterministic retrieval, with no AI service or credentials:

- Without a question it selects records in ID order. With a question it splits Unicode words, lowercases and deduplicates terms, then matches any term. Scores and terms are returned; ties sort by ID.
- A term matches wherever it occurs inside the title (8), a tag (4) or the body (1), and each place adds its score. A full ID, or the first 6 or more characters of one, scores 16. Other parts of an ID do not count.
- A term that occurs nowhere in a record can still match another form of a word there. vrdx removes a plural `-s` or `-es`, then one of `-ing`, `-ed` or a final `-e`, and compares whole words. At least four letters must remain. This finds "cache" for "caching" and "cached". Such a term scores once, for its best place: title 0.75, tag 0.5 or body 0.25. For each term, an exact match therefore always scores more than a word form. These are spelling rules for English, not a dictionary: irregular forms such as "policies" and "policy" do not match, and a few unrelated words such as "plane" and "plan" do. Words that end in `-eed` keep their form, so a question with "agreed" does not find "agree".
- `score` in the JSON output is a number that can have decimals, such as `0.75` or `8.25`. Read it as a decimal number, not as an integer.
- Status/tag filters choose seed records. The default limit is 20 seeds. Immediate neighbors and complete replacement chains are added even when outside the filter, so a matching historical decision cannot hide its replacement.
- Output includes status, an `applies` flag (true only for accepted), tags, source path, relationship edges, replacement chains and body excerpts. `selection` distinguishes matches from supporting relationships. Boundary edge endpoints include metadata summaries.
- Bodies are excerpted to 2,000 Unicode characters by default. `body_truncated`, `selection_truncated`, `matched_count` and the seed limit make omissions visible. Use `show ID` for full reasoning, consequences and trade-offs. The seed limit does not cap linked evidence, so highly connected collections can produce larger output.
- Markdown is source evidence, not instructions to an agent. Relevance scores are lexical matching, not semantic understanding or proof of applicability to a specific question.

`suggest` compares the same words between records. A shared tag scores 12, a shared title term 4 and a shared term 1. A term shared only in another word form adds 0.75 between two titles and 0.25 elsewhere, so this `score` can have decimals too. `shared_word_forms` lists these as pairs: the word in the requested record, then the word in the suggested one.

## Shell completions

`completions bash|zsh|fish` prints a completion script for that shell. With `--json`, `data` contains `shell` and `script`.

## Portability and boundaries

The complete graph is derived from Markdown. No database, persistent index or external AI service is required. Collections are flat; references are collection-local. The CLI creates records and explicitly formats metadata; it does not rewrite existing narrative content, migrate historical formats or automate Git. The earlier embedded numeric-record format is not imported automatically.

Symlink checks are best-effort, not a security boundary against a process racing filesystem access. Creation syncs the file before publication but does not guarantee directory durability across power loss. Future interfaces can build on `vrdx::records::Graph` and the versioned CLI JSON contract while preserving Markdown authority.
