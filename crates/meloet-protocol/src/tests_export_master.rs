//! 「マスター」 of a 「トラックごと」 export, 「通さない」 or 「通す」.

use serde_json::{Value, json};

use super::*;

fn both_ways<T>(v: T, json: Value)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(&v).unwrap(), json);
    assert_eq!(serde_json::from_value::<T>(json).unwrap(), v);
}

#[test]
fn the_master_of_a_per_track_export() {
    assert_eq!(ExportMaster::default(), ExportMaster::Without);
    both_ways(ExportMaster::Without, json!("without"));
    both_ways(ExportMaster::Through, json!("through"));
    both_ways(
        Command::Export(ExportCommand::SetExport {
            change: ExportChange::Master {
                master: ExportMaster::Through,
            },
        }),
        json!({"type": "setExport", "change": {"kind": "master", "master": "through"}}),
    );
}
