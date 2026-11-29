//! How the line of a lane goes from one point to the next (docs/architecture.md 27-4).
//!
//! A curve bends the share of the way done, 0..=1 over the ticks, into the share of the
//! height done: `value = a + (b − a) · shape(share)`. `shape` rises from 0 to 1, so the line
//! never leaves the values of its two points.
//!
//! Every curve is built from one map, `bias(x, m) = x / ((1/m − 2)(1 − x) + 1)`, which is at
//! `m` in the middle. A piece of it, stretched to 0..=1 both ways, is the same map with
//! another `m`: a point put on a bend leaves the line as it was. The screen has the same
//! arithmetic (`ui/src/components/automation/curve.ts`), in f64, so both get the same bits.

/// How far from the middle the line's middle goes at the amount 1, as a share of the height.
pub const BEND_MOST: f64 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CurveKind {
    /// One bend: a slow start (amount above 0) or a fast start (below 0).
    #[default]
    Bend,
    /// Two bends that meet in the middle: slow at both ends (amount above 0), or fast at
    /// both ends (below 0).
    S,
}

/// The curve of the line from the point that has it to the next one. The amount is in
/// −1..=1, kept in steps of 1 / [`AMOUNT_STEPS`] so that a point stays 16 bytes; at 0 the
/// line is straight and the kind is `Bend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Curve {
    kind: CurveKind,
    steps: i16,
}

/// The steps of the amount 1.
pub const AMOUNT_STEPS: i16 = i16::MAX;

impl Default for Curve {
    fn default() -> Curve {
        Curve::LINE
    }
}

fn bias(x: f64, middle: f64) -> f64 {
    x / ((1.0 / middle - 2.0) * (1.0 - x) + 1.0)
}

impl Curve {
    pub const LINE: Curve = Curve {
        kind: CurveKind::Bend,
        steps: 0,
    };

    /// An amount that is not a number gives the straight line; one past −1 or 1 stops there.
    pub fn new(kind: CurveKind, amount: f32) -> Curve {
        if amount.is_nan() {
            return Curve::LINE;
        }
        let steps = (amount.clamp(-1.0, 1.0) * f32::from(AMOUNT_STEPS)).round() as i16;
        Curve::from_steps(kind, steps)
    }

    /// The amount as it is kept and sent: `steps` / [`AMOUNT_STEPS`]. −32768 is −1.
    pub fn from_steps(kind: CurveKind, steps: i16) -> Curve {
        match steps.max(-AMOUNT_STEPS) {
            0 => Curve::LINE,
            steps => Curve { kind, steps },
        }
    }

    pub fn kind(self) -> CurveKind {
        self.kind
    }

    pub fn steps(self) -> i16 {
        self.steps
    }

    pub fn amount(self) -> f32 {
        (f64::from(self.steps) / f64::from(AMOUNT_STEPS)) as f32
    }

    pub fn is_line(self) -> bool {
        self.steps == 0
    }

    fn middle(self) -> f64 {
        0.5 - BEND_MOST * (f64::from(self.steps) / f64::from(AMOUNT_STEPS))
    }

    /// The share of the height done at the share `x` of the way, both 0..=1.
    pub fn shape(self, x: f64) -> f64 {
        if self.is_line() {
            return x;
        }
        let m = self.middle();
        match self.kind {
            CurveKind::Bend => bias(x, m),
            CurveKind::S if x < 0.5 => bias(2.0 * x, m) / 2.0,
            CurveKind::S => 1.0 - bias(2.0 - 2.0 * x, m) / 2.0,
        }
    }

    /// Where along the way the hand holds the curve: its middle, or for an S the middle of
    /// its first half.
    pub fn handle(kind: CurveKind) -> f64 {
        match kind {
            CurveKind::Bend => 0.5,
            CurveKind::S => 0.25,
        }
    }

    /// The curve of `kind` whose line is at the share `height` of the height where the hand
    /// holds it ([`Curve::handle`]), as near as the amount lets it.
    pub fn through(kind: CurveKind, height: f64) -> Curve {
        let middle = match kind {
            CurveKind::Bend => height,
            CurveKind::S => 2.0 * height,
        };
        Curve::new(kind, ((0.5 - middle) / BEND_MOST) as f32)
    }

    /// The bend that is this curve from the share `from` of the way to `to`: the same line
    /// when the piece lies in one bend (all of a `Bend`, one half of an `S`), else the bend
    /// through the piece's middle.
    pub fn piece(self, from: f64, to: f64) -> Curve {
        if self.is_line() {
            return Curve::LINE;
        }
        let (low, high) = (self.shape(from), self.shape(to));
        if high <= low {
            return Curve::LINE;
        }
        let middle = self.shape((from + to) / 2.0);
        Curve::through(CurveKind::Bend, (middle - low) / (high - low))
    }
}
