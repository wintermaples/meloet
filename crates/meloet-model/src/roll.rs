//! The piano roll's settings: grid, scale and quantize. Kept in the `Session`, so undo leaves
//! them alone, and saved with the song.

use crate::groove::GrooveChoice;
use crate::tempo_map::TempoMap;
use crate::time::Meter;

/// Steps to a whole note the grid and the quantize settings take; 0 is one bar.
pub const DIVISIONS: [u16; 6] = [0, 2, 4, 8, 16, 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    division: u16,
    pub triplet: bool,
}

impl Grid {
    pub fn new(division: u16, triplet: bool) -> Option<Grid> {
        DIVISIONS
            .contains(&division)
            .then_some(Grid { division, triplet })
    }

    pub fn division(self) -> u16 {
        self.division
    }

    /// The length of one step: a whole note (4 quarters) over `division`, or one bar for
    /// division 0; 2/3 of that for a triplet.
    pub fn ticks(self, meter: Meter) -> u64 {
        let step = match self.division {
            0 => meter.ticks_per_bar(),
            d => 4 * crate::time::TICKS_PER_QUARTER / u64::from(d),
        };
        if self.triplet { step * 2 / 3 } else { step }
    }

    /// Where the step that starts at `tick` ends: one step on with the meter there, but not
    /// past the next meter change.
    pub fn step_end(self, tick: u64, map: &TempoMap) -> u64 {
        let (_, meter, next) = map.meter_stretch(tick);
        let end = tick.saturating_add(self.ticks(meter).max(1));
        next.filter(|&n| n > tick).map_or(end, |n| end.min(n))
    }

    /// The first line of the grid after `tick`. The lines are counted as quantize counts them:
    /// from the head of the bar of each meter change, and every change starts on one.
    pub fn line_after(self, tick: u64, map: &TempoMap) -> u64 {
        let (head, meter, next) = map.meter_stretch(tick);
        let g = self.ticks(meter).max(1);
        let line = head + ((tick - head) / g + 1) * g;
        next.map_or(line, |n| line.min(n))
    }

    /// The last line of the grid before `tick`; 0 at 0.
    pub fn line_before(self, tick: u64, map: &TempoMap) -> u64 {
        let Some(t) = tick.checked_sub(1) else {
            return 0;
        };
        let (head, meter, _) = map.meter_stretch(t);
        let g = self.ticks(meter).max(1);
        head + (t - head) / g * g
    }
}

