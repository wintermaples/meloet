use super::*;
use crate::automation::{add_lane, add_point};
use crate::mixer::{self, StripId};
use crate::{Language, edit};

const ALLOWED: [EffectKind; 7] = [
    EffectKind::Gate,
    EffectKind::DeEsser,
    EffectKind::Eq4,
    EffectKind::Compressor,
    EffectKind::Saturation,
    EffectKind::Reverb,
    EffectKind::Delay,
];

fn links() -> impl Iterator<Item = (VoicePreset, &'static VoiceLink)> {
    VoicePreset::ALL
        .into_iter()
        .flat_map(|p| p.chain().iter().map(move |l| (p, l)))
}

/// The data test of the chains: short, each kind once, from the effects the spec allows, every
/// parameter named once and inside its range.
#[test]
fn every_chain_is_short_and_names_each_parameter_of_its_effects_once() {
    assert_eq!(
        VoicePreset::ALL.map(VoicePreset::name),
        ["clear", "gentle", "radio", "hall", "rap"]
    );
    for preset in VoicePreset::ALL {
        assert_eq!(VoicePreset::from_name(preset.name()), Some(preset));
        let chain = preset.chain();
        assert!((1..=CHAIN_MAX).contains(&chain.len()), "{preset:?}");
        for (i, link) in chain.iter().enumerate() {
            assert!(ALLOWED.contains(&link.kind), "{preset:?} {:?}", link.kind);
            assert!(
                chain[..i].iter().all(|l| l.kind != link.kind),
                "{preset:?}: a kind once"
            );
            let kept = (0..link.kind.params().len() as u32)
                .filter(|&at| !link.kind.left_out_at_default(at))
                .count();
            for (at, spec) in link.kind.params().iter().enumerate() {
                if link.kind.left_out_at_default(at as u32) {
                    continue;
                }
                let named: Vec<f32> = (link.values.iter())
                    .filter(|(name, _)| *name == spec.name)
                    .map(|&(_, v)| v)
                    .collect();
                assert_eq!(named.len(), 1, "{preset:?} {:?} {}", link.kind, spec.name);
                assert_eq!(spec.clamp(named[0]), named[0], "{preset:?} {}", spec.name);
            }
            assert_eq!(link.values.len(), kept, "{preset:?}");
        }
    }
    assert_eq!(VoicePreset::from_name("opera"), None);
}

#[test]
fn the_amount_of_a_strength() {
    assert_eq!(amount(0), 0.0);
    assert_eq!(amount(30), 0.5);
    assert_eq!(amount(STRENGTH_DEFAULT), 1.0);
    assert_eq!(amount(80), 1.25);
    assert_eq!(amount(STRENGTH_MAX), 1.5);
    assert_eq!(amount(200), 1.5);
    for s in 0..STRENGTH_MAX {
        assert!(amount(s) < amount(s + 1));
    }
}

#[test]
fn sixty_is_as_written_and_zero_is_the_value_that_does_nothing() {
    for (preset, link) in links() {
        assert_eq!(
            link.values_at(STRENGTH_DEFAULT),
            link.written(),
            "{preset:?}"
        );
        let zero = link.values_at(0);
        for (at, (&v, &w)) in (0u32..).zip(zero.iter().zip(&link.written())) {
            let want = neutral(link.kind, at).unwrap_or(w);
            assert_eq!(v, want, "{preset:?} {:?} {at}", link.kind);
        }
    }
}

#[test]
fn a_stronger_strength_goes_further_from_doing_nothing() {
    for (preset, link) in links() {
        let mut stronger = false;
        for s in 0..STRENGTH_MAX {
            let (a, b) = (link.values_at(s), link.values_at(s + 1));
            for (at, (&x, &y)) in (0u32..).zip(a.iter().zip(&b)) {
                let Some(n) = neutral(link.kind, at) else {
                    assert_eq!(x, y, "{preset:?} {at}: stays as written");
                    continue;
                };
                if (link.kind, at) == (EffectKind::Compressor, compressor::MAKEUP) {
                    continue;
                }
                assert!(
                    (y - n).abs() >= (x - n).abs(),
                    "{preset:?} {:?} {at} at {s}",
                    link.kind
                );
            }
        }
        let (written, top) = (link.written(), link.values_at(STRENGTH_MAX));
        for (at, (&w, &t)) in (0u32..).zip(written.iter().zip(&top)) {
            if let Some(n) = neutral(link.kind, at) {
                stronger |= (t - n).abs() > (w - n).abs();
            }
        }
        assert!(stronger, "{preset:?} {:?}: 100 % is stronger", link.kind);
    }
}

