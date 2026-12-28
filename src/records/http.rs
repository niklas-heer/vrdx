//! Just enough HTTP for the local dashboard: one request and one answer per connection.
//!
//! Every connection has its own short-lived thread, so a slow or idle client never holds up
//! another one.

use std::{
    borrow::Cow,
    io::{self, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// Browsers send the cookies of every local tool, whatever its port.
const MAX_HEAD: usize = 64 * 1024;
const MAX_HEADERS: usize = 100;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_mins(1);
/// Total time for the client to close its side after the answer.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
const RETRY_DELAY: Duration = Duration::from_millis(50);
/// Two minutes, so that idle and slow connections reach their timeouts and free their files.
const MAX_FAILURES: usize = 2400;

pub(super) struct Request {
    pub(super) method: String,
    pub(super) url: String,
    headers: Vec<(String, String)>,
}
impl Request {
    /// The values of every header with this name.
    pub(super) fn values(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub(super) struct Answer {
    pub(super) status: u16,
    pub(super) content_type: &'static str,
    pub(super) body: Cow<'static, str>,
}
impl Answer {
    pub(super) fn text(status: u16, body: &'static str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: body.into(),
        }
    }
}

/// Read up to the empty line that ends the headers. `None` means the client sent something else.
fn read(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let mut head = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let length = stream.read(&mut chunk)?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(chunk.get(..length).unwrap_or_default());
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut request = httparse::Request::new(&mut headers);
        match request.parse(&head) {
            Ok(httparse::Status::Complete(_)) => {
                return Ok(Some(Request {
                    method: request.method.unwrap_or_default().to_owned(),
                    url: request.path.unwrap_or_default().to_owned(),
                    headers: request
                        .headers
                        .iter()
                        .map(|header| {
                            let value = String::from_utf8_lossy(header.value).into_owned();
                            (header.name.to_owned(), value)
                        })
                        .collect(),
                }));
            }
            Ok(httparse::Status::Partial) if head.len() < MAX_HEAD => {}
            _ => return Ok(None),
        }
    }
}

fn answer(
    mut stream: TcpStream,
    headers: &str,
    handle: impl Fn(&Request) -> Answer,
) -> io::Result<()> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let Answer {
        status,
        content_type,
        body,
    } = read(&mut stream)?.map_or_else(
        || Answer::text(400, "This is not a valid HTTP request.\n"),
        |request| handle(&request),
    );
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        422 => "Unprocessable Content",
        _ => "Internal Server Error",
    };
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n"
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    // Closing while unread data is left, such as the body of a refused POST, would discard
    // the answer on its way to the client.
    stream.shutdown(Shutdown::Write)?;
    let answered = Instant::now();
    let mut rest = [0; 4096];
    while let Some(left) = CLOSE_TIMEOUT
        .checked_sub(answered.elapsed())
        .filter(|left| !left.is_zero())
    {
        stream.set_read_timeout(Some(left))?;
        if stream.read(&mut rest)? == 0 {
            break;
        }
    }
    Ok(())
}

/// Answer requests until the listener keeps failing. `headers` go with every answer.
pub(super) fn serve(
    listener: &TcpListener,
    headers: &'static str,
    handle: impl Fn(&Request) -> Answer + Send + Sync + 'static,
) -> io::Error {
    let handle = Arc::new(handle);
    let mut failures = 0_usize;
    loop {
        let started = listener.accept().and_then(|(stream, _)| {
            let handle = Arc::clone(&handle);
            // A browser closing its tab must not stop the dashboard.
            thread::Builder::new().spawn(move || {
                let _ = answer(stream, headers, &*handle);
            })
        });
        match started {
            Ok(_) => failures = 0,
            // A client that left early or too many open files; both can pass.
            Err(error) => {
                failures = failures.saturating_add(1);
                if failures > MAX_FAILURES {
                    return error;
                }
                thread::sleep(RETRY_DELAY);
            }
        }
    }
}
