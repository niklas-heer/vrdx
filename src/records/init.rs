//! Install the bundled agent skill and the managed AGENTS.md block into a project.
//!
//! Every path is checked before the first write, so a conflict leaves the project as it was.

use super::{Error, Graph};
use serde_json::{Value, json};
use std::{
    fs, io,
    ops::Range,
    path::{Component, Path, PathBuf},
};

const SKILL: &str = include_str!("../../.agents/skills/vrdx/SKILL.md");
const ONBOARDING: &str = include_str!("../../.agents/skills/vrdx/references/onboarding.md");
const ONBOARDING_TITLE: &str = "# Onboarding existing decisions";
const SKILL_DIR: &str = ".agents/skills/vrdx";
const CLAUDE_LINK: &str = ".claude/skills/vrdx";
const LINK_TARGET: &str = "../../.agents/skills/vrdx";
const AGENTS: &str = "AGENTS.md";
const START: &str = "<!-- vrdx:start -->";
const END: &str = "<!-- vrdx:end -->";
const CANDIDATES: [&str; 6] = [
    "docs/adr",
    "docs/decisions",
    "docs/architecture/decisions",
    "architecture/decisions",
    "adr",
    "doc/adr",
];

const PATH_HINT: &str =
    "Move or rename the file, folder or symlink in the way, then run vrdx init again.";
const BLOCK_HINT: &str = "Keep one <!-- vrdx:start --> line followed by one <!-- vrdx:end --> line in AGENTS.md, unindented and outside code blocks, or remove both. Then run vrdx init again.";
const FOLDER_HINT: &str =
    "Run vrdx init again and name the folder that holds the decision records with --dir.";
const SEPARATE_HINT: &str =
    "Use a separate folder for decision records, for example vrdx init --dir docs/decisions.";

enum Write {
    Create(String),
    Replace { original: String, content: String },
    Symlink(&'static str),
}

struct Step {
    path: String,
    status: &'static str,
    write: Option<Write>,
}

fn conflict(path: &str, reason: &str, hint: &'static str) -> Error {
    let mut error = Error::new("conflict", format!("{path}: {reason}"));
    error.hint = hint;
    error
}

/// Follow symlinks in the part of an absolute path that exists; keep the rest as written.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            _ => {
                resolved.push(component);
                match fs::symlink_metadata(&resolved) {
                    Ok(_) => resolved = fs::canonicalize(&resolved)?,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
    }
    Ok(resolved)
}

/// Refuse a managed path whose parent folders lead outside the project.
fn check_ancestors(root: &Path, path: &str) -> Result<(), Error> {
    let mut ancestor = PathBuf::new();
    for component in Path::new(path)
        .parent()
        .into_iter()
        .flat_map(Path::components)
    {
        ancestor.push(component);
        let name = ancestor.display().to_string();
        let full = root.join(&ancestor);
        match fs::symlink_metadata(&full) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        let resolved = resolve(&full).map_err(|error| {
            conflict(
                &name,
                &format!("is a symlink that cannot be followed ({error})"),
                PATH_HINT,
            )
        })?;
        if !resolved.starts_with(root) {
            return Err(conflict(
                &name,
                "is a symlink that leads outside this project",
                PATH_HINT,
            ));
        }
        if !resolved.is_dir() {
            return Err(conflict(&name, "exists but is not a folder", PATH_HINT));
        }
    }
    Ok(())
}

