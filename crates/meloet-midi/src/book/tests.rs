use super::*;

fn port(id: &str, name: &str, device: Option<&str>) -> PortFacts {
    PortFacts {
        id: id.into(),
        name: name.into(),
        device: device.map(String::from),
    }
}

fn open(id: &str) -> Do {
    Do::Open(id.into())
}

fn close(id: &str) -> Do {
    Do::Close(id.into())
}

fn added(id: &str, name: &str, address: &str) -> Do {
    Do::Tell(MidiMessage::Added(Keyboard {
        id: id.into(),
        name: name.into(),
        port_name: name.into(),
        address: address.into(),
    }))
}

fn removed(id: &str) -> Do {
    Do::Tell(MidiMessage::Removed { id: id.into() })
}

const READY: Do = Do::Tell(MidiMessage::Ready);

/// Runs `step` on the book and gives what it asked for.
fn run(book: &mut Book, step: impl FnOnce(&mut Book, &mut Vec<Do>)) -> Vec<Do> {
    let mut out = Vec::new();
    step(book, &mut out);
    out
}

/// A book that is ready with no port.
fn ready_book(options: MidiOptions) -> Book {
    let mut book = Book::new(options);
    assert_eq!(run(&mut book, |b, o| b.counted(o)), [READY]);
    book
}

/// Plugs in a port that opens.
fn plug(book: &mut Book, facts: PortFacts) -> Vec<Do> {
    let id = facts.id.clone();
    let mut out = run(book, |b, o| b.found(facts, o));
    assert_eq!(out, [open(&id)]);
    out.clear();
    run(book, |b, o| b.opened(&id, true, o))
}

#[test]
fn no_port_at_the_start_is_ready_at_once() {
    let mut book = Book::new(MidiOptions::default());
    assert!(!book.is_ready());
    assert_eq!(run(&mut book, |b, o| b.counted(o)), [READY]);
    assert!(book.is_ready());
    // Once only.
    assert_eq!(run(&mut book, |b, o| b.counted(o)), []);
    assert_eq!(run(&mut book, |b, o| b.ready_now(o)), []);
}

#[test]
fn ready_waits_for_every_port_there_at_the_start_and_tells_them_first() {
    let mut book = Book::new(MidiOptions::default());
    let a = port("a", "Keystation 49 MK3", Some("{1}"));
    let b = port("b", "Reface DX", Some("{2}"));
    assert_eq!(run(&mut book, |bk, o| bk.found(a, o)), [open("a")]);
    assert_eq!(run(&mut book, |bk, o| bk.found(b, o)), [open("b")]);
    assert_eq!(run(&mut book, |bk, o| bk.counted(o)), []);
    // The second one opens first; the order told is still the order found.
    assert_eq!(run(&mut book, |bk, o| bk.opened("b", true, o)), []);
    assert_eq!(route(&book, "b"), None, "no key goes anywhere before Ready");
    assert_eq!(
        run(&mut book, |bk, o| bk.opened("a", true, o)),
        [
            added(
                "Keystation 49 MK3:Keystation 49 MK3",
                "Keystation 49 MK3",
                "1"
            ),
            added("Reface DX:Reface DX", "Reface DX", "1"),
            READY,
        ]
    );
    assert_eq!(
        route(&book, "a"),
        Some(Route::Keys("Keystation 49 MK3:Keystation 49 MK3"))
    );
}

fn route<'a>(book: &'a Book, id: &str) -> Option<Route<'a>> {
    book.route(id)
}

#[test]
fn a_port_that_cannot_be_opened_is_no_keyboard_and_does_not_hold_up_ready() {
    let mut book = Book::new(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("a", "K", Some("{1}")), o));
    run(&mut book, |b, o| b.counted(o));
    assert_eq!(run(&mut book, |b, o| b.opened("a", false, o)), [READY]);
    assert_eq!(route(&book, "a"), None);
    // Tried again when the OS tells of it again.
    assert_eq!(run(&mut book, |b, o| b.updated("a", o)), [open("a")]);
    assert_eq!(
        run(&mut book, |b, o| b.opened("a", true, o)),
        [added("K:K", "K", "1")]
    );
    // An update of a port that is fine opens nothing.
    assert_eq!(run(&mut book, |b, o| b.updated("a", o)), []);
}

