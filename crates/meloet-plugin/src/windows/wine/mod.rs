//! The side of a host process that runs under Wine (`crate::wine`).

pub(crate) mod channel;
pub(crate) mod shm;
pub(crate) mod wake;

/// Whether this process runs under Wine.
pub fn is_wine() -> bool {
    false
}
