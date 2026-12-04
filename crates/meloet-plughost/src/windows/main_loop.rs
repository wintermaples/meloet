//! What the main thread sleeps on in `host` mode (`crate::control`): the control channel
//! only, for now. No window is made here yet and no plugin asks to have anything watched.

use std::time::Duration;

use meloet_plugin::launch::{self, Channel};

use crate::window::Display;

#[derive(Default)]
pub struct MainLoop {}

impl MainLoop {
    /// Sleeps until the channel has something, or for `nap` at most (`None`: no limit).
    /// Whether the channel has something (or closed).
    pub fn sleep(&mut self, channel: &Channel, _: Option<&Display>, nap: Option<Duration>) -> bool {
        launch::wait_readable(channel, nap.unwrap_or(Duration::MAX))
    }

    pub fn turn(&self) {}
}

pub fn next_timer() -> Option<Duration> {
    None
}
