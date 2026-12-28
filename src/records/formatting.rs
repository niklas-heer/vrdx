//! Conservative metadata formatting; Markdown is an opaque, preserved payload.

use super::{Decision, Error, Graph};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

fn canonical(source: &str) -> Result<String, Error> {
    const KEYS: [&str; 10] = [
        "schema_version",
        "id",
        "title",
        "date",
        "status",
        "tags",
        "supersedes",
        "superseded_by",
        "depends_on",
        "related_to",
    ];

    let mut lines = source.split_inclusive('\n');
    lines.next(); // The collection parser has already validated the delimiters.
    let mut header = String::new();
    for line in lines.by_ref() {
        if line.trim_end() == "+++" {
            break;
        }
        header.push_str(line);
    }
    let body: String = lines.collect();
    let mut document: toml_edit::DocumentMut = header
        .parse()
        .map_err(|error: toml_edit::TomlError| Error::new("invalid_record", error.to_string()))?;
    document.as_table_mut().sort_values_by(|a, _, b, _| {
        KEYS.iter()
            .position(|key| key == &a.get())
            .cmp(&KEYS.iter().position(|key| key == &b.get()))
    });
    for (mut key, item) in document.as_table_mut().iter_mut() {
        key.leaf_decor_mut().set_suffix(" ");
        if let Some(value) = item.as_value_mut() {
            value.decor_mut().set_prefix(" ");
        }
    }
    Ok(format!("+++\n{document}+++\n{body}"))
}

/// Format a record's metadata, or return nothing when it already is formatted.
///
/// `decision` is the parsed `source`; the result must still describe the same data.
pub(super) fn formatted(source: &str, decision: &Decision) -> Result<Option<String>, Error> {
    let formatted = canonical(source)?;
    if formatted == source {
        return Ok(None);
    }
    let parsed = super::parse(decision.file.clone(), &formatted)?;
    if parsed.metadata != decision.metadata || parsed.body != decision.body {
        return Err(Error::new(
            "invalid_record",
            format!(
                "Formatting would change data in {}; no files written.",
                decision.file
            ),
        ));
    }
    Ok(Some(formatted))
}

pub(super) fn format_collection(directory: &Path, check: bool) -> Result<(Value, bool), Error> {
    let mut sources = BTreeMap::new();
    let graph = Graph::load_with(directory, |id, source| {
        sources.insert(id.to_owned(), source);
    })?;
    graph.require_valid()?;
    let mut prepared = Vec::new();
    // Prepare and validate the entire collection before any replacement.
    for (id, original) in sources {
        if let Some(decision) = graph.decisions.get(&id)
            && let Some(formatted) = formatted(&original, decision)?
        {
            let path = directory.join(&decision.file);
            prepared.push((decision.file.clone(), path, original, formatted));
        }
    }
    prepared.sort_by(|a, b| a.0.cmp(&b.0));
    let files: Vec<_> = prepared.iter().map(|entry| entry.0.clone()).collect();
    if !check {
        // An edit made since loading or a read-only file stops the run before the first write.
        for (file, path, original, _) in &prepared {
            if !fs::symlink_metadata(path)?.file_type().is_file() {
                return Err(Error::new("invalid_file", file.clone()));
            }
            if fs::read_to_string(path)? != *original {
                return Err(Error::new("concurrent_edit", file.clone()));
            }
            super::check_writable(file, path)?;
        }
        for (file, path, original, formatted) in prepared {
            super::replace(&file, &path, &original, &formatted)?;
        }
    }
    let formatted = files.is_empty() || !check;
    Ok((
        json!({"check":check,"formatted":formatted,"files":files}),
        formatted,
    ))
}
