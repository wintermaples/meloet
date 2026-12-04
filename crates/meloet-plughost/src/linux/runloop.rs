//! The run loop VST3 has a Linux host give its plugins: file descriptors to watch and timers
//! to call, all on the main thread. A plugin's window lives on these (its own X11 connection
//! is one of the descriptors).
//!
//! One loop for the process, whatever object a plugin asked for it (the host context, the
//! frame of a view). What a plugin registers from another thread than the main one is never
//! called.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use vst3::ComPtr;
use vst3::ComRef;
use vst3::Steinberg::Linux::{
    FileDescriptor, IEventHandler, IEventHandlerTrait, ITimerHandler, ITimerHandlerTrait,
    TimerInterval,
};
use vst3::Steinberg::{kInvalidArgument, kResultOk, tresult};

struct Timer {
    every: Duration,
    due: Instant,
    handler: ComPtr<ITimerHandler>,
}

/// A descriptor that `poll` found hung up or not open, with nothing to read, is left out of
/// [`watched`] for this long after its handler was called: else every `poll` would come back
/// at once for as long as the plugin keeps it.
const REST: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Loop {
    watched: Vec<(FileDescriptor, ComPtr<IEventHandler>)>,
    /// Descriptors left out of `poll` until then ([`REST`]).
    resting: Vec<(FileDescriptor, Instant)>,
    timers: Vec<Timer>,
}

thread_local! {
    static LOOP: RefCell<Loop> = RefCell::new(Loop::default());
}

/// # Safety
/// `handler` is null or a valid `IEventHandler`.
pub unsafe fn watch(handler: *mut IEventHandler, fd: FileDescriptor) -> tresult {
    // SAFETY: as the caller says.
    let Some(handler) = (unsafe { ComRef::from_raw(handler) }) else {
        return kInvalidArgument;
    };
    LOOP.with_borrow_mut(|l| {
        l.watched.push((fd, handler.to_com_ptr()));
        l.resting.retain(|(at, _)| *at != fd);
    });
    kResultOk
}

pub fn unwatch(handler: *mut IEventHandler) -> tresult {
    let gone = LOOP.with_borrow_mut(|l| {
        let mut gone = Vec::new();
        let mut at = 0;
        while at < l.watched.len() {
            if l.watched[at].1.as_ptr() == handler {
                gone.push(l.watched.remove(at));
            } else {
                at += 1;
            }
        }
        l.resting
            .retain(|(fd, _)| !gone.iter().any(|(at, _)| at == fd));
        gone
    });
    // Let go of outside the borrow: the plugin may come back in here from its release.
    let found = !gone.is_empty();
    drop(gone);
    if found { kResultOk } else { kInvalidArgument }
}

/// # Safety
/// `handler` is null or a valid `ITimerHandler`.
pub unsafe fn start_timer(handler: *mut ITimerHandler, milliseconds: TimerInterval) -> tresult {
    // SAFETY: as the caller says.
    let Some(handler) = (unsafe { ComRef::from_raw(handler) }) else {
        return kInvalidArgument;
    };
    let every = Duration::from_millis(milliseconds.max(1));
    LOOP.with_borrow_mut(|l| {
        l.timers.push(Timer {
            every,
            due: Instant::now() + every,
            handler: handler.to_com_ptr(),
        });
    });
    kResultOk
}

pub fn stop_timer(handler: *mut ITimerHandler) -> tresult {
    let gone = LOOP.with_borrow_mut(|l| {
        let mut gone = Vec::new();
        let mut at = 0;
        while at < l.timers.len() {
            if l.timers[at].handler.as_ptr() == handler {
                gone.push(l.timers.remove(at));
            } else {
                at += 1;
            }
        }
        gone
    });
    let found = !gone.is_empty();
    drop(gone);
    if found { kResultOk } else { kInvalidArgument }
}

/// Adds the descriptors the plugins want watched, for `poll`.
pub fn watched(polled: &mut Vec<libc::pollfd>) {
    let now = Instant::now();
    LOOP.with_borrow_mut(|l| {
        l.resting.retain(|(_, until)| *until > now);
        let resting = &l.resting;
        let awake = (l.watched.iter()).filter(|(fd, _)| resting.iter().all(|(at, _)| at != fd));
        polled.extend(awake.map(|(fd, _)| libc::pollfd {
            fd: *fd,
            events: libc::POLLIN,
            revents: 0,
        }));
    });
}

/// How long until the next timer is due; `None` with no timer.
pub fn next_timer() -> Option<Duration> {
    let now = Instant::now();
    LOOP.with_borrow(|l| {
        (l.timers.iter())
            .map(|timer| timer.due.saturating_duration_since(now))
            .min()
    })
}

