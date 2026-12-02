use std::ffi::OsString;
use std::path::PathBuf;

/// The places plugins usually are on Linux, in the order the settings list them: LV2 (and
/// what `LV2_PATH` names), then VST3. CLAP's places are not here (20-9). They cannot be
/// removed; the places a person adds are kept in the settings.
pub fn default_places(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let home = var("HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut places: Vec<PathBuf> = Vec::new();
    let mut add = |place: PathBuf| {
        if place.is_absolute() && !places.contains(&place) {
            places.push(place);
        }
    };
    if let Some(home) = &home {
        add(home.join(".lv2"));
    }
    add(PathBuf::from("/usr/lib/lv2"));
    add(PathBuf::from("/usr/local/lib/lv2"));
    if let Some(paths) = var("LV2_PATH") {
        std::env::split_paths(&paths).for_each(&mut add);
    }
    if let Some(home) = &home {
        add(home.join(".vst3"));
    }
    add(PathBuf::from("/usr/lib/vst3"));
    add(PathBuf::from("/usr/local/lib/vst3"));
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn default_places_are_lv2_then_vst3() {
        let places = default_places(env(&[("HOME", "/home/me")]));
        let expected = [
            "/home/me/.lv2",
            "/usr/lib/lv2",
            "/usr/local/lib/lv2",
            "/home/me/.vst3",
            "/usr/lib/vst3",
            "/usr/local/lib/vst3",
        ];
        assert_eq!(places, expected.map(PathBuf::from));
    }

    #[test]
    fn lv2_path_adds_its_places_once() {
        let vars = [
            ("HOME", "/home/me"),
            ("LV2_PATH", "/opt/lv2:/usr/lib/lv2::relative:/srv/lv2"),
        ];
        let places = default_places(env(&vars));
        let expected = [
            "/home/me/.lv2",
            "/usr/lib/lv2",
            "/usr/local/lib/lv2",
            "/opt/lv2",
            "/srv/lv2",
            "/home/me/.vst3",
            "/usr/lib/vst3",
            "/usr/local/lib/vst3",
        ];
        assert_eq!(places, expected.map(PathBuf::from));
        assert!(places.iter().all(|p| !p.to_string_lossy().contains("clap")));
    }
}
