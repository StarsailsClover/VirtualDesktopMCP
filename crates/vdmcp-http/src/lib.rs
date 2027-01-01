// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! Shared Streamable HTTP transport (MCP revision 2025-06-18) used by both
//! `vdmcp-mcp` and `vdmcp-harness`.
//!
//! One endpoint (`/mcp`) carrying JSON-RPC 2.0 over plain HTTP/1.1:
//!
//! - `POST /mcp` with an `initialize` request creates a session (one fresh
//!   line handler from the factory) and returns the JSON-RPC response
//!   (`application/json`) plus an `Mcp-Session-Id` response header. Later
//!   POSTs must echo that header. Requests get their JSON-RPC response
//!   (`200`); notifications / responses get `202 Accepted` with an empty body.
//! - `GET /mcp` with `Accept: text/event-stream` opens this session's SSE
//!   stream (`200`, `text/event-stream`). Server-initiated JSON-RPC messages
//!   pushed through the handler's [`EventHub`] are written as `event: message`
//!   / `data: <json>` events; SSE comments (`: connected`, `: keep-alive`)
//!   keep the stream alive. Only one stream per session is allowed — a second
//!   concurrent `GET` gets `409 Conflict`. A missing session header is `400`,
//!   an unknown session `404`, and a missing `Accept: text/event-stream` is
//!   `406 Not Acceptable`. Events are best-effort (no replay / `Last-Event-ID`).
//! - `DELETE /mcp` with the session header terminates the session (`204`),
//!   closes its SSE stream if one is open, and drops its handler (the harness
//!   closes its open desktops and kills its inner `vdmcp-mcp` child there).
//! - Missing session header on a non-initialize request → `400`; unknown or
//!   terminated session → `404`; malformed JSON → `400` with a `-32700`
//!   JSON-RPC error object.
//!
//! Hardening: binds loopback by default, rejects foreign `Origin` headers
//! (DNS-rebinding guard), caps headers/body, and can require an
//! `Authorization: Bearer <token>` when a token is configured.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// The single MCP endpoint path.
pub const MCP_PATH: &str = "/mcp";

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_HEADER_COUNT: usize = 100;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Alpha 21: bound on concurrently live Streamable HTTP sessions per server.
pub const MAX_SESSIONS: usize = 64;
/// Alpha 21: bound on queued server-initiated messages per SSE stream.
pub const MAX_SSE_QUEUE: usize = 256;
const IO_TIMEOUT: Duration = Duration::from_secs(20);
/// Default interval between SSE `: keep-alive` comments (Alpha 18).
pub const SSE_HEARTBEAT: Duration = Duration::from_secs(15);
/// How often an open SSE stream checks for session deletion / EOF (Alpha 18).
const SSE_CLOSE_POLL: Duration = Duration::from_millis(25);

/// Protocol revisions this transport accepts in `MCP-Protocol-Version`.
/// `2025-06-18` is the default; older revisions are accepted because the
/// stdio servers also negotiate them.
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// One newline-delimited JSON-RPC server instance, as exposed over stdio by
/// the binaries. `rpc_line` takes one request line and returns the response
/// line, or `None` for notifications / client responses.
pub trait LineHandler: Send + 'static {
    fn rpc_line(&mut self, line: &str) -> Option<String>;
    /// Alpha 18: optional outlet for server-initiated JSON-RPC messages
    /// delivered on this session's `GET /mcp` SSE stream. The transport calls
    /// this once right after creating the handler on `initialize`, so it must
    /// be cheap and must not wait for a stream to be open.
    fn event_hub(&self) -> Option<EventHub> {
        None
    }
}

fn lock_mutex<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sending half of one session's SSE channel.
#[derive(Clone, Debug)]
pub struct EventSink {
    tx: SyncSender<String>,
}

