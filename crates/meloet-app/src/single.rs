//! One meloet per user. The first one holds a lock in `$XDG_RUNTIME_DIR/meloet/` (on Windows
//! `<local app data>\meloet\`) for as long as it runs, and listens on a socket beside it (on
//! Windows a named pipe, which the file in the socket's place stands for: `windows/single.rs`).
//! One started later hands it the song file it was given (and the desktop's activation token,
//! so that the window may come to the front) and ends before it starts anything two would fight
//! over: the sound output, the keyboards, the AI socket, the recovery file.
//!
//! The lock decides who is first, so a socket left by a meloet that was killed is no
//! question: the lock goes with the process. A later meloet tries the lock and the socket in
//! turn for a while, so it becomes the first when the first one ends meanwhile. The first one
//! stops answering once it has decided to end. The folder is 0700 and the socket 0600, as for
//! the AI socket (on Windows the folder and the pipe are this user's alone); who connects is
//! checked again by uid.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use meloet_os::socket::SocketFile;

use crate::os::single::{Listener, Stream};

pub const LOCK: &str = "app.lock";
pub const SOCKET: &str = "app.sock";

const HEAD: &[u8] = b"meloet-open 1\0";
const ANSWER: &[u8] = b"ok";
/// Longer than any path and token.
const LONGEST: u64 = 64 * 1024;
/// How long a later meloet tries to reach the first one or to take its place: the first may
/// be between taking the lock and binding the socket, or ending (with plugins to close).
const REACH: Duration = Duration::from_secs(10);
/// The pause between two tries.
const AGAIN: Duration = Duration::from_millis(50);
/// How long either side waits for the other once connected.
const TALK: Duration = Duration::from_secs(2);
/// How long a later meloet waits for the answer: the first one starts listening only after
/// its own start (`Core::start`), which may take longer than `TALK`.
const ANSWER_WAIT: Duration = Duration::from_secs(30);

/// What a later meloet hands over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handed {
    /// The song file it was started with, as a full path.
    pub song: Option<PathBuf>,
    /// The token the desktop gave for bringing a window to the front (`XDG_ACTIVATION_TOKEN`
    /// on Wayland, `DESKTOP_STARTUP_ID` on X11).
    pub token: Option<String>,
}

impl Handed {
    /// From the command line (`meloet /path/song.meloet`, the `%f` of the .desktop file) and
    /// the environment.
    pub fn from_start() -> Handed {
        Handed {
            song: song_arg(std::env::args_os()).map(|p| crate::os::single::full_path(&p)),
            token: crate::os::single::activation_token(),
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = HEAD.to_vec();
        bytes.extend_from_slice(self.token.as_deref().unwrap_or("").as_bytes());
        bytes.push(0);
        if let Some(song) = &self.song {
            bytes.extend_from_slice(song.as_os_str().as_encoded_bytes());
        }
        bytes
    }

    fn decode(bytes: &[u8]) -> Option<Handed> {
        let rest = bytes.strip_prefix(HEAD)?;
        let end = rest.iter().position(|&b| b == 0)?;
        let (token, song) = (&rest[..end], &rest[end + 1..]);
        if song.contains(&0) {
            return None;
        }
        let token = std::str::from_utf8(token).ok()?;
        let song = match song.is_empty() {
            true => None,
            false => Some(crate::os::single::path_of(song.to_vec())?),
        };
        Some(Handed {
            song,
            token: (!token.is_empty()).then(|| token.to_owned()),
        })
    }
}

/// The first argument that is not an option.
fn song_arg(args: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    args.skip(1)
        .find(|a| !a.is_empty() && !a.as_encoded_bytes().starts_with(b"-"))
        .map(PathBuf::from)
}

pub enum Start {
    /// This is the only meloet.
    First(First),
    /// Another meloet took what was handed over: this one ends.
    Handed,
    /// Another meloet holds the lock and did not answer.
    NoAnswer(io::Error),
    /// This one runs without the check: there is no place for the lock, or the socket could
    /// not be made. A lock taken is in `lock`; keep it for as long as the process runs, so
    /// that a later meloet does not start beside this one.
    Alone { why: String, lock: Option<File> },
}

/// The lock, held until the process ends, and the socket.
pub struct First {
    _lock: File,
    listener: Listener,
    socket: SocketFile,
    ending: Arc<AtomicBool>,
}

impl First {
    /// This meloet has decided to end: a later one gets no answer from now on and finds no
    /// socket, so it waits until the lock goes with this process and becomes the first. Safe
    /// to call more than once.
    pub fn end(&self) {
        self.ending.store(true, Ordering::SeqCst);
        self.socket.remove();
    }

