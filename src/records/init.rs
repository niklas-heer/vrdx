//! Install the bundled agent skill and the managed AGENTS.md block into a project.
//!
//! Every path is checked before the first write, so a conflict leaves the project as it was.

use super::{Error, Graph};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs, io,
    ops::Range,
    path::{Component, Path, PathBuf},
};

const SKILL: &str = include_str!("../../.agents/skills/vrdx/SKILL.md");
const ONBOARDING: &str = include_str!("../../.agents/skills/vrdx/references/onboarding.md");
/// The first line of the bundled onboarding guide.
const ONBOARDING_MARKER: &str = "<!-- vrdx:onboarding -->";
/// How the guide starts in 0.4.0 to 0.4.4, which has no marker.
const RELEASED_ONBOARDING: [&str; 3] = [
    "# Onboarding existing decisions",
    "",
    "Use this once when a project adopts vrdx and already has",
];
const BYTE_ORDER_MARK: char = '\u{feff}';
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
const BLOCK_HINT: &str = "Keep one <!-- vrdx:start --> line followed by one <!-- vrdx:end --> line in AGENTS.md, unindented and outside code blocks, with only vrdx's own text between them, or remove both. Then run vrdx init again.";
const UNCLOSED_HINT: &str = "Close the code block or HTML in AGENTS.md. Keep <!-- vrdx:start --> and <!-- vrdx:end --> outside it. Then run vrdx init again.";
const WRITABLE_HINT: &str = "Make it writable, then run vrdx init again.";
const CONTINUE_HINT: &str = "Some files may already be written. Fix the cause, then run vrdx init again; it continues with the rest.";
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

