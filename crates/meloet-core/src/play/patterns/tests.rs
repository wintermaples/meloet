use std::collections::BTreeSet;

use meloet_model::BuiltinInstrument as B;
use meloet_model::InstrumentRef;
use meloet_model::drums::DrumPiece;
use meloet_plugin::wire::KeyName;
use meloet_protocol::{
    ArrangeCommand, Band, ClipView, Command, NotesCommand, ShelfCommand, ShelfMode, SongCommand,
    StatusMessage, StepName, StepPlace, TakeNotes, TimelineCommand, TracksCommand,
    TransportCommand, TransportState, WorkspaceCommand,
};

use crate::ai::{AiAnswer, AiAsk, AiInstrument};
use crate::feed::EngineOp;
use crate::patterns::{self, Pattern};
use crate::play::tests::{cmd, ready, status};
use crate::play::windows::tests::{FakeHost, Rig};
use crate::state::added_tests::{rigged, sf2, tiny};
use crate::state::{Effect, Input, Model, PluginSaid};

const Q: u64 = meloet_model::TICKS_PER_QUARTER;
const BAR: u64 = 4 * Q;

fn ops(effects: &[Effect]) -> Vec<EngineOp> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Engine(op) => Some(op.clone()),
            _ => None,
        })
        .collect()
}

/// A new track with `instrument`; its id.
fn add(m: &mut Model, instrument: AiInstrument) -> u32 {
    m.handle(Input::Ai(AiAsk::AddTrack { instrument }));
    let number = match m.take_ai_answer() {
        Some(AiAnswer::Done(done)) => done.track.expect("a track"),
        other => panic!("{other:?}"),
    };
    m.view().song.tracks[number as usize - 1].id
}

fn select(m: &mut Model, track: u32) {
    cmd(
        m,
        Command::Tracks(TracksCommand::SelectTrack {
            track,
            from_arm: false,
        }),
    );
}

/// A new song (track 1 グランドピアノ) and a studio kit track, selected, on a PC with the
/// three kits; nothing in the piano roll.
fn kit_song() -> (Model, u32) {
    let mut m = ready().with_sounds(vec![B::GrandPiano, B::StudioKit, B::ElectroKit]);
    let kit = add(&mut m, AiInstrument::Builtin(B::StudioKit));
    select(&mut m, kit);
    assert_eq!(m.view().piano_roll.take, None);
    (m, kit)
}

fn put(m: &mut Model, take: Option<u32>, id: &str, start: u64) -> Vec<Effect> {
    cmd(
        m,
        Command::Notes(NotesCommand::AddPattern {
            take,
            id: id.into(),
            start,
        }),
    )
}

fn shown(m: &Model) -> Option<u32> {
    m.view().piano_roll.take
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn clips_of(m: &Model, track: u32) -> Vec<ClipView> {
    let view = m.view();
    let t = view.song.tracks.iter().find(|t| t.id == track).unwrap();
    t.clips.clone()
}

/// (song tick, key, length, velocity) of the clip's notes, in order.
fn notes_of(m: &Model, clip: &ClipView) -> Vec<(u64, u8, u64, u8)> {
    let notes = TakeNotes::decode(&m.take_notes(clip.take_id).unwrap()).unwrap();
    let zero = (clip.start as i64 + clip.take_offset) as u64;
    let mut notes: Vec<_> = (notes.notes.iter())
        .map(|n| {
            (
                zero + u64::from(n.start),
                n.key,
                u64::from(n.length),
                n.velocity,
            )
        })
        .collect();
    notes.sort();
    notes
}

fn expected(p: &Pattern, start: u64) -> Vec<(u64, u8, u64, u8)> {
    let mut want: Vec<_> = (p.notes_at(start).into_iter())
        .map(|n| (n.start, n.key, n.length, n.velocity))
        .collect();
    want.sort();
    want
}

/// The first pattern `bars` long.
fn long(bars: u32) -> &'static Pattern {
    (patterns::all().iter())
        .find(|p| p.bars == bars)
        .expect("a pattern of that length")
}

/// What the status line says for the moment, not what it says the rest of the time.
fn notice(m: &Model) -> Option<StatusMessage> {
    status(m).filter(|s| {
        !matches!(
            s,
            StatusMessage::Summary { .. } | StatusMessage::CountingIn { .. }
        )
    })
}

fn selected(m: &Model) -> u32 {
    (m.view().piano_roll.selected_notes.iter())
        .map(|r| r.end - r.start)
        .sum()
}

