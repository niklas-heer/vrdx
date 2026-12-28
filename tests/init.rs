//! `init` installs the bundled agent skill idempotently and never touches other content.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Fixtures fail immediately on invalid setup or response shapes"
)]

use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const SKILL: &str = ".agents/skills/vrdx/SKILL.md";
const ONBOARDING: &str = ".agents/skills/vrdx/references/onboarding.md";
const LINK: &str = ".claude/skills/vrdx";
const START: &str = "<!-- vrdx:start -->";
const END: &str = "<!-- vrdx:end -->";
const BUNDLED_SKILL: &str = include_str!("../.agents/skills/vrdx/SKILL.md");
const BUNDLED_ONBOARDING: &str = include_str!("../.agents/skills/vrdx/references/onboarding.md");

fn binary() -> OsString {
    std::env::var_os("VRDX_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into())
}

fn run(root: &Path, args: &[&str]) -> (i32, Value) {
    let output = Command::new(binary())
        .arg("--json")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.stderr.is_empty(), "{output:?}");
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["schema_version"], 1);
    (output.status.code().unwrap(), response)
}

fn statuses(data: &Value) -> Vec<(String, String)> {
    data["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|path| {
            (
                path["path"].as_str().unwrap().to_owned(),
                path["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn init(root: &Path, args: &[&str]) -> Value {
    let (code, response) = run(root, &[&["init"], args].concat());
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["ok"], true);
    response["data"].clone()
}

/// Every path below `root` with its content or link target, to prove nothing changed.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            let content = if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                target.into_os_string().into_encoded_bytes()
            } else if kind.is_dir() {
                pending.push(path.clone());
                Vec::new()
            } else {
                fs::read(&path).unwrap()
            };
            let name = path.strip_prefix(root).unwrap().display().to_string();
            found.insert(name, content);
        }
    }
    found
}

/// `init` must fail with this exit code and leave every file under `root` alone.
fn refused(root: &Path, args: &[&str], code: i32) -> Value {
    let before = snapshot(root);
    let (actual, response) = run(root, &[&["init"], args].concat());
    assert_eq!(actual, code, "{response}");
    assert_eq!(response["ok"], false);
    assert_eq!(snapshot(root), before, "{response}");
    response["error"].clone()
}

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
}

fn human(root: &Path, args: &[&str]) -> String {
    let output = Command::new(binary())
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn agents_block(root: &Path) -> String {
    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    let start = agents.find("<!-- vrdx:start -->").unwrap();
    let end = agents.find("<!-- vrdx:end -->").unwrap();
    assert!(start < end);
    assert_eq!(agents.matches("<!-- vrdx:start -->").count(), 1);
    agents.get(start..end).unwrap().to_owned()
}

#[test]
fn fresh_project_gets_skill_symlink_and_agents_file_then_stays_unchanged() {
    let root = TempDir::new().unwrap();
    let data = init(root.path(), &[]);
    assert_eq!(data["dry_run"], false);
    assert_eq!(data["collection"], "decisions");
    assert!(
        statuses(&data)
            .iter()
            .all(|(_, status)| status == "created"),
        "{data}"
    );
    assert_eq!(
        statuses(&data)
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        [SKILL, ONBOARDING, LINK, "AGENTS.md"]
    );
    let skill = fs::read_to_string(root.path().join(SKILL)).unwrap();
    assert_eq!(skill, include_str!("../.agents/skills/vrdx/SKILL.md"));
    assert!(root.path().join(ONBOARDING).is_file());
    let link = root.path().join(LINK);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_link(&link).unwrap(),
        Path::new("../../.agents/skills/vrdx")
    );
    assert_eq!(
        fs::read_to_string(link.join("SKILL.md")).unwrap(),
        skill,
        "Claude Code reads the skill through the link"
    );
    let block = agents_block(root.path());
    assert!(block.contains("`decisions/`"));
    assert!(!block.contains("--dir"));
    assert!(block.contains(SKILL));
    assert_eq!(data["onboarding"]["candidates"], serde_json::json!([]));
    assert_eq!(data["onboarding"]["collection_needs_import"], false);
    assert!(!root.path().join("decisions").exists());

    let again = init(root.path(), &[]);
    assert!(
        statuses(&again)
            .iter()
            .all(|(_, status)| status == "unchanged"),
        "{again}"
    );
}

#[test]
fn existing_agents_content_is_preserved_and_the_block_is_replaced_in_place() {
    let root = TempDir::new().unwrap();
    let original = "# Project\n\nKeep this line.\n\n## Testing\nRun the tests.";
    fs::write(root.path().join("AGENTS.md"), original).unwrap();
    let data = init(root.path(), &[]);
    assert!(
        statuses(&data)
            .iter()
            .any(|(path, status)| path == "AGENTS.md" && status == "updated")
    );
    let agents = fs::read_to_string(root.path().join("AGENTS.md")).unwrap();
    assert!(agents.starts_with(original));
    assert!(agents.contains("\n\n<!-- vrdx:start -->"));
    assert!(agents.ends_with("<!-- vrdx:end -->\n"));

    let edited = agents.replace(
        "<!-- vrdx:end -->\n",
        "<!-- vrdx:end -->\n\n## After\nTail.\n",
    );
    fs::write(root.path().join("AGENTS.md"), &edited).unwrap();
    let stale = edited.replace("Consequential", "Stale");
    fs::write(root.path().join("AGENTS.md"), &stale).unwrap();
    let data = init(root.path(), &[]);
    assert!(
        statuses(&data)
            .iter()
            .any(|(path, status)| path == "AGENTS.md" && status == "updated")
    );
    assert_eq!(
        fs::read_to_string(root.path().join("AGENTS.md")).unwrap(),
        edited
    );
}

