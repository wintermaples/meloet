//! The startup commands through the rules (docs/architecture.md 20-18): the intents, what the
//! runner says, what this meloet can run, and the wait at start.

use meloet_protocol::{
    PluginsCommand, STARTUP_WAIT_MAX_S, ShelfCommand, ShelfMode, SoundRef, StartupCommandState,
    StartupCommandView,
};

use super::added_tests::{loads, rigged};
use super::*;
use crate::catalog::tests::{DRUMS_LV2, SURGE_VST3};
use crate::play::tests::cmd;
use crate::plugins::WineOptions;
use crate::settings::StartupCommand;
use crate::startup::StartupNews;

const T0: u64 = 1_000_000_000;
const S: u64 = 1_000_000;

fn command(line: &str, wine: bool, wait_s: u32) -> StartupCommand {
    StartupCommand::new(line, wine, wait_s).unwrap()
}

fn with(commands: Vec<StartupCommand>) -> Model {
    let mut m = Model::new(Settings {
        startup_commands: commands,
        ..Settings::default()
    });
    m.startup.set_runs(true);
    m.set_now(T0, None);
    m
}

fn plugins(c: PluginsCommand) -> Command {
    Command::Plugins(c)
}

fn add(line: &str, wine: bool, wait_s: u32) -> Command {
    plugins(PluginsCommand::AddStartupCommand {
        line: line.into(),
        wine,
        wait_s,
    })
}

fn view(m: &Model) -> Vec<StartupCommandView> {
    m.view().plugins.startup_commands
}

fn states(m: &Model) -> Vec<StartupCommandState> {
    view(m).into_iter().map(|c| c.state).collect()
}

fn starts(effects: &[Effect]) -> Vec<(u32, u32, String, bool)> {
    (effects.iter())
        .filter_map(|e| match e {
            Effect::StartStartupCommand {
                id,
                run,
                line,
                wine,
            } => Some((*id, *run, line.clone(), *wine)),
            _ => None,
        })
        .collect()
}

fn saved(effects: &[Effect]) -> Option<Vec<StartupCommand>> {
    effects.iter().find_map(|e| match e {
        Effect::SaveSettings(settings) => Some(settings.startup_commands.clone()),
        _ => None,
    })
}

fn scans(effects: &[Effect]) -> usize {
    (effects.iter())
        .filter(|e| matches!(e, Effect::ScanPlugins(_)))
        .count()
}

#[test]
fn commands_are_added_changed_and_removed_and_kept_in_the_settings() {
    let mut m = with(Vec::new());
    assert!(view(&m).is_empty());
    let effects = cmd(&mut m, add("  license-helper --quiet  ", false, 500));
    assert_eq!(
        saved(&effects),
        Some(vec![command(
            "license-helper --quiet",
            false,
            STARTUP_WAIT_MAX_S
        )])
    );
    assert!(starts(&effects).is_empty(), "added, not started");
    // A line with nothing in it is no command.
    assert_eq!(saved(&cmd(&mut m, add(" \t ", false, 0))), None);
    cmd(&mut m, add("other", false, 3));
    assert_eq!(
        view(&m),
        [
            StartupCommandView {
                id: 1,
                line: "license-helper --quiet".into(),
                wine: false,
                wait_s: STARTUP_WAIT_MAX_S,
                state: StartupCommandState::NotStarted,
            },
            StartupCommandView {
                id: 2,
                line: "other".into(),
                wine: false,
                wait_s: 3,
                state: StartupCommandState::NotStarted,
            },
        ]
    );

    let set = |id, line: &str, wait_s| {
        plugins(PluginsCommand::SetStartupCommand {
            id,
            line: line.into(),
            wine: false,
            wait_s,
        })
    };
    let effects = cmd(&mut m, set(1, "helper ", 2));
    assert_eq!(
        saved(&effects),
        Some(vec![
            command("helper", false, 2),
            command("other", false, 3)
        ])
    );
    assert_eq!(saved(&cmd(&mut m, set(1, "helper", 2))), None, "no change");
    assert_eq!(saved(&cmd(&mut m, set(1, "  ", 2))), None, "an empty line");
    assert_eq!(saved(&cmd(&mut m, set(9, "x", 2))), None, "no such command");

    // A command never started has nothing to stop.
    let remove = |id| plugins(PluginsCommand::RemoveStartupCommand { id });
    let effects = cmd(&mut m, remove(1));
    assert_eq!(saved(&effects), Some(vec![command("other", false, 3)]));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::StopStartupCommand { .. }))
    );
    assert_eq!(saved(&cmd(&mut m, remove(1))), None);
    // The ids stay with the commands.
    cmd(&mut m, add("third", false, 0));
    let ids: Vec<u32> = view(&m).iter().map(|c| c.id).collect();
    assert_eq!(ids, [2, 3]);
}

