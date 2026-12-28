//! Public authoring contracts, recovery, formatting invariants and relocation.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Fixtures fail immediately on invalid setup or responses"
)]

use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

fn binary() -> std::ffi::OsString {
    std::env::var_os("VRDX_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into())
}
fn run(root: &Path, args: &[&str], input: Option<&str>) -> Output {
    let mut child = Command::new(binary())
        .args(["--dir", "decisions", "--json"])
        .args(args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    if let Some(input) = input {
        stdin.write_all(input.as_bytes()).unwrap();
    }
    drop(stdin);
    child.wait_with_output().unwrap()
}
fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["schema_version"], 1);
    result
}
fn success(root: &Path, args: &[&str], input: Option<&str>) -> Value {
    let output = run(root, args, input);
    let result = response(&output);
    assert!(output.status.success(), "{result}");
    assert_eq!(result["ok"], true);
    result["data"].clone()
}
fn payload() -> Value {
    json!({"title":"Cache for one minute","decision":"Cache successful reads for 60 seconds.","why":"Repeated reads are expensive.","consequences":["Fewer requests.","Stale reads for a minute."],"tags":["performance"]})
}

#[test]
fn guide_example_drives_creation_query_and_format_without_handcrafted_metadata() {
    let root = TempDir::new().unwrap();
    let guide = success(root.path(), &["guide"], None);
    let example = guide["new_input"]["example"].to_string();
    let created = success(root.path(), &["new", "--from-json", "-"], Some(&example));
    let record = &created["decision"];
    assert_eq!(record["status"], "proposed");
    assert_eq!(record["title"], guide["new_input"]["example"]["title"]);
    assert!(record["body"].as_str().unwrap().contains("## Why\n"));
    let id = record["id"].as_str().unwrap();
    assert_eq!(id.len(), 26);
    assert_eq!(
        success(root.path(), &["show", id], None)["decision"],
        *record
    );
    assert_eq!(success(root.path(), &["validate"], None)["valid"], true);
    assert_eq!(
        success(root.path(), &["fmt", "--check"], None)["files"],
        json!([])
    );
    let source = fs::read_to_string(
        root.path()
            .join("decisions")
            .join(record["file"].as_str().unwrap()),
    )
    .unwrap();
    assert!(!source.contains("related_to = []"));
    assert_eq!(guide["new_input"]["schema"]["additionalProperties"], false);
    for name in ["new", "prompt", "fmt", "validate", "guide"] {
        assert!(
            guide["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["name"] == name)
        );
        assert!(run(root.path(), &[name, "--help"], None).status.success());
    }
}

#[test]
fn malformed_json_and_conflicting_flags_never_create_a_collection() {
    let root = TempDir::new().unwrap();
    let mut unknown = payload();
    unknown["approval"] = json!("invented");
    let mut blank = payload();
    blank["why"] = json!(" \n ");
    let mut empty = payload();
    empty["consequences"] = json!([]);
    for input in [
        "{}".into(),
        "not json".into(),
        format!("{} {}", payload(), payload()),
        unknown.to_string(),
        blank.to_string(),
        empty.to_string(),
    ] {
        let output = run(root.path(), &["new", "--from-json", "-"], Some(&input));
        let result = response(&output);
        assert_eq!(output.status.code(), Some(2), "{result}");
        assert_eq!(result["error"]["code"], "invalid_input");
        assert!(result["error"]["hint"].as_str().unwrap().contains("guide"));
        assert!(!root.path().join("decisions").exists());
    }
    for args in [
        vec!["new", "Title", "--from-json", "-"],
        vec!["new", "--from-json", "-", "--tag", "x"],
        vec!["new", "Title", "--edit"],
    ] {
        let output = run(root.path(), &args, None);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(!root.path().join("decisions").exists());
    }
}

#[test]
fn json_file_input_and_copyable_prompt_are_composable() {
    let root = TempDir::new().unwrap();
    let prompt = success(root.path(), &["prompt", "Cache for one minute"], None);
    let text = prompt["prompt"].as_str().unwrap();
    assert!(text.contains("Cache for one minute"));
    assert!(text.contains("My notes:"));
    assert!(text.contains("vrdx new --from-json decision.json --json"));
    assert!(!root.path().join("decisions").exists());
    fs::write(root.path().join("input.json"), payload().to_string()).unwrap();
    let record = success(root.path(), &["new", "--from-json", "input.json"], None);
    assert_eq!(record["decision"]["title"], "Cache for one minute");
    let human = Command::new(binary())
        .args(["prompt", "Use local files"])
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(human.status.success());
    assert!(
        String::from_utf8(human.stdout)
            .unwrap()
            .starts_with("Help me capture")
    );
}

#[test]
fn bounded_json_input_rejects_wrong_types_null_and_invalid_encoding() {
    let root = TempDir::new().unwrap();
    let path = root.path().join("input.json");
    let mut inputs = vec![vec![b' '; 1_048_577], vec![0xff, 0xfe]];
    for (field, value) in [
        ("date", Value::Null),
        ("status", Value::Null),
        ("tags", json!("cache")),
    ] {
        let mut input = payload();
        input[field] = value;
        inputs.push(input.to_string().into_bytes());
    }
    for input in inputs {
        fs::write(&path, input).unwrap();
        let output = run(root.path(), &["new", "--from-json", "input.json"], None);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
        assert!(!root.path().join("decisions").exists());
    }
}

/// Runs vrdx under a umask, which safe Rust cannot set for a child directly.
#[cfg(unix)]
fn run_with_umask(root: &Path, umask: &str, args: &[&str]) {
    let output = Command::new("sh")
        .args(["-c", "umask \"$1\" && shift && exec \"$@\"", "sh", umask])
        .arg(binary())
        .args(args)
        .current_dir(root)
        .env("VISUAL", "true")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn new_records_follow_the_umask_and_formatting_keeps_existing_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for (umask, expected) in [("022", 0o644), ("002", 0o664), ("077", 0o600)] {
        for args in [&["new", "Shared"][..], &["new", "Edited", "--edit"]] {
            let root = TempDir::new().unwrap();
            run_with_umask(root.path(), umask, args);
            let path = fs::read_dir(root.path().join("decisions"))
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            assert_eq!(mode(&path), expected, "umask {umask}: {args:?}");
        }
    }
    let root = TempDir::new().unwrap();
    run_with_umask(root.path(), "022", &["new", "Existing"]);
    let path = fs::read_dir(root.path().join("decisions"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o664)).unwrap();
    let unformatted = fs::read_to_string(&path)
        .unwrap()
        .replace("title = ", "title=");
    fs::write(&path, &unformatted).unwrap();
    run_with_umask(root.path(), "077", &["fmt"]);
    assert_ne!(fs::read_to_string(&path).unwrap(), unformatted);
    assert_eq!(mode(&path), 0o664);
    // Special bits stay too, although writing to a file clears them.
    fs::write(&path, &unformatted).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o2775)).unwrap();
    let special = fs::metadata(&path).unwrap().permissions().mode();
    run_with_umask(root.path(), "077", &["fmt"]);
    assert_ne!(fs::read_to_string(&path).unwrap(), unformatted);
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode(), special);
}