impl EventSink {
    /// Queue one raw JSON-RPC message string (`serde_json` emits single-line JSON).
    /// Alpha 21: bounded and non-blocking; a full queue drops the newest message
    /// (callers reconcile from state) instead of growing memory without bound.
    pub fn send(&self, message: impl Into<String>) -> bool {
        self.tx.try_send(message.into()).is_ok()
    }
    pub fn send_json(&self, message: &Value) -> bool {
        self.send(message.to_string())
    }
    pub fn send_notification(&self, method: &str, params: &Value) -> bool {
        self.send_json(&serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }
    pub fn send_request(&self, id: Value, method: &str, params: &Value) -> bool {
        self.send_json(&serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
    }
}

/// Cloneable, thread-safe outlet for server-initiated messages. Handlers keep
/// one (or clone it into worker threads) and call `send_*`; when no SSE stream
/// is attached, sends return `false` and are dropped (best-effort, no replay).
#[derive(Clone, Default)]
pub struct EventHub {
    current: Arc<Mutex<Option<EventSink>>>,
}

impl EventHub {
    pub fn new() -> Self {
        Self::default()
    }
    fn attach(&self, sink: EventSink) {
        *lock_mutex(&self.current) = Some(sink);
    }
    fn detach(&self) {
        *lock_mutex(&self.current) = None;
    }
    /// True while a `GET /mcp` stream is attached.
    pub fn is_attached(&self) -> bool {
        lock_mutex(&self.current).is_some()
    }
    /// Push one raw JSON-RPC message; `false` when nobody is listening.
    pub fn send(&self, message: impl Into<String>) -> bool {
        let mut current = lock_mutex(&self.current);
        let Some(sink) = current.as_ref() else {
            return false;
        };
        let outcome = sink.tx.try_send(message.into());
        match outcome {
            Ok(()) => true,
            // Alpha 21: the stream is alive but slow; drop the newest message
            // and keep the sink attached so later notifications still flow.
            Err(TrySendError::Full(_)) => false,
            Err(TrySendError::Disconnected(_)) => {
                // The stream went away without detaching yet.
                *current = None;
                false
            }
        }
    }
    pub fn send_json(&self, message: &Value) -> bool {
        self.send(message.to_string())
    }
    pub fn send_notification(&self, method: &str, params: &Value) -> bool {
        self.send_json(&serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }
    pub fn send_request(&self, id: Value, method: &str, params: &Value) -> bool {
        self.send_json(&serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
    }
}

struct Session<T> {
    handler: Arc<Mutex<T>>,
    hub: EventHub,
    sse_open: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
}

struct Shared<F, T> {
    sessions: Mutex<HashMap<String, Arc<Session<T>>>>,
    token: Option<String>,
    realm: String,
    factory: F,
}

/// A bound Streamable HTTP server. Call [`HttpServer::run`] to accept requests.
pub struct HttpServer<F, T> {
    listener: TcpListener,
    local_addr: SocketAddr,
    shared: Arc<Shared<F, T>>,
    heartbeat: Duration,
}

impl<F, T> HttpServer<F, T>
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    /// Bind `addr` (e.g. `127.0.0.1:7331` or `127.0.0.1:0`). `realm` is used
    /// in the `WWW-Authenticate: Bearer realm="…"` challenge. `factory` is
    /// called once per `initialize` to create that session's handler. When
    /// `token` is `Some`, every request must carry `Authorization: Bearer
    /// <token>`.
    pub fn bind(addr: &str, token: Option<String>, realm: &str, factory: F) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        let local_addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            sessions: Mutex::new(HashMap::new()),
            token,
            realm: realm.to_string(),
            factory,
        });
        Ok(Self { listener, local_addr, shared, heartbeat: SSE_HEARTBEAT })
    }

    /// Override the SSE `: keep-alive` interval (clamped to >= 5 ms; tests use
    /// a short one). Must be called before [`HttpServer::run`].
    pub fn with_heartbeat(mut self, interval: Duration) -> Self {
        self.heartbeat = interval.max(Duration::from_millis(5));
        self
    }

    /// The actual bound address (useful when binding port `0`).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Accept connections forever (one thread per connection).
    pub fn run(self) {
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else { continue };
            let shared = self.shared.clone();
            let heartbeat = self.heartbeat;
            std::thread::spawn(move || handle_connection(stream, &shared, heartbeat));
        }
    }
}

/// Bind and serve forever; prints one startup line to stderr.
///
/// `name` is the binary name (also the bearer-auth realm), `version` its
/// version string.
pub fn serve<F, T>(
    name: &str,
    version: &str,
    addr: &str,
    token: Option<String>,
    factory: F,
) -> std::io::Result<()>
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    let server = HttpServer::bind(addr, token, name, factory)?;
    eprintln!(
        "{name} {version} — Streamable HTTP listening on http://{}{} (POST JSON-RPC 2.0, GET SSE; Ctrl-C to stop)",
        server.local_addr(),
        MCP_PATH
    );
    server.run();
    Ok(())
}

/// True for `http(s)://localhost...`, `127.0.0.1...` and `[::1]...` origins.
pub fn is_local_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    let host = if let Some(after_bracket) = authority.strip_prefix('[') {
        after_bracket.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// `Some(true)` for an address whose resolved IPs are all loopback,
/// `Some(false)` for a resolvable non-loopback address, `None` when the
/// address does not resolve.
pub fn is_loopback(addr: &str) -> Option<bool> {
    let mut addrs = addr.to_socket_addrs().ok()?;
    let first = addrs.next()?;
    Some(std::iter::once(first).chain(addrs).all(|a| a.ip().is_loopback()))
}

fn new_session_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    // `RandomState::new()` is keyed from OS randomness, so two hashes with
    // different salts give 128 unpredictable bits without extra crates.
    let mut id = String::with_capacity(32);
    for salt in [0u64, 0x9e37_79b9_7f4a_7c15u64] {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(nanos ^ salt);
        h.write_u64(count);
        h.write_u64(pid);
        id.push_str(&format!("{:016x}", h.finish()));
    }
    id
}

// ---------------------------------------------------------------------------
// HTTP/1.1 plumbing
// ---------------------------------------------------------------------------

struct Request {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct HttpFail {
    /// `0` means "drop the connection without answering".
    status: u16,
    message: String,
    www_authenticate: bool,
}

impl HttpFail {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), www_authenticate: false }
    }

    fn silent() -> Self {
        Self { status: 0, message: String::new(), www_authenticate: false }
    }
}

struct Response {
    status: u16,
    content_type: Option<&'static str>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn json(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: Some("application/json"),
            headers: Vec::new(),
            body: body.into().into_bytes(),
        }
    }

    fn text(status: u16, message: impl Into<String>) -> Self {
        Self::json(status, serde_json::json!({ "error": message.into() }).to_string())
    }

    fn empty(status: u16) -> Self {
        Self { status, content_type: None, headers: Vec::new(), body: Vec::new() }
    }

    fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }
}

fn rpc_fail(status: u16, code: i64, message: &str) -> Response {
    Response::json(
        status,
        serde_json::json!({ "jsonrpc": "2.0", "id": null, "error": { "code": code, "message": message } })
            .to_string(),
    )
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        _ => "Error",
    }
}

/// What one routed request produced: either a complete response or an open
/// SSE stream that takes over the connection until the session/stream ends.
enum RouteReply {
    Response(Response),
    Sse(SseStream),
}

