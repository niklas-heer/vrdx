//! A read-only loopback view. Every API request rebuilds from the source files.

use super::{
    Error, Graph,
    http::{self, Answer, Request},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    net::TcpListener,
    path::Path,
};

/// Sent with every answer.
const HEADERS: &str = "Cache-Control: no-store\r\n\
X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n";

fn envelope(result: Result<Value, Error>) -> (u16, String) {
    match result {
        Ok(data) => (
            200,
            json!({"schema_version":1,"ok":true,"data":data}).to_string(),
        ),
        Err(error) => {
            let status = match error.code {
                "not_found" => 404,
                "usage" | "ambiguous_id" => 400,
                "invalid_collection" => 422,
                _ => 500,
            };
            (status, json!({"schema_version":1,"ok":false,"error":{"code":error.code,"message":error.message,"hint":error.hint}}).to_string())
        }
    }
}

/// The folder a reader would call the project, so two dashboards look different.
fn project_root(directory: &Path) -> &Path {
    let is_named = |path: &Path, names: &[&str]| {
        path.file_name()
            .is_some_and(|name| names.iter().any(|expected| name == *expected))
    };
    // The usual layout names its project directly, also inside a monorepo.
    if !is_named(directory, &["decisions"]) {
        if let Some(root) = directory
            .ancestors()
            .find(|path| path.join(".git").exists())
        {
            return root;
        }
        // Nothing says that the parent of any other folder is a project.
        if !is_named(directory, &["adr", "adrs"]) {
            return directory;
        }
    }
    directory
        .ancestors()
        .skip(1)
        .find(|path| !is_named(path, &["docs", "doc"]))
        .unwrap_or(directory)
}

/// Name the collection and the command that reaches it from the terminal where
/// the dashboard was started.
fn describe(directory: &Path) -> Result<Value, Error> {
    let root = project_root(directory);
    let name = root
        .file_name()
        .or_else(|| directory.file_name())
        .map_or_else(
            || directory.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
    let path = directory.strip_prefix(root).unwrap_or(directory);
    let current = std::env::current_dir().and_then(|current| current.canonicalize());
    let command = match &current {
        Ok(current) if current.join("decisions") == directory => "vrdx".to_owned(),
        _ => {
            let reachable = current
                .as_ref()
                .ok()
                .and_then(|current| directory.strip_prefix(current).ok())
                .map_or_else(
                    || directory.display().to_string(),
                    |relative| relative.display().to_string(),
                );
            let reachable = if reachable.is_empty() {
                "."
            } else {
                &reachable
            };
            format!("vrdx {}", super::authoring::dir_flag(reachable)?)
        }
    };
    Ok(json!({"name":name,"path":path,"command":command}))
}

fn record(directory: &Path, id: &str) -> Result<Value, Error> {
    if !super::valid_id(id) {
        return Err(Error::new("usage", "Expected /api/record?id=ULID"));
    }
    let graph = Graph::load(directory)?;
    let decision = graph
        .decisions
        .get(id)
        .ok_or_else(|| Error::new("not_found", format!("No decision matches {id}")))?;
    let files: BTreeMap<&str, &str> = graph
        .decisions
        .values()
        .map(|decision| (decision.file.as_str(), decision.metadata.id.as_str()))
        .collect();
    Ok(json!({"id":id,"content":super::markdown::tree(&decision.body, &files)}))
}

fn api(directory: &Path, collection: &Value, url: &str) -> Result<Value, Error> {
    if let Some(id) = url.strip_prefix("/api/record?id=") {
        return record(directory, id);
    }
    let graph = Graph::load(directory)?;
    if url == "/api/graph" {
        return Ok(
            json!({"valid":graph.findings.is_empty(),"collection":collection,"graph":graph}),
        );
    }
    let id = url
        .strip_prefix("/api/suggest?id=")
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .ok_or_else(|| Error::new("usage", "Expected /api/suggest?id=ULID"))?;
    graph.require_valid()?;
    super::ai::suggest(&graph, id, 10)
}

fn trusted(request: &Request, port: u16) -> bool {
    let mut hosts = request.values("Host");
    let (Some(host), None) = (hosts.next(), hosts.next()) else {
        return false;
    };
    let origin = format!("http://{host}");
    ["127.0.0.1", "localhost"]
        .iter()
        .any(|name| host.eq_ignore_ascii_case(&format!("{name}:{port}")))
        && request
            .values("Origin")
            .all(|value| value.eq_ignore_ascii_case(&origin))
        && request
            .values("Sec-Fetch-Site")
            .all(|value| matches!(value, "same-origin" | "none"))
}

fn handle(request: &Request, directory: &Path, collection: &Value, port: u16) -> Answer {
    if !trusted(request, port) {
        return Answer::text(403, "Local same-origin requests only.\n");
    }
    if request.method != "GET" {
        return Answer::text(405, "Read-only dashboard; use GET.\n");
    }
    let (content_type, body) = match request.url.as_str() {
        "/" => (
            "text/html; charset=utf-8",
            include_str!("../../web/index.html"),
        ),
        "/app.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../../web/app.js"),
        ),
        "/map.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../../web/map.js"),
        ),
        "/theme.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../../web/theme.js"),
        ),
        "/style.css" => (
            "text/css; charset=utf-8",
            include_str!("../../web/style.css"),
        ),
        "/logo.svg" | "/favicon.ico" => ("image/svg+xml", include_str!("../../assets/logo.svg")),
        url if url == "/api/graph"
            || url.starts_with("/api/record?")
            || url.starts_with("/api/suggest?") =>
        {
            let (status, body) = envelope(api(directory, collection, url));
            return Answer {
                status,
                content_type: "application/json; charset=utf-8",
                body: body.into(),
            };
        }
        _ => return Answer::text(404, "Not found.\n"),
    };
    Answer {
        status: 200,
        content_type,
        body: body.into(),
    }
}

pub(super) fn serve(directory: &Path, port: u16, json_output: bool) -> Result<(), Error> {
    let directory = directory.canonicalize()?;
    // Fail before announcing a URL if the directory cannot be read. Requests read
    // the records, and invalid ones are still browsable with visible findings.
    std::fs::read_dir(&directory)?;
    let collection = describe(&directory)?;
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|error| Error::bind(port, &error))?;
    let address = listener.local_addr()?;
    let url = format!("http://{address}");
    let startup = if json_output {
        json!({"schema_version":1,"ok":true,"data":{"url":url,"read_only":true,"directory":directory}}).to_string()
    } else {
        format!(
            "vrdx dashboard → {url}\nReading {} · read-only · Ctrl+C to stop",
            directory.display()
        )
    };
    {
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{startup}")?;
        stdout.flush()?;
    }
    let error = http::serve(&listener, HEADERS, move |request| {
        handle(request, &directory, &collection, address.port())
    });
    Err(error.into())
}
