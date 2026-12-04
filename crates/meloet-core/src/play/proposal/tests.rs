//! A batch kept as a proposal leaves the song and its history as they were;
//! the engine hears the parts asked for and the song again afterwards; taking parts is one
//! step that makes what was heard; a proposal is usable only on the song it was made from.

use std::collections::BTreeMap;

use meloet_model::proposal::{PartKey, PartKind, PartOf};
use meloet_model::{Doc, Gain, Note, StripId, TrackId};
use meloet_protocol::{
    AiCommand, Command, EffectKind, EffectsCommand, MixLevelState, MixerCommand, ProposalPartKind,
    ProposalsView, ShelfCommand, ShelfMode, SongCommand, StepName, StripRef, TransportCommand,
    WorkspaceCommand,
};
use meloet_protocol::{AutoTarget, AutomationCommand, InsertRef, LaneHome, SendBus};

use crate::ai::rule::testing::{add_marker, set_tempo, write_track as write};
use crate::ai::{AiAnswer, AiAsk, AiRefusal, ProposalEnd};
use crate::feed::EngineOp;
use crate::instruments;
use crate::play::listen::Listening;
use crate::play::mix::tests::three_tracks;
use crate::play::seats::tests::FakeEngine;
use crate::play::tests::ready;
use crate::state::{Effect, Input, Model};

const T1: StripRef = StripRef::Track { id: 1 };
const BAR: u64 = 4 * 1920;

/// What the engine was told last of what plays.
#[derive(Debug, Default, Clone, PartialEq)]
struct Told {
    notes: BTreeMap<usize, String>,
    lanes: BTreeMap<usize, String>,
    timeline: String,
}

impl Told {
    fn take(&mut self, effects: &[Effect]) {
        for e in effects {
            match e {
                Effect::Engine(EngineOp::Sequence { track, events }) => {
                    self.notes.insert(*track, format!("{events:?}"));
                }
                Effect::Engine(EngineOp::Automation { seat, lanes }) => {
                    self.lanes.insert(*seat, format!("{lanes:?}"));
                }
                Effect::Engine(EngineOp::Timeline { timeline }) => {
                    self.timeline = format!("{timeline:?}");
                }
                _ => {}
            }
        }
    }
}

struct Rig {
    m: Model,
    engine: FakeEngine,
    told: Told,
    batch: u64,
}

impl Rig {
    fn go(&mut self, input: Input) -> Vec<Effect> {
        let ctx = format!("{input:?}");
        let effects = self.m.handle(input);
        self.engine.take(&effects);
        // While what plays of a proposal is told in place of the song, only the mixer is
        // the song's (with what is laid over it).
        if self.m.play().hears_proposal() {
            self.engine.check_mixer(&self.m, &ctx);
        } else {
            self.engine.check(&self.m, &ctx);
        }
        self.told.take(&effects);
        effects
    }

    fn cmd(&mut self, command: impl Into<Command>) -> Vec<Effect> {
        self.go(Input::Command(command.into()))
    }

    fn ask(&mut self, ask: AiAsk) -> AiAnswer {
        self.go(Input::Ai(ask));
        self.m.take_ai_answer().expect("an answer")
    }

    /// A batch of `asks`, closed with `close`.
    fn batch(&mut self, asks: Vec<AiAsk>, close: fn(u64) -> AiAsk) -> AiAnswer {
        self.batch += 1;
        let batch = self.batch;
        assert!(matches!(
            self.ask(AiAsk::Begin { batch }),
            AiAnswer::Done(_)
        ));
        for ask in asks {
            let ask = Box::new(ask);
            let answer = self.ask(AiAsk::InBatch { batch, ask });
            assert!(matches!(answer, AiAnswer::Done(_)), "{answer:?}");
        }
        self.ask(close(batch))
    }

    /// The same as a proposal; its id.
    fn propose(&mut self, asks: Vec<AiAsk>) -> u32 {
        match self.batch(asks, |batch| AiAsk::Propose { batch }) {
            AiAnswer::Done(done) => done.ticket.expect("the proposal's id") as u32,
            other => panic!("{other:?}"),
        }
    }

    /// The song, but for the next id to give out: a batch taken back does not give the
    /// ids it used out again.
    fn doc(&self) -> Doc {
        Doc {
            next_id: 0,
            ..self.m.play().song().doc.clone()
        }
    }

    fn proposals(&self) -> Option<ProposalsView> {
        self.m.view().workspace.proposals.map(|view| *view)
    }

