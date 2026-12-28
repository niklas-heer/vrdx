//! Standalone Markdown collections. Disk is authoritative; graphs are disposable.

mod ai;
mod authoring;
pub mod cli;
mod dashboard;
mod formatting;
mod http;
mod init;
mod markdown;
mod render;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};
use ulid::Ulid;

/// A stable error code and a human-readable explanation.
#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}
impl Error {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: repair_hint(code),
        }
    }
    /// The same problem, reported as input to correct rather than a stored record.
    pub(crate) const fn into_input(mut self) -> Self {
        self.code = "invalid_input";
        self
    }
    /// Explain why the dashboard could not listen on `port`.
    pub(crate) fn bind(port: u16, error: &std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::AddrInUse {
            let error = Self::new("port_in_use", format!("Port {port} is already in use"));
            if port == 7879 {
                error.with_hint(
                    "Another program uses this port. Try another one: vrdx dashboard --port 7880.",
                )
            } else {
                error
            }
        } else {
            Self::new("io", error.to_string())
        }
    }
    const fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = hint;
        self
    }
    pub(crate) fn exit_code(&self) -> u8 {
        match self.code {
            "usage" | "invalid_input" => 2,
            "conflict" => 3,
            "not_found" => 4,
            _ => 1,
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.message.fmt(f)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::new(
            if error.kind() == std::io::ErrorKind::NotFound {
                "not_found"
            } else {
                "io"
            },
            error.to_string(),
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case", try_from = "String")]
pub enum Status {
    Proposed,
    Accepted,
    Rejected,
    Deprecated,
    Superseded,
}
impl Status {
    /// Statuses a new record can start with. A superseded record needs an existing replacement.
    pub(crate) const CREATION: [Self; 4] = [
        Self::Proposed,
        Self::Accepted,
        Self::Rejected,
        Self::Deprecated,
    ];
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Deprecated => "deprecated",
            Self::Superseded => "superseded",
        }
    }
}
// Reading through a string rejects the map form serde accepts for enums.
impl TryFrom<String> for Status {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        <Self as clap::ValueEnum>::from_str(&value, false).map_err(|_| {
            format!(
                "Unknown status {value}; expected proposed, accepted, rejected, deprecated or superseded"
            )
        })
    }
}
/// Read the status of a new record. `validate_new` explains why superseded is not possible.
fn new_status(value: &str) -> Result<Status, Error> {
    Status::try_from(value.to_owned()).map_err(|_| {
        Error::new("invalid_input", format!("Unknown status: {value}"))
            .with_hint("Use proposed, accepted, rejected or deprecated.")
    })
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub schema_version: u8,
    pub id: String,
    pub title: String,
    pub date: String,
    pub status: Status,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub supersedes: Vec<String>,
    #[serde(default)]
    pub superseded_by: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub related_to: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Decision {
    pub metadata: Metadata,
    pub file: String,
    pub body: String,
}
/// Output only: `applies` is derived from the status and never stored in a file.
impl Serialize for Decision {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Record<'a> {
            #[serde(flatten)]
            metadata: &'a Metadata,
            file: &'a str,
            applies: bool,
            body: &'a str,
        }
        Record {
            metadata: &self.metadata,
            file: &self.file,
            applies: self.applies(),
            body: &self.body,
        }
        .serialize(serializer)
    }
}
impl Decision {
    /// Only accepted decisions currently apply.
    #[must_use]
    pub fn applies(&self) -> bool {
        self.metadata.status == Status::Accepted
    }
    /// Metadata summary shared by list, search, context and relationship output.
    #[must_use]
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({"id":self.metadata.id,"title":self.metadata.title,"date":self.metadata.date,"status":self.metadata.status,"tags":self.metadata.tags,"file":self.file,"applies":self.applies()})
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Supersedes,
    DependsOn,
    RelatedTo,
}
impl Relation {
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Supersedes => "supersedes",
            Self::DependsOn => "depends_on",
            Self::RelatedTo => "related_to",
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub from: String,
    pub relation: Relation,
    pub to: String,
}

