//! The clash map through the rules: what is rendered, the percent, the map, and
//! the fixes as one step each.

use std::sync::Arc;

use meloet_analysis::hearing::clash::{ClashCell, ClashFound, PartnerBand, PartnerFound};
use meloet_model::effects::{EffectKind as ModelEffect, dynamic_eq, eq4};
use meloet_model::{Doc, InstrumentRef, Language, Note, Song, TICKS_PER_QUARTER, TrackId, edit};
use meloet_protocol::{
    CLASH_ABSENT, CLASH_CUT_DB, CLASH_DUCK_DB, CLASH_NOBODY, ClashFix, ClashState, Command,
    EffectKind, EffectsCommand, ExportCommand, InsertRef, MixerCommand, SelectedParams,
    ShelfCommand, ShelfMode, SongCommand, StatusMessage, StepName, StripRef, TracksCommand,
};

use super::CLASH_JOBS;
use crate::exporting::{ExportAsk, ExportJob, ExportNews};
use crate::play::tests::{cmd, ready, status};
use crate::state::{Effect, Input, Model};

const BAR: u64 = 4 * TICKS_PER_QUARTER;

/// A clip of one long note from `start` to `end`.
fn played(doc: &Doc, track: TrackId, start: u64, end: u64) -> Doc {
    let take = edit::NewTake {
        origin: start,
        length: end - start,
        notes: vec![Note {
            start: 0,
            length: end - start,
            key: 60,
            velocity: 100,
            from: None,
            made: meloet_model::Made::Person,
        }],
        controls: Vec::new(),
    };
    edit::add_recording(doc, track, vec![take], 0)
        .unwrap()
        .0
        .doc
}

struct Tracks {
    a: TrackId,
    b: TrackId,
    muted: TrackId,
    later: TrackId,
}

/// A (bars 1-4), B (bars 3-6), a muted track with A, and one after it (bars 9-10).
fn song() -> (Model, Tracks) {
    let mut m = ready();
    let mut song = Song::new_default();
    let mut doc = song.doc.clone();
    let a = doc.tracks[0].id;
    doc = played(&doc, a, 0, 4 * BAR);
    let add = |doc: &mut Doc, start: u64, end: u64| {
        let (e, id) = edit::add_track(doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
        *doc = played(&e.doc, id, start, end);
        id
    };
    let b = add(&mut doc, 2 * BAR, 6 * BAR);
    let muted = add(&mut doc, 0, 4 * BAR);
    let later = add(&mut doc, 8 * BAR, 10 * BAR);
    doc = edit::toggle_mute(&doc, muted).unwrap().doc;
    song.doc = doc;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    (m, Tracks { a, b, muted, later })
}

fn jobs(effects: &[Effect]) -> Vec<ExportJob> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Render(job)) => Some(ExportJob::clone(job)),
            _ => None,
        })
        .collect()
}

fn dropped(effects: &[Effect]) -> Vec<u64> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::Export(ExportAsk::Drop { job }) => Some(*job),
            _ => None,
        })
        .collect()
}

fn steps(m: &Model) -> u32 {
    m.view().song.undo_count
}

fn last_step(m: &Model) -> StepName {
    let n = steps(m);
    m.history_rows(n, n).remove(0).name
}

/// The map of the song, as if B covered half of A in the low-mid band in the third bar.
fn found() -> ClashFound {
    let mut cells = vec![ClashCell::default(); 4 * 4];
    cells[2 * 4 + 1] = ClashCell {
        amount: Some(0.5),
        first: Some(0),
        second: None,
    };
    cells[4 + 1] = ClashCell {
        amount: Some(0.0),
        first: None,
        second: None,
    };
    let band = |amount: Option<f64>, hz: f64| PartnerBand {
        amount,
        hz,
        level_db: Some(-20.0),
        duck: false,
    };
    ClashFound {
        slices: 4,
        cells,
        partners: vec![PartnerFound {
            bands: [
                band(None, 125.9),
                band(Some(0.25), 251.2),
                band(Some(0.0), 1000.0),
                band(None, 3981.1),
            ],
        }],
    }
}

fn measured(m: &mut Model, job: u64, clash: Option<ClashFound>) {
    m.handle(Input::Export(ExportNews::Measured {
        job,
        passes: Vec::new(),
        analysis: None,
        captured: None,
        clash: clash.map(Box::new),
    }));
}

/// The song with A's map measured.
fn ready_map() -> (Model, Tracks) {
    let (mut m, t) = song();
    let job = jobs(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    ))[0]
        .id;
    measured(&mut m, job, Some(found()));
    (m, t)
}