/// Name the path an unexpected I/O error belongs to.
fn failed(path: &str, error: io::Error) -> Error {
    let mut error = Error::from(error);
    error.message = format!("{path}: {}", error.message);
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
            Err(error) => return Err(failed(&name, error)),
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
        Ok(existing) if existing.file_type().is_file() => {
            let content = fs::read(&full).map_err(|error| failed(path, error))?;
            String::from_utf8(content)
                .map(Some)
                .map_err(|_| conflict(path, "is not UTF-8 text", PATH_HINT))
        }
        Ok(_) => Err(conflict(
            path,
            "exists but is not a regular file",
            PATH_HINT,
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed(path, error)),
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
        Some(_) if !super::writable(&root.join(&path))? => {
            return Err(conflict(
                &path,
                "needs an update but is read-only",
                WRITABLE_HINT,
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

/// Every released SKILL.md starts with `name: vrdx` and has a `vrdx-skill` key right below
/// `metadata`. Only that layout counts, so text inside another YAML value never does.
fn is_skill(text: &str) -> bool {
    let mut lines = text
        .trim_start_matches(BYTE_ORDER_MARK)
        .lines()
        .map(str::trim_end);
    if lines.next() != Some("---") || lines.next() != Some("name: vrdx") {
        return false;
    }
    let lines: Vec<_> = lines.collect();
    let Some(end) = lines.iter().position(|line| *line == "---") else {
        return false;
    };
    lines
        .into_iter()
        .take(end)
        .skip_while(|line| *line != "metadata:")
        .nth(1)
        .is_some_and(|line| line.starts_with("  vrdx-skill: "))
}

fn is_onboarding(text: &str) -> bool {
    let mut lines = text.trim_start_matches(BYTE_ORDER_MARK).lines();
    let [title, blank, opening] = RELEASED_ONBOARDING;
    match lines.next().map(str::trim_end) {
        Some(ONBOARDING_MARKER) => true,
        Some(first) => {
            first == title
                && lines.next() == Some(blank)
                && lines.next().is_some_and(|line| line.starts_with(opening))
        }
        None => false,
    }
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

fn block(collection: &str) -> Result<String, Error> {
    if collection.contains('`') {
        return Err(conflict(
            collection,
            "cannot be named in AGENTS.md, because it contains a backtick",
            PATH_HINT,
        ));
    }
    let scope = if collection == super::cli::DEFAULT_DIR {
        String::new()
    } else {
        let flag = super::authoring::dir_flag(collection)?;
        format!(" Pass `{flag}` to every vrdx command.")
    };
    Ok(format!(
        "{START}\n## Decisions\n\nConsequential engineering decisions live in `{collection}/` as vrdx records.{scope} \
Before a choice with lasting consequences, run `vrdx context \"<question>\" --json`. \
After the user agrees, record it with `vrdx new --from-json - --json`. \
The JSON input and the full workflow are in `{SKILL_DIR}/SKILL.md`.\n{END}\n"
    ))
}

/// The folder a block written by any released version names.
fn named_collection(block: &str) -> Option<&str> {
    let (before, _) = block.split_once("/` as vrdx records")?;
    let (_, collection) = before.rsplit_once('`')?;
    Some(collection)
}

/// Find the managed block: one start and one end marker, each alone and unindented on a line.
///
/// The Markdown parser decides what is a fenced code block, where markers are examples.
/// A marker line anywhere else that is not plainly vrdx's own is a conflict, and so is content
/// between the markers that does not point to the skill, as every released block does.
fn find_block(text: &str) -> Result<Option<Range<usize>>, Error> {
    // To the parser, a byte order mark would be text in front of the first line.
    let body = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let (mut code, mut comments) = (Vec::new(), Vec::new());
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => code.push(range),
            Event::Start(Tag::HtmlBlock) => comments.push(range),
            _ => {}
        }
    }
    let (mut starts, mut ends) = (Vec::new(), Vec::new());
    let mut next = 0_usize;
    for line in body.split_inclusive('\n') {
        let offset = next;
        next = next.saturating_add(line.len());
        let marker = line.trim();
        if marker != START && marker != END || code.iter().any(|range| range.contains(&offset)) {
            continue;
        }
        let own_block = comments.iter().any(|range| {
            range.start == offset
                && body
                    .get(range.clone())
                    .is_some_and(|block| block.trim() == marker)
        });
        if !line.starts_with(marker) || !own_block {
            return Err(conflict(
                AGENTS,
                "has a vrdx marker that is indented or inside other HTML, so it may be an example",
                BLOCK_HINT,
            ));
        }
        if marker == START {
            starts.push(offset);
        } else {
            ends.push(next);
        }
    }
    let skipped = text.len().saturating_sub(body.len());
    match (starts.as_slice(), ends.as_slice()) {
        ([], []) => Ok(None),
        ([start], [end]) if start < end => {
            let block = body.get(*start..*end).unwrap_or_default();
            let content = block.replace(START, "").replace(END, "");
            if !content.trim().is_empty() && !content.contains(&format!("{SKILL_DIR}/SKILL.md")) {
                return Err(conflict(
                    AGENTS,
                    "has text between the vrdx markers that vrdx did not write",
                    BLOCK_HINT,
                ));
            }
            Ok(Some(
                start.saturating_add(skipped)..end.saturating_add(skipped),
            ))
        }
        _ => Err(conflict(
            AGENTS,
            "does not have exactly one vrdx start marker followed by one end marker",
            BLOCK_HINT,
        )),
    }
}

/// Put the block into AGENTS.md with the line endings most of the file uses.
fn agents_content(
    current: &str,
    span: Option<&Range<usize>>,
    collection: &str,
) -> Result<String, Error> {
    let mut block = block(collection)?;
    let windows_lines = current.matches("\r\n").count();
    let mut newline = "\n";
    if windows_lines.saturating_mul(2) > current.matches('\n').count() {
        newline = "\r\n";
        block = block.replace('\n', newline);
    }
    if let Some(Range { start, end }) = span {
        let before = current.get(..*start).unwrap_or_default();
        let after = current.get(*end..).unwrap_or_default();
        return Ok(format!("{before}{block}{after}"));
    }
    let mut next = current.to_owned();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push_str(newline);
    }
    if !next.is_empty() && !next.ends_with("\n\n") && !next.ends_with("\n\r\n") {
        next.push_str(newline);
    }
    next.push_str(&block);
    // After a code block or comment without an end, the new block would become part of it.
    if !matches!(find_block(&next), Ok(Some(_))) {
        return Err(conflict(
            AGENTS,
            "has a code block or HTML that is never closed, so the vrdx block would become part of it",
            UNCLOSED_HINT,
        ));
    }
    Ok(next)
}

/// Every Markdown file in a collection must be a record, so managed files need another folder.
///
/// This compares with the layout `init` leaves behind, where the Claude link leads to the
/// skill. Letter case is ignored, because many file systems ignore it too.
fn check_collection(root: &Path, steps: &[Step], collection: &str) -> Result<PathBuf, Error> {
    let folder = resolve(&root.join(collection)).map_err(|error| {
        conflict(
            collection,
            &format!("cannot be used as the collection folder ({error})"),
            PATH_HINT,
        )
    })?;
    let lowercase = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    // The path itself may be a link that leads nowhere yet, so only its parent is followed.
    let place = |path: &str| -> Result<PathBuf, Error> {
        let full = root.join(path);
        let parent = resolve(full.parent().unwrap_or(root))?;
        Ok(lowercase(
            &parent.join(full.file_name().unwrap_or_default()),
        ))
    };
    let linked = |step: &&Step| step.path == CLAUDE_LINK;
    let mut planned = lowercase(&folder);
    if steps.iter().any(|step| linked(&step))
        && let Ok(rest) = planned.strip_prefix(place(CLAUDE_LINK)?)
    {
        planned = lowercase(&resolve(&root.join(SKILL_DIR))?).join(rest);
    }
    for step in steps.iter().filter(|step| !linked(step)) {
        let file = place(&step.path)?;
        if file.parent() == Some(&planned) || planned.starts_with(&file) {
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
    if folder.exists() && !folder.is_dir() {
        return Err(conflict(
            collection,
            "cannot be used as the collection folder, because it is a file",
            PATH_HINT,
        ));
    }
    Ok(folder)
}

/// Check that every folder that gets a new file accepts one, before the first write.
///
/// A dry run looks only at the permission bits. A real run also tries a temporary file,
/// which finds access control lists, other owners and read-only volumes.
fn check_folders(root: &Path, steps: &[Step], dry_run: bool) -> Result<(), Error> {
    let mut checked = BTreeSet::new();
    for step in steps.iter().filter(|step| step.write.is_some()) {
        let full = root.join(&step.path);
        let Some(folder) = full.ancestors().skip(1).find(|folder| folder.is_dir()) else {
            continue;
        };
        if !checked.insert(folder.to_owned()) {
            continue;
        }
        let name = match folder.strip_prefix(root) {
            Ok(relative) if !relative.as_os_str().is_empty() => relative.display().to_string(),
            _ => "The project folder".to_owned(),
        };
        // On Windows the read-only attribute of a folder does not protect its content.
        let locked = cfg!(unix) && fs::metadata(folder)?.permissions().readonly();
        let result = if locked {
            Err(io::ErrorKind::PermissionDenied.into())
        } else if dry_run {
            Ok(())
        } else {
            tempfile::tempfile_in(folder).map(drop)
        };
        result.map_err(|error| match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => conflict(
                &name,
                &format!("is not writable, so {} cannot be written", step.path),
                WRITABLE_HINT,
            ),
            _ => failed(&name, error),
        })?;
    }
    Ok(())
}

/// Links between the skill folders can give one file two paths. The first step writes it.
fn write_once(root: &Path, steps: &mut [Step]) -> Result<(), Error> {
    let mut files = BTreeSet::new();
    for step in steps.iter_mut().filter(|step| step.write.is_some()) {
        if !files.insert(resolve(&root.join(&step.path))?) {
            step.write = None;
        }
    }
    Ok(())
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
    let content = agents_content(current, span.as_ref(), &collection)?;
    steps.push(file_step(&root, AGENTS.into(), agents, content)?);
    let folder = check_collection(&root, &steps, &collection)?;
    write_once(&root, &mut steps)?;
    check_folders(&root, &steps, dry_run)?;

    if !dry_run {
        for step in &steps {
            apply(&root, step).map_err(|mut error| {
                if !error.message.starts_with(&step.path) {
                    error.message = format!("{}: {}", step.path, error.message);
                }
                error.hint = CONTINUE_HINT;
                error
            })?;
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