#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

fn repair_hint(code: &str) -> &'static str {
    match code {
        "usage" => {
            "Run vrdx COMMAND --help for accepted arguments; vrdx guide --json describes the input contract."
        }
        "invalid_input" => {
            "Use vrdx guide --json for the new_input schema and example. Supply one JSON object, without Markdown fences."
        }
        "invalid_record" => {
            "Fix the named metadata field or TOML location; vrdx guide explains required fields and formats. Preserve the record ID."
        }
        "invalid_collection" => {
            "Run vrdx --dir PATH validate --json, fix each finding in its source file, then retry."
        }
        "not_found" => {
            "Check --dir and the input path or ID. Use vrdx list to discover IDs, or vrdx new TITLE to start a collection."
        }
        "ambiguous_id" => "Use a longer unique prefix or the full ID shown by vrdx list.",
        "conflict" | "duplicate_id" => {
            "Keep the original identity. Remove an accidental duplicate file; create a genuinely new decision with vrdx new."
        }
        "self_reference" => "Remove this record's own ID from its relationship arrays.",
        "missing_reference" => {
            "Correct the relationship target to an existing full ID, restore the missing record, or remove the stale link."
        }
        "invalid_replacement" => {
            "A proposed or rejected decision cannot replace another record. Remove the supersession or set a justified lifecycle after review."
        }
        "status_mismatch" => {
            "Mark the replaced decision superseded, or remove the replacement link if the replacement has not happened."
        }
        "missing_replacement" => {
            "Link exactly one actual replacement using supersedes or superseded_by, or correct this record's status."
        }
        "multiple_replacements" => {
            "Choose one replacement for the old record; use a sequential supersession chain for later replacements."
        }
        "supersession_cycle" => {
            "Remove or correct a supersession edge so replacements move forward without returning to an earlier record."
        }
        "unedited_template" => {
            "Replace the placeholder text with the decision, its reason and its consequences."
        }
        "port_in_use" => {
            "Another program uses this port. Try another one: vrdx dashboard --port 7879."
        }
        "invalid_file" => {
            "Use a regular Markdown file in this flat collection, not a directory or symlink."
        }
        "editor" => {
            "Set VISUAL or EDITOR to an executable with optional arguments (for example code --wait); inspect the retained draft before retrying."
        }
        "concurrent_edit" => {
            "A file changed while vrdx was writing. Review the edits and run the command again; earlier files may already be written."
        }
        _ => {
            "Check the path, permissions and available disk space, then retry. Run vrdx validate after repairing the collection."
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Graph {
    pub decisions: BTreeMap<String, Decision>,
    pub edges: BTreeSet<Edge>,
    pub findings: Vec<Finding>,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new("invalid_record", message)
}

fn valid_id(value: &str) -> bool {
    value
        .parse::<Ulid>()
        .is_ok_and(|id| id.array_to_str(&mut [0; ulid::ULID_LEN]) == value && !id.is_nil())
}

fn validate_date(value: &str) -> Result<(), Error> {
    let error = |message: String| {
        invalid(message).with_hint(
            "Use a real calendar date as YYYY-MM-DD, or leave it out of new for today in UTC.",
        )
    };
    value
        .parse::<jiff::civil::Date>()
        .map_err(|reason| error(reason.to_string()))?;
    let padded = value.len() == 10
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 4 | 7) {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    if padded {
        Ok(())
    } else {
        Err(error("date must use YYYY-MM-DD".into()))
    }
}

fn validate_tags(values: &[String]) -> Result<(), Error> {
    const HINT: &str =
        "Use each tag once, whatever its case, on one line and without spaces around it.";
    let mut tags = BTreeSet::new();
    for tag in values {
        if tag.trim().is_empty() || tag.trim() != tag || tag.chars().any(char::is_control) {
            return Err(
                invalid("tags must be nonempty, trimmed, single-line strings").with_hint(HINT),
            );
        }
        if !tags.insert(tag.to_lowercase()) {
            return Err(invalid(format!("Duplicate tag: {tag}")).with_hint(HINT));
        }
    }
    Ok(())
}

fn validate_metadata(metadata: &Metadata) -> Result<(), Error> {
    if metadata.schema_version != 1 {
        return Err(invalid("Unsupported schema_version; expected 1"));
    }
    if !valid_id(&metadata.id) {
        return Err(invalid("id must be a nonzero canonical uppercase ULID"));
    }
    if metadata.title.trim().is_empty() || metadata.title.chars().any(char::is_control) {
        return Err(invalid("title must be nonempty and on one line")
            .with_hint("Give the decision a short title on one line."));
    }
    validate_date(&metadata.date)?;
    validate_tags(&metadata.tags)?;
    for values in [
        &metadata.supersedes,
        &metadata.superseded_by,
        &metadata.depends_on,
        &metadata.related_to,
    ] {
        let mut seen = BTreeSet::new();
        for value in values {
            if !valid_id(value) {
                return Err(invalid(format!(
                    "Relationship target must be a full uppercase ULID: {value}"
                )));
            }
            if !seen.insert(value) {
                return Err(invalid(format!("Duplicate relationship target: {value}")));
            }
        }
    }
    Ok(())
}

/// Check a new record; every problem is input the caller can correct.
fn validate_new(metadata: &Metadata) -> Result<(), Error> {
    validate_metadata(metadata).map_err(Error::into_input)?;
    if metadata.status == Status::Superseded {
        return Err(Error::new(
            "invalid_input",
            "A new record cannot start as superseded",
        )
        .with_hint(
            "Create the replacement first. Then set the old record to superseded in its Markdown file and list its ID under supersedes in the new record.",
        ));
    }
    if !metadata.supersedes.is_empty()
        || !metadata.superseded_by.is_empty()
        || !metadata.depends_on.is_empty()
        || !metadata.related_to.is_empty()
    {
        return Err(Error::new(
            "invalid_input",
            "A new record cannot have relationships yet",
        )
        .with_hint("Create the record first, then add relationships in its Markdown file."));
    }
    Ok(())
}

fn parse(file: String, source: &str) -> Result<Decision, Error> {
    let mut lines = source.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("+++") {
        return Err(invalid(
            "Expected +++ TOML metadata at the start of the file",
        ));
    }
    let mut metadata = String::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == "+++" {
            closed = true;
            break;
        }
        metadata.push_str(line);
    }
    if !closed {
        return Err(invalid("Missing closing +++ metadata delimiter"));
    }
    let metadata: Metadata =
        toml::from_str(&metadata).map_err(|error| invalid(error.to_string()))?;
    validate_metadata(&metadata)?;
    Ok(Decision {
        metadata,
        file,
        body: lines.collect(),
    })
}

impl Graph {
    /// Read a flat collection, collecting document errors without skipping them silently.
    ///
    /// # Errors
    /// Returns an error if the directory cannot be enumerated.
    pub fn load(directory: &Path) -> Result<Self, Error> {
        Self::load_with(directory, |_, _| {})
    }

    /// Load a collection and hand each accepted record's source to `keep`.
    fn load_with(directory: &Path, mut keep: impl FnMut(&str, String)) -> Result<Self, Error> {
        let mut entries = fs::read_dir(directory)
            .map_err(|error| {
                let mut error = Error::from(error);
                error.message = format!("{}: {}", directory.display(), error.message);
                error
            })?
            .map(|entry| entry.map(|entry| (entry.file_name(), entry)))
            .collect::<Result<Vec<_>, _>>()?;
        entries.sort_by(|(a, _), (b, _)| a.cmp(b));
        let mut graph = Self::default();
        for (name, entry) in entries {
            // Dot files are never records. Editors and file systems leave them
            // beside records, such as Emacs `.#record.md` locks and macOS
            // `._record.md` metadata.
            if Path::new(&name)
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("md"))
                || name.eq_ignore_ascii_case("README.md")
                || name.as_encoded_bytes().starts_with(b".")
            {
                continue;
            }
            let file = name
                .into_string()
                .map_err(|_| invalid("Decision filenames must be UTF-8"))?;
            if !entry.file_type()?.is_file() {
                graph.report(
                    &file,
                    "invalid_file",
                    "Decision files must be regular files, not directories or symlinks",
                );
                continue;
            }
            let result = fs::read_to_string(entry.path())
                .map_err(Error::from)
                .and_then(|source| Ok((parse(file.clone(), &source)?, source)));
            match result {
                Ok((decision, source)) => {
                    let id = decision.metadata.id.clone();
                    if let Some(previous) = graph.decisions.get(&id) {
                        graph.report(
                            &file,
                            "duplicate_id",
                            format!("{id} also occurs in {}", previous.file),
                        );
                    } else {
                        keep(&id, source);
                        graph.decisions.insert(id, decision);
                    }
                }
                Err(error) => graph.report(&file, error.code, error.message),
            }
        }
        graph.build_edges();
        graph.validate_edges();
        graph.findings.sort();
        graph.findings.dedup();
        Ok(graph)
    }

    fn report(&mut self, file: &str, code: &'static str, message: impl Into<String>) {
        self.findings.push(Finding {
            file: file.into(),
            code,
            message: message.into(),
            hint: repair_hint(code),
        });
    }

    fn build_edges(&mut self) {
        for decision in self.decisions.values() {
            let record = &decision.metadata;
            for (relation, targets, inverse) in [
                (Relation::Supersedes, &record.supersedes, false),
                (Relation::Supersedes, &record.superseded_by, true),
                (Relation::DependsOn, &record.depends_on, false),
                (Relation::RelatedTo, &record.related_to, false),
            ] {
                for target in targets {
                    let (mut from, mut to) = if inverse {
                        (target.clone(), record.id.clone())
                    } else {
                        (record.id.clone(), target.clone())
                    };
                    if relation == Relation::RelatedTo && from > to {
                        std::mem::swap(&mut from, &mut to);
                    }
                    self.edges.insert(Edge {
                        from,
                        relation: relation.clone(),
                        to,
                    });
                }
            }
        }
    }

    fn validate_edges(&mut self) {
        let mut findings = Vec::new();
        for edge in &self.edges {
            let source = self.decisions.get(&edge.from);
            let target = self.decisions.get(&edge.to);
            let file = source
                .or(target)
                .map_or("", |decision| decision.file.as_str());
            let mut report_in = |file: &str, code, message| {
                findings.push(Finding {
                    file: file.into(),
                    code,
                    message,
                    hint: repair_hint(code),
                });
            };
            let mut report = |code, message| report_in(file, code, message);
            if edge.from == edge.to {
                report("self_reference", format!("{} refers to itself", edge.from));
            }
            if source.is_none() || target.is_none() {
                report(
                    "missing_reference",
                    format!(
                        "Unresolved edge {} {} {}",
                        edge.from,
                        edge.relation.label(),
                        edge.to
                    ),
                );
            }
            if edge.relation == Relation::Supersedes {
                if let Some(source) = source
                    && matches!(source.metadata.status, Status::Proposed | Status::Rejected)
                {
                    report(
                        "invalid_replacement",
                        format!(
                            "{} cannot supersede another decision while {}",
                            edge.from,
                            source.metadata.status.label()
                        ),
                    );
                }
                if let Some(target) = target
                    && target.metadata.status != Status::Superseded
                {
                    // The replaced record has the wrong status, not its replacement.
                    report_in(
                        &target.file,
                        "status_mismatch",
                        format!(
                            "{} is {} but {} replaces it",
                            edge.to,
                            target.metadata.status.label(),
                            source.map_or_else(
                                || edge.from.clone(),
                                |source| format!("{} ({})", edge.from, source.file)
                            )
                        ),
                    );
                }
            }
        }
        let successors = self.successors();
        for (id, decision) in &self.decisions {
            let replacements = successors.get(id.as_str()).map_or(0, BTreeSet::len);
            if replacements > 1 {
                findings.push(Finding {
                    file: decision.file.clone(),
                    code: "multiple_replacements",
                    message: format!("{id} has more than one replacement"),
                    hint: repair_hint("multiple_replacements"),
                });
            }
            if replacements == 0 && decision.metadata.status == Status::Superseded {
                findings.push(Finding {
                    file: decision.file.clone(),
                    code: "missing_replacement",
                    message: format!("{id} is superseded but has no replacement"),
                    hint: repair_hint("missing_replacement"),
                });
            }
        }
        self.findings.extend(findings);
        self.validate_cycles();
    }

    /// Each replacement edge from the newer record to the one it replaces.
    fn replacements(&self) -> impl Iterator<Item = (&str, &str)> {
        self.edges
            .iter()
            .filter(|edge| edge.relation == Relation::Supersedes)
            .map(|edge| (edge.from.as_str(), edge.to.as_str()))
    }

    fn validate_cycles(&mut self) {
        let mut older = Links::new();
        let mut newer = Links::new();
        for (from, to) in self.replacements() {
            if self.decisions.contains_key(from) && self.decisions.contains_key(to) {
                older.entry(from).or_default().insert(to);
                newer.entry(to).or_default().insert(from);
            }
        }
        // Kosaraju's algorithm: walking back from the record that finished last
        // reaches exactly the records that can also reach each other.
        let mut seen = BTreeSet::new();
        let finished: Vec<_> = older
            .keys()
            .flat_map(|id| reach(id, &older, &mut seen))
            .collect();
        let mut seen = BTreeSet::new();
        let mut findings = Vec::new();
        for id in finished.into_iter().rev() {
            let members: BTreeSet<_> = reach(id, &newer, &mut seen).into_iter().collect();
            let replaces_itself = older.get(id).is_some_and(|targets| targets.contains(id));
            if members.is_empty() || (members.len() == 1 && !replaces_itself) {
                continue;
            }
            let mut message = format!(
                "These records replace each other in a loop: {}",
                self.name(&members)
            );
            let downstream: BTreeSet<_> = reach(id, &older, &mut BTreeSet::new())
                .into_iter()
                .filter(|id| !members.contains(id))
                .collect();
            if !downstream.is_empty() {
                message.push_str(". Replaced by them, but not part of the loop: ");
                message.push_str(&self.name(&downstream));
            }
            findings.push(Finding {
                file: members
                    .first()
                    .and_then(|id| self.decisions.get(*id))
                    .map_or_else(String::new, |decision| decision.file.clone()),
                code: "supersession_cycle",
                message,
                hint: repair_hint("supersession_cycle"),
            });
        }
        self.findings.extend(findings);
    }

    /// List records as `file (ID)` for a message.
    fn name(&self, ids: &BTreeSet<&str>) -> String {
        ids.iter()
            .filter_map(|id| self.decisions.get(*id))
            .map(|decision| format!("{} ({})", decision.file, decision.metadata.id))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The direct replacements of every replaced record.
    pub(crate) fn successors(&self) -> Links<'_> {
        let mut result = Links::new();
        for (from, to) in self.replacements() {
            result.entry(to).or_default().insert(from);
        }
        result
    }

    /// Every record that `id` replaced, directly or indirectly, oldest first.
    ///
    /// Replacement order decides what is older; date and ID order the rest.
    pub(crate) fn predecessors(&self, id: &str) -> Vec<&Decision> {
        let mut older = Links::new();
        for (from, to) in self.replacements() {
            older.entry(from).or_default().insert(to);
        }
        let successors = self.successors();
        let mut waiting: BTreeMap<_, _> = reach(id, &older, &mut BTreeSet::new())
            .into_iter()
            .filter(|replaced| *replaced != id)
            .map(|replaced| (replaced, older.get(replaced).map_or(0, BTreeSet::len)))
            .collect();
        let dated = |id: &str| {
            self.decisions
                .get(id)
                .map(|decision| (&decision.metadata.date, &decision.metadata.id, decision))
        };
        let mut ready: BTreeMap<_, _> = waiting
            .iter()
            .filter(|(_, count)| **count == 0)
            .filter_map(|(id, _)| dated(id))
            .map(|(date, id, decision)| ((date, id), decision))
            .collect();
        let mut result = Vec::new();
        while let Some(((_, id), decision)) = ready.pop_first() {
            result.push(decision);
            for next in successors.get(id.as_str()).into_iter().flatten() {
                if let Some(count) = waiting.get_mut(next) {
                    *count = count.saturating_sub(1);
                    if *count == 0
                        && let Some((date, id, decision)) = dated(next)
                    {
                        ready.insert((date, id), decision);
                    }
                }
            }
        }
        result
    }

    pub(crate) fn require_valid(&self) -> Result<(), Error> {
        if self.findings.is_empty() {
            Ok(())
        } else {
            Err(Error::new(
                "invalid_collection",
                format!(
                    "{} finding(s); run vrdx validate for details",
                    self.findings.len()
                ),
            ))
        }
    }

    pub(crate) fn resolve(&self, query: &str) -> Result<&Decision, Error> {
        let query = query.to_uppercase();
        if query.is_empty() {
            return Err(Error::new("usage", "ID prefix cannot be empty"));
        }
        let mut matches = self
            .decisions
            .range(query.clone()..)
            .map(|(_, decision)| decision)
            .take_while(|decision| decision.metadata.id.starts_with(&query));
        let decision = matches
            .next()
            .ok_or_else(|| Error::new("not_found", format!("No decision matches {query}")))?;
        if matches.next().is_some() {
            return Err(Error::new(
                "ambiguous_id",
                format!("ID prefix {query} matches multiple decisions"),
            ));
        }
        Ok(decision)
    }
}