#[test]
fn ready_now_does_not_wait_for_an_opening_and_a_late_one_comes_as_plugged_in() {
    let mut book = Book::new(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("a", "K", None), o));
    run(&mut book, |b, o| b.counted(o));
    assert_eq!(run(&mut book, |b, o| b.ready_now(o)), [READY]);
    assert_eq!(
        run(&mut book, |b, o| b.opened("a", true, o)),
        [added("K:K", "K", "1")]
    );
}

#[test]
fn two_of_the_same_model_are_told_apart_as_on_linux() {
    let mut book = ready_book(MidiOptions::default());
    let first = port("p1", "Keystation 49 MK3", Some("{1}"));
    let second = port("p2", "Keystation 49 MK3", Some("{2}"));
    let name = "Keystation 49 MK3";
    let id = "Keystation 49 MK3:Keystation 49 MK3";
    let id2 = "Keystation 49 MK3:Keystation 49 MK3#2";
    assert_eq!(plug(&mut book, first.clone()), [added(id, name, "1")]);
    assert_eq!(plug(&mut book, second.clone()), [added(id2, name, "2")]);
    assert_eq!(route(&book, "p2"), Some(Route::Keys(id2)));

    // The first is pulled out: the second keeps its id.
    assert_eq!(
        run(&mut book, |b, o| b.gone("p1", o)),
        [close("p1"), removed(id)]
    );
    assert_eq!(route(&book, "p2"), Some(Route::Keys(id2)));
    // Plugged in again, it takes the first free id, as on Linux.
    assert_eq!(plug(&mut book, first), [added(id, name, "1")]);
    // The second is pulled out and plugged in again: #2 again.
    assert_eq!(
        run(&mut book, |b, o| b.gone("p2", o)),
        [close("p2"), removed(id2)]
    );
    assert_eq!(plug(&mut book, second), [added(id2, name, "2")]);
}

#[test]
fn the_address_is_the_number_among_the_keyboards_of_one_name_and_the_port_id_opens() {
    let mut book = ready_book(MidiOptions::default());
    let name = "Keystation 49 MK3";
    let id = "Keystation 49 MK3:Keystation 49 MK3";
    let id2 = "Keystation 49 MK3:Keystation 49 MK3#2";
    let long = |n: u32| format!(r"\\?\SWD#MIDISRV#MIDIU_KS49_{n}#{{504be32c-ccf6-11d2-b5c9}}");
    let ks = |n: u32| port(&long(n), name, Some(&format!("{{ks{n}}}")));
    // `plug` checks that the port is opened by its own id.
    assert_eq!(plug(&mut book, ks(1)), [added(id, name, "1")]);
    assert_eq!(plug(&mut book, ks(2)), [added(id2, name, "2")]);
    // Another name counts on its own.
    assert_eq!(
        plug(&mut book, port("r", "Reface DX", Some("{r}"))),
        [added("Reface DX:Reface DX", "Reface DX", "1")]
    );

    // The first is pulled out: the second keeps 2, and a third one takes the free 1.
    assert_eq!(
        run(&mut book, |b, o| b.gone(&long(1), o)),
        [close(&long(1)), removed(id)]
    );
    assert_eq!(plug(&mut book, ks(3)), [added(id, name, "1")]);
    assert_eq!(route(&book, &long(3)), Some(Route::Keys(id)));
    assert_eq!(route(&book, &long(2)), Some(Route::Keys(id2)));
    assert_eq!(route(&book, &long(1)), None);
    assert_eq!(
        run(&mut book, |b, o| b.gone(&long(2), o)),
        [close(&long(2)), removed(id2)]
    );
}