    fn steps(&self) -> u32 {
        self.m.view().song.undo_count
    }

    /// What an engine told the song anew has of what plays. Ends what is heard.
    fn told_anew(&mut self) -> Told {
        let mut effects = Vec::new();
        self.m.play_mut().stream_opened(&mut effects);
        self.engine.take(&effects);
        let mut told = Told::default();
        told.take(&effects);
        told
    }
}

fn note(start: u64, key: u8) -> Note {
    Note {
        made: meloet_model::Made::Person,
        start,
        length: 480,
        key,
        velocity: 90,
        from: None,
    }
}

fn fader(strip: StripRef, db: f32) -> AiAsk {
    AiAsk::Screen(Command::Mixer(MixerCommand::SetGain {
        strip,
        db: Some(db),
        commit: true,
    }))
}

/// Three tracks; track 1 has two notes and a compressor (two steps).
fn rig() -> Rig {
    instruments::tests::EVERY_SOUND.set(true);
    let mut m = ready();
    let mut engine = FakeEngine::new(&mut m);
    let first = three_tracks(&mut m);
    engine.take(&first);
    let mut told = Told::default();
    told.take(&first);
    let mut r = Rig {
        m,
        engine,
        told,
        batch: 0,
    };
    assert!(matches!(
        r.ask(write(1, vec![note(0, 60), note(480, 64)])),
        AiAnswer::Done(_)
    ));
    let mode = ShelfMode::InsertEffect { strip: T1, slot: 0 };
    r.cmd(Command::Shelf(ShelfCommand::OpenShelf { mode }));
    let effect = Some(EffectKind::Compressor);
    r.cmd(Command::Shelf(ShelfCommand::ShelfSelectEffect { effect }));
    r.cmd(Command::Shelf(ShelfCommand::ShelfConfirm));
    assert_eq!(r.steps(), 2);
    // Everything of what plays, as a stream that opens is told it.
    let mut effects = Vec::new();
    r.m.play_mut().stream_opened(&mut effects);
    r.told.take(&effects);
    r
}

/// Notes on tracks 1 and 2, the fader of track 1, another tempo, a marker.
fn mixed_batch() -> Vec<AiAsk> {
    vec![
        write(1, vec![note(960, 67)]),
        write(2, vec![note(0, 36), note(BAR, 38)]),
        fader(T1, -6.0),
        set_tempo(120.0),
        add_marker(BAR, "サビ"),
    ]
}

fn kinds(view: &ProposalsView, at: usize) -> Vec<(Option<StripRef>, ProposalPartKind)> {
    (view.list[at].parts.iter())
        .map(|p| (p.strip, p.kind))
        .collect()
}

#[test]
fn a_proposal_leaves_the_song_and_its_history_as_they_were() {
    let mut r = rig();
    let (song, steps, home) = (r.doc(), r.steps(), r.told.clone());
    let rows = r.m.history_rows(1, 10);
    let redo = r.m.view().song.redo_count;
    let unsaved = r.m.play().has_unsaved_changes();
    let id = r.propose(mixed_batch());
    assert_eq!(r.doc(), song);
    assert_eq!(r.steps(), steps);
    assert_eq!(r.m.history_rows(1, 10), rows);
    assert_eq!(r.m.view().song.redo_count, redo);
    assert_eq!(r.told, home, "the engine has the song");
    assert_eq!(r.m.play().has_unsaved_changes(), unsaved);

    let view = r.proposals().expect("it waits");
    assert!(!view.stale);
    assert_eq!(view.heard, None);
    assert_eq!(view.list.len(), 1);
    assert_eq!(view.list[0].id, id);
    assert_eq!(
        kinds(&view, 0),
        [
            (Some(T1), ProposalPartKind::Notes),
            (Some(T1), ProposalPartKind::Mix),
            (Some(StripRef::Track { id: 2 }), ProposalPartKind::Notes),
            (None, ProposalPartKind::Tempo),
            (None, ProposalPartKind::Markers),
        ]
    );
    let parts = &view.list[0].parts;
    assert_eq!((parts[0].added, parts[0].removed), (1, 0));
    assert_eq!(parts[2].added, 2);
    assert_eq!(
        parts.iter().map(|p| p.heard).collect::<Vec<_>>(),
        [true, true, true, true, false]
    );
}

