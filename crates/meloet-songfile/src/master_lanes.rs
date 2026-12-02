//! The lanes of the master in the song file (still version 7): `"mixer": {"master": {…,
//! "automation": [lane]}}`, lanes as a track's, of `{"kind": "volume"}` only, left out when
//! there are none. A lane of the master that cannot be breaks the song as a track's lane
//! does.

use std::sync::Arc;

use meloet_model::{AutoTarget, Lane, LaneId};

use super::LaneFile;

/// The master's folded lane in the session's list of folded lanes.
pub(super) fn master_fold_file() -> serde_json::Value {
    serde_json::json!({"master": true, "target": {"kind": "volume"}})
}

/// Whether `folded` of the session's list is the master's lane, which `doc` has.
pub(super) fn is_master_fold(folded: &serde_json::Value, doc: &meloet_model::Doc) -> bool {
    *folded == master_fold_file() && !doc.master_lanes.is_empty()
}

pub(super) fn master_lanes_file(lanes: &[Arc<Lane>]) -> Vec<serde_json::Value> {
    (lanes.iter())
        .filter(|l| l.target == AutoTarget::Volume)
        .map(|l| {
            let file = LaneFile::new(serde_json::json!({"kind": "volume"}), l);
            serde_json::to_value(file).expect("a lane always serializes")
        })
        .collect()
}

/// The master's lanes, each with an id from `next_id`. A lane of another target, or one not
/// understood, is skipped. `None` for two lanes of the volume, and for points or curves that
/// cannot be (`LaneFile::points`).
pub(super) fn master_lanes_of(
    files: Vec<serde_json::Value>,
    next_id: &mut u32,
) -> Option<Vec<Arc<Lane>>> {
    let mut lanes: Vec<Arc<Lane>> = Vec::new();
    for value in files {
        let Ok(file) = serde_json::from_value::<LaneFile>(value) else {
            continue;
        };
        if file.target.get("kind").and_then(|k| k.as_str()) != Some("volume") {
            continue;
        }
        if !lanes.is_empty() {
            return None;
        }
        let points = file.points(false)?;
        let id = LaneId(*next_id);
        *next_id = next_id.checked_add(1)?;
        lanes.push(Arc::new(Lane {
            id,
            target: AutoTarget::Volume,
            step: false,
            points: points.into(),
            resting: file.resting,
        }));
    }
    Some(lanes)
}