#[test]
fn the_piano_roll_lists_every_pattern() {
    let m = ready();
    let view = m.view();
    let rows = &view.piano_roll.patterns;
    assert_eq!(rows.len(), patterns::all().len());
    assert_eq!(rows[0], patterns::all()[0].view());
    assert_eq!(view.piano_roll.pattern_sample, None);
}

#[test]
fn into_the_shown_clip_as_one_step_and_the_play_line_goes_after_it() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    cmd(
        m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: kit,
            tick: 0,
        }),
    );
    let clip = clips_of(m, kit)[0].clone();
    assert_eq!((clip.start, clip.end), (0, 4 * BAR));
    // A note on the key and start of the pattern's first note is there already.
    let p = patterns::find("eightBeat").unwrap();
    let first = p.notes[0];
    let there = (BAR + first.at, first.piece.note(), 100, 90);
    cmd(
        m,
        Command::Notes(NotesCommand::AddNote {
            take: shown(m),
            start: there.0,
            length: there.2,
            key: there.1,
            velocity: there.3,
        }),
    );
    let n = steps(m);
    let effects = put(m, shown(m), &p.id, BAR);
    assert_eq!(notice(m), None);
    assert_eq!(steps(m), n + 1);
    let now = clips_of(m, kit)[0].clone();
    assert_eq!((now.id, now.start, now.end), (clip.id, 0, 4 * BAR));
    let mut want = expected(p, BAR);
    want.retain(|w| (w.0, w.1) != (there.0, there.1));
    want.push(there);
    want.sort();
    assert_eq!(notes_of(m, &now), want, "the note there stays, once");
    assert_eq!(selected(m) as usize, p.notes.len() - 1, "the notes written");
    assert_eq!(m.view().arrange.piano_roll_clip, Some(clip.id));
    // The play line goes to the end of the pattern.
    assert!(ops(&effects).contains(&EngineOp::Locate { tick: 2 * BAR }));
    assert_eq!(m.view().transport.position, 2 * BAR);
    let rows = m.history_rows(1, 100);
    let row = rows.last().unwrap();
    assert_eq!(
        (&row.name, &row.place),
        (&StepName::PlacePattern, &Some(StepPlace::PianoRoll))
    );

    // The same again there: nothing is new, so nothing.
    put(m, shown(m), &p.id, BAR);
    assert_eq!(steps(m), n + 1);

    // One undo.
    cmd(m, Command::Song(SongCommand::Undo));
    assert_eq!(notes_of(m, &clips_of(m, kit)[0]), [there]);
    cmd(m, Command::Song(SongCommand::Redo));
    assert_eq!(notes_of(m, &clips_of(m, kit)[0]), want);
}

#[test]
fn on_the_track_with_no_clip_shown_the_clip_made_is_chosen_and_shown() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    let p = patterns::find("tomFill").unwrap();
    put(m, None, &p.id, BAR);
    assert_eq!(steps(m), 2, "the track and the pattern");
    let clips = clips_of(m, kit);
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].start, BAR);
    assert_eq!(notes_of(m, &clips[0]), expected(p, BAR));
    let view = m.view();
    assert_eq!(view.arrange.selected_clips, [clips[0].id]);
    assert_eq!(view.arrange.piano_roll_clip, Some(clips[0].id));
    assert_eq!(view.piano_roll.take, Some(clips[0].take_id));
    assert_eq!(view.transport.position, 2 * BAR);
}

#[test]
fn the_clip_grows_by_bars_and_nothing_goes_from_where_the_next_clip_is_hit() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    cmd(
        m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: kit,
            tick: 0,
        }),
    );
    cmd(
        m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: kit,
            tick: 6 * BAR + Q,
        }),
    );
    let clips = clips_of(m, kit);
    assert_eq!((clips[0].end, clips[1].start), (4 * BAR, 6 * BAR));
    cmd(
        m,
        Command::Arrange(ArrangeCommand::SelectClip {
            clip: Some(clips[0].id),
        }),
    );
    // Right after the clip: it grows by a bar.
    let one = long(1);
    put(m, shown(m), &one.id, 4 * BAR);
    let now = clips_of(m, kit)[0].clone();
    assert_eq!((now.id, now.end), (clips[0].id, 5 * BAR));
    assert_eq!(notes_of(m, &now), expected(one, 4 * BAR));

    // Four bars from bar 6: only what fits before the next clip.
    let n = steps(m);
    let four = long(4);
    put(m, shown(m), &four.id, 5 * BAR);
    assert_eq!(steps(m), n + 1);
    let now = clips_of(m, kit)[0].clone();
    assert_eq!(now.end, 6 * BAR);
    let all = expected(four, 5 * BAR);
    let cut = (all.iter())
        .filter(|w| w.0 + w.2 > 6 * BAR)
        .map(|w| w.0)
        .min()
        .unwrap();
    let want: Vec<_> = all.into_iter().filter(|w| w.0 < cut).collect();
    assert!(!want.is_empty());
    let placed: Vec<_> = (notes_of(m, &now).into_iter())
        .filter(|w| w.0 >= 5 * BAR)
        .collect();
    assert_eq!(placed, want);
    assert_eq!(clips_of(m, kit)[1].start, 6 * BAR);
    assert_eq!(m.view().transport.position, 9 * BAR);
}