#[test]
fn a_command_runs_once_at_a_time_and_says_how_it_ended() {
    let mut m = with(vec![command("helper", false, 0)]);
    let run = plugins(PluginsCommand::RunStartupCommand { id: 1 });
    assert_eq!(
        starts(&cmd(&mut m, run.clone())),
        [(1, 1, "helper".into(), false)]
    );
    assert_eq!(states(&m), [StartupCommandState::Running]);
    assert!(starts(&cmd(&mut m, run.clone())).is_empty(), "it runs");
    assert!(
        starts(&cmd(
            &mut m,
            plugins(PluginsCommand::RunStartupCommand { id: 7 })
        ))
        .is_empty()
    );

    // Changing a running command does not start it again.
    let effects = cmd(
        &mut m,
        plugins(PluginsCommand::SetStartupCommand {
            id: 1,
            line: "helper --new".into(),
            wine: false,
            wait_s: 0,
        }),
    );
    assert!(starts(&effects).is_empty());
    assert_eq!(states(&m), [StartupCommandState::Running]);

    let ended = |run, code| Input::Startup(StartupNews::Ended { id: 1, run, code });
    m.handle(ended(1, Some(0)));
    assert_eq!(states(&m), [StartupCommandState::Ended { code: Some(0) }]);
    // It is not started again by itself; the person does.
    assert_eq!(
        starts(&cmd(&mut m, run.clone())),
        [(1, 2, "helper --new".into(), false)]
    );
    // News of the start before is old.
    m.handle(ended(1, None));
    assert_eq!(states(&m), [StartupCommandState::Running]);
    m.handle(Input::Startup(StartupNews::Failed {
        id: 1,
        run: 2,
        reason: "sh: 1: helper: not found".into(),
    }));
    assert_eq!(
        states(&m),
        [StartupCommandState::StartFailed {
            reason: "sh: 1: helper: not found".into()
        }]
    );
    starts(&cmd(&mut m, run));
    m.handle(ended(3, None));
    assert_eq!(states(&m), [StartupCommandState::Ended { code: None }]);

    // Taken away: what it started is stopped as at the end.
    let effects = cmd(
        &mut m,
        plugins(PluginsCommand::RemoveStartupCommand { id: 1 }),
    );
    assert!(effects.contains(&Effect::StopStartupCommand { id: 1 }));
    assert_eq!(saved(&effects), Some(Vec::new()));
}

#[test]
fn what_this_meloet_cannot_run_is_unsupported() {
    let mut m = with(vec![command("helper", false, 0), command("x.exe", true, 0)]);
    let run = |id| plugins(PluginsCommand::RunStartupCommand { id });
    // No Wine: the Windows command only.
    assert!(!m.view().plugins.wine_usable);
    assert_eq!(
        states(&m),
        [
            StartupCommandState::NotStarted,
            StartupCommandState::Unsupported
        ]
    );
    assert!(starts(&cmd(&mut m, run(2))).is_empty());

    // A Wine that has not been asked yet may run it; one that said no may not.
    let wine = |path: &str| WineOptions::new(path.into(), "/x/host.exe".into(), "/x/prefix".into());
    m.startup.set_wine(Some(wine("/x/wine")));
    assert!(m.view().plugins.wine_usable);
    assert_eq!(states(&m)[1], StartupCommandState::NotStarted);
    assert_eq!(starts(&cmd(&mut m, run(2))), [(2, 1, "x.exe".into(), true)]);
    let refused = wine("/nonexistent/wine");
    assert!(refused.usable().is_err());
    m.startup.set_wine(Some(refused));
    assert!(!m.view().plugins.wine_usable);
    assert_eq!(
        states(&m)[1],
        StartupCommandState::Running,
        "it was started"
    );
    m.handle(Input::Startup(StartupNews::Ended {
        id: 2,
        run: 1,
        code: Some(0),
    }));
    assert_eq!(states(&m)[1], StartupCommandState::Unsupported);

    // On an OS that runs none of them.
    m.startup.set_runs(false);
    assert!(!m.view().plugins.wine_usable);
    assert_eq!(
        states(&m),
        [
            StartupCommandState::Unsupported,
            StartupCommandState::Unsupported
        ]
    );
    assert!(starts(&cmd(&mut m, run(1))).is_empty());
    assert!(starts(&m.handle(Input::StartupBegin)).is_empty());
    assert_eq!(m.view().plugins.startup_wait_until_us, None);
}