#[test]
fn a_batch_that_changes_nothing_is_no_proposal() {
    let mut r = rig();
    let answer = r.batch(
        vec![AiAsk::Screen(Command::Mixer(MixerCommand::ToggleSolo {
            track: 1,
        }))],
        |batch| AiAsk::Propose { batch },
    );
    assert_eq!(answer, AiAnswer::Refused(AiRefusal::Unchanged));
    assert_eq!(r.proposals(), None);
}

#[test]
fn three_wait_at_most_and_each_is_made_from_the_same_song() {
    let mut r = rig();
    let song = r.doc();
    let a = r.propose(vec![fader(T1, -3.0)]);
    let b = r.propose(vec![fader(T1, -6.0)]);
    let c = r.propose(vec![write(2, vec![note(0, 40)])]);
    assert_eq!([a, b, c], [1, 2, 3]);
    let fourth = r.batch(vec![fader(T1, -9.0)], |batch| AiAsk::Propose { batch });
    assert!(matches!(fourth, AiAnswer::Refused(AiRefusal::Cannot(_))));
    assert_eq!(r.doc(), song);
    let view = r.proposals().unwrap();
    assert_eq!(
        view.list.iter().map(|p| p.id).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(!view.stale);
}

#[test]
fn the_parts_asked_for_are_heard_and_the_song_again_afterwards() {
    let mut r = rig();
    let (song, steps, home) = (r.doc(), r.steps(), r.told.clone());
    let id = r.propose(mixed_batch());

    // What a song made of those parts tells an engine.
    let made_of = |r: &Rig, picked: &[PartKey]| {
        let to = {
            let mut twin = rig();
            twin.batch(mixed_batch(), |batch| AiAsk::Commit { batch });
            twin.doc()
        };
        let mut twin = rig();
        let doc = meloet_model::proposal::take(&r.doc(), &to, picked);
        let mut effects = Vec::new();
        let song = meloet_model::Song {
            doc,
            ..twin.m.play().song().clone()
        };
        twin.m.play_mut().replace_song(song, false, &mut effects);
        twin.told_anew()
    };
    let t = |id: u32, kind| PartKey::new(PartOf::Track(TrackId(id)), kind);
    let tempo = PartKey::new(PartOf::Song, PartKind::Tempo);

    // Notes of track 2 and the tempo.
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![2, 3],
    }));
    let view = r.proposals().unwrap();
    let heard = view.heard.clone().expect("heard");
    assert_eq!((heard.id, heard.then), (id, true));
    assert_eq!(heard.parts, [2, 3]);
    assert_eq!(r.told, made_of(&r, &[t(2, PartKind::Notes), tempo]));
    assert_ne!(r.told, home);
    assert_eq!(r.doc(), song);
    assert_eq!(r.steps(), steps);
    // The mixer is the song's: the fader's part was not asked for.
    assert_eq!(r.m.play().listen_now().changes, []);

    // The fader too: laid over the song's, the song's value untouched.
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 1, 2, 3, 4],
    }));
    assert_eq!(r.proposals().unwrap().heard.unwrap().parts, [0, 1, 2, 3]);
    let s1 = StripId::Track(TrackId(1));
    assert_eq!(r.m.play().listen_now().gain(s1), Some(Gain::from_db(-6.0)));
    assert_eq!(
        r.told,
        made_of(&r, &[t(1, PartKind::Notes), t(2, PartKind::Notes), tempo])
    );

    // 「今の曲」: the song is heard, the proposal still compared.
    r.cmd(Command::Ai(AiCommand::HearProposalSong));
    assert_eq!(r.told, home);
    assert_eq!(r.m.play().listen_now().changes, []);
    assert!(!r.proposals().unwrap().heard.unwrap().then);

    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0],
    }));
    assert_ne!(r.told, home);
    r.cmd(Command::Ai(AiCommand::EndHearProposal));
    assert_eq!(r.told, home);
    assert_eq!(r.proposals().unwrap().heard, None);
    assert!(r.m.play().listening().is_none());
    assert_eq!(r.doc(), song);
    assert_eq!(r.steps(), steps);
}

#[test]
fn esc_ends_the_hearing_and_keeps_the_proposal() {
    let mut r = rig();
    let home = r.told.clone();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 1],
    }));
    r.cmd(Command::Workspace(WorkspaceCommand::Back));
    assert_eq!(r.told, home);
    let view = r.proposals().expect("it still waits");
    assert_eq!(view.heard, None);
    assert_eq!(view.list.len(), 1);
}