/// Record IDs with the IDs they lead to.
pub(crate) type Links<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// Records reachable from `start` that are not in `seen`, the furthest first.
///
/// An explicit stack avoids recursion even for large, hand-edited graphs.
fn reach<'a>(start: &'a str, links: &Links<'a>, seen: &mut BTreeSet<&'a str>) -> Vec<&'a str> {
    let targets = |id: &str| links.get(id).into_iter().flatten();
    let mut finished = Vec::new();
    let mut open = Vec::new();
    if seen.insert(start) {
        open.push((start, targets(start)));
    }
    while let Some((id, rest)) = open.last_mut() {
        if let Some(target) = rest.next() {
            if seen.insert(target) {
                open.push((target, targets(target)));
            }
        } else {
            finished.push(*id);
            open.pop();
        }
    }
    finished
}

/// Follow replacements from `id` to the current record, using `Graph::successors`.
pub(crate) fn chain<'a>(successors: &Links<'a>, id: &'a str) -> Vec<&'a str> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = Some(id);
    while let Some(id) = current.filter(|id| seen.insert(*id)) {
        result.push(id);
        current = successors.get(id).and_then(BTreeSet::first).copied();
    }
    result
}

/// Publish a fully prepared new decision without replacing any existing file.
///
/// # Errors
/// Returns metadata, filesystem, or publication errors. Existing files are never edited.
pub fn create(directory: &Path, metadata: Metadata, body: &str) -> Result<Decision, Error> {
    let source = source(&metadata, body)?;
    store(directory, metadata, body.into(), &source)
}

