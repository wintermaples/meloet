//! 「効果 ▾」 of the input meter (spec 3, round 13 V2): what is heard of a vocal track through
//! 「モニター」 gets 「リバーブ」 and 「明るさ」. The recording never does. Kept per vocal track
//! in the song's `Session`: changing it is not a step.

/// 「リバーブ」 goes from 0 to this, in whole percent.
pub const MONITOR_REVERB_MAX: u8 = 100;
/// 「明るさ」 goes from minus this to this, in dB, by tenths.
pub const MONITOR_BRIGHTNESS_MAX_DB: f32 = 6.0;
const BRIGHTNESS_MAX_TENTHS: i8 = 60;

/// The two values of 「効果 ▾」. The default is what a vocal track starts with: both off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MonitorFx {
    reverb: u8,
    brightness_tenths: i8,
}

impl MonitorFx {
    /// Rounded to whole percent and to tenths of a dB, and brought into the ranges; a value
    /// that is not a number is 0.
    pub fn new(reverb_percent: f32, brightness_db: f32) -> MonitorFx {
        let number = |v: f32| if v.is_nan() { 0.0 } else { v };
        let reverb = number(reverb_percent)
            .round()
            .clamp(0.0, f32::from(MONITOR_REVERB_MAX)) as u8;
        let max = f32::from(BRIGHTNESS_MAX_TENTHS);
        let brightness_tenths = (number(brightness_db) * 10.0).round().clamp(-max, max) as i8;
        MonitorFx {
            reverb,
            brightness_tenths,
        }
    }

    /// 0..=100.
    pub fn reverb_percent(self) -> u8 {
        self.reverb
    }

    /// −6.0..=6.0, by tenths.
    pub fn brightness_db(self) -> f32 {
        f32::from(self.brightness_tenths) / 10.0
    }

    /// Nothing is done to what is heard.
    pub fn is_off(self) -> bool {
        self == MonitorFx::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_rounded_and_kept_in_their_ranges() {
        let fx = MonitorFx::new(29.6, 1.26);
        assert_eq!((fx.reverb_percent(), fx.brightness_db()), (30, 1.3));
        let fx = MonitorFx::new(140.0, -9.0);
        assert_eq!((fx.reverb_percent(), fx.brightness_db()), (100, -6.0));
        let fx = MonitorFx::new(-3.0, 6.04);
        assert_eq!((fx.reverb_percent(), fx.brightness_db()), (0, 6.0));
        assert!(MonitorFx::new(f32::NAN, f32::NAN).is_off());
        assert!(MonitorFx::new(0.4, -0.04).is_off());
        assert!(!MonitorFx::new(0.0, -0.1).is_off());
        assert_eq!(MonitorFx::new(0.0, -0.1).brightness_db(), -0.1);
    }
}
