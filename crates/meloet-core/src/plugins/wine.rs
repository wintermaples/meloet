//! Windows plugins on Linux, through meloet's own Windows host process under Wine
//! (docs/architecture.md 20-17): whether meloet runs them ([`WineOptions::from_env`],
//! [`WineOptions::usable`]), meloet's own prefix and the places of Windows in it, and which
//! bundles are Windows bundles.
//!
//! Wine is the person's; meloet only starts it, and only once a Windows plugin is there to scan
//! or to load. Every program of it is started with `meloet_plugin::launch::spawn`, and waited
//! for on the scanner's or the hosts' thread.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use meloet_plugin::{HostKind, PluginFormat, launch};
use serde::{Deserialize, Serialize};

/// With this set to `0`, meloet runs no Windows plugins and looks for no Wine.
const SWITCH: &str = "MELOET_WINE_HOST";
/// The `wine` program, in place of the one on `PATH`.
const WINE_VAR: &str = "MELOET_WINE";
/// The Windows build of `meloet-plughost`, in place of the one beside meloet.
const EXE_VAR: &str = "MELOET_WINE_PLUGHOST_EXE";
const EXE: &str = "meloet-plughost.exe";
/// For development: a prefix the person made and keeps, in place of meloet's own. meloet
/// neither makes it nor updates it nor writes into it.
const PREFIX_VAR: &str = "MELOET_WINE_PREFIX";
/// The oldest Wine meloet runs plugins under, (major, minor).
const OLDEST: (u32, u32) = (11, 0);
/// In the prefix: which Wine made it ready last.
const MARKER: &str = "meloet-prefix.json";
const VERSION_WAIT: Duration = Duration::from_secs(10);
/// `wineboot -u` takes 10 to 30 s; a slow disk more.
const BOOT_WAIT: Duration = Duration::from_secs(300);
/// The Wine server goes into the background at once.
const SERVER_WAIT: Duration = Duration::from_secs(10);
/// How long the prefix's Wine server stays after its last process, so that one scan child
/// or host process after another does not wait for a new one each time.
const SERVER_STAYS: &str = "-p30";
/// The program folder of each Windows user, inside the user's folder.
const USER_VST3: [&str; 5] = ["AppData", "Local", "Programs", "Common", "VST3"];

/// What runs Windows plugins under Wine. Clones share what `wine --version` said and whether
/// the prefix was made ready.
#[derive(Debug, Clone)]
pub struct WineOptions {
    /// The `wine` program.
    pub wine: PathBuf,
    /// The Windows build of `meloet-plughost`.
    pub exe: PathBuf,
    /// meloet's own prefix (`meloet_os::dirs::wine_prefix_dir`), or the person's
    /// (`MELOET_WINE_PREFIX`).
    pub prefix: PathBuf,
    /// Whether the prefix is meloet's own, which meloet makes and keeps up to date.
    own: bool,
    /// What `wine --version` said (`wine-11.0`), once it was asked ([`WineOptions::usable`]).
    version: Arc<OnceLock<Result<String, String>>>,
    ready: Arc<Mutex<Option<Result<(), String>>>>,
}

#[derive(Serialize, Deserialize)]
struct Marker {
    wine: String,
}

/// What raising the audio threads of a host process under Wine did.
#[derive(Debug, Default)]
pub(crate) struct Promotion {
    /// The threads raised, with the priority each got.
    pub raised: Vec<(i32, u32)>,
    /// The threads that could not be raised, with why.
    pub failed: Vec<(i32, String)>,
}

impl WineOptions {
    /// Windows plugins under `wine`, with the Windows host `exe`, in meloet's own prefix
    /// `prefix`. Whether that Wine runs them is asked of it the first time it matters.
    pub fn new(wine: PathBuf, exe: PathBuf, prefix: PathBuf) -> WineOptions {
        WineOptions {
            wine,
            exe,
            prefix,
            own: true,
            version: Arc::default(),
            ready: Arc::default(),
        }
    }

    /// The same, in a prefix the person keeps: used as it is.
    pub fn in_kept_prefix(mut self) -> WineOptions {
        self.own = false;
        self
    }

    /// The same, as if `wine --version` had said `version` and it was new enough.
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn said(self, version: &str) -> WineOptions {
        let _ = self.version.set(Ok(version.to_owned()));
        self
    }

