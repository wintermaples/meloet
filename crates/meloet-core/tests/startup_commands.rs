//! Startup commands through the whole core (docs/architecture.md 20-18): started first at
//! start, the first scan waiting for them, and stopped with the core.
#![cfg(target_os = "linux")]

mod plughost;

use std::path::Path;
use std::time::Duration;

use meloet_core::plugins::PluginOptions;
use meloet_core::{Core, CoreOptions};
use meloet_os::clock::monotonic_us;
use meloet_protocol::{AppState, ScanView, StartupCommandState};

use meloet_testkit::{temp_dir, wait_until};
use plughost::{hosts_running, wait_for};

const PATIENCE: Duration = Duration::from_secs(30);

fn state_when(core: &Core, what: &str, done: impl Fn(&AppState) -> bool) -> AppState {
    wait_for(PATIENCE, || Some(core.snapshot().state).filter(|s| done(s)))
        .unwrap_or_else(|| panic!("{what}: {:#?}", core.snapshot().state.plugins))
}

/// The processes in the process group `group`.
fn members(group: u32) -> usize {
    let group = group.to_string();
    (std::fs::read_dir("/proc").unwrap().flatten())
        .filter(|entry| {
            let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
            let after = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
            after.split_whitespace().nth(2) == Some(&group)
        })
        .count()
}

fn settings_with(root: &Path, line: &str, wait_s: u32) {
    let config = root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let settings = serde_json::json!({
        "version": 1,
        "output": null,
        "startup_commands": [{"line": line, "wait_s": wait_s}],
    });
    std::fs::write(config.join("settings.json"), settings.to_string()).unwrap();
}

#[test]
fn a_command_starts_first_the_scan_waits_for_it_and_it_ends_with_the_core() {
    let root = temp_dir("startup-core");
    let lv2 = root.join("lv2/found.lv2");
    std::fs::create_dir_all(&lv2).unwrap();
    std::fs::write(lv2.join("plugin.so"), [0u8; 16]).unwrap();
    let group_file = root.join("group");
    let line = format!(
        "echo $$ > '{}'; sleep 100 & sleep 100",
        group_file.display()
    );
    settings_with(&root, &line, 2);
    let core = Core::start(CoreOptions {
        config_dir: Some(root.join("config")),
        state_dir: Some(root.join("state")),
        plugins: Some(PluginOptions {
            host_exe: plughost::exe(),
            cache_dir: Some(root.join("cache")),
            usual_places: vec![root.join("lv2")],
            scan_timeout: Duration::from_millis(1500),
            child_env: plughost::fake_env(),
            wait_for_screen: false,
            wine: None,
        }),
        ..CoreOptions::offline()
    });
    let running = state_when(&core, "the command runs", |s| {
        (s.plugins.startup_commands.first())
            .is_some_and(|c| c.state == StartupCommandState::Running)
    });
    let until = running.plugins.startup_wait_until_us.expect("a wait");
    let mut group = None;
    wait_until("the group", Duration::from_secs(5), || {
        group = (std::fs::read_to_string(&group_file).ok())
            .and_then(|text| text.trim().parse::<u32>().ok());
        group.is_some()
    });
    let group = group.unwrap();
    wait_until("both sleeps", Duration::from_secs(5), || {
        members(group) >= 2
    });

    // Nothing is scanned before the wait is over.
    while monotonic_us() + 200_000 < until {
        assert_eq!(hosts_running(&root), Vec::<u32>::new());
        let scan = core.snapshot().state.plugins.scan;
        assert!(!matches!(scan, ScanView::Finished { .. }), "{scan:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let done = state_when(&core, "the scan ends", |s| {
        matches!(s.plugins.scan, ScanView::Finished { .. })
    });
    assert!(monotonic_us() >= until);
    assert_eq!(done.plugins.startup_wait_until_us, None);
    assert_eq!(
        done.plugins.startup_commands[0].state,
        StartupCommandState::Running
    );

    core.stop();
    wait_until("the group to end", Duration::from_secs(2), || {
        members(group) == 0
    });
    assert_eq!(hosts_running(&root), Vec::<u32>::new());
    assert!(root.join("state/startup-commands/1.log").is_file());
    std::fs::remove_dir_all(root).unwrap();
}
