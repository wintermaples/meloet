//! Forward FFTs of complex numbers in f64, by rustfft. The plan and its scratch are made in
//! [`Fft::new`]; [`Fft::forward`] allocates nothing and takes no lock.

use std::sync::Arc;

use rustfft::FftPlanner;

pub use rustfft::num_complex::Complex64 as Complex;

pub struct Fft {
    plan: Arc<dyn rustfft::Fft<f64>>,
    scratch: Box<[Complex]>,
}

impl Fft {
    /// `n` is a power of two, at least 2.
    pub fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two() && n >= 2, "an FFT of {n}");
        let plan = FftPlanner::new().plan_fft_forward(n);
        let scratch = vec![Complex::default(); plan.get_inplace_scratch_len()].into_boxed_slice();
        Fft { plan, scratch }
    }

    /// X[k] = Σ x[j]·e^(−2πijk/n), without scaling.
    pub fn forward(&mut self, data: &mut [Complex]) {
        assert_eq!(data.len(), self.plan.len());
        self.plan.process_with_scratch(data, &mut self.scratch);
    }
}