impl From<Response> for RouteReply {
    fn from(resp: Response) -> Self {
        RouteReply::Response(resp)
    }
}

/// Transport-side handle of an open `GET /mcp` stream. It deliberately holds
/// no handler reference (only the hub / flags) so `DELETE /mcp` drops the
/// session handler immediately even while its stream is winding down.
struct SseStream {
    rx: Receiver<String>,
    hub: EventHub,
    sse_open: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
}

fn handle_connection<F, T>(mut stream: TcpStream, shared: &Arc<Shared<F, T>>, heartbeat: Duration)
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let parsed = {
        let mut reader = BufReader::new(&stream);
        read_request(&mut reader)
    };
    match parsed {
        Ok(req) => match route(req, shared) {
            RouteReply::Response(resp) => {
                let _ = write_response(&mut stream, resp);
            }
            RouteReply::Sse(sse) => {
                // Best effort: the client may already be gone.
                let _ = write_event_stream(stream, sse, heartbeat);
            }
        },
        Err(fail) => {
            if fail.status != 0 {
                let resp = if fail.www_authenticate {
                    Response::text(fail.status, &fail.message)
                        .header("WWW-Authenticate", format!("Bearer realm=\"{}\"", shared.realm))
                } else {
                    rpc_fail(fail.status, -32700, &fail.message)
                };
                let _ = write_response(&mut stream, resp);
            }
        }
    }
}

fn read_request<R: BufRead>(reader: &mut R) -> Result<Request, HttpFail> {
    let mut line = String::new();
    let n = reader.read_line(&mut line).map_err(|_| HttpFail::silent())?;
    if n == 0 || n > MAX_HEADER_BYTES {
        return Err(HttpFail::silent());
    }
    let mut parts = line.trim_end_matches(['\r', '\n']).split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(HttpFail::new(400, "malformed request line"));
    };
    if !version.starts_with("HTTP/1.") {
        return Err(HttpFail::new(400, "only HTTP/1.1 is supported"));
    }
    let method = method.to_ascii_uppercase();
    let target = target.to_string();

    let mut headers = HashMap::new();
    let mut header_bytes = n;
    loop {
        let mut hline = String::new();
        let read = reader.read_line(&mut hline).map_err(|_| HttpFail::new(400, "unable to read headers"))?;
        if read == 0 {
            return Err(HttpFail::new(400, "unexpected end of headers"));
        }
        header_bytes += read;
        if header_bytes > MAX_HEADER_BYTES || headers.len() > MAX_HEADER_COUNT {
            return Err(HttpFail::new(431, "request headers too large"));
        }
        let hline = hline.trim_end_matches(['\r', '\n']);
        if hline.is_empty() {
            break;
        }
        let Some((name, value)) = hline.split_once(':') else {
            return Err(HttpFail::new(400, "malformed header"));
        };
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }

    if headers.get("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        return Err(HttpFail::new(501, "Transfer-Encoding: chunked is not supported; send Content-Length"));
    }
    let length: usize = match headers.get("content-length") {
        Some(v) => v.parse().map_err(|_| HttpFail::new(400, "invalid Content-Length"))?,
        None => 0,
    };
    if length > MAX_BODY_BYTES {
        return Err(HttpFail::new(413, "request body too large"));
    }
    let mut body = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut body).map_err(|_| HttpFail::new(400, "unable to read request body"))?;
    }
    Ok(Request { method, target, headers, body })
}

fn write_response(stream: &mut TcpStream, resp: Response) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", resp.status, reason(resp.status));
    if let Some(ct) = resp.content_type {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    for (k, v) in &resp.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n", resp.body.len()));
    stream.write_all(head.as_bytes())?;
    if !resp.body.is_empty() {
        stream.write_all(&resp.body)?;
    }
    stream.flush()
}

fn method_not_allowed() -> Response {
    Response::text(405, "only POST, GET and DELETE are allowed on /mcp").header("Allow", "POST, GET, DELETE")
}

// ---------------------------------------------------------------------------
// SSE stream (GET /mcp) — Alpha 18
// ---------------------------------------------------------------------------

fn write_sse_message(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    stream.write_all(b"event: message\n")?;
    for line in message.split('\n') {
        stream.write_all(b"data: ")?;
        stream.write_all(line.trim_end_matches('\r').as_bytes())?;
        stream.write_all(b"\n")?;
    }
    stream.write_all(b"\n")?;
    stream.flush()
}

