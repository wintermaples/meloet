use meloet_model::{PluginPlace, StepKind, TrackId};
use meloet_protocol::{Command, EffectsCommand, SongCommand};

use super::*;
use crate::ai::{AiAnswer, AiAsk, AiFrozen};
use crate::catalog::tests::SURGE_VST3;
use crate::play::windows::tests::{FRESH, LEVEL, LOUD, Rig, state_of};
use crate::state::added_tests::loads;
use crate::state::{Input, PluginSaid};

fn ask(r: &mut Rig, ask: AiAsk) -> AiAnswer {
    r.go(Input::Ai(ask));
    r.m.take_ai_answer().expect("an answer")
}

fn put(r: &mut Rig, place: PluginPlace, state: Arc<[u8]>) -> u64 {
    let AiAnswer::Done(done) = ask(r, AiAsk::SetPluginState { place, state }) else {
        panic!("the put is taken on")
    };
    assert!(done.pending && done.step.is_none());
    done.ticket.expect("a ticket")
}

fn outcome(r: &Rig, ticket: u64) -> AiOutcome {
    let outcomes = r.m.ai_song().outcomes;
    let (_, outcome) = (outcomes.iter().find(|(t, _)| *t == ticket)).expect("the ticket is kept");
    outcome.clone()
}

fn failed(r: &Rig, ticket: u64) -> String {
    match outcome(r, ticket) {
        AiOutcome::Failed(why) => why,
        other => panic!("{other:?}"),
    }
}

/// How the put of `ticket` ended, as the AI link learns it.
fn end(r: &mut Rig, ticket: u64) -> AiPutEnd {
    match ask(r, AiAsk::StatePut { ticket }) {
        AiAnswer::State(AiState::Put(put)) => {
            assert_eq!(put.undo_count, r.undo_count());
            put.end
        }
        other => panic!("{other:?}"),
    }
}

/// `us` pass in steps of 10 ms; every answer gets to the rules.
fn run(r: &mut Rig, us: u64) {
    r.settle();
    for _ in 0..us.div_ceil(10_000) {
        r.pass(10_000);
        r.settle();
    }
}

/// The AI link sets a parameter: one step.
fn set_param(r: &mut Rig, place: PluginPlace, param: u32, value: f64) {
    let values = vec![(param, value)];
    let steps = r.undo_count();
    let answer = ask(r, AiAsk::SetPluginParams { place, values });
    assert!(matches!(answer, AiAnswer::Done(_)), "{answer:?}");
    r.settle();
    assert_eq!(r.undo_count(), steps + 1);
}

fn in_song(r: &Rig, place: PluginPlace) -> Arc<[u8]> {
    r.m.play().song().doc.plugin(place).unwrap().state.clone()
}

fn surge(r: &mut Rig) -> (u64, PluginPlace) {
    let (ticket, track, _) = r.surge();
    (ticket, PluginPlace::Instrument(TrackId(track)))
}

fn state_asks(effects: &[Effect]) -> usize {
    (effects.iter())
        .filter(|e| {
            matches!(
                e,
                Effect::AskPlugin {
                    ask: PluginAsk::State(StateAsk::Read),
                    ..
                }
            )
        })
        .count()
}

#[test]
fn the_state_is_asked_of_the_plugin_and_given_once_while_it_is_new() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.host.plugins.insert(surge, [0.25, 0.5, 1.0]);

    let effects = r.go(Input::Ai(AiAsk::PluginState { place }));
    assert_eq!(
        r.m.take_ai_answer(),
        Some(AiAnswer::State(AiState::Waiting))
    );
    assert_eq!(state_asks(&effects), 1);
    // Asked again before the plugin answers: not asked of it twice.
    let effects = r.go(Input::Ai(AiAsk::PluginState { place }));
    assert_eq!(state_asks(&effects), 0);
    r.settle();
    let AiAnswer::State(AiState::Got(got)) = ask(&mut r, AiAsk::PluginState { place }) else {
        panic!("the state")
    };
    assert_eq!(got.bytes, state_of([0.25, 0.5, 1.0]));
    assert_eq!(&*got.plugin.key, SURGE_VST3);
    assert!(in_song(&r, place).is_empty(), "the song is not changed");

    // Taken: the next read asks the plugin anew. An answer nobody takes within a second
    // is not given; the plugin is asked again.
    let effects = r.go(Input::Ai(AiAsk::PluginState { place }));
    assert_eq!(state_asks(&effects), 1);
    r.settle();
    r.host.now_us += KEEP_US + 1;
    let effects = r.go(Input::Ai(AiAsk::PluginState { place }));
    assert_eq!(
        r.m.take_ai_answer(),
        Some(AiAnswer::State(AiState::Waiting))
    );
    assert_eq!(state_asks(&effects), 1);

    // No plugin there, or one that does not sound.
    let empty = PluginPlace::Insert(meloet_model::StripId::Master, 0);
    let refused = AiAnswer::Refused(AiRefusal::NoSuchPlugin);
    assert_eq!(ask(&mut r, AiAsk::PluginState { place: empty }), refused);
    r.host.dead.insert(surge);
    r.go(Input::PluginStopped { ticket: surge });
    let refused = AiAnswer::Refused(AiRefusal::PluginNotLoaded);
    assert_eq!(ask(&mut r, AiAsk::PluginState { place }), refused);
}

