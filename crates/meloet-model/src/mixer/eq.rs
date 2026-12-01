//! Round 14 M5: the steps the drawn view of the built-in EQ makes. Each changes several rows
//! of one band at once and is one step; a row is brought into its range as `Insert::set` does.

use crate::edit::{Edit, EditError};
use crate::effects::{EffectKind, eq4};
use crate::history::StepKind;
use crate::song::Doc;

use super::{Insert, StripId, with_channel};

/// Where a band is dragged to. `width` counts for the peaks only, `gain` not while the band
/// cuts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqBandAt {
    pub freq: f32,
    pub gain: f32,
    pub width: f32,
}

fn eq_at(doc: &Doc, strip: StripId, slot: usize) -> Result<&Insert, EditError> {
    doc.insert(strip, slot)
        .filter(|i| i.kind() == Some(EffectKind::Eq4))
        .ok_or(EditError::NoSuchInsert)
}

/// The rows a drag of `band` to `at` sets and their values: `None` for a band the EQ does not
/// have.
pub fn eq_band_rows(insert: &Insert, band: u32, at: EqBandAt) -> Option<Vec<(u32, f32)>> {
    let rows = eq4::band(band)?;
    let cutting = rows
        .cut
        .is_some_and(|(cut, _)| insert.value(cut).unwrap_or(0.0) >= 0.5);
    let mut sets = vec![(rows.freq, at.freq)];
    if !cutting {
        sets.push((rows.gain, at.gain));
    }
    if let Some(width) = rows.width {
        sets.push((width, at.width));
    }
    Some(
        sets.into_iter()
            .filter_map(|(param, v)| Some((param, EffectKind::Eq4.clamp(param, v)?)))
            .collect(),
    )
}

/// Sets `rows` of the EQ in `slot` of `strip` as one step `step`; `Unchanged` when none of
/// them changes.
fn set_rows(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    rows: &[(u32, f32)],
    step: StepKind,
) -> Result<Edit, EditError> {
    eq_at(doc, strip, slot)?;
    let new = with_channel(doc, strip, |c| {
        let insert =
            (c.inserts.get_mut(slot).and_then(Option::as_mut)).ok_or(EditError::NoSuchInsert)?;
        let before = insert.values().to_vec();
        for &(param, value) in rows {
            insert.set(param, value);
        }
        if insert.values() == before.as_slice() {
            return Err(EditError::Unchanged);
        }
        Ok(())
    })?;
    Ok(Edit { doc: new, step })
}

/// A band dragged in the drawn view (or its 「幅」 turned): 「EQ の帯域を動かす」.
pub fn move_eq_band(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    band: u32,
    at: EqBandAt,
) -> Result<Edit, EditError> {
    let rows = eq_band_rows(eq_at(doc, strip, slot)?, band, at).ok_or(EditError::NoSuchInsert)?;
    if band >= 4 && !crate::effects::eq_curve::in_use(eq_at(doc, strip, slot)?.values(), band) {
        return Err(EditError::Unchanged);
    }
    set_rows(
        doc,
        strip,
        slot,
        &rows,
        StepKind::MoveEqBand { strip, slot, band },
    )
}

/// The first of bands 5 to 8 that is not in use, put in use at `at` (its frequency and gain)
/// or, with `None`, at its default place; its 「幅」 is the default. Returns the band too.
/// `Unchanged` when all four are in use.
pub fn add_eq_band(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    at: Option<(f32, f32)>,
) -> Result<(Edit, u32), EditError> {
    let insert = eq_at(doc, strip, slot)?;
    let band = (4..eq4::BANDS)
        .find(|&b| !crate::effects::eq_curve::in_use(insert.values(), b))
        .ok_or(EditError::Unchanged)?;
    let rows = eq4::band(band).ok_or(EditError::NoSuchInsert)?;
    let default = |param: u32| EffectKind::Eq4.params()[param as usize].default;
    let (freq, gain) = at.unwrap_or((default(rows.freq), default(rows.gain)));
    let mut sets = vec![(rows.freq, freq), (rows.gain, gain)];
    sets.extend(rows.width.map(|w| (w, default(w))));
    sets.extend(rows.on.map(|on| (on, 1.0)));
    let step = StepKind::AddEqBand { strip, slot, band };
    Ok((set_rows(doc, strip, slot, &sets, step)?, band))
}

