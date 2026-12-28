# decision-collections Specification

## Purpose

Portable Markdown decisions, lifecycle graphs and human/AI discovery.
## Requirements
### Requirement: Portable standalone records
The system SHALL create and read human-readable Markdown decisions with stable time-aware identity, title, date, lifecycle, optional tags, explicit relationships and unrestricted reasoning. Metadata SHALL remain authoritative after a file rename. Creation SHALL NOT overwrite existing files.

#### Scenario: Rename and reread
- **WHEN** a generated decision file is renamed
- **THEN** its ID and relationships SHALL resolve without path-dependent migration

### Requirement: Deterministic collection graph
The system SHALL rebuild the graph entirely from Markdown and return deterministic nodes, edges and diagnostics. Validation SHALL identify malformed records, duplicate identities, missing references, self-references, ambiguous replacements, inconsistent lifecycle states and supersession cycles.

#### Scenario: Invalid replacement chain
- **WHEN** records form a supersession cycle or a superseded record has no replacement
- **THEN** validation SHALL return machine-readable findings and a nonzero exit code

### Requirement: Human and machine workflows
The CLI SHALL provide create, show, list, search, filters, relationships, chain, validate, rebuild and context commands with human-readable and versioned JSON output. Tags SHALL support exact case-insensitive filtering independently of full-text queries and lifecycle.

#### Scenario: Discover and follow decisions
- **WHEN** a caller filters by tags and status, then follows a matching record's replacement chain
- **THEN** results SHALL preserve stable IDs, metadata, source paths and typed relationships

#### Scenario: History of the current decision
- **WHEN** a caller follows the chain of a decision that replaced others
- **THEN** `predecessors` SHALL list every record it replaced, directly or indirectly, oldest first
- **AND** `chain` and `terminal` SHALL still describe the path to the current replacement

#### Scenario: Shell completions
- **WHEN** a user runs `completions` with bash, zsh or fish
- **THEN** the CLI SHALL print a completion script without requiring a collection

### Requirement: AI context from source evidence
AI context SHALL identify current applicability, historical status, rationale, trade-offs, tags and replacement relationships. Question relevance SHALL use documented deterministic scoring; excerpts and selection limits SHALL be explicit. Only a full ID or a leading prefix of at least 6 characters SHALL score as an ID match. A term without an exact match in a record SHALL match simple English word forms (plural -s/-es, -ed, -ing, final -e, keeping at least 4 letters; words ending in -eed keep their form) word by word, and SHALL score below any exact match of that term.

#### Scenario: Relevant historical decision
- **WHEN** a question matches a superseded decision
- **THEN** context SHALL also identify its replacement chain and current lifecycle states
- **AND** invalid collections SHALL fail instead of emitting misleading authoritative context

#### Scenario: Word form in a question
- **WHEN** a question contains "caching" and one record says "cache" while another says "caching"
- **THEN** context SHALL return both, with the record that says "caching" first

#### Scenario: Short word inside an ID
- **WHEN** a question term shorter than a 6-character prefix occurs only inside a record's ID
- **THEN** that record SHALL NOT match

### Requirement: Local visual decision dashboard
The CLI SHALL offer a read-only loopback web dashboard generated from the current Markdown collection, with search, lifecycle/tag filtering, relationship graph navigation and full record details. Browser content SHALL treat record data as untrusted text and expose collection findings clearly. The dashboard SHALL name the project the collection belongs to in its heading and page title, so that two dashboards can be told apart. Outside a Git repository, a folder that is not called `decisions`, `adr` or `adrs` SHALL give the dashboard its own name.

The server SHALL answer only requests with exactly one Host header that names its loopback address and port, and an Origin header SHALL match that host. A client that reads slowly SHALL NOT block other requests.

#### Scenario: Refresh after a Markdown change
- **WHEN** a user edits a decision in the selected directory and refreshes the dashboard
- **THEN** the dashboard SHALL show the updated graph without a database or persistent index

#### Scenario: Invalid collection
- **WHEN** a collection contains an invalid record or relationship
- **THEN** the dashboard SHALL display diagnostics and mark the graph invalid rather than implying current policy is authoritative
- **AND** it SHALL state how many files could not be read and are not shown, and give each finding's explanation with its line breaks and its repair hint

#### Scenario: Reading during a change
- **WHEN** another file changes while a record is open
- **THEN** the dashboard SHALL keep the reader's scroll position and keyboard focus
- **AND** a late answer SHALL NOT replace newer content