#[test]
fn every_command_starts_at_start_and_the_first_scan_waits_for_the_longest() {
    let mut m = with(vec![
        command("a", false, 3),
        command("b", false, 0),
        command("c.exe", true, 60),
        command("d", false, 5),
    ])
    .with_plugin_places(vec!["/p/lv2".into()]);
    let effects = m.handle(Input::StartupBegin);
    // The Windows one cannot run here: it neither starts nor makes the start wait.
    assert_eq!(
        starts(&effects),
        [
            (1, 1, "a".into(), false),
            (2, 1, "b".into(), false),
            (4, 1, "d".into(), false)
        ]
    );
    let until = T0 + 5 * S;
    assert_eq!(m.view().plugins.startup_wait_until_us, Some(until));
    assert_eq!(m.wake_at_us(), Some(until));
    assert!(starts(&m.handle(Input::StartupBegin)).is_empty(), "once");

    let effects = m.handle(Input::PluginsStart {
        cache: Box::default(),
        first: true,
    });
    assert_eq!(scans(&effects), 0, "the scan waits");
    m.set_now(until - 1, None);
    assert_eq!(scans(&m.handle(Input::Tick)), 0);
    m.set_now(until, None);
    let effects = m.handle(Input::Tick);
    assert_eq!(scans(&effects), 1);
    assert_eq!(m.view().plugins.startup_wait_until_us, None);
    assert_eq!(m.wake_at_us(), None);

    // A command added or run later makes nothing wait.
    cmd(&mut m, add("e", false, 30));
    starts(&cmd(
        &mut m,
        plugins(PluginsCommand::RunStartupCommand { id: 5 }),
    ));
    assert_eq!(m.view().plugins.startup_wait_until_us, None);
}

#[test]
fn nothing_waits_when_no_command_asks_for_it() {
    let mut m = with(vec![command("a", false, 0)]).with_plugin_places(vec!["/p/lv2".into()]);
    assert_eq!(starts(&m.handle(Input::StartupBegin)).len(), 1);
    assert_eq!(m.view().plugins.startup_wait_until_us, None);
    let effects = m.handle(Input::PluginsStart {
        cache: Box::default(),
        first: true,
    });
    assert_eq!(scans(&effects), 1);
}

#[test]
fn plugin_loads_wait_too_and_only_the_ones_still_wanted_go_on() {
    let mut m = rigged();
    m.startup = startup::Startup::new(vec![command("helper", false, 10)]);
    m.startup.set_runs(true);
    m.set_now(T0, None);
    m.handle(Input::StartupBegin);
    let select = |key: &str| {
        Command::Shelf(ShelfCommand::ShelfSelectSound {
            sound: Some(SoundRef::Plugin { key: key.into() }),
        })
    };
    cmd(
        &mut m,
        Command::Shelf(ShelfCommand::OpenShelf {
            mode: ShelfMode::NewTrack,
        }),
    );
    assert!(loads(&cmd(&mut m, select(SURGE_VST3))).is_empty());
    // Another one tried meanwhile: the first is no longer wanted.
    assert!(loads(&cmd(&mut m, select(DRUMS_LV2))).is_empty());
    m.set_now(T0 + 10 * S, None);
    let went = loads(&m.handle(Input::Tick));
    let keys: Vec<&str> = went.iter().map(|(_, key, _)| key.as_str()).collect();
    assert_eq!(keys, [DRUMS_LV2]);
}
