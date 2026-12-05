use std::ffi::OsString;
use std::path::PathBuf;

/// The places VST3 plugins are on Windows, in Steinberg's order ("Plug-in Locations" of the
/// VST3 documentation): this user's (`<local app data>\Programs\Common\VST3`), then every
/// user's (`Common Files\VST3` of the 64-bit Program Files). Not the 32-bit `Common Files`:
/// meloet is 64-bit and cannot load what is there. Not `VST3` beside meloet's program either
/// (the SDK's third place): what meloet brings is not plugins. LV2 has no place here: it is
/// not read on Windows. The folders come from Windows, not from variables, so `_` reads
/// nothing.
pub fn default_places(_: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    vst3_places(
        meloet_os::dirs::user_common_files_dir(),
        meloet_os::dirs::common_files_dir(),
    )
}

fn vst3_places(user: Option<PathBuf>, all: Option<PathBuf>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    for common in [user, all].into_iter().flatten() {
        let place = common.join("VST3");
        if place.is_absolute() && !places.contains(&place) {
            places.push(place);
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn this_users_place_comes_before_every_users() {
        let user = Some(PathBuf::from(r"C:\Users\me\AppData\Local\Programs\Common"));
        let all = Some(PathBuf::from(r"C:\Program Files\Common Files"));
        assert_eq!(
            vst3_places(user.clone(), all.clone()),
            [
                r"C:\Users\me\AppData\Local\Programs\Common\VST3",
                r"C:\Program Files\Common Files\VST3",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(vst3_places(None, all.clone()).len(), 1);
        assert_eq!(vst3_places(all.clone(), all).len(), 1, "once");
        assert!(vst3_places(Some("relative".into()), None).is_empty());
    }

    /// The places of this PC, as `%CommonProgramFiles%` and `%LOCALAPPDATA%` name them.
    #[test]
    fn the_places_of_this_pc_are_the_ones_its_session_names() {
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let places = default_places(|_| None);
        assert_eq!(places.len(), 2, "{places:?}");
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let user = Path::new(&local).join(r"Programs\Common\VST3");
            assert_eq!(real(&places[0]), real(&user));
        }
        if let Some(common) = std::env::var_os("CommonProgramFiles") {
            assert_eq!(real(&places[1]), real(&Path::new(&common).join("VST3")));
        }
    }
}
