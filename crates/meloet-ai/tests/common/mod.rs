//! What the tests of the AI link share: a core with no devices, the link's thread, and a
//! small MCP client of lines.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use meloet_ai::{AiLink, CoreLink, Options};
use meloet_core::ai::AiSong;
use meloet_core::{Core, CoreOptions};
use meloet_protocol::AiPort;
use serde_json::{Value, json};

pub use meloet_testkit::temp_dir as scratch;

pub fn my_uid() -> u32 {
    meloet_os::user::id()
}

pub fn options(runtime: &Path) -> Options {
    let temp = runtime.join("tmp");
    std::fs::create_dir_all(&temp).unwrap();
    Options {
        runtime_dir: Some(runtime.to_path_buf()),
        #[cfg(windows)]
        pipe: Some(PathBuf::from(format!(
            r"\\.\pipe\{PIPE}{}",
            runtime.file_name().unwrap().to_str().unwrap()
        ))),
        expect_uid: my_uid(),
        temp_dir: temp,
        presets: meloet_ai::PresetDirs::home(&runtime.join("home")),
    }
}

/// A core with no devices, whose export works in a folder of its own: tests run at once in
/// one process, and the AI link's jobs of each core count from the same number.
pub fn offline(runtime: &Path) -> CoreOptions {
    CoreOptions {
        state_dir: Some(runtime.join("state")),
        ..CoreOptions::offline()
    }
}

/// [`meloet_testkit::wait_until`] for 10 s.
pub fn wait_for(what: &str, ok: impl FnMut() -> bool) {
    meloet_testkit::wait_until(what, Duration::from_secs(10), ok);
}

/// The start of the name of a test's pipe on Windows; its runtime folder's name follows.
#[cfg(windows)]
const PIPE: &str = "meloet-ai-test-";

/// A connection to the link.
#[cfg(target_os = "linux")]
pub type Connection = UnixStream;
#[cfg(windows)]
pub type Connection = std::fs::File;

/// Connects as `meloet-mcp` does; a read waits 60 s at most.
#[cfg(target_os = "linux")]
pub fn connect(path: &Path) -> std::io::Result<Connection> {
    let stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    Ok(stream)
}

/// Opens the pipe as `meloet-mcp` does: meloet may tell who this is but not act as it. While
/// every instance is taken (between one connection and the next instance), it tries again. A
/// read waits for as long as it takes.
#[cfg(windows)]
pub fn connect(path: &Path) -> std::io::Result<Connection> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;
    use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let opened = (std::fs::OpenOptions::new().read(true).write(true))
            .security_qos_flags(SECURITY_IDENTIFICATION)
            .open(path);
        match opened {
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                    && std::time::Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            opened => return opened,
        }
    }
}

/// Whether the link's socket is there, without connecting to it (looking at a pipe's path on
/// Windows opens the pipe).
pub fn port_is_there(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    let there = path.exists();
    #[cfg(windows)]
    let there = std::fs::read_dir(r"\\.\pipe\").is_ok_and(|mut pipes| {
        let name = path.file_name().unwrap();
        pipes.any(|p| p.is_ok_and(|p| p.file_name().eq_ignore_ascii_case(name)))
    });
    there
}

pub struct Client {
    pub writer: Connection,
    pub reader: BufReader<Connection>,
    pub next: u64,
}

impl Client {
    pub fn connect(path: &Path) -> Client {
        let writer = connect(path).expect("the socket answers");
        let reader = BufReader::new(writer.try_clone().unwrap());
        Client {
            writer,
            reader,
            next: 1,
        }
    }

