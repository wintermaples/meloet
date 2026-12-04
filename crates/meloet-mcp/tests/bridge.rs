//! `meloet-mcp` as an AI app starts it: on its own while meloet is away, then copying to a
//! meloet that comes later (here a pretend one of a few lines), and on its own again when
//! that one goes.

use std::io::{BufRead, BufReader, Write};
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

const OFF: &str = "meloet で「音の設定 ▸ くわしい設定 ▸ AI とつなぐ」をオンにしてください。";

/// Where a test's pretend meloet listens, and the variable that tells the bridge.
struct Spot {
    path: PathBuf,
    var: (&'static str, PathBuf),
}

#[cfg(target_os = "linux")]
fn spot(name: &str) -> Spot {
    let dir = std::env::temp_dir().join(format!("k10ai-mcp-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("meloet")).unwrap();
    Spot {
        path: dir.join("meloet").join("ai.sock"),
        var: ("XDG_RUNTIME_DIR", dir),
    }
}

#[cfg(windows)]
fn spot(name: &str) -> Spot {
    let path = PathBuf::from(format!(r"\\.\pipe\k10ai-mcp-{}-{name}", std::process::id()));
    Spot {
        var: ("MELOET_AI_PIPE", path.clone()),
        path,
    }
}

#[cfg(target_os = "linux")]
struct Listener(UnixListener);

#[cfg(target_os = "linux")]
impl Listener {
    fn bind(path: &Path) -> Listener {
        Listener(UnixListener::bind(path).unwrap())
    }

    fn accept(&self) -> std::os::unix::net::UnixStream {
        self.0.accept().unwrap().0
    }
}

/// The pipe's only instance, owned by this user and open to this user alone, as meloet makes
/// it. It goes with its last handle.
#[cfg(windows)]
struct Listener(std::fs::File);

#[cfg(windows)]
impl Listener {
    fn bind(path: &Path) -> Listener {
        let sid = my_sid();
        Listener::bind_as(path, &format!("O:{sid}D:P(A;;GA;;;{sid})"))
    }

    /// The pipe with the security of `sddl`.
    fn bind_as(path: &Path, sddl: &str) -> Listener {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, LocalFree};
        use windows_sys::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
        };
        use windows_sys::Win32::System::Pipes::{
            CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
            PIPE_WAIT,
        };

        let text = sddl;
        let sddl: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; the descriptor is freed below.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(made, 0, "{text}: {}", std::io::Error::last_os_error());
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `name` is NUL-terminated and `attributes` points at a live descriptor.
        let pipe = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                65536,
                65536,
                0,
                &attributes,
            )
        };
        let failed = std::io::Error::last_os_error();
        // SAFETY: made by ConvertStringSecurityDescriptorToSecurityDescriptorW, freed once.
        unsafe { LocalFree(descriptor) };
        assert_ne!(pipe, INVALID_HANDLE_VALUE, "{failed}");
        // SAFETY: a handle just made, owned by nothing else.
        Listener(unsafe { std::fs::File::from_raw_handle(pipe) })
    }

    /// Waits for the bridge. The connection reads and writes one at a time.
    fn accept(&self) -> std::fs::File {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::ERROR_PIPE_CONNECTED;
        use windows_sys::Win32::System::Pipes::ConnectNamedPipe;

        // SAFETY: a live pipe handle opened for plain I/O.
        let connected =
            unsafe { ConnectNamedPipe(self.0.as_raw_handle(), std::ptr::null_mut()) } != 0;
        let e = std::io::Error::last_os_error();
        assert!(
            connected || e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32),
            "{e}"
        );
        self.0.try_clone().unwrap()
    }
}

/// `S-1-5-21-…` of the user the tests run as.
#[cfg(windows)]
fn my_sid() -> String {
    let out = Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let sid = text.trim().rsplit(',').next().unwrap().trim_matches('"');
    assert!(sid.starts_with("S-1-"), "{text}");
    sid.to_owned()
}

struct Bridge {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Value>,
    next: u64,
    new: bool,
}

impl Bridge {
    fn start(spot: &Spot, new: bool) -> Bridge {
        let mut child = Command::new(env!("CARGO_BIN_EXE_meloet-mcp"))
            .env(spot.var.0, &spot.var.1)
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
    /// The socket's file, taken away at the end (a pipe goes with its last handle).
    #[cfg(target_os = "linux")]
    path: PathBuf,
}

impl Fake {
    /// `hang_up_on`: a tools/call of this name is not answered, and the connection ends.
    fn start(spot: &Spot, hang_up_on: &'static str) -> Fake {
        let path = spot.path.clone();
        let listener = Listener::bind(&path);
        let (tx, seen) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let stream = listener.accept();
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
            #[cfg(target_os = "linux")]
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
        #[cfg(target_os = "linux")]
        let _ = std::fs::remove_file(&self.path);
    }
}

fn call(b: &mut Bridge, name: &str) -> (Value, Vec<Value>) {
    b.request("tools/call", json!({"name": name, "arguments": {}}))
}

fn the_stub_then_meloet_then_the_stub(new: bool) {
    let spot = spot(if new { "new" } else { "old" });
    let mut b = Bridge::start(&spot, new);

    let hello = b.handshake();
    assert_eq!(hello["result"]["instructions"], OFF, "{hello}");
    if new {
        assert_eq!(hello["result"]["resultType"], "complete");
    }
    let (list, _) = b.request("tools/list", json!({}));
    assert_eq!(list["result"]["tools"][0]["name"], "meloet_status");
    let (off, _) = call(&mut b, "song_overview");
    assert_eq!(off["result"]["isError"], true);
    let said = off["result"]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with(OFF), "{said}");
    assert!(said.contains("step: connecting"), "{said}");
    assert!(said.contains(spot.path.to_str().unwrap()), "{said}");
    assert!(said.contains("NotFound"), "{said}");

    // meloet comes: the next request finds it.
    let fake = Fake::start(&spot, "hang_up");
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
    let spot = spot("long");
    let mut b = Bridge::start(&spot, false);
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
    let spot = spot("long-answer");
    let path = spot.path.clone();
    let listener = Listener::bind(&path);
    let fake = std::thread::spawn(move || {
        let stream = listener.accept();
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
        #[cfg(target_os = "linux")]
        std::fs::remove_file(&path).unwrap();
    });
    let mut b = Bridge::start(&spot, false);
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
    let spot = spot("cut");
    let path = spot.path.clone();
    let listener = Listener::bind(&path);
    let fake = std::thread::spawn(move || {
        let stream = listener.accept();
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
        #[cfg(target_os = "linux")]
        std::fs::remove_file(&path).unwrap();
    });
    let mut b = Bridge::start(&spot, false);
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
    let spot = spot("there");
    let fake = Fake::start(&spot, "hang_up");
    let mut b = Bridge::start(&spot, false);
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

/// A pipe that does not let this user in (as meloet's own does not let another user in): the
/// bridge answers on its own and says why.
#[cfg(windows)]
#[test]
fn a_pipe_that_refuses_this_user_is_told() {
    let spot = spot("refuses");
    let _closed = Listener::bind_as(&spot.path, &format!("O:{}D:P", my_sid()));
    let mut b = Bridge::start(&spot, false);
    b.handshake();
    let (off, _) = call(&mut b, "song_overview");
    assert_eq!(off["result"]["isError"], true, "{off}");
    let said = off["result"]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with(OFF), "{said}");
    assert!(said.contains("PermissionDenied"), "{said}");
    assert!(said.contains("meloet runs as another user"), "{said}");
    assert!(said.contains("a pipe of that name is there"), "{said}");
}