#[test]
fn custom_collection_directory_is_named_in_the_block() {
    let root = TempDir::new().unwrap();
    let data = init(root.path(), &["--dir", "docs/decisions"]);
    assert_eq!(data["collection"], "docs/decisions");
    let block = agents_block(root.path());
    assert!(block.contains("`docs/decisions/`"));
    assert!(block.contains("--dir docs/decisions"));

    let spaced = TempDir::new().unwrap();
    init(spaced.path(), &["--dir", "docs/architecture decisions"]);
    assert!(agents_block(spaced.path()).contains("--dir 'docs/architecture decisions'"));
}

#[test]
fn dry_run_reports_without_writing() {
    let root = TempDir::new().unwrap();
    let data = init(root.path(), &["--dry-run"]);
    assert_eq!(data["dry_run"], true);
    assert_eq!(statuses(&data).len(), 4);
    assert!(
        statuses(&data)
            .iter()
            .all(|(_, status)| status == "created")
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}

/// The head of SKILL.md and onboarding.md as shipped unchanged from 0.4.0 to 0.4.4.
const RELEASED_SKILL: &str = "---\nname: vrdx\ndescription: Consult and record engineering decisions.\nlicense: MIT\nmetadata:\n  vrdx-skill: \"1\"\n---\n\n# Decisions with vrdx\n";
const RELEASED_ONBOARDING: &str = "# Onboarding existing decisions\n\nUse this once when a project adopts vrdx and already has decisions written down:\n";

#[test]
fn older_skill_content_is_updated_and_a_copied_claude_skill_is_refreshed() {
    let root = TempDir::new().unwrap();
    write(root.path(), SKILL, RELEASED_SKILL);
    fs::create_dir_all(root.path().join(LINK)).unwrap();
    let data = init(root.path(), &[]);
    let statuses = statuses(&data);
    assert!(statuses.contains(&(SKILL.to_owned(), "updated".to_owned())));
    assert!(statuses.contains(&(format!("{LINK}/SKILL.md"), "created".to_owned())));
    assert!(!statuses.iter().any(|(path, _)| path == LINK));
    assert!(
        root.path()
            .join(LINK)
            .join("references/onboarding.md")
            .is_file()
    );
    assert_eq!(
        fs::read_to_string(root.path().join(SKILL)).unwrap(),
        fs::read_to_string(root.path().join(LINK).join("SKILL.md")).unwrap()
    );
}

#[test]
fn conflicts_abort_before_any_write() {
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join(".claude/skills")).unwrap();
    fs::write(root.path().join(LINK), "not a directory").unwrap();
    let (code, response) = run(root.path(), &["init"]);
    assert_eq!(code, 3, "{response}");
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "conflict");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap()
            .contains(LINK)
    );
    let hint = response["error"]["hint"].as_str().unwrap();
    assert!(hint.contains("Move or rename"), "{hint}");
    assert!(!hint.contains("identity"), "{hint}");
    assert!(!root.path().join(".agents").exists());
    assert!(!root.path().join("AGENTS.md").exists());

    fs::remove_file(root.path().join(LINK)).unwrap();
    for agents in [
        "<!-- vrdx:end -->\n",
        "<!-- vrdx:start -->\na\n<!-- vrdx:end -->\n<!-- vrdx:start -->\nb\n<!-- vrdx:end -->\n",
    ] {
        fs::write(root.path().join("AGENTS.md"), agents).unwrap();
        let (code, response) = run(root.path(), &["init"]);
        assert_eq!(code, 3, "{response}");
        assert!(!root.path().join(".agents").exists());
    }
}

#[test]
fn onboarding_hints_report_known_folders_and_foreign_markdown() {
    let root = TempDir::new().unwrap();
    for folder in [
        "docs/adr",
        "docs/architecture/decisions",
        "architecture/decisions",
        "decisions",
    ] {
        fs::create_dir_all(root.path().join(folder)).unwrap();
    }
    fs::write(
        root.path().join("decisions/0001-use-postgres.md"),
        "# 1. Use Postgres\n\nAccepted.\n",
    )
    .unwrap();
    let data = init(root.path(), &["--dry-run"]);
    assert_eq!(
        data["onboarding"]["candidates"],
        serde_json::json!([
            "docs/adr",
            "docs/architecture/decisions",
            "architecture/decisions"
        ])
    );
    assert_eq!(data["onboarding"]["collection_needs_import"], true);

    let data = init(root.path(), &["--dry-run", "--dir", "docs/adr"]);
    assert_eq!(
        data["onboarding"]["candidates"],
        serde_json::json!(["docs/architecture/decisions", "architecture/decisions"])
    );
    assert_eq!(data["onboarding"]["collection_needs_import"], false);
    let text = human(root.path(), &["init", "--dry-run"]);
    assert!(
        text.contains("Existing decision folders found: docs/adr, docs/architecture/decisions, architecture/decisions. If they are not imported yet, ask your agent to import them."),
        "{text}"
    );
}

