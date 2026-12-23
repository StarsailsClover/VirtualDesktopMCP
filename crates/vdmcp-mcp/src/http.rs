// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! Streamable HTTP front-end for `vdmcp-mcp`.
//!
//! The transport itself lives in the shared `vdmcp-http` crate (the harness
//! binary speaks the same protocol on its own port); this module binds it to
//! this crate's [`crate::Server`] and keeps the historical
//! `vdmcp_mcp::http::*` paths available.

pub use vdmcp_http::{
    HttpServer, LineHandler, MCP_PATH, SUPPORTED_PROTOCOL_VERSIONS, is_local_origin, is_loopback,
};

/// Default Streamable HTTP listen address (`--http` with no address).
pub const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:7331";

impl LineHandler for crate::Server {
    fn rpc_line(&mut self, line: &str) -> Option<String> {
        self.handle_line(line)
    }
}

/// Bind and serve Streamable HTTP forever; prints one startup line to stderr.
pub fn serve(addr: &str, token: Option<String>) -> std::io::Result<()> {
    vdmcp_http::serve(crate::SERVER_NAME, crate::VERSION, addr, token, crate::Server::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    fn start() -> SocketAddr {
        let server = HttpServer::bind("127.0.0.1:0", None, crate::SERVER_NAME, crate::Server::new).expect("bind");
        let addr = server.local_addr();
        std::thread::spawn(move || server.run());
        addr
    }

    fn request(addr: SocketAddr, method: &str, headers: &[(&str, &str)], body: &str) -> (u16, HashMap<String, String>, Value) {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let mut raw = format!("{method} /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("\r\n");
        raw.push_str(body);
        stream.write_all(raw.as_bytes()).expect("write");
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).expect("read");
        let text = String::from_utf8_lossy(&buf).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").expect("separator");
        let mut lines = head.split("\r\n");
        let status: u16 = lines.next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        let mut parsed = HashMap::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                parsed.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        let json = if body.is_empty() { Value::Null } else { serde_json::from_str(body).expect("JSON body") };
        (status, parsed, json)
    }

    #[test]
    fn real_server_speaks_streamable_http_end_to_end() {
        let addr = start();

        // initialize → session id + our serverInfo
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"mcp-http-test","version":"1.0"}}}"#;
        let (status, headers, json) = request(addr, "POST", &[], init);
        assert_eq!(status, 200);
        assert_eq!(json["result"]["serverInfo"]["name"], crate::SERVER_NAME);
        assert_eq!(json["result"]["serverInfo"]["version"], crate::VERSION);
        let sid = headers.get("mcp-session-id").cloned().expect("Mcp-Session-Id");
        let auth = [("Mcp-Session-Id", sid.as_str())];

        // notifications/initialized → 202 empty
        let (status, _, json) = request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(status, 202);
        assert_eq!(json, Value::Null);

        // tools/list → all 13 real vd_* tools
        let (status, _, json) = request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
        assert_eq!(status, 200);
        let names: Vec<&str> = json["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names.len(), crate::TOOL_NAMES.len());
        for name in crate::TOOL_NAMES {
            assert!(names.contains(name), "missing tool {name}");
        }

        // tools/call vd_status works over HTTP (no desktop needed)
        let (status, _, json) = request(
            addr,
            "POST",
            &auth,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"vd_status","arguments":{}}}"#,
        );
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["id"], 3);
        assert_eq!(json["result"]["isError"], false, "{json}");

        // DELETE → 204; the session id is dead afterwards
        let (status, _, _) = request(addr, "DELETE", &auth, "");
        assert_eq!(status, 204);
        let (status, _, _) = request(addr, "POST", &auth, r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#);
        assert_eq!(status, 404);
    }
}