/// Create two records that both need formatting and return their paths in file order.
#[cfg(unix)]
fn unformatted(root: &Path) -> Vec<std::path::PathBuf> {
    ["First", "Second"]
        .map(|title| {
            let created = success(root, &["new", title], None);
            let path = root.join(created["path"].as_str().unwrap());
            let source = fs::read_to_string(&path).unwrap();
            fs::write(&path, source.replace("title = ", "title=")).unwrap();
            path
        })
        .into()
}

#[cfg(unix)]
#[test]
fn formatting_refuses_read_only_records_before_the_first_write() {
    use std::os::unix::fs::PermissionsExt;
    let root = TempDir::new().unwrap();
    let paths = unformatted(root.path());
    let read = || -> Vec<_> { paths.iter().map(|path| fs::read(path).unwrap()).collect() };
    let before = read();
    fs::set_permissions(&paths[1], fs::Permissions::from_mode(0o444)).unwrap();
    let output = run(root.path(), &["fmt"], None);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = &response(&output)["error"];
    let name = paths[1].file_name().unwrap().to_str().unwrap();
    assert!(error["message"].as_str().unwrap().contains(name), "{error}");
    assert!(
        error["hint"].as_str().unwrap().contains("writable"),
        "{error}"
    );
    assert_eq!(read(), before);
    fs::set_permissions(&paths[1], fs::Permissions::from_mode(0o644)).unwrap();
    success(root.path(), &["fmt"], None);
    assert_ne!(read(), before);
}