/// What comes out for a loud word: the same as with the chain as written at every strength from
/// 60 % up, so turning 「強さ」 up does not make the voice quieter.
#[test]
fn the_makeup_keeps_a_loud_word_as_loud() {
    let out = |values: &[f32]| {
        let (t, r, m) = (
            values[compressor::THRESHOLD as usize],
            values[compressor::RATIO as usize],
            values[compressor::MAKEUP as usize],
        );
        LOUD_WORD_DB - taken_off(t, r) + m
    };
    for (preset, link) in links().filter(|(_, l)| l.kind == EffectKind::Compressor) {
        let written = out(&link.written());
        for s in STRENGTH_DEFAULT..=STRENGTH_MAX {
            let v = link.values_at(s);
            assert!(
                (out(&v) - written).abs() <= 1e-3,
                "{preset:?} at {s}: {}",
                out(&v)
            );
            assert!(v[compressor::MAKEUP as usize] >= 0.0);
        }
        assert_eq!(link.values_at(0)[compressor::MAKEUP as usize], 0.0);
    }
}

// ---- edits ----

fn vocal_song() -> (Doc, TrackId) {
    let doc = Doc::new_default();
    let (e, id) = edit::add_vocal_track(&doc, None, Language::Ja).unwrap();
    (e.doc, id)
}

fn kinds(doc: &Doc, track: TrackId) -> Vec<Option<(EffectKind, bool)>> {
    let t = doc.track(track).unwrap();
    (t.channel.inserts.iter())
        .map(|s| s.as_ref().map(|i| (i.kind().unwrap(), i.voice)))
        .collect()
}

fn with(doc: &Doc, track: TrackId, slot: usize, kind: EffectKind) -> Doc {
    mixer::add_effect(doc, StripId::Track(track), slot, kind)
        .unwrap()
        .doc
}

#[test]
fn choosing_puts_the_chain_in_the_first_slots_marked() {
    let (doc, v) = vocal_song();
    let e = set_voice_preset(&doc, v, Some(VoicePreset::Clear)).unwrap();
    assert_eq!(e.step, StepKind::SetVoicePreset { track: v });
    assert_eq!(
        kinds(&e.doc, v),
        [
            Some((EffectKind::Eq4, true)),
            Some((EffectKind::Compressor, true)),
            Some((EffectKind::DeEsser, true)),
            None
        ]
    );
    let t = e.doc.track(v).unwrap();
    assert_eq!(
        t.voice,
        Some(VoiceChoice {
            preset: VoicePreset::Clear,
            strength: STRENGTH_DEFAULT
        })
    );
    for (slot, link) in VoicePreset::Clear.chain().iter().enumerate() {
        let insert = t.channel.inserts[slot].as_ref().unwrap();
        assert_eq!(insert.values(), link.written());
        assert!(!insert.bypassed);
    }
    assert_eq!(e.doc.next_id, doc.next_id + 3);
    assert!(!changed(t));
    assert_eq!(
        set_voice_preset(&e.doc, v, Some(VoicePreset::Clear)).unwrap_err(),
        EditError::Unchanged
    );
    assert_eq!(
        set_voice_preset(&doc, v, None).unwrap_err(),
        EditError::Unchanged
    );
}