    /// On Linux, unless `MELOET_WINE_HOST=0`: the `wine` of `MELOET_WINE`, else the one on
    /// `PATH`; the Windows host of `MELOET_WINE_PLUGHOST_EXE`, else `meloet-plughost.exe`
    /// beside meloet, else in `../lib/meloet/wine/` of meloet's folder; and the prefix of
    /// `MELOET_WINE_PREFIX`, else meloet's own. `None` when one of them is missing, which goes
    /// to the log. Only looks at files: nothing of Wine runs, and the prefix is not made,
    /// before a Windows plugin is there ([`WineOptions::usable`], [`WineOptions::prepare`]).
    pub fn from_env() -> Option<WineOptions> {
        WineOptions::from_vars(|name| std::env::var_os(name))
    }

    fn from_vars(var: impl Fn(&str) -> Option<OsString>) -> Option<WineOptions> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        if var(SWITCH).is_some_and(|switch| switch == "0") {
            eprintln!("meloet: no Windows plugins under Wine: {SWITCH}=0");
            return None;
        }
        match WineOptions::find(var) {
            Ok(wine) => {
                eprintln!(
                    "meloet: Windows plugins can run under {} with {} in the prefix {}",
                    wine.wine.display(),
                    wine.exe.display(),
                    wine.prefix.display()
                );
                Some(wine)
            }
            Err(why) => {
                eprintln!("meloet: no Windows plugins under Wine: {why}");
                None
            }
        }
    }

    fn find(var: impl Fn(&str) -> Option<OsString>) -> Result<WineOptions, String> {
        let wine = find_wine(var(WINE_VAR), var("PATH"))
            .ok_or("no wine: neither MELOET_WINE nor a wine on PATH")?;
        if !wine.is_file() {
            return Err(format!("{} is not there", wine.display()));
        }
        let meloet = std::env::current_exe().map_err(|e| format!("meloet's own path: {e}"))?;
        let exe = find_exe(var(EXE_VAR), &meloet).ok_or_else(|| {
            format!(
                "no {EXE}: neither {EXE_VAR}, nor beside {}, nor in ../lib/meloet/wine of it",
                meloet.display()
            )
        })?;
        if !exe.is_file() {
            return Err(format!("{} is not there", exe.display()));
        }
        if let Some(kept) = var(PREFIX_VAR).filter(|p| !p.is_empty()) {
            return Ok(WineOptions::new(wine, exe, PathBuf::from(kept)).in_kept_prefix());
        }
        let prefix = meloet_os::dirs::wine_prefix_dir().ok_or("no folder for meloet's prefix")?;
        Ok(WineOptions::new(wine, exe, prefix))
    }

    /// Whether this `wine` runs Windows plugins, with what it said it is (`wine-11.0`): Wine
    /// 11.0 or later. `wine --version` is run the first time this is asked, which is when a
    /// Windows bundle is met in a scan or a Windows plugin is loaded: on the scanner's or the
    /// hosts' thread, never the core thread. Every later call, of a clone too, answers as the
    /// first did; the answer goes to the log once.
    pub fn usable(&self) -> Result<&str, String> {
        let said = self.version.get_or_init(|| {
            let said = version_of(&self.wine);
            match &said {
                Ok(version) => eprintln!("meloet: Windows plugins run under {version}"),
                Err(why) => eprintln!("meloet: no Windows plugins under Wine: {why}"),
            }
            said
        });
        said.as_deref().map_err(Clone::clone)
    }

    /// Whether this `wine` may run Windows programs as far as is known without running it:
    /// true until [`WineOptions::usable`] was asked and said no.
    pub fn seems_usable(&self) -> bool {
        self.version.get().is_none_or(Result::is_ok)
    }

    /// Whether the prefix is there: made by meloet before, or by the installer of a plugin run
    /// in it (Wine makes a prefix that is not there). Its places are looked in only then
    /// (`PluginOptions::from_env`).
    pub fn prefix_is_there(&self) -> bool {
        self.drive_c().is_dir()
    }

    fn drive_c(&self) -> PathBuf {
        self.prefix.join("drive_c")
    }

    /// Where Windows' installers put VST3 plugins, inside the prefix: `Common Files\VST3` of
    /// the 64-bit `Program Files`, and `AppData\Local\Programs\Common\VST3` of each user of
    /// the prefix (before the prefix is made, of the user Wine will make it for).
    pub fn places(&self) -> Vec<PathBuf> {
        let drive_c = self.drive_c();
        let mut places = vec![
            drive_c
                .join("Program Files")
                .join("Common Files")
                .join("VST3"),
        ];
        let users = drive_c.join("users");
        for user in users_in(&users).unwrap_or_else(|| wine_user().into_iter().collect()) {
            let mut place = users.join(user);
            place.extend(USER_VST3);
            places.push(place);
        }
        places
    }

    /// Whether the bundle at `path` holds a Windows plugin and so is scanned and sounds under
    /// Wine (only VST3).
    pub fn host_of(&self, path: &Path, format: PluginFormat) -> HostKind {
        match format {
            PluginFormat::Vst3 if path.starts_with(&self.prefix) => HostKind::Wine,
            _ => host_of(path, format),
        }
    }

    /// Removes the wakes' folders that host processes under Wine of a meloet that is gone left
    /// behind (`meloet_plugin::wine::sweep_stale`). Once, at the start.
    pub fn sweep_stale(&self) {
        if let Err(e) = super::os::wine::sweep_stale() {
            eprintln!("meloet: the folders left by host processes under Wine: {e}");
        }
    }

    /// Makes the prefix ready for scans and host processes, the first time in a run that a
    /// Windows bundle is to be scanned or a Windows plugin loaded, once this Wine is found
    /// [`usable`](WineOptions::usable): made, or brought up to this Wine, with `wineboot -u`
    /// when meloet did not make it with this Wine (tens of seconds); its VST3 folders made;
    /// and its Wine server started to stay a while. Waits for all that: for the scanner's
    /// thread and the hosts' thread, never the core thread. Every later call answers as the
    /// first did; a failure is told once in the log.
    pub fn prepare(&self) -> Result<(), String> {
        let version = self.usable()?.to_owned();
        let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(done) = &*ready {
            return done.clone();
        }
        let done = self.make_ready(&version);
        if let Err(why) = &done {
            eprintln!(
                "meloet: the Wine prefix {} is not ready: {why}",
                self.prefix.display()
            );
        }
        *ready = Some(done.clone());
        done
    }

    fn make_ready(&self, version: &str) -> Result<(), String> {
        if !self.own {
            if !self.drive_c().is_dir() {
                return Err(format!("{} has no drive_c", self.prefix.display()));
            }
            self.start_server(false);
            return Ok(());
        }
        let marked = std::fs::read(self.prefix.join(MARKER))
            .ok()
            .and_then(|text| serde_json::from_slice::<Marker>(&text).ok());
        let boot = marked.is_none_or(|m| m.wine != version) || !self.drive_c().is_dir();
        if boot {
            let began = Instant::now();
            std::fs::create_dir_all(&self.prefix)
                .map_err(|e| format!("{}: {e}", self.prefix.display()))?;
            let status = self
                .run(["wineboot", "-u"], BOOT_WAIT, |command| {
                    command.env("WINEARCH", "win64");
                })
                .map_err(|e| format!("wineboot -u: {e}"))?;
            if !status.success() {
                return Err(format!("wineboot -u: {status}"));
            }
            eprintln!(
                "meloet: {version} made the Wine prefix {} ready in {:.1} s",
                self.prefix.display(),
                began.elapsed().as_secs_f64()
            );
        }
        for place in self.places() {
            std::fs::create_dir_all(&place).map_err(|e| format!("{}: {e}", place.display()))?;
        }
        let marker = serde_json::to_vec(&Marker {
            wine: version.to_owned(),
        })
        .map_err(|e| e.to_string())?;
        meloet_os::fs::write_whole(&self.prefix.join(MARKER), &marker)
            .map_err(|e| format!("{MARKER}: {e}"))?;
        self.start_server(boot);
        Ok(())
    }

    /// Starts the prefix's Wine server so that it stays a while after its last process. Only
    /// the `wineserver` of this `wine`: one of another Wine would refuse its processes. Without
    /// one, each start begins Wine's own server, which is only slower. After `wineboot`, the
    /// server it began (which keeps Wine's own short stay) is waited for to end first.
    fn start_server(&self, booted: bool) {
        let Some(server) = server_beside(&self.wine) else {
            eprintln!(
                "meloet: no wineserver beside {}; Wine starts its own",
                self.wine.display()
            );
            return;
        };
        if booted && let Err(e) = self.server(&server, "-w") {
            eprintln!("meloet: {} -w: {e}", server.display());
        }
        // The program ends as soon as the server it leaves in the background is up, or with 2
        // when a server of the prefix runs already.
        match self.server(&server, SERVER_STAYS) {
            Ok(status) if status.success() || status.code() == Some(2) => {}
            Ok(status) => eprintln!("meloet: {}: {status}", server.display()),
            Err(e) => eprintln!("meloet: {}: {e}", server.display()),
        }
    }

    fn server(&self, server: &Path, arg: &str) -> io::Result<ExitStatus> {
        let mut command = Command::new(server);
        command.arg(arg);
        self.set_env(&mut command);
        finish(launch::spawn(&mut command)?, SERVER_WAIT)
    }

    /// Runs `wine <args>` in the prefix and waits for it, `limit` at most.
    fn run<const N: usize>(
        &self,
        args: [&str; N],
        limit: Duration,
        more: impl FnOnce(&mut Command),
    ) -> io::Result<ExitStatus> {
        let mut command = Command::new(&self.wine);
        command.args(args);
        self.set_env(&mut command);
        more(&mut command);
        finish(launch::spawn(&mut command)?, limit)
    }

    /// What every program of Wine gets, as the host processes do
    /// (`meloet_plugin::launch::wine_host_command`).
    fn set_env(&self, command: &mut Command) {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (name, value) in self.env() {
            command.env(name, value);
        }
    }

    pub(crate) fn env(&self) -> [(&'static str, OsString); 5] {
        [
            ("WINEPREFIX", self.prefix.clone().into_os_string()),
            ("WINEDEBUG", "-all".into()),
            (
                "WINEDLLOVERRIDES",
                "mscoree,mshtml=;winemenubuilder.exe=d".into(),
            ),
            ("WINEESYNC", "0".into()),
            ("WINEFSYNC", "0".into()),
        ]
    }
}