/// Band 5 to 8 not used any more: its values stay, but it is not heard.
pub fn remove_eq_band(
    doc: &Doc,
    strip: StripId,
    slot: usize,
    band: u32,
) -> Result<Edit, EditError> {
    let on = (eq4::band(band).and_then(|rows| rows.on)).ok_or(EditError::NoSuchInsert)?;
    let step = StepKind::RemoveEqBand { strip, slot, band };
    set_rows(doc, strip, slot, &[(on, 0.0)], step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TrackId;
    use crate::mixer::add_effect;
    use crate::song::Doc;

    fn with_eq() -> (Doc, StripId) {
        let doc = Doc::new_default();
        let strip = StripId::Track(TrackId(1));
        let doc = add_effect(&doc, strip, 0, EffectKind::Eq4).unwrap().doc;
        (doc, strip)
    }

    fn values(doc: &Doc, strip: StripId) -> Vec<f32> {
        doc.insert(strip, 0).unwrap().values().to_vec()
    }

    #[test]
    fn a_drag_sets_the_rows_of_its_band_in_one_step() {
        let (doc, strip) = with_eq();
        let at = EqBandAt {
            freq: 2400.0,
            gain: -4.5,
            width: 1.2,
        };
        let e = move_eq_band(&doc, strip, 0, 2, at).unwrap();
        assert_eq!(
            e.step,
            StepKind::MoveEqBand {
                strip,
                slot: 0,
                band: 2
            }
        );
        let v = values(&e.doc, strip);
        assert_eq!(v[eq4::HIGH_MID_FREQ as usize], 2400.0);
        assert_eq!(v[eq4::HIGH_MID_GAIN as usize], -4.5);
        assert_eq!(v[eq4::HIGH_MID_WIDTH as usize], 1.2);
        assert_eq!(
            move_eq_band(&e.doc, strip, 0, 2, at).unwrap_err(),
            EditError::Unchanged
        );
        let far = EqBandAt {
            freq: 1.0e9,
            gain: -99.0,
            width: 9.0,
        };
        let v = values(&move_eq_band(&doc, strip, 0, 1, far).unwrap().doc, strip);
        assert_eq!(v[eq4::LOW_MID_FREQ as usize], 5000.0, "into range");
        assert_eq!(v[eq4::LOW_MID_GAIN as usize], -18.0);
        assert_eq!(v[eq4::LOW_MID_WIDTH as usize], 4.0);
    }

    #[test]
    fn a_band_that_cuts_keeps_its_gain_and_a_shelf_has_no_width() {
        let (doc, strip) = with_eq();
        let doc = crate::mixer::set_param(&doc, strip, 0, EffectKind::Eq4, eq4::LOW_CUT, 1.0)
            .unwrap()
            .doc;
        let at = EqBandAt {
            freq: 80.0,
            gain: 9.0,
            width: 3.0,
        };
        let v = values(&move_eq_band(&doc, strip, 0, 0, at).unwrap().doc, strip);
        assert_eq!(v[eq4::LOW_FREQ as usize], 80.0);
        assert_eq!(v[eq4::LOW_GAIN as usize], 0.0);
        assert_eq!(&v[2..], &values(&doc, strip)[2..]);
    }

    #[test]
    fn bands_5_to_8_are_added_in_order_and_removed() {
        let (mut doc, strip) = with_eq();
        for want in 4..8 {
            let (e, band) = add_eq_band(&doc, strip, 0, Some((300.0, 3.0))).unwrap();
            assert_eq!(band, want);
            assert_eq!(
                e.step,
                StepKind::AddEqBand {
                    strip,
                    slot: 0,
                    band
                }
            );
            let rows = eq4::band(band).unwrap();
            let v = values(&e.doc, strip);
            assert_eq!(v[rows.on.unwrap() as usize], 1.0);
            assert_eq!(v[rows.freq as usize], 300.0);
            assert_eq!(v[rows.gain as usize], 3.0);
            doc = e.doc;
        }
        assert_eq!(
            add_eq_band(&doc, strip, 0, None).unwrap_err(),
            EditError::Unchanged,
            "eight in use"
        );
        let e = remove_eq_band(&doc, strip, 0, 5).unwrap();
        assert_eq!(values(&e.doc, strip)[eq4::extra(1, eq4::ON) as usize], 0.0);
        let (again, band) = add_eq_band(&e.doc, strip, 0, None).unwrap();
        assert_eq!(band, 5, "the free one");
        let v = values(&again.doc, strip);
        assert_eq!(
            v[eq4::extra(1, eq4::FREQ) as usize],
            1000.0,
            "its own place"
        );
        assert_eq!(v[eq4::extra(1, eq4::GAIN) as usize], 0.0);
        assert_eq!(
            remove_eq_band(&doc, strip, 0, 2).unwrap_err(),
            EditError::NoSuchInsert,
            "the first four stay"
        );
        assert_eq!(
            move_eq_band(
                &e.doc,
                strip,
                0,
                5,
                EqBandAt {
                    freq: 1.0,
                    gain: 1.0,
                    width: 1.0
                }
            )
            .unwrap_err(),
            EditError::Unchanged,
            "a band not in use is not dragged"
        );
        let other = StripId::Track(TrackId(999));
        assert!(
            move_eq_band(
                &doc,
                other,
                0,
                0,
                EqBandAt {
                    freq: 1.0,
                    gain: 0.0,
                    width: 1.0
                }
            )
            .is_err()
        );
    }
}