#[test]
fn bundled_skill_follows_the_agent_skills_format() {
    let skill = include_str!("../.agents/skills/vrdx/SKILL.md");
    let frontmatter = skill
        .strip_prefix("---\n")
        .unwrap()
        .split("\n---\n")
        .next()
        .unwrap();
    let field = |key: &str| {
        frontmatter
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{key}: ")))
            .unwrap()
            .trim()
            .to_owned()
    };
    assert_eq!(field("name"), "vrdx", "name must match the directory");
    let description = field("description");
    assert!(!description.is_empty() && description.chars().count() <= 1024);
    assert!(
        description.contains("Not for"),
        "trigger needs an exclusion"
    );
    assert!(skill.lines().count() < 80, "the skill stays concise");
    assert!(skill.contains("references/onboarding.md"));
}

#[cfg(unix)]
#[test]
fn a_failed_write_keeps_the_existing_agents_file() {
    let root = TempDir::new().unwrap();
    init(root.path(), &[]);
    let original = format!(
        "# Project\n\n{}\n{START}\nStale. See `{SKILL}`.\n{END}\n",
        "Keep this line.\n".repeat(200)
    );
    write(root.path(), "AGENTS.md", &original);
    let before = snapshot(root.path());
    // Files may not grow past one block; ignoring the signal turns that into a write error.
    let output = Command::new("sh")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1; exec \"$0\" init --dir decisions --json",
        ])
        .arg(binary())
        .current_dir(root.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(snapshot(root.path()), before);
    init(root.path(), &["--dir", "decisions"]);
    assert!(read(root.path(), "AGENTS.md").contains("Keep this line.\n"));
}

#[cfg(unix)]
#[test]
fn updates_keep_permissions_and_new_files_follow_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let root = TempDir::new().unwrap();
    write(root.path(), "AGENTS.md", "# Project\n");
    let agents = root.path().join("AGENTS.md");
    fs::set_permissions(&agents, fs::Permissions::from_mode(0o640)).unwrap();
    let status = Command::new("sh")
        .args(["-c", "umask 027; exec \"$0\" init --json"])
        .arg(binary())
        .current_dir(root.path())
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    assert_eq!(mode(&agents), 0o640);
    assert_eq!(mode(&root.path().join(SKILL)), 0o640);

    fs::set_permissions(&agents, fs::Permissions::from_mode(0o444)).unwrap();
    init(root.path(), &[]);
    let error = refused(root.path(), &["--dir", "docs/decisions"], 3);
    assert!(error["message"].as_str().unwrap().contains("read-only"));
}

#[cfg(target_os = "macos")]
#[test]
fn updates_keep_access_control_lists_and_extended_attributes() {
    let tool = |program: &str, args: &[&str], path: &Path| {
        let output = Command::new(program).args(args).arg(path).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let rules = |path: &Path| -> Vec<String> {
        tool("/bin/ls", &["-le"], path)
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect()
    };
    let root = TempDir::new().unwrap();
    let agents = root.path().join("AGENTS.md");
    write(root.path(), "AGENTS.md", "# Project\n");
    tool("/bin/chmod", &["+a", "everyone allow read,write"], &agents);
    tool(
        "/usr/bin/xattr",
        &["-w", "io.nheer.vrdx-test", "kept"],
        &agents,
    );
    let before = rules(&agents);
    assert_eq!(before.len(), 1, "{before:?}");
    init(root.path(), &[]);
    assert!(read(root.path(), "AGENTS.md").contains(START));
    assert_eq!(rules(&agents), before);
    let attribute = tool("/usr/bin/xattr", &["-p", "io.nheer.vrdx-test"], &agents);
    assert_eq!(attribute, "kept\n");

    // A rule against writing stops init before its first write.
    let root = TempDir::new().unwrap();
    let agents = root.path().join("AGENTS.md");
    write(root.path(), "AGENTS.md", "# Project\n");
    tool("/bin/chmod", &["+a", "everyone deny write"], &agents);
    let error = refused(root.path(), &[], 3);
    assert!(
        error["message"].as_str().unwrap().starts_with("AGENTS.md"),
        "{error}"
    );
    assert_eq!(rules(&agents).len(), 1);

    // A rule against deleting also stops the replacement, and leaves no temporary file.
    let root = TempDir::new().unwrap();
    init(root.path(), &[]);
    let agents = root.path().join("AGENTS.md");
    tool("/bin/chmod", &["+a", "everyone deny delete"], &agents);
    let error = refused(root.path(), &["--dir", "docs/decisions"], 1);
    assert!(
        error["message"].as_str().unwrap().starts_with("AGENTS.md"),
        "{error}"
    );
    assert_eq!(rules(&agents).len(), 1);
    tool("/bin/chmod", &["-N"], &agents);
}

#[cfg(unix)]
#[test]
fn folders_that_do_not_accept_files_are_found_before_the_first_write() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    for (folder, blocked) in [
        (".claude", LINK),
        (".agents/skills/vrdx/references", ONBOARDING),
        ("", "AGENTS.md"),
    ] {
        let root = TempDir::new().unwrap();
        init(root.path(), &[]);
        fs::remove_file(root.path().join(blocked)).unwrap();
        // SKILL.md comes first, so a late failure would leave it behind.
        fs::remove_file(root.path().join(SKILL)).unwrap();
        if blocked == LINK {
            fs::remove_dir(root.path().join(".claude/skills")).unwrap();
        }
        let locked = root.path().join(folder);
        mode(&locked, 0o555);
        for args in [&[][..], &["--dry-run"]] {
            let error = refused(root.path(), args, 3);
            let message = error["message"].as_str().unwrap();
            assert!(message.contains(blocked), "{message}");
            assert!(message.contains("not writable"), "{message}");
            assert!(message.starts_with(folder), "{message}");
            assert!(
                error["hint"].as_str().unwrap().contains("vrdx init again"),
                "{error}"
            );
        }
        mode(&locked, 0o755);
        init(root.path(), &[]);
    }
}