    /// Listens on a thread of its own for as long as the process runs. A connection from
    /// another uid, one that does not say what it should in time, and any once this meloet
    /// is ending are dropped without a word.
    pub fn listen(
        &self,
        expect_uid: u32,
        on_handed: impl Fn(Handed) + Send + 'static,
    ) -> io::Result<()> {
        let (listener, ending) = (self.listener.try_clone()?, self.ending.clone());
        std::thread::Builder::new()
            .name("meloet-single".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    match stream {
                        Ok(stream) => {
                            if let Some(handed) = take(stream, expect_uid, &ending) {
                                on_handed(handed);
                            }
                        }
                        Err(e) => {
                            eprintln!("meloet: the socket for a second meloet: {e}");
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map(|_| ())
    }
}

/// Becomes the first meloet, or hands `handed` to the one there is.
pub fn start(runtime: Option<&Path>, uid: u32, handed: &Handed) -> Start {
    start_within(runtime, uid, handed, REACH)
}

/// [`start`], trying the lock and the socket in turn until `reach` has passed.
fn start_within(runtime: Option<&Path>, uid: u32, handed: &Handed, reach: Duration) -> Start {
    let alone = |why: String| Start::Alone { why, lock: None };
    let Some(runtime) = runtime else {
        return alone("XDG_RUNTIME_DIR is not set".into());
    };
    let dir = runtime.join(meloet_ai::DIR);
    if let Err(e) = prepare_dir(&dir, uid) {
        return alone(format!("{}: {e}", dir.display()));
    }
    let (lock_path, socket_path) = (dir.join(LOCK), dir.join(SOCKET));
    let began = Instant::now();
    loop {
        match crate::os::single::take_lock(&lock_path) {
            Ok(Some(lock)) => {
                return match bind(&socket_path) {
                    Ok((listener, socket)) => Start::First(First {
                        _lock: lock,
                        listener,
                        socket,
                        ending: Arc::default(),
                    }),
                    Err(e) => Start::Alone {
                        why: format!("{}: {e}", socket_path.display()),
                        lock: Some(lock),
                    },
                };
            }
            Ok(None) => match hand_over(&socket_path, handed) {
                Ok(()) => return Start::Handed,
                Err(e) if began.elapsed() >= reach => return Start::NoAnswer(e),
                Err(_) => std::thread::sleep(AGAIN),
            },
            Err(e) => return alone(format!("{}: {e}", lock_path.display())),
        }
    }
}

/// The folder, made 0700 when it is not there, and narrowed to 0700 when it is ours.
fn prepare_dir(dir: &Path, uid: u32) -> io::Result<()> {
    match meloet_os::fs::private_dir(dir, uid)? {
        true => Ok(()),
        false => Err(io::Error::other("not a folder of this user")),
    }
}

/// With the lock held, a file in the socket's place is left over from a meloet that ended.
fn bind(path: &Path) -> io::Result<(Listener, SocketFile)> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = crate::os::single::bind(path)?;
    Ok((listener, SocketFile::of(path)?))
}

/// One try: connects, hands over, and waits for the answer.
fn hand_over(path: &Path, handed: &Handed) -> io::Result<()> {
    let mut stream = crate::os::single::connect(path)?;
    stream.set_write_timeout(Some(TALK))?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    stream.write_all(&handed.encode())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut answer = Vec::new();
    stream.take(ANSWER.len() as u64).read_to_end(&mut answer)?;
    if answer == ANSWER {
        Ok(())
    } else {
        Err(io::Error::new(ErrorKind::InvalidData, "no answer"))
    }
}

fn take(mut stream: Stream, expect_uid: u32, ending: &AtomicBool) -> Option<Handed> {
    if crate::os::single::peer_uid(&stream).ok()? != expect_uid {
        return None;
    }
    stream.set_read_timeout(Some(TALK)).ok()?;
    stream.set_write_timeout(Some(TALK)).ok()?;
    let mut bytes = Vec::new();
    (&mut stream)
        .take(LONGEST + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LONGEST {
        return None;
    }
    let handed = Handed::decode(&bytes)?;
    // What is handed to a meloet that is ending would be dropped.
    if ending.load(Ordering::SeqCst) {
        return None;
    }
    stream.write_all(ANSWER).ok()?;
    Some(handed)
}

pub fn my_uid() -> u32 {
    meloet_os::user::id()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn song(path: &str) -> Handed {
        Handed {
            song: Some(PathBuf::from(path)),
            token: Some("gnome-shell/meloet/123_TIME456".into()),
        }
    }

    #[test]
    fn what_is_handed_reads_back_and_nothing_else_does() {
        for handed in [
            Handed::default(),
            song("/曲 1/曲.meloet"),
            Handed {
                song: Some(PathBuf::from("/x.meloet")),
                token: None,
            },
        ] {
            assert_eq!(Handed::decode(&handed.encode()), Some(handed));
        }
        assert_eq!(Handed::decode(b"hello"), None);
        assert_eq!(Handed::decode(b"meloet-open 1\0no end"), None);
        assert_eq!(Handed::decode(b"meloet-open 1\0\0/a\0b"), None);
    }

    #[test]
    fn the_song_is_the_first_argument_that_is_not_an_option() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(song_arg(args(&["meloet"]).into_iter()), None);
        assert_eq!(
            song_arg(args(&["meloet", "--x", "a.meloet"]).into_iter()),
            Some(PathBuf::from("a.meloet"))
        );
        assert!(crate::os::single::full_path(Path::new("a.meloet")).is_absolute());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixListener;
    use std::sync::{Barrier, mpsc};

    use super::tests::song;
    use super::*;

    use meloet_testkit::temp_dir as scratch;

    /// Long enough for a few tries, short enough for a test that expects no answer.
    const SHORT: Duration = Duration::from_secs(1);

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().mode() & 0o777
    }

    fn first_in(runtime: &Path) -> First {
        match start(Some(runtime), my_uid(), &Handed::default()) {
            Start::First(first) => first,
            _ => panic!("the first"),
        }
    }

    fn listening(first: &First) -> mpsc::Receiver<Handed> {
        let (tx, rx) = mpsc::channel();
        first
            .listen(my_uid(), move |h| {
                let _ = tx.send(h);
            })
            .unwrap();
        rx
    }

    #[test]
    fn a_second_meloet_hands_its_song_to_the_first_and_ends() {
        let runtime = scratch("hand");
        let first = first_in(&runtime);
        assert_eq!(mode(&runtime.join("meloet")), 0o700);
        assert_eq!(mode(&runtime.join("meloet").join(SOCKET)), 0o600);
        assert_eq!(mode(&runtime.join("meloet").join(LOCK)), 0o600);
        let rx = listening(&first);

        let handed = song("/home/someone/ミュージック/曲/曲.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        // Started from the list of apps: only the window comes to the front.
        assert!(matches!(
            start(Some(&runtime), my_uid(), &Handed::default()),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), Handed::default());

        first.end();
        assert!(!runtime.join("meloet").join(SOCKET).exists());
        drop(first);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_second_meloet_waits_for_a_first_that_is_still_starting() {
        let runtime = scratch("slow");
        let first = first_in(&runtime);
        let (tx, rx) = mpsc::channel();
        let starting = std::thread::spawn(move || {
            std::thread::sleep(TALK + Duration::from_secs(1));
            first
                .listen(my_uid(), move |h| {
                    let _ = tx.send(h);
                })
                .unwrap();
            first
        });
        let handed = song("/a.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        drop(starting.join().unwrap());
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn once_the_first_is_gone_the_next_one_is_first() {
        let runtime = scratch("gone");
        let first = first_in(&runtime);
        // Killed: the socket's file stays, the lock goes with the process.
        drop(first);
        assert!(runtime.join("meloet").join(SOCKET).exists());
        let Start::First(again) = start(Some(&runtime), my_uid(), &song("/a.meloet")) else {
            panic!("first again");
        };
        assert_eq!(mode(&runtime.join("meloet").join(SOCKET)), 0o600);
        drop(again);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_lock_file_and_a_socket_nobody_listens_on_are_taken_over() {
        let runtime = scratch("stale");
        let dir = runtime.join("meloet");
        assert!(meloet_os::fs::private_dir(&dir, my_uid()).unwrap());
        fs::write(dir.join(LOCK), b"").unwrap();
        drop(UnixListener::bind(dir.join(SOCKET)).unwrap());
        assert!(crate::os::single::connect(&dir.join(SOCKET)).is_err());

        let first = first_in(&runtime);
        let rx = listening(&first);
        let handed = song("/a.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        drop(first);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn two_meloets_started_at_once_make_one_first() {
        for round in 0..10 {
            let runtime = scratch(&format!("race{round}"));
            let both = Arc::new(Barrier::new(2));
            let (tx, started) = mpsc::channel();
            let racers: Vec<_> = ["/a.meloet", "/b.meloet"]
                .into_iter()
                .map(|path| {
                    let (runtime, both, tx) = (runtime.clone(), both.clone(), tx.clone());
                    std::thread::spawn(move || {
                        let handed = song(path);
                        both.wait();
                        let _ = tx.send((handed.clone(), start(Some(&runtime), my_uid(), &handed)));
                    })
                })
                .collect();
            // The one that did not get the lock waits for an answer, so the first comes first.
            let (_, Start::First(first)) = started.recv_timeout(REACH).unwrap() else {
                panic!("round {round}: the first to come back is not the first");
            };
            let rx = listening(&first);
            let (later, Start::Handed) = started.recv_timeout(REACH + ANSWER_WAIT).unwrap() else {
                panic!("round {round}: the other one did not hand over");
            };
            assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), later);
            for racer in racers {
                racer.join().unwrap();
            }
            drop(first);
            let _ = fs::remove_dir_all(runtime);
        }
    }

    #[test]
    fn someone_else_is_dropped_without_a_word() {
        let runtime = scratch("uid");
        let first = first_in(&runtime);
        let (tx, rx) = mpsc::channel();
        first
            .listen(my_uid() + 1, move |h| {
                let _ = tx.send(h);
            })
            .unwrap();
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song("/a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        assert!(rx.try_recv().is_err());
        drop(first);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_first_that_is_ending_answers_nobody() {
        let runtime = scratch("ended");
        let first = first_in(&runtime);
        let rx = listening(&first);
        let socket = runtime.join("meloet").join(SOCKET);
        let kept = runtime.join("kept");
        fs::hard_link(&socket, &kept).unwrap();
        first.end();
        assert!(!socket.exists());
        // One that connected before the socket's file went is not answered either.
        fs::hard_link(&kept, &socket).unwrap();
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song("/a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        assert!(
            rx.try_recv().is_err(),
            "nothing is handed to an ending meloet"
        );
        drop(first);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_later_meloet_becomes_the_first_once_the_first_has_ended() {
        let runtime = scratch("ending");
        let first = first_in(&runtime);
        let _rx = listening(&first);
        first.end();
        let later = {
            let runtime = runtime.clone();
            std::thread::spawn(move || start(Some(&runtime), my_uid(), &song("/a.meloet")))
        };
        std::thread::sleep(Duration::from_millis(300));
        // The process ends: its lock goes.
        drop(first);
        assert!(matches!(later.join().unwrap(), Start::First(_)));
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_first_that_cannot_make_its_socket_still_holds_the_lock() {
        let runtime = scratch("nosocket");
        fs::create_dir_all(runtime.join("meloet").join(SOCKET)).unwrap();
        let alone = start(Some(&runtime), my_uid(), &Handed::default());
        assert!(matches!(alone, Start::Alone { lock: Some(_), .. }));
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song("/a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        drop(alone);
        let _ = fs::remove_dir_all(runtime);
    }

    #[test]
    fn a_folder_that_is_not_ours_or_no_place_runs_alone() {
        assert!(matches!(
            start(None, my_uid(), &Handed::default()),
            Start::Alone { lock: None, .. }
        ));
        let runtime = scratch("link");
        let elsewhere = scratch("link-elsewhere");
        std::os::unix::fs::symlink(&elsewhere, runtime.join("meloet")).unwrap();
        assert!(matches!(
            start(Some(&runtime), my_uid(), &Handed::default()),
            Start::Alone { lock: None, .. }
        ));
        assert!(!elsewhere.join(LOCK).exists());
        let _ = (fs::remove_dir_all(runtime), fs::remove_dir_all(elsewhere));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use std::sync::{Barrier, mpsc};

    use super::tests::song;
    use super::*;

    use meloet_testkit::temp_dir as scratch;

    /// Long enough for a few tries, short enough for a test that expects no answer.
    const SHORT: Duration = Duration::from_secs(1);

    fn first_in(runtime: &Path) -> First {
        match start(Some(runtime), my_uid(), &Handed::default()) {
            Start::First(first) => first,
            _ => panic!("the first"),
        }
    }

    fn listening(first: &First) -> mpsc::Receiver<Handed> {
        let (tx, rx) = mpsc::channel();
        first
            .listen(my_uid(), move |h| {
                let _ = tx.send(h);
            })
            .unwrap();
        rx
    }

    #[test]
    fn a_second_meloet_hands_its_song_to_the_first_and_ends() {
        let runtime = scratch("hand");
        let first = first_in(&runtime);
        let socket = runtime.join("meloet").join(SOCKET);
        assert!(socket.is_file());
        let rx = listening(&first);

        let handed = song(r"C:\Users\someone\Music\曲\曲 1.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        // Started from the list of apps: only the window comes to the front.
        assert!(matches!(
            start(Some(&runtime), my_uid(), &Handed::default()),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), Handed::default());

        first.end();
        assert!(!socket.exists());
        drop(first);
    }

    /// Longer than one read of the first one's: the message comes in pieces.
    #[test]
    fn a_long_path_is_handed_whole() {
        let runtime = scratch("long");
        let first = first_in(&runtime);
        let rx = listening(&first);
        let long = format!(r"C:\{}\曲.meloet", "とても長いフォルダの名前".repeat(200));
        assert!(long.len() > 5000);
        let handed = song(&long);
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        drop(first);
    }

    /// NTFS takes any UTF-16 as a name: one with a surrogate without its pair is handed whole.
    #[test]
    fn a_song_whose_name_is_not_unicode_is_handed_whole() {
        use std::os::windows::ffi::OsStringExt;
        let named = |odd: &[u16]| {
            let mut units: Vec<u16> = r"C:\曲\".encode_utf16().collect();
            units.extend(odd);
            units.extend(".meloet".encode_utf16());
            Handed {
                song: Some(PathBuf::from(OsString::from_wide(&units))),
                token: None,
            }
        };
        let odd = [
            named(&[0x41, 0xD800, 0x2E]),
            named(&[0xDC00, 0xD800]),
            named(&[0xDFFF]),
        ];
        for handed in &odd {
            assert!(handed.song.as_ref().unwrap().to_str().is_none());
            assert_eq!(Handed::decode(&handed.encode()).as_ref(), Some(handed));
        }
        // Not WTF-8: a byte UTF-8 never has, a pair written as two surrogates, a cut surrogate.
        for song in [&b"\xff"[..], b"\xed\xa0\x80\xed\xb0\x80", b"\xed\xa0"] {
            let mut bytes = HEAD.to_vec();
            bytes.push(0);
            bytes.extend_from_slice(song);
            assert_eq!(Handed::decode(&bytes), None, "{song:?}");
        }

        let runtime = scratch("odd");
        let first = first_in(&runtime);
        let rx = listening(&first);
        assert!(matches!(
            start(Some(&runtime), my_uid(), &odd[0]),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), odd[0]);
        drop(first);
    }

    #[test]
    fn a_second_meloet_waits_for_a_first_that_is_still_starting() {
        let runtime = scratch("slow");
        let first = first_in(&runtime);
        let (tx, rx) = mpsc::channel();
        let starting = std::thread::spawn(move || {
            std::thread::sleep(TALK + Duration::from_secs(1));
            first
                .listen(my_uid(), move |h| {
                    let _ = tx.send(h);
                })
                .unwrap();
            first
        });
        let handed = song(r"C:\a.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        drop(starting.join().unwrap());
    }

    /// Songs opened at once from the file window: each later meloet finds an instance of its
    /// own while the first one is still starting.
    #[test]
    fn several_later_meloets_wait_for_a_first_that_is_still_starting() {
        let runtime = scratch("many");
        let first = first_in(&runtime);
        let later: Vec<_> = (0..5)
            .map(|i| {
                let runtime = runtime.clone();
                std::thread::spawn(move || {
                    let handed = song(&format!(r"C:\{i}.meloet"));
                    (handed.clone(), start(Some(&runtime), my_uid(), &handed))
                })
            })
            .collect();
        std::thread::sleep(TALK);
        let rx = listening(&first);
        let mut sent = Vec::new();
        for one in later {
            let (handed, started) = one.join().unwrap();
            assert!(matches!(started, Start::Handed), "{handed:?}");
            sent.push(handed);
        }
        let mut got: Vec<_> = (0..5)
            .map(|_| rx.recv_timeout(10 * TALK).unwrap())
            .collect();
        let by_song = |h: &Handed| h.song.clone();
        sent.sort_by_key(by_song);
        got.sort_by_key(by_song);
        assert_eq!(got, sent);
        drop(first);
    }

    #[test]
    fn once_the_first_is_gone_the_next_one_is_first() {
        let runtime = scratch("gone");
        let first = first_in(&runtime);
        // Killed: the socket's file stays, the lock goes with the process.
        drop(first);
        assert!(runtime.join("meloet").join(SOCKET).exists());
        let Start::First(again) = start(Some(&runtime), my_uid(), &song(r"C:\a.meloet")) else {
            panic!("first again");
        };
        let rx = listening(&again);
        let handed = song(r"C:\b.meloet");
        assert!(matches!(
            start(Some(&runtime), my_uid(), &handed),
            Start::Handed
        ));
        assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), handed);
        drop(again);
    }

    #[test]
    fn two_meloets_started_at_once_make_one_first() {
        for round in 0..10 {
            let runtime = scratch(&format!("race{round}"));
            let both = Arc::new(Barrier::new(2));
            let (tx, started) = mpsc::channel();
            let racers: Vec<_> = [r"C:\a.meloet", r"C:\b.meloet"]
                .into_iter()
                .map(|path| {
                    let (runtime, both, tx) = (runtime.clone(), both.clone(), tx.clone());
                    std::thread::spawn(move || {
                        let handed = song(path);
                        both.wait();
                        let _ = tx.send((handed.clone(), start(Some(&runtime), my_uid(), &handed)));
                    })
                })
                .collect();
            // The one that did not get the lock waits for an answer, so the first comes first.
            let (_, Start::First(first)) = started.recv_timeout(REACH).unwrap() else {
                panic!("round {round}: the first to come back is not the first");
            };
            let rx = listening(&first);
            let (later, Start::Handed) = started.recv_timeout(REACH + ANSWER_WAIT).unwrap() else {
                panic!("round {round}: the other one did not hand over");
            };
            assert_eq!(rx.recv_timeout(10 * TALK).unwrap(), later);
            for racer in racers {
                racer.join().unwrap();
            }
            drop(first);
        }
    }

    #[test]
    fn someone_else_is_dropped_without_a_word() {
        let runtime = scratch("uid");
        let first = first_in(&runtime);
        let (tx, rx) = mpsc::channel();
        first
            .listen(my_uid() + 1, move |h| {
                let _ = tx.send(h);
            })
            .unwrap();
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song(r"C:\a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        assert!(rx.try_recv().is_err());
        drop(first);
    }

    #[test]
    fn a_first_that_is_ending_answers_nobody() {
        let runtime = scratch("ended");
        let first = first_in(&runtime);
        let rx = listening(&first);
        let socket = runtime.join("meloet").join(SOCKET);
        first.end();
        assert!(!socket.exists());
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song(r"C:\a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        // One that found the file before it went is not answered either.
        fs::write(&socket, b"").unwrap();
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song(r"C:\a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        assert!(
            rx.try_recv().is_err(),
            "nothing is handed to an ending meloet"
        );
        drop(first);
    }

    #[test]
    fn a_later_meloet_becomes_the_first_once_the_first_has_ended() {
        let runtime = scratch("ending");
        let first = first_in(&runtime);
        let _rx = listening(&first);
        first.end();
        let later = {
            let runtime = runtime.clone();
            std::thread::spawn(move || start(Some(&runtime), my_uid(), &song(r"C:\a.meloet")))
        };
        std::thread::sleep(Duration::from_millis(300));
        // The process ends: its lock and its pipe go.
        drop(first);
        assert!(matches!(later.join().unwrap(), Start::First(_)));
    }

    #[test]
    fn a_first_that_cannot_make_its_socket_still_holds_the_lock() {
        let runtime = scratch("nosocket");
        fs::create_dir_all(runtime.join("meloet").join(SOCKET)).unwrap();
        let alone = start(Some(&runtime), my_uid(), &Handed::default());
        assert!(matches!(alone, Start::Alone { lock: Some(_), .. }));
        assert!(matches!(
            start_within(Some(&runtime), my_uid(), &song(r"C:\a.meloet"), SHORT),
            Start::NoAnswer(_)
        ));
        drop(alone);
    }

    /// A pipe of the name made before the first one (here by this test, as another program
    /// would): the first one runs alone with the lock.
    #[test]
    fn a_pipe_made_before_the_first_is_never_used() {
        let runtime = scratch("taken");
        let dir = runtime.join("meloet");
        assert!(meloet_os::fs::private_dir(&dir, my_uid()).unwrap());
        let socket = dir.join(SOCKET);
        let squatter = crate::os::single::bind(&socket).unwrap();
        fs::remove_file(&socket).unwrap();
        let alone = start(Some(&runtime), my_uid(), &Handed::default());
        assert!(matches!(alone, Start::Alone { lock: Some(_), .. }));
        drop((alone, squatter));
    }

    #[test]
    fn no_place_runs_alone_and_a_song_keeps_its_plain_path() {
        assert!(matches!(
            start(None, my_uid(), &Handed::default()),
            Start::Alone { lock: None, .. }
        ));
        let whole = crate::os::single::full_path(Path::new("a.meloet"));
        assert!(whole.is_absolute());
        assert!(!whole.to_string_lossy().starts_with(r"\\?\"), "{whole:?}");
    }
}