/// Whether the bundle at `path` holds a Windows plugin and none for Linux: a `.vst3` that is a
/// file (a Windows DLL; a VST3 bundle for Linux is a folder), or a VST3 bundle folder with
/// `Contents/x86_64-win` and without `Contents/x86_64-linux`.
pub fn host_of(path: &Path, format: PluginFormat) -> HostKind {
    if format != PluginFormat::Vst3 {
        return HostKind::Native;
    }
    let contents = path.join("Contents");
    let windows_only =
        contents.join("x86_64-win").is_dir() && !contents.join("x86_64-linux").exists();
    if path.is_file() || windows_only {
        HostKind::Wine
    } else {
        HostKind::Native
    }
}

/// `MELOET_WINE` when it is set, else the first `wine` on `PATH`.
fn find_wine(chosen: Option<OsString>, path: Option<OsString>) -> Option<PathBuf> {
    if let Some(chosen) = chosen.filter(|c| !c.is_empty()) {
        return Some(PathBuf::from(chosen));
    }
    std::env::split_paths(&path?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("wine"))
        .find(|wine| wine.is_file())
}

/// `MELOET_WINE_PLUGHOST_EXE` when it is set, else the first of the usual places that has it.
fn find_exe(chosen: Option<OsString>, meloet: &Path) -> Option<PathBuf> {
    if let Some(chosen) = chosen.filter(|c| !c.is_empty()) {
        return Some(PathBuf::from(chosen));
    }
    let dir = meloet.parent()?;
    [
        dir.join(EXE),
        dir.join("..")
            .join("lib")
            .join("meloet")
            .join("wine")
            .join(EXE),
    ]
    .into_iter()
    .find(|exe| exe.is_file())
}

