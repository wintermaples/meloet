//! `meloet-mcp` as an AI app starts it: on its own while meloet is away, then copying to a
//! meloet that comes later (here a pretend one of a few lines), and on its own again when
//! that one goes.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

const OFF: &str = "meloet で「音の設定 ▸ くわしい設定 ▸ AI とつなぐ」をオンにしてください。";

fn runtime(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("k10ai-mcp-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("meloet")).unwrap();
    dir
}

struct Bridge {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Value>,
    next: u64,
    new: bool,
}

impl Bridge {
    fn start(runtime: &Path, new: bool) -> Bridge {
        let mut child = Command::new(env!("CARGO_BIN_EXE_meloet-mcp"))
            .env("XDG_RUNTIME_DIR", runtime)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout: ChildStdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let line = line.unwrap();
                let value: Value = serde_json::from_str(&line)
                    .unwrap_or_else(|_| panic!("only MCP on stdout: {line}"));
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Bridge {
            child,
            stdin: Some(stdin),
            lines,
            next: 1,
            new,
        }
    }

    fn meta(&self) -> Value {
        json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
        })
    }

    fn send(&mut self, msg: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn line(&self) -> Value {
        self.lines
            .recv_timeout(Duration::from_secs(10))
            .expect("a line from the bridge")
    }

    /// The answer, and the notifications before it.
    fn request(&mut self, method: &str, mut params: Value) -> (Value, Vec<Value>) {
        if self.new {
            params["_meta"] = self.meta();
        }
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let mut before = Vec::new();
        loop {
            let line = self.line();
            if line["id"] == json!(id) {
                return (line, before);
            }
            before.push(line);
        }
    }

    fn handshake(&mut self) -> Value {
        if self.new {
            self.request("server/discover", json!({})).0
        } else {
            let (init, _) = self.request(
                "initialize",
                json!({"protocolVersion":"2025-11-25","capabilities":{},
                       "clientInfo":{"name":"k10ai","version":"0"}}),
            );
            self.send(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
            init
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A pretend meloet: answers each request with what it was, and writes down every line.
struct Fake {
    seen: mpsc::Receiver<Value>,
    thread: Option<JoinHandle<()>>,
    path: PathBuf,
}

impl Fake {
    /// `hang_up_on`: a tools/call of this name is not answered, and the connection ends.
    fn start(runtime: &Path, hang_up_on: &'static str) -> Fake {
        let path = runtime.join("meloet").join("ai.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let (tx, seen) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut out = stream.try_clone().unwrap();
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let msg: Value = serde_json::from_str(&line).unwrap();
                let _ = tx.send(msg.clone());
                let Some(id) = msg.get("id") else { continue };
                if msg["params"]["name"] == hang_up_on {
                    break;
                }
                let result = match msg["method"].as_str().unwrap() {
                    "initialize" => {
                        json!({"protocolVersion":"2025-11-25","capabilities":{"tools":{}},
                                           "serverInfo":{"name":"meloet","version":"fake"}})
                    }
                    "tools/list" => {
                        json!({"tools":[{"name":"song_overview","inputSchema":{"type":"object"}}]})
                    }
                    method => {
                        json!({"content":[{"type":"text","text":format!("fake {method}")}],"isError":false})
                    }
                };
                let answer = json!({"jsonrpc":"2.0","id":id,"result":result});
                writeln!(out, "{answer}").unwrap();
            }
        });
        Fake {
            seen,
            thread: Some(thread),
            path,
        }
    }

    fn seen(&self) -> Vec<Value> {
        self.seen.try_iter().collect()
    }

    fn end(mut self) {
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

fn call(b: &mut Bridge, name: &str) -> (Value, Vec<Value>) {
    b.request("tools/call", json!({"name": name, "arguments": {}}))
}

fn the_stub_then_meloet_then_the_stub(new: bool) {
    let runtime = runtime(if new { "new" } else { "old" });
    let mut b = Bridge::start(&runtime, new);

    let hello = b.handshake();
    assert_eq!(hello["result"]["instructions"], OFF, "{hello}");
    if new {
        assert_eq!(hello["result"]["resultType"], "complete");
    }
    let (list, _) = b.request("tools/list", json!({}));
    assert_eq!(list["result"]["tools"][0]["name"], "meloet_status");
    let (off, _) = call(&mut b, "song_overview");
    assert_eq!(off["result"]["isError"], true);
    let socket = runtime.join("meloet").join("ai.sock");
    let said = off["result"]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with(OFF), "{said}");
    assert!(said.contains("step: connecting"), "{said}");
    assert!(said.contains(socket.to_str().unwrap()), "{said}");
    assert!(said.contains("NotFound"), "{said}");

    // meloet comes: the next request finds it.
    let fake = Fake::start(&runtime, "hang_up");
    let (status, before) = call(&mut b, "meloet_status");
    assert_eq!(status["result"]["isError"], false, "{status}");
    assert!(
        before
            .iter()
            .any(|m| m["method"] == "notifications/tools/list_changed"),
        "{before:?}"
    );
    let (list, _) = b.request("tools/list", json!({}));
    assert_eq!(
        list["result"]["tools"][0]["name"], "song_overview",
        "{list}"
    );
    let (real, _) = call(&mut b, "song_overview");
    assert_eq!(real["result"]["content"][0]["text"], "fake tools/call");
    // The status tool is the bridge's own, also while meloet is there.
    let (status, _) = call(&mut b, "meloet_status");
    assert_eq!(status["result"]["isError"], false, "{status}");

    let seen = fake.seen();
    let methods: Vec<&str> = seen.iter().filter_map(|m| m["method"].as_str()).collect();
    if new {
        // Each request carries its own `_meta`: no greeting.
        assert_eq!(methods, ["tools/list", "tools/call"], "{seen:?}");
    } else {
        assert_eq!(
            methods,
            [
                "initialize",
                "notifications/initialized",
                "tools/list",
                "tools/call"
            ],
            "{seen:?}"
        );
        // The answer to that `initialize` was the bridge's, not the AI app's.
    }

    // meloet goes in the middle of a call: the call is answered all the same.
    let (cut, _) = call(&mut b, "hang_up");
    assert_eq!(cut["result"]["isError"], true, "{cut}");
    let said = cut["result"]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with(OFF), "{said}");
    assert!(said.contains("step: waiting for the answer"), "{said}");
    fake.end();
    let (off, _) = call(&mut b, "song_overview");
    let said = off["result"]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with(OFF), "{said}");
    assert!(said.contains("step: connecting"), "{said}");

    // Nothing but MCP came out, and stdin closing ends the bridge.
    drop(b.stdin.take());
    let status = b.child.wait().unwrap();
    assert!(status.success());
    assert!(b.lines.try_recv().is_err());
}

#[test]
fn the_old_handshake() {
    the_stub_then_meloet_then_the_stub(false);
}

#[test]
fn the_new_handshake() {
    the_stub_then_meloet_then_the_stub(true);
}

/// A line of `len` bytes or more: a call whose argument is `len` bytes of text, with the
/// id before or after it.
fn long_call(id: &Value, len: usize, id_last: bool) -> String {
    let big = "A".repeat(len);
    let params =
        format!(r#""params":{{"name":"set_plugin_state","arguments":{{"base64":"{big}"}}}}"#);
    match id_last {
        false => format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call",{params}}}"#),
        true => format!(r#"{{"jsonrpc":"2.0","method":"tools/call",{params},"id":{id}}}"#),
    }
}

#[test]
fn a_message_longer_than_a_line_takes_is_answered_with_an_error() {
    let runtime = runtime("long");
    let mut b = Bridge::start(&runtime, false);
    b.handshake();
    for (id, id_last, answered) in [
        (json!(7), false, json!(7)),
        (json!("long"), false, json!("long")),
        // The id is past the part kept of the line: JSON-RPC's null.
        (json!(8), true, Value::Null),
    ] {
        let line = long_call(&id, 17 << 20, id_last);
        let stdin = b.stdin.as_mut().unwrap();
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
        let answer = b.line();
        assert_eq!(answer["id"], answered, "{answer}");
        assert_eq!(answer["error"]["code"], -32600, "{answer}");
        let said = answer["error"]["message"].as_str().unwrap();
        assert!(said.contains("as a file"), "{said}");
    }
    // The next message is read as usual.
    let (list, _) = b.request("tools/list", json!({}));
    assert_eq!(list["result"]["tools"][0]["name"], "meloet_status");
}

/// An answer from meloet longer than a line takes cannot reach the AI app: its request is
/// answered with an error, once.
#[test]
fn an_answer_longer_than_a_line_takes_is_answered_with_an_error_once() {
    let runtime = runtime("long-answer");
    let path = runtime.join("meloet").join("ai.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let fake = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            let msg: Value = serde_json::from_str(&line).unwrap();
            let Some(id) = msg.get("id") else { continue };
            let answer = match msg["params"]["name"].as_str() {
                Some("hang_up") => break,
                Some("big") => {
                    let big = "A".repeat(17 << 20);
                    format!(
                        r#"{{"jsonrpc":"2.0","id":{id},"result":{{"content":[{{"type":"text","text":"{big}"}}]}}}}"#
                    )
                }
                _ => json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2025-11-25",
                           "capabilities":{"tools":{}},"serverInfo":{"name":"meloet","version":"fake"}}})
                .to_string(),
            };
            writeln!(out, "{answer}").unwrap();
        }
        std::fs::remove_file(&path).unwrap();
    });
    let mut b = Bridge::start(&runtime, false);
    b.handshake();
    let (big, _) = call(&mut b, "big");
    assert_eq!(big["error"]["code"], -32603, "{big}");
    let said = big["error"]["message"].as_str().unwrap();
    assert!(said.contains("16 MiB"), "{said}");
    // meloet goes: what it left unanswered is answered, but not that request again.
    let (cut, before) = call(&mut b, "hang_up");
    assert_eq!(cut["result"]["isError"], true, "{cut}");
    fake.join().unwrap();
    let again = |m: &Value| m["id"] == big["id"];
    assert!(!before.iter().any(again), "answered twice: {before:?}");
    let late = b.lines.recv_timeout(Duration::from_secs(2));
    assert!(late.is_err(), "answered twice: {late:?}");
}