fn read(root: &Path, path: &str) -> Result<Option<String>, Error> {
    check_ancestors(root, path)?;
    let full = root.join(path);
    match fs::symlink_metadata(&full) {
        Ok(existing) if existing.file_type().is_file() => String::from_utf8(fs::read(&full)?)
            .map(Some)
            .map_err(|_| conflict(path, "is not UTF-8 text", PATH_HINT)),
        Ok(_) => Err(conflict(
            path,
            "exists but is not a regular file",
            PATH_HINT,
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn file_step(
    root: &Path,
    path: String,
    current: Option<String>,
    content: String,
) -> Result<Step, Error> {
    let (status, write) = match current {
        None => ("created", Some(Write::Create(content))),
        Some(original) if original == content => ("unchanged", None),
        // Replacing a file by renaming would otherwise bypass its read-only mode.
        Some(_) if fs::metadata(root.join(&path))?.permissions().readonly() => {
            return Err(conflict(
                &path,
                "needs an update but is read-only",
                "Make the file writable, then run vrdx init again.",
            ));
        }
        Some(original) => ("updated", Some(Write::Replace { original, content })),
    };
    Ok(Step {
        path,
        status,
        write,
    })
}

/// Every released SKILL.md carries a `vrdx-skill` key in its front matter.
fn is_skill(text: &str) -> bool {
    let mut lines = text.lines();
    lines.next().is_some_and(|line| line.trim_end() == "---")
        && lines
            .take_while(|line| line.trim_end() != "---")
            .any(|line| line.trim_start().starts_with("vrdx-skill:"))
}

/// Released onboarding guides have no marker, only this title. Keep it when editing the guide.
fn is_onboarding(text: &str) -> bool {
    text.lines().next() == Some(ONBOARDING_TITLE) && text.contains("vrdx")
}

/// Local edits to files vrdx wrote are replaced; any other file is a conflict.
fn skill_step(
    root: &Path,
    path: String,
    content: &str,
    ours: fn(&str) -> bool,
) -> Result<Step, Error> {
    let current = read(root, &path)?;
    if current.as_deref().is_some_and(|text| !ours(text)) {
        return Err(conflict(&path, "was not written by vrdx", PATH_HINT));
    }
    file_step(root, path, current, content.to_owned())
}

fn skill_steps(root: &Path, directory: &str) -> Result<Vec<Step>, Error> {
    Ok(vec![
        skill_step(root, format!("{directory}/SKILL.md"), SKILL, is_skill)?,
        skill_step(
            root,
            format!("{directory}/references/onboarding.md"),
            ONBOARDING,
            is_onboarding,
        )?,
    ])
}

fn claude_steps(root: &Path) -> Result<Vec<Step>, Error> {
    check_ancestors(root, CLAUDE_LINK)?;
    let step = |status, write| {
        Ok(vec![Step {
            path: CLAUDE_LINK.into(),
            status,
            write,
        }])
    };
    let link = root.join(CLAUDE_LINK);
    let installed = resolve(&root.join(SKILL_DIR))?;
    // Covers a working link and folders that are already shared through a link higher up.
    if resolve(&link).is_ok_and(|path| path == installed) {
        return step("unchanged", None);
    }
    let folder = resolve(link.parent().unwrap_or(root))?;
    let reaches_skill =
        |target: &Path| resolve(&folder.join(target)).is_ok_and(|path| path == installed);
    match fs::symlink_metadata(&link) {
        // The skill itself may not exist yet, for example when only the link was committed.
        Ok(existing) if existing.file_type().is_symlink() => {
            if reaches_skill(&fs::read_link(&link)?) {
                step("unchanged", None)
            } else {
                Err(conflict(
                    CLAUDE_LINK,
                    &format!("is a symlink that does not lead to {SKILL_DIR}"),
                    PATH_HINT,
                ))
            }
        }
        // A real directory is a copied skill; keep that layout current.
        Ok(existing) if existing.file_type().is_dir() => skill_steps(root, CLAUDE_LINK),
        Ok(_) => Err(conflict(
            CLAUDE_LINK,
            "exists but is not a skill directory",
            PATH_HINT,
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if reaches_skill(Path::new(LINK_TARGET)) {
                step("created", Some(Write::Symlink(LINK_TARGET)))
            } else {
                Err(conflict(
                    CLAUDE_LINK,
                    &format!(
                        "a link here would not lead to {SKILL_DIR}, because a parent folder is a symlink"
                    ),
                    PATH_HINT,
                ))
            }
        }
        Err(error) => Err(error.into()),
    }
}

fn block(collection: &str) -> String {
    let scope = if collection == "decisions" {
        String::new()
    } else {
        let quoted = shlex::try_quote(collection).unwrap_or(std::borrow::Cow::Borrowed(collection));
        format!(" Pass `--dir {quoted}` to every vrdx command.")
    };
    format!(
        "{START}\n## Decisions\n\nConsequential engineering decisions live in `{collection}/` as vrdx records.{scope} \
Before a choice with lasting consequences, run `vrdx context \"<question>\" --json`. \
After the user agrees, record it with `vrdx new --from-json - --json`. \
The JSON input and the full workflow are in `{SKILL_DIR}/SKILL.md`.\n{END}\n"
    )
}

/// The folder a block written by any released version names.
fn named_collection(block: &str) -> Option<&str> {
    let (_, rest) = block.split_once("live in `")?;
    let (collection, _) = rest.split_once("/` as vrdx records")?;
    Some(collection)
}

/// An open Markdown code fence.
struct Fence {
    mark: char,
    length: usize,
    quoted: bool,
}

/// Split a fence line into its character, its length and the text after it.
fn fence_line(line: &str) -> Option<(char, usize, &str)> {
    let mark = line.chars().next().filter(|mark| "`~".contains(*mark))?;
    let rest = line.trim_start_matches(mark);
    let length = line.len().saturating_sub(rest.len());
    (length >= 3).then_some((mark, length, rest))
}

/// Remove the quote and list markers in front of a line's content.
fn unnested(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let after_digits = rest.trim_start_matches(|digit: char| digit.is_ascii_digit());
        let markers: &[&str] = if after_digits.len() < rest.len() {
            &[". ", ") "]
        } else {
            &[">", "- ", "* ", "+ "]
        };
        let Some(next) = markers
            .iter()
            .find_map(|marker| after_digits.strip_prefix(marker))
        else {
            return rest;
        };
        rest = next.trim_start();
    }
}

impl Fence {
    fn open(line: &str) -> Option<Self> {
        let (mark, length, info) = fence_line(unnested(line))?;
        (mark != '`' || !info.contains('`')).then(|| Self {
            mark,
            length,
            quoted: line.trim_start().starts_with('>'),
        })
    }

    fn closed_by(&self, line: &str) -> bool {
        let content =
            line.trim_start_matches(|c: char| c.is_whitespace() || self.quoted && c == '>');
        fence_line(content).is_some_and(|(mark, length, rest)| {
            mark == self.mark && length >= self.length && rest.trim().is_empty()
        })
    }
}

/// Find the managed block. Markers count only alone on a line and outside code.
fn find_block(text: &str) -> Result<Option<Range<usize>>, Error> {
    let mut fence: Option<Fence> = None;
    let (mut starts, mut ends) = (Vec::new(), Vec::new());
    let mut next = 0_usize;
    for line in text.split_inclusive('\n') {
        let offset = next;
        next = next.saturating_add(line.len());
        let content = line.trim_start();
        // A quoted code block ends with its quote, even without a closing fence.
        if fence.as_ref().is_some_and(|open| open.quoted) && !content.starts_with('>') {
            fence = None;
        }
        if let Some(open) = &fence {
            if open.closed_by(line) {
                fence = None;
            }
            continue;
        }
        fence = Fence::open(line);
        let marker = content.trim_end();
        if marker != START && marker != END {
            continue;
        }
        let indent = line.len().saturating_sub(content.len());
        if indent > 3 || line.starts_with('\t') {
            return Err(conflict(
                AGENTS,
                "has an indented vrdx marker that may be a code example",
                BLOCK_HINT,
            ));
        }
        if marker == START {
            starts.push(offset.saturating_add(indent));
        } else {
            ends.push(next);
        }
    }
    match (starts.as_slice(), ends.as_slice()) {
        ([], []) if fence.is_some() => Err(conflict(
            AGENTS,
            "has a code block that is never closed, so the vrdx block would become code",
            "Close the code block in AGENTS.md. Keep <!-- vrdx:start --> and <!-- vrdx:end --> outside it. Then run vrdx init again.",
        )),
        ([], []) => Ok(None),
        ([start], [end]) if start < end => Ok(Some(*start..*end)),
        _ => Err(conflict(
            AGENTS,
            "does not have exactly one vrdx start marker followed by one end marker",
            BLOCK_HINT,
        )),
    }
}

/// Put the block into AGENTS.md with the line endings most of the file uses.
fn agents_content(current: &str, span: Option<&Range<usize>>, collection: &str) -> String {
    let mut block = block(collection);
    let windows_lines = current.matches("\r\n").count();
    let mut newline = "\n";
    if windows_lines.saturating_mul(2) > current.matches('\n').count() {
        newline = "\r\n";
        block = block.replace('\n', newline);
    }
    if let Some(Range { start, end }) = span {
        let before = current.get(..*start).unwrap_or_default();
        let after = current.get(*end..).unwrap_or_default();
        return format!("{before}{block}{after}");
    }
    let mut next = current.to_owned();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push_str(newline);
    }
    if !next.is_empty() && !next.ends_with("\n\n") && !next.ends_with("\n\r\n") {
        next.push_str(newline);
    }
    next.push_str(&block);
    next
}

/// Every Markdown file in a collection must be a record, so managed files need another folder.
fn check_separate(root: &Path, steps: &[Step], collection: &str) -> Result<PathBuf, Error> {
    let folder = resolve(&root.join(collection)).map_err(|error| {
        conflict(
            collection,
            &format!("cannot be used as the collection folder ({error})"),
            PATH_HINT,
        )
    })?;
    for step in steps {
        let mut landing = root.join(&step.path);
        if Path::new(&step.path)
            .extension()
            .is_some_and(|extension| extension == "md")
        {
            landing.pop();
        }
        if resolve(&landing)? == folder {
            let mut error = Error::new(
                "usage",
                format!(
                    "{collection} cannot be the collection folder: vrdx init manages {} there, and every Markdown file in a collection must be a decision record.",
                    step.path
                ),
            );
            error.hint = SEPARATE_HINT;
            return Err(error);
        }
    }
    Ok(folder)
}

fn apply(root: &Path, step: &Step) -> Result<(), Error> {
    let Some(write) = &step.write else {
        return Ok(());
    };
    let full = root.join(&step.path);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    match write {
        Write::Create(content) => super::publish(&full, content),
        Write::Replace { original, content } => {
            super::replace(&step.path, &full, original, content)
        }
        Write::Symlink(target) => Ok(link(target, &full)?),
    }
}

#[cfg(unix)]
fn link(target: &str, path: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, path)
}

#[cfg(not(unix))]
fn link(_target: &str, path: &Path) -> io::Result<()> {
    Err(io::Error::other(format!(
        "{}: symbolic links are unsupported here; copy {SKILL_DIR} instead",
        path.display()
    )))
}

fn onboarding(root: &Path, folder: &Path) -> Value {
    let candidates: Vec<_> = CANDIDATES
        .into_iter()
        .filter(|candidate| {
            resolve(&root.join(candidate)).is_ok_and(|path| path.is_dir() && path != folder)
        })
        .collect();
    let needs_import = folder.is_dir()
        && Graph::load(folder).is_ok_and(|graph| {
            graph
                .findings
                .iter()
                .any(|finding| finding.code == "invalid_record")
        });
    json!({"candidates":candidates,"collection_needs_import":needs_import})
}

/// Install or refresh the skill files in the current directory.
///
/// Unless the caller named a collection, the one in an existing AGENTS.md block is kept.
///
/// # Errors
/// Returns a conflict before writing anything when a managed path is in the way.
pub(super) fn run(collection: &Path, explicit: bool, dry_run: bool) -> Result<Value, Error> {
    let root = fs::canonicalize(".")?;
    let mut steps = skill_steps(&root, SKILL_DIR)?;
    steps.extend(claude_steps(&root)?);

    let agents = read(&root, AGENTS)?;
    let current = agents.as_deref().unwrap_or_default();
    let span = find_block(current)?;
    // Collecting the components drops a trailing slash.
    let given = collection
        .components()
        .collect::<PathBuf>()
        .display()
        .to_string();
    let existing = span.clone().and_then(|span| current.get(span));
    let (collection, kept) = match existing {
        Some(block) if !explicit => match named_collection(block) {
            Some(named) => (named.to_owned(), named != given),
            None => {
                return Err(conflict(
                    AGENTS,
                    "has a vrdx block that does not say which folder holds the records",
                    FOLDER_HINT,
                ));
            }
        },
        _ => (given, false),
    };
    let content = agents_content(current, span.as_ref(), &collection);
    steps.push(file_step(&root, AGENTS.into(), agents, content)?);
    let folder = check_separate(&root, &steps, &collection)?;

    if !dry_run {
        for step in &steps {
            apply(&root, step)?;
        }
    }
    Ok(json!({
        "dry_run": dry_run,
        "collection": collection,
        "collection_kept": kept,
        "paths": steps.iter().map(|step| json!({"path":step.path,"status":step.status})).collect::<Vec<_>>(),
        "onboarding": onboarding(&root, &folder),
    }))
}
