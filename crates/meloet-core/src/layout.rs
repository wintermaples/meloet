//! Band rules (design spec section 3). All sizes are px at 100 % zoom.
//! `SIZE_*` are the spec's `size.*` values (section 1).

use serde::{Deserialize, Serialize};

/// The menu row above the transport.
pub const SIZE_MENUBAR: f64 = 24.0;
pub const SIZE_TRANSPORT: f64 = 48.0;
pub const SIZE_BANDROW: f64 = 24.0;
pub const SIZE_STATUS: f64 = 24.0;
pub const SIZE_METER_FULL: f64 = 52.0;
pub const SIZE_METER_SLIM: f64 = 24.0;
pub const SIZE_OVERVIEW: f64 = 40.0;
/// Ruler 72 + one track 64: from this height on the arrange view shows track rows.
pub const ARRANGE_ROWS: f64 = 136.0;
pub const SIZE_LANE: f64 = 48.0;
/// `size.row`: the 「歌詞」 lane of the arrange.
pub const SIZE_ROW: f64 = 24.0;
/// Tools 32 + chord row 24 + ruler 20 + 10 rows 120 + velocity 72 + CC row 24.
pub const PIANO_ROLL_MIN: f64 = 292.0;
/// 49 keys.
pub const PIANO_ROLL_MAX: f64 = 760.0;
/// Tools 32 + strips 484.
pub const MIXER_MIN: f64 = 516.0;
pub const MIXER_MAX: f64 = 660.0;
pub const HISTORY: f64 = 248.0;
/// The top row every lower band has (tools, or the heading of the history). A band that is
/// squeezed keeps at least this.
pub const BAND_TOOLS: f64 = 32.0;
pub const SIZE_SHELF: f64 = 320.0;
pub const PARAMS_WIDTH: f64 = 320.0;
/// The smallest window, in px at 100 % zoom (spec 1).
pub const MIN_WINDOW: WindowSize = WindowSize {
    width: 1280.0,
    height: 720.0,
};
/// Bottom bands that may be open at once, besides the arrange view.
pub const MAX_BOTTOM_OPEN: usize = 2;
/// `size.tab.v`: the vertical headings of the right rail, there whatever is open.
pub const SIZE_TAB_V: f64 = 24.0;
/// The arrange (and the lower bands) keeps 680 when the right panel is widened (spec 7 A-34).
pub const WORK_MIN_WIDTH: f64 = 680.0;

/// The sizes the person chose by dragging a border (user), px at 100 %; `None` is
/// the automatic size. They are wishes: [`Bands::layout_for`] gives no more than fits. Kept in
/// the settings under these names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSizes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piano_roll: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixer: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<f64>,
    /// The right panel: the shelf and the params panel share its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<f64>,
}

impl PaneSizes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Without the sizes no drag gives (not a positive number).
    pub fn usable(self) -> Self {
        let keep = |size: Option<f64>| size.filter(|s| s.is_finite() && *s > 0.0);
        PaneSizes {
            piano_roll: keep(self.piano_roll),
            mixer: keep(self.mixer),
            history: keep(self.history),
            right: keep(self.right),
        }
    }

    fn height_mut(&mut self, band: BottomBand) -> &mut Option<f64> {
        match band {
            BottomBand::PianoRoll => &mut self.piano_roll,
            BottomBand::Mixer => &mut self.mixer,
            BottomBand::History => &mut self.history,
        }
    }

    fn height(&self, band: BottomBand) -> Option<f64> {
        match band {
            BottomBand::PianoRoll => self.piano_roll,
            BottomBand::Mixer => self.mixer,
            BottomBand::History => self.history,
        }
    }
}

/// Ordered top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BottomBand {
    PianoRoll,
    Mixer,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidePanel {
    Shelf,
    Params,
}