#[test]
fn a_state_put_in_is_one_step_and_undo_and_redo_put_the_states_back() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let new = state_of([0.9, 1.0, 1.0]);
    let steps = r.undo_count();

    let ticket = put(&mut r, place, new.clone());
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    assert_eq!(
        ask(&mut r, AiAsk::StatePut { ticket }),
        AiAnswer::State(AiState::Waiting)
    );
    assert_eq!(r.undo_count(), steps, "not before the plugin has it");
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Done(None));
    assert_eq!(r.undo_count(), steps + 1);
    let AiPutEnd::Step(Some(row)) = end(&mut r, ticket) else {
        panic!("a step with its row")
    };
    assert_eq!(row.index, steps + 1);
    // An end nobody knows of.
    assert!(matches!(
        ask(&mut r, AiAsk::StatePut { ticket: 999 }),
        AiAnswer::Refused(AiRefusal::Cannot(_))
    ));
    assert_eq!(
        r.m.play().steps().last(),
        Some(&StepKind::PluginWindow { place })
    );
    assert_eq!(r.host.plugins[&surge], [0.9, 1.0, 1.0]);
    assert_eq!(in_song(&r, place), new);

    // The same state again leaves the song as it is.
    let same = AiAnswer::Refused(AiRefusal::Unchanged);
    let again = AiAsk::SetPluginState {
        place,
        state: new.clone(),
    };
    assert_eq!(ask(&mut r, again), same);

    // Undo: as the plugin started, which it said before it was changed; not loaded anew.
    let effects = r.cmd(Command::Song(SongCommand::Undo));
    assert!(loads(&effects).is_empty());
    r.settle();
    assert_eq!(r.host.plugins[&surge], FRESH);
    assert!(in_song(&r, place).is_empty());
    r.cmd(Command::Song(SongCommand::Redo));
    r.settle();
    assert_eq!(r.host.plugins[&surge], [0.9, 1.0, 1.0]);
    assert_eq!(in_song(&r, place), new);

    // A second state over the first: a second step, and undo goes back to the first.
    let second = state_of([0.1, 0.0, 0.0]);
    put(&mut r, place, second.clone());
    // Another put while one goes on is turned away.
    let busy = AiAnswer::Refused(AiRefusal::PluginBusy);
    let third = AiAsk::SetPluginState {
        place,
        state: state_of([0.2, 0.0, 0.0]),
    };
    assert_eq!(ask(&mut r, third), busy);
    r.settle();
    assert_eq!(r.undo_count(), steps + 2);
    assert_eq!(in_song(&r, place), second);
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.host.plugins[&surge], [0.9, 1.0, 1.0]);
}