#[test]
fn the_chosen_track_and_those_that_sound_with_it_are_rendered_alone() {
    let (mut m, t) = song();
    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    );
    let jobs = jobs(&effects);
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert!((CLASH_JOBS..crate::state::LEVEL_JOBS).contains(&job.id));
    // Not the muted track, nor the one that never sounds with it.
    let measure = job.measure.as_ref().unwrap();
    assert_eq!(measure.alone, [t.a, t.b]);
    assert!(measure.ignore_mute);
    assert_eq!(measure.bands, Some(crate::ai::AiBandLayout::Octave));
    let ids: Vec<TrackId> = job.doc.tracks.iter().map(|t| t.id).collect();
    assert_eq!(ids, [t.a, t.b]);
    assert!(job.doc.track(t.muted).is_none() && job.doc.track(t.later).is_none());
    // The bars of A's clip, a slice each.
    assert_eq!((job.span.start(), job.span.end()), (0, 4 * BAR));
    let clash = measure.clash.as_ref().unwrap();
    assert_eq!(clash.chosen, 0);
    // 96 a minute at 48 kHz: a bar is 2.5 s.
    assert_eq!(clash.cuts, [120_000, 240_000, 360_000]);
    let view = m.view().clash.unwrap();
    assert_eq!(view.track, t.a.0);
    assert_eq!(view.state, ClashState::Measuring { percent: 0 });
    assert!(view.edges.is_empty() && view.partners.is_empty());

    m.handle(Input::Export(ExportNews::Counted {
        job: job.id,
        percent: 40,
        peak_db: None,
        over: 0,
        length_s: 8,
        remaining_s: None,
        lufs: None,
        true_peak_db: None,
        done: false,
    }));
    assert_eq!(
        m.view().clash.unwrap().state,
        ClashState::Measuring { percent: 40 }
    );
    let before = steps(&m);
    measured(&mut m, job.id, Some(found()));
    let view = m.view().clash.unwrap();
    assert_eq!(view.state, ClashState::Ready);
    assert_eq!(view.edges, [0, BAR, 2 * BAR, 3 * BAR, 4 * BAR]);
    assert_eq!(view.amounts.len(), 16);
    assert_eq!(view.amounts[2 * 4 + 1], 50);
    assert_eq!(view.amounts[4 + 1], 0);
    assert_eq!(view.amounts[0], CLASH_ABSENT);
    assert_eq!(view.firsts[2 * 4 + 1], 0);
    assert_eq!(view.firsts[4 + 1], CLASH_NOBODY);
    assert_eq!(view.seconds[2 * 4 + 1], CLASH_NOBODY);
    assert_eq!(view.partners.len(), 1);
    let p = &view.partners[0];
    assert_eq!(p.track, t.b.0);
    assert_eq!(p.amounts, [CLASH_ABSENT, 25, 0, CLASH_ABSENT]);
    assert!((p.hz[1] - 251.2).abs() < 0.01);
    assert!(!view.stale && view.left_out == 0);
    // Measuring changes nothing in the song.
    assert_eq!(steps(&m), before);
}

#[test]
fn a_failed_rendering_says_so_and_a_track_alone_has_nothing() {
    let (mut m, t) = song();
    let job = jobs(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    ))[0]
        .id;
    m.handle(Input::Export(ExportNews::Failed {
        job,
        reason: meloet_protocol::ExportFailure::CannotWrite,
    }));
    assert_eq!(m.view().clash.unwrap().state, ClashState::Failed);
    // A map that does not fit what was asked counts as failed too.
    let job = jobs(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    ))[0]
        .id;
    measured(&mut m, job, None);
    assert_eq!(m.view().clash.unwrap().state, ClashState::Failed);

    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.later.0 }),
    );
    assert!(jobs(&effects).is_empty());
    let view = m.view().clash.unwrap();
    assert_eq!((view.track, view.state), (t.later.0, ClashState::Nothing));
}

#[test]
fn closing_or_asking_again_gives_the_job_up() {
    let (mut m, t) = song();
    let first = jobs(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    ))[0]
        .id;
    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.b.0 }),
    );
    assert_eq!(dropped(&effects), [first]);
    let second = jobs(&effects)[0].id;
    assert_ne!(first, second);
    // The news of the job given up is not taken for the new one.
    measured(&mut m, first, Some(found()));
    assert_eq!(
        m.view().clash.unwrap().state,
        ClashState::Measuring { percent: 0 }
    );
    let effects = cmd(&mut m, Command::Mixer(MixerCommand::CloseClash));
    assert_eq!(dropped(&effects), [second]);
    assert_eq!(m.view().clash, None);
    // A ready map has no job to give up.
    let (mut m, _) = ready_map();
    assert!(dropped(&cmd(&mut m, Command::Mixer(MixerCommand::CloseClash))).is_empty());
    assert_eq!(m.view().clash, None);
}

