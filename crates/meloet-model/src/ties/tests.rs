use super::*;
use crate::BuiltinInstrument;
use crate::edit::{add_track, delete_track, set_instrument};
use crate::effects::EffectKind;
use crate::history::History;
use crate::instrument::PluginRef;
use crate::mixer::{add_effect, add_plugin_effect, move_insert, remove_effect, set_gain};
use crate::{Gain, SoundKnob};

const T1: TrackId = TrackId(1);

fn tie(channel: u8, cc: u8, target: KnobTarget) -> KnobTie {
    KnobTie {
        channel,
        cc,
        target,
    }
}

fn two_tracks() -> Doc {
    let doc = Doc::new_default();
    add_track(&doc, Some(T1), InstrumentRef::SINE, crate::Language::Ja)
        .unwrap()
        .0
        .doc
}

fn applied(
    history: &mut History,
    doc: &mut Doc,
    edit: impl FnOnce(&Doc) -> Result<Edit, EditError>,
) {
    let e = edit(doc).unwrap();
    history.apply(doc, e);
}

#[test]
fn a_knob_is_tied_and_untied_as_steps() {
    let mut doc = two_tracks();
    let t2 = doc.tracks[1].id;
    let mut history = History::new();
    let volume = tie(0, 21, KnobTarget::Gain(StripId::Track(t2)));
    let e = assign_knob(&doc, volume).unwrap();
    assert_eq!(e.step, StepKind::AssignKnob { channel: 0, cc: 21 });
    history.apply(&mut doc, e);
    assert_eq!(doc.knob_tie(0, 21), Some(&volume));
    assert_eq!(doc.knob_tie(1, 21), None, "another channel is another knob");
    assert_eq!(assign_knob(&doc, volume), Err(EditError::Unchanged));

    let e = remove_knob(&doc, 0, 21).unwrap();
    assert_eq!(e.step, StepKind::RemoveKnob { channel: 0, cc: 21 });
    history.apply(&mut doc, e);
    assert!(doc.knob_ties.is_empty());
    assert_eq!(remove_knob(&doc, 0, 21), Err(EditError::NoSuchKnob));
    history.undo(&mut doc);
    assert_eq!(doc.knob_ties[..], [volume]);
    history.undo(&mut doc);
    assert!(doc.knob_ties.is_empty());
}

#[test]
fn one_knob_moves_one_thing_and_one_thing_has_one_knob() {
    let doc = two_tracks();
    let t2 = doc.tracks[1].id;
    let pan = KnobTarget::Pan(StripId::Track(t2));
    let master = KnobTarget::Gain(StripId::Master);
    let doc = assign_knob(&doc, tie(0, 21, pan)).unwrap().doc;
    let doc = assign_knob(&doc, tie(0, 22, master)).unwrap().doc;
    // Tied again: the knob moves the new thing only.
    let moved = assign_knob(&doc, tie(0, 21, master)).unwrap().doc;
    assert_eq!(moved.knob_ties[..], [tie(0, 21, master)]);
    // Another knob on the pan: the pan's old knob lets go of it.
    let other = assign_knob(&doc, tie(3, 30, pan)).unwrap().doc;
    assert_eq!(other.knob_ties[..], [tie(0, 22, master), tie(3, 30, pan)]);
}

#[test]
fn numbers_and_targets_that_are_no_knobs_are_refused() {
    let doc = two_tracks();
    let gain = KnobTarget::Gain(StripId::Return(Bus::A));
    assert_eq!(
        assign_knob(&doc, tie(16, 21, gain)),
        Err(EditError::NoSuchKnob)
    );
    assert_eq!(
        assign_knob(&doc, tie(0, 123, gain)),
        Err(EditError::NoSuchKnob),
        "channel mode messages are no knobs"
    );
    assert!(assign_knob(&doc, tie(15, 119, gain)).is_ok());
    let gone = KnobTarget::Send(TrackId(99), Bus::B);
    assert_eq!(
        assign_knob(&doc, tie(0, 1, gone)),
        Err(EditError::NoSuchKnob)
    );
    let no_param = KnobTarget::Insert {
        strip: StripId::Master,
        insert: InsertId(3),
        param: 99,
    };
    assert_eq!(
        assign_knob(&doc, tie(0, 1, no_param)),
        Err(EditError::NoSuchKnob),
        "the limiter has no parameter 99"
    );
    let ceiling = KnobTarget::Insert {
        strip: StripId::Master,
        insert: InsertId(3),
        param: 0,
    };
    assert!(assign_knob(&doc, tie(0, 1, ceiling)).is_ok());
}

#[test]
fn a_tie_goes_with_its_track_and_comes_back_with_undo() {
    let mut doc = two_tracks();
    let t2 = doc.tracks[1].id;
    let mut history = History::new();
    let ties = [
        tie(0, 21, KnobTarget::Gain(StripId::Track(t2))),
        tie(0, 22, KnobTarget::Send(t2, Bus::A)),
        tie(0, 23, KnobTarget::Pan(StripId::Track(T1))),
    ];
    for t in ties {
        applied(&mut history, &mut doc, |d| assign_knob(d, t));
    }
    let with_ties = doc.clone();
    applied(&mut history, &mut doc, |d| delete_track(d, t2));
    assert_eq!(
        doc.knob_ties[..],
        [ties[2]],
        "in the same step as the track"
    );
    history.undo(&mut doc);
    assert_eq!(doc, with_ties);
    history.redo(&mut doc);
    assert_eq!(doc.knob_ties[..], [ties[2]]);
}