#[test]
fn taking_parts_is_one_step_that_makes_what_those_parts_are() {
    let mut r = rig();
    let (song, steps) = (r.doc(), r.steps());
    let id = r.propose(mixed_batch());
    let other = r.propose(vec![fader(T1, -20.0)]);
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 1],
    }));
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![1, 2],
    }));
    assert_eq!(r.steps(), steps + 1);
    assert_eq!(r.proposals(), None, "every proposal is closed");
    assert!(r.m.play().listening().is_none());
    let row = r.m.history_rows(steps + 1, steps + 1).pop().unwrap();
    assert_eq!(row.name, StepName::AcceptProposal { count: 2 });

    let doc = r.doc();
    let t1 = doc.track(TrackId(1)).unwrap();
    assert_eq!(t1.channel.gain, Gain::from_db(-6.0));
    assert_eq!(t1.clips, song.track(TrackId(1)).unwrap().clips, "not taken");
    assert_eq!(doc.track(TrackId(2)).unwrap().clips.len(), 1);
    assert_eq!(doc.timeline, song.timeline);
    assert_eq!(doc.markers, song.markers);
    // The engine has the song as it is now.
    let now = r.told.clone();
    assert_eq!(now, r.told_anew());

    // Undo: the song from before, and nothing waits again.
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.doc(), song);
    assert_eq!(r.proposals(), None);

    let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
        panic!("read")
    };
    assert_eq!(read.len(), 2);
    assert_eq!((read[0].id, read[0].end), (id, Some(ProposalEnd::Accepted)));
    assert_eq!(
        (read[0].parts.iter().map(|p| p.taken)).collect::<Vec<_>>(),
        [
            Some(false),
            Some(true),
            Some(true),
            Some(false),
            Some(false)
        ]
    );
    assert_eq!(
        read[0].parts[0].what,
        "track 1 \"ピアノ\": notes (+1 −0 ~0)"
    );
    assert_eq!(
        (read[1].id, read[1].end),
        (other, Some(ProposalEnd::AnotherTaken))
    );
}

#[test]
fn what_is_taken_is_marked_as_the_ais_and_what_is_not_taken_leaves_no_mark() {
    use meloet_model::{Made, Thing};
    let mut r = rig();
    let song = r.doc();
    let new = |start, key| Note {
        made: Made::New,
        ..note(start, key)
    };
    // Parts: the notes of track 1 (into the clip it has), its fader, the notes of track 2,
    // the tempo.
    let id = r.propose(vec![
        write(1, vec![new(960, 67)]),
        write(2, vec![new(0, 36)]),
        fader(T1, -6.0),
        set_tempo(120.0),
    ]);
    // Waiting, a proposal marks nothing in the song.
    assert_eq!(r.doc(), song);
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![0, 1],
    }));
    let doc = r.doc();
    let marks = |doc: &Doc| -> Vec<(u64, Made)> {
        let clip = &doc.track(TrackId(1)).unwrap().clips[0];
        let notes = clip.active_take().take.notes.iter();
        notes.map(|n| (n.start, n.made)).collect()
    };
    let was = marks(&song);
    assert_eq!(
        marks(&doc),
        [was[0], was[1], (960, Made::Ai)],
        "written by the AI and taken as it is: not changed by the person"
    );
    let fader_of = |doc: &Doc| doc.made.of(Thing::Volume(StripId::Track(TrackId(1))));
    assert_eq!(fader_of(&doc), Made::Ai);
    // What was not taken: no clip on track 2, and the tempo is still nobody's.
    assert!(doc.track(TrackId(2)).unwrap().clips.is_empty());
    assert_eq!(doc.made.of(Thing::Tempo(0)), Made::Person);
    assert_eq!(doc.made.iter().count(), song.made.iter().count() + 1);

    // The steps that follow are the person's again.
    r.cmd(Command::Mixer(MixerCommand::SetGain {
        strip: T1,
        db: Some(-3.0),
        commit: true,
    }));
    assert_eq!(fader_of(&r.doc()), Made::AiEdited);
    r.cmd(Command::Song(SongCommand::Undo));
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.doc(), song, "undo brings the marks back");
    r.cmd(Command::Song(SongCommand::Redo));
    assert_eq!(r.doc(), doc);
}

#[test]
fn taking_nothing_or_an_unknown_proposal_does_nothing() {
    let mut r = rig();
    let (song, steps) = (r.doc(), r.steps());
    let id = r.propose(mixed_batch());
    for (proposal, parts) in [(id, vec![]), (id, vec![99]), (id + 7, vec![0])] {
        r.cmd(Command::Ai(AiCommand::AcceptProposal { proposal, parts }));
        assert_eq!(r.doc(), song);
        assert_eq!(r.steps(), steps);
        assert_eq!(r.proposals().unwrap().list.len(), 1);
    }
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id + 7,
        parts: vec![0],
    }));
    assert_eq!(r.proposals().unwrap().heard, None);
}