#[cfg(unix)]
#[test]
fn a_committed_claude_link_works_before_the_skill_exists() {
    let root = TempDir::new().unwrap();
    let link = root.path().join(LINK);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/vrdx", &link).unwrap();
    let data = init(root.path(), &[]);
    assert!(statuses(&data).contains(&(LINK.to_owned(), "unchanged".to_owned())));
    assert_eq!(
        read(root.path(), &format!("{LINK}/SKILL.md")),
        BUNDLED_SKILL
    );
}

#[cfg(unix)]
#[test]
fn symlinked_folders_that_leave_the_project_are_refused() {
    use std::os::unix::fs::symlink;
    for (link, target) in [
        (".agents", "../shared"),
        (".agents/skills", "../../shared"),
        (".agents/skills/vrdx", "../../../shared"),
        (".agents/skills/vrdx/references", "../../../../shared"),
        (".claude", "../shared"),
        (".claude/skills", "../../shared"),
        (".claude/skills", "../missing"),
    ] {
        let outer = TempDir::new().unwrap();
        fs::create_dir(outer.path().join("shared")).unwrap();
        let root = outer.path().join("project");
        let path = root.join(link);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(target, &path).unwrap();
        let before = snapshot(outer.path());
        let error = refused(&root, &[], 3);
        assert_eq!(error["code"], "conflict");
        let message = error["message"].as_str().unwrap();
        assert!(message.starts_with(&format!("{link}: ")), "{message}");
        assert_eq!(snapshot(outer.path()), before, "{link}");
    }
}

#[cfg(unix)]
#[test]
fn symlinked_folders_inside_the_project_work_only_when_the_skill_is_reachable() {
    use std::os::unix::fs::symlink;
    // (existing directory, link, target)
    for (directory, link, target) in [
        ("shared", ".agents", "shared"),
        ("shared/skills", ".claude", "shared"),
        (".agents", ".claude", ".agents"),
        (".claude/skills/vrdx", ".agents", ".claude"),
        (".agents/skills", ".claude/skills", "../.agents/skills"),
    ] {
        let root = TempDir::new().unwrap();
        fs::create_dir_all(root.path().join(directory)).unwrap();
        let path = root.path().join(link);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(target, &path).unwrap();
        init(root.path(), &[]);
        for path in [SKILL, ".claude/skills/vrdx/SKILL.md"] {
            assert_eq!(read(root.path(), path), BUNDLED_SKILL, "{link}: {path}");
        }
        let again = init(root.path(), &[]);
        assert!(
            statuses(&again).iter().all(|(_, s)| s == "unchanged"),
            "{link}: {again}"
        );
    }

    // One onboarding file with two paths is written once, when it is created and when it changes.
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join(".agents/skills/vrdx/references")).unwrap();
    fs::create_dir_all(root.path().join(LINK)).unwrap();
    symlink(
        "../../../.agents/skills/vrdx/references",
        root.path().join(LINK).join("references"),
    )
    .unwrap();
    init(root.path(), &[]);
    write(
        root.path(),
        ONBOARDING,
        &format!("{BUNDLED_ONBOARDING}\nOld\n"),
    );
    init(root.path(), &[]);
    for path in [ONBOARDING, ".claude/skills/vrdx/references/onboarding.md"] {
        assert_eq!(read(root.path(), path), BUNDLED_ONBOARDING, "{path}");
    }

    // From shared/ the relative link would point outside the project.
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("shared")).unwrap();
    fs::create_dir(root.path().join(".claude")).unwrap();
    symlink("../shared", root.path().join(".claude/skills")).unwrap();
    let error = refused(root.path(), &[], 3);
    assert!(error["message"].as_str().unwrap().starts_with(LINK));

    // The same link text left behind by an older version is broken, not "unchanged".
    symlink("../../.agents/skills/vrdx", root.path().join("shared/vrdx")).unwrap();
    refused(root.path(), &[], 3);
}

#[test]
fn unrelated_files_in_the_skill_folders_are_never_overwritten() {
    let unrelated =
        "---\nname: vrdx\ndescription: My own notes.\n---\n\nvrdx-skill: not metadata\n";
    for path in [
        SKILL.to_owned(),
        ONBOARDING.to_owned(),
        format!("{LINK}/SKILL.md"),
        format!("{LINK}/references/onboarding.md"),
    ] {
        for content in [
            unrelated,
            "",
            "# Onboarding new colleagues\n",
            // The key is only text in a block scalar.
            "---\nname: mine\ndescription: |\n  vrdx-skill: \"1\"\n---\n\nMine.\n",
            "---\nname: mine\nmetadata:\n  note: |\n    vrdx-skill: \"1\"\n---\n\nMine.\n",
            "---\nname: mine\ndescription: |\n  metadata:\n    vrdx-skill: \"1\"\n---\n\nMine.\n",
            "---\nname: mine\nmetadata:\n  note: \"text\n  vrdx-skill: sample\"\n---\n\nMine.\n",
            "---\nname: mine\nmetadata:\n  note: {a: b,\n  vrdx-skill: c}\n---\n\nMine.\n",
            // Another skill may name vrdx in its own metadata.
            "---\nname: mine\nmetadata:\n  vrdx-skill: \"1\"\n---\n\nMine.\n",
            // The front matter never ends.
            "---\nname: mine\nmetadata:\n  vrdx-skill: \"1\"\n\nMine.\n",
            // The released title alone does not prove anything.
            "# Onboarding existing decisions\n\nHow our team moved to vrdx.\n",
            "# Notes\n\n<!-- vrdx:onboarding -->\n",
        ] {
            let root = TempDir::new().unwrap();
            write(root.path(), &path, content);
            let error = refused(root.path(), &[], 3);
            assert_eq!(error["code"], "conflict");
            assert!(error["message"].as_str().unwrap().contains(&path));
            assert!(error["hint"].as_str().unwrap().contains("Move or rename"));
        }
    }
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join(".agents/skills/vrdx")).unwrap();
    fs::write(root.path().join(SKILL), [0xff, 0xfe]).unwrap();
    refused(root.path(), &[], 3);
}

