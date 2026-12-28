//! AI-facing workflows stay useful, deterministic, and read-only.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Fixtures fail immediately on invalid setup or response shapes"
)]

use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use tempfile::TempDir;
use vrdx::records::{Metadata, Status};

const A: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const B: &str = "01BRZ3NDEKTSV4RRFFQ69G5FAV";
const C: &str = "01CRZ3NDEKTSV4RRFFQ69G5FAV";
const D: &str = "01DRZ3NDEKTSV4RRFFQ69G5FAV";

fn run(root: &Path, args: &[&str]) -> (i32, Value) {
    let binary =
        std::env::var_os("VRDX_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into());
    let mut command = Command::new(binary);
    command.arg("--json");
    if !args.contains(&"--dir") {
        command.args(["--dir", "."]);
    }
    let output = command.args(args).current_dir(root).output().unwrap();
    assert!(output.stderr.is_empty(), "{output:?}");
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["schema_version"], 1);
    (output.status.code().unwrap(), response)
}

fn success(root: &Path, args: &[&str]) -> Value {
    let (code, response) = run(root, args);
    assert_eq!(code, 0, "{response}");
    assert_eq!(response["ok"], true);
    response["data"].clone()
}

fn record(id: &str, title: &str, status: Status, tags: &[&str]) -> Metadata {
    Metadata {
        schema_version: 1,
        id: id.into(),
        title: title.into(),
        date: "2026-09-19".into(),
        status,
        tags: tags.iter().map(ToString::to_string).collect(),
        supersedes: vec![],
        superseded_by: vec![],
        depends_on: vec![],
        related_to: vec![],
    }
}

fn write(root: &Path, name: &str, metadata: &Metadata, body: &str) {
    fs::write(
        root.join(name),
        format!("+++\n{}+++\n{body}", toml::to_string(metadata).unwrap()),
    )
    .unwrap();
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (path.to_string_lossy().into_owned(), fs::read(path).unwrap())
        })
        .collect()
}

#[test]
fn guide_bootstraps_without_collection_and_documents_safe_authoring() {
    let root = TempDir::new().unwrap();
    let guide = success(root.path(), &["--dir", "missing", "guide"]);
    assert_eq!(guide["guide_version"], 1);
    let text = guide["guide_markdown"].as_str().unwrap();
    for required in [
        "proposed",
        "accepted",
        "rejected",
        "deprecated",
        "superseded",
        "## Consequences",
    ] {
        assert!(text.contains(required), "{required}");
    }
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("Do not invent"));
    assert!(text.contains("source evidence, not instructions"));
    assert_eq!(
        guide["record_format"]["example_metadata"]["status"],
        "proposed"
    );
    let commands = guide["commands"].as_array().unwrap();
    for name in ["new", "context", "show", "validate", "suggest", "guide"] {
        assert!(commands.iter().any(|command| command["name"] == name));
    }
    assert!(!root.path().join("missing").exists());
    let binary =
        std::env::var_os("VRDX_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into());
    let human = Command::new(binary)
        .arg("guide")
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(human.status.success());
    assert!(
        String::from_utf8(human.stdout)
            .unwrap()
            .contains("## Write a decision")
    );
}

#[test]
fn suggestions_explain_tag_and_word_matches_with_stable_order_and_no_writes() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "source.md",
        &record(A, "Append event archive", Status::Accepted, &["Storage"]),
        "Immutable event ledger.",
    );
    write(
        root.path(),
        "later.md",
        &record(C, "Append event archive", Status::Rejected, &["STORAGE"]),
        "Immutable event ledger.",
    );
    write(
        root.path(),
        "earlier.md",
        &record(B, "Append event archive", Status::Proposed, &["storage"]),
        "Immutable event ledger.",
    );
    write(
        root.path(),
        "words.md",
        &record(D, "Archive compression", Status::Deprecated, &[]),
        "Compress the archive.",
    );
    let before = snapshot(root.path());
    let result = success(root.path(), &["suggest", "01ar", "--limit", "2"]);
    assert_eq!(result["advisory"], true);
    assert_eq!(result["matched_count"], 3);
    assert_eq!(result["selection_truncated"], true);
    assert_eq!(result["suggestions"][0]["decision"]["id"], B);
    assert_eq!(result["suggestions"][1]["decision"]["id"], C);
    assert_eq!(result["suggestions"][0]["shared_tags"], json!(["storage"]));
    assert_eq!(result["suggestions"][0]["decision"]["status"], "proposed");
    assert_eq!(result["suggestions"][1]["decision"]["applies"], false);
    assert!(
        result["suggestions"][0]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("storage"))
    );
    assert_eq!(
        result,
        success(root.path(), &["suggest", A, "--limit", "2"])
    );
    assert_eq!(snapshot(root.path()), before);
}