#[test]
fn only_where_every_bar_it_covers_is_four_four() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    cmd(
        m,
        Command::Timeline(TimelineCommand::AddMeterChange {
            bar: 2,
            num: 3,
            den: 4,
        }),
    );
    let n = steps(m);
    let two = long(2);
    // Bars 2 and 3: the second is 3/4.
    put(m, None, &two.id, BAR);
    assert_eq!(status(m), Some(StatusMessage::PatternNeedsFourFour));
    assert_eq!(steps(m), n);
    assert!(clips_of(m, kit).is_empty());
    put(m, None, "eightBeat", 2 * BAR);
    assert_eq!(status(m), Some(StatusMessage::PatternNeedsFourFour));
    assert_eq!(steps(m), n);
    // Bars 1 and 2.
    put(m, None, &two.id, 0);
    assert_eq!(notice(m), None);
    assert_eq!(steps(m), n + 1);
    assert_eq!(notes_of(m, &clips_of(m, kit)[0]), expected(two, 0));
}

#[test]
fn nothing_off_the_drum_rows_while_counting_in_or_for_an_old_take() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    let piano = m.view().song.tracks[0].id;
    select(m, piano);
    let n = steps(m);
    put(m, None, "eightBeat", 0);
    assert_eq!(steps(m), n, "the piano has no drum rows");
    assert!(clips_of(m, piano).is_empty());
    select(m, kit);
    put(m, None, "nope", 0);
    assert_eq!(steps(m), n);
    cmd(
        m,
        Command::Arrange(ArrangeCommand::CreateClip {
            track: kit,
            tick: 0,
        }),
    );
    let take = shown(m).unwrap();
    let n = steps(m);
    put(m, Some(take + 1000), "eightBeat", 0);
    assert_eq!(steps(m), n);
    cmd(
        m,
        Command::Transport(TransportCommand::SetCountIn { bars: 1 }),
    );
    cmd(m, Command::Transport(TransportCommand::Record));
    assert_eq!(m.view().transport.state, TransportState::CountIn);
    put(m, Some(take), "eightBeat", 0);
    assert_eq!(steps(m), n);
    assert_eq!(notice(m), None);
}

#[test]
fn on_an_sf2_kit_the_keys_it_does_not_have_are_left_out_and_counted() {
    let mut m = ready().with_sf2(vec![tiny()]);
    let m = &mut m;
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(sf2(128, 0)),
        }),
    );
    cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
    cmd(
        m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Shelf }),
    );
    let view = m.view();
    let kit = view.song.tracks[1].id;
    assert_eq!(view.song.play_target, Some(kit));
    let has: BTreeSet<u8> = view.song.tracks[1]
        .drum_keys
        .clone()
        .unwrap()
        .into_iter()
        .collect();
    // A pattern with keys the kit has and keys it does not.
    let p = (patterns::all().iter())
        .find(|p| {
            let keys: BTreeSet<u8> = p.notes.iter().map(|h| h.piece.note()).collect();
            !keys.is_disjoint(&has) && !keys.is_subset(&has)
        })
        .unwrap();
    let n = steps(m);
    put(m, None, &p.id, 0);
    let all = expected(p, 0);
    let missing = all.iter().filter(|w| !has.contains(&w.1)).count() as u32;
    assert_eq!(
        status(m),
        Some(StatusMessage::PatternKeysMissing { count: missing })
    );
    assert_eq!(steps(m), n + 1);
    let want: Vec<_> = all.into_iter().filter(|w| has.contains(&w.1)).collect();
    assert_eq!(notes_of(m, &clips_of(m, kit)[0]), want);
    assert_eq!(m.view().transport.position, p.ticks());

    // ▶ plays the kit itself, once its samples are read.
    m.set_now(1_000_000, None);
    let effects = cmd(
        m,
        Command::Notes(NotesCommand::PlayPattern {
            id: p.id.clone(),
            track: Some(kit),
        }),
    );
    let played = |effects: &[Effect]| {
        ops(effects).into_iter().find_map(|op| match op {
            EngineOp::PlayPattern { instrument, .. } => Some(instrument),
            _ => None,
        })
    };
    let kit_sound = match played(&effects) {
        Some(sound) => sound,
        None => {
            let sample = m.view().piano_roll.pattern_sample.unwrap();
            assert_eq!((&sample.id, sample.playing), (&p.id, None));
            let key = meloet_soundfiles::sf2store::Sf2Key {
                file: crate::state::added_tests::TINY.into(),
                bank: 128,
                program: 0,
            };
            played(&m.handle(Input::Sf2Loaded(key))).expect("it plays once read")
        }
    };
    assert!(matches!(kit_sound, InstrumentRef::Sf2(s) if s.bank == 128));
}

