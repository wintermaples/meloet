//! What meloet measures of sound: a rendering heard as numbers ([`hearing`]: BS.1770 loudness
//! and true peak, band levels, the clash map) and the master and the input as they are heard
//! now ([`live`]: the analysis thread behind the spectrum, the finishing meters, the tuner and
//! 「聞きくらべ」). It holds no song state and no rules: core decides what is measured and when.

pub mod fft;
pub mod hearing;
pub mod live;
