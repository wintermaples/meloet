//! Round 14 X6 in the song file (still version 7): a track's instrument
//! `{"kind": "sfz", "file": "Upright.sfz", "sha256": "<hex>", "name": "Upright", "kit": true}`;
//! `kit` is left out when false. As for an SF2 preset, the file's name ties the song to the
//! file, and it is kept as it was read whether or not this PC has it. A meloet from before
//! this takes the track for the sine wave.

use meloet_model::SfzRef;

use super::{Fields, kept_fields, kept_of, take_text, text};

pub(super) const KIND_SFZ: &str = "sfz";

pub(super) fn sfz_fields(sfz: &SfzRef) -> Fields {
    let mut fields = kept_fields(&sfz.kept);
    fields.insert("file".into(), text(&sfz.file));
    fields.insert("sha256".into(), text(&sfz.sha256));
    fields.insert("name".into(), text(&sfz.name));
    if sfz.kit {
        fields.insert("kit".into(), true.into());
    }
    fields
}

/// `None` without the name of the file.
pub(super) fn sfz_of(mut fields: Fields) -> Option<SfzRef> {
    let file = take_text(&mut fields, "file").filter(|file| !file.is_empty())?;
    let kit = fields
        .remove("kit")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut word = |name| take_text(&mut fields, name).unwrap_or_default();
    let (sha256, name) = (word("sha256"), word("name"));
    let name = if name.is_empty() {
        file.strip_suffix(".sfz").unwrap_or(&file).to_owned()
    } else {
        name
    };
    Some(SfzRef {
        file: file.into(),
        sha256: sha256.into(),
        name: name.into(),
        kit,
        kept: kept_of(fields),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use meloet_model::{InstrumentRef, Kept, SfzRef, Song};

    use super::super::{decode, encode};

    fn with_sfz(kit: bool) -> (Song, InstrumentRef) {
        let mut song = Song::new_default();
        let sfz = InstrumentRef::Sfz(Arc::new(SfzRef {
            file: "Room Kit.sfz".into(),
            sha256: "ab".repeat(32).into(),
            name: "Room Kit".into(),
            kit,
            kept: Kept::NONE,
        }));
        let mut t = meloet_model::Track::clone(&song.doc.tracks[0]);
        t.instrument = sfz.clone();
        song.doc.tracks[0] = Arc::new(t);
        (song, sfz)
    }

    #[test]
    fn an_sfz_instrument_comes_back_as_it_was() {
        for kit in [true, false] {
            let (song, sfz) = with_sfz(kit);
            let bytes = encode(&song);
            let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let mut want = json!({"kind": "sfz", "file": "Room Kit.sfz",
                                  "sha256": "ab".repeat(32), "name": "Room Kit"});
            if kit {
                want["kit"] = true.into();
            }
            assert_eq!(v["song"]["tracks"][0]["instrument"], want);
            assert_eq!(decode(&bytes).unwrap().doc.tracks[0].instrument, sfz);
        }
    }

    #[test]
    fn fields_of_a_later_meloet_are_kept_and_no_file_is_the_sine() {
        let (song, _) = with_sfz(false);
        let mut v: serde_json::Value = serde_json::from_slice(&encode(&song)).unwrap();
        v["song"]["tracks"][0]["instrument"]["later"] = json!({"x": 1});
        let read = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        let again: serde_json::Value = serde_json::from_slice(&encode(&read)).unwrap();
        assert_eq!(
            again["song"]["tracks"][0]["instrument"]["later"],
            json!({"x": 1})
        );
        v["song"]["tracks"][0]["instrument"] = json!({"kind": "sfz", "name": "x"});
        let read = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(read.doc.tracks[0].instrument, InstrumentRef::SINE);
    }
}
