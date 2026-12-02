//! 「1 音ずつ」: the keys played reach the core thread while it is on.

use meloet_protocol::TakeNotes;

use super::*;
use meloet_protocol::ArrangeCommand;
use meloet_protocol::KeysCommand;
use meloet_protocol::NotesCommand;
use meloet_protocol::WorkspaceCommand;

fn step_keys(core: &Receiver<Msg>) -> Vec<(u8, u8, bool)> {
    (core.try_iter())
        .filter_map(|m| match m {
            Msg::Input(
                Input::StepKey {
                    key,
                    velocity,
                    down,
                },
                None,
            ) => Some((key, velocity, down)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_keyboards_keys_are_said_only_while_it_is_on_with_no_output_too() {
    let hub = Arc::new(Hub::new(Model::new(Settings::default()).view()));
    let shared = typed_tests::shared(0);
    let (tx, core) = mpsc::channel();
    let links = Links {
        hub,
        shared: shared.clone(),
        tx,
    };
    let parts = Engine::new(EngineConfig::default());
    let mut sink = links.midi_sink(parts.midi_in);
    let event = |event| MidiMessage::Event {
        keyboard: "a".into(),
        channel: 0,
        event,
        t_us: 1_000,
    };
    let press = |note| event(MidiEvent::NoteOn { note, velocity: 80 });
    sink(press(60));
    assert_eq!(step_keys(&core), [], "off: nothing");
    shared.step_input.store(true, Relaxed);
    sink(press(62));
    sink(event(MidiEvent::Control {
        controller: 64,
        value: 127,
    }));
    sink(event(MidiEvent::NoteOff {
        note: 62,
        velocity: 40,
    }));
    assert_eq!(step_keys(&core), [(62, 80, true), (62, 0, false)]);
    // At the fixed velocity, as it sounds.
    shared.fixed_velocity.store(30, Relaxed);
    sink(press(64));
    // All Notes Off lets go of what this keyboard holds.
    sink(event(MidiEvent::Control {
        controller: keys::ALL_NOTES_OFF,
        value: 0,
    }));
    assert_eq!(
        step_keys(&core),
        [(64, 30, true), (60, 0, false), (64, 0, false)]
    );
}

#[test]
fn the_pc_keyboard_writes_a_chord_through_the_core_thread() {
    let core = Core::start(CoreOptions::offline());
    core.send(Command::Arrange(ArrangeCommand::CreateClip {
        track: 1,
        tick: 0,
    }));
    core.send(Command::Notes(NotesCommand::SetStepInput { on: true }));
    core.send(Command::Keys(KeysCommand::TypedKeys { on: true }));
    assert!(core.snapshot().state.piano_roll.step_input);
    assert!(core.shared.step_input.load(Relaxed));
    let t = monotonic_us();
    for (note, down) in [(60, true), (64, true), (60, false), (64, false)] {
        core.post(Command::Keys(KeysCommand::TypedKey {
            note,
            down,
            t_us: t,
        }));
    }
    // The keys come back to the core thread behind what was sent with them.
    core.send(Command::Workspace(WorkspaceCommand::SetNoteGlow {
        on: false,
    }));
    core.send(Command::Workspace(WorkspaceCommand::SetNoteGlow {
        on: false,
    }));
    let state = core.snapshot().state;
    assert_eq!(
        state.transport.position,
        meloet_model::TICKS_PER_QUARTER / 4
    );
    assert_eq!(state.song.undo_count, 2, "the clip, then the chord");
    let take = state.song.tracks[0].clips[0].take_id;
    let notes = TakeNotes::decode(&core.take_notes(take).unwrap()).unwrap();
    let keys: Vec<(u32, u8)> = notes.notes.iter().map(|n| (n.start, n.key)).collect();
    assert_eq!(keys, [(0, 60), (0, 64)]);
    core.send(Command::Notes(NotesCommand::SetStepInput { on: false }));
    assert!(!core.shared.step_input.load(Relaxed));
    core.stop();
}
