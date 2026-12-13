use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use super::*;

fn runner(state_dir: Option<PathBuf>) -> (Startup, Receiver<StartupNews>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let options = StartupOptions {
        state_dir,
        wine: None,
    };
    let startup = Startup::new(options, move |news| {
        let _ = tx.lock().unwrap().send(news);
    });
    (startup, rx)
}

fn next(news: &Receiver<StartupNews>) -> StartupNews {
    news.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn a_windows_command_without_wine_does_not_start() {
    let (mut startup, news) = runner(None);
    startup.start(1, 1, "x.exe".into(), true);
    assert_eq!(
        next(&news),
        StartupNews::Failed {
            id: 1,
            run: 1,
            reason: "no Wine".into()
        }
    );
}

#[cfg(target_os = "linux")]
mod linux {
    use std::time::Instant;

    use meloet_testkit::{temp_dir, wait_until};

    use super::*;
    use crate::plugins::WineOptions;

    /// The processes in the process group `group`.
    fn members(group: u32) -> usize {
        let group = group.to_string();
        (std::fs::read_dir("/proc").unwrap().flatten())
            .filter(|entry| {
                let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
                // pid (comm) state ppid pgrp ...
                let after = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
                after.split_whitespace().nth(2) == Some(&group)
            })
            .count()
    }

    /// Starts `line` after a line that writes the shell's id, the id of its process group,
    /// and returns it.
    fn started(startup: &mut Startup, dir: &Path, id: u32, line: &str) -> u32 {
        let file = dir.join(format!("group-{id}"));
        let line = format!("echo $$ > '{}'; {line}", file.display());
        startup.start(id, 1, line, false);
        let mut group = None;
        wait_until("the group", Duration::from_secs(5), || {
            group = (std::fs::read_to_string(&file).ok())
                .and_then(|text| text.trim().parse::<u32>().ok());
            group.is_some()
        });
        group.unwrap()
    }

    #[test]
    fn stopping_a_command_ends_its_whole_process_group() {
        let dir = temp_dir("startup-group");
        let (mut startup, news) = runner(Some(dir.clone()));
        let group = started(&mut startup, &dir, 1, "sleep 100 & sleep 100");
        // The shell may run the last sleep in its own place.
        wait_until("both sleeps", Duration::from_secs(5), || {
            members(group) >= 2
        });
        startup.stop(1);
        wait_until("the group to end", Duration::from_secs(3), || {
            members(group) == 0
        });
        assert!(news.try_recv().is_err(), "a command stopped says nothing");
        // The group was its own, not the test's.
        assert_ne!(group, std::process::id());
    }

    #[test]
    fn what_a_command_left_behind_is_stopped_with_meloet_and_a_stubborn_one_is_killed() {
        let dir = temp_dir("startup-end");
        let (mut startup, news) = runner(Some(dir.clone()));
        // Ends at once and leaves a sleep in its group.
        let left = started(&mut startup, &dir, 1, "sleep 100 & exit 0");
        assert_eq!(
            next(&news),
            StartupNews::Ended {
                id: 1,
                run: 1,
                code: Some(0)
            }
        );
        // Its leader is not waited for yet: the group keeps its id.
        assert_eq!(members(left), 2);
        // Asks no signal to end it.
        let stubborn = started(&mut startup, &dir, 2, "trap '' TERM; sleep 100 & sleep 100");
        wait_until("the sleeps", Duration::from_secs(5), || {
            members(stubborn) >= 2
        });
        let began = Instant::now();
        drop(startup);
        let took = began.elapsed();
        assert!(took >= STOP_WAIT, "{took:?}");
        assert!(took < STOP_WAIT + Duration::from_secs(1), "{took:?}");
        // What was left behind is waited for by the process that took it over.
        wait_until("the groups to end", Duration::from_secs(1), || {
            members(left) == 0 && members(stubborn) == 0
        });
    }

    #[test]
    fn a_command_says_how_it_ended_or_why_it_did_not_start() {
        let dir = temp_dir("startup-ends");
        let (mut startup, news) = runner(Some(dir.clone()));
        startup.start(1, 1, "echo said; exit 3".into(), false);
        assert_eq!(
            next(&news),
            StartupNews::Ended {
                id: 1,
                run: 1,
                code: Some(3)
            }
        );
        let log = std::fs::read_to_string(dir.join(LOG_DIR).join("1.log")).unwrap();
        assert_eq!(log, "said\n");

        startup.start(1, 2, "kill -9 $$".into(), false);
        assert_eq!(
            next(&news),
            StartupNews::Ended {
                id: 1,
                run: 2,
                code: None
            }
        );

        startup.start(2, 1, "no-such-program-of-meloet --x".into(), false);
        match next(&news) {
            StartupNews::Failed {
                id: 2,
                run: 1,
                reason,
            } => {
                assert!(reason.contains("no-such-program-of-meloet"), "{reason}");
                assert!(reason.contains("not found"), "{reason}");
            }
            other => panic!("{other:?}"),
        }

        // With nowhere to keep the output, the code says it.
        let (mut quiet, news) = runner(None);
        quiet.start(3, 1, "no-such-program-of-meloet".into(), false);
        assert_eq!(
            next(&news),
            StartupNews::Failed {
                id: 3,
                run: 1,
                reason: "exit code 127".into()
            }
        );
    }

    /// The process whose command line has `program` and whose `WINEPREFIX` is `prefix`.
    fn wine_process(prefix: &Path, program: &str) -> Option<u32> {
        let env = format!("WINEPREFIX={}", prefix.display());
        (std::fs::read_dir("/proc").unwrap().flatten()).find_map(|entry| {
            let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
            let cmdline = std::fs::read(entry.path().join("cmdline")).ok()?;
            let environ = std::fs::read(entry.path().join("environ")).ok()?;
            let has = |bytes: &[u8], text: &str| {
                (bytes.split(|b| *b == 0)).any(|part| String::from_utf8_lossy(part).contains(text))
            };
            (has(&cmdline, program) && has(&environ, &env)).then_some(pid)
        })
    }

    fn group_of(pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let after = stat.rsplit_once(')')?.1;
        after.split_whitespace().nth(2)?.parse().ok()
    }

    /// Under a real Wine, in a prefix made for the test (tens of seconds): a Windows program
    /// given by a command line with quotes runs until it is stopped, in a process group of
    /// its own, and nothing of it is left after.
    #[test]
    #[ignore = "needs Wine: MELOET_WINE=<wine>"]
    fn a_windows_program_runs_under_wine_until_it_is_stopped() {
        let wine = PathBuf::from(std::env::var_os("MELOET_WINE").expect("MELOET_WINE"));
        let dir = temp_dir("startup-wine");
        let prefix = dir.join("prefix");
        let options = WineOptions::new(wine.clone(), dir.join("none.exe"), prefix.clone());
        let (tx, news) = mpsc::channel();
        let tx = Mutex::new(tx);
        let mut startup = Startup::new(
            StartupOptions {
                state_dir: Some(dir.clone()),
                wine: Some(options),
            },
            move |n| {
                let _ = tx.lock().unwrap().send(n);
            },
        );
        let line = r#""C:\windows\system32\PING.EXE" -n 300 127.0.0.1"#;
        startup.start(1, 1, line.into(), true);
        let mut pid = None;
        wait_until("PING.EXE", Duration::from_secs(300), || {
            pid = wine_process(&prefix, "PING.EXE");
            pid.is_some()
        });
        let group = group_of(pid.unwrap()).unwrap();
        assert_ne!(Some(group), group_of(std::process::id()));
        std::thread::sleep(Duration::from_secs(3));
        assert!(news.try_recv().is_err(), "it stays running");
        assert_eq!(wine_process(&prefix, "PING.EXE"), pid);
        let began = Instant::now();
        drop(startup);
        eprintln!("stopped in {:?}", began.elapsed());
        wait_until("the group to end", Duration::from_secs(2), || {
            members(group) == 0
        });
        assert_eq!(wine_process(&prefix, "PING.EXE"), None);
        // The prefix's Wine server and its services are not of the command's group: they end
        // on their own after a while, or now.
        let server = wine.with_file_name("wineserver");
        let _ = std::process::Command::new(server)
            .arg("-k")
            .env("WINEPREFIX", &prefix)
            .status();
    }
}
