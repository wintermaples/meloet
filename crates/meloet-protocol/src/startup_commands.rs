//! Startup commands: programs meloet starts as its children when it starts and ends when it
//! ends, such as the app a plugin needs running before it loads (a license app under Wine).
//! They belong to the PC (the settings), not to a song: none of their intents is a step.

use serde::{Deserialize, Serialize};

/// The longest a startup command may make the start wait (`StartupCommandView::wait_s`).
pub const STARTUP_WAIT_MAX_S: u32 = 120;

/// A startup command (`PluginsView::startup_commands`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StartupCommandView {
    /// What intents name it by. Given by meloet; it stays with the command.
    pub id: u32,
    /// The command as the person wrote it. Without `wine`, the shell runs it as it is
    /// written. With `wine`, the Windows command line
    /// (`"C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu`).
    pub line: String,
    /// A Windows program, run in meloet's own Wine prefix: meloet puts `wine` and
    /// `WINEPREFIX` in front of `line`.
    pub wine: bool,
    /// Seconds, 0..=`STARTUP_WAIT_MAX_S`, that the scan at start and loading the song's
    /// plugins at start wait after the startup commands are started. They wait for the
    /// longest of all the commands (`PluginsView::startup_wait_until_us`).
    pub wait_s: u32,
    pub state: StartupCommandState,
}

/// What a startup command is doing in this run of meloet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StartupCommandState {
    /// Not started yet.
    NotStarted,
    Running,
    /// It ended. `code`: its exit code; `None` when a signal ended it.
    Ended {
        code: Option<i32>,
    },
    /// It could not be started. `reason`: what the OS or the shell said, shown as it is.
    StartFailed {
        reason: String,
    },
    /// This meloet cannot run it: on Windows, or with `wine` when there is no usable Wine
    /// (`PluginsView::wine_usable`).
    Unsupported,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{Command, PluginsCommand};

    use super::*;

    fn both_ways<T>(v: T, json: serde_json::Value)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(&v).unwrap(), json);
        assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
    }

    #[test]
    fn the_commands() {
        both_ways(
            Command::Plugins(PluginsCommand::AddStartupCommand {
                line: r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#.into(),
                wine: true,
                wait_s: 10,
            }),
            json!({
                "type": "addStartupCommand",
                "line": r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#,
                "wine": true,
                "waitS": 10,
            }),
        );
        both_ways(
            Command::Plugins(PluginsCommand::SetStartupCommand {
                id: 2,
                line: "license-helper --quiet".into(),
                wine: false,
                wait_s: 0,
            }),
            json!({
                "type": "setStartupCommand",
                "id": 2,
                "line": "license-helper --quiet",
                "wine": false,
                "waitS": 0,
            }),
        );
        both_ways(
            Command::Plugins(PluginsCommand::RemoveStartupCommand { id: 2 }),
            json!({"type": "removeStartupCommand", "id": 2}),
        );
        both_ways(
            Command::Plugins(PluginsCommand::RunStartupCommand { id: 1 }),
            json!({"type": "runStartupCommand", "id": 1}),
        );
    }

    #[test]
    fn the_view() {
        both_ways(
            StartupCommandView {
                id: 1,
                line: r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#.into(),
                wine: true,
                wait_s: 10,
                state: StartupCommandState::Running,
            },
            json!({
                "id": 1,
                "line": r#""C:\Program Files\UJAM\UJAM\UJAM.exe" --disable-gpu"#,
                "wine": true,
                "waitS": 10,
                "state": {"kind": "running"},
            }),
        );
        for (state, json) in [
            (
                StartupCommandState::NotStarted,
                json!({"kind": "notStarted"}),
            ),
            (StartupCommandState::Running, json!({"kind": "running"})),
            (
                StartupCommandState::Ended { code: Some(1) },
                json!({"kind": "ended", "code": 1}),
            ),
            (
                StartupCommandState::Ended { code: None },
                json!({"kind": "ended", "code": null}),
            ),
            (
                StartupCommandState::StartFailed {
                    reason: "sh: 1: license-helper: not found".into(),
                },
                json!({"kind": "startFailed", "reason": "sh: 1: license-helper: not found"}),
            ),
            (
                StartupCommandState::Unsupported,
                json!({"kind": "unsupported"}),
            ),
        ] {
            both_ways(state, json);
        }
    }

    /// Writes `ui/src/bridge/generated/startupCommands.ts`: the numbers of startup commands.
    #[test]
    fn export_startup_command_numbers() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("startupCommands.ts"),
            format!(
                "// Written by `cargo test -p meloet-protocol`. Do not edit this file manually.\n\n\
                 /** The most seconds a startup command may make the start wait. */\n\
                 export const STARTUP_WAIT_MAX_S = {STARTUP_WAIT_MAX_S};\n",
            ),
        )
        .unwrap();
    }
}