#### Scenario: Record disappears while it opens
- **WHEN** a user opens a record and its file or the whole folder is gone before the text arrives
- **THEN** the page SHALL say so and read the collection again
- **AND** an open record SHALL load once its file is back

#### Scenario: Stopped server
- **WHEN** the dashboard command has stopped
- **THEN** the page SHALL say that the dashboard is not responding and that it shows the last version it read

#### Scenario: Empty collection
- **WHEN** a collection has no records
- **THEN** the page SHALL show a command that creates the first one in this collection
- **AND** the command SHALL work from the terminal where the dashboard was started, also for a folder that starts with a dash

### Requirement: Self-describing AI workflow
The CLI SHALL provide human and versioned JSON guidance without requiring a collection, including commands, metadata, examples, lifecycle semantics and decision writing style.

#### Scenario: Agent onboarding
- **WHEN** an AI calls guide before any decisions directory exists
- **THEN** it SHALL receive sufficient instructions to discover, propose, write and validate a decision without inventing acceptance or evidence

### Requirement: Explained relationship suggestions
The CLI SHALL suggest potentially related decisions deterministically with observable reasons, lifecycle and source identity. Suggestions SHALL exclude the input record and existing direct relationships, and SHALL NOT mutate Markdown or create graph edges.

#### Scenario: Topical overlap
- **WHEN** two unlinked records share meaningful tags or words
- **THEN** suggest SHALL expose the overlap and score as an advisory candidate rather than a confirmed relationship

### Requirement: Graph-first exploration
The dashboard SHALL open in graph view and retain a records view. Pointer hover and keyboard focus SHALL distinguish the highlighted decision, its direct neighbors and connecting edges. Selecting a decision SHALL show its immediate neighborhood with named relationship directions and access to full reasoning. Context outside current filters SHALL be labeled, and clearing selection SHALL restore the filtered overview at its earlier scroll position and focus the decision the user came from. Isolated decisions SHALL have an explicit empty connection state.

The map SHALL lay out each connected group separately, with replacements above what they replaced, and list unconnected decisions below. Connecting lines SHALL NOT run behind unrelated decisions. Narrow screens SHALL use a single column. The selected decision SHALL be visible at the top of its neighborhood. Large collections SHALL show a bounded number of decisions with a control to show more; a selected decision and its neighbors SHALL always be reachable. When the overview has no room for the decision the user came from, it SHALL show that decision's group first instead of growing. Filtering and resizing SHALL keep keyboard focus.

#### Scenario: Explore a filtered decision
- **WHEN** a user selects a decision whose direct neighbor does not match the current filters
- **THEN** the neighborhood SHALL include that neighbor as context and label it as outside the filters
- **AND** the user SHALL be able to navigate the relationship, read full reasoning and return to the filtered overview

### Requirement: Dashboard addresses
Every map selection, opened record and view change SHALL be one browser history step with its own address. Back and Forward SHALL undo and repeat these steps in order. Closing a record SHALL return to the view below it and SHALL NOT open another record. An address that names a missing record SHALL produce a visible message.

#### Scenario: Close a record and go back
- **WHEN** a user opens a record, follows a link to a second one, closes it and presses Back
- **THEN** closing SHALL show the view below the records
- **AND** Back SHALL reopen the second record

#### Scenario: Missing record
- **WHEN** a user opens an address with an ID that is not in the collection
- **THEN** the page SHALL say that the collection has no record with this ID and that its file may be missing or unreadable

### Requirement: Dashboard appearance
The dashboard SHALL support light, dark and system appearance, use system preference initially, and remember explicit choices when browser storage is available. Controls, records, graph connections, validation findings and full record details SHALL remain readable and keyboard accessible in both themes, with text contrast of at least WCAG AA. The first paint SHALL already use the chosen theme. Printing SHALL produce the complete open record without navigation, controls or page messages. A warning inside the record SHALL stay.

#### Scenario: Remember dark appearance
- **WHEN** a user chooses dark appearance and reloads the page with browser storage available
- **THEN** the dashboard SHALL retain dark appearance
- **AND** choosing system appearance SHALL follow subsequent operating-system appearance changes

### Requirement: Read reasoning alongside connections
Selecting a graph decision SHALL immediately display its full Markdown body, title, lifecycle, date and source path in a reading pane without opening a modal. The graph SHALL remain available for navigation. Selecting another decision SHALL update the reader and its neighborhood together. The reader SHALL render CommonMark with tables, strikethrough and task lists. Raw HTML SHALL appear as text. Only http, https and mailto addresses SHALL become external links; a link to the file name of another record in the collection SHALL open that record, and other targets SHALL appear as text. Images SHALL appear as labelled links. The reader SHALL expose invalid-collection warnings and adapt to narrow screens without hiding content behind an additional action.