    pub fn line(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(serde_json::from_str(&line).expect("one JSON message a line")),
        }
    }

    pub fn notify(&mut self, method: &str) {
        let msg = json!({ "jsonrpc": "2.0", "method": method });
        writeln!(self.writer, "{msg}").unwrap();
    }

    /// The answer to the request; notifications that come before it are kept in `seen`.
    pub fn request(&mut self, method: &str, params: Value, seen: &mut Vec<Value>) -> Value {
        let id = self.next;
        self.next += 1;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.writer, "{msg}").unwrap();
        loop {
            let line = self.line().expect("an answer");
            if line["id"] == json!(id) {
                return line;
            }
            seen.push(line);
        }
    }

    pub fn start(path: &Path) -> Client {
        let mut c = Client::connect(path);
        let init = c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "k10ai-test", "version": "0" },
            }),
            &mut Vec::new(),
        );
        assert_eq!(init["result"]["serverInfo"]["name"], "meloet", "{init}");
        c.notify("notifications/initialized");
        c
    }

    pub fn call(&mut self, tool: &str, args: Value) -> Value {
        self.call_seeing(tool, args, &mut Vec::new())
    }

    pub fn call_once(&mut self, tool: &str) -> Value {
        let params = json!({ "name": tool, "arguments": {} });
        self.request("tools/call", params, &mut Vec::new())["result"].clone()
    }

    /// Waits and calls again when the calls came too fast.
    pub fn call_seeing(&mut self, tool: &str, args: Value, seen: &mut Vec<Value>) -> Value {
        loop {
            let answer = self.request(
                "tools/call",
                json!({ "name": tool, "arguments": args }),
                seen,
            );
            let result = answer["result"].clone();
            let text = result["content"][0]["text"].as_str().unwrap_or("");
            if result["isError"] == true && text.starts_with("too many calls") {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            return result;
        }
    }
}

pub fn port_of(core: &Core) -> AiPort {
    core.snapshot().state.ai_link.port
}

/// The core holds the link, as in meloet: the switch reaches the socket through the core.
pub struct Running {
    pub core: Arc<Core>,
    pub socket: PathBuf,
}

impl Running {
    /// The test's own runtime folder.
    pub fn runtime(&self) -> PathBuf {
        #[cfg(target_os = "linux")]
        let runtime = self
            .socket
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        #[cfg(windows)]
        let runtime = std::env::temp_dir().join(
            (self.socket.file_name().unwrap().to_str().unwrap())
                .strip_prefix(PIPE)
                .unwrap(),
        );
        runtime
    }
}

pub fn running(name: &str) -> Running {
    let runtime = scratch(name);
    let options = options(&runtime);
    let socket = options.socket_path().unwrap();
    let core = Arc::new(Core::start(offline(&runtime)));
    let link = AiLink::start(Arc::new(CoreLink(Arc::downgrade(&core))), options).unwrap();
    core.set_ai_switch(Box::new(move |on| link.switch(on)));
    core.send(meloet_protocol::Command::Ai(
        meloet_protocol::AiCommand::SetAiLink { on: true },
    ));
    wait_for("the socket", || port_is_there(&socket));
    wait_for("Waiting", || port_of(&core) == AiPort::Waiting);
    Running { core, socket }
}

/// The structured answer of a call that must work.
pub fn ok(c: &mut Client, tool: &str, args: Value) -> Value {
    let answer = c.call(tool, args);
    assert_eq!(answer["isError"], false, "{tool}: {answer}");
    answer["structuredContent"].clone()
}

/// The text of a call that must fail.
pub fn refused(c: &mut Client, tool: &str, args: Value) -> String {
    let answer = c.call(tool, args);
    assert_eq!(answer["isError"], true, "{tool} must fail: {answer}");
    answer["content"][0]["text"].as_str().unwrap().to_owned()
}

pub fn steps(r: &Running) -> u32 {
    r.core.ai_song().unwrap().undo_count
}