/// Calls the handlers of the descriptors that `poll` found readable (`polled` as
/// [`watched`] made it) and the timers that are due.
pub fn turn(polled: &[libc::pollfd]) {
    if LOOP.with_borrow(|l| l.watched.is_empty() && l.timers.is_empty()) {
        return;
    }
    // The handlers are taken out before any is called: a plugin registers and unregisters
    // from inside its handlers.
    let ready: Vec<(FileDescriptor, ComPtr<IEventHandler>, libc::c_short)> =
        LOOP.with_borrow(|l| {
            (l.watched.iter())
                .filter_map(|(fd, handler)| {
                    let found = polled.iter().filter(|p| p.fd == *fd);
                    let revents = found.fold(0, |all, p| all | p.revents);
                    (revents != 0).then(|| (*fd, handler.clone(), revents))
                })
                .collect()
        });
    for (fd, handler, revents) in ready {
        let still = LOOP.with_borrow(|l| {
            (l.watched.iter()).any(|(at, h)| *at == fd && h.as_ptr() == handler.as_ptr())
        });
        if still {
            // SAFETY: a handler the plugin registered and has not taken back.
            unsafe { handler.onFDIsSet(fd) };
            if revents & libc::POLLIN == 0 {
                LOOP.with_borrow_mut(|l| {
                    let kept = l.watched.iter().any(|(at, _)| *at == fd);
                    if kept && l.resting.iter().all(|(at, _)| *at != fd) {
                        l.resting.push((fd, Instant::now() + REST));
                    }
                });
            }
        }
    }
    let now = Instant::now();
    let due: Vec<ComPtr<ITimerHandler>> = LOOP.with_borrow_mut(|l| {
        (l.timers.iter_mut())
            .filter(|timer| timer.due <= now)
            .map(|timer| {
                timer.due = now + timer.every;
                timer.handler.clone()
            })
            .collect()
    });
    for handler in due {
        let still =
            LOOP.with_borrow(|l| (l.timers.iter()).any(|t| t.handler.as_ptr() == handler.as_ptr()));
        if still {
            // SAFETY: as above.
            unsafe { handler.onTimer() };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::fd::AsRawFd;

    use vst3::{Class, ComWrapper};

    use super::*;

    /// Counts the times it is called.
    struct Counted(Cell<u32>);

    impl Class for Counted {
        type Interfaces = (IEventHandler,);
    }

    impl IEventHandlerTrait for Counted {
        unsafe fn onFDIsSet(&self, _fd: FileDescriptor) {
            self.0.set(self.0.get() + 1);
        }
    }

    /// The descriptors `watched` lists, after a `poll` of them that does not wait.
    fn polled() -> Vec<libc::pollfd> {
        let mut polled = Vec::new();
        watched(&mut polled);
        // SAFETY: `polled` holds that many valid pollfds.
        unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, 0) };
        polled
    }

    #[test]
    fn a_descriptor_that_only_says_it_hung_up_is_left_out_of_the_poll_for_a_while() {
        let (read, write) = std::io::pipe().unwrap();
        let fd = read.as_raw_fd();
        let counted = ComWrapper::new(Counted(Cell::new(0)));
        let handler = counted.to_com_ptr::<IEventHandler>().unwrap();
        // SAFETY: a handler of this test, alive until its end.
        assert_eq!(unsafe { watch(handler.as_ptr(), fd) }, kResultOk);
        drop(write);

        let first = polled();
        assert!(
            first
                .iter()
                .any(|p| p.fd == fd && p.revents & libc::POLLHUP != 0)
        );
        turn(&first);
        assert_eq!(counted.0.get(), 1);
        let next = polled();
        assert!(next.iter().all(|p| p.fd != fd), "{} polled again", fd);
        turn(&next);
        assert_eq!(counted.0.get(), 1);

        // Watched again by the plugin: in the poll at once.
        assert_eq!(unwatch(handler.as_ptr()), kResultOk);
        // SAFETY: as above.
        assert_eq!(unsafe { watch(handler.as_ptr(), fd) }, kResultOk);
        let again = polled();
        assert!(again.iter().any(|p| p.fd == fd));
        turn(&again);
        assert_eq!(counted.0.get(), 2);

        // And after the rest.
        std::thread::sleep(Duration::from_millis(1200));
        assert!(polled().iter().any(|p| p.fd == fd));
        assert_eq!(unwatch(handler.as_ptr()), kResultOk);
    }
}