#[test]
fn plugged_in_again_it_has_the_same_id_and_nothing_is_left_over() {
    let mut book = ready_book(MidiOptions::default());
    let k = port("p1", "K", Some("{1}"));
    for _ in 0..3 {
        assert_eq!(plug(&mut book, k.clone()), [added("K:K", "K", "1")]);
        assert_eq!(
            run(&mut book, |b, o| b.gone("p1", o)),
            [close("p1"), removed("K:K")]
        );
        assert_eq!(route(&book, "p1"), None);
    }
    // Told twice that it went: once is enough.
    assert_eq!(run(&mut book, |b, o| b.gone("p1", o)), []);
}

#[test]
fn a_port_that_goes_while_it_opens_is_given_up() {
    let mut book = ready_book(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("p1", "K", None), o));
    assert_eq!(run(&mut book, |b, o| b.gone("p1", o)), [close("p1")]);
    assert_eq!(run(&mut book, |b, o| b.opened("p1", true, o)), []);
    assert_eq!(route(&book, "p1"), None);
}

#[test]
fn a_port_going_before_ready_does_not_hold_it_up() {
    let mut book = Book::new(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("p1", "K", None), o));
    run(&mut book, |b, o| b.counted(o));
    assert_eq!(run(&mut book, |b, o| b.gone("p1", o)), [close("p1"), READY]);
}

#[test]
fn the_lowest_port_of_a_device_has_the_keys_and_the_others_the_buttons() {
    let mut book = Book::new(MidiOptions::default());
    let keys = port(r"\\?\SWD#X#P_0000", "Keystation 49 MK3", Some("{k}"));
    let buttons = port(
        r"\\?\SWD#X#P_0001",
        "MIDIIN2 (Keystation 49 MK3)",
        Some("{k}"),
    );
    let id = "Keystation 49 MK3:Keystation 49 MK3";
    // The button port is told of first.
    run(&mut book, |b, o| b.found(buttons.clone(), o));
    run(&mut book, |b, o| b.found(keys.clone(), o));
    run(&mut book, |b, o| b.counted(o));
    run(&mut book, |b, o| b.opened(&buttons.id, true, o));
    assert_eq!(
        run(&mut book, |b, o| b.opened(&keys.id, true, o)),
        [added(id, "Keystation 49 MK3", "1"), READY],
        "one keyboard"
    );
    assert_eq!(route(&book, &keys.id), Some(Route::Keys(id)));
    assert_eq!(route(&book, &buttons.id), Some(Route::Buttons(id)));

    // Pulled out: both go, and the keyboard once.
    assert_eq!(
        run(&mut book, |b, o| b.gone(&buttons.id, o)),
        [close(&buttons.id)]
    );
    assert_eq!(
        run(&mut book, |b, o| b.gone(&keys.id, o)),
        [close(&keys.id), removed(id)]
    );
}

#[test]
fn a_device_whose_key_port_goes_first_goes_once_and_no_other_port_takes_the_keys() {
    let mut book = ready_book(MidiOptions::default());
    let keys = port("p0", "K", Some("{k}"));
    let buttons = port("p1", "MIDIIN2 (K)", Some("{k}"));
    assert_eq!(plug(&mut book, keys.clone()), [added("K:K", "K", "1")]);
    assert_eq!(plug(&mut book, buttons.clone()), []);
    assert_eq!(
        run(&mut book, |b, o| b.gone("p0", o)),
        [close("p0"), removed("K:K")]
    );
    assert_eq!(route(&book, "p1"), None);
    assert_eq!(run(&mut book, |b, o| b.gone("p0", o)), []);
    assert_eq!(run(&mut book, |b, o| b.gone("p1", o)), [close("p1")]);
    // Plugged in again: the same keyboard, once.
    assert_eq!(
        run(&mut book, |b, o| b.found(buttons.clone(), o)),
        [open("p1")]
    );
    assert_eq!(
        run(&mut book, |b, o| b.found(keys.clone(), o)),
        [open("p0")]
    );
    assert_eq!(run(&mut book, |b, o| b.opened("p1", true, o)), []);
    assert_eq!(
        run(&mut book, |b, o| b.opened("p0", true, o)),
        [added("K:K", "K", "1")]
    );
    assert_eq!(route(&book, "p1"), Some(Route::Buttons("K:K")));
}