#[test]
fn the_persons_inserts_stay_after_the_chain() {
    let (doc, v) = vocal_song();
    let first = with(&doc, v, 0, EffectKind::Limiter);
    let e = set_voice_preset(&first, v, Some(VoicePreset::Rap)).unwrap();
    assert_eq!(
        kinds(&e.doc, v),
        [
            Some((EffectKind::Gate, true)),
            Some((EffectKind::Eq4, true)),
            Some((EffectKind::Compressor, true)),
            Some((EffectKind::Limiter, false))
        ]
    );
    let last = with(&doc, v, 3, EffectKind::Chorus);
    let e = set_voice_preset(&last, v, Some(VoicePreset::Gentle)).unwrap();
    assert_eq!(kinds(&e.doc, v)[3], Some((EffectKind::Chorus, false)));
    // Another preset replaces only the marked ones; 「なし」 takes them away and the person's
    // insert stays where it is.
    let other = set_voice_preset(&e.doc, v, Some(VoicePreset::Radio)).unwrap();
    assert_eq!(
        kinds(&other.doc, v),
        [
            Some((EffectKind::Compressor, true)),
            Some((EffectKind::Saturation, true)),
            Some((EffectKind::Eq4, true)),
            Some((EffectKind::Chorus, false))
        ]
    );
    let none = set_voice_preset(&other.doc, v, None).unwrap();
    assert_eq!(
        kinds(&none.doc, v),
        [None, None, None, Some((EffectKind::Chorus, false))]
    );
    assert_eq!(none.doc.track(v).unwrap().voice, None);
}

#[test]
fn two_inserts_of_the_persons_leave_no_room() {
    let (doc, v) = vocal_song();
    let two = with(
        &with(&doc, v, 0, EffectKind::Limiter),
        v,
        2,
        EffectKind::Chorus,
    );
    assert_eq!(
        set_voice_preset(&two, v, Some(VoicePreset::Clear)).unwrap_err(),
        EditError::SlotTaken
    );
    // Two in the last slots: the chain fills the first and they move along.
    let one = with(&doc, v, 2, EffectKind::Limiter);
    let e = set_voice_preset(&one, v, Some(VoicePreset::Clear)).unwrap();
    assert_eq!(kinds(&e.doc, v)[3], Some((EffectKind::Limiter, false)));
}

#[test]
fn a_keys_track_has_no_voice() {
    let doc = Doc::new_default();
    let keys = doc.tracks[0].id;
    assert_eq!(
        set_voice_preset(&doc, keys, Some(VoicePreset::Clear)).unwrap_err(),
        EditError::WrongKind
    );
    assert_eq!(
        set_voice_strength(&doc, keys, 80).unwrap_err(),
        EditError::WrongKind
    );
}

#[test]
fn switching_keeps_the_strength_and_drops_the_lanes_of_the_old_chain() {
    let (doc, v) = vocal_song();
    let doc = set_voice_preset(&doc, v, Some(VoicePreset::Hall))
        .unwrap()
        .doc;
    let doc = set_voice_strength(&doc, v, 85).unwrap().doc;
    let reverb_id = doc.track(v).unwrap().channel.inserts[2]
        .as_ref()
        .unwrap()
        .id;
    let target = AutoTarget::Insert {
        insert: reverb_id,
        param: reverb::MIX,
    };
    let doc = add_lane(&doc, v, target, false).unwrap().0.doc;
    assert!(doc.track(v).unwrap().lane(target).is_some());
    let e = set_voice_preset(&doc, v, Some(VoicePreset::Gentle)).unwrap();
    let t = e.doc.track(v).unwrap();
    assert_eq!(t.voice.unwrap().strength, 85);
    assert!(t.lane(target).is_none());
    let reverb = t.channel.inserts[2].as_ref().unwrap();
    assert_ne!(reverb.id, reverb_id);
    assert_eq!(
        reverb.values(),
        VoicePreset::Gentle.chain()[2].values_at(85)
    );
    assert!(!changed(t));
}

#[test]
fn a_hand_change_shows_and_stays_when_the_strength_moves() {
    let (doc, v) = vocal_song();
    let strip = StripId::Track(v);
    let doc = set_voice_preset(&doc, v, Some(VoicePreset::Clear))
        .unwrap()
        .doc;
    let doc = mixer::set_param(&doc, strip, 0, EffectKind::Eq4, eq4::HIGH_GAIN, 5.0)
        .unwrap()
        .doc;
    assert!(changed(doc.track(v).unwrap()));
    let e = set_voice_strength(&doc, v, 100).unwrap();
    assert_eq!(e.step, StepKind::SetVoiceStrength { track: v });
    let t = e.doc.track(v).unwrap();
    let eq = t.channel.inserts[0].as_ref().unwrap();
    assert_eq!(
        eq.value(eq4::HIGH_GAIN),
        Some(5.0),
        "the hand's value stays"
    );
    assert_eq!(eq.value(eq4::LOW_GAIN), Some(-9.0), "the others follow");
    let de_esser = t.channel.inserts[2].as_ref().unwrap();
    assert_eq!(de_esser.value(de_esser::REDUCTION), Some(9.0));
    assert!(changed(t));
    // Choosing it again puts it back as written at the strength.
    let again = set_voice_preset(&e.doc, v, Some(VoicePreset::Clear)).unwrap();
    assert!(!changed(again.doc.track(v).unwrap()));
}