#[test]
fn the_map_says_when_the_song_changed_and_goes_with_the_song_or_the_track() {
    let (mut m, t) = ready_map();
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::ToggleMute { track: t.b.0 }),
    );
    assert!(m.view().clash.unwrap().stale);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(!m.view().clash.unwrap().stale);
    cmd(
        &mut m,
        Command::Tracks(TracksCommand::DeleteTrack { track: t.a.0 }),
    );
    assert_eq!(m.view().clash, None);
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(m.view().clash.is_some());
    cmd(&mut m, Command::Song(SongCommand::NewSong));
    assert_eq!(m.view().clash, None);
}

#[test]
fn not_while_the_export_renders() {
    let (mut m, t) = song();
    cmd(&mut m, Command::Export(ExportCommand::OpenExport));
    let effects = cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    );
    assert!(jobs(&effects).is_empty());
    // The open dialog is what the status line says over it.
    assert_eq!(m.notice, Some(StatusMessage::BounceBusy));
    assert_eq!(m.view().clash, None);
}

fn insert_of(m: &Model, track: TrackId, slot: usize) -> Option<meloet_model::mixer::Insert> {
    m.play().song().doc.track(track)?.channel.inserts[slot].clone()
}

#[test]
fn a_cut_puts_an_eq_with_the_band_or_a_band_in_the_eq_there_is() {
    let (mut m, t) = ready_map();
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::FixClash {
            partner: t.b.0,
            band: 1,
            fix: ClashFix::Cut,
        }),
    );
    assert_eq!(steps(&m), before + 1);
    assert_eq!(last_step(&m), StepName::AddEffect);
    let eq = insert_of(&m, t.b, 0).unwrap();
    assert_eq!(eq.kind(), Some(ModelEffect::Eq4));
    let rows = eq4::band(4).unwrap();
    assert!((eq.value(rows.freq).unwrap() - 251.2).abs() < 0.1);
    assert_eq!(eq.value(rows.gain), Some(CLASH_CUT_DB));
    assert_eq!(eq.value(rows.on.unwrap()), Some(1.0));
    // The EQ is shown, its new band chosen.
    match m.view().params.selected {
        Some(SelectedParams::Builtin(sel)) => {
            assert_eq!(sel.insert.slot, 0);
            assert_eq!(sel.row, Some(rows.freq));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        status(&m),
        Some(StatusMessage::ClashFixed {
            track: m.play().song().doc.track(t.b).unwrap().name.clone(),
            fix: ClashFix::Cut,
            hz: 251,
        })
    );
    // Again: a band of the same EQ.
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::FixClash {
            partner: t.b.0,
            band: 2,
            fix: ClashFix::Cut,
        }),
    );
    assert_eq!(steps(&m), before + 2);
    assert_eq!(last_step(&m), StepName::AddEqBand { band: 5 });
    assert!(insert_of(&m, t.b, 1).is_none());
    let eq = insert_of(&m, t.b, 0).unwrap();
    assert_eq!(eq.value(eq4::band(5).unwrap().freq), Some(1000.0));
    // One undo takes each away.
    cmd(&mut m, Command::Song(SongCommand::Undo));
    cmd(&mut m, Command::Song(SongCommand::Undo));
    assert!(insert_of(&m, t.b, 0).is_none());
}

#[test]
fn a_duck_listens_to_the_chosen_track() {
    let (mut m, t) = ready_map();
    let before = steps(&m);
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::FixClash {
            partner: t.b.0,
            band: 1,
            fix: ClashFix::Duck,
        }),
    );
    assert_eq!(steps(&m), before + 1);
    assert_eq!(last_step(&m), StepName::AddEffect);
    let duck = insert_of(&m, t.b, 0).unwrap();
    assert_eq!(duck.kind(), Some(ModelEffect::DynamicEq));
    assert_eq!(duck.key, Some(t.a));
    let low = |p| duck.value(dynamic_eq::of(0, p)).unwrap();
    assert!((low(dynamic_eq::FREQUENCY) - 251.2).abs() < 0.1);
    assert_eq!(low(dynamic_eq::GAIN), CLASH_DUCK_DB);
    // 10 dB under the chosen track's level as the bell hears it (3 dB over its mean square).
    assert_eq!(low(dynamic_eq::THRESHOLD), -27.0);
    // The other bells are left alone.
    assert_eq!(duck.value(dynamic_eq::of(1, dynamic_eq::GAIN)), Some(0.0));
    assert_eq!(
        status(&m),
        Some(StatusMessage::ClashFixed {
            track: m.play().song().doc.track(t.b).unwrap().name.clone(),
            fix: ClashFix::Duck,
            hz: 251,
        })
    );
}