#[cfg(target_os = "macos")]
#[test]
fn formatting_keeps_access_control_lists_and_respects_a_rule_against_writing() {
    let tool = |program: &str, args: &[&str], path: &Path| {
        let output = Command::new(program).args(args).arg(path).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let root = TempDir::new().unwrap();
    let paths = unformatted(root.path());
    let before = fs::read(&paths[0]).unwrap();
    tool("/bin/chmod", &["+a", "everyone allow read"], &paths[0]);
    tool("/bin/chmod", &["+a", "everyone deny write"], &paths[1]);
    let output = run(root.path(), &["fmt"], None);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(fs::read(&paths[0]).unwrap(), before);
    tool("/bin/chmod", &["-N"], &paths[1]);
    success(root.path(), &["fmt"], None);
    assert_ne!(fs::read(&paths[0]).unwrap(), before);
    let listed = tool("/bin/ls", &["-le"], &paths[0]);
    assert!(listed.contains("everyone allow read"), "{listed}");
}

#[test]
fn formatting_is_idempotent_and_preserves_body_comments_identity_and_permissions() {
    let root = TempDir::new().unwrap();
    let created = success(
        root.path(),
        &["new", "--from-json", "-"],
        Some(&payload().to_string()),
    );
    let record = &created["decision"];
    let path = root
        .path()
        .join("decisions")
        .join(record["file"].as_str().unwrap());
    let original = fs::read_to_string(&path).unwrap();
    let body = "\r\n## Custom 日本語\r\n\r\nHard break  \r\nnext line\r\n\r\n```text\r\n  tabs\tand spaces  \r\n```\r\n\r\n<!-- preserve me -->\r\n";
    for spaces in ["", " ", "   ", "\t"] {
        let source = format!(
            "+++\n# title comment\ntitle{spaces}={spaces}\"Cache for one minute\" # inline comment\n# identity comment\nid = \"{}\"\nstatus = \"proposed\"\ndate = \"2026-09-19\"\nschema_version = 1\ntags = [\n  # tag comment\n  \"performance\",\n]\n+++\n{body}",
            record["id"].as_str().unwrap()
        );
        fs::write(&path, &source).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        }
        let check = run(root.path(), &["fmt", "--check"], None);
        assert_eq!(check.status.code(), Some(1));
        assert_eq!(response(&check)["data"]["files"], json!([record["file"]]));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        success(root.path(), &["fmt"], None);
        let formatted = fs::read_to_string(&path).unwrap();
        for comment in [
            "# title comment",
            "# inline comment",
            "# identity comment",
            "# tag comment",
        ] {
            assert!(formatted.contains(comment));
        }
        assert!(formatted.contains("title = \"Cache for one minute\""));
        assert!(formatted.ends_with(body));
        let shown = success(root.path(), &["show", record["id"].as_str().unwrap()], None);
        assert_eq!(shown["decision"]["body"], body);
        assert_eq!(shown["decision"]["tags"], json!(["performance"]));
        assert_eq!(
            success(root.path(), &["fmt", "--check"], None)["files"],
            json!([])
        );
        success(root.path(), &["fmt"], None);
        assert_eq!(fs::read_to_string(&path).unwrap(), formatted);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
    }
    // Invalid sibling prevents all writes, even when the first record needs formatting.
    fs::write(&path, original.replace("title =", "title=")).unwrap();
    fs::write(root.path().join("decisions/broken.md"), "broken").unwrap();
    let before = fs::read(&path).unwrap();
    assert!(!run(root.path(), &["fmt"], None).status.success());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn validation_hints_help_humans_and_agents_repair_a_broken_reference() {
    let root = TempDir::new().unwrap();
    let created = success(
        root.path(),
        &["new", "--from-json", "-"],
        Some(&payload().to_string()),
    );
    let file = created["decision"]["file"].as_str().unwrap();
    let path = root.path().join("decisions").join(file);
    let source = fs::read_to_string(&path).unwrap();
    let broken = source.replacen(
        "+++\n",
        "+++\nrelated_to = [\"01ARZ3NDEKTSV4RRFFQ69G5FAV\"]\n",
        1,
    );
    fs::write(&path, &broken).unwrap();
    let result = response(&run(root.path(), &["validate"], None));
    let finding = &result["data"]["findings"][0];
    assert_eq!(finding["file"], file);
    assert_eq!(finding["code"], "missing_reference");
    assert!(
        finding["hint"]
            .as_str()
            .unwrap()
            .contains("existing full ID")
    );
    let human = Command::new(binary())
        .arg("validate")
        .current_dir(root.path())
        .output()
        .unwrap();
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(text.contains(file));
    assert!(text.contains("Fix:"));
    assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    fs::write(&path, source).unwrap();
    success(root.path(), &["validate"], None);
}

#[cfg(unix)]
#[test]
fn editor_uses_quoted_arguments_and_preserves_failed_drafts() {
    use std::os::unix::fs::PermissionsExt;
    let root = TempDir::new().unwrap();
    let editor = root.path().join("my editor");
    fs::write(&editor, "#!/bin/sh\ntest \"$1\" = '--wait' || exit 3\nshift\nsed 's/One sentence: what are we choosing?/Use a local cache./' \"$1\" > \"$1.edited\"\nmv \"$1.edited\" \"$1\"\n").unwrap();
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o700)).unwrap();
    let output = Command::new(binary())
        .args(["new", "Local cache", "--edit"])
        .env("VISUAL", format!("'{}' --wait", editor.display()))
        .env("EDITOR", "/no/such/editor")
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let all = success(root.path(), &["rebuild"], None);
    let records = all["graph"]["decisions"].as_object().unwrap();
    assert_eq!(records.len(), 1);
    assert!(
        records.values().next().unwrap()["body"]
            .as_str()
            .unwrap()
            .contains("Use a local cache.")
    );
    for script in [
        "#!/bin/sh\nexit 7\n",
        "#!/bin/sh\nprintf 'bad metadata' > \"$1\"\n",
    ] {
        fs::write(&editor, script).unwrap();
        let output = Command::new(binary())
            .args(["new", "Failed draft", "--edit"])
            .env_remove("VISUAL")
            .env("EDITOR", format!("'{}'", editor.display()))
            // Retained drafts disappear with this test's own folder.
            .env("TMPDIR", root.path())
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8(output.stderr).unwrap();
        let retained = error
            .split("Draft retained at ")
            .nth(1)
            .unwrap()
            .split(". Repair it")
            .next()
            .unwrap();
        assert!(Path::new(retained).is_file());
        assert_eq!(
            success(root.path(), &["rebuild"], None)["graph"]["decisions"]
                .as_object()
                .unwrap()
                .len(),
            1
        );
    }
}