#[test]
fn on_a_plugin_only_the_keys_it_names_and_with_none_of_them_nothing() {
    let mut r = Rig {
        m: rigged().with_sounds(vec![B::StudioKit]),
        host: FakeHost::default(),
    };
    let (ticket, track, _) = r.surge();
    cmd(
        &mut r.m,
        Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Shelf }),
    );
    let name = |key: u8| KeyName {
        key,
        name: format!("Key {key}"),
    };
    let named = |r: &mut Rig, keys: &[u8]| {
        r.said(
            ticket,
            PluginSaid::KeyNames(Some(keys.iter().map(|&k| name(k)).collect())),
        );
    };
    let p = patterns::find("eightBeat").unwrap();
    let n = r.undo_count();
    // Before it names its keys it is no kit.
    put(&mut r.m, None, &p.id, 0);
    assert_eq!(r.undo_count(), n);

    let has = [DrumPiece::Kick.note(), DrumPiece::Snare.note()];
    named(&mut r, &has);
    assert!(r.m.view().song.tracks[0].key_names.is_some());
    put(&mut r.m, None, &p.id, 0);
    let all = expected(p, 0);
    let missing = all.iter().filter(|w| !has.contains(&w.1)).count() as u32;
    assert!(missing > 0);
    assert_eq!(
        status(&r.m),
        Some(StatusMessage::PatternKeysMissing { count: missing })
    );
    assert_eq!(r.undo_count(), n + 1);
    let want: Vec<_> = all.into_iter().filter(|w| has.contains(&w.1)).collect();
    assert_eq!(notes_of(&r.m, &clips_of(&r.m, track)[0]), want);

    // It names none of the pattern's keys: nothing is written, and that is said.
    named(&mut r, &[60]);
    let take = shown(&r.m);
    put(&mut r.m, take, &p.id, BAR);
    assert_eq!(
        status(&r.m),
        Some(StatusMessage::PatternKeysMissing {
            count: p.notes.len() as u32
        })
    );
    assert_eq!(r.undo_count(), n + 1);
    assert_eq!(r.m.view().transport.position, BAR);

    // ▶ on a plugin plays the studio kit.
    let effects = cmd(
        &mut r.m,
        Command::Notes(NotesCommand::PlayPattern {
            id: p.id.clone(),
            track: Some(track),
        }),
    );
    let effects = match ops(&effects)
        .iter()
        .any(|op| matches!(op, EngineOp::PlayPattern { .. }))
    {
        true => effects,
        false => r.go(Input::SoundLoaded(B::StudioKit)),
    };
    assert!(ops(&effects).iter().any(|op| matches!(
        op,
        EngineOp::PlayPattern {
            instrument: InstrumentRef::Builtin(B::StudioKit),
            ..
        }
    )));
}