/// Publish `source`, which must describe exactly this metadata and body.
fn store(
    directory: &Path,
    metadata: Metadata,
    body: String,
    source: &str,
) -> Result<Decision, Error> {
    validate_new(&metadata)?;
    if directory.exists() {
        let graph = Graph::load(directory)?;
        graph.require_valid()?;
        if graph.decisions.contains_key(&metadata.id) {
            return Err(Error::new("conflict", "Identity already exists"));
        }
    }
    let slug: String = metadata
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(60)
        .collect();
    let slug = if slug.is_empty() {
        "decision"
    } else {
        slug.trim_end_matches('-')
    };
    let id = metadata
        .id
        .parse::<Ulid>()
        .map_err(|error| invalid(error.to_string()))?;
    let millis = i64::try_from(id.timestamp_ms()).map_err(|error| invalid(error.to_string()))?;
    let timestamp =
        jiff::Timestamp::from_millisecond(millis).map_err(|error| invalid(error.to_string()))?;
    let file = format!(
        "{}_{}_{}.md",
        metadata.date,
        timestamp.strftime("%H%M%S%3f"),
        slug
    );
    fs::create_dir_all(directory)?;
    publish(&directory.join(&file), source)?;
    Ok(Decision {
        metadata,
        file,
        body,
    })
}