#[test]
fn a_step_makes_the_proposals_stale_and_undo_makes_them_usable_again() {
    let mut r = rig();
    let home = r.told.clone();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 2, 3],
    }));
    assert_ne!(r.told, home);

    // A step by the person, made while the proposal is heard.
    r.cmd(Command::Mixer(MixerCommand::SetGain {
        strip: StripRef::Track { id: 3 },
        db: Some(-4.0),
        commit: true,
    }));
    let view = r.proposals().expect("it still waits");
    assert!(view.stale);
    assert_eq!(view.heard, None);
    assert!(r.m.play().listening().is_none());
    assert_eq!(r.told, home, "the engine has the song's notes and tempo");
    let now = r.told.clone();
    assert_eq!(now, r.told_anew());

    // Stale: neither heard nor taken.
    let (song, steps) = (r.doc(), r.steps());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0],
    }));
    assert_eq!(r.proposals().unwrap().heard, None);
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![0],
    }));
    assert_eq!((r.doc(), r.steps()), (song, steps));
    let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
        panic!("read")
    };
    assert_eq!((read[0].end, read[0].stale), (None, true));

    // Back on the song they were made from.
    r.cmd(Command::Song(SongCommand::Undo));
    assert!(!r.proposals().unwrap().stale);
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![0],
    }));
    assert_eq!(r.steps(), steps);
    assert_eq!(r.proposals(), None);
    let clip = r.doc().track(TrackId(1)).unwrap().clips[0].clone();
    assert_eq!(clip.active_take().take.notes.len(), 3);
}

#[test]
fn a_proposal_made_from_another_place_of_the_history_drops_the_old_ones() {
    let mut r = rig();
    let old = r.propose(vec![fader(T1, -3.0)]);
    r.cmd(Command::Mixer(MixerCommand::SetGain {
        strip: StripRef::Track { id: 3 },
        db: Some(-4.0),
        commit: true,
    }));
    let new = r.propose(vec![fader(T1, -6.0)]);
    let view = r.proposals().unwrap();
    assert!(!view.stale);
    assert_eq!(view.list.iter().map(|p| p.id).collect::<Vec<_>>(), [new]);
    let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
        panic!("read")
    };
    assert_eq!(
        (read[0].id, read[0].end),
        (old, Some(ProposalEnd::SongChanged))
    );
    assert_eq!((read[1].id, read[1].end), (new, None));
}

#[test]
fn dropping_one_or_all_leaves_the_song_as_it_was() {
    let mut r = rig();
    let (song, steps, home) = (r.doc(), r.steps(), r.told.clone());
    let a = r.propose(vec![write(2, vec![note(0, 40)])]);
    let b = r.propose(vec![fader(T1, -6.0)]);
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: a,
        parts: vec![0],
    }));
    r.cmd(Command::Ai(AiCommand::DropProposals { proposal: Some(a) }));
    let view = r.proposals().unwrap();
    assert_eq!(view.list.iter().map(|p| p.id).collect::<Vec<_>>(), [b]);
    assert_eq!(view.heard, None);
    assert_eq!(r.told, home);
    r.cmd(Command::Ai(AiCommand::DropProposals { proposal: None }));
    assert_eq!(r.proposals(), None);
    assert_eq!((r.doc(), r.steps()), (song, steps));
    let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
        panic!("read")
    };
    assert_eq!(
        read.iter().map(|p| (p.id, p.end)).collect::<Vec<_>>(),
        [
            (a, Some(ProposalEnd::Declined)),
            (b, Some(ProposalEnd::Declined))
        ]
    );
}

#[test]
fn another_song_drops_the_proposals() {
    let mut r = rig();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0],
    }));
    let mut effects = Vec::new();
    let song = meloet_model::Song::new_default();
    r.m.play_mut().replace_song(song, false, &mut effects);
    assert_eq!(r.proposals(), None);
    assert!(r.m.play().listening().is_none());
    let read = r.m.play().proposals_told();
    assert_eq!(read[0].end, Some(ProposalEnd::SongChanged));
}

