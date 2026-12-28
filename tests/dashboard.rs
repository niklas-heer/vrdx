//! Real HTTP journeys against the bundled dashboard, including installed binaries.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "Fixture failures should fail tests immediately"
)]

use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use tempfile::TempDir;

struct Dashboard {
    child: Child,
    address: String,
}
impl Dashboard {
    fn start(directory: &Path) -> Self {
        Self::start_from(Path::new("."), directory)
    }
    fn start_from(current: &Path, directory: &Path) -> Self {
        let binary = std::env::var_os("VRDX_TEST_BINARY")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_vrdx").into());
        let child = Command::new(binary)
            .current_dir(current)
            .arg("--dir")
            .arg(directory)
            .args(["dashboard", "--port", "0", "--json"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            child,
            address: String::new(),
        };
        let stdout = server.child.stdout.take().unwrap();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let result = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send((result, line));
        });
        let (result, line) = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        result.unwrap();
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["ok"], true, "{value}");
        assert_eq!(value["data"]["read_only"], true);
        value["data"]["url"]
            .as_str()
            .unwrap()
            .strip_prefix("http://")
            .unwrap()
            .clone_into(&mut server.address);
        assert!(server.address.starts_with("127.0.0.1:"));
        server
    }
    fn request(&self, method: &str, path: &str, host: &str, headers: &str) -> String {
        self.send(method, path, &format!("Host: {host}\r\n{headers}"))
    }
    fn connect(&self, method: &str, path: &str, headers: &str) -> TcpStream {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nConnection: close\r\n{headers}\r\n"
        )
        .unwrap();
        stream
    }
    fn send(&self, method: &str, path: &str, headers: &str) -> String {
        let mut stream = self.connect(method, path, headers);
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }
    fn get(&self, path: &str) -> String {
        self.request("GET", path, &self.address, "")
    }
    fn json(&self, path: &str) -> Value {
        let response = self.get(path);
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }
    fn graph(&self) -> Value {
        self.json("/api/graph")
    }
    fn content(&self, id: &str) -> Value {
        self.json(&format!("/api/record?id={id}"))["data"]["content"].take()
    }
}
impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
fn record(title: &str) -> String {
    format!(
        "+++\nschema_version = 1\nid = \"{ID}\"\ntitle = \"{title}\"\ndate = \"2026-09-19\"\nstatus = \"accepted\"\ntags = [\"storage\"]\n+++\n## Decision\n\n<script>alert('evidence')</script>\n"
    )
}

#[test]
fn dashboard_rebuilds_current_markdown_and_reports_invalid_edits() {
    let directory = TempDir::new().unwrap();
    let original = record("Use Markdown");
    fs::write(directory.path().join("decision.md"), &original).unwrap();
    let server = Dashboard::start(directory.path());
    let graph = server.graph();
    assert_eq!(graph["schema_version"], 1);
    assert_eq!(graph["data"]["valid"], true);
    assert_eq!(
        graph["data"]["graph"]["decisions"][ID]["title"],
        "Use Markdown"
    );
    assert!(
        graph["data"]["graph"]["decisions"][ID]["body"]
            .as_str()
            .unwrap()
            .contains("<script>")
    );
    assert_eq!(
        fs::read_to_string(directory.path().join("decision.md")).unwrap(),
        original
    );
    fs::rename(
        directory.path().join("decision.md"),
        directory.path().join("renamed.md"),
    )
    .unwrap();
    fs::write(
        directory.path().join("renamed.md"),
        record("A revised title"),
    )
    .unwrap();
    let graph = server.graph();
    assert_eq!(
        graph["data"]["graph"]["decisions"][ID]["title"],
        "A revised title"
    );
    assert_eq!(
        graph["data"]["graph"]["decisions"][ID]["file"],
        "renamed.md"
    );
    fs::write(directory.path().join("broken.md"), "missing metadata").unwrap();
    let graph = server.graph();
    assert_eq!(graph["ok"], true);
    assert_eq!(graph["data"]["valid"], false);
    assert_eq!(graph["data"]["graph"]["findings"][0]["file"], "broken.md");
    assert!(
        server
            .get(&format!("/api/suggest?id={ID}"))
            .starts_with("HTTP/1.1 422")
    );
    fs::remove_file(directory.path().join("broken.md")).unwrap();
    assert_eq!(server.graph()["data"]["valid"], true);
    let response = server.get(&format!("/api/suggest?id={ID}"));
    assert!(response.starts_with("HTTP/1.1 200"));
    let value: Value = serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(value["data"]["advisory"], true);
    assert_eq!(value["data"]["decision"]["id"], ID);
}