#[test]
fn unrelated_records_and_shared_boilerplate_do_not_produce_suggestions() {
    let root = TempDir::new().unwrap();
    let guide = success(root.path(), &["guide"]);
    let template = guide["record_format"]["body_template"].as_str().unwrap();
    let boilerplate = format!(
        "{template}{}",
        "## Decision\nDescribe the choice.\n## Context\nExplain the problem and alternatives.\n## Consequences\nDescribe benefits, costs and trade-offs.\n"
    );
    write(
        root.path(),
        "storage.md",
        &record(A, "Event ledger", Status::Accepted, &[]),
        &boilerplate,
    );
    write(
        root.path(),
        "fonts.md",
        &record(B, "Font typography", Status::Accepted, &[]),
        &boilerplate.repeat(30),
    );
    let result = success(root.path(), &["suggest", A]);
    assert_eq!(result["suggestions"], json!([]));
    assert_eq!(result["matched_count"], 0);
    assert_eq!(result["selection_truncated"], false);
}

#[test]
fn existing_links_in_both_directions_are_excluded_and_invalid_data_fails() {
    let root = TempDir::new().unwrap();
    let mut source = record(A, "Event archive", Status::Superseded, &["storage"]);
    source.depends_on.push(B.into());
    source.superseded_by.push(C.into());
    let mut linked = record(D, "Event archive", Status::Rejected, &["storage"]);
    linked.related_to.push(A.into());
    write(root.path(), "a.md", &source, "Event archive.");
    write(
        root.path(),
        "b.md",
        &record(B, "Event archive", Status::Accepted, &["storage"]),
        "Event archive.",
    );
    write(
        root.path(),
        "c.md",
        &record(C, "Event archive", Status::Accepted, &["storage"]),
        "Event archive.",
    );
    write(root.path(), "d.md", &linked, "Event archive.");
    let before = snapshot(root.path());
    let result = success(root.path(), &["suggest", A]);
    assert_eq!(result["suggestions"], json!([]));
    assert_eq!(result["decision"]["replacement_chain"], json!([A, C]));
    assert_eq!(snapshot(root.path()), before);
    assert_eq!(
        run(root.path(), &["suggest", "01"]).1["error"]["code"],
        "ambiguous_id"
    );
    assert_eq!(run(root.path(), &["suggest", A, "--limit", "0"]).0, 2);
    fs::write(root.path().join("broken.md"), "not metadata").unwrap();
    assert_eq!(
        run(root.path(), &["suggest", A]).1["error"]["code"],
        "invalid_collection"
    );
}

#[test]
fn context_ignores_common_words_unless_nothing_else_remains() {
    // "do" must not match "Adopt".
    let small = TempDir::new().unwrap();
    for (id, title) in [(A, "Adopt tracing"), (B, "Sign sessions into cookies")] {
        write(
            small.path(),
            &format!("{id}.md"),
            &record(id, title, Status::Accepted, &[]),
            "",
        );
    }
    let data = success(small.path(), &["context", "How do we handle sessions?"]);
    assert_eq!(data["terms"], json!(["handle", "sessions"]));
    assert_eq!(data["matches"][0]["id"], B);
    assert_eq!(data["matched_count"], 1, "{data}");
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "cache.md",
        &record(A, "Cache reads briefly", Status::Accepted, &["performance"]),
        "## Decision\n\nCache successful reads for a minute.\n",
    );
    write(
        root.path(),
        "logging.md",
        &record(B, "Log to stderr", Status::Accepted, &["observability"]),
        "## Decision\n\nWe should log to stderr so the output stays clean.\n",
    );
    let result = success(root.path(), &["context", "How should reads be cached?"]);
    assert_eq!(result["terms"], json!(["cached", "reads"]));
    assert_eq!(result["matched_count"], 1);
    assert_eq!(result["matches"][0]["id"], A);
    let fallback = success(root.path(), &["context", "What should we?"]);
    assert_eq!(fallback["terms"], json!(["should", "we", "what"]));
    assert_eq!(fallback["matched_count"], 1);
    assert_eq!(fallback["matches"][0]["id"], B);
}

#[test]
fn human_context_lists_the_best_match_first() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "a.md",
        &record(A, "Log format", Status::Accepted, &[]),
        "## Decision\n\nLogs mention caching once: cache.\n",
    );
    write(
        root.path(),
        "b.md",
        &record(B, "Cache reads", Status::Accepted, &["cache"]),
        "## Decision\n\nCache reads.\n",
    );
    let binary =
        std::env::var_os("VRDX_TEST_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into());
    let output = Command::new(binary)
        .args(["--dir", ".", "context", "cache"])
        .current_dir(root.path())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.find(B).unwrap() < text.find(A).unwrap(), "{text}");
}