#### Scenario: Follow a connection while reading
- **WHEN** a user selects a graph decision and then one of its neighbors
- **THEN** the visible full reasoning and graph neighborhood SHALL both belong to the newly selected decision
- **AND** the user SHALL be able to read the content and continue navigating without opening or dismissing a dialog

### Requirement: Concise human and agent authoring
The CLI SHALL generate concise proposed records with a short title, one decision, its reasons and consequences. JSON creation SHALL accept a documented strict input object from a file or stdin, generate identity/date defaults, reject invalid input without writing a record and return the created identity and path. An explicit editor option SHALL use VISUAL or EDITOR, stage the draft before publication and retain a recoverable draft on failure. A prompt command SHALL return copyable authoring instructions, with commands that name a selected non-default collection, without a collection, network access or file creation.

Creation SHALL accept only the statuses proposed, accepted, rejected and deprecated, and SHALL offer only those. Invalid input for a new record SHALL exit 2 with `invalid_input` and a hint naming the correction; problems in the existing collection SHALL exit 1. Editor authoring SHALL preserve TOML comments and format metadata like fmt.

#### Scenario: Agent creates a decision
- **WHEN** an agent submits valid JSON using the guide's input contract
- **THEN** creation SHALL publish a formatted proposed record and return versioned JSON with its identity and path
- **AND** unknown fields or missing required content SHALL produce actionable errors without a published record

#### Scenario: Editor fails
- **WHEN** the editor exits unsuccessfully or saves invalid metadata
- **THEN** the CLI SHALL retain the staged draft, report its recovery path and leave the collection unchanged
- **AND** the retained draft SHALL NOT count as a record, even when the temporary directory is the collection

#### Scenario: Unknown status
- **WHEN** a caller asks for a new record with a status that does not exist, with `--status` or in JSON
- **THEN** creation SHALL fail with `invalid_input`, exit 2 and offer only the four creation statuses

#### Scenario: Superseded creation
- **WHEN** a caller asks for a new record with status superseded
- **THEN** creation SHALL fail with `invalid_input`, write nothing and explain how to record a replacement

### Requirement: Conservative explicit formatting
The CLI SHALL offer fmt and fmt --check for deterministic metadata ordering and spacing. Formatting SHALL preserve comments, record identity, lifecycle, relationships and Markdown body bytes. Check-only mode SHALL perform no writes and report files needing formatting with a nonzero exit status. A second formatting pass SHALL make no changes. Invalid collections SHALL be rejected before writes; replacement SHALL be atomic per file and preserve the file mode and, on macOS, access control lists and extended attributes. A record that is read-only or whose access rules deny writing SHALL stop the command before the first write. No multi-file transaction is promised.

#### Scenario: Format and check
- **WHEN** a valid record with irregular metadata spacing is formatted
- **THEN** its Markdown body and metadata values SHALL remain unchanged and a subsequent check SHALL pass

#### Scenario: Read-only record
- **WHEN** one of several records that need formatting is read-only
- **THEN** `fmt` SHALL name it, exit 1 and change no record

### Requirement: Actionable diagnostics
Validation SHALL report deterministic findings with the affected file, stable code, explanation and repair hint in both human and JSON output. Errors SHALL give enough context to choose the next action without exposing source bodies as instructions. Validation SHALL not infer decision acceptance, require verbose prose or mutate records. It SHALL return a separate `warnings` array for records that still contain template text, without changing validity or the exit code.

#### Scenario: Broken relationship
- **WHEN** validation finds an unresolved target or inconsistent replacement lifecycle
- **THEN** output SHALL identify the affected records and suggest the relevant reference or status correction
- **AND** a status finding SHALL name the file whose status is wrong and mention the replacing record

#### Scenario: Replacement cycle
- **WHEN** records replace each other in a cycle that also replaced older records
- **THEN** the finding SHALL name a file in the cycle, list every member, and list downstream records separately

### Requirement: Agent skill installation
The CLI SHALL provide an `init` command that installs a bundled Agent Skills
`SKILL.md` for consulting and recording decisions at `.agents/skills/vrdx/`,
links it for Claude Code at `.claude/skills/vrdx`, and maintains one marked block
in `AGENTS.md` that names the collection directory. The command SHALL be
idempotent, report a per-path status, support a dry run that writes nothing,
preserve all content outside the managed block, and abort without writing when a
managed path conflicts with an unrelated file.

