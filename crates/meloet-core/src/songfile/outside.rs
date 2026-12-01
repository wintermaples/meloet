//! Round 14 X2 in the song file (still version 7): a track's instrument
//! `{"kind": "outside", "port": "reface DX:reface DX MIDI 1", "name": "reface DX",
//! "channel": 9, "earlyMs": 12}`. `channel` and `earlyMs` are left out at 0. A meloet from
//! before this takes the track for the sine wave; one without a port reads as the sine wave
//! too. The port is kept as it was read, whether or not this PC has it.

use meloet_model::{OUTSIDE_EARLY_MAX_MS, OutsideRef};

use super::{Fields, kept_fields, kept_of, take_number, take_text, text};

pub(super) const KIND_OUTSIDE: &str = "outside";

pub(super) fn outside_fields(o: &OutsideRef) -> Fields {
    let mut fields = kept_fields(&o.kept);
    fields.insert("port".into(), text(&o.port));
    fields.insert("name".into(), text(&o.name));
    if o.channel != 0 {
        fields.insert("channel".into(), o.channel.into());
    }
    if o.early_ms != 0 {
        fields.insert("earlyMs".into(), o.early_ms.into());
    }
    fields
}

pub(super) fn outside_of(mut fields: Fields) -> Option<OutsideRef> {
    let port = take_text(&mut fields, "port").filter(|p| !p.is_empty())?;
    let name = take_text(&mut fields, "name").unwrap_or_else(|| port.clone());
    let channel = take_number::<u8>(&mut fields, "channel")
        .unwrap_or(0)
        .min(15);
    let early_ms =
        (take_number::<u16>(&mut fields, "earlyMs").unwrap_or(0)).min(OUTSIDE_EARLY_MAX_MS);
    Some(OutsideRef {
        port: port.into(),
        name: name.into(),
        channel,
        early_ms,
        kept: kept_of(fields),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};

    use meloet_model::{InstrumentRef, Kept, Language, OutsideRef, Song, edit};

    use super::super::{decode, encode};

    fn song(o: OutsideRef) -> Song {
        let mut song = Song::new_default();
        let outside = InstrumentRef::Outside(Arc::new(o));
        let (e, _) = edit::add_track(&song.doc, None, outside, Language::Ja).unwrap();
        song.doc = e.doc;
        song
    }

    fn instrument(song: &Song) -> Value {
        let v: Value = serde_json::from_slice(&encode(song)).unwrap();
        v["song"]["tracks"][1]["instrument"].clone()
    }

    #[test]
    fn it_comes_back_as_it_was_and_zeros_are_left_out() {
        let o = OutsideRef {
            channel: 9,
            early_ms: 12,
            ..OutsideRef::new("reface DX:reface DX MIDI 1", "reface DX")
        };
        let saved = song(o.clone());
        assert_eq!(
            instrument(&saved),
            json!({"kind": "outside", "port": "reface DX:reface DX MIDI 1",
                   "name": "reface DX", "channel": 9, "earlyMs": 12})
        );
        let read = decode(&encode(&saved)).unwrap();
        assert_eq!(
            read.doc.tracks[1].instrument,
            InstrumentRef::Outside(Arc::new(o))
        );
        let plain = song(OutsideRef::new("Synth:In", "Synth"));
        assert_eq!(
            instrument(&plain),
            json!({"kind": "outside", "port": "Synth:In", "name": "Synth"})
        );
    }

    #[test]
    fn without_a_port_it_is_the_sine_wave_and_unknown_fields_are_kept() {
        let saved = song(OutsideRef::new("Synth:In", "Synth"));
        let mut v: Value = serde_json::from_slice(&encode(&saved)).unwrap();
        v["song"]["tracks"][1]["instrument"]["shine"] = json!(3);
        v["song"]["tracks"][1]["instrument"]["channel"] = json!(99);
        let read = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        let InstrumentRef::Outside(o) = &read.doc.tracks[1].instrument else {
            panic!("an outside device");
        };
        assert_eq!(o.channel, 15);
        assert_eq!(o.kept, Kept::new(r#"{"shine":3}"#));
        assert_eq!(instrument(&read)["shine"], 3);
        let instrument = &mut v["song"]["tracks"][1]["instrument"];
        instrument.as_object_mut().unwrap().remove("port");
        let read = decode(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(read.doc.tracks[1].instrument, InstrumentRef::SINE);
    }
}