#[test]
fn released_and_locally_edited_skill_files_are_upgraded() {
    for (skill, onboarding) in [
        (RELEASED_SKILL.to_owned(), RELEASED_ONBOARDING.to_owned()),
        (
            RELEASED_SKILL.replace('\n', "\r\n"),
            RELEASED_ONBOARDING.replace('\n', "\r\n"),
        ),
        (
            format!("{BUNDLED_SKILL}\nLocal note.\n"),
            format!("{BUNDLED_ONBOARDING}\nLocal note.\n"),
        ),
        (
            RELEASED_SKILL.replace(
                "  vrdx-skill: \"1\"\n",
                "  vrdx-skill: \"1\"\n  owner: Kim\n",
            ),
            format!("\u{feff}{BUNDLED_ONBOARDING}"),
        ),
    ] {
        let root = TempDir::new().unwrap();
        for folder in [".agents/skills/vrdx", LINK] {
            write(root.path(), &format!("{folder}/SKILL.md"), &skill);
            write(
                root.path(),
                &format!("{folder}/references/onboarding.md"),
                &onboarding,
            );
        }
        write(root.path(), &format!("{LINK}/notes.md"), "mine");
        let data = init(root.path(), &[]);
        assert_eq!(
            statuses(&data)
                .iter()
                .filter(|(_, status)| status == "updated")
                .count(),
            4,
            "{data}"
        );
        for folder in [".agents/skills/vrdx", LINK] {
            assert_eq!(
                read(root.path(), &format!("{folder}/SKILL.md")),
                BUNDLED_SKILL
            );
            assert_eq!(
                read(root.path(), &format!("{folder}/references/onboarding.md")),
                BUNDLED_ONBOARDING
            );
        }
        assert_eq!(read(root.path(), &format!("{LINK}/notes.md")), "mine");
    }
}

#[test]
fn markers_in_prose_and_code_blocks_are_not_the_managed_block() {
    let examples = [
        format!("Inline `{START}` keep `{END}` text.\n"),
        format!("```html\n{START}\nkeep\n{END}\n```\n"),
        format!("~~~~\n```\n~~~\n{START}\nkeep\n{END}\n~~~~\n"),
        format!("- ```\n  {START}\n  keep\n  {END}\n  ```\n"),
        format!("> ```\n> {START}\n\nAfter the quote.\n"),
        format!("~~~md\n    ~~~\n{START}\nkeep\n{END}\n~~~\n"),
        format!("```md\n``` not a closing line\n{START}\nkeep\n{END}\n```\n"),
    ];
    for example in examples {
        let root = TempDir::new().unwrap();
        let original = format!("# Project\n\n{example}\nTail.\n");
        write(root.path(), "AGENTS.md", &original);
        init(root.path(), &[]);
        let agents = read(root.path(), "AGENTS.md");
        let block = agents.strip_prefix(&original).expect(&agents);
        assert!(block.starts_with(&format!("\n{START}\n")), "{agents}");

        // A live block next to the example is the one that gets refreshed.
        write(
            root.path(),
            "AGENTS.md",
            &agents.replace("Consequential", "Stale"),
        );
        init(root.path(), &[]);
        assert_eq!(read(root.path(), "AGENTS.md"), agents);
    }
}

#[test]
fn ambiguous_markers_are_refused() {
    for agents in [
        format!("{START}\nno end\n"),
        format!("{END}\n{START}\n"),
        format!("{START}\na\n{START}\nb\n{END}\n"),
        format!("{START}\n```\n{END}\n```\n"),
        format!("text {START}\nkeep\n{END}\n"),
        format!("    {START}\n    keep\n    {END}\n"),
        format!(" {START}\n KEEP\n {END}\n"),
        format!("   {START}\nKEEP\n   {END}\n"),
        format!("{START}\nkeep\n {END}\n"),
        format!("- item\n\n  {START}\n  keep\n  {END}\n"),
        format!("<pre>\n{START}\nkeep\n{END}\n</pre>\n"),
        format!("<div>\n{START}\nkeep\n{END}\n</div>\n"),
        // Content that is not from vrdx, also where HTML looks finished to the parser.
        format!("{START}\nkeep\n{END}\n"),
        format!("<details>\n<summary>Example</summary>\n\n{START}\nkeep\n{END}\n\n</details>\n"),
        "Text\n\n<!-- never closed\n".to_owned(),
        format!("```\nnever closed\n{START}\nkeep\n{END}\n"),
        "```\nnever closed\n".to_owned(),
    ] {
        let root = TempDir::new().unwrap();
        write(root.path(), "AGENTS.md", &agents);
        // Naming the folder must not make vrdx less careful.
        for args in [&[][..], &["--dir", "decisions"]] {
            let error = refused(root.path(), args, 3);
            assert_eq!(error["code"], "conflict", "{agents}");
            assert!(
                error["hint"].as_str().unwrap().contains("vrdx:start"),
                "{error}"
            );
        }
    }
}