/// Puts `effect` into an empty slot by the shelf, as the person does.
fn add(m: &mut Model, track: TrackId, slot: u8, effect: EffectKind) {
    let strip = StripRef::Track { id: track.0 };
    cmd(
        m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::InsertEffect { strip, slot },
        }),
    );
    let effect = Some(effect);
    cmd(
        m,
        Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }),
    );
    cmd(m, Command::Shelf(ShelfCommand::ShelfConfirm));
}

#[test]
fn a_duck_that_would_go_round_or_no_room_is_said_and_nothing_changes() {
    let (mut m, t) = ready_map();
    // A listens to B already: B cannot listen to A.
    add(&mut m, t.a, 0, EffectKind::Compressor);
    let insert = InsertRef {
        strip: StripRef::Track { id: t.a.0 },
        slot: 0,
    };
    let source = Some(t.b.0);
    cmd(
        &mut m,
        Command::Effects(EffectsCommand::SetKey { insert, source }),
    );
    assert_eq!(insert_of(&m, t.a, 0).unwrap().key, Some(t.b));
    let before = steps(&m);
    let fix = |fix| {
        Command::Mixer(MixerCommand::FixClash {
            partner: t.b.0,
            band: 1,
            fix,
        })
    };
    cmd(&mut m, fix(ClashFix::Duck));
    assert_eq!(steps(&m), before);
    let name = m.play().song().doc.track(t.b).unwrap().name.clone();
    assert_eq!(
        status(&m),
        Some(StatusMessage::ClashCannotDuck {
            track: name.clone()
        })
    );
    // Every slot of B taken by something that is not an EQ.
    for slot in 0..4 {
        add(&mut m, t.b, slot, EffectKind::Delay);
    }
    assert!((0..4).all(|slot| insert_of(&m, t.b, slot).is_some()));
    let before = steps(&m);
    cmd(&mut m, fix(ClashFix::Cut));
    assert_eq!(steps(&m), before);
    assert_eq!(status(&m), Some(StatusMessage::ClashNoSlot { track: name }));
}

#[test]
fn a_fix_needs_a_ready_map_and_a_track_it_compared() {
    let (mut m, t) = song();
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: t.a.0 }),
    );
    let fix = |partner: TrackId| {
        Command::Mixer(MixerCommand::FixClash {
            partner: partner.0,
            band: 1,
            fix: ClashFix::Cut,
        })
    };
    cmd(&mut m, fix(t.b));
    assert_eq!(steps(&m), 0);
    let (mut m, t) = ready_map();
    let before = steps(&m);
    cmd(&mut m, fix(t.muted));
    cmd(
        &mut m,
        Command::Mixer(MixerCommand::FixClash {
            partner: t.b.0,
            band: 4,
            fix: ClashFix::Cut,
        }),
    );
    assert_eq!(steps(&m), before);
}

#[test]
fn many_tracks_are_cut_to_those_that_sound_with_it_the_longest() {
    let mut m = ready();
    let mut song = Song::new_default();
    let mut doc = song.doc.clone();
    let a = doc.tracks[0].id;
    doc = played(&doc, a, 0, 8 * BAR);
    let mut others = Vec::new();
    for i in 0..34u64 {
        let (e, id) = edit::add_track(&doc, None, InstrumentRef::SINE, Language::Ja).unwrap();
        // The first three sound with A for one bar, the others for two.
        let bars = if i < 3 { 1 } else { 2 };
        doc = played(&e.doc, id, 0, bars * BAR);
        others.push(id);
    }
    song.doc = doc;
    m.play_mut().replace_song(song, false, &mut Vec::new());
    let job = jobs(&cmd(
        &mut m,
        Command::Mixer(MixerCommand::ShowClash { track: a.0 }),
    ))
    .remove(0);
    let alone = &job.measure.as_ref().unwrap().alone;
    assert_eq!(alone.len(), 32);
    assert_eq!(alone[0], a);
    assert_eq!(alone[1..], others[3..]);
    assert_eq!(m.view().clash.unwrap().left_out, 3);
    assert!(Arc::ptr_eq(
        &job.doc.tracks[0],
        &m.play().song().doc.tracks[0]
    ));
}
