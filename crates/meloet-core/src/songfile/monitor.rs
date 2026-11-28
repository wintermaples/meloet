//! Round 13 V2 in the song file (still version 7): `"session": {"monitorEffects": [{"track": 6,
//! "reverb": 30, "brightness": -1.5}]}`, 「効果 ▾」 of the vocal tracks that have one on
//! (whole percent, dB by tenths). Left out when no track has one; an entry that is not
//! understood, names no vocal track or holds nothing is skipped.

use std::collections::BTreeMap;

use meloet_model::{Doc, MonitorFx, TrackId};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct MonitorFxFile {
    track: u32,
    reverb: u8,
    brightness: f32,
}

fn vocal(doc: &Doc, id: TrackId) -> bool {
    doc.track(id).is_some_and(|t| t.kind.is_vocal())
}

pub(super) fn monitor_fx_file(
    kept: &BTreeMap<TrackId, MonitorFx>,
    doc: &Doc,
) -> Vec<serde_json::Value> {
    (kept.iter())
        .filter(|(id, fx)| !fx.is_off() && vocal(doc, **id))
        .map(|(id, fx)| {
            let file = MonitorFxFile {
                track: id.0,
                reverb: fx.reverb_percent(),
                brightness: fx.brightness_db(),
            };
            serde_json::to_value(file).expect("monitor effects always serialize")
        })
        .collect()
}

pub(super) fn monitor_fx_of(
    entries: Vec<serde_json::Value>,
    doc: &Doc,
) -> BTreeMap<TrackId, MonitorFx> {
    (entries.into_iter())
        .filter_map(|v| {
            let file: MonitorFxFile = serde_json::from_value(v).ok()?;
            let id = TrackId(file.track);
            let fx = MonitorFx::new(f32::from(file.reverb), file.brightness);
            (vocal(doc, id) && !fx.is_off()).then_some((id, fx))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use meloet_model::{MonitorFx, TrackId};
    use serde_json::{Value, json};

    use super::super::vocal_tests::vocal_song;
    use super::super::{decode, encode};

    const VOCAL: TrackId = TrackId(40);

    #[test]
    fn monitor_effects_are_saved_and_read_back_and_left_out_when_off() {
        let plain: Value = serde_json::from_slice(&encode(&vocal_song())).unwrap();
        assert_eq!(plain["session"].get("monitorEffects"), None);

        let mut song = vocal_song();
        let kept = &mut song.session.monitor_fx;
        kept.insert(VOCAL, MonitorFx::new(30.0, -1.5));
        // A keys track and a track that is gone are not written.
        kept.insert(TrackId(1), MonitorFx::new(50.0, 0.0));
        kept.insert(TrackId(999), MonitorFx::new(50.0, 0.0));
        let bytes = encode(&song);
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            v["session"]["monitorEffects"],
            json!([{"track": 40, "reverb": 30, "brightness": -1.5}])
        );
        let back = decode(&bytes).unwrap();
        let want = [(VOCAL, MonitorFx::new(30.0, -1.5))].into_iter().collect();
        assert_eq!(back.session.monitor_fx, want);
        assert_eq!(back.doc, song.doc);
    }

    #[test]
    fn entries_that_are_not_understood_are_skipped() {
        let mut v: Value = serde_json::from_slice(&encode(&vocal_song())).unwrap();
        v["session"]["monitorEffects"] = json!([
            {"track": 40, "reverb": 1000, "brightness": 0.0},
            {"track": 1, "reverb": 20, "brightness": 0.0},
            {"track": 40},
            "reverb",
            {"track": 40, "reverb": 0, "brightness": 0.04},
            {"track": 40, "reverb": 12, "brightness": 9.0},
        ]);
        let song = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        let want = [(VOCAL, MonitorFx::new(12.0, 6.0))].into_iter().collect();
        assert_eq!(song.session.monitor_fx, want);
    }
}
