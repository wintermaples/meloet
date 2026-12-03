//! Writes on the control socket to an other end that takes nothing in.
#![cfg(target_os = "linux")]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{FromHost, Notice, write_frame};

/// Far more than the socket holds.
const LARGE: usize = 1 << 20;

#[test]
fn a_frame_the_other_end_takes_nothing_of_fails_after_the_write_timeout() {
    let (mut ours, theirs) = Channel::pair().unwrap();
    ours.set_write_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let (tx, rx) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        let notice = FromHost::Notice {
            notice: Notice::ParamsChanged { slot: 0 },
        };
        let began = Instant::now();
        let written = write_frame(&mut ours, &notice, &vec![0u8; LARGE]);
        let _ = tx.send((written.is_err(), began.elapsed()));
    });
    let Ok((failed, after)) = rx.recv_timeout(Duration::from_secs(10)) else {
        // Let the writer go, so that the test can end.
        drop(theirs);
        panic!("the write still waits after 10 s");
    };
    writer.join().unwrap();
    assert!(failed);
    assert!(after < Duration::from_secs(5), "{after:?}");
    drop(theirs);
}

#[test]
fn a_full_socket_takes_nothing_now_and_says_when_it_has_room() {
    let (ours, theirs) = Channel::pair().unwrap();
    let chunk = vec![0u8; 64 * 1024];
    let mut sent = 0;
    loop {
        match ours.write_now(&chunk) {
            Ok(n) => sent += n,
            Err(e) => {
                assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock);
                break;
            }
        }
        assert!(sent < 64 * LARGE, "the socket never filled");
    }
    assert!(!launch::wait_writable(&ours, Duration::from_millis(50)));

    let mut read = vec![0u8; 64 * 1024];
    let mut taken = 0;
    while taken < sent {
        taken += theirs.read_now(&mut read).unwrap();
    }
    assert!(launch::wait_writable(&ours, Duration::ZERO));
    assert!(ours.write_now(&chunk).unwrap() > 0);

    // A closed other end is room of a kind: the next write fails at once.
    drop(theirs);
    assert!(launch::wait_writable(&ours, Duration::ZERO));
    assert!(ours.write_now(&chunk).is_err());
}
