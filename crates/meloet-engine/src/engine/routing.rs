//! Where the sound of a track or of a folder's bus goes after its strip, and the order the
//! buses are rendered in (round 13 P1, round 14 M1).
//!
//! A track goes to the master or to a bus. A bus goes to the master or to another bus, and
//! is rendered after every bus that goes to it, so what it is given in a piece is whole
//! when its turn comes. The buses never go round in a loop: [`BusRoutes::set`] refuses the
//! way that would close one.

use crate::mixer::FOLDER_BUSES;

/// Where a sound goes after its strip: `to`, and while `left` > 0 still a part of it to
/// `from`, going down in a straight line. `None` is the master.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Route {
    pub to: Option<usize>,
    pub from: Option<usize>,
    pub left: u32,
}

fn bit(bus: Option<usize>) -> u32 {
    bus.filter(|&b| b < FOLDER_BUSES).map_or(0, |b| 1u32 << b)
}

impl Route {
    pub fn set(&mut self, to: Option<usize>, fade: u32) {
        if to == self.to {
            return;
        }
        if self.left > 0 && to == self.from {
            // Back the way it came: the fade turns around where it is.
            self.from = self.to;
            self.to = to;
            self.left = fade.saturating_sub(self.left);
            return;
        }
        // A fade under way to a third way ends where it is: the way it fades from is dropped.
        self.from = self.to;
        self.to = to;
        self.left = fade;
    }

    /// The buses that are to be summed in this piece.
    pub fn buses(&self) -> u32 {
        bit(self.to) | if self.left > 0 { bit(self.from) } else { 0 }
    }
}

/// The ways of the buses, and the order they give.
pub(super) struct BusRoutes {
    routes: [Route; FOLDER_BUSES],
    /// Every bus once: each after the buses that go to it, or still fade out into it.
    order: [u8; FOLDER_BUSES],
}

impl BusRoutes {
    pub fn new() -> BusRoutes {
        BusRoutes {
            routes: [Route::default(); FOLDER_BUSES],
            order: std::array::from_fn(|b| b as u8),
        }
    }

    pub fn order(&self) -> [u8; FOLDER_BUSES] {
        self.order
    }

    pub fn route_mut(&mut self, bus: usize) -> &mut Route {
        &mut self.routes[bus]
    }

    /// The bus `bus` goes to `to` (`None`: the master), the way before fading into the new
    /// one over `fade` frames. `false`, and nothing changes, for a bus that is not there, for
    /// a bus to itself, and when the sound would come back to `bus` through the buses after
    /// `to`.
    pub fn set(&mut self, bus: usize, to: Option<usize>, fade: u32) -> bool {
        if bus >= FOLDER_BUSES || to.is_some_and(|t| t >= FOLDER_BUSES) {
            return false;
        }
        let mut at = to;
        let mut ends = false;
        for _ in 0..=FOLDER_BUSES {
            match at {
                None => {
                    ends = true;
                    break;
                }
                Some(a) if a == bus => return false,
                Some(a) => at = self.routes[a].to,
            }
        }
        if !ends {
            return false;
        }
        self.routes[bus].set(to, fade);
        if !self.sort() {
            // Only a way that still fades out can close a ring now: the fades end where
            // they are, and the ways the buses go by have none.
            self.end_fades();
            self.sort();
        }
        true
    }

    /// The bus goes to the master again, at once.
    pub fn reset(&mut self, bus: usize) {
        if let Some(route) = self.routes.get_mut(bus) {
            *route = Route::default();
            self.sort();
        }
    }

    pub fn end_fades(&mut self) {
        for route in &mut self.routes {
            route.left = 0;
        }
    }

    /// The buses that sound in a piece when the tracks go to `fed` and fade out of them:
    /// those, and the buses their sound goes on to.
    pub fn used(&self, fed: u32) -> u32 {
        let mut used = fed;
        for &b in &self.order {
            if used & (1 << b) != 0 {
                used |= self.routes[usize::from(b)].buses();
            }
        }
        used
    }

    /// For each bus, the delay of the way from it to the master, itself counted: `own` gives
    /// the delay of one bus's strip.
    pub fn delays(&self, own: impl Fn(usize) -> u32) -> [u32; FOLDER_BUSES] {
        let mut delays = [0u32; FOLDER_BUSES];
        for &b in self.order.iter().rev() {
            let b = usize::from(b);
            let after = self.routes[b].to.map_or(0, |to| delays[to]);
            delays[b] = own(b).saturating_add(after);
        }
        delays
    }