/// Serve one `GET /mcp` SSE connection until the client goes away or the
/// session is deleted. HTTP/1.1 close-delimited stream (no Content-Length);
/// `: connected` primes the response, `: keep-alive` comments every
/// `heartbeat`. JSON-RPC messages arrive from the handler's [`EventHub`].
fn write_event_stream(mut stream: TcpStream, sse: SseStream, heartbeat: Duration) -> std::io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\nX-Accel-Buffering: no\r\n\r\n",
    )?;
    stream.write_all(b": connected\n\n")?;
    stream.flush()?;
    // Short read timeout so `peek` can notice a client-side EOF promptly (a
    // blocking peek with a 2 ms timeout costs almost nothing; unexpected
    // inbound bytes are never consumed).
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2)));
    let poll = SSE_CLOSE_POLL.min(heartbeat);
    let mut last_write = Instant::now();
    loop {
        if sse.closed.load(Ordering::SeqCst) {
            break;
        }
        let mut probe = [0u8; 1];
        match stream.peek(&mut probe) {
            Ok(0) => break, // peer closed the connection
            Ok(_) => {}     // ignore unexpected inbound bytes
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
        match sse.rx.recv_timeout(poll) {
            Ok(message) => {
                if write_sse_message(&mut stream, &message).is_err() {
                    break;
                }
                last_write = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {
                if last_write.elapsed() >= heartbeat {
                    if stream.write_all(b": keep-alive\n\n").and_then(|_| stream.flush()).is_err() {
                        break;
                    }
                    last_write = Instant::now();
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // Order matters: detach while `sse_open` is still true, then release the
    // slot, so a new GET can never attach between detach and clearing.
    sse.hub.detach();
    sse.sse_open.store(false, Ordering::SeqCst);
    let _ = stream.shutdown(Shutdown::Both);
    Ok(())
}

// ---------------------------------------------------------------------------
// Routing
// ---------------------------------------------------------------------------

fn route<F, T>(req: Request, shared: &Arc<Shared<F, T>>) -> RouteReply
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    let path = req.target.split('?').next().unwrap_or("");
    if path != MCP_PATH {
        return Response::text(404, "not found: the MCP endpoint is /mcp").into();
    }

    // DNS-rebinding guard: browsers always send Origin; non-browser clients
    // (agents) normally do not. Only loopback origins are accepted.
    if let Some(origin) = req.headers.get("origin") {
        if !is_local_origin(origin) {
            return Response::text(403, format!("forbidden Origin: {origin}")).into();
        }
    }

    if let Some(token) = &shared.token {
        let authorized = req
            .headers
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .is_some_and(|t| t == token.as_str());
        if !authorized {
            let mut resp = Response::text(401, "missing or invalid bearer token");
            resp.headers
                .push(("WWW-Authenticate".to_string(), format!("Bearer realm=\"{}\"", shared.realm)));
            return resp.into();
        }
    }

    match req.method.as_str() {
        "POST" => handle_post(req, shared).into(),
        "GET" => handle_get(&req, shared),
        "DELETE" => handle_delete(&req, shared).into(),
        _ => method_not_allowed().into(),
    }
}

fn handle_post<F, T>(req: Request, shared: &Arc<Shared<F, T>>) -> Response
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    if req.body.is_empty() {
        return rpc_fail(400, -32700, "parse error: empty request body");
    }
    let msg: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => return rpc_fail(400, -32700, &format!("parse error: {e}")),
    };
    let Some(obj) = msg.as_object() else {
        return rpc_fail(400, -32600, "invalid request: body must be a single JSON-RPC object");
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return rpc_fail(400, -32600, "invalid request: jsonrpc must be \"2.0\"");
    }
    let method = obj.get("method").and_then(Value::as_str).unwrap_or("");
    if method.is_empty() {
        return rpc_fail(400, -32600, "invalid request: missing method");
    }
    if let Some(version) = req.headers.get("mcp-protocol-version") {
        if !SUPPORTED_PROTOCOL_VERSIONS.contains(&version.as_str()) {
            return Response::text(400, format!("unsupported MCP-Protocol-Version: {version}"));
        }
    }

    let is_initialize = method == "initialize";
    let session: Arc<Session<T>> = if is_initialize {
        let id = new_session_id();
        let server = Arc::new(Mutex::new((shared.factory)()));
        // Ask the freshly created handler for its event hub before any RPC can
        // contend on the handler lock; later GETs attach without touching it.
        let hub = lock_server(&server).event_hub().unwrap_or_default();
        let session = Arc::new(Session {
            handler: server,
            hub,
            sse_open: Arc::new(AtomicBool::new(false)),
            closed: Arc::new(AtomicBool::new(false)),
        });
        {
            let mut sessions = shared.sessions.lock().unwrap_or_else(|e| e.into_inner());
            // Alpha 21: bound live sessions; clients must DELETE old sessions
            // before opening more than MAX_SESSIONS on one server.
            if sessions.len() >= MAX_SESSIONS {
                return Response::text(
                    429,
                    format!("too many sessions (max {MAX_SESSIONS}); close unused sessions with DELETE /mcp first"),
                );
            }
            sessions.insert(id.clone(), session.clone());
        }
        let body = String::from_utf8_lossy(&req.body).to_string();
        let reply = lock_server(&session.handler).rpc_line(&body);
        return match reply {
            Some(resp) => Response::json(200, resp).header("Mcp-Session-Id", id),
            None => Response::empty(202).header("Mcp-Session-Id", id),
        };
    } else {
        let Some(id) = req.headers.get("mcp-session-id") else {
            return Response::text(400, "bad request: Mcp-Session-Id header is required");
        };
        let found = shared
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned();
        match found {
            Some(session) => session,
            None => return Response::text(404, "session not found"),
        }
    };

    let body = String::from_utf8_lossy(&req.body).to_string();
    let reply = lock_server(&session.handler).rpc_line(&body);
    match reply {
        Some(resp) => Response::json(200, resp),
        // Notification or a response to a server→client request: accepted, no body.
        None => Response::empty(202),
    }
}

/// `GET /mcp`: open this session's SSE stream for server-initiated messages.
fn handle_get<F, T>(req: &Request, shared: &Arc<Shared<F, T>>) -> RouteReply
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    let Some(id) = req.headers.get("mcp-session-id") else {
        return Response::text(400, "bad request: Mcp-Session-Id header is required").into();
    };
    let accept = req.headers.get("accept").map(|v| v.to_ascii_lowercase()).unwrap_or_default();
    let accepts_sse = accept
        .split(',')
        .any(|part| part.split(';').next().unwrap_or("").trim() == "text/event-stream");
    if !accepts_sse {
        return Response::text(406, "bad request: GET /mcp needs Accept: text/event-stream").into();
    }
    let session = shared
        .sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(id)
        .cloned();
    let Some(session) = session else {
        return Response::text(404, "session not found").into();
    };
    // One SSE stream per session: MCP allows the server to answer a second
    // concurrent GET with 409 Conflict instead of fanning out two streams.
    if session.sse_open.swap(true, Ordering::SeqCst) {
        return Response::text(409, "conflict: an SSE stream is already open for this session").into();
    }
    let (tx, rx) = mpsc::sync_channel::<String>(MAX_SSE_QUEUE);
    session.hub.attach(EventSink { tx });
    RouteReply::Sse(SseStream {
        rx,
        hub: session.hub.clone(),
        sse_open: session.sse_open.clone(),
        closed: session.closed.clone(),
    })
}

fn handle_delete<F, T>(req: &Request, shared: &Arc<Shared<F, T>>) -> Response
where
    F: Fn() -> T + Send + Sync + 'static,
    T: LineHandler,
{
    let Some(id) = req.headers.get("mcp-session-id") else {
        return Response::text(400, "bad request: Mcp-Session-Id header is required");
    };
    let removed = shared
        .sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(id);
    match removed {
        // Dropping the session outside the map lock lets a session's cleanup
        // (e.g. closing desktops over stdio) run without blocking others. The
        // closed flag + hub detach wake an open SSE stream so it exits too;
        // `SseStream` holds no handler reference, so the handler drops now.
        Some(session) => {
            session.closed.store(true, Ordering::SeqCst);
            session.hub.detach();
            drop(session);
            Response::empty(204)
        }
        None => Response::text(404, "session not found"),
    }
}

fn lock_server<T>(server: &Arc<Mutex<T>>) -> std::sync::MutexGuard<'_, T> {
    server.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------
// Tests: real sockets on 127.0.0.1:0
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"http-test","version":"1.0"}}}"#;
    const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

    /// Canned JSON-RPC server: answers initialize / tools/list / tools/call
    /// and keeps a per-session call counter so tests can tell sessions apart.
    struct Stub {
        calls: u32,
    }

    impl LineHandler for Stub {
        fn rpc_line(&mut self, line: &str) -> Option<String> {
            let v: Value = serde_json::from_str(line).ok()?;
            let method = v.get("method")?.as_str()?;
            let id = v.get("id")?;
            let result = match method {
                "initialize" => serde_json::json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "stub", "version": "1.0" },
                }),
                "tools/list" => serde_json::json!({
                    "tools": [ { "name": "echo", "inputSchema": { "type": "object" } } ],
                }),
                "tools/call" => {
                    self.calls += 1;
                    serde_json::json!({
                        "content": [ { "type": "text", "text": self.calls.to_string() } ],
                        "isError": false,
                    })
                }
                other => {
                    return Some(
                        serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "error": { "code": -32601, "message": format!("method not found: {other}") }
                        })
                        .to_string(),
                    );
                }
            };
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        }
    }

    fn start(token: Option<&str>) -> SocketAddr {
        let server = HttpServer::bind("127.0.0.1:0", token.map(str::to_string), "vdmcp-test", || Stub { calls: 0 })
            .expect("bind");
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());
        addr
    }

    struct Reply {
        status: u16,
        headers: HashMap<String, String>,
        body: String,
    }

    fn request(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Reply {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut raw = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("\r\n");
        raw.push_str(body);
        stream.write_all(raw.as_bytes()).expect("write request");
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).expect("read response");
        let text = String::from_utf8_lossy(&buf).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").expect("http head/body separator");
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let mut parsed = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                parsed.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        Reply { status, headers: parsed, body: body.to_string() }
    }

    fn json_body(reply: &Reply) -> Value {
        serde_json::from_str(&reply.body).unwrap_or_else(|e| panic!("not JSON ({e}): {:?}", reply.body))
    }

    fn post(addr: SocketAddr, headers: &[(&str, &str)], body: &str) -> Reply {
        request(addr, "POST", "/mcp", headers, body)
    }

    /// Handler that exposes its `EventHub` to the test so server-initiated
    /// messages can be pushed while an SSE stream is open.
    struct HubStub {
        hub: EventHub,
    }

    impl LineHandler for HubStub {
        fn rpc_line(&mut self, line: &str) -> Option<String> {
            let v: Value = serde_json::from_str(line).ok()?;
            let method = v.get("method")?.as_str()?;
            let id = v.get("id")?;
            let result = match method {
                "initialize" => serde_json::json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "hub-stub", "version": "1.0" },
                }),
                "tools/list" => serde_json::json!({ "tools": [] }),
                _ => return None,
            };
            Some(serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        }
        fn event_hub(&self) -> Option<EventHub> {
            Some(self.hub.clone())
        }
    }

    /// Minimal SSE client: parses the response head, keeps any bytes that
    /// arrived with it, then reads incrementally (wait_for / read_to_eof).
    struct SseConn {
        stream: TcpStream,
        status: u16,
        headers: HashMap<String, String>,
        text: String,
    }

    impl SseConn {
        fn read_more(&mut self) -> std::io::Result<usize> {
            let mut chunk = [0u8; 1024];
            let n = self.stream.read(&mut chunk)?;
            if n > 0 {
                self.text.push_str(&String::from_utf8_lossy(&chunk[..n]));
            }
            Ok(n)
        }
        fn wait_for(&mut self, needle: &str) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !self.text.contains(needle) {
                if Instant::now() >= deadline {
                    panic!("SSE stream did not contain {needle:?} in time; got: {:?}", self.text);
                }
                match self.read_more() {
                    Ok(0) => panic!("SSE stream closed before {needle:?}; got: {:?}", self.text),
                    Ok(_) => {}
                    Err(e) => panic!("SSE read failed waiting for {needle:?}: {e}; got {:?}", self.text),
                }
            }
        }
        fn read_to_eof(&mut self) -> String {
            self.stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            loop {
                match self.read_more() {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) => panic!("SSE read_to_eof failed: {e}; got {:?}", self.text),
                }
            }
            self.text.clone()
        }
    }

    fn open_sse(addr: SocketAddr, headers: &[(&str, &str)]) -> SseConn {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut raw = format!("GET /mcp HTTP/1.1\r\nHost: {addr}\r\n");
        for (k, v) in headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("\r\n");
        stream.write_all(raw.as_bytes()).expect("write GET");
        let mut bytes: Vec<u8> = Vec::new();
        let head_end = loop {
            if let Some(pos) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos;
            }
            let mut chunk = [0u8; 512];
            let n = stream.read(&mut chunk).expect("read SSE head");
            assert!(n > 0, "connection closed before SSE headers: {:?}", String::from_utf8_lossy(&bytes));
            bytes.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
        let rest = String::from_utf8_lossy(&bytes[head_end + 4..]).into_owned();
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let mut headers = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        SseConn { stream, status, headers, text: rest }
    }

    #[test]
    fn initialize_session_tools_notification_and_delete() {
        let addr = start(None);
        let accept = "Accept: application/json, text/event-stream";

        // initialize → 200 + JSON + Mcp-Session-Id
        let r = post(addr, &[("Accept", "application/json, text/event-stream")], INIT);
        assert_eq!(r.status, 200, "{}", r.body);
        assert_eq!(r.headers.get("content-type").map(String::as_str), Some("application/json"));
        let sid = r.headers.get("mcp-session-id").cloned().expect("Mcp-Session-Id header");
        assert_eq!(sid.len(), 32, "session id should be 128-bit hex");
        let v = json_body(&r);
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], 1);
        assert_eq!(v["result"]["serverInfo"]["name"], "stub");
        assert_eq!(v["result"]["serverInfo"]["version"], "1.0");
        assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
        let _ = accept;

        // notifications/initialized → 202 with empty body
        let n = post(addr, &[("Mcp-Session-Id", sid.as_str())], INITIALIZED);
        assert_eq!(n.status, 202);
        assert!(n.body.is_empty());

        // tools/list → the stub's single tool
        let list = post(
            addr,
            &[("Mcp-Session-Id", sid.as_str()), ("MCP-Protocol-Version", "2025-06-18")],
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        );
        assert_eq!(list.status, 200, "{}", list.body);
        let v = json_body(&list);
        assert_eq!(v["id"], 2);
        assert_eq!(v["result"]["tools"].as_array().unwrap().len(), 1);
        assert_eq!(v["result"]["tools"][0]["name"], "echo");

        // tools/call → per-session counter starts at 1
        let call = post(
            addr,
            &[("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"echo","arguments":{}}}"#,
        );
        assert_eq!(call.status, 200, "{}", call.body);
        let v = json_body(&call);
        assert_eq!(v["result"]["isError"], false);
        assert_eq!(v["result"]["content"][0]["text"], "1");

        // unknown method → JSON-RPC error object (HTTP 200)
        let bad = post(addr, &[("Mcp-Session-Id", sid.as_str())], r#"{"jsonrpc":"2.0","id":4,"method":"nope"}"#);
        assert_eq!(bad.status, 200);
        assert_eq!(json_body(&bad)["error"]["code"], -32601);

        // non-initialize without session header → 400
        let missing = post(addr, &[], r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#);
        assert_eq!(missing.status, 400);

        // unknown session → 404
        let unknown = post(addr, &[("Mcp-Session-Id", "deadbeef")], r#"{"jsonrpc":"2.0","id":6,"method":"tools/list"}"#);
        assert_eq!(unknown.status, 404);

        // GET /mcp: session + Accept: text/event-stream required, then an SSE
        // stream opens; a second concurrent GET is 409 Conflict.
        let no_session = open_sse(addr, &[("Accept", "text/event-stream")]);
        assert_eq!(no_session.status, 400);
        let no_accept = open_sse(addr, &[("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(no_accept.status, 406);
        let unknown_get = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", "deadbeef")]);
        assert_eq!(unknown_get.status, 404);
        let mut sse = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(sse.status, 200);
        assert!(
            sse.headers.get("content-type").is_some_and(|v| v.starts_with("text/event-stream")),
            "{:?}",
            sse.headers
        );
        assert_eq!(sse.headers.get("cache-control").map(String::as_str), Some("no-cache"));
        sse.wait_for(": connected\n\n");
        let second = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(second.status, 409);
        // POST still works on the same session while its SSE stream is open.
        let ping = post(
            addr,
            &[("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"echo","arguments":{}}}"#,
        );
        assert_eq!(ping.status, 200, "{}", ping.body);
        assert_eq!(json_body(&ping)["result"]["content"][0]["text"], "2");

        // DELETE → 204 closes the SSE stream, then the session is gone → 404
        let del = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(del.status, 204);
        assert!(sse.read_to_eof().contains(": connected"));
        let after = post(addr, &[("Mcp-Session-Id", sid.as_str())], r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#);
        assert_eq!(after.status, 404);
    }

    #[test]
    fn sse_stream_pushes_server_initiated_messages_and_heartbeats() {
        let hub = EventHub::new();
        let factory_hub = hub.clone();
        let server = HttpServer::bind("127.0.0.1:0", None, "vdmcp-test", move || HubStub { hub: factory_hub.clone() })
            .expect("bind")
            .with_heartbeat(Duration::from_millis(40));
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());

        let init = post(addr, &[], INIT);
        let sid = init.headers.get("mcp-session-id").cloned().unwrap();
        // Before a GET stream attaches, pushes are dropped and report false.
        assert!(!hub.is_attached());
        assert!(!hub.send_notification("notifications/vdmcp/ignored", &serde_json::json!({})));

        let mut sse = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(sse.status, 200);
        sse.wait_for(": connected\n\n");
        assert!(hub.is_attached(), "GET must attach the handler's EventHub");

        // Server-initiated notification → SSE `event: message` + JSON data.
        let note = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/vdmcp/task",
            "params": { "event": "started", "task_id": "task-1" },
        })
        .to_string();
        assert!(hub.send_notification("notifications/vdmcp/task", &serde_json::json!({ "event": "started", "task_id": "task-1" })));
        sse.wait_for(&format!("event: message\ndata: {note}\n\n"));

        // Server-initiated request (id + method + params) travels the same way.
        let req_json = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "sampling/createMessage",
            "params": { "n": 1 },
        })
        .to_string();
        assert!(hub.send_request(serde_json::json!(7), "sampling/createMessage", &serde_json::json!({ "n": 1 })));
        sse.wait_for(&format!("event: message\ndata: {req_json}\n\n"));

        // Multi-line payloads get one `data:` line each.
        assert!(hub.send("line-1\nline-2"));
        sse.wait_for("event: message\ndata: line-1\ndata: line-2\n\n");

        // Keep-alive comments are emitted on the configured heartbeat interval.
        sse.wait_for(": keep-alive\n\n");

        // A second GET is rejected with 409 and does not steal the stream.
        let second = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(second.status, 409);
        assert!(hub.is_attached());

        // Session deletion closes the stream and detaches the hub.
        let del = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(del.status, 204);
        let tail = sse.read_to_eof();
        assert!(tail.contains(": keep-alive"));
        assert!(!hub.is_attached(), "DELETE must detach the SSE sink");
        assert!(!hub.send("after-delete"), "pushes after DELETE are dropped");
    }

    #[test]
    fn rejects_bad_bodies_origins_paths_and_versions() {
        let addr = start(None);

        let init = post(addr, &[], INIT);
        let sid = init.headers.get("mcp-session-id").cloned().unwrap();

        // foreign Origin → 403 (even with a valid session)
        let evil = post(
            addr,
            &[("Origin", "https://evil.example"), ("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        );
        assert_eq!(evil.status, 403);

        // loopback Origin is allowed
        let local = post(
            addr,
            &[("Origin", "http://127.0.0.1:7331"), ("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        );
        assert_eq!(local.status, 200);

        // malformed JSON → 400 with -32700
        let bad = post(addr, &[("Mcp-Session-Id", sid.as_str())], "{not json");
        assert_eq!(bad.status, 400);
        assert_eq!(json_body(&bad)["error"]["code"], -32700);

        // empty body → 400 with -32700
        let empty = post(addr, &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(empty.status, 400);
        assert_eq!(json_body(&empty)["error"]["code"], -32700);

        // batch / non-object → 400 with -32600
        let batch = post(addr, &[("Mcp-Session-Id", sid.as_str())], "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]");
        assert_eq!(batch.status, 400);
        assert_eq!(json_body(&batch)["error"]["code"], -32600);

        // JSON without method (e.g. a stray response) → 400
        let stray = post(addr, &[("Mcp-Session-Id", sid.as_str())], r#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
        assert_eq!(stray.status, 400);

        // wrong path → 404
        let path = request(addr, "POST", "/other", &[], INIT);
        assert_eq!(path.status, 404);

        // unsupported MCP-Protocol-Version → 400
        let ver = post(
            addr,
            &[("Mcp-Session-Id", sid.as_str()), ("MCP-Protocol-Version", "1999-01-01")],
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        );
        assert_eq!(ver.status, 400);

        // older supported revisions pass
        let old = post(
            addr,
            &[("Mcp-Session-Id", sid.as_str()), ("MCP-Protocol-Version", "2025-03-26")],
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        );
        assert_eq!(old.status, 200);

        // query string is ignored for routing
        let with_query = request(addr, "POST", "/mcp?x=1", &[], INIT);
        assert_eq!(with_query.status, 200);
    }

    #[test]
    fn bearer_token_is_enforced_when_configured() {
        let addr = start(Some("s3cret"));

        // no Authorization → 401 + WWW-Authenticate (realm = the configured name)
        let none = post(addr, &[], INIT);
        assert_eq!(none.status, 401);
        assert_eq!(none.headers.get("www-authenticate").map(String::as_str), Some("Bearer realm=\"vdmcp-test\""));

        // wrong token → 401
        let wrong = post(addr, &[("Authorization", "Bearer nope")], INIT);
        assert_eq!(wrong.status, 401);

        // right token → 200 + session; later calls also need the token
        let ok = post(addr, &[("Authorization", "Bearer s3cret")], INIT);
        assert_eq!(ok.status, 200);
        let sid = ok.headers.get("mcp-session-id").cloned().unwrap();
        let no_auth = post(addr, &[("Mcp-Session-Id", sid.as_str())], r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert_eq!(no_auth.status, 401);
        let with_auth = post(
            addr,
            &[("Authorization", "Bearer s3cret"), ("Mcp-Session-Id", sid.as_str())],
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        );
        assert_eq!(with_auth.status, 200);

        // DELETE also requires the token
        let del_no_auth = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(del_no_auth.status, 401);
        let del = request(addr, "DELETE", "/mcp", &[("Authorization", "Bearer s3cret"), ("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(del.status, 204);
    }

    #[test]
    fn sessions_are_isolated_and_ids_unique() {
        let addr = start(None);
        let a = post(addr, &[], INIT);
        let b = post(addr, &[], INIT);
        let sid_a = a.headers.get("mcp-session-id").cloned().unwrap();
        let sid_b = b.headers.get("mcp-session-id").cloned().unwrap();
        assert_ne!(sid_a, sid_b);

        let call = |sid: &str, id: u32| {
            post(
                addr,
                &[("Mcp-Session-Id", sid)],
                &format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"echo","arguments":{{}}}}}}"#),
            )
        };
        // Each session got its own handler instance → independent counters.
        let first_a = call(&sid_a, 1);
        assert_eq!(json_body(&first_a)["result"]["content"][0]["text"], "1");
        let second_a = call(&sid_a, 2);
        assert_eq!(json_body(&second_a)["result"]["content"][0]["text"], "2");
        let first_b = call(&sid_b, 3);
        assert_eq!(json_body(&first_b)["result"]["content"][0]["text"], "1");

        // Deleting A leaves B usable.
        let del = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", sid_a.as_str())], "");
        assert_eq!(del.status, 204);
        let list_b = post(addr, &[("Mcp-Session-Id", sid_b.as_str())], r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#);
        assert_eq!(list_b.status, 200);
    }

    #[test]
    fn session_handler_is_dropped_on_delete() {
        use std::sync::atomic::AtomicUsize;
        static ALIVE: AtomicUsize = AtomicUsize::new(0);
        struct Tracked;
        impl LineHandler for Tracked {
            fn rpc_line(&mut self, line: &str) -> Option<String> {
                let v: Value = serde_json::from_str(line).ok()?;
                let id = v.get("id")?.clone();
                Some(serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": {} }).to_string())
            }
        }
        impl Drop for Tracked {
            fn drop(&mut self) {
                ALIVE.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let server = HttpServer::bind("127.0.0.1:0", None, "vdmcp-test", || {
            ALIVE.fetch_add(1, Ordering::SeqCst);
            Tracked
        })
        .expect("bind");
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());

        let init = post(addr, &[], INIT);
        let sid = init.headers.get("mcp-session-id").cloned().unwrap();
        assert_eq!(ALIVE.load(Ordering::SeqCst), 1);
        // An open SSE stream must not keep the handler alive: the stream holds
        // only the hub/flags, so DELETE drops the handler immediately.
        let mut sse = open_sse(addr, &[("Accept", "text/event-stream"), ("Mcp-Session-Id", sid.as_str())]);
        assert_eq!(sse.status, 200);
        sse.wait_for(": connected\n\n");
        assert_eq!(ALIVE.load(Ordering::SeqCst), 1);
        let del = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", sid.as_str())], "");
        assert_eq!(del.status, 204);
        assert_eq!(ALIVE.load(Ordering::SeqCst), 0, "session delete must drop the handler even with an open SSE stream");
        assert!(sse.read_to_eof().contains(": connected"));
    }

    #[test]
    fn local_origin_classification() {
        for ok in [
            "http://localhost",
            "http://localhost:5173",
            "http://127.0.0.1:7331",
            "https://127.0.0.1",
            "http://[::1]:8080",
            "https://localhost/",
        ] {
            assert!(is_local_origin(ok), "{ok} should be accepted");
        }
        for bad in [
            "http://evil.example",
            "null",
            "file://",
            "http://127.0.0.1.evil.example",
            "http://evil@127.0.0.1",
            "http://0.0.0.0:7331",
            "ws://localhost:7331",
        ] {
            assert!(!is_local_origin(bad), "{bad} should be rejected");
        }
    }

    #[test]
    fn sse_queue_is_bounded_and_detaches_only_on_disconnect() {
        let (tx, rx) = mpsc::sync_channel::<String>(1);
        let hub = EventHub::new();
        hub.attach(EventSink { tx });
        assert!(hub.send("first"));
        // Queue is full: the message is dropped, but the live stream stays attached.
        assert!(!hub.send("second"));
        assert!(hub.is_attached(), "a full queue must not detach the SSE stream");
        drop(rx);
        assert!(!hub.send("third"));
        assert!(!hub.is_attached(), "a closed receiver detaches the SSE stream");
    }

    #[test]
    fn session_limit_returns_429_and_delete_frees_a_slot() {
        let addr = start(None);
        let mut ids = Vec::new();
        for _ in 0..MAX_SESSIONS {
            let res = post(addr, &[], INIT);
            assert_eq!(res.status, 200);
            ids.push(res.headers.get("mcp-session-id").cloned().expect("Mcp-Session-Id"));
        }
        let over = post(addr, &[], INIT);
        assert_eq!(over.status, 429, "{}", over.body);
        assert!(over.body.contains("too many sessions"), "{}", over.body);
        assert!(over.headers.get("mcp-session-id").is_none());

        let del = request(addr, "DELETE", "/mcp", &[("Mcp-Session-Id", ids[0].as_str())], "");
        assert_eq!(del.status, 204);
        let after = post(addr, &[], INIT);
        assert_eq!(after.status, 200, "a freed slot is reusable");
    }

    #[test]
    fn loopback_addr_classification() {
        assert_eq!(is_loopback("127.0.0.1:7331"), Some(true));
        assert_eq!(is_loopback("localhost:7332"), Some(true));
        assert_eq!(is_loopback("[::1]:7331"), Some(true));
        assert_eq!(is_loopback("0.0.0.0:7331"), Some(false));
        assert_eq!(is_loopback("192.0.2.1:80"), Some(false));
        assert_eq!(is_loopback("not a socket address"), None);
    }
}