#[test]
fn a_refused_state_makes_no_step_and_the_plugin_gets_the_songs_state_again() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let first = state_of([0.75, 0.5, 0.0]);
    put(&mut r, place, first.clone());
    r.settle();
    let steps = r.undo_count();
    let put_before = r.host.states_put;

    let ticket = put(&mut r, place, Arc::from(&b"not a state"[..]));
    r.settle();
    assert!(
        failed(&r, ticket).contains("refused"),
        "{}",
        failed(&r, ticket)
    );
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Refused(_)));
    assert_eq!(r.undo_count(), steps);
    assert_eq!(in_song(&r, place), first);
    assert_eq!(r.host.plugins[&surge], [0.75, 0.5, 0.0]);
    assert_eq!(
        r.host.states_put,
        put_before + 1,
        "the song's state is put back"
    );

    // Taken, but passed over: the plugin says the state it had, and that is no step, and no
    // failure either; said once the plugin has had the time to take a state in late.
    let skip: Arc<[u8]> = {
        let mut skip = b"SKIP".to_vec();
        skip.resize(24, 0);
        skip.into()
    };
    let ticket = put(&mut r, place, skip.clone());
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    run(&mut r, LATE_US - 2 * LATE_ASK_US);
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    run(&mut r, 3 * LATE_ASK_US);
    assert_eq!(outcome(&r, ticket), AiOutcome::Done(None));
    assert_eq!(end(&mut r, ticket), AiPutEnd::Same);
    assert_eq!(r.undo_count(), steps);
    assert_eq!(in_song(&r, place), first);
    // The same again is put again: the plugin may have been later than that.
    put(&mut r, place, skip);
    run(&mut r, LATE_US + LATE_ASK_US);

    // On a plugin the song has "as it starts": what it said it started with goes back.
    r.cmd(Command::Song(SongCommand::Undo));
    r.settle();
    assert!(in_song(&r, place).is_empty());
    let ticket = put(&mut r, place, Arc::from(&b"broken"[..]));
    r.settle();
    assert!(matches!(outcome(&r, ticket), AiOutcome::Failed(_)));
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Refused(_)));
    assert_eq!(r.host.plugins[&surge], FRESH);
    assert!(in_song(&r, place).is_empty());
}

#[test]
fn a_state_that_stops_the_process_makes_no_step_and_the_plugin_is_loaded_again() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let first = state_of([0.75, 0.5, 0.0]);
    put(&mut r, place, first.clone());
    r.settle();
    let steps = r.undo_count();

    let mut kill = b"KILL".to_vec();
    kill.resize(24, 0);
    let ticket = put(&mut r, place, kill.into());
    // The answer comes first, then the news that the process stopped.
    r.settle();
    let why = failed(&r, ticket);
    assert!(
        why.contains("stopped") && why.contains("with the state it had before the put"),
        "{why}"
    );
    assert_eq!(end(&mut r, ticket), AiPutEnd::Stopped);
    let effects = r.go(Input::PluginStopped { ticket: surge });
    let reload = Effect::ReloadPlugin {
        ticket: surge,
        sample_rate: 48_000,
    };
    assert!(effects.contains(&reload));
    r.go(Input::PluginLoaded { ticket: surge });
    assert_eq!(r.undo_count(), steps);
    assert_eq!(in_song(&r, place), first);
    assert_eq!(r.host.plugins[&surge], [0.75, 0.5, 0.0], "as before");
    assert!(r.m.play().stopped_plugin().is_none());

    // The other way round: the process stopped before the answer came.
    r.host.now_us += REVIVE_US + 1;
    let ticket = put(&mut r, place, state_of([0.1, 0.0, 0.0]));
    r.host.answers.clear();
    r.host.dead.insert(surge);
    r.go(Input::PluginStopped { ticket: surge });
    let gone = PluginSaid::StatePut(Err(HostError::Gone));
    let effects = r.said(surge, gone);
    assert!(effects.contains(&reload));
    assert!(matches!(outcome(&r, ticket), AiOutcome::Failed(_)));
    assert_eq!(end(&mut r, ticket), AiPutEnd::Stopped);
    assert_eq!(in_song(&r, place), first);

    // Long after, a plugin that stops is not loaded again by itself.
    r.go(Input::PluginLoaded { ticket: surge });
    r.host.now_us += REVIVE_US + 1;
    r.host.dead.insert(surge);
    let effects = r.go(Input::PluginStopped { ticket: surge });
    assert!(!effects.contains(&reload));
}

#[test]
fn an_undo_while_the_state_goes_in_wins_and_makes_it_no_step() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let steps = r.undo_count();
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();

    let ticket = put(&mut r, place, state_of([0.1, 0.0, 0.0]));
    r.cmd(Command::Song(SongCommand::Undo));
    r.settle();
    assert!(
        failed(&r, ticket).contains("undo"),
        "{}",
        failed(&r, ticket)
    );
    assert_eq!(end(&mut r, ticket), AiPutEnd::Overtaken);
    assert_eq!(r.undo_count(), steps);
    assert!(in_song(&r, place).is_empty());
    assert_eq!(r.host.plugins[&surge], FRESH);
}