#[test]
fn what_counts_as_changed() {
    let (doc, v) = vocal_song();
    let strip = StripId::Track(v);
    let doc = set_voice_preset(&doc, v, Some(VoicePreset::Gentle))
        .unwrap()
        .doc;
    let moved = mixer::move_insert(&doc, strip, 2, 0).unwrap().doc;
    assert!(
        !changed(moved.track(v).unwrap()),
        "the order does not count"
    );
    let passed = mixer::toggle_bypass(&doc, strip, 1).unwrap().doc;
    assert!(
        !changed(passed.track(v).unwrap()),
        "「とばす」 does not count"
    );
    let gone = mixer::remove_effect(&doc, strip, 1).unwrap().doc;
    assert!(changed(gone.track(v).unwrap()));
    let replaced = mixer::replace_effect(&doc, strip, 1, EffectKind::Limiter)
        .unwrap()
        .doc;
    assert!(changed(replaced.track(v).unwrap()));
    assert_eq!(kinds(&replaced, v)[1], Some((EffectKind::Limiter, false)));
    // The replaced one is the person's: 「なし」 leaves it.
    let none = set_voice_preset(&replaced, v, None).unwrap().doc;
    assert_eq!(
        kinds(&none, v),
        [None, Some((EffectKind::Limiter, false)), None, None]
    );
}

#[test]
fn a_lane_that_moves_a_parameter_keeps_it() {
    let (doc, v) = vocal_song();
    let doc = set_voice_preset(&doc, v, Some(VoicePreset::Hall))
        .unwrap()
        .doc;
    let reverb_id = doc.track(v).unwrap().channel.inserts[2]
        .as_ref()
        .unwrap()
        .id;
    let target = AutoTarget::Insert {
        insert: reverb_id,
        param: reverb::MIX,
    };
    let (e, lane) = add_lane(&doc, v, target, false).unwrap();
    let doc = add_point(&e.doc, lane, 0, Some(0.5), 0.5).unwrap().0.doc;
    let moves = strength_moves(doc.track(v).unwrap(), 100);
    assert!(
        moves
            .iter()
            .all(|m| !(m.slot == 2 && m.param == reverb::MIX))
    );
    assert!(
        moves
            .iter()
            .any(|m| m.slot == 1 && m.param == compressor::RATIO)
    );
    let after = set_voice_strength(&doc, v, 100).unwrap().doc;
    let reverb = after.track(v).unwrap().channel.inserts[2].as_ref().unwrap();
    assert_eq!(reverb.value(reverb::MIX), Some(28.0));
    assert!(
        !changed(after.track(v).unwrap()),
        "the lane's value is no hand change"
    );
}

#[test]
fn strength_edits_and_what_they_refuse() {
    let (doc, v) = vocal_song();
    assert_eq!(
        set_voice_strength(&doc, v, 80).unwrap_err(),
        EditError::NoSuchInsert,
        "no preset chosen"
    );
    let doc = set_voice_preset(&doc, v, Some(VoicePreset::Radio))
        .unwrap()
        .doc;
    assert_eq!(
        set_voice_strength(&doc, v, STRENGTH_DEFAULT).unwrap_err(),
        EditError::Unchanged
    );
    assert!(strength_moves(doc.track(v).unwrap(), STRENGTH_DEFAULT).is_empty());
    let zero = set_voice_strength(&doc, v, 0).unwrap().doc;
    let t = zero.track(v).unwrap();
    assert_eq!(t.voice.unwrap().strength, 0);
    for (slot, link) in VoicePreset::Radio.chain().iter().enumerate() {
        assert_eq!(
            t.channel.inserts[slot].as_ref().unwrap().values(),
            link.values_at(0)
        );
    }
    assert!(!changed(t));
    let over = set_voice_strength(&zero, v, 250).unwrap().doc;
    assert_eq!(over.track(v).unwrap().voice.unwrap().strength, STRENGTH_MAX);
}