impl SidePanel {
    pub fn width(self) -> f64 {
        match self {
            Self::Shelf => SIZE_SHELF,
            Self::Params => PARAMS_WIDTH,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Band {
    Bottom(BottomBand),
    Side(SidePanel),
}

impl From<BottomBand> for Band {
    fn from(b: BottomBand) -> Self {
        Self::Bottom(b)
    }
}

impl From<SidePanel> for Band {
    fn from(p: SidePanel) -> Self {
        Self::Side(p)
    }
}

/// Window size in px at 100 % zoom (CSS px divided by the zoom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSize {
    pub width: f64,
    pub height: f64,
}

/// The smallest window in logical px at this zoom, rounded up to whole px.
pub fn min_window(scale_percent: u16) -> WindowSize {
    let at = |px: f64| (px * f64::from(scale_percent) / 100.0).ceil();
    WindowSize {
        width: at(MIN_WINDOW.width),
        height: at(MIN_WINDOW.height),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterSize {
    Full,
    Slim,
}

impl MeterSize {
    pub fn height(self) -> f64 {
        match self {
            Self::Full => SIZE_METER_FULL,
            Self::Slim => SIZE_METER_SLIM,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenBand {
    pub band: BottomBand,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub meter: MeterSize,
    /// The width of the right panel in front: the chosen one, brought into the window.
    pub right_width: f64,
    /// The widest a dragged right panel may be in this window.
    pub right_width_max: f64,
    pub arrange_height: f64,
    /// The arrange view is drawn as the overview: it is lower than [`ARRANGE_ROWS`].
    pub arrange_overview: bool,
    /// Open bottom bands, top to bottom.
    pub bottom: Vec<OpenBand>,
    pub side_front: Option<SidePanel>,
    /// Open side panels, oldest first; the last one is in front.
    pub side_open: Vec<SidePanel>,
    /// Show "Esc ・ ひとつ戻る…" at the right end of the band row.
    pub show_back_hint: bool,
    /// The 「歌詞」 lane is under the ruler.
    pub lyrics_lane: bool,
    /// The strip of the line being sung is under the input meter, its
    /// `size.meter.slim` taken out of the arrange view and the bottom bands.
    pub lyrics_strip: bool,
    /// The 「コード」 lane is in the arrange.
    pub chords_lane: bool,
}

/// What the arrange view and the top hold besides their own rows ([`Bands::layout_for`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Extras {
    /// The tempo band is open in the arrange view, a lane above the first track row.
    pub timeline_open: bool,
    /// The 「歌詞」 lane, a row under the ruler.
    pub lyrics_lane: bool,
    /// The strip of the line being sung is wanted under the input meter.
    pub lyrics_strip: bool,
    /// The 「コード」 lane, a row of the arrange.
    pub chords_lane: bool,
    /// The section lane, a row of the arrange.
    pub sections_lane: bool,
}

/// A bottom band folded by the rules, not by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    pub band: BottomBand,
    pub why: FoldWhy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldWhy {
    /// A third band was opened: two at most.
    Third,
    /// The opened band and this one do not fit together.
    TooLow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bands {
    window: WindowSize,
    /// Oldest first.
    bottom_open: Vec<BottomBand>,
    /// Oldest first; the last one is in front.
    side_open: Vec<SidePanel>,
    chosen: PaneSizes,
}

impl Bands {
    pub fn new(window: WindowSize) -> Self {
        Self {
            window,
            bottom_open: Vec::new(),
            side_open: Vec::new(),
            chosen: PaneSizes::default(),
        }
    }

    pub fn with_chosen(mut self, chosen: PaneSizes) -> Self {
        self.chosen = chosen.usable();
        self
    }

    pub fn chosen(&self) -> PaneSizes {
        self.chosen
    }

    /// The release of a dragged border, or its double click (`size: None`, automatic again).
    /// A height is taken for an open lower band and a width while a right panel is open; each
    /// is brought to the smallest the spec gives and to what fits the window now. Returns
    /// whether a size changed.
    pub fn choose(&mut self, band: Band, size: Option<f64>) -> bool {
        let fitted = match (band, size) {
            (_, None) => None,
            (_, Some(s)) if !s.is_finite() => return false,
            (Band::Bottom(b), Some(h)) if self.bottom_open.contains(&b) => {
                Some(h.min(self.tallest(b)).max(smallest(b)))
            }
            (Band::Side(_), Some(w)) if !self.side_open.is_empty() => {
                Some(w.clamp(SIZE_SHELF, self.right_width_max()))
            }
            _ => return false,
        };
        // Whole hundredths: the f32 the screen sends leaves no noise in the settings.
        let fitted = fitted.map(|s| (s * 100.0).round() / 100.0);
        let slot = match band {
            Band::Bottom(b) => self.chosen.height_mut(b),
            Band::Side(_) => &mut self.chosen.right,
        };
        if *slot == fitted {
            return false;
        }
        *slot = fitted;
        true
    }

    /// The tallest an open band can be now: the arrange at `size.overview` and the other open
    /// band at its smallest.
    fn tallest(&self, band: BottomBand) -> f64 {
        let others: f64 = (self.bottom_open.iter())
            .filter(|&&b| b != band)
            .map(|&b| smallest(b))
            .sum();
        self.window.height - self.fixed() - SIZE_OVERVIEW - others
    }

    fn right_width_max(&self) -> f64 {
        (self.window.width - SIZE_TAB_V - WORK_MIN_WIDTH).max(SIZE_SHELF)
    }

    /// The height a band grows to while there is room: the chosen one, else its largest.
    fn want(&self, band: BottomBand) -> f64 {
        (self.chosen.height(band)).map_or(largest(band), |h| h.max(smallest(band)))
    }

    pub fn window(&self) -> WindowSize {
        self.window
    }

    /// Returns the band that was folded because the window got too low for both.
    pub fn set_window(&mut self, window: WindowSize) -> Option<BottomBand> {
        self.window = window;
        self.fit()
    }

    /// Returns the band folded to open this one, and why. When one toggle folds two bands (the
    /// oldest as the third, then one more that does not fit), the later fold is the one returned.
    pub fn toggle(&mut self, band: Band) -> Option<Fold> {
        match band {
            Band::Bottom(b) => {
                if let Some(i) = self.bottom_open.iter().position(|&x| x == b) {
                    self.bottom_open.remove(i);
                } else {
                    self.bottom_open.push(b);
                    let third = (self.bottom_open.len() > MAX_BOTTOM_OPEN).then(|| Fold {
                        band: self.bottom_open.remove(0),
                        why: FoldWhy::Third,
                    });
                    let low = self.fit().map(|band| Fold {
                        band,
                        why: FoldWhy::TooLow,
                    });
                    return low.or(third);
                }
            }
            Band::Side(p) => {
                if self.side_open.last() == Some(&p) {
                    self.side_open.pop();
                } else {
                    self.side_open.retain(|&x| x != p);
                    self.side_open.push(p);
                }
            }
        }
        None
    }

    /// A: fold every bottom band. Side panels stay.
    /// Opens the panel, or brings it to the front.
    pub fn show_side(&mut self, panel: SidePanel) {
        self.side_open.retain(|&x| x != panel);
        self.side_open.push(panel);
    }

    pub fn bottom_is_open(&self, band: BottomBand) -> bool {
        self.bottom_open.contains(&band)
    }

    pub fn side_is_open(&self, panel: SidePanel) -> bool {
        self.side_open.contains(&panel)
    }

    pub fn go_arrange(&mut self) {
        self.bottom_open.clear();
    }

    /// Folds every side panel at once (「選んだノート」 pressed in front of them).
    pub fn fold_sides(&mut self) {
        self.side_open.clear();
    }

    /// The Rust part of Esc. Returns false when nothing was open.
    pub fn back(&mut self) -> bool {
        self.side_open.pop().is_some() || self.bottom_open.pop().is_some()
    }

    pub fn layout(&self) -> Layout {
        self.layout_with(false)
    }

    /// `timeline_open`: the tempo band is open in the arrange view, a lane above the first
    /// track row. Spec 3 (94-92) keeps the arrange view's 40 first, so the track rows come only
    /// when one track still fits under it; lower, the arrange view is the overview.
    pub fn layout_with(&self, timeline_open: bool) -> Layout {
        self.layout_for(Extras {
            timeline_open,
            ..Extras::default()
        })
    }

    /// As [`Bands::layout_with`], with the lyrics. The strip under the input
    /// meter comes only where its height comes out of the arrange view and the bottom bands
    /// with every band at its smallest or more and the arrange view in the same form (track
    /// rows stay rows), so it never folds a band or turns the arrange into the overview. The
    /// mixer open alone is the exception (spec 3 "The lyrics strip and the mixer"): there the
    /// strip always comes, below the mixer's smallest and turning track rows into the overview
    /// if it must, so it never goes away when the window grows.
    pub fn layout_for(&self, extras: Extras) -> Layout {
        let rows_from = ARRANGE_ROWS
            + if extras.timeline_open { SIZE_LANE } else { 0.0 }
            + if extras.lyrics_lane { SIZE_ROW } else { 0.0 }
            + if extras.chords_lane { SIZE_ROW } else { 0.0 }
            + if extras.sections_lane { SIZE_ROW } else { 0.0 };
        let without = Layout {
            lyrics_lane: extras.lyrics_lane,
            chords_lane: extras.chords_lane,
            ..self.layout_taking(rows_from, 0.0)
        };
        let mixer_alone = self.bottom_open == [BottomBand::Mixer];
        if !extras.lyrics_strip || (self.spare() < SIZE_METER_SLIM && !mixer_alone) {
            return without;
        }
        let with = self.layout_taking(rows_from, SIZE_METER_SLIM);
        if with.arrange_overview != without.arrange_overview && !mixer_alone {
            return without;
        }
        Layout {
            lyrics_lane: extras.lyrics_lane,
            lyrics_strip: true,
            chords_lane: extras.chords_lane,
            ..with
        }
    }

    /// `taken`: px under the input meter, out of what the bands would have. `rows_from`: the
    /// arrange's height from which it shows track rows.
    fn layout_taking(&self, rows_from: f64, taken: f64) -> Layout {
        let mut spare = self.spare() - taken;
        let mut bottom: Vec<OpenBand> = (self.bottom_open.iter())
            .map(|&band| OpenBand {
                band,
                height: smallest(band),
            })
            .collect();
        // Spec 3 (3b): a band open alone first grows to its chosen height, then the arrange
        // gets up to its track rows.
        let mut rows = 0.0;
        if let [only] = bottom.as_mut_slice() {
            if self.chosen.height(only.band).is_some() {
                let grow = spare.clamp(0.0, self.want(only.band) - only.height);
                only.height += grow;
                spare -= grow;
            }
            rows = spare.clamp(0.0, rows_from - SIZE_OVERVIEW);
            spare -= rows;
        }
        // Newest first: it grows first.
        for open in bottom.iter_mut().rev() {
            let grow = spare.clamp(0.0, self.want(open.band) - open.height);
            spare -= grow;
            open.height += grow;
        }
        // A band that is open alone and still does not fit gets what is left.
        if let ([only], true) = (bottom.as_mut_slice(), spare < 0.0) {
            only.height = (only.height + spare).max(BAND_TOOLS);
        }
        bottom.sort_by_key(|open| open.band);
        let arrange_height = SIZE_OVERVIEW + rows + spare.max(0.0);
        let right_width_max = self.right_width_max();

        Layout {
            meter: self.meter(),
            right_width: (self.chosen.right)
                .map_or(SIZE_SHELF, |w| w.clamp(SIZE_SHELF, right_width_max)),
            right_width_max,
            arrange_height,
            arrange_overview: arrange_height < rows_from,
            bottom,
            side_front: self.side_open.last().copied(),
            side_open: self.side_open.clone(),
            show_back_hint: !self.bottom_open.is_empty(),
            lyrics_lane: false,
            lyrics_strip: false,
            chords_lane: false,
        }
    }

    fn meter(&self) -> MeterSize {
        if self.bottom_open.is_empty() {
            MeterSize::Full
        } else {
            MeterSize::Slim
        }
    }

    /// What is left when the arrange view is at `size.overview` and every open band at its
    /// smallest. Negative: they do not fit.
    fn spare(&self) -> f64 {
        let smallest_sum: f64 = self.bottom_open.iter().map(|&b| smallest(b)).sum();
        self.window.height - self.fixed() - SIZE_OVERVIEW - smallest_sum
    }

    /// The rows that are neither the arrange nor a lower band.
    fn fixed(&self) -> f64 {
        SIZE_MENUBAR + SIZE_TRANSPORT + self.meter().height() + SIZE_BANDROW + SIZE_STATUS
    }

    /// Folds the older band when two do not fit. The newest band is never folded.
    fn fit(&mut self) -> Option<BottomBand> {
        (self.bottom_open.len() > 1 && self.spare() < 0.0).then(|| self.bottom_open.remove(0))
    }
}

pub fn smallest(band: BottomBand) -> f64 {
    match band {
        BottomBand::PianoRoll => PIANO_ROLL_MIN,
        BottomBand::Mixer => MIXER_MIN,
        BottomBand::History => HISTORY,
    }
}

fn largest(band: BottomBand) -> f64 {
    match band {
        BottomBand::PianoRoll => PIANO_ROLL_MAX,
        BottomBand::Mixer => MIXER_MAX,
        BottomBand::History => HISTORY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BottomBand::*;
    use SidePanel::*;

    fn bands(height: f64) -> Bands {
        Bands::new(WindowSize {
            width: 1280.0,
            height,
        })
    }

    fn open_bottom(l: &Layout) -> Vec<BottomBand> {
        l.bottom.iter().map(|b| b.band).collect()
    }

    fn height_of(l: &Layout, band: BottomBand) -> f64 {
        l.bottom.iter().find(|b| b.band == band).unwrap().height
    }

    #[test]
    fn smallest_window_follows_the_zoom() {
        let size = |scale| {
            let w = min_window(scale);
            (w.width, w.height)
        };
        assert_eq!(size(100), (1280.0, 720.0));
        assert_eq!(size(125), (1600.0, 900.0));
    }

    /// The window the shell opens cannot be made smaller than the spec's smallest window.
    #[test]
    fn tauri_smallest_window_is_the_spec_one() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../meloet-app/tauri.conf.json");
        let conf: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let window = &conf["app"]["windows"][0];
        assert_eq!(window["minWidth"].as_f64(), Some(MIN_WINDOW.width));
        assert_eq!(window["minHeight"].as_f64(), Some(MIN_WINDOW.height));
    }

    #[test]
    fn nothing_open_800() {
        let l = bands(800.0).layout();
        assert_eq!(l.meter, MeterSize::Full);
        assert_eq!(l.meter.height(), 52.0);
        assert_eq!(l.arrange_height, 800.0 - 24.0 - 48.0 - 52.0 - 24.0 - 24.0);
        assert!(!l.arrange_overview);
        assert!(l.bottom.is_empty());
        assert!(!l.show_back_hint);
    }

    #[test]
    fn piano_roll_only_800() {
        let mut b = bands(800.0);
        b.toggle(PianoRoll.into());
        let l = b.layout();
        assert_eq!(l.meter, MeterSize::Slim);
        assert_eq!(l.arrange_height, ARRANGE_ROWS);
        assert!(!l.arrange_overview);
        assert_eq!(
            height_of(&l, PianoRoll),
            800.0 - 24.0 - 48.0 - 24.0 - 136.0 - 24.0 - 24.0
        );
        assert!(l.show_back_hint);
    }

    #[test]
    fn mixer_then_piano_roll_800_folds_mixer() {
        let mut b = bands(800.0);
        b.toggle(Mixer.into());
        b.toggle(PianoRoll.into());
        let l = b.layout();
        assert_eq!(open_bottom(&l), [PianoRoll]);
        assert_eq!(
            height_of(&l, PianoRoll),
            800.0 - 24.0 - 48.0 - 24.0 - 136.0 - 24.0 - 24.0
        );
    }

    #[test]
    fn third_band_folds_oldest() {
        let mut b = bands(1080.0);
        b.toggle(Mixer.into());
        b.toggle(History.into());
        assert_eq!(open_bottom(&b.layout()), [Mixer, History]);
        b.toggle(PianoRoll.into());
        let l = b.layout();
        assert_eq!(open_bottom(&l), [PianoRoll, History]);
        assert_eq!(height_of(&l, History), 248.0);
    }

    #[test]
    fn mixer_and_history_800_fold_oldest() {
        let mut b = bands(800.0);
        b.toggle(Mixer.into());
        b.toggle(History.into());
        // 800 - 24 - 48 - 24 - 516 - 248 - 24 - 24 < 40
        let l = b.layout();
        assert_eq!(open_bottom(&l), [History]);
        assert_eq!(
            l.arrange_height,
            800.0 - 24.0 - 48.0 - 24.0 - 248.0 - 24.0 - 24.0
        );
    }

    #[test]
    fn piano_roll_then_mixer_800_folds_piano_roll() {
        let mut b = bands(800.0);
        b.toggle(PianoRoll.into());
        b.toggle(Mixer.into());
        let l = b.layout();
        assert_eq!(open_bottom(&l), [Mixer]);
        assert_eq!(height_of(&l, Mixer), 520.0);
        assert_eq!(l.arrange_height, ARRANGE_ROWS);
    }

    /// Spec 3: one open band that does not fit is not folded; it gets what is left. In a window
    /// of 720 to 723 only the mixer with the lyrics strip is so.
    #[test]
    fn one_band_in_a_low_window_gets_the_rest() {
        let strip = Extras {
            lyrics_strip: true,
            ..Extras::default()
        };
        for h in [720.0, 723.0] {
            let l = opened(h, &[Mixer]).layout_for(strip);
            assert_eq!(open_bottom(&l), [Mixer], "{h}");
            assert!(l.lyrics_strip, "{h}");
            assert_eq!(l.arrange_height, 40.0);
            assert_eq!(
                height_of(&l, Mixer),
                h - 24.0 - 48.0 - 24.0 - 24.0 - 40.0 - 24.0 - 24.0,
                "{h}"
            );
        }
    }

    #[test]
    fn low_window_keeps_only_the_newest_band() {
        let mut b = bands(1080.0);
        b.toggle(History.into());
        b.toggle(Mixer.into());
        assert_eq!(b.set_window(MIN_WINDOW), Some(History));
        let l = b.layout();
        assert_eq!(open_bottom(&l), [Mixer]);
        assert_eq!(height_of(&l, Mixer), MIXER_MIN);
        assert_eq!(
            l.arrange_height,
            720.0 - 24.0 - 48.0 - 24.0 - 516.0 - 24.0 - 24.0
        );
    }

    #[test]
    fn toggle_closes_open_bottom_band() {
        let mut b = bands(1080.0);
        b.toggle(Mixer.into());
        b.toggle(Mixer.into());
        let l = b.layout();
        assert!(l.bottom.is_empty());
        assert!(!l.show_back_hint);
    }

    #[test]
    fn side_panels_share_one_place() {
        let mut b = bands(800.0);
        b.toggle(Shelf.into());
        b.toggle(Params.into());
        let l = b.layout();
        assert_eq!(l.side_front, Some(Params));
        assert_eq!(l.side_open, [Shelf, Params]);

        // Pressing the one behind brings it to the front.
        b.toggle(Shelf.into());
        let l = b.layout();
        assert_eq!(l.side_front, Some(Shelf));
        assert_eq!(l.side_open, [Params, Shelf]);

        // Pressing the front one again closes it.
        b.toggle(Shelf.into());
        let l = b.layout();
        assert_eq!(l.side_front, Some(Params));
        assert_eq!(l.side_open, [Params]);
    }

    #[test]
    fn side_panels_take_no_height() {
        let mut b = bands(800.0);
        b.toggle(Shelf.into());
        b.toggle(Params.into());
        let l = b.layout();
        assert_eq!(l.meter, MeterSize::Full);
        assert_eq!(l.arrange_height, 800.0 - 24.0 - 48.0 - 52.0 - 24.0 - 24.0);
        assert!(!l.show_back_hint);
    }

    #[test]
    fn back_order_then_arrange_only() {
        let mut b = bands(1080.0);
        b.toggle(Mixer.into());
        b.toggle(PianoRoll.into());
        b.toggle(Shelf.into());
        b.toggle(Params.into());

        assert!(b.back());
        assert_eq!(b.layout().side_open, [Shelf]);
        assert!(b.back());
        assert!(b.layout().side_open.is_empty());
        assert!(b.back());
        assert_eq!(open_bottom(&b.layout()), [Mixer]);
        assert!(b.back());
        assert!(b.layout().bottom.is_empty());
        assert!(!b.back());
        assert_eq!(b.layout(), bands(1080.0).layout());
    }

    #[test]
    fn back_always_returns_to_arrange_only() {
        let all = [
            Band::from(PianoRoll),
            Mixer.into(),
            History.into(),
            Shelf.into(),
            Params.into(),
        ];
        // Every sequence of up to 4 toggles.
        for n in 0..=4u32 {
            for code in 0..all.len().pow(n) {
                let mut b = bands(800.0);
                let mut c = code;
                for _ in 0..n {
                    b.toggle(all[c % all.len()]);
                    c /= all.len();
                }
                let mut presses = 0;
                while b.back() {
                    presses += 1;
                    assert!(presses <= 4);
                }
                assert_eq!(b.layout(), bands(800.0).layout());
            }
        }
    }

    #[test]
    fn go_arrange_keeps_side_panels() {
        let mut b = bands(1080.0);
        b.toggle(Shelf.into());
        b.toggle(Mixer.into());
        b.toggle(History.into());
        b.go_arrange();
        let l = b.layout();
        assert!(l.bottom.is_empty());
        assert_eq!(l.meter, MeterSize::Full);
        assert_eq!(l.arrange_height, 1080.0 - 24.0 - 48.0 - 52.0 - 24.0 - 24.0);
        assert_eq!(l.side_front, Some(Shelf));
        assert!(!l.show_back_hint);
    }

    #[test]
    fn folding_the_sides_folds_both_and_keeps_the_bands() {
        let mut b = bands(1080.0);
        b.toggle(PianoRoll.into());
        let alone = b.layout();
        b.toggle(Shelf.into());
        b.toggle(Params.into());
        b.fold_sides();
        assert_eq!(b.layout(), alone);
        b.fold_sides();
        assert_eq!(b.layout(), alone);
    }

    #[test]
    fn newest_band_is_never_folded() {
        let mut b = bands(800.0);
        b.toggle(PianoRoll.into());
        b.toggle(Mixer.into());
        assert_eq!(open_bottom(&b.layout()), [Mixer]);
    }

    #[test]
    fn shrinking_window_folds_oldest() {
        let mut b = bands(1080.0);
        b.toggle(Mixer.into());
        b.toggle(PianoRoll.into());
        b.set_window(WindowSize {
            width: 1280.0,
            height: 800.0,
        });
        assert_eq!(open_bottom(&b.layout()), [PianoRoll]);
    }

    /// Opens the bands in this order at this window height.
    fn opened(height: f64, order: &[BottomBand]) -> Bands {
        let mut b = bands(height);
        for &band in order {
            b.toggle(band.into());
        }
        b
    }

    /// Spec 3 "Adding up the piano roll height": the note area is the piano roll minus tools 32,
    /// chord row 24, ruler 20, velocity 72 and CC row 24, under an arrange of one track row.
    #[test]
    fn piano_roll_note_area_matches_spec_table() {
        for (window, notes, rows, share) in [
            (720.0, 268.0, 22.0, "37.2"),
            (768.0, 316.0, 26.0, "41.1"),
            (800.0, 348.0, 29.0, "43.5"),
            (1080.0, 588.0, 49.0, "54.4"),
        ] {
            let l = opened(window, &[PianoRoll]).layout();
            assert_eq!(l.meter.height(), 24.0, "window {window}");
            assert!(l.arrange_height >= ARRANGE_ROWS, "window {window}");
            let area = height_of(&l, PianoRoll) - 32.0 - 24.0 - 20.0 - 72.0 - 24.0;
            assert_eq!(area, notes, "window {window}");
            assert_eq!((area / 12.0).floor(), rows, "window {window}");
            assert_eq!(format!("{:.1}", area / window * 100.0), share);
            // 452 around the note area; from 49 rows on the rest goes to the arrange.
            if window - 452.0 <= 588.0 {
                assert_eq!(window - area, 452.0, "window {window}");
            } else {
                assert_eq!(height_of(&l, PianoRoll), PIANO_ROLL_MAX);
            }
        }
    }

    /// Spec 3 "Examples of splitting the height". `order` is oldest first; heights are arrange,
    /// then the bands top to bottom. `at_720: None` is "does not fit": the older band folds.
    #[test]
    fn split_examples_match_spec_table() {
        struct Row {
            order: &'static [BottomBand],
            fits: f64,
            track_row: f64,
            bands_largest: f64,
            at_720: Option<&'static [f64]>,
            at_1080: &'static [f64],
        }
        let rows = [
            Row {
                order: &[PianoRoll],
                fits: 476.0,
                track_row: 572.0,
                bands_largest: 1040.0,
                at_720: Some(&[136.0, 440.0]),
                at_1080: &[176.0, 760.0],
            },
            Row {
                order: &[Mixer],
                fits: 700.0,
                track_row: 796.0,
                bands_largest: 940.0,
                at_720: Some(&[60.0, 516.0]),
                at_1080: &[276.0, 660.0],
            },
            Row {
                order: &[History],
                fits: 432.0,
                track_row: 528.0,
                bands_largest: 528.0,
                at_720: Some(&[328.0, 248.0]),
                at_1080: &[688.0, 248.0],
            },
            Row {
                order: &[History, PianoRoll],
                fits: 724.0,
                track_row: 1288.0,
                bands_largest: 1192.0,
                at_720: None,
                at_1080: &[40.0, 648.0, 248.0],
            },
            Row {
                order: &[Mixer, PianoRoll],
                fits: 992.0,
                track_row: 1700.0,
                bands_largest: 1604.0,
                at_720: None,
                at_1080: &[40.0, 380.0, 516.0],
            },
            Row {
                order: &[History, Mixer],
                fits: 948.0,
                track_row: 1188.0,
                bands_largest: 1092.0,
                at_720: None,
                at_1080: &[40.0, 648.0, 248.0],
            },
        ];
        let heights = |l: &Layout| {
            let mut v = vec![l.arrange_height];
            v.extend(l.bottom.iter().map(|b| b.height));
            v
        };
        for row in rows {
            let name = format!("{:?}", row.order);
            let at = |h: f64| opened(h, row.order).layout();
            let smallest_all = |l: &Layout| l.bottom.iter().all(|b| b.height == smallest(b.band));
            let largest_all = |l: &Layout| l.bottom.iter().all(|b| b.height == largest(b.band));
            let alone = row.order.len() == 1;

            // "Fits": every band has its smallest height, and one px lower it does not.
            let l = at(row.fits);
            assert_eq!(l.bottom.len(), row.order.len(), "{name} fits");
            assert_eq!(l.arrange_height, 40.0, "{name} fits");
            assert!(smallest_all(&l), "{name} fits");
            let below = at(row.fits - 1.0);
            if alone {
                assert!(below.bottom[0].height < smallest(row.order[0]), "{name}");
            } else {
                assert_eq!(below.bottom.len(), 1, "{name} below fits");
            }

            // "Track row": from here the arrange shows a track row.
            let l = at(row.track_row);
            assert_eq!(l.arrange_height, ARRANGE_ROWS, "{name} track row");
            assert!(!l.arrange_overview, "{name} track row");
            assert!(at(row.track_row - 1.0).arrange_overview, "{name} track row");
            if alone {
                // (3b): the band waits at its smallest until the arrange has its track row.
                assert!(smallest_all(&l), "{name} track row");
            }

            // "Bands largest": from here the arrange grows again.
            let l = at(row.bands_largest);
            assert!(largest_all(&l), "{name} largest");
            let waits = if alone { ARRANGE_ROWS } else { SIZE_OVERVIEW };
            assert_eq!(l.arrange_height, waits, "{name} largest");
            let above = at(row.bands_largest + 1.0).arrange_height;
            assert_eq!(above, waits + 1.0, "{name} largest");
            if row.order.iter().any(|&b| smallest(b) < largest(b)) {
                let l = at(row.bands_largest - 1.0);
                assert!(!largest_all(&l), "{name} largest");
                assert_eq!(l.arrange_height, waits, "{name} largest");
            }

            // "Window 720".
            let mut b = bands(720.0);
            let mut folded = None;
            for &band in row.order {
                folded = b.toggle(band.into());
            }
            let l = b.layout();
            match row.at_720 {
                Some(expected) => {
                    assert_eq!(folded, None, "{name} 720");
                    assert_eq!(heights(&l), expected, "{name} 720");
                }
                None => {
                    let older = Fold {
                        band: row.order[0],
                        why: FoldWhy::TooLow,
                    };
                    assert_eq!(folded, Some(older), "{name} 720");
                    assert_eq!(open_bottom(&l), [row.order[1]], "{name} 720");
                }
            }

            // "Window 1080".
            let l = at(1080.0);
            assert_eq!(heights(&l), row.at_1080, "{name} 1080");
            assert_eq!(l.meter, MeterSize::Slim, "{name} 1080");
        }
    }

    /// Spec 3 (3b) with lanes above the tracks: the arrange stops where a track row shows.
    #[test]
    fn arrange_takes_its_track_rows_with_one_band() {
        let tempo = Extras {
            timeline_open: true,
            ..Extras::default()
        };
        let l = opened(720.0, &[PianoRoll]).layout_for(tempo);
        assert_eq!(l.arrange_height, ARRANGE_ROWS + SIZE_LANE);
        assert!(!l.arrange_overview);
        assert_eq!(height_of(&l, PianoRoll), 392.0);
        // Every lane above the tracks: tempo 48, 「歌詞」, 「コード」 and sections 24 each.
        let all = Extras {
            timeline_open: true,
            lyrics_lane: true,
            chords_lane: true,
            sections_lane: true,
            ..Extras::default()
        };
        let l = opened(720.0, &[PianoRoll]).layout_for(all);
        assert_eq!(l.arrange_height, 136.0 + 48.0 + 3.0 * 24.0);
        assert!(!l.arrange_overview);
        assert_eq!(height_of(&l, PianoRoll), 576.0 - 256.0);
        // Not enough under the mixer's smallest: the overview, stretched.
        let l = opened(720.0, &[Mixer]).layout_for(tempo);
        assert_eq!((l.arrange_height, l.arrange_overview), (60.0, true));
        assert_eq!(height_of(&l, Mixer), MIXER_MIN);
        // The history does not grow: the arrange has the rest, lanes or not.
        let l = opened(720.0, &[History]).layout_for(tempo);
        assert_eq!((l.arrange_height, l.arrange_overview), (328.0, false));
        // Two bands: the arrange stays 40 until both are at their largest.
        let l = opened(1080.0, &[History, PianoRoll]).layout_for(tempo);
        assert_eq!((l.arrange_height, l.arrange_overview), (40.0, true));
        assert_eq!(height_of(&l, PianoRoll), 648.0);
    }

    /// Spec 3, dragged borders: a band open alone with a chosen height grows to it before (3b),
    /// so the border under the arrange can still be dragged up.
    #[test]
    fn a_chosen_height_alone_grows_before_the_track_rows() {
        let mut b = opened(720.0, &[PianoRoll]);
        assert_eq!(height_of(&b.layout(), PianoRoll), 440.0);
        assert!(choose_height(&mut b, PianoRoll, 536.0));
        let l = b.layout();
        assert_eq!((l.arrange_height, l.arrange_overview), (40.0, true));
        assert_eq!(height_of(&l, PianoRoll), 536.0);
        // A height lower than the automatic one: the arrange takes the rest.
        assert!(choose_height(&mut b, PianoRoll, 300.0));
        let l = b.layout();
        assert_eq!((l.arrange_height, l.arrange_overview), (276.0, false));
        assert_eq!(height_of(&l, PianoRoll), 300.0);
        // More than fits: brought to what fits, the arrange keeps its 40.
        let mut b = with(
            PaneSizes {
                piano_roll: Some(600.0),
                ..PaneSizes::default()
            },
            opened(720.0, &[PianoRoll]),
        );
        let l = b.layout();
        assert_eq!((l.arrange_height, height_of(&l, PianoRoll)), (40.0, 536.0));
        // A taller window: the wish first, then the track rows, then the arrange has the rest.
        b.set_window(sized(1280.0, 1080.0));
        let l = b.layout();
        assert_eq!((l.arrange_height, height_of(&l, PianoRoll)), (336.0, 600.0));
        // With two bands a chosen height waits for (4) and (5), as before.
        let b = with(
            PaneSizes {
                mixer: Some(660.0),
                ..PaneSizes::default()
            },
            opened(1080.0, &[History, Mixer]),
        );
        assert_eq!(b.layout().arrange_height, 40.0);
        assert_eq!(height_of(&b.layout(), Mixer), 648.0);
    }

    /// Spec 3 "The lyrics strip and the mixer": with the mixer open alone the strip takes its 24
    /// even below the mixer's smallest; from 724 on the mixer is never under its smallest. The
    /// strip is there at every height, so between 796 and 819 it turns the arrange's track row
    /// into the overview (spec 3: nothing goes away when the window grows).
    #[test]
    fn the_mixer_alone_gives_the_lyrics_strip_its_24() {
        let strip = Extras {
            lyrics_strip: true,
            ..Extras::default()
        };
        let l = opened(720.0, &[Mixer]).layout_for(strip);
        assert!(l.lyrics_strip);
        assert_eq!((l.arrange_height, l.arrange_overview), (40.0, true));
        assert_eq!(height_of(&l, Mixer), 512.0);
        assert_eq!(l.arrange_height + 24.0 + 512.0, 576.0);
        let l = opened(724.0, &[Mixer]).layout_for(strip);
        assert_eq!((l.arrange_height, height_of(&l, Mixer)), (40.0, MIXER_MIN));
        for h in (724..2400).map(f64::from) {
            let l = opened(h, &[Mixer]).layout_for(strip);
            assert!(l.lyrics_strip, "{h}");
            assert!(height_of(&l, Mixer) >= MIXER_MIN, "{h}");
        }
        for (h, arrange, overview, rows_without) in [
            (795.0, 111.0, true, false),
            (796.0, 112.0, true, true),
            (800.0, 116.0, true, true),
            (819.0, 135.0, true, true),
            (820.0, 136.0, false, true),
        ] {
            let b = opened(h, &[Mixer]);
            let l = b.layout_for(strip);
            assert!(l.lyrics_strip, "{h}");
            assert_eq!(
                (l.arrange_height, l.arrange_overview),
                (arrange, overview),
                "{h}"
            );
            assert_eq!(height_of(&l, Mixer), MIXER_MIN, "{h}");
            assert_eq!(!b.layout().arrange_overview, rows_without, "{h}");
        }
        // The lines of the strip also show the lyrics lane, a row of the arrange: 820 to 843.
        let both = Extras {
            lyrics_lane: true,
            ..strip
        };
        let lane = Extras {
            lyrics_strip: false,
            ..both
        };
        for (h, turns) in [(819.0, false), (820.0, true), (843.0, true), (844.0, false)] {
            let b = opened(h, &[Mixer]);
            let (with, without) = (b.layout_for(both), b.layout_for(lane));
            assert!(with.lyrics_strip, "{h}");
            assert_eq!(
                with.arrange_overview && !without.arrange_overview,
                turns,
                "{h}"
            );
        }
        // Any other band only where it keeps its smallest.
        let l = opened(720.0, &[PianoRoll]).layout_for(strip);
        assert!(l.lyrics_strip);
        assert_eq!((l.arrange_height, height_of(&l, PianoRoll)), (136.0, 416.0));
    }

    const ORDERS: [&[BottomBand]; 9] = [
        &[PianoRoll],
        &[Mixer],
        &[History],
        &[PianoRoll, Mixer],
        &[Mixer, PianoRoll],
        &[PianoRoll, History],
        &[History, PianoRoll],
        &[Mixer, History],
        &[History, Mixer],
    ];

    /// Writes `ui/tests/fixtures/layout.table.json`, which `ui/tests/scenes/layoutTable.test.ts`
    /// replays through the fake's copy of these rules. Written only when it differs: a table that
    /// is not the committed one shows up in `git status`.
    #[test]
    fn write_the_layout_table_for_the_screen() {
        const HEIGHTS: [f64; 19] = [
            720.0, 721.0, 723.0, 724.0, 740.0, 768.0, 796.0, 800.0, 900.0, 940.0, 1040.0, 1080.0,
            1188.0, 1192.0, 1288.0, 1440.0, 1604.0, 1700.0, 2160.0,
        ];
        let name = |band: BottomBand| match band {
            PianoRoll => "pianoRoll",
            Mixer => "mixer",
            History => "history",
        };
        let sets = [&[][..]].into_iter().chain(ORDERS);
        let mut cases: Vec<(f64, &[BottomBand], PaneSizes)> = sets
            .flat_map(|order| HEIGHTS.map(|h| (h, order, PaneSizes::default())))
            .collect();
        let roll = PaneSizes {
            piano_roll: Some(600.0),
            ..PaneSizes::default()
        };
        let mixer = PaneSizes {
            mixer: Some(660.0),
            ..PaneSizes::default()
        };
        cases.extend([
            (720.0, &[PianoRoll][..], roll),
            (1080.0, &[PianoRoll][..], roll),
            (1080.0, &[History, Mixer][..], mixer),
            (1440.0, &[History, Mixer][..], mixer),
        ]);
        let mut rows = Vec::new();
        for (h, order, chosen) in cases {
            for timeline_open in [false, true] {
                for lyrics_strip in [false, true] {
                    let mut b = bands(h);
                    let mut folded = None;
                    for &band in order {
                        folded = b.toggle(band.into());
                    }
                    let mut wished = serde_json::Map::new();
                    for band in [PianoRoll, Mixer, History] {
                        if let Some(size) = chosen.height(band) {
                            b.choose(band.into(), Some(size));
                            wished.insert(name(band).into(), size.into());
                        }
                    }
                    let l = b.layout_for(Extras {
                        timeline_open,
                        lyrics_strip,
                        ..Extras::default()
                    });
                    let folded = folded.map(|f| {
                        let why = match f.why {
                            FoldWhy::Third => "third",
                            FoldWhy::TooLow => "tooLow",
                        };
                        serde_json::json!({ "band": name(f.band), "why": why })
                    });
                    let lower: Vec<_> = (l.bottom.iter())
                        .map(|o| serde_json::json!({ "band": name(o.band), "height": o.height }))
                        .collect();
                    let meter = match l.meter {
                        MeterSize::Full => "full",
                        MeterSize::Slim => "slim",
                    };
                    let row = serde_json::json!({
                        "window": h,
                        "open": order.iter().map(|&b| name(b)).collect::<Vec<_>>(),
                        "chosen": wished,
                        "timelineOpen": timeline_open,
                        "lyricsStrip": lyrics_strip,
                        "folded": folded,
                        "layout": {
                            "meter": meter,
                            "arrangeHeight": l.arrange_height,
                            "arrangeOverview": l.arrange_overview,
                            "lower": lower,
                            "lyricsStrip": l.lyrics_strip,
                        },
                    });
                    rows.push(format!("  {row}"));
                }
            }
        }
        let table = format!("{{\"rows\": [\n{}\n]}}\n", rows.join(",\n"));
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/tests/fixtures/layout.table.json");
        if std::fs::read_to_string(&path).ok().as_deref() != Some(table.as_str()) {
            std::fs::write(&path, &table).unwrap();
        }
        assert_eq!(rows.len(), (10 * HEIGHTS.len() + 4) * 4);
    }

    /// Writes `ui/src/bridge/generated/layout.ts`: the numbers of these rules that the fake's copy
    /// of the rules reads, and that `ui/tests/design/bandSizes.test.ts` ties to `tokens.ts`.
    /// Written only when it differs, as the table above.
    #[test]
    fn write_the_band_sizes_for_the_screen() {
        let sizes = [
            ("SIZE_MENUBAR", SIZE_MENUBAR),
            ("SIZE_TRANSPORT", SIZE_TRANSPORT),
            ("SIZE_BANDROW", SIZE_BANDROW),
            ("SIZE_STATUS", SIZE_STATUS),
            ("SIZE_METER_FULL", SIZE_METER_FULL),
            ("SIZE_METER_SLIM", SIZE_METER_SLIM),
            ("SIZE_OVERVIEW", SIZE_OVERVIEW),
            ("ARRANGE_ROWS", ARRANGE_ROWS),
            ("SIZE_LANE", SIZE_LANE),
            ("SIZE_ROW", SIZE_ROW),
            ("PIANO_ROLL_MIN", PIANO_ROLL_MIN),
            ("PIANO_ROLL_MAX", PIANO_ROLL_MAX),
            ("MIXER_MIN", MIXER_MIN),
            ("MIXER_MAX", MIXER_MAX),
            ("HISTORY", HISTORY),
            ("BAND_TOOLS", BAND_TOOLS),
            ("SIZE_SHELF", SIZE_SHELF),
            ("SIZE_TAB_V", SIZE_TAB_V),
            ("WORK_MIN_WIDTH", WORK_MIN_WIDTH),
        ];
        let mut ts = String::from(
            "// Written by `cargo test -p meloet-core`. Do not edit this file manually.\n\n\
             /** The sizes of the band rules (crates/meloet-core/src/layout.rs), px at 100 %. */\n",
        );
        for (name, value) in sizes {
            ts += &format!("export const {name} = {value};\n");
        }
        ts += &format!(
            "export const MIN_WINDOW = {{ width: {}, height: {} }};\n\n\
             /** Lower bands open at once, besides the arrange view. */\n\
             export const MAX_BOTTOM_OPEN = {MAX_BOTTOM_OPEN};\n",
            MIN_WINDOW.width, MIN_WINDOW.height,
        );
        // Whole px, as the screen's tokens are.
        assert!((ts.lines().filter(|l| l.starts_with("export"))).all(|l| !l.contains('.')));
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/bridge/generated/layout.ts");
        if std::fs::read_to_string(&path).ok().as_deref() != Some(ts.as_str()) {
            std::fs::write(&path, &ts).unwrap();
        }
    }

    /// Spec 3: a taller window never takes anything away. Every set of bands, from the smallest
    /// window (and from where two bands fit together) up, in steps of 1 px, with and without the
    /// lyrics strip. With one band open or none the strip is there at every height from 720, so
    /// track rows never turn into the overview as the window grows. With two bands open the
    /// strip still comes once 24 are left over the bands' smallest (out of what they had grown)
    /// and leaves where it would turn track rows into the overview; nothing else changes there.
    #[test]
    fn growing_window_keeps_the_bands_and_shrinks_nothing() {
        let strip_of = |l: &Layout| if l.lyrics_strip { SIZE_METER_SLIM } else { 0.0 };
        for order in ORDERS.iter().copied().chain([&[][..]]) {
            for start in [MIN_WINDOW.height, 1000.0] {
                for (timeline_open, lyrics_lane, lyrics_strip) in [
                    (false, false, false),
                    (true, false, false),
                    (false, false, true),
                    (true, false, true),
                    (false, true, true),
                    (true, true, true),
                ] {
                    let extras = Extras {
                        timeline_open,
                        lyrics_lane,
                        lyrics_strip,
                        ..Extras::default()
                    };
                    let mut b = opened(start, order);
                    let mut last = b.layout_for(extras);
                    let mut h = start;
                    while h < 2399.0 {
                        h += 1.0;
                        let folded = b.set_window(sized(1280.0, h));
                        let name = format!("{order:?} {start} {extras:?} {h}");
                        assert_eq!(folded, None, "{name}");
                        let l = b.layout_for(extras);
                        assert_eq!(open_bottom(&l), open_bottom(&last), "{name}");
                        assert_eq!(l.meter, last.meter, "{name}");
                        assert!(
                            l.arrange_height + strip_of(&l)
                                >= last.arrange_height + strip_of(&last),
                            "{name}"
                        );
                        if l.lyrics_strip == last.lyrics_strip {
                            assert!(l.arrange_height >= last.arrange_height, "{name}");
                            assert!(last.arrange_overview || !l.arrange_overview, "{name}");
                            for (now, before) in l.bottom.iter().zip(&last.bottom) {
                                assert!(now.height >= before.height, "{name}");
                            }
                        } else {
                            assert!(l.bottom.len() >= 2, "{name}");
                        }
                        if lyrics_strip && l.bottom.len() <= 1 {
                            assert!(l.lyrics_strip, "{name}");
                        }
                        last = l;
                    }
                }
            }
        }
    }

    /// The heights always add up to the window, with the lyrics strip too.
    #[test]
    fn heights_add_up_to_the_window() {
        for order in ORDERS.iter().copied().chain([&[][..]]) {
            for h in (720..2400).map(f64::from) {
                let b = opened(h, order);
                assert!(b.spare() >= 0.0, "{order:?} {h}");
                for strip in [false, true] {
                    let l = b.layout_for(Extras {
                        lyrics_strip: strip,
                        ..Extras::default()
                    });
                    let bands: f64 = l.bottom.iter().map(|b| b.height).sum();
                    let strip = if l.lyrics_strip { SIZE_METER_SLIM } else { 0.0 };
                    let sum = 24.0 + 48.0 + l.meter.height() + strip + l.arrange_height + bands;
                    assert_eq!(sum + 24.0 + 24.0, h, "{order:?}");
                }
            }
        }
    }

    #[test]
    fn meter_is_slim_exactly_while_a_bottom_band_is_open() {
        for h in [720.0, 800.0, 959.0, 960.0, 1080.0, 2000.0] {
            assert_eq!(bands(h).layout().meter, MeterSize::Full, "{h}");
            for band in [PianoRoll, Mixer, History] {
                let mut b = opened(h, &[band]);
                assert_eq!(b.layout().meter, MeterSize::Slim, "{h} {band:?}");
                b.toggle(band.into());
                assert_eq!(b.layout().meter, MeterSize::Full, "{h} {band:?}");
            }
            let mut b = bands(h);
            b.toggle(Shelf.into());
            b.toggle(Params.into());
            assert_eq!(b.layout().meter, MeterSize::Full, "{h}");
        }
    }

    #[test]
    fn overview_only_depends_on_the_arrange_height() {
        // Nothing open in a window 720 high: 720 - 24 - 48 - 52 - 24 - 24 = 548.
        assert!(!bands(720.0).layout().arrange_overview);
        // The piano roll open with tall arrange rows above it.
        let l = opened(1080.0, &[PianoRoll]).layout();
        assert_eq!(l.arrange_height, 176.0);
        assert!(!l.arrange_overview);
        // The mixer open, 135 left.
        let l = opened(795.0, &[Mixer]).layout();
        assert_eq!(l.arrange_height, 135.0);
        assert!(l.arrange_overview);
    }

    /// The older band grows only after the newest reached its largest height.
    #[test]
    fn newest_band_grows_first() {
        // 1300: 1300 - 144 - 40 - 292 - 516 = 308 to share.
        let l = opened(1300.0, &[Mixer, PianoRoll]).layout();
        assert_eq!(height_of(&l, PianoRoll), 292.0 + 308.0);
        assert_eq!(height_of(&l, Mixer), 516.0);
        let l = opened(1300.0, &[PianoRoll, Mixer]).layout();
        assert_eq!(height_of(&l, Mixer), 660.0);
        assert_eq!(height_of(&l, PianoRoll), 292.0 + 308.0 - 144.0);
        assert_eq!(l.arrange_height, 40.0);
        // Opening a band again makes it the newest.
        let mut b = opened(1300.0, &[PianoRoll, Mixer]);
        b.toggle(PianoRoll.into());
        b.toggle(PianoRoll.into());
        assert_eq!(height_of(&b.layout(), Mixer), 516.0);
    }

    #[test]
    fn folds_are_reported_with_the_reason() {
        let too_low = |band| Fold {
            band,
            why: FoldWhy::TooLow,
        };
        // Too low for both: the older one folds and is named.
        let mut b = opened(800.0, &[Mixer]);
        assert_eq!(b.toggle(PianoRoll.into()), Some(too_low(Mixer)));
        // A third band: the oldest folds, even where all three would fit.
        let mut b = opened(1300.0, &[Mixer, History]);
        assert_eq!(
            b.toggle(PianoRoll.into()),
            Some(Fold {
                band: Mixer,
                why: FoldWhy::Third,
            })
        );
        assert_eq!(open_bottom(&b.layout()), [PianoRoll, History]);
        // A third band that then does not fit beside the second: the later fold is named.
        let mut b = opened(960.0, &[History, Mixer]);
        assert_eq!(b.toggle(PianoRoll.into()), Some(too_low(Mixer)));
        assert_eq!(open_bottom(&b.layout()), [PianoRoll]);
        // Closing a band folds nothing.
        let mut b = opened(1080.0, &[Mixer, History]);
        assert_eq!(b.toggle(History.into()), None);
        // A lower window.
        let mut b = opened(1080.0, &[Mixer, PianoRoll]);
        let low = WindowSize {
            width: 1280.0,
            height: 967.0,
        };
        assert_eq!(b.set_window(low), Some(Mixer));
        assert_eq!(b.set_window(low), None);
    }

    #[test]
    fn folded_band_stays_folded_in_a_taller_window() {
        let mut b = opened(1080.0, &[Mixer, PianoRoll]);
        let size = |height| WindowSize {
            width: 1280.0,
            height,
        };
        b.set_window(size(800.0));
        b.set_window(size(2000.0));
        assert_eq!(open_bottom(&b.layout()), [PianoRoll]);
    }

    /// Spec 3 (94-92): the arrange view's 40 comes first. A window 960 high at 100 %
    /// with the piano roll, the mixer and the tempo band open: the piano roll is folded, and the
    /// mixer alone leaves the arrange its track rows under the tempo band (3b). With two bands
    /// and 156 left the arrange is the overview, not track rows 36 high.
    #[test]
    fn the_arrange_views_40_comes_first() {
        let mut b = bands(960.0);
        assert_eq!(b.toggle(PianoRoll.into()), None);
        assert_eq!(
            b.toggle(Mixer.into()),
            Some(Fold {
                band: PianoRoll,
                why: FoldWhy::TooLow
            })
        );
        let l = b.layout_with(true);
        assert_eq!(open_bottom(&l), [Mixer]);
        assert_eq!(l.arrange_height, ARRANGE_ROWS + SIZE_LANE);
        assert!(!l.arrange_overview);
        assert_eq!(height_of(&l, Mixer), 960.0 - 144.0 - 184.0);
        // Two bands at their largest, 156 left.
        let b = opened(1192.0 + 116.0, &[History, PianoRoll]);
        let l = b.layout_with(true);
        let left = l.arrange_height;
        assert_eq!(left, 156.0);
        assert!(left >= ARRANGE_ROWS && left - 72.0 - SIZE_LANE < 64.0);
        assert!(
            l.arrange_overview,
            "one track does not fit under the tempo band"
        );
        assert!(
            !b.layout().arrange_overview,
            "the tempo band shut: one track fits"
        );
        // Tall enough for the ruler, the tempo band and one track.
        let mut b = bands(800.0);
        b.toggle(History.into());
        let l = b.layout_with(true);
        assert!(l.arrange_height >= ARRANGE_ROWS + SIZE_LANE);
        assert!(!l.arrange_overview);
        // Any window: the arrange view keeps 40, and track rows keep room for one track.
        let orders: [&[BottomBand]; 4] = [
            &[PianoRoll, History],
            &[Mixer, History],
            &[History, Mixer],
            &[PianoRoll],
        ];
        for h in (720..1400).step_by(7).map(f64::from) {
            for order in orders {
                for open in [false, true] {
                    let l = opened(h, order).layout_with(open);
                    assert!(l.arrange_height >= SIZE_OVERVIEW, "{h} {order:?}");
                    let ruler = 72.0 + if open { SIZE_LANE } else { 0.0 };
                    assert!(
                        l.arrange_overview || l.arrange_height - ruler >= 64.0,
                        "{h} {order:?} {open}"
                    );
                }
            }
        }
    }

    fn sum(l: &Layout) -> f64 {
        l.arrange_height + l.bottom.iter().map(|b| b.height).sum::<f64>()
    }

    fn mixer_alone(l: &Layout) -> bool {
        open_bottom(l) == [Mixer]
    }

    /// The lowest a band gets with the lyrics strip from 720 on: its smallest, but the mixer open
    /// alone gives the strip up to 4 of its own (spec 3 "The lyrics strip and the mixer").
    fn strip_floor(l: &Layout, open: &OpenBand) -> f64 {
        if mixer_alone(l) {
            512.0
        } else {
            smallest(open.band)
        }
    }

    /// The strip's 24 come out of the arrange and the bands, at 1280 × 720 and 1280 × 800 with
    /// every band that opens there, and the lane is counted in the arrange's rows.
    #[test]
    fn the_lyrics_strip_fits_1280_by_720_and_800() {
        let strip = Extras {
            lyrics_strip: true,
            ..Extras::default()
        };
        let at_720: [&[BottomBand]; 4] = [&[], &[PianoRoll], &[Mixer], &[History]];
        let at_800: [&[BottomBand]; 5] = [
            &[],
            &[PianoRoll],
            &[Mixer],
            &[History],
            &[PianoRoll, History],
        ];
        let cases = (at_720.map(|order| (720.0, order)).into_iter())
            .chain(at_800.map(|order| (800.0, order)));
        for (h, order) in cases {
            let b = opened(h, order);
            let without = b.layout();
            let with = b.layout_for(strip);
            assert!(with.lyrics_strip, "{h} {order:?}");
            assert!(!without.lyrics_strip);
            assert_eq!(sum(&with), sum(&without) - SIZE_METER_SLIM, "{h} {order:?}");
            assert_eq!(open_bottom(&with), order.to_vec());
            if order != [Mixer] {
                assert_eq!(
                    with.arrange_overview, without.arrange_overview,
                    "{h} {order:?}"
                );
            }
            for open in &with.bottom {
                assert!(open.height >= strip_floor(&with, open), "{h} {order:?}");
            }
        }
        // No lower band: 628 → 604, still track rows.
        let l = bands(800.0).layout_for(strip);
        assert_eq!((l.arrange_height, l.arrange_overview), (604.0, false));
        // The piano roll: the arrange keeps its track row, the roll gives the 24.
        let l = opened(800.0, &[PianoRoll]).layout_for(strip);
        assert_eq!(
            (l.arrange_height, l.arrange_overview),
            (ARRANGE_ROWS, false)
        );
        assert_eq!(height_of(&l, PianoRoll), 520.0 - SIZE_METER_SLIM);
        // The mixer at 800: the strip still comes, and the arrange's track row (136) turns into
        // the overview (116); the mixer keeps its smallest.
        let b = opened(800.0, &[Mixer]);
        assert_eq!(
            (b.layout().arrange_height, b.layout().arrange_overview),
            (ARRANGE_ROWS, false)
        );
        let l = b.layout_for(strip);
        assert!(l.lyrics_strip);
        assert_eq!((l.arrange_height, l.arrange_overview), (116.0, true));
        assert_eq!(height_of(&l, Mixer), MIXER_MIN);
    }

    /// Never a band below its smallest, nor track rows turned into the overview: then the strip
    /// is not shown. The mixer open alone is the one exception to both, as
    /// `the_mixer_alone_gives_the_lyrics_strip_its_24` says.
    #[test]
    fn the_lyrics_strip_never_squeezes() {
        let orders: [&[BottomBand]; 5] = [
            &[],
            &[PianoRoll],
            &[Mixer, History],
            &[History, Mixer],
            &[PianoRoll, History],
        ];
        for h in (720..1400).step_by(3).map(f64::from) {
            for order in orders {
                for lane in [false, true] {
                    let b = opened(h, order);
                    let extras = Extras {
                        lyrics_lane: lane,
                        lyrics_strip: true,
                        ..Extras::default()
                    };
                    let without = b.layout_for(Extras {
                        lyrics_strip: false,
                        ..extras
                    });
                    let with = b.layout_for(extras);
                    assert_eq!(with.lyrics_lane, lane);
                    if mixer_alone(&with) {
                        assert!(with.lyrics_strip, "{h} {order:?}");
                    } else {
                        assert_eq!(
                            with.arrange_overview, without.arrange_overview,
                            "{h} {order:?}"
                        );
                    }
                    if with.lyrics_strip {
                        assert_eq!(sum(&with), sum(&without) - SIZE_METER_SLIM, "{h} {order:?}");
                        assert!(with.arrange_height >= SIZE_OVERVIEW);
                        for open in &with.bottom {
                            assert!(open.height >= strip_floor(&with, open), "{h} {order:?}");
                        }
                    } else {
                        assert_eq!(with, without, "{h} {order:?}");
                    }
                }
            }
        }
        // The lane is a row of the arrange: one track no longer fits under it (two bands at
        // their largest, 146 left).
        let b = opened(1192.0 + 106.0, &[History, PianoRoll]);
        assert_eq!(b.layout().arrange_height, ARRANGE_ROWS + 10.0);
        assert!(!b.layout().arrange_overview);
        let lane = Extras {
            lyrics_lane: true,
            ..Extras::default()
        };
        assert!(b.layout_for(lane).arrange_overview);
        let chords = Extras {
            chords_lane: true,
            ..Extras::default()
        };
        assert!(b.layout_for(chords).arrange_overview);
        assert!(b.layout_for(chords).chords_lane);
    }

    // ---- Chosen sizes (user) ----

    fn choose_height(b: &mut Bands, band: BottomBand, height: f64) -> bool {
        b.choose(band.into(), Some(height))
    }

    fn sized(width: f64, height: f64) -> WindowSize {
        WindowSize { width, height }
    }

    fn with(chosen: PaneSizes, b: Bands) -> Bands {
        Bands { chosen, ..b }
    }

    const CHOSEN: [PaneSizes; 4] = [
        PaneSizes {
            piano_roll: Some(400.0),
            mixer: None,
            history: None,
            right: None,
        },
        PaneSizes {
            piano_roll: None,
            mixer: Some(560.0),
            history: Some(320.0),
            right: None,
        },
        PaneSizes {
            piano_roll: Some(900.0),
            mixer: Some(516.0),
            history: Some(248.0),
            right: None,
        },
        PaneSizes {
            piano_roll: Some(292.0),
            mixer: Some(700.0),
            history: Some(500.0),
            right: Some(500.0),
        },
    ];

    #[test]
    fn a_chosen_height_is_kept_and_the_arrange_takes_the_rest() {
        let mut b = opened(800.0, &[PianoRoll]);
        assert!(choose_height(&mut b, PianoRoll, 400.0));
        let l = b.layout();
        assert_eq!(height_of(&l, PianoRoll), 400.0);
        assert_eq!(l.arrange_height, 800.0 - 144.0 - 400.0);
        assert!(!l.arrange_overview);
        assert_eq!(b.chosen().piano_roll, Some(400.0));
        // The same again changes nothing.
        assert!(!choose_height(&mut b, PianoRoll, 400.0));
        // A taller window: the arrange grows, the piano roll stays.
        b.set_window(sized(1280.0, 1080.0));
        let l = b.layout();
        assert_eq!(height_of(&l, PianoRoll), 400.0);
        assert_eq!(l.arrange_height, 1080.0 - 144.0 - 400.0);
    }

    /// A wish is never more than fits, the arrange keeps its 40, and the spec's smallest stays
    /// the floor; a band that is chosen may go over the spec's largest.
    #[test]
    fn a_chosen_height_is_a_wish_between_the_smallest_and_what_fits() {
        let mut b = opened(1300.0, &[PianoRoll]);
        assert!(choose_height(&mut b, PianoRoll, 900.0));
        assert_eq!(height_of(&b.layout(), PianoRoll), 900.0);
        const { assert!(900.0 > PIANO_ROLL_MAX) };
        // Lower: brought down to what fits.
        b.set_window(sized(1280.0, 720.0));
        let l = b.layout();
        assert_eq!(height_of(&l, PianoRoll), 720.0 - 144.0 - 40.0);
        assert_eq!(l.arrange_height, 40.0);
        // Taller again: the wish comes back.
        b.set_window(sized(1280.0, 1300.0));
        assert_eq!(height_of(&b.layout(), PianoRoll), 900.0);
        // What is kept is what fits the window then, and never under the smallest.
        assert!(choose_height(&mut b, PianoRoll, 5000.0));
        assert_eq!(b.chosen().piano_roll, Some(1300.0 - 144.0 - 40.0));
        assert!(choose_height(&mut b, PianoRoll, 10.0));
        assert_eq!(b.chosen().piano_roll, Some(PIANO_ROLL_MIN));
        assert_eq!(height_of(&b.layout(), PianoRoll), PIANO_ROLL_MIN);
        // The history, whose smallest and largest are the same, can be made taller.
        let mut b = opened(1080.0, &[History]);
        assert!(choose_height(&mut b, History, 400.0));
        assert_eq!(height_of(&b.layout(), History), 400.0);
    }

    #[test]
    fn a_double_click_gives_the_automatic_size_back() {
        for order in ORDERS {
            for h in [720.0, 800.0, 1080.0, 1300.0] {
                let auto = opened(h, order).layout();
                let mut b = opened(h, order);
                b.toggle(Shelf.into());
                for &band in order {
                    choose_height(&mut b, band, smallest(band) + 10.0);
                }
                b.choose(Band::Side(Shelf), Some(400.0));
                for &band in order {
                    b.choose(band.into(), None);
                }
                b.choose(Band::Side(Params), None);
                b.toggle(Shelf.into());
                assert_eq!(b.layout(), auto, "{order:?} {h}");
                assert!(b.chosen().is_empty(), "{order:?} {h}");
            }
        }
    }

    #[test]
    fn sizes_are_taken_only_for_what_is_open() {
        let mut b = opened(1080.0, &[Mixer]);
        assert!(!choose_height(&mut b, PianoRoll, 400.0));
        assert!(!b.choose(Band::Side(Shelf), Some(400.0)));
        assert!(!b.choose(Band::Bottom(Mixer), Some(f64::NAN)));
        assert!(b.chosen().is_empty());
        // Automatic again works for anything.
        let mut b = Bands::new(sized(1280.0, 1080.0)).with_chosen(CHOSEN[1]);
        assert!(b.choose(Band::Bottom(Mixer), None));
        assert!(!b.choose(Band::Bottom(Mixer), None));
        assert_eq!(b.chosen().mixer, None);
        assert_eq!(b.chosen().history, Some(320.0));
    }

    /// With wishes the folding rules and the order of spec 3 stay: the same bands are open as
    /// with none, a taller window takes nothing away, and the heights add up to the window.
    #[test]
    fn chosen_heights_keep_the_rules_of_the_split() {
        for chosen in CHOSEN {
            for order in ORDERS.iter().copied().chain([&[][..]]) {
                for start in [720.0, 800.0, 1080.0] {
                    let mut auto = opened(start, order);
                    let mut b = with(chosen, auto.clone());
                    let mut last = b.layout();
                    let mut h = start;
                    while h < 1800.0 {
                        h += 3.0;
                        let name = format!("{chosen:?} {order:?} {h}");
                        let window = sized(1280.0, h);
                        assert_eq!(b.set_window(window), auto.set_window(window), "{name}");
                        let l = b.layout();
                        assert_eq!(open_bottom(&l), open_bottom(&auto.layout()), "{name}");
                        assert_eq!(l.meter, last.meter, "{name}");
                        assert!(l.arrange_height >= last.arrange_height, "{name}");
                        assert!(l.arrange_height >= SIZE_OVERVIEW, "{name}");
                        for (now, before) in l.bottom.iter().zip(&last.bottom) {
                            assert!(now.height >= before.height, "{name}");
                        }
                        if b.spare() >= 0.0 {
                            assert_eq!(b.fixed() + sum(&l), h, "{name}");
                            for open in &l.bottom {
                                assert!(open.height >= smallest(open.band), "{name}");
                            }
                        }
                        last = l;
                    }
                }
            }
        }
    }

    /// The screen moves a border by `by` (down), keeping the arrange at 40 or more and each
    /// band at its smallest (or at its height, when it is lower already), as the drag does.
    fn dragged(l: &Layout, border: usize, by: f64) -> (f64, Vec<f64>) {
        let floor = |open: &OpenBand| smallest(open.band).min(open.height);
        let mut arrange = l.arrange_height;
        let mut heights: Vec<f64> = l.bottom.iter().map(|b| b.height).collect();
        if border == 0 {
            let top = &l.bottom[0];
            let by = by.clamp(SIZE_OVERVIEW - arrange, top.height - floor(top));
            arrange += by;
            heights[0] -= by;
        } else {
            let (top, low) = (&l.bottom[0], &l.bottom[1]);
            let by = by.clamp(floor(top) - top.height, low.height - floor(low));
            heights[0] += by;
            heights[1] -= by;
        }
        (arrange, heights)
    }

    /// The release keeps the heights of the open bands as shown: the layout that comes back is
    /// what the drag showed, with and without sizes chosen before.
    #[test]
    fn a_released_drag_is_what_it_showed() {
        for chosen in [PaneSizes::default(), CHOSEN[0], CHOSEN[1], CHOSEN[3]] {
            for order in ORDERS {
                for h in [720.0, 800.0, 1080.0, 1300.0, 1600.0] {
                    let start = with(chosen, opened(h, order));
                    let l = start.layout();
                    for border in 0..l.bottom.len() {
                        for by in [-500.0, -97.0, -1.0, 1.0, 13.0, 200.0, 800.0] {
                            let (arrange, heights) = dragged(&l, border, by);
                            if heights == l.bottom.iter().map(|b| b.height).collect::<Vec<_>>() {
                                continue;
                            }
                            let mut b = start.clone();
                            for (open, &height) in l.bottom.iter().zip(&heights) {
                                choose_height(&mut b, open.band, height);
                            }
                            let after = b.layout();
                            let name = format!("{chosen:?} {order:?} {h} {border} {by}");
                            assert_eq!(after.arrange_height, arrange, "{name}");
                            let shown: Vec<f64> = after.bottom.iter().map(|b| b.height).collect();
                            assert_eq!(shown, heights, "{name}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_right_panel_keeps_its_chosen_width_while_the_arrange_keeps_its_room() {
        let mut b = Bands::new(sized(1280.0, 800.0));
        let l = b.layout();
        assert_eq!((l.right_width, l.right_width_max), (320.0, 1280.0 - 704.0));
        assert_eq!(WORK_MIN_WIDTH, 680.0);
        b.toggle(Shelf.into());
        assert!(b.choose(Band::Side(Shelf), Some(500.0)));
        assert_eq!(b.layout().right_width, 500.0);
        // One place, one width: the params panel in front has it too.
        b.toggle(Params.into());
        assert_eq!(b.layout().right_width, 500.0);
        // Never more than leaves the arrange its room, never under size.shelf.
        assert!(b.choose(Band::Side(Params), Some(900.0)));
        assert_eq!(b.chosen().right, Some(576.0));
        assert!(b.choose(Band::Side(Params), Some(100.0)));
        assert_eq!(b.chosen().right, Some(SIZE_SHELF));
        b.set_window(sized(1920.0, 1080.0));
        b.choose(Band::Side(Params), Some(1000.0));
        assert_eq!(b.layout().right_width, 1000.0);
        // A narrower window brings it in, a wider one gives the wish back.
        b.set_window(sized(1600.0, 900.0));
        let l = b.layout();
        assert_eq!((l.right_width, l.right_width_max), (896.0, 896.0));
        b.set_window(sized(1280.0, 720.0));
        let l = b.layout();
        assert_eq!((l.right_width, l.right_width_max), (576.0, 576.0));
        b.set_window(sized(1920.0, 1080.0));
        assert_eq!(b.layout().right_width, 1000.0);
        // Automatic again.
        assert!(b.choose(Band::Side(Shelf), None));
        assert_eq!(b.layout().right_width, SIZE_SHELF);
        // Heights do not care about the width.
        let auto = opened(1080.0, &[Mixer]).layout();
        let mut b = opened(1080.0, &[Mixer]);
        b.toggle(Shelf.into());
        b.choose(Band::Side(Shelf), Some(500.0));
        assert_eq!(b.layout().bottom, auto.bottom);
        assert_eq!(b.layout().arrange_height, auto.arrange_height);
    }

    /// The lyrics strip still never squeezes a band nor turns track rows into the overview; the
    /// mixer open alone gives it room down to 512.
    #[test]
    fn the_lyrics_strip_with_chosen_heights() {
        let orders: [&[BottomBand]; 4] = [
            &[PianoRoll],
            &[Mixer],
            &[History, Mixer],
            &[PianoRoll, History],
        ];
        let strip = Extras {
            lyrics_strip: true,
            ..Extras::default()
        };
        for chosen in CHOSEN {
            for h in (720..1400).step_by(5).map(f64::from) {
                for order in orders {
                    let b = with(chosen, opened(h, order));
                    let without = b.layout();
                    let with = b.layout_for(strip);
                    if mixer_alone(&with) {
                        assert!(with.lyrics_strip, "{h} {order:?}");
                    } else {
                        assert_eq!(with.arrange_overview, without.arrange_overview);
                    }
                    if with.lyrics_strip {
                        assert_eq!(sum(&with), sum(&without) - SIZE_METER_SLIM, "{h} {order:?}");
                        assert!(with.arrange_height >= SIZE_OVERVIEW);
                        for open in &with.bottom {
                            assert!(open.height >= strip_floor(&with, open), "{h} {order:?}");
                        }
                    } else {
                        assert_eq!(with, without, "{h} {order:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn sizes_no_drag_gives_are_left_out() {
        let read = PaneSizes {
            piano_roll: Some(-3.0),
            mixer: Some(0.0),
            history: Some(f64::INFINITY),
            right: Some(400.0),
        };
        let b = Bands::new(MIN_WINDOW).with_chosen(read);
        assert_eq!(
            b.chosen(),
            PaneSizes {
                right: Some(400.0),
                ..PaneSizes::default()
            }
        );
    }
}