#[test]
fn a_put_waits_for_a_visit_to_be_its_own_step_and_the_panel_reads_the_plugin_again() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let track = match place {
        PluginPlace::Instrument(t) => t.0,
        PluginPlace::Insert(..) => unreachable!(),
    };
    r.cmd(Command::Effects(EffectsCommand::SelectInstrument { track }));
    r.settle();
    let table = r.selected().table;
    r.said(surge, PluginSaid::WindowEntered);
    r.settle();
    let turned = r.host.turn(surge, LEVEL, 0.3);
    r.go(turned);

    let steps = r.m.play().steps().len();
    put(&mut r, place, state_of([0.9, 1.0, 1.0]));
    r.settle();
    let made: Vec<StepKind> = r.m.play().steps()[steps..].to_vec();
    let window = StepKind::PluginWindow { place };
    assert_eq!(made, [window, window]);
    assert_ne!(r.selected().table, table, "the panel's list is read again");

    // The visit goes on from the state put in: only what the window changes since is its.
    let turned = r.host.turn(surge, LOUD, 0.0);
    r.go(turned);
    r.said(surge, PluginSaid::WindowLeft);
    r.settle();
    assert_eq!(r.m.play().steps().len(), steps + 3);
    assert_eq!(in_song(&r, place), state_of([0.9, 1.0, 0.0]));
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.host.plugins[&surge], [0.9, 1.0, 1.0]);
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(
        r.host.plugins[&surge],
        [0.3, 0.0, 0.0],
        "the window's step stays"
    );
}

#[test]
fn an_undo_while_a_state_stops_the_process_loads_the_plugin_anew_with_the_songs_state() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();

    let mut kill = b"KILL".to_vec();
    kill.resize(24, 0);
    let ticket = put(&mut r, place, kill.into());
    // The undo's state goes to a process that is ending: it never takes it.
    r.cmd(Command::Song(SongCommand::Undo));
    r.settle();
    assert!(failed(&r, ticket).contains("stopped"));
    assert_eq!(end(&mut r, ticket), AiPutEnd::Stopped);
    let effects = r.go(Input::PluginStopped { ticket: surge });
    assert!(
        !(effects.iter())
            .any(|e| matches!(e, Effect::ReloadPlugin { ticket, .. } if *ticket == surge))
    );
    let loads = loads(&effects);
    assert_eq!(loads.len(), 1, "{effects:?}");
    assert_eq!(
        loads[0].2,
        crate::play::PlugState::Fresh,
        "as the song has it"
    );
    r.go(Input::PluginLoaded { ticket: loads[0].0 });
    assert!(in_song(&r, place).is_empty());
    assert_eq!(r.host.plugins[&loads[0].0], FRESH);
    assert!(r.m.play().stopped_plugin().is_none());
}

#[test]
fn a_put_on_its_way_is_not_carried_into_a_plugin_loaded_again() {
    let mut r = Rig::new();
    let (_, place) = surge(&mut r);
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();
    let first = in_song(&r, place);

    let ticket = put(&mut r, place, state_of([0.1, 0.0, 0.0]));
    // Another sample rate: every plugin is loaded again, this one with the song's state.
    let mut effects = Vec::new();
    r.m.play_mut().set_plug_rate(44_100, &mut effects);
    r.host.take(&effects);
    let again = loads(&effects);
    let ours = (again.iter())
        .find(|l| l.1 == SURGE_VST3)
        .expect("loaded again");
    assert_eq!(ours.2, crate::play::PlugState::Bytes(first.clone()));
    r.settle();
    assert!(failed(&r, ticket).contains("loaded again"));
    assert_eq!(end(&mut r, ticket), AiPutEnd::Overtaken);
    assert_eq!(in_song(&r, place), first);
}

