//! Not supported yet: no control socket can be made here, so `crate::control` never runs.

use std::time::Duration;

use meloet_plugin::launch::Channel;

use crate::window::Display;

#[derive(Default)]
pub struct MainLoop {}

impl MainLoop {
    pub fn sleep(&mut self, _: &Channel, _: Option<&Display>, _: Option<Duration>) -> bool {
        false
    }

    pub fn turn(&self) {}
}

pub fn next_timer() -> Option<Duration> {
    None
}