#[test]
fn one_relocated_executable_bootstraps_without_runtime_tools_or_assets() {
    let root = TempDir::new().unwrap();
    let executable = root.path().join("vrdx-alone");
    fs::copy(binary(), &executable).unwrap();
    fs::write(root.path().join("input.json"), payload().to_string()).unwrap();
    for args in [
        vec!["guide"],
        vec!["prompt", "Local cache"],
        vec!["new", "--from-json", "input.json"],
        vec!["validate"],
        vec!["fmt", "--check"],
    ] {
        let output = Command::new(&executable)
            .arg("--json")
            .args(&args)
            .env("PATH", root.path().join("no-tools"))
            .env_remove("VISUAL")
            .env_remove("EDITOR")
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert_eq!(response(&output)["ok"], true);
    }
}

fn invalid_input(output: &Output) -> Value {
    let result = response(output);
    assert_eq!(output.status.code(), Some(2), "{result}");
    assert_eq!(result["error"]["code"], "invalid_input", "{result}");
    result["error"].clone()
}

#[test]
fn json_input_must_be_an_object_with_a_string_status() {
    let root = TempDir::new().unwrap();
    let array = json!(["Title", "Decision.", "Why.", ["Consequence."]]);
    let mut tagged = payload();
    tagged["status"] = json!({"accepted": null});
    let duplicate = payload()
        .to_string()
        .replacen('{', "{\"title\":\"Twice\",", 1);
    for input in [array.to_string(), tagged.to_string(), duplicate] {
        invalid_input(&run(
            root.path(),
            &["new", "--from-json", "-"],
            Some(&input),
        ));
        assert!(!root.path().join("decisions").exists(), "{input}");
    }
    // Leading whitespace and an escaped status are still ordinary JSON.
    let mut accepted = payload();
    accepted["status"] = json!("accepted");
    let input = format!("\n  {accepted}").replace("\"accepted\"", "\"\\u0061ccepted\"");
    let created = success(root.path(), &["new", "--from-json", "-"], Some(&input));
    assert_eq!(created["decision"]["status"], "accepted");
}