#[test]
fn dashboard_bundles_assets_and_restricts_network_and_filesystem_access() {
    let directory = TempDir::new().unwrap();
    let server = Dashboard::start(directory.path());
    assert!(
        server.graph()["data"]["graph"]["decisions"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    for path in [
        "/",
        "/theme.js",
        "/map.js",
        "/app.js",
        "/style.css",
        "/logo.svg",
    ] {
        let response = server.get(path);
        assert!(response.starts_with("HTTP/1.1 200"), "{path}: {response}");
        assert!(response.contains("Content-Security-Policy:"));
        assert!(response.contains("X-Content-Type-Options: nosniff"));
    }
    for path in [
        "/../Cargo.toml",
        "/%2e%2e/Cargo.toml",
        "/decision.md",
        "/unknown",
    ] {
        assert!(server.get(path).starts_with("HTTP/1.1 404"));
    }
    assert!(
        server
            .request(
                "POST",
                "/api/graph",
                &server.address,
                "Content-Length: 0\r\n"
            )
            .starts_with("HTTP/1.1 405")
    );
    assert!(
        server
            .request("GET", "/api/graph", "evil.example", "")
            .starts_with("HTTP/1.1 403")
    );
    assert!(
        server
            .request(
                "GET",
                "/api/graph",
                &server.address,
                "Origin: https://evil.example\r\n"
            )
            .starts_with("HTTP/1.1 403")
    );
    assert!(
        server
            .request(
                "GET",
                "/api/graph",
                &server.address,
                "Sec-Fetch-Site: cross-site\r\n"
            )
            .starts_with("HTTP/1.1 403")
    );
    assert!(
        server
            .get("/api/suggest?id=%2fetc")
            .starts_with("HTTP/1.1 400")
    );
    assert!(
        server
            .get(&format!("/api/suggest?id={ID}"))
            .starts_with("HTTP/1.1 404")
    );
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn only_one_matching_host_is_trusted() {
    let directory = TempDir::new().unwrap();
    let server = Dashboard::start(directory.path());
    let address = &server.address;
    let port = address.rsplit_once(':').unwrap().1;
    for (headers, status) in [
        (format!("Host: {address}\r\n"), 200),
        (format!("Host: LocalHost:{port}\r\n"), 200),
        (
            format!("Host: localhost:{port}\r\nOrigin: http://LOCALHOST:{port}\r\n"),
            200,
        ),
        (String::new(), 403),
        ("Host: localhost\r\n".into(), 403),
        (format!("Host: {address}\r\nHost: evil.example\r\n"), 403),
        (format!("Host: evil.example\r\nHost: {address}\r\n"), 403),
        (format!("Host: {address}\r\nHost: {address}\r\n"), 403),
        // Both names are local, but a page from one is not the other's origin.
        (
            format!("Host: {address}\r\nOrigin: http://localhost:{port}\r\n"),
            403,
        ),
        (
            format!("Host: {address}\r\nOrigin: https://{address}\r\n"),
            403,
        ),
    ] {
        let response = server.send("GET", "/api/graph", &headers);
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status}")),
            "{headers}{response}"
        );
    }
}

#[test]
fn slow_readers_do_not_block_other_requests() {
    let directory = TempDir::new().unwrap();
    let text = "A long record. ".repeat(600_000);
    fs::write(
        directory.path().join("long.md"),
        format!("{}{text}\n", record("Long")),
    )
    .unwrap();
    let server = Dashboard::start(directory.path());
    let host = format!("Host: {}\r\n", server.address);
    let slow: Vec<TcpStream> = (0..3)
        .map(|_| {
            let mut stream = server.connect("GET", "/api/graph", &host);
            // The answer has started, but it is too large for the socket buffers.
            stream.read_exact(&mut [0; 1]).unwrap();
            stream
        })
        .collect();
    assert!(server.get("/").starts_with("HTTP/1.1 200"));
    // Readers that leave in the middle of an answer free their place.
    drop(slow);
    for _ in 0..8 {
        assert!(server.get("/api/graph").starts_with("HTTP/1.1 200"));
    }
}

/// A client that keeps sending after its answer cannot hold the connection open.
#[test]
fn a_connection_closes_soon_after_its_answer() {
    let directory = TempDir::new().unwrap();
    let server = Dashboard::start(directory.path());
    let host = format!("Host: {}\r\n", server.address);
    let mut stream = server.connect("GET", "/logo.svg", &host);
    let closed = (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        stream.write_all(b"x").is_err()
    });
    assert!(closed);
}