#[test]
fn another_batch_while_one_is_heard_ends_the_hearing_and_keeps_both() {
    let mut r = rig();
    let home = r.told.clone();
    let a = r.propose(vec![write(2, vec![note(0, 40)])]);
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: a,
        parts: vec![0],
    }));
    let b = r.propose(vec![write(3, vec![note(0, 43)])]);
    let view = r.proposals().unwrap();
    assert_eq!(view.list.iter().map(|p| p.id).collect::<Vec<_>>(), [a, b]);
    assert!(!view.stale);
    assert_eq!(view.heard, None);
    assert_eq!(r.told, home);
}

#[test]
fn another_listen_only_state_takes_the_place_of_the_proposal() {
    let mut r = rig();
    let home = r.told.clone();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 3],
    }));
    r.cmd(Command::Effects(EffectsCommand::CompareInsert {
        insert: meloet_protocol::InsertRef { strip: T1, slot: 0 },
    }));
    assert!(matches!(
        r.m.play().listening(),
        Some(Listening::Compare(_))
    ));
    assert_eq!(r.told, home);
    assert_eq!(r.proposals().unwrap().heard, None);
}

#[test]
fn a_new_stream_is_told_the_song() {
    let mut r = rig();
    let home = r.told.clone();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 3],
    }));
    assert_eq!(r.told_anew(), home);
    assert!(r.m.play().listening().is_none());
    // And nothing is told twice afterwards.
    let effects = r.cmd(Command::Ai(AiCommand::EndHearProposal));
    assert!(
        !(effects.iter()).any(|e| matches!(e, Effect::Engine(EngineOp::Sequence { .. }))),
        "{effects:?}"
    );
}

#[test]
fn the_two_are_measured_by_rendering_the_song_and_what_is_heard() {
    let mut r = rig();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![1],
    }));
    let level = r.proposals().unwrap().heard.unwrap().level;
    assert!(level.matched);
    assert!(matches!(level.state, MixLevelState::Measuring { .. }));
    let serial = r.m.play().mix_measure_wanted().expect("a measurement");
    let measure = r.m.play().mix_measure(serial).expect("the two songs");
    assert_eq!(measure.own.tracks, r.doc().tracks);
    let then = measure.then.track(TrackId(1)).unwrap();
    assert_eq!(then.channel.gain, Gain::from_db(-6.0));
    assert_eq!(then.clips, r.doc().track(TrackId(1)).unwrap().clips);

    // The proposal 4.5 dB quieter: the song comes down while it is heard, not the proposal.
    r.m.play_mut()
        .mix_measured(serial, Some(-14.0), Some(-18.5));
    let level = r.proposals().unwrap().heard.unwrap().level;
    assert_eq!(level.louder_db, Some(-4.5));
    assert_eq!(r.m.play().listen_now().trim, None);
    r.cmd(Command::Ai(AiCommand::HearProposalSong));
    assert_eq!(r.m.play().listen_now().trim, Some(Gain::from_db(-4.5)));
    r.cmd(Command::Mixer(MixerCommand::SetListenMixMatch {
        on: false,
    }));
    assert_eq!(r.m.play().listen_now().trim, None);

    // Parts that cannot be heard: nothing to measure.
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![4],
    }));
    let heard = r.proposals().unwrap().heard.unwrap();
    assert_eq!(heard.parts, [] as [u32; 0]);
    assert_eq!(heard.level.state, MixLevelState::Idle);
    assert_eq!(r.m.play().mix_measure_wanted(), None);
}

#[test]
fn recording_is_into_the_song() {
    let mut r = rig();
    let home = r.told.clone();
    let id = r.propose(mixed_batch());
    r.cmd(Command::Ai(AiCommand::HearProposal {
        proposal: id,
        parts: vec![0, 3],
    }));
    r.cmd(Command::Transport(TransportCommand::Record));
    assert_eq!(r.told, home);
    assert!(r.m.play().listening().is_none());
    assert_eq!(r.proposals().unwrap().heard, None);
}

fn send(track: u32, bus: SendBus, db: f32) -> AiAsk {
    AiAsk::Screen(Command::Mixer(MixerCommand::SetSend {
        track,
        bus,
        db: Some(db),
        commit: true,
    }))
}

/// The letter 「リターンを足す」 gives next.
fn next_return(r: &Rig) -> SendBus {
    let returns = &r.m.play().song().doc.returns;
    let free = meloet_model::Bus::ALL
        .into_iter()
        .find(|b| !returns.has(*b));
    crate::play::mixer::send_bus(free.expect("room for a return"))
}