#[test]
fn a_key_port_that_comes_back_while_its_button_port_stayed_is_the_keyboard_again() {
    let mut book = ready_book(MidiOptions::default());
    let keys = port("p0", "K", Some("{k}"));
    plug(&mut book, keys.clone());
    plug(&mut book, port("p1", "MIDIIN2 (K)", Some("{k}")));
    run(&mut book, |b, o| b.gone("p0", o));
    assert_eq!(plug(&mut book, keys), [added("K:K", "K", "1")]);
    assert_eq!(route(&book, "p1"), Some(Route::Buttons("K:K")));
}

#[test]
fn ports_gone_are_forgotten_when_their_device_has_none_left() {
    let mut book = ready_book(MidiOptions::default());
    plug(&mut book, port("p0", "K", Some("{k}")));
    plug(&mut book, port("p1", "K 2", Some("{k}")));
    run(&mut book, |b, o| b.gone("p0", o));
    assert_eq!(book.ports.len(), 2, "kept while another port is there");
    assert_eq!(
        run(&mut book, |b, o| b.found(port("p1", "K 2", Some("{j}")), o)),
        [added("K 2:K 2", "K 2", "1")]
    );
    assert_eq!(book.ports.len(), 1, "forgotten when the last one left");
    run(&mut book, |b, o| b.gone("p1", o));
    assert!(book.ports.is_empty());
}

#[test]
fn a_port_no_longer_wanted_while_it_opens_does_not_hold_up_ready() {
    let mut book = Book::new(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("a", "K", None), o));
    run(&mut book, |b, o| b.counted(o));
    assert_eq!(
        run(&mut book, |b, o| b
            .found(port("a", VKEYS_CLIENT_NAME, None), o)),
        [close("a"), READY]
    );
}

#[test]
fn a_key_port_that_opens_after_its_button_port_takes_the_keyboard_over() {
    let mut book = ready_book(MidiOptions::default());
    let keys = port("p0", "K", Some("{k}"));
    let buttons = port("p1", "K buttons", Some("{k}"));
    // While the key port is opening there is no keyboard: the button port is not taken for
    // keys.
    run(&mut book, |b, o| b.found(keys.clone(), o));
    assert_eq!(plug(&mut book, buttons.clone()), []);
    assert_eq!(route(&book, "p1"), None);
    assert_eq!(
        run(&mut book, |b, o| b.opened("p0", true, o)),
        [added("K:K", "K", "1")]
    );
    assert_eq!(route(&book, "p1"), Some(Route::Buttons("K:K")));
}

#[test]
fn a_key_port_that_cannot_be_opened_leaves_the_device_without_a_keyboard() {
    let mut book = ready_book(MidiOptions::default());
    run(&mut book, |b, o| b.found(port("p0", "K", Some("{k}")), o));
    assert_eq!(plug(&mut book, port("p1", "K 2", Some("{k}"))), []);
    assert_eq!(run(&mut book, |b, o| b.opened("p0", false, o)), []);
    assert_eq!(route(&book, "p1"), None);
    assert_eq!(book.unopened(), ["K"]);
    assert_eq!(book.heard(), Vec::<&str>::new());
}