/// A browser opens several connections at once and keeps them open.
#[test]
fn every_connection_of_a_burst_is_answered() {
    let directory = TempDir::new().unwrap();
    let server = Dashboard::start(directory.path());
    // Bursts of different sizes, with a pause in which a server can put threads to rest.
    for round in 0..40 {
        std::thread::sleep(Duration::from_millis(20));
        let mut open: Vec<_> = (0..2 + round % 11)
            .map(|_| TcpStream::connect(&server.address).unwrap())
            .collect();
        for stream in &mut open {
            write!(
                stream,
                "GET /logo.svg HTTP/1.1\r\nHost: {}\r\n\r\n",
                server.address
            )
            .unwrap();
        }
        for stream in &mut open {
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut start = [0; 12];
            stream
                .read_exact(&mut start)
                .unwrap_or_else(|error| panic!("round {round}: {error}"));
            assert_eq!(&start, b"HTTP/1.1 200");
        }
    }
}

#[test]
fn unusual_requests_get_a_clear_answer() {
    let directory = TempDir::new().unwrap();
    let server = Dashboard::start(directory.path());
    let raw = |parts: &[&str]| {
        let mut stream = TcpStream::connect(&server.address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        for part in parts {
            stream.write_all(part.as_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    let host = format!("Host: {}\r\n", server.address);
    let rest = format!("st: {}\r\n", server.address);
    // A request may arrive in pieces, and other local tools may have set large cookies.
    assert!(raw(&["GE", "T / HTTP/1.1\r\nHo", &rest, "\r", "\n"]).starts_with("HTTP/1.1 200"));
    let cookie = format!("Cookie: a={}\r\n", "b".repeat(20_000));
    assert!(raw(&["GET / HTTP/1.1\r\n", &host, &cookie, "\r\n"]).starts_with("HTTP/1.1 200"));
    let body = format!("POST / HTTP/1.1\r\n{host}Content-Length: 9\r\n\r\nsome text");
    assert!(raw(&[&body]).starts_with("HTTP/1.1 405"));
    assert!(raw(&["not http\r\n\r\n"]).starts_with("HTTP/1.1 400"));
    let endless = format!("GET / HTTP/1.1\r\nX: {}", "x".repeat(70_000));
    assert!(raw(&[&endless]).starts_with("HTTP/1.1 400"));
    assert!(server.get("/").starts_with("HTTP/1.1 200"));
}

const OTHER: &str = "01BX5ZZKBKACTAV9WEVGEMMVRZ";

/// A collection with one record whose body is under test and one link target.
fn write_body(directory: &Path, body: &str) {
    let head = record("Render Markdown");
    let head = head.split_once("## Decision").unwrap().0;
    fs::write(directory.join("body.md"), format!("{head}{body}")).unwrap();
    fs::write(
        directory.join("other record.md"),
        record("Another record").replace(ID, OTHER),
    )
    .unwrap();
}

#[test]
fn record_content_is_a_tree_of_known_nodes() {
    let directory = TempDir::new().unwrap();
    write_body(
        directory.path(),
        "| Option | Cost |\n| --- | ---: |\n| Redis | *10* |\n\n- One wraps\n  over two lines\n  - Nested\n- [x] Done\n\n3. First\n\n   ```sh\n   vrdx list\n   ```\n4. Second\n\n> Two\n> lines\n\n~~~\n# code\n~~~\n\n---\n\n~~gone~~ \\*plain\\*\n",
    );
    let server = Dashboard::start(directory.path());
    assert_eq!(
        server.content(ID),
        json!([
            {"t":"table","align":["","right"],"c":[
                {"t":"thead","c":[{"t":"td","c":["Option"]},{"t":"td","c":["Cost"]}]},
                {"t":"tr","c":[{"t":"td","c":["Redis"]},{"t":"td","c":[{"t":"em","c":["10"]}]}]}
            ]},
            {"t":"ul","c":[
                {"t":"li","c":["One wraps\nover two lines",{"t":"ul","c":[{"t":"li","c":["Nested"]}]}]},
                {"t":"li","c":[{"t":"task","done":true},"Done"]}
            ]},
            {"t":"ol","start":3,"c":[
                {"t":"li","c":[{"t":"p","c":["First"]},{"t":"pre","c":["vrdx list\n"]}]},
                {"t":"li","c":[{"t":"p","c":["Second"]}]}
            ]},
            {"t":"quote","c":[{"t":"p","c":["Two\nlines"]}]},
            {"t":"pre","c":["# code\n"]},
            {"t":"hr"},
            {"t":"p","c":[{"t":"del","c":["gone"]}," *plain*"]}
        ])
    );
    // The collection request does not carry the parsed content.
    assert!(!server.get("/api/graph").contains("\"content\""));
}

#[test]
fn record_content_keeps_html_as_text_and_links_only_safe_addresses() {
    let directory = TempDir::new().unwrap();
    write_body(
        directory.path(),
        "<script>alert(1)</script>\n\nA <img src=x onerror=alert(2)> b\n\n[web](https://example.com/a_(b)) [mail](mailto:a@example.com) <b@example.com> [bad](javascript:alert(1)) [entity](java&#10;script:alert(1)) [data](data:text/html,x) [caps](JaVaScRiPt:alert(1)) [slashes](//evil.example) [other](./other%20record.md#why) [gone](missing.md) ![diagram](https://example.com/x.png) [![badge](https://example.com/b.svg)](https://example.com)\n",
    );
    let server = Dashboard::start(directory.path());
    let content = server.content(ID);
    assert_eq!(
        content[0],
        json!({"t":"html","c":["<script>alert(1)</script>\n"]})
    );
    assert_eq!(
        content[1],
        json!({"t":"p","c":["A <img src=x onerror=alert(2)> b"]})
    );
    let links: Vec<&Value> = content[2]["c"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|node| node.is_object())
        .collect();
    let targets: Vec<&Value> = links.iter().map(|node| &node["link"]).collect();
    assert_eq!(
        json!(targets),
        json!([
            {"href":"https://example.com/a_(b)"},
            {"href":"mailto:a@example.com"},
            {"href":"mailto:b@example.com"},
            {"target":"javascript:alert(1)"},
            {"target":"java\nscript:alert(1)"},
            {"target":"data:text/html,x"},
            {"target":"JaVaScRiPt:alert(1)"},
            {"target":"//evil.example"},
            {"record":OTHER},
            {"target":"missing.md"},
            {"href":"https://example.com/x.png"},
            {"href":"https://example.com"}
        ])
    );
    assert_eq!(links[10]["t"], "img");
    // HTML cannot nest links, so an image inside a link has none of its own.
    assert_eq!(links[11]["c"], json!([{"t":"img","c":["badge"]}]));
}

#[test]
fn record_endpoint_rejects_bad_ids_and_foreign_requests() {
    let directory = TempDir::new().unwrap();
    write_body(directory.path(), "Text\n");
    let server = Dashboard::start(directory.path());
    let error = |path: &str| {
        let response = server.get(path);
        let status = response.split(' ').nth(1).unwrap().to_owned();
        let value: Value =
            serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(value["ok"], false, "{path}");
        assert!(!value["error"]["hint"].as_str().unwrap().is_empty());
        (status, value["error"]["code"].as_str().unwrap().to_owned())
    };
    assert_eq!(
        error("/api/record?id=01AAAAAAAAAAAAAAAAAAAAAAAA"),
        ("404".into(), "not_found".into())
    );
    for path in [
        "/api/record?id=",
        "/api/record?id=01ARZ3",
        "/api/record?id=01arz3ndektsv4rrffq69g5fav",
        "/api/record?id=..%2fbody.md",
        "/api/record?id=01ARZ3NDEKTSV4RRFFQ69G5FAV&x=1",
        "/api/record?other=1",
    ] {
        assert_eq!(error(path), ("400".into(), "usage".into()), "{path}");
    }
    let path = format!("/api/record?id={ID}");
    assert!(
        server
            .request("GET", &path, "evil.example", "")
            .starts_with("HTTP/1.1 403")
    );
    assert!(
        server
            .request(
                "GET",
                &path,
                &server.address,
                "Origin: https://evil.example\r\n"
            )
            .starts_with("HTTP/1.1 403")
    );
    // Another unreadable file does not hide a readable record.
    fs::write(directory.path().join("broken.md"), "missing metadata").unwrap();
    assert_eq!(server.content(ID), json!([{"t":"p","c":["Text"]}]));
}

#[test]
fn record_content_limits_nesting() {
    fn depth(value: &Value) -> usize {
        value["c"]
            .as_array()
            .map_or(0, |nodes| nodes.iter().map(depth).max().unwrap_or(0) + 1)
    }
    let directory = TempDir::new().unwrap();
    write_body(directory.path(), "");
    let server = Dashboard::start(directory.path());
    for body in [
        format!("{} deep", ">".repeat(20_000)),
        format!("{} deep", "- ".repeat(5_000)),
        format!("{}deep{}", "*a **b ".repeat(1_000), "** *".repeat(1_000)),
        format!(
            "{} | a | b |\n{0} | - | - |\n{0} | deep | d |",
            ">".repeat(31)
        ),
    ] {
        write_body(directory.path(), &body);
        let content = server.content(ID);
        assert!(content.to_string().contains("deep"));
        let deepest = content.as_array().unwrap().iter().map(depth).max().unwrap();
        assert!(deepest <= 33, "{deepest}");
    }
}

#[test]
fn collection_is_named_after_its_project() {
    let root = TempDir::new().unwrap();
    let root = root.path().canonicalize().unwrap();
    let repository = root.join("shop");
    fs::create_dir_all(repository.join(".git")).unwrap();
    for (directory, name, path) in [
        ("orders-api/decisions", "orders-api", "decisions"),
        ("orders-api/docs/decisions", "orders-api", "docs/decisions"),
        // A service inside a larger repository keeps its own name.
        ("shop/billing/decisions", "billing", "decisions"),
        ("shop/notes/adr", "shop", "notes/adr"),
        // Without a repository, only the usual folder names point to a project.
        ("payments/docs/adr", "payments", "docs/adr"),
        ("payments/adrs", "payments", "adrs"),
        ("payments/records", "records", ""),
    ] {
        let directory = root.join(directory);
        fs::create_dir_all(&directory).unwrap();
        let server = Dashboard::start(&directory);
        let collection = server.graph()["data"]["collection"].take();
        assert_eq!(collection["name"], name);
        assert_eq!(collection["path"], path);
        assert_eq!(
            collection["command"],
            format!("vrdx --dir {}", directory.display())
        );
    }
}

#[test]
fn first_command_reaches_the_collection_from_the_same_terminal() {
    let root = TempDir::new().unwrap();
    let root = root.path().canonicalize().unwrap();
    for (folder, command) in [
        ("decisions", "vrdx"),
        ("docs/adr", "vrdx --dir docs/adr"),
        ("team notes", "vrdx --dir 'team notes'"),
        // Without the equals sign, these names would be read as another flag.
        ("-notes", "vrdx --dir=-notes"),
        ("--team notes", "vrdx --dir='--team notes'"),
    ] {
        let directory = root.join(folder);
        fs::create_dir_all(&directory).unwrap();
        let server = Dashboard::start_from(&root, &directory);
        assert_eq!(server.graph()["data"]["collection"]["command"], command);
    }
    let server = Dashboard::start_from(&root.join("-notes"), &root.join("-notes"));
    assert_eq!(
        server.graph()["data"]["collection"]["command"],
        "vrdx --dir ."
    );
}