/// Write a complete new file without replacing an existing one.
fn publish(path: &Path, content: &str) -> Result<(), Error> {
    let mut staged = tempfile::Builder::new();
    // Temporary files default to owner-only access. These are ordinary
    // project files, so request the usual mode and let the umask narrow it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staged.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = staged.tempfile_in(path.parent().unwrap_or(path))?;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)
        .map_err(|error| Error::new("io", error.to_string()))?;
    Ok(())
}

/// Whether a file may be changed in place. Replacing it by renaming would ignore its read-only
/// mode or an access control list that denies writing.
fn writable(path: &Path) -> std::io::Result<bool> {
    if fs::metadata(path)?.permissions().readonly() {
        return Ok(false);
    }
    match fs::OpenOptions::new().write(true).open(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Ok(false),
        Err(error) => Err(error),
    }
}

fn check_writable(name: &str, path: &Path) -> Result<(), Error> {
    if writable(path)? {
        Ok(())
    } else {
        Err(Error::new("io", format!("{name}: is read-only"))
            .with_hint("Make the file writable, then run the command again."))
    }
}

/// Atomically replace a file that still has its `original` content, keeping its permissions.
fn replace(name: &str, path: &Path, original: &str, content: &str) -> Result<(), Error> {
    check_writable(name, path)?;
    let folder = path.parent().unwrap_or(path);
    let (mut file, temporary) = tempfile::NamedTempFile::new_in(folder)?.into_parts();
    let result = (|| {
        // Copying keeps the mode, and on macOS also the access control list, extended
        // attributes and group. The copied content is replaced through the open file.
        fs::copy(path, &temporary)?;
        file.set_len(0)?;
        file.write_all(content.as_bytes())?;
        // Writing clears special bits such as set-group-ID.
        file.set_permissions(fs::metadata(path)?.permissions())?;
        file.sync_all()?;
        if !fs::symlink_metadata(path)?.file_type().is_file()
            || fs::read_to_string(path)? != original
        {
            return Err(Error::new("concurrent_edit", name));
        }
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_ok() {
        // The file now has its final name.
        let _ = temporary.keep();
    } else if let Ok(plain) = tempfile::NamedTempFile::new_in(folder) {
        // A copied rule against deleting would also protect the temporary file.
        let _ = fs::copy(plain.path(), &temporary);
    }
    result
}

fn source(metadata: &Metadata, body: &str) -> Result<String, Error> {
    let header = toml::to_string(metadata).map_err(|error| invalid(error.to_string()))?;
    let header = header
        .lines()
        .filter(|line| {
            ![
                "tags = []",
                "supersedes = []",
                "superseded_by = []",
                "depends_on = []",
                "related_to = []",
            ]
            .contains(line)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("+++\n{header}\n+++\n{body}"))
}