#[test]
fn a_byte_order_mark_is_kept_and_does_not_hide_a_fence_or_the_block() {
    let example = format!("\u{feff}```md\n{START}\nkeep\n{END}\n```\n");
    let root = TempDir::new().unwrap();
    write(root.path(), "AGENTS.md", &example);
    init(root.path(), &["--dir", "decisions"]);
    let agents = read(root.path(), "AGENTS.md");
    assert!(
        agents.starts_with(&format!("{example}\n{START}\n")),
        "{agents:?}"
    );

    let fresh = TempDir::new().unwrap();
    init(fresh.path(), &[]);
    let block = read(fresh.path(), "AGENTS.md");
    let current = format!("\u{feff}{block}\nTail.\n");
    let stale = current.replace("Consequential", "Stale");
    write(root.path(), "AGENTS.md", &stale);
    init(root.path(), &[]);
    assert_eq!(read(root.path(), "AGENTS.md"), current);
}

/// The blocks written by 0.4.0 to 0.4.4 are replaced, also after small local edits.
#[test]
fn released_blocks_are_updated_in_place() {
    for (folder, scope) in [
        ("decisions", ""),
        (
            "docs/decisions",
            " Pass `--dir docs/decisions` to every vrdx command.",
        ),
    ] {
        let released = format!(
            "{START}\n## Decisions\n\nConsequential engineering decisions live in `{folder}/` as vrdx records.{scope} \
Before a choice with lasting consequences, run `vrdx context \"<question>\" --json`. \
After the user agrees, record it with `vrdx new --from-json - --json` as described by `vrdx guide --json`. \
The full workflow is in `.agents/skills/vrdx/SKILL.md`.\n{END}\n"
        );
        for block in [
            released.clone(),
            released.replace("Before a choice", "Ask Kim first. Before a choice"),
            released.replace(
                "Consequential",
                "Kim keeps notes live in `notes/`. Consequential",
            ),
            released.replace("live in", "live\nin"),
            released.replace(&format!("\n{END}"), &format!("\n\n- A note.\n\n{END}")),
        ] {
            let root = TempDir::new().unwrap();
            let (before, after) = ("# Project\n\nRules.\n\n", "\n## After\n\nTail.\n");
            write(root.path(), "AGENTS.md", &format!("{before}{block}{after}"));
            let data = init(root.path(), &[]);
            assert_eq!(data["collection"], folder);
            let updated = format!("{}{END}\n", agents_block(root.path()));
            assert!(updated.contains("The JSON input"), "{updated}");
            assert!(!updated.contains("Kim") && !updated.contains("A note"));
            assert_eq!(
                read(root.path(), "AGENTS.md"),
                format!("{before}{updated}{after}")
            );
        }
    }
}

#[test]
fn crlf_agents_files_stay_crlf() {
    let root = TempDir::new().unwrap();
    let original = "# Project\r\n\r\nKeep.\r\n";
    write(root.path(), "AGENTS.md", original);
    init(root.path(), &[]);
    let agents = read(root.path(), "AGENTS.md");
    assert!(agents.starts_with(&format!("{original}\r\n{START}\r\n")));
    assert!(!agents.replace("\r\n", "").contains('\n'), "{agents:?}");
    assert!(
        statuses(&init(root.path(), &[]))
            .iter()
            .all(|(_, status)| status == "unchanged")
    );

    // An older version wrote its block with LF into a CRLF file.
    let tail = format!("{}\r\n## After\r\n", "\r\nMore.".repeat(30));
    let lf_block = agents_block(root.path()).replace("\r\n", "\n");
    write(
        root.path(),
        "AGENTS.md",
        &format!("{original}\r\n{lf_block}{END}\n{tail}"),
    );
    init(root.path(), &[]);
    assert_eq!(read(root.path(), "AGENTS.md"), format!("{agents}{tail}"));
}

#[test]
fn a_collection_that_would_contain_managed_markdown_is_refused() {
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    let absolute = root.path().display().to_string();
    for folder in [
        ".",
        "./",
        "docs/..",
        &absolute,
        ".agents/skills/vrdx",
        ".agents/skills/vrdx/references",
        LINK,
        ".claude/skills/vrdx/references",
        "AGENTS.md",
        "AGENTS.md/records",
        ".agents/skills/vrdx/SKILL.md",
        // The same places on file systems that ignore case.
        "agents.md",
        ".Agents/skills/VRDX",
        ".Claude/Skills/vrdx/References",
    ] {
        let error = refused(root.path(), &["--dir", folder], 2);
        assert_eq!(error["code"], "usage", "{folder}");
        assert!(
            error["hint"]
                .as_str()
                .unwrap()
                .contains("--dir docs/decisions"),
            "{error}"
        );
    }
}

#[test]
fn a_collection_path_that_is_not_a_folder_is_refused() {
    let root = TempDir::new().unwrap();
    write(root.path(), "notes.txt", "mine\n");
    for folder in ["notes.txt", "notes.txt/decisions"] {
        let error = refused(root.path(), &["--dir", folder], 3);
        assert_eq!(error["code"], "conflict");
        assert!(
            error["message"].as_str().unwrap().contains("notes.txt"),
            "{error}"
        );
    }
}