#[test]
fn the_keyboards_that_could_not_be_opened_are_those_of_a_failed_key_port() {
    let mut book = ready_book(MidiOptions::default());
    // A button port that cannot be opened leaves the keyboard heard.
    assert_eq!(
        plug(&mut book, port("a0", "A", Some("{a}"))),
        [added("A:A", "A", "1")]
    );
    run(&mut book, |b, o| b.found(port("a1", "A 2", Some("{a}")), o));
    run(&mut book, |b, o| b.opened("a1", false, o));
    // A port of no device, and a port being opened, are not counted until they fail.
    run(&mut book, |b, o| {
        b.found(port("c", "loopMIDI Port", None), o)
    });
    run(&mut book, |b, o| b.found(port("b0", "B", Some("{b}")), o));
    assert_eq!(book.unopened(), Vec::<String>::new());
    run(&mut book, |b, o| b.opened("c", false, o));
    run(&mut book, |b, o| b.opened("b0", false, o));
    assert_eq!(book.unopened(), ["loopMIDI Port", "B"]);
    assert_eq!(book.heard(), ["{a}"]);
    // Told of again, it is tried again, and is no longer counted.
    run(&mut book, |b, o| b.updated("b0", o));
    assert_eq!(book.unopened(), ["loopMIDI Port"]);
    run(&mut book, |b, o| b.gone("c", o));
    assert_eq!(book.unopened(), Vec::<String>::new());
}

#[test]
fn ports_of_no_device_are_keyboards_by_themselves() {
    let mut book = ready_book(MidiOptions::default());
    assert_eq!(
        plug(&mut book, port("a", "loopMIDI Port", None)),
        [added("loopMIDI Port:loopMIDI Port", "loopMIDI Port", "1")]
    );
    assert_eq!(
        plug(&mut book, port("b", "loopMIDI Port", None)),
        [added("loopMIDI Port:loopMIDI Port#2", "loopMIDI Port", "2")]
    );
}

#[test]
fn a_port_that_moves_to_another_device_leaves_the_first() {
    let mut book = ready_book(MidiOptions::default());
    plug(&mut book, port("p0", "K", Some("{k}")));
    plug(&mut book, port("p1", "K 2", Some("{k}")));
    assert_eq!(route(&book, "p1"), Some(Route::Buttons("K:K")));
    assert_eq!(
        run(&mut book, |b, o| b.found(port("p1", "K 2", Some("{j}")), o)),
        [added("K 2:K 2", "K 2", "1")]
    );
    assert_eq!(route(&book, "p1"), Some(Route::Keys("K 2:K 2")));
    assert_eq!(route(&book, "p0"), Some(Route::Keys("K:K")));
}

#[test]
fn virtual_keyboards_count_only_when_asked() {
    let mut book = ready_book(MidiOptions::default());
    assert_eq!(
        run(&mut book, |b, o| b
            .found(port("v", "meloet-vkeys", None), o)),
        []
    );
    let mut book = ready_book(MidiOptions {
        accept_virtual: true,
        virtual_names: vec!["meloet-vkeys-a".into()],
        ..MidiOptions::default()
    });
    assert_eq!(
        run(&mut book, |b, o| b
            .found(port("v", "meloet-vkeys-b", None), o)),
        []
    );
    assert_eq!(
        plug(&mut book, port("w", "meloet-vkeys-a", None)),
        [added(
            "meloet-vkeys-a:meloet-vkeys-a",
            "meloet-vkeys-a",
            "1"
        )]
    );
    assert_eq!(
        plug(&mut book, port("k", "Keystation 49 MK3", None)).len(),
        1,
        "real ones too"
    );
    let mut book = ready_book(MidiOptions {
        only_virtual: true,
        ..MidiOptions::default()
    });
    assert_eq!(
        run(&mut book, |b, o| b
            .found(port("k", "Keystation 49 MK3", None), o)),
        []
    );
}

#[test]
fn the_list_has_one_keyboard_per_device_in_the_order_given() {
    let listed = keyboards(
        vec![
            port("b1", "Reface DX", Some("{r}")),
            port("k1", "MIDIIN2 (K)", Some("{k}")),
            port("k0", "K", Some("{k}")),
            port("v", "meloet-vkeys", None),
            port("l", "K", None),
        ],
        &MidiOptions::default(),
    );
    let ids: Vec<(&str, &str)> = listed
        .iter()
        .map(|k| (k.id.as_str(), k.address.as_str()))
        .collect();
    assert_eq!(
        ids,
        [("Reface DX:Reface DX", "1"), ("K:K", "1"), ("K:K#2", "2")]
    );
}