/// 「フリーズ」 of the track is asked for: it is frozen once its plugins said their states
/// (`Rig::settle`). Returns what the AI link is told of the frozen track.
fn freeze(r: &mut Rig, place: PluginPlace) -> AiFrozen {
    let PluginPlace::Instrument(TrackId(track)) = place else {
        panic!("an instrument")
    };
    r.cmd(meloet_protocol::ArrangeCommand::CreateClip { track, tick: 0 });
    r.cmd(meloet_protocol::TracksCommand::SetFrozen { track, on: true });
    let tracks = r.m.view().song.tracks;
    let at = tracks.iter().position(|t| t.id == track).unwrap();
    AiFrozen {
        track: at as u32 + 1,
        name: tracks[at].name.clone(),
    }
}

#[test]
fn a_state_for_the_plugin_of_a_frozen_track_is_refused_before_the_plugin_gets_it() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.settle();
    let frozen = freeze(&mut r, place);
    r.settle();
    assert!(r.m.play().frozen_place(place).is_some());
    let before = (r.undo_count(), r.host.plugins[&surge]);
    let state = state_of([0.9, 0.5, 1.0]);
    r.m.set_now(r.host.now_us, None);
    let effects = (r.m).handle(Input::Ai(AiAsk::SetPluginState { place, state }));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::AskPlugin { .. })),
        "{effects:?}"
    );
    assert_eq!(
        r.m.take_ai_answer(),
        Some(AiAnswer::Refused(AiRefusal::Frozen(frozen)))
    );
    assert_eq!((r.undo_count(), r.host.plugins[&surge]), before);
}

#[test]
fn a_state_whose_track_is_frozen_before_the_plugin_took_it_ends_as_frozen() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.settle();
    let was = in_song(&r, place);
    let frozen = freeze(&mut r, place);
    r.settle();
    r.cmd(Command::Song(SongCommand::Undo));
    // Taken on: the track is not frozen. The freeze is done again before the plugin took
    // the state.
    let ticket = put(&mut r, place, state_of([0.9, 0.5, 1.0]));
    r.cmd(Command::Song(SongCommand::Redo));
    let steps = r.undo_count();
    r.settle();
    assert!(r.m.play().frozen_place(place).is_some());
    assert_eq!(end(&mut r, ticket), AiPutEnd::Frozen(frozen));
    assert!(failed(&r, ticket).contains("is frozen"));
    assert_eq!(r.undo_count(), steps, "the step of the freeze only");
    assert_eq!(in_song(&r, place), was);
    // The plugin has the song's state again.
    assert_eq!(r.host.plugins[&surge], FRESH);
}

/// A plugin that takes a state in a while after it was given it says its old state right
/// after the put, which is the song's: that is not "no change". The plugin is asked again,
/// and the state it says then is the step.
#[test]
fn a_plugin_that_takes_a_state_in_late_makes_its_step_when_it_has_it() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.host.late_us = 30_000;
    let preset = state_of([0.0, 0.0, 0.0]);
    let steps = r.undo_count();

    // On the plugin as it starts: its answer is the state it started with.
    let ticket = put(&mut r, place, preset.clone());
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    assert_eq!(r.undo_count(), steps);
    run(&mut r, 200_000);
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Step(Some(_))));
    assert_eq!(in_song(&r, place), preset);
    assert_eq!(r.undo_count(), steps + 1);

    // A parameter is set, as one step; then the preset again: the song's state is the
    // parameter's, and so is the plugin's answer right after the put.
    set_param(&mut r, place, LEVEL, 0.5);
    let with_param = state_of([0.5, 0.0, 0.0]);
    assert_eq!(in_song(&r, place), with_param);
    let ticket = put(&mut r, place, preset.clone());
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    assert_eq!(
        ask(&mut r, AiAsk::StatePut { ticket }),
        AiAnswer::State(AiState::Waiting)
    );
    run(&mut r, 200_000);
    assert_eq!(outcome(&r, ticket), AiOutcome::Done(None));
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Step(Some(_))));
    assert_eq!(r.undo_count(), steps + 3);
    assert_eq!(in_song(&r, place), preset);
    assert_eq!(r.host.plugins[&surge], [0.0, 0.0, 0.0]);
    assert_eq!(
        r.m.play().steps().last(),
        Some(&StepKind::PluginWindow { place })
    );

    // Undo goes back to the parameter's value, in the song and in the plugin.
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(in_song(&r, place), with_param);
    assert_eq!(r.host.plugins[&surge], [0.5, 0.0, 0.0]);
    r.cmd(Command::Song(SongCommand::Redo));
    assert_eq!(r.host.plugins[&surge], [0.0, 0.0, 0.0]);
}

