//! What the main thread sleeps on in `host` mode (`crate::control`): the control socket, the
//! X11 connection of the windows, and the descriptors the plugins asked to have watched
//! ([`runloop`]), all in one `poll`.

use std::os::fd::{AsFd, AsRawFd};
use std::time::Duration;

use meloet_plugin::launch::Channel;

use super::runloop;
use crate::window::Display;

#[derive(Default)]
pub struct MainLoop {
    polled: Vec<libc::pollfd>,
    /// Where the plugins' descriptors begin in `polled`.
    own: usize,
}

impl MainLoop {
    /// Sleeps until the socket, the windows or a plugin's descriptor has something, or for
    /// `nap` at most (`None`: no limit). Whether the socket has something (or closed).
    pub fn sleep(
        &mut self,
        socket: &Channel,
        display: Option<&Display>,
        nap: Option<Duration>,
    ) -> bool {
        let polled = &mut self.polled;
        polled.clear();
        let watch = |fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        polled.push(watch(socket.as_fd().as_raw_fd()));
        if let Some(display) = display {
            polled.push(watch(display.fd()));
        }
        self.own = polled.len();
        runloop::watched(polled);
        // Rounded up: a nap cut short by a millisecond would spin until the time has come.
        let ms = nap.map_or(-1, |nap| nap.as_micros().div_ceil(1000) as i32);
        // SAFETY: `polled` holds that many valid pollfds.
        unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, ms) };
        polled[0].revents != 0
    }

    /// Calls the handlers of the plugins' descriptors the last sleep found readable, and the
    /// plugins' timers that are due.
    pub fn turn(&self) {
        runloop::turn(&self.polled[self.own..]);
    }
}

/// How long until a plugin's next timer is due; `None` with no timer.
pub fn next_timer() -> Option<Duration> {
    runloop::next_timer()
}