/// What `wine --version` says, when it is a Wine meloet runs plugins under.
fn version_of(wine: &Path) -> Result<String, String> {
    let mut command = Command::new(wine);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Also keeps the wrapper of Debian's `wine` from looking for a 32-bit Wine.
        .env("WINEDEBUG", "-all");
    let mut child = launch::spawn(&mut command).map_err(|e| format!("{}: {e}", wine.display()))?;
    let out = child.stdout.take();
    let status = finish(child, VERSION_WAIT).map_err(|e| format!("wine --version: {e}"))?;
    let mut said = String::new();
    if let Some(mut out) = out {
        let _ = io::Read::read_to_string(&mut out, &mut said);
    }
    let said = said.lines().next().unwrap_or_default().trim().to_owned();
    if !status.success() {
        return Err(format!("wine --version: {status}"));
    }
    match version_number(&said) {
        Some(number) if number >= OLDEST => Ok(said),
        Some(_) => Err(format!(
            "{said} is older than Wine {}.{}",
            OLDEST.0, OLDEST.1
        )),
        None => Err(format!("wine --version said {said:?}")),
    }
}

/// The major and minor number of what `wine --version` says: `wine-11.0`,
/// `wine-12.0-rc1`, `wine-10.0 (Staging)`, `wine-9.0 (Ubuntu 9.0~repack-4build3)`.
fn version_number(said: &str) -> Option<(u32, u32)> {
    let rest = said.trim().strip_prefix("wine-")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(rest.len());
    let mut parts = rest[..end].split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |minor| minor.parse().ok())?;
    Some((major, minor))
}