/// The plugin makes the state it is given into another (the mode lands on a step). With that
/// one in the song the same put changes nothing and is not sent; after anything else changed
/// the plugin's state it is a put and a step again.
#[test]
fn the_same_state_again_is_no_put_while_the_song_has_what_the_plugin_made_of_it() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let given = state_of([0.2, 0.4, 0.0]);
    let made = state_of([0.2, 0.5, 0.0]);
    put(&mut r, place, given.clone());
    r.settle();
    assert_eq!(in_song(&r, place), made);
    let steps = r.undo_count();

    let again = |r: &mut Rig| {
        let state = given.clone();
        let puts = r.host.states_put;
        let answer = ask(r, AiAsk::SetPluginState { place, state });
        (answer, r.host.states_put - puts)
    };
    let unchanged = (AiAnswer::Refused(AiRefusal::Unchanged), 0);
    assert_eq!(again(&mut r), unchanged);

    set_param(&mut r, place, LEVEL, 0.5);
    let (answer, puts) = again(&mut r);
    assert!(matches!(answer, AiAnswer::Done(_)), "{answer:?}");
    assert_eq!(puts, 1);
    r.settle();
    assert_eq!(r.undo_count(), steps + 2);
    assert_eq!(in_song(&r, place), made);
    assert_eq!(again(&mut r), unchanged);

    // Back at the parameter's step it is a change; forward again it is none.
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(r.host.plugins[&surge], [0.5, 0.5, 0.0]);
    r.cmd(Command::Song(SongCommand::Redo));
    assert_eq!(again(&mut r), unchanged);
    r.cmd(Command::Song(SongCommand::Undo));
    let (answer, puts) = again(&mut r);
    assert!(matches!(answer, AiAnswer::Done(_)), "{answer:?}");
    assert_eq!(puts, 1);
    r.settle();
    assert_eq!(r.host.plugins[&surge], [0.2, 0.5, 0.0]);
}

/// A plugin later than meloet waits: the put ends as no change with the song as it was. The
/// same put again is sent again, and finds what the plugin took in meanwhile.
#[test]
fn a_plugin_later_than_the_wait_ends_as_no_change_and_the_put_again_finds_its_state() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.host.late_us = 2 * LATE_US;
    let steps = r.undo_count();
    let state = state_of([0.9, 1.0, 1.0]);

    let ticket = put(&mut r, place, state.clone());
    run(&mut r, LATE_US + LATE_ASK_US);
    assert_eq!(end(&mut r, ticket), AiPutEnd::Same);
    assert_eq!(r.undo_count(), steps);
    assert!(in_song(&r, place).is_empty());

    run(&mut r, LATE_US);
    r.go(Input::Tick);
    assert_eq!(r.host.plugins[&surge], [0.9, 1.0, 1.0]);
    let ticket = put(&mut r, place, state.clone());
    r.settle();
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Step(Some(_))));
    assert_eq!(in_song(&r, place), state);
}

/// A late plugin whose state is not the song's (a lane moved its level) says that one right
/// after the put, as it said it right before: the put waits for it as for the song's state,
/// and the step is of the state the plugin made of the given one. With that in the song, the
/// same put changes nothing.
#[test]
fn a_late_plugin_with_another_state_than_the_songs_makes_its_step_of_the_one_it_took() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();
    let steps = r.undo_count();
    r.host.plugins.insert(surge, [0.25, 0.5, 0.0]);
    r.host.late_us = 30_000;
    let given = state_of([0.2, 0.4, 0.0]);

    let ticket = put(&mut r, place, given.clone());
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    run(&mut r, 200_000);
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Step(Some(_))));
    assert_eq!(r.undo_count(), steps + 1);
    assert_eq!(in_song(&r, place), state_of([0.2, 0.5, 0.0]));
    assert_eq!(r.host.plugins[&surge], [0.2, 0.5, 0.0]);
    let again = AiAsk::SetPluginState {
        place,
        state: given,
    };
    assert_eq!(ask(&mut r, again), AiAnswer::Refused(AiRefusal::Unchanged));
}