    /// Puts every bus after the buses that feed it. `false` when some feed each other round
    /// in a ring: those come last, in their own order.
    fn sort(&mut self) -> bool {
        let mut feeds = [0u32; FOLDER_BUSES];
        for (b, route) in self.routes.iter().enumerate() {
            let mut into = route.buses();
            while into != 0 {
                let to = into.trailing_zeros() as usize;
                into &= into - 1;
                feeds[to] |= 1 << b;
            }
        }
        let mut placed = 0u32;
        let mut k = 0;
        loop {
            let before = k;
            for (b, fed_by) in feeds.iter().enumerate() {
                if placed & (1 << b) == 0 && fed_by & !placed == 0 {
                    self.order[k] = b as u8;
                    k += 1;
                    placed |= 1 << b;
                }
            }
            if k == before {
                break;
            }
        }
        let whole = k == FOLDER_BUSES;
        for b in 0..FOLDER_BUSES {
            if placed & (1 << b) == 0 {
                self.order[k] = b as u8;
                k += 1;
            }
        }
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(routes: &BusRoutes, bus: usize) -> usize {
        (routes.order().iter())
            .position(|&b| usize::from(b) == bus)
            .unwrap()
    }

    #[test]
    fn every_bus_comes_after_the_buses_that_go_to_it() {
        let mut r = BusRoutes::new();
        assert_eq!(r.order(), std::array::from_fn(|b| b as u8));
        // 0 → 5 → 2 → the master, and 9 → 2.
        assert!(r.set(5, Some(2), 0));
        assert!(r.set(0, Some(5), 0));
        assert!(r.set(9, Some(2), 0));
        assert!(place(&r, 0) < place(&r, 5));
        assert!(place(&r, 5) < place(&r, 2));
        assert!(place(&r, 9) < place(&r, 2));
        let mut seen: Vec<u8> = r.order().to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..FOLDER_BUSES as u8).collect::<Vec<_>>());
        // The buses a track into 0 makes sound: the whole way down.
        assert_eq!(r.used(1 << 0), 1 << 0 | 1 << 5 | 1 << 2);
        assert_eq!(r.used(1 << 9), 1 << 9 | 1 << 2);
        assert_eq!(r.used(0), 0);
        // The delays add up along the way.
        let delays = r.delays(|b| match b {
            0 => 10,
            2 => 7,
            5 => 100,
            _ => 0,
        });
        assert_eq!(
            (delays[0], delays[5], delays[2], delays[9]),
            (117, 107, 7, 7)
        );
    }

    #[test]
    fn a_way_that_closes_a_ring_is_refused() {
        let mut r = BusRoutes::new();
        assert!(!r.set(3, Some(3), 0));
        assert!(!r.set(FOLDER_BUSES, None, 0));
        assert!(!r.set(0, Some(FOLDER_BUSES), 0));
        assert!(r.set(1, Some(2), 0));
        assert!(r.set(2, Some(3), 0));
        assert!(!r.set(3, Some(1), 0));
        assert!(!r.set(2, Some(1), 0));
        assert_eq!(r.route_mut(3).to, None);
        assert_eq!(r.route_mut(2).to, Some(3));
        // Out of the chain, the other direction is free.
        assert!(r.set(2, None, 0));
        assert!(r.set(3, Some(1), 0));
        assert!(place(&r, 3) < place(&r, 1));
        assert!(place(&r, 1) < place(&r, 2));
    }

    #[test]
    fn a_fade_that_would_close_a_ring_ends_where_it_is() {
        let mut r = BusRoutes::new();
        assert!(r.set(1, Some(2), 0));
        // 1 leaves 2 for the master and still fades out of it; 2 → 1 is no ring of ways,
        // but with the fade it is one.
        assert!(r.set(1, None, 480));
        assert_eq!(r.route_mut(1).left, 480);
        assert_eq!(r.used(1 << 1), 1 << 1 | 1 << 2);
        assert!(r.set(2, Some(1), 480));
        assert_eq!(r.route_mut(1).left, 0);
        assert_eq!(r.route_mut(2).left, 0);
        assert!(place(&r, 2) < place(&r, 1));
        assert_eq!(r.used(1 << 2), 1 << 2 | 1 << 1);
    }

    #[test]
    fn a_bus_made_new_goes_to_the_master() {
        let mut r = BusRoutes::new();
        assert!(r.set(4, Some(0), 100));
        r.reset(4);
        assert_eq!(*r.route_mut(4), Route::default());
        assert_eq!(r.used(1 << 4), 1 << 4);
        // What went to it still does, until it is told otherwise.
        assert!(r.set(7, Some(4), 0));
        r.reset(4);
        assert_eq!(r.used(1 << 7), 1 << 7 | 1 << 4);
    }

    #[test]
    fn a_route_turns_around_where_it_is() {
        let mut route = Route::default();
        route.set(Some(1), 480);
        assert_eq!((route.to, route.from, route.left), (Some(1), None, 480));
        route.left = 100;
        route.set(None, 480);
        assert_eq!((route.to, route.from, route.left), (None, Some(1), 380));
        route.set(None, 480);
        assert_eq!(route.left, 380);
        route.set(Some(2), 480);
        assert_eq!((route.to, route.from, route.left), (Some(2), None, 480));
    }
}