impl Default for Grid {
    fn default() -> Grid {
        Grid {
            division: 16,
            triplet: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
    Major,
    /// The natural minor.
    Minor,
    HarmonicMinor,
    MelodicMinor,
    MajorPentatonic,
    MinorPentatonic,
    Blues,
    Dorian,
    Mixolydian,
}

impl ScaleMode {
    /// In the order of the list the screen shows.
    pub const ALL: [ScaleMode; 9] = [
        ScaleMode::Major,
        ScaleMode::Minor,
        ScaleMode::HarmonicMinor,
        ScaleMode::MelodicMinor,
        ScaleMode::MajorPentatonic,
        ScaleMode::MinorPentatonic,
        ScaleMode::Blues,
        ScaleMode::Dorian,
        ScaleMode::Mixolydian,
    ];

    /// Steps above the root, in semitones, lowest first. The screen has the same table
    /// (`SCALE_STEPS`).
    pub fn steps(self) -> &'static [u8] {
        match self {
            ScaleMode::Major => &[0, 2, 4, 5, 7, 9, 11],
            ScaleMode::Minor => &[0, 2, 3, 5, 7, 8, 10],
            ScaleMode::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            ScaleMode::MelodicMinor => &[0, 2, 3, 5, 7, 9, 11],
            ScaleMode::MajorPentatonic => &[0, 2, 4, 7, 9],
            ScaleMode::MinorPentatonic => &[0, 3, 5, 7, 10],
            ScaleMode::Blues => &[0, 3, 5, 6, 7, 10],
            ScaleMode::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            ScaleMode::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicalScale {
    /// 0..=11 is C..B.
    root: u8,
    pub mode: ScaleMode,
    /// Only keys of the scale can be written.
    pub lock: bool,
    /// Kept in the song file; the screen no longer shows or changes it (the rows outside the
    /// scale are shown apart only while the scale is locked).
    pub highlight: bool,
}

impl MusicalScale {
    /// With `highlight` on, as a new song and a song from before it have it.
    pub fn new(root: u8, mode: ScaleMode, lock: bool) -> Option<MusicalScale> {
        (root < 12).then_some(MusicalScale {
            root,
            mode,
            lock,
            highlight: true,
        })
    }

    pub fn root(self) -> u8 {
        self.root
    }

    pub fn contains(self, key: u8) -> bool {
        let step = (key % 12 + 12 - self.root) % 12;
        self.mode.steps().contains(&step)
    }
}

impl Default for MusicalScale {
    fn default() -> MusicalScale {
        MusicalScale {
            root: 0,
            mode: ScaleMode::Major,
            lock: false,
            highlight: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantizeAlign {
    Start,
    StartAndEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantizeSettings {
    pub grid: Grid,
    /// Percent, 0..=100.
    strength: u8,
    /// Percent, 0..=100.
    swing: u8,
    pub align: QuantizeAlign,
    /// Round 14 E1, 「型」: what the notes are pulled toward in place of the grid.
    pub groove: GrooveChoice,
    /// With a groove: the velocities are pulled toward it too, by the strength.
    pub groove_velocity: bool,
    /// Round 14 E11, 「クセを残す」: a note stays as far from its target as the habit of its
    /// cell says (`quantize::habit`); only the rest of its error is put right.
    pub keep_habit: bool,
}

impl QuantizeSettings {
    pub fn new(grid: Grid, strength: u8, swing: u8, align: QuantizeAlign) -> Option<Self> {
        (strength <= 100 && swing <= 100).then_some(QuantizeSettings {
            grid,
            strength,
            swing,
            align,
            groove: GrooveChoice::Grid,
            groove_velocity: false,
            keep_habit: false,
        })
    }

    pub fn with_habit(self, keep_habit: bool) -> Self {
        QuantizeSettings { keep_habit, ..self }
    }

    pub fn with_groove(self, groove: GrooveChoice, velocity: bool) -> Self {
        QuantizeSettings {
            groove,
            groove_velocity: velocity,
            ..self
        }
    }

    pub fn strength(self) -> u8 {
        self.strength
    }

    pub fn swing(self) -> u8 {
        self.swing
    }
}

impl Default for QuantizeSettings {
    fn default() -> QuantizeSettings {
        QuantizeSettings {
            grid: Grid::default(),
            strength: 100,
            swing: 0,
            align: QuantizeAlign::Start,
            groove: GrooveChoice::Grid,
            groove_velocity: false,
            keep_habit: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RollSettings {
    pub grid: Grid,
    pub scale: MusicalScale,
    pub quantize: QuantizeSettings,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales() {
        let c_major = MusicalScale::default();
        let keys: Vec<u8> = (60..72).filter(|&k| c_major.contains(k)).collect();
        assert_eq!(keys, [60, 62, 64, 65, 67, 69, 71]);
        assert!(!c_major.contains(63), "D# is outside C major");
        let a_minor = MusicalScale::new(9, ScaleMode::Minor, true).unwrap();
        let keys: Vec<u8> = (0..12).filter(|&k| a_minor.contains(k)).collect();
        assert_eq!(
            keys,
            [0, 2, 4, 5, 7, 9, 11],
            "A minor has the keys of C major"
        );
        let d_major = MusicalScale::new(2, ScaleMode::Major, false).unwrap();
        let keys: Vec<u8> = (0..12).filter(|&k| d_major.contains(k)).collect();
        assert_eq!(keys, [1, 2, 4, 6, 7, 9, 11]);
        assert!(MusicalScale::new(12, ScaleMode::Major, false).is_none());
        assert!(d_major.contains(127) == d_major.contains(127 % 12));
        assert!(d_major.highlight && MusicalScale::default().highlight);
    }

    #[test]
    fn the_nine_kinds_of_scale() {
        let c = |mode| -> Vec<u8> {
            let scale = MusicalScale::new(0, mode, false).unwrap();
            (0..12).filter(|&k| scale.contains(k)).collect()
        };
        assert_eq!(c(ScaleMode::Major), [0, 2, 4, 5, 7, 9, 11]);
        assert_eq!(c(ScaleMode::Minor), [0, 2, 3, 5, 7, 8, 10]);
        assert_eq!(c(ScaleMode::HarmonicMinor), [0, 2, 3, 5, 7, 8, 11]);
        assert_eq!(c(ScaleMode::MelodicMinor), [0, 2, 3, 5, 7, 9, 11]);
        assert_eq!(c(ScaleMode::MajorPentatonic), [0, 2, 4, 7, 9]);
        assert_eq!(c(ScaleMode::MinorPentatonic), [0, 3, 5, 7, 10]);
        assert_eq!(c(ScaleMode::Blues), [0, 3, 5, 6, 7, 10]);
        assert_eq!(c(ScaleMode::Dorian), [0, 2, 3, 5, 7, 9, 10]);
        assert_eq!(c(ScaleMode::Mixolydian), [0, 2, 4, 5, 7, 9, 10]);
        for mode in ScaleMode::ALL {
            assert_eq!(c(mode), mode.steps(), "{mode:?}");
        }
    }

    #[test]
    fn grid_lines_and_steps_start_again_at_a_meter_change() {
        use crate::tempo_map::{MeterChange, Timeline};
        use crate::time::{TICKS_PER_QUARTER as Q, Tempo};
        // 4/4 for two bars, then 3/4 from 2 bars on.
        let mut timeline = Timeline::new(Tempo::from_centi(12_000).unwrap(), Meter::FOUR_FOUR);
        timeline.meter_changes.push(MeterChange {
            bar: 2,
            meter: Meter::new(3, 4).unwrap(),
        });
        let map = TempoMap::new(&timeline);
        let three = 8 * Q;
        let sixteenth = Grid::new(16, false).unwrap();
        assert_eq!(sixteenth.step_end(0, &map), Q / 4);
        assert_eq!(
            sixteenth.step_end(100, &map),
            100 + Q / 4,
            "from where it is"
        );
        assert_eq!(sixteenth.line_after(0, &map), Q / 4);
        assert_eq!(sixteenth.line_after(100, &map), Q / 4, "to the line");
        assert_eq!(sixteenth.line_before(Q / 4, &map), 0);
        assert_eq!(sixteenth.line_before(100, &map), 0);
        assert_eq!(sixteenth.line_before(0, &map), 0);
        // A step that would pass the change ends at it.
        let bar = Grid::new(0, false).unwrap();
        assert_eq!(bar.step_end(three - Q, &map), three);
        assert_eq!(bar.step_end(three, &map), three + 3 * Q, "the bar of 3/4");
        assert_eq!(bar.line_after(three - 1, &map), three);
        assert_eq!(bar.line_after(three, &map), three + 3 * Q);
        assert_eq!(bar.line_before(three + 3 * Q, &map), three);
        assert_eq!(bar.line_before(three, &map), 4 * Q);
        // Triplets of an eighth: 3 to a quarter.
        let triplet = Grid::new(8, true).unwrap();
        assert_eq!(triplet.step_end(Q, &map), Q + Q / 3);
        assert_eq!(triplet.line_after(Q + 1, &map), Q + Q / 3);
        assert_eq!(triplet.line_before(Q + Q / 3, &map), Q);
        // A bar of triplets in 4/4 is 2/3 of the bar, counted from the head of the meter.
        let bars3 = Grid::new(0, true).unwrap();
        assert_eq!(bars3.line_after(0, &map), 4 * Q * 2 / 3);
        assert_eq!(bars3.line_after(4 * Q * 2 / 3, &map), 4 * Q * 4 / 3);
        assert_eq!(bars3.line_after(4 * Q * 4 / 3, &map), three);
        assert_eq!(
            bars3.step_end(4 * Q * 4 / 3 + Q, &map),
            three,
            "not past the change"
        );
    }

    #[test]
    fn grid_divisions() {
        for d in [0, 2, 4, 8, 16, 32] {
            assert!(Grid::new(d, true).is_some());
        }
        for d in [1, 3, 6, 12, 64, 128] {
            assert!(Grid::new(d, false).is_none());
        }
        assert!(QuantizeSettings::new(Grid::default(), 101, 0, QuantizeAlign::Start).is_none());
        assert!(QuantizeSettings::new(Grid::default(), 100, 101, QuantizeAlign::Start).is_none());
    }
}
