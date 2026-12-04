//! The watcher on Windows, through its face. Holds on a PC with no audio device: empty lists
//! are an answer like any other.

#![cfg(windows)]

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use meloet_devices::{ClockSettings, DeviceWatcher, DevicesEvent, DevicesPicture};

fn print(picture: &DevicesPicture) {
    for (label, list) in [("output", &picture.outputs), ("input", &picture.inputs)] {
        for e in list {
            println!(
                "{label}: name={} device={:?} friendly={:?} availability={:?} link={:?} channels={:?} unusable={:?} id={} node={:?}",
                e.name,
                e.device_description,
                e.friendly,
                e.availability,
                e.link,
                e.channels,
                e.unusable(),
                e.id,
                e.node_name,
            );
        }
    }
}

fn first_picture(rx: &mpsc::Receiver<DevicesEvent>) -> DevicesPicture {
    match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(DevicesEvent::Picture(picture)) => picture,
        other => panic!("no first picture: {other:?}"),
    }
}

#[test]
fn the_watcher_gives_this_pcs_endpoints_at_once_and_starts_again_after_a_stop() {
    let mut pictures = Vec::new();
    for _ in 0..3 {
        let (tx, rx) = mpsc::channel();
        let started = Instant::now();
        let watcher = DeviceWatcher::start(move |event| {
            let _ = tx.send(event);
        })
        .expect("the watcher starts");
        let picture = first_picture(&rx);
        println!("first picture after {:?}", started.elapsed());
        assert_eq!(picture.clock, ClockSettings::default());
        for e in picture.outputs.iter().chain(&picture.inputs) {
            assert!(!e.id.is_empty() && !e.name.is_empty(), "{e:?}");
            assert!(e.active);
        }
        let started = Instant::now();
        watcher.stop();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the stop waited"
        );
        pictures.push(picture);
    }
    print(&pictures[0]);
}

#[test]
#[ignore = "needs a person: plug in or pull out headphones or a USB audio device within 60 s"]
fn a_plug_or_a_pull_brings_a_new_picture() {
    let (tx, rx) = mpsc::channel();
    let _watcher = DeviceWatcher::start(move |event| {
        let _ = tx.send((Instant::now(), event));
    })
    .expect("the watcher starts");
    let (_, first) = rx.recv_timeout(Duration::from_secs(2)).expect("a picture");
    let DevicesEvent::Picture(first) = first else {
        panic!("{first:?}");
    };
    print(&first);
    println!("plug in or pull out a device now");
    let (at, next) = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("a new picture within 60 s");
    let DevicesEvent::Picture(next) = next else {
        panic!("{next:?}");
    };
    assert_ne!(next, first);
    println!("a new picture at {at:?}:");
    print(&next);
}