#[test]
fn markdown_status_must_be_a_string() {
    let root = TempDir::new().unwrap();
    let created = success(root.path(), &["new", "Local cache"], None);
    let path = root.path().join(created["path"].as_str().unwrap());
    let source = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        source.replace("status = \"proposed\"", "status = { proposed = {} }"),
    )
    .unwrap();
    let output = run(root.path(), &["validate"], None);
    assert_eq!(output.status.code(), Some(1));
    let finding = &response(&output)["data"]["findings"][0];
    assert_eq!(finding["code"], "invalid_record", "{finding}");
}

#[test]
fn invalid_creation_input_exits_2_with_a_specific_hint() {
    let root = TempDir::new().unwrap();
    for (args, field, value, hint) in [
        (
            vec!["--date", "2026-02-30"],
            "date",
            json!("2026-02-30"),
            "YYYY-MM-DD",
        ),
        (
            vec!["--date", "20260219"],
            "date",
            json!("20260219"),
            "YYYY-MM-DD",
        ),
        (
            vec!["--tag", "Cache", "--tag", "cache"],
            "tags",
            json!(["Cache", "cache"]),
            "once",
        ),
        (vec!["--tag", " x"], "tags", json!([" x"]), "spaces"),
        (
            vec!["--status", "superseded"],
            "status",
            json!("superseded"),
            "supersedes",
        ),
        (
            vec!["--status", "typo"],
            "status",
            json!("typo"),
            "proposed, accepted, rejected or deprecated",
        ),
    ] {
        let mut command = vec!["new", "Local cache"];
        command.extend(args);
        let mut input = payload();
        input[field] = value;
        for output in [
            run(root.path(), &command, None),
            run(
                root.path(),
                &["new", "--from-json", "-"],
                Some(&input.to_string()),
            ),
        ] {
            let error = invalid_input(&output);
            assert!(error["hint"].as_str().unwrap().contains(hint), "{error}");
            if field == "status" && !hint.contains("supersedes") {
                assert!(error["message"].as_str().unwrap().contains("typo"));
                assert!(!error.to_string().contains("superseded"), "{error}");
            }
            assert!(!root.path().join("decisions").exists());
        }
    }
    let error = invalid_input(&run(root.path(), &["new", " "], None));
    assert!(error["hint"].as_str().unwrap().contains("title"), "{error}");
    fs::write(root.path().join("body.md"), [0xff, 0xfe]).unwrap();
    invalid_input(&run(
        root.path(),
        &["new", "Local cache", "--body-file", "body.md"],
        None,
    ));

    // Problems in the existing collection are not input errors.
    fs::create_dir(root.path().join("decisions")).unwrap();
    fs::write(root.path().join("decisions/broken.md"), "broken").unwrap();
    let output = run(root.path(), &["new", "Local cache"], None);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(response(&output)["error"]["code"], "invalid_collection");
    invalid_input(&run(
        root.path(),
        &["new", "Local cache", "--status", "superseded"],
        None,
    ));
}