/// A plugin that passes over the state while it has another one than the song's says the one
/// it had: no step, the song as it was, and nothing remembered, so the same put goes again.
#[test]
fn a_put_passed_over_by_a_plugin_with_another_state_than_the_songs_is_no_step() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    let first = state_of([0.75, 0.5, 0.0]);
    put(&mut r, place, first.clone());
    r.settle();
    let steps = r.undo_count();
    r.host.plugins.insert(surge, [0.25, 0.5, 0.0]);
    let skip: Arc<[u8]> = {
        let mut skip = b"SKIP".to_vec();
        skip.resize(24, 0);
        skip.into()
    };

    let ticket = put(&mut r, place, skip.clone());
    run(&mut r, LATE_US + LATE_ASK_US);
    assert_eq!(end(&mut r, ticket), AiPutEnd::Same);
    assert_eq!(r.undo_count(), steps);
    assert_eq!(in_song(&r, place), first);
    assert_eq!(r.host.plugins[&surge], [0.25, 0.5, 0.0]);
    put(&mut r, place, skip);
}

/// The put's answer let go before the answer of the read right before it (inputs held for a
/// batch): that read's answer is not taken for the one asked again after the put.
#[test]
fn the_read_before_a_put_answered_after_it_is_passed_over() {
    let mut r = Rig::new();
    let (_, place) = surge(&mut r);
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();
    r.host.late_us = 30_000;
    let given = state_of([0.0, 0.0, 0.0]);

    let ticket = put(&mut r, place, given.clone());
    let read = r.host.answers.pop_front().expect("the read before the put");
    assert!(
        matches!(
            &read,
            Input::PluginSaid {
                said: PluginSaid::State {
                    ask: StateAsk::Put(_),
                    ..
                },
                ..
            }
        ),
        "{read:?}"
    );
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    // Asked again; the read's answer comes before that one's.
    r.pass(LATE_ASK_US);
    r.host.answers.push_front(read);
    r.settle();
    assert!(matches!(end(&mut r, ticket), AiPutEnd::Step(Some(_))));
    assert_eq!(in_song(&r, place), given);
}

/// An undo while a late plugin is waited for ends the put, with no step.
#[test]
fn an_undo_while_a_late_plugin_is_waited_for_ends_the_put() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    put(&mut r, place, state_of([0.75, 0.5, 0.0]));
    r.settle();
    let steps = r.undo_count();
    r.host.late_us = 30_000;

    let ticket = put(&mut r, place, state_of([0.1, 0.0, 0.0]));
    r.settle();
    assert_eq!(outcome(&r, ticket), AiOutcome::Pending);
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(end(&mut r, ticket), AiPutEnd::Overtaken);
    run(&mut r, 200_000);
    assert_eq!(r.undo_count(), steps - 1);
    assert!(in_song(&r, place).is_empty());
    assert_eq!(r.host.plugins[&surge], FRESH);
    assert_eq!(r.m.wake_at_us(), None);
}

/// A parameter's step and a state's step, taken back and done again in turn: the plugin has
/// what the song has after each.
#[test]
fn steps_of_a_parameter_and_of_a_state_go_back_and_forth_in_the_plugin() {
    let mut r = Rig::new();
    let (surge, place) = surge(&mut r);
    r.settle();
    let steps = r.undo_count();
    set_param(&mut r, place, LEVEL, 0.3);
    let state = state_of([0.9, 1.0, 1.0]);
    put(&mut r, place, state.clone());
    r.settle();
    assert_eq!(r.undo_count(), steps + 2);
    let has = |r: &Rig| (r.host.plugins[&surge], in_song(r, place));

    assert_eq!(has(&r), ([0.9, 1.0, 1.0], state.clone()));
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(has(&r), ([0.3, 0.0, 0.0], state_of([0.3, 0.0, 0.0])));
    r.cmd(Command::Song(SongCommand::Undo));
    assert_eq!(has(&r), (FRESH, Arc::from(&[][..])));
    r.cmd(Command::Song(SongCommand::Redo));
    assert_eq!(has(&r), ([0.3, 0.0, 0.0], state_of([0.3, 0.0, 0.0])));
    r.cmd(Command::Song(SongCommand::Redo));
    assert_eq!(has(&r), ([0.9, 1.0, 1.0], state.clone()));
    r.settle();
    assert_eq!(
        r.undo_count(),
        steps + 2,
        "the answers on their way make no step"
    );
    assert_eq!(has(&r), ([0.9, 1.0, 1.0], state));
}