/// The command in the block must work when an agent copies it.
#[cfg(unix)]
#[test]
fn a_folder_that_starts_with_a_dash_gets_a_command_that_works() {
    for (folder, flag) in [("-adr", "--dir=-adr"), ("-old adr", "--dir='-old adr'")] {
        let root = TempDir::new().unwrap();
        init(root.path(), &[&format!("--dir={folder}")]);
        let block = agents_block(root.path());
        assert!(block.contains(&format!("Pass `{flag}` to")), "{block}");
        shell(root.path(), &format!("vrdx {flag} new Test --json"));
        assert!(root.path().join(folder).is_dir());
        assert_eq!(init(root.path(), &[])["collection"], folder);
    }
}

#[test]
fn a_plain_rerun_keeps_the_folder_named_in_the_block() {
    for folder in ["docs/decisions", "docs/architecture decisions"] {
        let root = TempDir::new().unwrap();
        let first = init(root.path(), &["--dir", folder]);
        assert_eq!(first["collection_kept"], false);
        let block = agents_block(root.path());
        let again = init(root.path(), &[]);
        assert_eq!(again["collection"], folder);
        assert_eq!(again["collection_kept"], true);
        assert_eq!(agents_block(root.path()), block);
        let text = human(root.path(), &["init"]);
        assert!(
            text.contains(&format!("Kept the folder named in AGENTS.md: {folder}/.")),
            "{text}"
        );
        // An explicit folder still wins, on either side of the command.
        let (_, response) = run(root.path(), &["--dir", "decisions/", "init"]);
        assert_eq!(response["data"]["collection"], "decisions");
        assert_eq!(response["data"]["collection_kept"], false);
        assert!(!agents_block(root.path()).contains("--dir"));
    }

    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "AGENTS.md",
        &format!("{START}\nOur records are in docs/choices, see `{SKILL}`.\n{END}\n"),
    );
    let error = refused(root.path(), &[], 3);
    assert!(error["hint"].as_str().unwrap().contains("--dir"), "{error}");
    init(root.path(), &["--dir", "docs/choices"]);
}

/// The shell block in a bundled document that contains `needle`, without list indentation.
#[cfg(unix)]
fn documented(document: &str, needle: &str) -> String {
    document
        .split("```sh\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .find(|block| block.contains(needle))
        .unwrap()
        .lines()
        .fold(String::new(), |script, line| {
            script + line.trim_start() + "\n"
        })
}

/// Run a documented shell block with `vrdx` on PATH.
#[cfg(unix)]
fn attempt(root: &Path, script: &str) -> Output {
    let bin = TempDir::new().unwrap();
    std::os::unix::fs::symlink(binary(), bin.path().join("vrdx")).unwrap();
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap()
    );
    Command::new("sh")
        .args(["-c", script])
        .env("PATH", path)
        .current_dir(root)
        .output()
        .unwrap()
}