#[test]
fn a_tie_goes_with_its_insert_and_stays_when_the_slots_move() {
    let mut doc = two_tracks();
    let mut history = History::new();
    let strip = StripId::Track(T1);
    applied(&mut history, &mut doc, |d| {
        add_effect(d, strip, 0, EffectKind::Compressor)
    });
    let insert = doc.tracks[0].channel.inserts[0].as_ref().unwrap().id;
    let threshold = tie(
        2,
        40,
        KnobTarget::Insert {
            strip,
            insert,
            param: 0,
        },
    );
    applied(&mut history, &mut doc, |d| assign_knob(d, threshold));
    applied(&mut history, &mut doc, |d| move_insert(d, strip, 0, 2));
    assert_eq!(doc.knob_ties[..], [threshold], "the insert keeps its id");
    applied(&mut history, &mut doc, |d| remove_effect(d, strip, 2));
    assert!(doc.knob_ties.is_empty());
    history.undo(&mut doc);
    assert_eq!(doc.knob_ties[..], [threshold]);
}

#[test]
fn a_plugin_parameter_has_its_tie_while_the_plugin_is_there() {
    let mut doc = two_tracks();
    let mut history = History::new();
    let strip = StripId::Return(Bus::B);
    let plugin = Arc::new(PluginRef::new("lv2:urn:zam", "ZamComp", "Zam", ""));
    applied(&mut history, &mut doc, |d| {
        add_plugin_effect(d, strip, 1, plugin)
    });
    let insert = doc.returns[1].channel.inserts[1].as_ref().unwrap().id;
    let param = tie(
        0,
        70,
        KnobTarget::Insert {
            strip,
            insert,
            param: 1234,
        },
    );
    applied(&mut history, &mut doc, |d| assign_knob(d, param));
    applied(&mut history, &mut doc, |d| set_gain(d, strip, Gain::SILENT));
    assert_eq!(doc.knob_ties[..], [param]);
    applied(&mut history, &mut doc, |d| remove_effect(d, strip, 1));
    assert!(doc.knob_ties.is_empty());
}

#[test]
fn a_knob_of_the_instrument_goes_with_the_instrument() {
    let mut doc = Doc::new_default();
    let mut history = History::new();
    let brightness = tie(
        0,
        74,
        KnobTarget::Instrument {
            track: T1,
            param: SoundKnob::Brightness.index() as u32,
        },
    );
    applied(&mut history, &mut doc, |d| assign_knob(d, brightness));
    let organ = InstrumentRef::Builtin(BuiltinInstrument::Organ);
    applied(&mut history, &mut doc, |d| set_instrument(d, T1, organ));
    assert!(doc.knob_ties.is_empty(), "another sound has its own knobs");
    history.undo(&mut doc);
    assert_eq!(doc.knob_ties[..], [brightness]);

    let synth = |state: &[u8]| {
        let mut p = PluginRef::new("vst3:surge", "Surge XT", "Surge", "");
        p.state = Arc::from(state);
        InstrumentRef::Plugin(Arc::new(p))
    };
    applied(&mut history, &mut doc, |d| {
        set_instrument(d, T1, synth(b"a"))
    });
    let cutoff = tie(
        0,
        75,
        KnobTarget::Instrument {
            track: T1,
            param: 9001,
        },
    );
    applied(&mut history, &mut doc, |d| assign_knob(d, cutoff));
    applied(&mut history, &mut doc, |d| {
        set_instrument(d, T1, synth(b"b"))
    });
    assert_eq!(
        doc.knob_ties[..],
        [cutoff],
        "the same plugin in another state"
    );
    let other = InstrumentRef::Plugin(Arc::new(PluginRef::new("vst3:other", "Other", "", "")));
    applied(&mut history, &mut doc, |d| set_instrument(d, T1, other));
    assert!(doc.knob_ties.is_empty());
}

#[test]
fn a_tie_of_a_return_or_the_master_always_stays() {
    let mut doc = two_tracks();
    let t2 = doc.tracks[1].id;
    let mut history = History::new();
    let ties = [
        tie(0, 1, KnobTarget::Gain(StripId::Master)),
        tie(0, 2, KnobTarget::Pan(StripId::Return(Bus::A))),
    ];
    for t in ties {
        applied(&mut history, &mut doc, |d| assign_knob(d, t));
    }
    applied(&mut history, &mut doc, |d| delete_track(d, t2));
    assert_eq!(doc.knob_ties[..], ties);
    assert_eq!(ties[0].target.track(), None);
    assert_eq!(KnobTarget::Send(t2, Bus::A).track(), Some(t2));
}