#[test]
fn the_pattern_is_heard_once_at_the_song_tempo_with_the_kit_of_the_track() {
    let mut m = ready().with_sounds(vec![B::GrandPiano, B::StudioKit, B::ElectroKit]);
    let m = &mut m;
    let electro = add(m, AiInstrument::Builtin(B::ElectroKit));
    m.handle(Input::SoundLoaded(B::ElectroKit));
    let piano = m.view().song.tracks[0].id;
    cmd(
        m,
        Command::Timeline(TimelineCommand::SetTempo { bpm: 60.0 }),
    );
    m.set_now(1_000_000, None);
    let played = |effects: &[Effect]| {
        ops(effects).into_iter().find_map(|op| match op {
            EngineOp::PlayPattern { instrument, hits } => Some((instrument, hits)),
            _ => None,
        })
    };
    let play = |m: &mut Model, id: &str, track: Option<u32>| {
        cmd(
            m,
            Command::Notes(NotesCommand::PlayPattern {
                id: id.into(),
                track,
            }),
        )
    };
    // The piano is no kit: the studio kit, read first.
    assert!(played(&play(m, "eightBeat", Some(piano))).is_none());
    let waiting = m.view().piano_roll.pattern_sample.unwrap();
    assert_eq!((&waiting.id[..], waiting.playing), ("eightBeat", None));
    let (kit, hits) = played(&m.handle(Input::SoundLoaded(B::StudioKit))).unwrap();
    assert_eq!(kit, InstrumentRef::Builtin(B::StudioKit));
    let p = patterns::find("eightBeat").unwrap();
    assert_eq!(hits.len(), p.notes.len());
    // At 60 a quarter is a second.
    let snare = p
        .notes
        .iter()
        .find(|h| h.piece == DrumPiece::Snare)
        .unwrap();
    let heard = hits.iter().find(|h| h.2 == 38).unwrap();
    let s = |ticks: u64| ticks as f64 / Q as f64;
    assert!((heard.0 - s(snare.at)).abs() < 1e-9);
    assert!((heard.1 - s(snare.length)).abs() < 1e-9);
    assert_eq!(heard.3, snare.velocity);

    let view = m.view();
    let sample = view.piano_roll.pattern_sample.unwrap();
    assert_eq!(sample.id, "eightBeat");
    let playing = sample.playing.unwrap();
    assert_eq!(playing.length_us, 4_000_000);
    assert_eq!(view.shelf.sound_sample, None);
    assert!(
        !matches!(status(m), Some(StatusMessage::SamplePlaying { .. })),
        "no status of a sound's sample"
    );
    // The shelf is closed, and that does not stop it.
    assert!(ops(&m.handle(Input::Tick)).is_empty());
    assert!(m.view().piano_roll.pattern_sample.is_some());

    // It ends by itself after the bar and the tail.
    m.set_now(playing.started_us + 5_999_000, None);
    assert!(ops(&m.handle(Input::Tick)).is_empty());
    m.set_now(playing.started_us + 6_000_000, None);
    assert_eq!(ops(&m.handle(Input::Tick)), [EngineOp::StopSample]);
    assert_eq!(m.view().piano_roll.pattern_sample, None);

    // With the kit of a drum track; StopSample stops it.
    let (kit, _) = played(&play(m, "shuffle", Some(electro))).unwrap();
    assert_eq!(kit, InstrumentRef::Builtin(B::ElectroKit));
    assert_eq!(
        ops(&cmd(m, Command::Shelf(ShelfCommand::StopSample))),
        [EngineOp::StopSample]
    );
    assert_eq!(m.view().piano_roll.pattern_sample, None);
    // An old id: nothing.
    assert!(ops(&play(m, "nope", Some(electro))).is_empty());
    assert_eq!(m.view().piano_roll.pattern_sample, None);

    // With the shelf open, a sound's ▶ in place of the pattern: one sample at a time.
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    play(m, "shuffle", Some(electro));
    assert!(m.view().piano_roll.pattern_sample.is_some());
    cmd(
        m,
        Command::Shelf(ShelfCommand::PlaySample {
            instrument: meloet_protocol::InstrumentKind::ElectroKit,
        }),
    );
    assert_eq!(m.view().piano_roll.pattern_sample, None);
    assert!(m.view().shelf.sound_sample.is_some());
    // Closing the shelf stops the sound's sample.
    assert_eq!(
        ops(&cmd(
            m,
            Command::Workspace(WorkspaceCommand::ToggleBand { band: Band::Shelf })
        )),
        [EngineOp::StopSample]
    );
}

#[test]
fn a_pattern_a_frozen_track_refuses_leaves_the_play_line() {
    let (mut m, kit) = kit_song();
    let m = &mut m;
    let p = patterns::find("tomFill").unwrap();
    put(m, None, &p.id, 0);
    cmd(
        m,
        Command::Tracks(TracksCommand::SetFrozen {
            track: kit,
            on: true,
        }),
    );
    cmd(m, Command::Transport(TransportCommand::Locate { tick: 0 }));
    let before = (steps(m), notes_of(m, &clips_of(m, kit)[0]));
    put(m, shown(m), &p.id, 2 * BAR);
    assert_eq!((steps(m), notes_of(m, &clips_of(m, kit)[0])), before);
    assert_eq!(m.view().transport.position, 0);
    assert!(matches!(status(m), Some(StatusMessage::FrozenTrack { .. })));
}