#[test]
fn creation_only_advertises_the_statuses_it_accepts() {
    let root = TempDir::new().unwrap();
    let allowed = "proposed, accepted, rejected, deprecated]";
    let help = success(root.path(), &["new", "--help"], None);
    let help = help["help"].as_str().unwrap();
    assert!(help.contains(allowed), "{help}");
    let guide = success(root.path(), &["guide"], None);
    assert_eq!(
        guide["new_input"]["schema"]["properties"]["status"]["enum"],
        json!(["proposed", "accepted", "rejected", "deprecated"])
    );
    let usage = guide["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "new")
        .unwrap()["usage"]
        .as_str()
        .unwrap();
    assert!(
        usage.contains("proposed|accepted|rejected|deprecated"),
        "{usage}"
    );
    let script = success(root.path(), &["completions", "fish"], None);
    let offered = script["script"]
        .as_str()
        .unwrap()
        .split("complete -c")
        .find(|entry| entry.contains("subcommand new\"") && entry.contains("-l status"))
        .unwrap();
    assert!(offered.contains("deprecated") && !offered.contains("superseded"));
    // Filters still offer every status.
    let help = success(root.path(), &["list", "--help"], None);
    assert!(help["help"].as_str().unwrap().contains("superseded]"));
}

#[cfg(unix)]
fn edit(root: &Path, script: &str, title: &str, temporary: &Path) -> Output {
    use std::os::unix::fs::PermissionsExt;
    let editor = root.join("editor");
    fs::write(&editor, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o700)).unwrap();
    Command::new(binary())
        .args(["new", title, "--edit"])
        .env("VISUAL", format!("'{}'", editor.display()))
        .env("TMPDIR", temporary)
        .current_dir(root)
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn a_failed_draft_inside_the_collection_is_not_a_decision() {
    let root = TempDir::new().unwrap();
    let decisions = root.path().join("decisions");
    fs::create_dir(&decisions).unwrap();
    let output = edit(root.path(), "exit 7", "Failed draft", &decisions);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    let retained = error
        .split("Draft retained at ")
        .nth(1)
        .unwrap()
        .split(". Repair it")
        .next()
        .unwrap();
    assert!(
        fs::read_to_string(retained)
            .unwrap()
            .contains("Failed draft")
    );
    assert_eq!(success(root.path(), &["validate"], None)["records"], 0);

    // The advice in the message works: the repaired copy becomes a decision.
    fs::copy(retained, decisions.join("repaired.md")).unwrap();
    assert_eq!(success(root.path(), &["validate"], None)["records"], 1);

    // A published draft leaves nothing behind.
    let empty = root.path().join("temporary");
    fs::create_dir(&empty).unwrap();
    assert!(
        edit(root.path(), "exit 0", "Published", &empty)
            .status
            .success()
    );
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn the_editor_keeps_comments_and_formats_the_metadata() {
    let root = TempDir::new().unwrap();
    let script = "sed -e 's/^title = /# Agreed with the platform team.\\\ntitle=/' -e 's/^status = .*/status   =  \"accepted\" # approved/' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"";
    let output = edit(root.path(), script, "Local cache", root.path());
    assert!(output.status.success(), "{output:?}");
    let path = fs::read_dir(root.path().join("decisions"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let source = fs::read_to_string(path).unwrap();
    assert!(
        source.contains("# Agreed with the platform team.\ntitle = \"Local cache\"\n"),
        "{source}"
    );
    assert!(
        source.contains("status = \"accepted\" # approved\n"),
        "{source}"
    );
    success(root.path(), &["fmt", "--check"], None);

    let output = edit(
        root.path(),
        "sed 's/^date = .*/date = \"2026-02-30\"/' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"",
        "Bad date",
        root.path(),
    );
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("invalid_input: ")
    );
    assert_eq!(success(root.path(), &["validate"], None)["records"], 1);
}

#[test]
fn prompt_commands_name_the_selected_directory() {
    let root = TempDir::new().unwrap();
    let output = Command::new(binary())
        .args(["prompt", "Local cache", "--dir", "team docs/it's"])
        .current_dir(root.path())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let commands: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("vrdx "))
        .map(|line| shlex::split(line).unwrap())
        .collect();
    assert_eq!(
        commands,
        [
            vec![
                "--dir",
                "team docs/it's",
                "new",
                "--from-json",
                "decision.json",
                "--json"
            ],
            vec!["--dir", "team docs/it's", "validate"],
        ],
        "{text}"
    );
}

/// `--dir -adr` would be read as a missing value followed by another flag.
#[test]
fn prompt_commands_work_for_a_folder_that_starts_with_a_dash() {
    let root = TempDir::new().unwrap();
    let output = Command::new(binary())
        .args(["prompt", "Local cache", "--dir=-old adr"])
        .current_dir(root.path())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("vrdx --dir='-old adr' new --from-json decision.json"),
        "{text}"
    );
    assert!(text.contains("vrdx --dir='-old adr' validate"), "{text}");
}

#[test]
fn new_reports_a_path_people_can_open() {
    let root = TempDir::new().unwrap();
    let created = success(root.path(), &["new", "Local cache"], None);
    let file = created["decision"]["file"].as_str().unwrap();
    assert_eq!(created["path"], format!("decisions/{file}"));
    let human = Command::new(binary())
        .args(["new", "Second choice", "--dir", "docs/decisions"])
        .current_dir(root.path())
        .output()
        .unwrap();
    let text = String::from_utf8(human.stdout).unwrap();
    let path = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("File: "))
        .unwrap();
    assert!(path.starts_with("docs/decisions/"), "{text}");
    assert!(root.path().join(path).is_file());
}

