//! The real `meloet-plughost` binary on every OS: it starts with what `meloet_plugin::launch`
//! hands it, greets on the control channel, and ends when meloet's end of the channel is gone.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use meloet_plugin::ipc::{Geometry, Mapping};
use meloet_plugin::launch::{self, Channel};
use meloet_plugin::wire::{
    FromHost, Reply, Request, ToHost, WIRE_VERSION, read_frame, write_frame,
};

const GEOMETRY: Geometry = Geometry {
    max_frames: 256,
    channels: 2,
    slots: 4,
    to_plugin_events: 64,
    from_plugin_events: 64,
};

#[test]
fn the_host_greets_and_ends_when_the_channel_closes() {
    let exe = Path::new(env!("CARGO_BIN_EXE_meloet-plughost"));
    let map = Arc::new(Mapping::create(GEOMETRY).unwrap());
    let (mut ours, theirs) = Channel::pair().unwrap();
    let mut command = launch::host_command(exe, &theirs, &map, None, false).unwrap();
    let mut child = launch::spawn(&mut command).unwrap();
    drop((command, theirs));
    ours.set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();

    let hello = Request::Hello {
        version: WIRE_VERSION,
    };
    let asked = ToHost {
        id: 1,
        request: hello,
    };
    write_frame(&mut ours, &asked, &[]).unwrap();
    let reply = loop {
        match read_frame::<FromHost>(&mut ours) {
            Ok((FromHost::Reply { id: 1, reply }, _)) => break reply,
            Ok((FromHost::Notice { .. }, _)) => {}
            other => {
                let _ = child.kill();
                panic!("{other:?}");
            }
        }
    };
    let greeted = Reply::Hello {
        version: WIRE_VERSION,
        offline: false,
    };
    if reply != greeted {
        let _ = child.kill();
        panic!("{reply:?}");
    }

    drop(ours);
    let until = Instant::now() + Duration::from_secs(10);
    let ended = loop {
        match child.try_wait().unwrap() {
            Some(status) => break Some(status),
            None if Instant::now() > until => break None,
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    if ended.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(ended.is_some(), "the host is still there");
}