/// Run a documented shell block that must succeed and return each JSON reply.
#[cfg(unix)]
fn shell(root: &Path, script: &str) -> Vec<Value> {
    let output = attempt(root, &format!("set -e\n{script}"));
    assert!(output.status.success(), "{script}\n{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Fill the JSON line of a documented `new` command and run it.
#[cfg(unix)]
fn create(root: &Path, block: &str, fields: &Value) -> (String, String) {
    let template = block.lines().find(|line| line.starts_with('{')).unwrap();
    let mut input: Value = serde_json::from_str(template).unwrap();
    for (key, value) in fields.as_object().unwrap() {
        input[key] = value.clone();
    }
    let reply = shell(root, &block.replace(template, &input.to_string()));
    let decision = &reply[0]["data"]["decision"];
    (
        decision["id"].as_str().unwrap().to_owned(),
        decision["file"].as_str().unwrap().to_owned(),
    )
}

/// Edit one record header the way the documents describe it.
#[cfg(unix)]
fn edit(path: &Path, status: &str, relation: Option<(&str, &str)>) {
    let source = fs::read_to_string(path).unwrap();
    let mut parts = source.splitn(3, "+++\n");
    let (_, header, body) = (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    );
    let mut header: String = header
        .lines()
        .map(|line| {
            if line.starts_with("status = ") {
                format!("status = \"{status}\"\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    if let Some((key, id)) = relation {
        header += &[key, " = [\"", id, "\"]\n"].concat();
    }
    fs::write(path, format!("+++\n{header}+++\n{body}")).unwrap();
}

#[cfg(unix)]
#[test]
fn onboarding_steps_import_a_legacy_folder() {
    let legacy = [
        (
            "0001-use-mysql.md",
            "# 1. Use MySQL\n\nDate: 2021-02-03\n\nStatus: superseded by ADR 2\n",
        ),
        (
            "0002-use-postgres.md",
            "# 2. Use Postgres\n\nDate: 2022-03-04\n\nStatus: accepted\n",
        ),
    ];
    // Old files beside the collection, and old files in the collection folder itself.
    for folder in ["docs/adr", "decisions"] {
        let root = TempDir::new().unwrap();
        for (file, content) in legacy {
            write(root.path(), &format!("{folder}/{file}"), content);
        }
        init(root.path(), &[]);
        if folder == "decisions" {
            let (code, response) = run(root.path(), &["new", "Refused"]);
            assert_eq!(code, 1);
            assert_eq!(response["error"]["code"], "invalid_collection");
        }

        let new = documented(BUNDLED_ONBOARDING, "new --from-json");
        let (old_id, old_file) = create(
            root.path(),
            &new,
            &serde_json::json!({"title":"Use MySQL","date":"2021-02-03","status":"accepted"}),
        );
        let (_, new_file) = create(
            root.path(),
            &new,
            &serde_json::json!({"title":"Use Postgres","date":"2022-03-04","status":"accepted"}),
        );
        let staging = root.path().join("decisions-import");
        edit(&staging.join(old_file), "superseded", None);
        edit(
            &staging.join(&new_file),
            "accepted",
            Some(("supersedes", &old_id)),
        );
        let checked = shell(
            root.path(),
            &documented(BUNDLED_ONBOARDING, "decisions-import validate"),
        );
        assert_eq!(checked[0]["data"]["valid"], true);

        let mut originals = folder;
        if folder == "decisions" {
            originals = "docs/adr-original";
            fs::create_dir_all(root.path().join("docs")).unwrap();
            fs::rename(root.path().join(folder), root.path().join(originals)).unwrap();
        }
        // A record that was already in the collection has the name of an imported one.
        let switch = documented(BUNDLED_ONBOARDING, "rmdir");
        let (_, existing) = run(root.path(), &["new", "Already here"]);
        let existing = root.path().join(existing["data"]["path"].as_str().unwrap());
        let taken = root.path().join("decisions").join(&new_file);
        fs::rename(existing, &taken).unwrap();
        let before = snapshot(root.path());
        for strict in ["", "set -e\n"] {
            let output = attempt(root.path(), &format!("{strict}{switch}"));
            assert!(!output.status.success(), "{output:?}");
            let message = String::from_utf8(output.stderr).unwrap();
            assert!(
                message.contains(&format!("decisions/{new_file}")),
                "{message}"
            );
            assert_eq!(snapshot(root.path()), before);
        }
        // The guide says how to choose another name; the record must stay visible.
        assert!(BUNDLED_ONBOARDING.contains("`-2` before `.md`"));
        let renamed = new_file.replace(".md", "-2.md");
        fs::rename(staging.join(&new_file), staging.join(renamed)).unwrap();
        let switched = shell(root.path(), &switch);
        assert_eq!(switched.last().unwrap()["data"]["valid"], true);
        assert_eq!(switched.last().unwrap()["data"]["records"], 3);
        assert!(!staging.exists());
        assert!(fs::read_to_string(taken).unwrap().contains("Already here"));

        let (_, chain) = run(root.path(), &["chain", &old_id]);
        assert_eq!(chain["data"]["chain"][0]["status"], "superseded");
        assert_eq!(chain["data"]["chain"][0]["date"], "2021-02-03");
        assert_eq!(chain["data"]["terminal"]["title"], "Use Postgres");
        assert_eq!(chain["data"]["terminal"]["applies"], true);
        for (file, content) in legacy {
            assert_eq!(read(root.path(), &format!("{originals}/{file}")), content);
        }
    }
}

#[cfg(unix)]
#[test]
fn skill_steps_replace_a_decision_and_suggest_a_change() {
    for line in [
        "`status = \"superseded\"`",
        "`supersedes = [\"FULL_OLD_ID\"]`",
        "`related_to = [\"FULL_OLD_ID\"]`",
    ] {
        assert!(BUNDLED_SKILL.contains(line), "{line}");
    }
    assert!(BUNDLED_SKILL.contains("Report the ID, status and `path` from the reply."));
    assert!(!BUNDLED_SKILL.contains("decisions/<file>"));
    let root = TempDir::new().unwrap();
    let new = documented(BUNDLED_SKILL, "new --from-json");
    let accepted = |title: &str| serde_json::json!({"title":title,"status":"accepted"});
    let (old_id, old_file) = create(root.path(), &new, &accepted("Cache for an hour"));
    let (new_id, new_file) = create(root.path(), &new, &accepted("Cache for one minute"));
    let decisions = root.path().join("decisions");
    edit(&decisions.join(old_file), "superseded", None);
    edit(
        &decisions.join(&new_file),
        "accepted",
        Some(("supersedes", &old_id)),
    );
    let (code, response) = run(root.path(), &["validate"]);
    assert_eq!(code, 0, "{response}");
    let (_, chain) = run(root.path(), &["chain", &old_id]);
    assert_eq!(chain["data"]["terminal"]["id"], new_id.as_str());

    // Suggesting a change: proposed by default, linked without superseding.
    let (idea_id, idea_file) = create(
        root.path(),
        &new,
        &serde_json::json!({"title":"Stop caching"}),
    );
    let idea = decisions.join(idea_file);
    edit(&idea, "proposed", Some(("related_to", &new_id)));
    let (code, response) = run(root.path(), &["relations", &idea_id]);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["data"]["decision"]["status"], "proposed");
    let related = &response["data"]["relationships"][0];
    assert_eq!(related["relation"], "related_to");
    assert_eq!(related["decision"]["applies"], true);

    // The user agrees: accept it and make the two edits.
    edit(&idea, "accepted", Some(("supersedes", &new_id)));
    edit(&decisions.join(new_file), "superseded", None);
    let (code, response) = run(root.path(), &["chain", &old_id]);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["data"]["terminal"]["id"], idea_id.as_str());
}
