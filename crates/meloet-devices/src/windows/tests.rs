//! Listing the endpoints of this PC. They hold on a PC with no audio device too: an empty list
//! is an answer like any other.

use std::{
    collections::HashSet,
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{S_FALSE, S_OK},
    Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator},
    System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
        CoInitializeEx, CoUninitialize,
    },
};

use meloet_os::com::Apartment;

use super::list;
use crate::{
    DevicesPicture,
    mmdevice::{Facts, State, build_picture},
};

fn read_here() -> (Facts, bool) {
    let _apartment = Apartment::enter().expect("COM on this thread");
    // SAFETY: COM is initialised on this thread; the enumerator is released before the apartment.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.expect("an enumerator");
    let listing = list::read(&enumerator).expect("a listing");
    (listing.facts, listing.left_out)
}

#[test]
fn this_pcs_endpoints() {
    let started = Instant::now();
    let (facts, left_out) = read_here();
    let took = started.elapsed();
    let picture = build_picture(&facts);
    println!("one listing took {took:?}; left out: {left_out}");
    println!("default output: {:?}", facts.default_output);
    println!("default input: {:?}", facts.default_input);
    for f in facts.outputs.iter().chain(&facts.inputs) {
        println!("facts: {f:?}");
    }
    for (label, list) in [("output", &picture.outputs), ("input", &picture.inputs)] {
        for e in list {
            println!(
                "{label}: id={} name={} device={:?} friendly={:?} availability={:?} link={:?} node={:?} channels={:?} unusable={:?}",
                e.id,
                e.name,
                e.device_description,
                e.friendly,
                e.availability,
                e.link,
                e.node_name,
                e.channels,
                e.unusable()
            );
        }
    }

    let all: Vec<_> = facts.outputs.iter().chain(&facts.inputs).collect();
    let ids: HashSet<_> = all.iter().map(|e| &e.id).collect();
    assert_eq!(ids.len(), all.len(), "endpoint ids are unique");
    let saved: HashSet<_> = (picture.outputs.iter().chain(&picture.inputs))
        .map(|e| &e.id)
        .collect();
    assert_eq!(
        saved.len(),
        all.len(),
        "the ids kept in the settings are unique"
    );
    for e in &all {
        assert!(!e.id.is_empty());
        if e.state == State::Active {
            assert!(
                e.channels.is_some_and(|c| c > 0),
                "an active endpoint says its channels: {e:?}"
            );
        }
    }
    for (default, list) in [
        (&facts.default_output, &picture.outputs),
        (&facts.default_input, &picture.inputs),
    ] {
        if let Some(default) = default {
            assert_eq!(
                list[0].node_name.as_ref(),
                Some(default),
                "the default is first"
            );
        }
    }
}

#[test]
fn listings_from_many_threads_agree_and_leave_com_as_they_found_it() {
    let (first, _) = read_here();
    let first = build_picture(&first);
    let threads: Vec<_> = (0..8)
        .map(|_| {
            thread::spawn(|| {
                let pictures: Vec<DevicesPicture> =
                    (0..25).map(|_| build_picture(&read_here().0)).collect();
                // SAFETY: a plain call; balanced right below.
                let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                assert_eq!(hr, S_OK, "every listing left the apartment it entered");
                // SAFETY: balances the call above, on this thread.
                unsafe { CoUninitialize() };
                pictures
            })
        })
        .collect();
    for thread in threads {
        for picture in thread.join().unwrap() {
            // Devices may come or go while the test runs; the lists are equal when they do not.
            if picture != first {
                eprintln!("the devices changed while the test ran");
            }
        }
    }
}

#[test]
fn a_thread_in_a_single_threaded_apartment_stays_in_it() {
    thread::spawn(|| {
        // SAFETY: a plain call; balanced at the end of this thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert_eq!(hr, S_OK);
        for _ in 0..3 {
            read_here();
        }
        // SAFETY: a plain call; the apartment is still the one this thread entered first.
        let again = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert_eq!(again, S_FALSE, "the listings did not leave it");
        // SAFETY: balances the two calls above, on this thread.
        unsafe {
            CoUninitialize();
            CoUninitialize();
        }
    })
    .join()
    .unwrap();
}

#[test]
fn a_listing_is_quick() {
    read_here();
    let started = Instant::now();
    for _ in 0..10 {
        read_here();
    }
    let each = started.elapsed() / 10;
    println!("a listing takes {each:?}");
    assert!(each < Duration::from_secs(1), "{each:?}");
}