/// A proposal that adds a return and sends tracks 1 and 2 to it, track 2 with another
/// fader too. Its parts: the mix of track 1, the mix of track 2, the rest of the song.
fn proposal_with_a_new_return(r: &mut Rig) -> u32 {
    let bus = next_return(r);
    let id = r.propose(vec![
        AiAsk::Screen(Command::Mixer(MixerCommand::AddReturn)),
        send(1, bus, -12.0),
        send(2, bus, -9.0),
        fader(StripRef::Track { id: 2 }, -6.0),
    ]);
    let view = r.proposals().unwrap();
    assert_eq!(
        kinds(&view, 0),
        [
            (Some(T1), ProposalPartKind::Mix),
            (Some(StripRef::Track { id: 2 }), ProposalPartKind::Mix),
            (None, ProposalPartKind::Other),
        ]
    );
    id
}

fn saved_and_read(r: &Rig) -> meloet_model::Song {
    meloet_songfile::decode(&meloet_songfile::encode(r.m.play().song())).unwrap()
}

#[test]
fn a_part_counts_what_it_changes_when_it_is_taken_alone() {
    let mut r = rig();
    let (song, steps) = (r.doc(), r.steps());
    let id = proposal_with_a_new_return(&mut r);
    let parts = r.proposals().unwrap().list.remove(0).parts;
    let counts: Vec<_> = (parts.iter())
        .map(|p| (p.added, p.removed, p.changed))
        .collect();
    // A send to a return that does not come is no send: track 1 alone changes nothing,
    // track 2 alone its fader.
    assert_eq!(counts, [(0, 0, 0), (0, 0, 1), (0, 0, 0)]);
    let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
        panic!("read")
    };
    assert_eq!(
        read[0].parts[0].what,
        "track 1 \"ピアノ\": mix (nothing when taken alone)"
    );
    assert!(read[0].parts[1].what.ends_with("mix (+0 −0 ~1)"));

    // What the row says is what taking it does.
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![0],
    }));
    assert_eq!((r.doc(), r.steps()), (song.clone(), steps));
    assert_eq!(r.proposals().unwrap().list.len(), 1, "it waits still");
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![1],
    }));
    assert_eq!(r.steps(), steps + 1);
    let doc = r.doc();
    let t2 = doc.track(TrackId(2)).unwrap();
    assert_eq!(t2.channel.gain, Gain::from_db(-6.0));
    assert_eq!(t2.sends, song.track(TrackId(2)).unwrap().sends);
}

#[test]
fn a_song_made_of_some_parts_comes_back_the_same_from_its_file() {
    // Sends without their return.
    let mut r = rig();
    let steps = r.steps();
    let id = proposal_with_a_new_return(&mut r);
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![0, 1],
    }));
    assert_eq!(r.steps(), steps + 1);
    assert_eq!(r.m.play().song().doc.check_lanes(), Ok(()));
    assert_eq!(&saved_and_read(&r), r.m.play().song());

    // The sends with their return, and a lane of one of them.
    let mut r = rig();
    let bus = next_return(&r);
    let lane = AutomationCommand::AddLane {
        home: LaneHome::Track { track: 1 },
        target: AutoTarget::Send { bus },
    };
    let id = r.propose(vec![
        AiAsk::Screen(Command::Mixer(MixerCommand::AddReturn)),
        send(1, bus, -12.0),
        AiAsk::Screen(Command::Automation(lane)),
    ]);
    let all: Vec<u32> = (0..r.proposals().unwrap().list[0].parts.len() as u32).collect();
    // Every part but the rest of the song, which has the return.
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: all[..all.len() - 1].to_vec(),
    }));
    let doc = r.doc();
    assert!(doc.track(TrackId(1)).unwrap().automation.is_empty());
    assert_eq!(doc.check_lanes(), Ok(()));
    assert_eq!(&saved_and_read(&r), r.m.play().song());

    // An effect taken away without its lane: the lane goes with it.
    let mut r = rig();
    let insert = r.doc().track(TrackId(1)).unwrap().channel.inserts[0]
        .as_ref()
        .expect("the compressor")
        .id;
    let lane = AutomationCommand::AddLane {
        home: LaneHome::Track { track: 1 },
        target: AutoTarget::Insert {
            insert: insert.0,
            param: 0,
        },
    };
    r.cmd(Command::Automation(lane));
    assert_eq!(r.doc().track(TrackId(1)).unwrap().automation.len(), 1);
    let steps = r.steps();
    let remove = EffectsCommand::RemoveEffect {
        insert: InsertRef { strip: T1, slot: 0 },
    };
    let id = r.propose(vec![
        AiAsk::Screen(Command::Effects(remove)),
        fader(T1, -3.0),
    ]);
    let view = r.proposals().unwrap();
    let effects = (kinds(&view, 0).iter())
        .position(|k| *k == (Some(T1), ProposalPartKind::Effects))
        .expect("the effects of track 1") as u32;
    r.cmd(Command::Ai(AiCommand::AcceptProposal {
        proposal: id,
        parts: vec![effects],
    }));
    assert_eq!(r.steps(), steps + 1);
    let doc = r.doc();
    let t1 = doc.track(TrackId(1)).unwrap();
    assert!(t1.channel.inserts[0].is_none() && t1.automation.is_empty());
    assert_eq!(
        t1.channel.gain,
        Gain::from_db(0.0),
        "the fader was not taken"
    );
    assert_eq!(doc.check_lanes(), Ok(()));
    assert_eq!(&saved_and_read(&r), r.m.play().song());
    // And the step's undo brings the effect and its lane back.
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.doc().track(TrackId(1)).unwrap().automation.len(), 1);
}

