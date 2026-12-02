//! Round 14 M1 in the song file: the returns after B, the sends to them, the sends taken
//! before the fader, and the outputs of tracks and folders. All are left out at their
//! default, so a song with the two returns and nothing chosen is written as before; a meloet
//! of version 7 that does not know them skips them, and the song opens with its two returns.
//!
//! - `mixer.returns` has `"c"` to `"h"` beside `"a"` and `"b"`, each as they are.
//! - A track's `sends` has `"c"` to `"h"` (a number; −∞ is left out), and the track has
//!   `"sendsPre": ["a", "c"]`, the sends taken before the fader.
//! - `"output": "master"` or `"output": 40` (a folder's id) on a track that does not go where
//!   it would by itself, and `"output": 40` on a folder whose bus goes to another folder's.
//!
//! What a song may not have is mended as `meloet_model::mixer::mend_routing` does.

use meloet_model::folders::FolderId;
use meloet_model::{Bus, OutTo, SendsPre};

use super::bus_name;

pub(super) fn bus_named(name: &str) -> Option<Bus> {
    Bus::ALL.into_iter().find(|b| bus_name(*b) == name)
}

/// `None` when no send is taken before the fader.
pub(super) fn sends_pre_file(pre: &SendsPre) -> Option<serde_json::Value> {
    let names: Vec<&str> = (Bus::ALL.into_iter())
        .filter(|b| pre[b.index()])
        .map(bus_name)
        .collect();
    (!names.is_empty()).then(|| serde_json::json!(names))
}

/// A list that is not understood, and a name in it that is no bus's: after the fader.
pub(super) fn sends_pre_of(value: Option<serde_json::Value>) -> SendsPre {
    let mut pre = SendsPre::default();
    let names = value.and_then(|v| serde_json::from_value::<Vec<String>>(v).ok());
    for bus in names.iter().flatten().filter_map(|n| bus_named(n)) {
        pre[bus.index()] = true;
    }
    pre
}

pub(super) fn output_file(output: Option<OutTo>) -> Option<serde_json::Value> {
    Some(match output? {
        OutTo::Master => serde_json::json!("master"),
        OutTo::Folder(id) => serde_json::json!(id.0),
    })
}

/// What is not understood: where the track goes by itself.
pub(super) fn output_of(value: Option<serde_json::Value>) -> Option<OutTo> {
    let value = value?;
    if value.as_str() == Some("master") {
        return Some(OutTo::Master);
    }
    let id = u32::try_from(value.as_u64()?).ok()?;
    Some(OutTo::Folder(FolderId(id)))
}