`init` SHALL check every managed path before its first write. It SHALL replace
only files vrdx wrote, including locally edited copies: a `SKILL.md` whose closed
front matter starts with `name: vrdx` and has a `vrdx-skill` key as the first entry
of `metadata`, and an `onboarding.md` that
starts with the `<!-- vrdx:onboarding -->` line or with the title and opening
words of the guide in 0.4.0 to 0.4.4. When it is unsure whether content belongs
to the user, it SHALL report a conflict and change nothing.

`init` SHALL refuse parent folders that resolve outside the project, and links
that would not lead to the installed skill. A correct Claude link whose target
does not exist yet SHALL be accepted. It SHALL replace files atomically with the
same metadata kept as for `fmt`, and refuse when a file is read-only or changed
since it was read. It SHALL refuse a folder that does not accept new files before
the first write; a dry run SHALL check at least the permission bits. If a write
still fails, the error SHALL name the path and say that running `init` again
continues. Conflicts SHALL use the `conflict` code, exit with 3 and explain how
to clear the path.

Without an explicit `--dir`, `init` SHALL keep the collection folder an existing
block names and say so. It SHALL refuse a collection path that is not a folder,
and one that is or would contain a managed Markdown file in the finished layout,
ignoring letter case. Commands it writes SHALL work when copied, also for a
folder that starts with a dash.

It SHALL report recognised existing ADR directories and a collection directory whose Markdown is not vrdx records as onboarding hints without modifying them, and the installed skill SHALL describe how to import such sources as a baseline without inventing dates, statuses or reasons.

#### Scenario: Fresh project
- **WHEN** `init` runs in a directory without agent configuration
- **THEN** the skill file, the symlink and `AGENTS.md` with the managed block SHALL exist and be reported as created
- **AND** a second run SHALL report every path unchanged

#### Scenario: Existing AGENTS.md
- **WHEN** `init` runs where `AGENTS.md` already has content or an older managed block
- **THEN** only the marked block SHALL change and every other byte SHALL be preserved
- **AND** the block SHALL use the line endings most of the file uses

#### Scenario: Markers in code or prose
- **WHEN** marker text appears inside a line of prose or in a fenced code block
- **THEN** `init` SHALL NOT treat it as the managed block
- **AND** unmatched, repeated or indented marker lines, markers inside other HTML, and a code block or HTML that is never closed SHALL be a conflict before any write
- **AND** text between the markers that does not name the skill file, as every released block does, SHALL be a conflict too
- **AND** a byte order mark SHALL be kept and SHALL NOT change what counts as code

#### Scenario: Failed write
- **WHEN** replacing an existing file fails, for example because the disk is full
- **THEN** the existing file SHALL keep its complete previous content

#### Scenario: Folder without write access
- **WHEN** `.claude` is read-only and the Claude link is missing
- **THEN** `init` and `init --dry-run` SHALL report a conflict that names `.claude` and SHALL write nothing

#### Scenario: Unrelated file or folder in the way
- **WHEN** a skill path holds a file vrdx did not write, or a parent folder is a symlink leading outside the project
- **THEN** `init` SHALL report a conflict and change nothing inside or outside the project

#### Scenario: Rerun after choosing a folder
- **WHEN** `init --dir docs/decisions` was run earlier and `init` runs without `--dir`
- **THEN** the block SHALL keep naming `docs/decisions` and the output SHALL say that the folder was kept

#### Scenario: Skill triggers at the right time
- **WHEN** an agent with the installed skill faces a consequential technical choice
- **THEN** the skill SHALL direct it to consult existing records first and to record the agreed choice with `new --from-json`, defaulting to proposed
- **AND** the skill SHALL exclude routine edits, bug fixes and progress notes

#### Scenario: Skill steps are executable
- **WHEN** an agent follows the bundled steps to replace a decision or import a legacy ADR folder with a superseded record
- **THEN** the collection SHALL be valid at the end and the original ADR files SHALL be unchanged
- **AND** an imported record with the name of an existing one SHALL stop the import before any file moves

#### Scenario: Existing ADR folder
- **WHEN** `init` runs in a project with `docs/adr` or Markdown in the collection directory that is not a vrdx record
- **THEN** the output SHALL name those sources as onboarding candidates and SHALL leave them unchanged