/// A proposal that adds a return, sends track 1 to it, gives track 2 a lane of its send to
/// it, sends track 3 to it with another fader, and sets another tempo. The mix of track 1
/// and the lanes of track 2 are nothing without the return.
fn proposal_with_parts_that_bring_nothing(r: &mut Rig) -> u32 {
    let bus = next_return(r);
    let lane = AutomationCommand::AddLane {
        home: LaneHome::Track { track: 2 },
        target: AutoTarget::Send { bus },
    };
    let id = r.propose(vec![
        AiAsk::Screen(Command::Mixer(MixerCommand::AddReturn)),
        send(1, bus, -12.0),
        AiAsk::Screen(Command::Automation(lane)),
        send(3, bus, -9.0),
        fader(StripRef::Track { id: 3 }, -6.0),
        set_tempo(120.0),
    ]);
    let view = r.proposals().unwrap();
    assert_eq!(
        kinds(&view, 0),
        [
            (Some(T1), ProposalPartKind::Mix),
            (
                Some(StripRef::Track { id: 2 }),
                ProposalPartKind::Automation
            ),
            (Some(StripRef::Track { id: 3 }), ProposalPartKind::Mix),
            (None, ProposalPartKind::Tempo),
            (None, ProposalPartKind::Other),
        ]
    );
    id
}

#[test]
fn a_part_that_brings_nothing_alone_says_so() {
    let mut r = rig();
    proposal_with_parts_that_bring_nothing(&mut r);
    let parts = r.proposals().unwrap().list.remove(0).parts;
    let empty: Vec<bool> = parts.iter().map(|p| p.empty).collect();
    assert_eq!(empty, [true, true, false, false, false]);
    // No tie says what they wait for: the return is of the rest of the song, which can be
    // taken without them.
    assert!(parts.iter().all(|p| p.needs.is_empty()));
}

#[test]
fn parts_are_taken_unless_each_of_them_brings_nothing_alone() {
    for bits in 0u32..32 {
        let mut r = rig();
        let (song, steps) = (r.doc(), r.steps());
        let id = proposal_with_parts_that_bring_nothing(&mut r);
        let view = r.proposals().unwrap();
        let parts: Vec<u32> = (0..5).filter(|i| bits & (1 << i) != 0).collect();
        let nothing = (parts.iter()).all(|&i| view.list[0].parts[i as usize].empty);
        let effects = r.cmd(Command::Ai(AiCommand::AcceptProposal {
            proposal: id,
            parts: parts.clone(),
        }));
        if nothing {
            // No step, nothing told to the engine, and the proposal waits as it did.
            assert_eq!((r.doc(), r.steps()), (song, steps), "{parts:?}");
            assert_eq!(r.proposals(), Some(view), "{parts:?}");
            let told = effects.iter().any(|e| matches!(e, Effect::Engine(_)));
            assert!(!told, "{parts:?}");
            let AiAnswer::Proposals(read) = r.ask(AiAsk::Proposals) else {
                panic!("read")
            };
            assert_eq!((read.len(), read[0].end), (1, None), "{parts:?}");
        } else {
            assert_eq!(r.steps(), steps + 1, "{parts:?}");
            assert_ne!(r.doc(), song, "{parts:?}");
            assert_eq!(r.proposals(), None, "{parts:?}");
            r.cmd(Command::Song(SongCommand::Undo));
            assert_eq!(r.doc(), song, "{parts:?}");
        }
    }
}