/// meloet goes away while a long request is still being written to it: the request is
/// answered once, whether the bridge or the socket's reader sees it first.
#[test]
fn a_request_meloet_hangs_up_on_is_answered_once() {
    let runtime = runtime("cut");
    let path = runtime.join("meloet").join("ai.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let fake = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let msg: Value = serde_json::from_str(&line).unwrap();
            if msg["method"] == "notifications/initialized" {
                break;
            }
            let result = json!({"protocolVersion":"2025-11-25","capabilities":{"tools":{}},
                                "serverInfo":{"name":"meloet","version":"fake"}});
            let answer = json!({"jsonrpc":"2.0","id":msg["id"],"result":result});
            writeln!(out, "{answer}").unwrap();
        }
        // A part of the next request, then gone: no file to connect to again.
        let mut part = [0u8; 4096];
        std::io::Read::read_exact(&mut reader, &mut part).unwrap();
        std::fs::remove_file(&path).unwrap();
    });
    let mut b = Bridge::start(&runtime, false);
    b.handshake();
    let line = long_call(&json!(9), 4 << 20, false);
    let stdin = b.stdin.as_mut().unwrap();
    writeln!(stdin, "{line}").unwrap();
    stdin.flush().unwrap();
    let cut = b.line();
    assert_eq!(cut["id"], 9, "{cut}");
    assert_eq!(cut["result"]["isError"], true, "{cut}");
    fake.join().unwrap();
    let (off, before) = call(&mut b, "song_overview");
    assert_eq!(off["result"]["isError"], true, "{off}");
    let again = |m: &Value| m["id"] == json!(9);
    assert!(!before.iter().any(again), "answered twice: {before:?}");
    let late = b.lines.recv_timeout(Duration::from_secs(2));
    assert!(late.is_err(), "answered twice: {late:?}");
}

#[test]
fn meloet_there_from_the_start() {
    let runtime = runtime("there");
    let fake = Fake::start(&runtime, "hang_up");
    let mut b = Bridge::start(&runtime, false);
    let hello = b.handshake();
    assert_eq!(hello["result"]["serverInfo"]["version"], "fake", "{hello}");
    let (real, _) = call(&mut b, "song_overview");
    assert_eq!(real["result"]["isError"], false);
    let methods: Vec<String> = (fake.seen().iter())
        .filter_map(|m| m["method"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(
        methods,
        ["initialize", "notifications/initialized", "tools/call"]
    );
    drop(b);
    fake.end();
}
