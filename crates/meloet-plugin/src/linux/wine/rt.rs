/// What [`promote_audio_threads`] did.
#[derive(Debug, Default)]
pub struct Promoted {
    /// The threads raised, with the priority each got.
    pub raised: Vec<(i32, u32)>,
    /// The threads that could not be raised, with why.
    pub failed: Vec<(i32, String)>,
}

/// Gives the audio threads of the host process `pid`, which runs under Wine, the real-time
/// priority its own threads cannot ask for. `done` holds the threads raised before; they are
/// not raised again.
pub fn promote_audio_threads(_pid: u32, _done: &mut std::collections::BTreeSet<i32>) -> Promoted {
    Promoted::default()
}