#[test]
fn validate_warns_about_template_text_without_failing() {
    let root = TempDir::new().unwrap();
    let edited = success(
        root.path(),
        &["new", "--from-json", "-"],
        Some(&payload().to_string()),
    );
    let result = success(root.path(), &["validate"], None);
    assert_eq!(result["warnings"], json!([]));
    let untouched = success(root.path(), &["new", "Untouched"], None);
    let partial = success(root.path(), &["new", "Partly written"], None);
    let path = root.path().join(partial["path"].as_str().unwrap());
    let source = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        source.replace("One sentence: what are we choosing?", "Use a local cache."),
    )
    .unwrap();
    let result = success(root.path(), &["validate"], None);
    assert_eq!(result["valid"], true);
    assert_eq!(result["findings"], json!([]));
    let warnings = result["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 2, "{result}");
    for warning in warnings {
        assert_eq!(warning["code"], "unedited_template");
        assert_ne!(warning["file"], edited["decision"]["file"]);
        assert!(!warning["hint"].as_str().unwrap().is_empty());
    }
    let human = Command::new(binary())
        .arg("validate")
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(human.status.success());
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(text.contains("Collection is valid."), "{text}");
    assert!(
        text.contains(untouched["decision"]["file"].as_str().unwrap()),
        "{text}"
    );
    assert!(text.contains("unedited_template"), "{text}");
}

#[test]
fn completions_cover_the_documented_shells() {
    let root = TempDir::new().unwrap();
    for (shell, marker) in [
        ("bash", "complete -F _vrdx"),
        ("zsh", "#compdef vrdx"),
        ("fish", "complete -c vrdx"),
    ] {
        let output = Command::new(binary())
            .args(["completions", shell])
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(script.contains(marker), "{shell}: {script}");
        assert!(script.contains("supersed") && script.contains("context"));
        let data = success(root.path(), &["completions", shell], None);
        assert_eq!(data["shell"], shell);
        assert_eq!(data["script"].as_str().unwrap(), script.trim_end());
    }
    let output = run(root.path(), &["completions", "tcsh"], None);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