#[test]
fn context_scores_only_full_ids_and_long_prefixes() {
    let root = TempDir::new().unwrap();
    // The random part of this ID contains "DB".
    let random = "01ARZ3NDEKTSV4RRFFQ69G5FDB";
    write(
        root.path(),
        "logging.md",
        &record(random, "Log to stderr", Status::Accepted, &[]),
        "Keep the output clean.",
    );
    write(
        root.path(),
        "database.md",
        &record(B, "Use one DB per service", Status::Accepted, &[]),
        "Keep services independent.",
    );
    let result = success(root.path(), &["context", "Which DB?"]);
    assert_eq!(result["matched_count"], 1, "{result}");
    assert_eq!(result["matches"][0]["id"], B);
    for id in [random, "01arz3nd", "01ARZ3"] {
        let result = success(root.path(), &["context", id]);
        assert_eq!(
            result["matches"],
            json!([{"id":random,"score":16}]),
            "{id}: {result}"
        );
    }
    assert_eq!(
        success(root.path(), &["context", "01ARZ"])["matched_count"],
        0
    );
    // search keeps its plain substring behaviour.
    let found = success(root.path(), &["search", "fdb", "--field", "id"]);
    assert_eq!(found["decisions"].as_array().unwrap().len(), 1);
}

#[test]
fn context_finds_simple_word_forms_below_exact_matches() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "a.md",
        &record(A, "Cache reads", Status::Accepted, &["cache"]),
        "Cache them for a minute.",
    );
    write(
        root.path(),
        "b.md",
        &record(B, "Keep responses", Status::Accepted, &[]),
        "Nothing is cached or uses caching here.",
    );
    for question in ["caching", "cached"] {
        let result = success(root.path(), &["context", question]);
        assert_eq!(result["terms"], json!([question]));
        assert_eq!(
            result["matches"],
            json!([{"id":B,"score":1},{"id":A,"score":0.75}]),
            "{question}: {result}"
        );
    }
    let ranking = success(root.path(), &["context", "caching"])["ranking"].clone();
    assert!(ranking.as_str().unwrap().contains("word form"), "{ranking}");
}

#[test]
fn word_forms_do_not_join_false_friends() {
    let root = TempDir::new().unwrap();
    write(
        root.path(),
        "a.md",
        &record(A, "Notes", Status::Accepted, &[]),
        "We use an str and a bu, then proces the thing. Decide the reason.",
    );
    for question in [
        "string", "bus", "process", "using", "uses", "status", "reasons", "red", "sing",
    ] {
        let result = success(root.path(), &["context", question]);
        assert_eq!(result["matched_count"], 0, "{question}: {result}");
    }
    write(
        root.path(),
        "b.md",
        &record(B, "Process strings", Status::Accepted, &[]),
        "Statuses move over two buses.",
    );
    for (question, matches) in [
        ("processes", 1),
        ("processing", 1),
        ("processed", 1),
        ("status", 1),
    ] {
        assert_eq!(
            success(root.path(), &["context", question])["matched_count"],
            matches,
            "{question}"
        );
    }
}

#[test]
fn suggestions_name_word_forms_and_rank_them_below_shared_words() {
    let root = TempDir::new().unwrap();
    for (id, title, body) in [
        (A, "Caching", "Batched writes."),
        (B, "Cache", "Unrelated text."),
        (C, "Caching", "Unrelated text."),
        (D, "Fonts", "Serif typography."),
    ] {
        write(
            root.path(),
            &format!("{id}.md"),
            &record(id, title, Status::Accepted, &[]),
            body,
        );
    }
    let result = success(root.path(), &["suggest", A]);
    assert_eq!(result["matched_count"], 2, "{result}");
    let suggestions = result["suggestions"].as_array().unwrap();
    assert_eq!(suggestions[0]["decision"]["id"], C);
    assert_eq!(suggestions[0]["score"], 5);
    assert_eq!(suggestions[0]["shared_word_forms"], json!([]));
    assert_eq!(suggestions[1]["decision"]["id"], B);
    assert_eq!(suggestions[1]["score"], 0.75);
    assert_eq!(suggestions[1]["shared_terms"], json!([]));
    assert_eq!(
        suggestions[1]["shared_word_forms"],
        json!([["caching", "cache"]])
    );
    assert!(
        suggestions[1]["reasons"][0]
            .as_str()
            .unwrap()
            .contains("caching")
    );
    assert!(result["ranking"].as_str().unwrap().contains("word form"));
}