/// Undoing every step since `before` brings the song back.
pub fn undo_all(c: &mut Client, r: &Running, before: &AiSong) {
    let now = steps(r);
    for _ in before.undo_count..now {
        ok(c, "undo", json!({}));
    }
    let back = r.core.ai_song().unwrap();
    assert_eq!(back.undo_count, before.undo_count);
    assert_eq!(back.song.doc.tracks, before.song.doc.tracks);
    assert_eq!(back.song.doc.returns, before.song.doc.returns);
    assert_eq!(back.song.doc.master, before.song.doc.master);
    assert_eq!(back.song.doc.timeline, before.song.doc.timeline);
    assert_eq!(back.song.doc.markers, before.song.doc.markers);
    assert_eq!(back.song.doc.loop_range, before.song.doc.loop_range);
}

/// Calls that each must be exactly one step.
pub fn one_step_each(c: &mut Client, r: &Running, calls: &[(&str, Value)]) {
    for (tool, args) in calls {
        let before = steps(r);
        ok(c, tool, args.clone());
        assert_eq!(steps(r), before + 1, "{tool} {args} is one step");
    }
}

/// 「フリーズ」 of the track of this number (from 1), as the person asks for it; waits until
/// the song has it frozen and its baked sound is made or given up. Returns how the link
/// names the track in a refusal.
pub fn freeze(r: &Running, number: usize) -> String {
    let track = r.core.ai_song().unwrap().song.doc.tracks[number - 1].clone();
    r.core.send(meloet_protocol::Command::Tracks(
        meloet_protocol::TracksCommand::SetFrozen {
            track: track.id.0,
            on: true,
        },
    ));
    wait_for("the track to be frozen", || {
        let frozen = r.core.ai_song().unwrap().song.doc.is_frozen(track.id);
        let state = r.core.snapshot().state.song.tracks[number - 1].freeze;
        frozen && state.is_some_and(|f| f.state != meloet_protocol::FreezeState::Off)
    });
    format!("track {number} (\"{}\") is frozen", track.name)
}

/// The song as its file would hold it, and how long the undo history is.
pub fn kept(r: &Running) -> (Vec<u8>, u32) {
    let read = r.core.ai_song().unwrap();
    (meloet_songfile::encode(&read.song), read.undo_count)
}

/// A call that a frozen track must refuse: the answer is an error that names the track
/// (`frozen`, of [`freeze`]) and says no step was made, the song is byte for byte as it
/// was, and the undo history has no new step.
pub fn frozen_refuses(c: &mut Client, r: &Running, frozen: &str, tool: &str, args: Value) {
    let before = kept(r);
    frozen_says_so(c, frozen, tool, args.clone());
    let after = kept(r);
    assert_eq!(after.1, before.1, "{tool} {args} made a step");
    assert_eq!(
        String::from_utf8_lossy(&after.0),
        String::from_utf8_lossy(&before.0),
        "{tool} {args} changed the song"
    );
}

/// [`frozen_refuses`] for a call whose other parts were made and are taken back: the song
/// is as it was but for the next id it gives out (an id is never given twice).
pub fn frozen_takes_back(c: &mut Client, r: &Running, frozen: &str, tool: &str, args: Value) {
    let song = |r: &Running| {
        let (bytes, steps) = kept(r);
        let mut song: Value = serde_json::from_slice(&bytes).expect("the song is JSON");
        let next = song["song"]
            .as_object_mut()
            .and_then(|s| s.remove("nextId"))
            .or_else(|| song.as_object_mut().and_then(|s| s.remove("nextId")));
        assert!(next.is_some(), "the song has a next id");
        (song, steps)
    };
    let before = song(r);
    frozen_says_so(c, frozen, tool, args.clone());
    assert_eq!(song(r), before, "{tool} {args}");
}

fn frozen_says_so(c: &mut Client, frozen: &str, tool: &str, args: Value) {
    let text = refused(c, tool, args.clone());
    assert!(text.contains(frozen), "{tool} {args}: {text}");
    assert!(text.contains("no step was made"), "{tool} {args}: {text}");
    assert!(!text.contains("No change"), "{tool} {args}: {text}");
}