/// The folders of the users of a prefix (`drive_c/users`) but `Public`; `None` when there is
/// no such folder yet.
fn users_in(users: &Path) -> Option<Vec<OsString>> {
    let mut found: Vec<OsString> = std::fs::read_dir(users)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.file_name())
        .filter(|name| name != "Public")
        .collect();
    found.sort();
    Some(found)
}

/// The name Wine gives the user's folder of a prefix it makes: the user's name (`USER`), as
/// Wine reads it.
fn wine_user() -> Option<OsString> {
    crate::plugvars::var("USER").filter(|user| !user.is_empty())
}

/// The `wineserver` of this `wine`: beside it, or beside what it links to.
fn server_beside(wine: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(wine).ok();
    [Some(wine), real.as_deref()]
        .into_iter()
        .flatten()
        .map(|wine| wine.with_file_name("wineserver"))
        .find(|server| server.is_file())
}

/// Waits for `child` to end, `limit` at most; kills it then.
fn finish(mut child: Child, limit: Duration) -> io::Result<ExitStatus> {
    let until = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("not done after {} s", limit.as_secs()),
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::temp_dir;

    #[cfg(target_os = "linux")]
    fn script(path: &Path, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_version_is_read_from_what_wine_says() {
        for (said, number) in [
            ("wine-11.0", Some((11, 0))),
            ("wine-11.0\n", Some((11, 0))),
            ("wine-12.0-rc1", Some((12, 0))),
            ("wine-11.21", Some((11, 21))),
            ("wine-10.0 (Staging)", Some((10, 0))),
            ("wine-9.0 (Ubuntu 9.0~repack-4build3)", Some((9, 0))),
            ("wine-12", Some((12, 0))),
            ("wine-", None),
            ("wine-x.0", None),
            ("11.0", None),
            ("", None),
        ] {
            assert_eq!(version_number(said), number, "{said:?}");
        }
        assert!(version_number("wine-11.0").unwrap() >= OLDEST);
        assert!(version_number("wine-10.20").unwrap() < OLDEST);
    }

    #[test]
    fn a_vst3_bundle_with_only_a_windows_library_or_a_single_file_is_of_windows() {
        let root = temp_dir("wine-host-of");
        let bundle = |name: &str, dirs: &[&str]| {
            let path = root.join(name);
            std::fs::create_dir_all(&path).unwrap();
            for dir in dirs {
                std::fs::create_dir_all(path.join("Contents").join(dir)).unwrap();
            }
            path
        };
        let windows = bundle("Windows.vst3", &["x86_64-win"]);
        let both = bundle("Both.vst3", &["x86_64-win", "x86_64-linux"]);
        let linux = bundle("Linux.vst3", &["x86_64-linux"]);
        let empty = bundle("Empty.vst3", &[]);
        let single = root.join("Single.vst3");
        std::fs::write(&single, b"MZ").unwrap();
        let lv2 = bundle("Windows.lv2", &["x86_64-win"]);
        let vst3 = PluginFormat::Vst3;
        assert_eq!(host_of(&windows, vst3), HostKind::Wine);
        assert_eq!(host_of(&single, vst3), HostKind::Wine);
        assert_eq!(host_of(&both, vst3), HostKind::Native);
        assert_eq!(host_of(&linux, vst3), HostKind::Native);
        assert_eq!(host_of(&empty, vst3), HostKind::Native);
        assert_eq!(host_of(&root.join("Gone.vst3"), vst3), HostKind::Native);
        assert_eq!(host_of(&lv2, PluginFormat::Lv2), HostKind::Native);
        assert_eq!(host_of(&single, PluginFormat::Lv2), HostKind::Native);

        // Everything VST3 in meloet's prefix is of Windows.
        let prefix = root.join("prefix");
        let options = WineOptions::new("wine".into(), EXE.into(), prefix);
        let in_prefix = options.places()[0].join("Any.vst3");
        assert_eq!(options.host_of(&in_prefix, vst3), HostKind::Wine);
        assert_eq!(
            options.host_of(&in_prefix, PluginFormat::Lv2),
            HostKind::Native
        );
        assert_eq!(options.host_of(&linux, vst3), HostKind::Native);
        assert_eq!(options.host_of(&windows, vst3), HostKind::Wine);
    }

    #[test]
    fn the_places_are_the_common_folder_and_each_users_own() {
        let root = temp_dir("wine-places");
        let options = WineOptions::new("wine".into(), EXE.into(), root.clone());
        let common = root.join("drive_c/Program Files/Common Files/VST3");
        let own = |user: &str| {
            root.join(format!(
                "drive_c/users/{user}/AppData/Local/Programs/Common/VST3"
            ))
        };
        // Before the prefix is made: the user Wine will make it for.
        let before = options.places();
        assert_eq!(before[0], common);
        let expected = wine_user().map(|user| own(user.to_str().unwrap()));
        assert_eq!(before.get(1), expected.as_ref());
        assert_eq!(before.len(), 1 + usize::from(expected.is_some()));

        for user in ["zoe", "Public", "amy"] {
            std::fs::create_dir_all(root.join("drive_c/users").join(user)).unwrap();
        }
        std::fs::write(root.join("drive_c/users/notes.txt"), b"").unwrap();
        assert_eq!(options.places(), [common, own("amy"), own("zoe")]);
    }

    #[test]
    fn wine_and_the_windows_host_are_the_chosen_ones_else_the_usual() {
        let root = temp_dir("wine-find");
        let first = root.join("first");
        let second = root.join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(second.join("wine")).unwrap();
        std::fs::write(first.join("wine"), b"").unwrap();
        let path = std::env::join_paths([Path::new("relative"), &second, &first]).unwrap();
        assert_eq!(
            find_wine(Some("/opt/wine/bin/wine".into()), Some(path.clone())),
            Some(PathBuf::from("/opt/wine/bin/wine"))
        );
        // `second/wine` is a folder.
        assert_eq!(
            find_wine(Some("".into()), Some(path)),
            Some(first.join("wine"))
        );
        assert_eq!(find_wine(None, Some(second.clone().into_os_string())), None);
        assert_eq!(find_wine(None, None), None);

        let bin = root.join("usr").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let meloet = bin.join("meloet");
        assert_eq!(
            find_exe(Some("/x/meloet-plughost.exe".into()), &meloet),
            Some(PathBuf::from("/x/meloet-plughost.exe"))
        );
        assert_eq!(find_exe(None, &meloet), None);
        let installed = root.join("usr/lib/meloet/wine").join(EXE);
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        std::fs::write(&installed, b"MZ").unwrap();
        assert_eq!(
            find_exe(Some("".into()), &meloet),
            Some(bin.join("..").join("lib/meloet/wine").join(EXE))
        );
        std::fs::write(bin.join(EXE), b"MZ").unwrap();
        assert_eq!(find_exe(None, &meloet), Some(bin.join(EXE)));
    }

    /// Wine and the Windows host are only looked for, unless `MELOET_WINE_HOST=0`: nothing of
    /// Wine runs before `usable` is first asked, which runs `wine --version` once for every
    /// clone; a Wine older than 11.0 is found but not usable; with no Windows host, or no
    /// `wine` there, there is none.
    #[cfg(target_os = "linux")]
    #[test]
    fn wine_is_found_unless_switched_off_and_asked_its_version_only_when_needed() {
        let root = temp_dir("wine-switch");
        let asked = root.join("asked");
        let wine = |name: &str, version: &str| {
            let path = root.join(name).join("wine");
            let asked = asked.display();
            script(
                &path,
                &format!("#!/bin/sh\necho \"$*\" >> '{asked}'\necho {version}\necho noise >&2\n"),
            );
            path.into_os_string()
        };
        let new = wine("new", "wine-11.0");
        let old = wine("old", "'wine-10.0 (Staging)'");
        let exe = root.join(EXE);
        std::fs::write(&exe, b"MZ").unwrap();
        let exe = exe.into_os_string();
        let vars = |switch: Option<&str>, wine: &OsString, exe: Option<&OsString>| {
            let switch = switch.map(OsString::from);
            let wine = wine.clone();
            let exe = exe.cloned();
            move |name: &str| match name {
                SWITCH => switch.clone(),
                WINE_VAR => Some(wine.clone()),
                EXE_VAR => exe.clone(),
                _ => None,
            }
        };
        assert!(WineOptions::from_vars(vars(Some("0"), &new, Some(&exe))).is_none());
        let prefix = meloet_os::dirs::wine_prefix_dir();
        for switch in [None, Some(""), Some("1"), Some("yes")] {
            let found = WineOptions::from_vars(vars(switch, &new, Some(&exe)));
            assert_eq!(
                found.map(|w| (w.wine, w.exe, w.prefix, w.own)),
                prefix
                    .clone()
                    .map(|prefix| (new.clone().into(), exe.clone().into(), prefix, true)),
                "{switch:?}"
            );
        }
        assert!(!asked.exists(), "no wine was run to find it");

        let found = WineOptions::from_vars(vars(None, &new, Some(&exe))).unwrap();
        assert_eq!(found.usable(), Ok("wine-11.0"));
        assert_eq!(found.clone().usable(), Ok("wine-11.0"));
        assert_eq!(std::fs::read_to_string(&asked).unwrap(), "--version\n");

        let old = WineOptions::from_vars(vars(None, &old, Some(&exe))).unwrap();
        let too_old = old.usable();
        assert!(
            too_old
                .as_ref()
                .is_err_and(|why| why.contains("older than Wine 11.0")),
            "{too_old:?}"
        );
        assert_eq!(old.prepare(), too_old.map(|_| ()), "nothing is made for it");

        // meloet's own folder in the tests holds no Windows host.
        assert!(WineOptions::from_vars(vars(None, &new, None)).is_none());
        let gone = root.join("gone.exe").into_os_string();
        assert!(WineOptions::from_vars(vars(None, &new, Some(&gone))).is_none());
        let missing = root.join("none").join("wine").into_os_string();
        assert!(WineOptions::from_vars(vars(None, &missing, Some(&exe))).is_none());

        let kept = root.join("kept");
        let with_kept = |name: &str| match name {
            PREFIX_VAR => Some(kept.clone().into_os_string()),
            name => vars(None, &new, Some(&exe))(name),
        };
        let found = WineOptions::from_vars(with_kept).unwrap();
        assert_eq!((found.prefix.as_path(), found.own), (kept.as_path(), false));
        assert!(!found.prefix_is_there());
        std::fs::create_dir_all(kept.join("drive_c")).unwrap();
        assert!(found.prefix_is_there());
    }

    /// The prefix is made with `wineboot -u` for 64 bits once for a Wine; its places and its
    /// marker are made, and the Wine server of this Wine is started to stay, once the one
    /// `wineboot` began has ended; a clone or a second call does nothing more; another Wine
    /// brings the prefix up to it.
    /// A prefix the person keeps (`MELOET_WINE_PREFIX`) is never booted or written to; one
    /// without `drive_c` is not used.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_kept_prefix_is_used_as_it_is() {
        let root = temp_dir("wine-kept");
        let said = root.join("said");
        let bin = root.join("bin");
        let said_text = said.display();
        for name in ["wine", "wineserver"] {
            script(
                &bin.join(name),
                &format!("#!/bin/sh\necho \"{name} $*\" >> '{said_text}'\nexit 2\n"),
            );
        }
        let kept = |prefix: PathBuf| {
            WineOptions::new(bin.join("wine"), EXE.into(), prefix)
                .in_kept_prefix()
                .said("wine-12.0")
        };

        let bare = root.join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        assert!(kept(bare.clone()).prepare().is_err());
        assert!(
            !said.exists(),
            "nothing was run for a prefix without drive_c"
        );

        let prefix = root.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        assert_eq!(kept(prefix.clone()).prepare(), Ok(()));
        let lines = std::fs::read_to_string(&said).unwrap();
        assert_eq!(lines.lines().collect::<Vec<_>>(), ["wineserver -p30"]);
        assert!(!prefix.join(MARKER).exists());
        assert_eq!(
            std::fs::read_dir(prefix.join("drive_c")).unwrap().count(),
            0,
            "no folder was made in it"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_prefix_is_made_ready_once_for_each_wine() {
        let root = temp_dir("wine-prepare");
        let said = root.join("said");
        let prefix = root.join("prefix");
        let bin = root.join("bin");
        let said_text = said.display();
        script(
            &bin.join("wine"),
            &format!(
                "#!/bin/sh\n\
                 echo \"wine $* $WINEARCH|$WINEPREFIX|$WINEDEBUG|$WINEDLLOVERRIDES\" >> '{said_text}'\n\
                 mkdir -p \"$WINEPREFIX/drive_c/users/someone\"\n"
            ),
        );
        script(
            &bin.join("wineserver"),
            &format!("#!/bin/sh\necho \"wineserver $* $WINEPREFIX\" >> '{said_text}'\nexit 2\n"),
        );
        let options =
            WineOptions::new(bin.join("wine"), EXE.into(), prefix.clone()).said("wine-11.0");
        let p = prefix.display();
        let overrides = "mscoree,mshtml=;winemenubuilder.exe=d";
        let boot = format!("wine wineboot -u win64|{p}|-all|{overrides}");
        let wait = format!("wineserver -w {p}");
        let server = format!("wineserver -p30 {p}");
        let lines = || -> Vec<String> {
            std::fs::read_to_string(&said)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect()
        };

        assert_eq!(options.prepare(), Ok(()));
        assert_eq!(lines(), [boot.clone(), wait.clone(), server.clone()]);
        let places = options.places();
        assert_eq!(places.len(), 2, "{places:?}");
        assert!(places.iter().all(|place| place.is_dir()), "{places:?}");
        let marker: Marker =
            serde_json::from_slice(&std::fs::read(prefix.join(MARKER)).unwrap()).unwrap();
        assert_eq!(marker.wine, "wine-11.0");

        assert_eq!(options.clone().prepare(), Ok(()));
        assert_eq!(lines().len(), 3, "a clone shares that it is ready");

        // The next run of meloet with the same Wine only starts the server.
        let again =
            WineOptions::new(bin.join("wine"), EXE.into(), prefix.clone()).said("wine-11.0");
        assert_eq!(again.prepare(), Ok(()));
        assert_eq!(&lines()[3..], std::slice::from_ref(&server));

        let newer =
            WineOptions::new(bin.join("wine"), EXE.into(), prefix.clone()).said("wine-12.0");
        assert_eq!(newer.prepare(), Ok(()));
        assert_eq!(lines()[4..], [boot, wait, server]);
        let marker: Marker =
            serde_json::from_slice(&std::fs::read(prefix.join(MARKER)).unwrap()).unwrap();
        assert_eq!(marker.wine, "wine-12.0");
    }

    /// A `wineboot` that fails leaves the prefix not ready, and the next call answers so
    /// without running it again.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_prefix_that_cannot_be_made_is_not_tried_again_in_a_run() {
        let root = temp_dir("wine-prepare-fails");
        let said = root.join("said");
        let wine = root.join("bin").join("wine");
        script(
            &wine,
            &format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 3\n", said.display()),
        );
        let options = WineOptions::new(wine, EXE.into(), root.join("prefix")).said("wine-11.0");
        let first = options.prepare();
        assert!(
            first.as_ref().is_err_and(|why| why.contains("wineboot")),
            "{first:?}"
        );
        assert_eq!(options.prepare(), first);
        assert_eq!(std::fs::read_to_string(&said).unwrap(), "wineboot -u\n");
        assert!(!root.join("prefix").join(MARKER).exists());
    }

    /// Wine's programs get what the host processes and the scans get.
    #[cfg(target_os = "linux")]
    #[test]
    fn wines_programs_get_the_environment_of_the_hosts() {
        let options = WineOptions::new(
            "/usr/bin/wine".into(),
            "/x/meloet-plughost.exe".into(),
            "/home/u/.local/share/meloet/wine".into(),
        );
        let (_ours, theirs) = meloet_plugin::launch::Channel::pair().unwrap();
        let scan =
            super::super::os::wine::scan_command(&options, Path::new("/p/A.vst3"), &[], &theirs)
                .unwrap();
        let hosts: Vec<(OsString, OsString)> = (scan.get_envs())
            .filter(|(name, _)| name.to_str().is_some_and(|name| name.starts_with("WINE")))
            .map(|(name, value)| (name.to_owned(), value.unwrap_or_default().to_owned()))
            .collect();
        let mut ours: Vec<(OsString, OsString)> = (options.env().into_iter())
            .map(|(name, value)| (OsString::from(name), value))
            .collect();
        ours.sort();
        assert_eq!(hosts, ours);
    }
}
