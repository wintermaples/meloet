//! Files a plugin drags out of its window and lets go of where nothing takes them and no
//! window of this process is: over meloet's own window, it may be, which a host under Wine
//! cannot see (docs/architecture.md 20-17). The hook that watches the drag is
//! `os::dragout` (Windows, under Wine only); what it finds waits here until the main thread
//! (`crate::control`) tells meloet.
//!
//! The rules here need no Windows, so that their tests run on every OS.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// What `DoDragDrop` returns when the source says to drop, whether or not a target took it.
pub const DRAGDROP_S_DROP: i32 = 0x0004_0100;
/// What `DoDragDrop` returns when the source gave up the drag.
pub const DRAGDROP_S_CANCEL: i32 = 0x0004_0101;
/// The effect of a drag nothing took.
const DROPEFFECT_NONE: u32 = 0;

/// The length of `DROPFILES`, the head of a `CF_HDROP` block: where the names start, a
/// point, and two flags.
const HEAD: usize = 20;
/// No more names than this are read from one block.
const MOST_NAMES: usize = 4096;

/// A drag that ended outside this process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraggedOut {
    /// The top-level window (its number, `crate::window`) the drag began in, when known.
    pub window: Option<u32>,
    /// Paths of meloet's file system.
    pub paths: Vec<PathBuf>,
}

static OUT: Mutex<Vec<DraggedOut>> = Mutex::new(Vec::new());

#[cfg_attr(not(windows), allow(dead_code))]
pub fn push(out: DraggedOut) {
    OUT.lock().unwrap_or_else(PoisonError::into_inner).push(out);
}

/// Every drag that went out since the last call.
pub fn take() -> Vec<DraggedOut> {
    std::mem::take(&mut *OUT.lock().unwrap_or_else(PoisonError::into_inner))
}

/// How a drag of files ended, as the hook saw it.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ending {
    /// What `DoDragDrop` returned.
    pub result: i32,
    /// The effect it gave back.
    pub effect: u32,
    /// The mouse buttons were let go.
    pub released: bool,
    /// Escape was pressed during the drag.
    pub escape: bool,
    /// The buttons were let go over a window of this process.
    pub over_own: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Ending {
    /// Nothing took the files, and the person let go of them outside this process. A source
    /// may give up (`DRAGDROP_S_CANCEL`) rather than drop where it saw no target; Escape is
    /// never a drag out.
    pub fn went_out(&self) -> bool {
        let taken = self.result == DRAGDROP_S_DROP && self.effect != DROPEFFECT_NONE;
        let ended = matches!(self.result, DRAGDROP_S_DROP | DRAGDROP_S_CANCEL);
        ended && !taken && self.released && !self.escape && !self.over_own
    }
}

/// The names of a `CF_HDROP` block, as they are written there, without their ends.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Names {
    /// UTF-16.
    Wide(Vec<Vec<u16>>),
    /// In the code page of the PC.
    Narrow(Vec<Vec<u8>>),
}

/// The names of a `DROPFILES` block: each ends with a NUL, and an empty one ends the list. A
/// name the block ends inside is left out. `None` when the head does not hold.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn names(block: &[u8]) -> Option<Names> {
    let head = block.get(..HEAD)?;
    let start = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let wide = head[16..HEAD] != [0; 4];
    if start < HEAD {
        return None;
    }
    let list = block.get(start..)?;
    Some(match wide {
        true => Names::Wide(split(
            (list.chunks_exact(2)).map(|unit| u16::from_le_bytes([unit[0], unit[1]])),
        )),
        false => Names::Narrow(split(list.iter().copied())),
    })
}

fn split<T: Copy + Default + PartialEq>(units: impl Iterator<Item = T>) -> Vec<Vec<T>> {
    let end = T::default();
    let mut names = Vec::new();
    let mut name = Vec::new();
    for unit in units {
        if unit != end {
            name.push(unit);
            continue;
        }
        if name.is_empty() || names.len() == MOST_NAMES {
            break;
        }
        names.push(std::mem::take(&mut name));
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `DROPFILES` block with its names where the head says, `gap` bytes after it.
    fn block(wide: bool, gap: usize, names: &[u8]) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend(((HEAD + gap) as u32).to_le_bytes());
        block.extend([0; 12]);
        block.extend(u32::from(wide).to_le_bytes());
        block.extend(vec![0xAA; gap]);
        block.extend(names);
        block
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn the_names_of_a_wide_block_are_read_up_to_the_empty_one() {
        let path = r"C:\users\me\AppData\Local\Temp\VP-VOGUE - 125 bpm - Universal - 6.mid";
        let list = utf16(&format!("{path}\0D:\\ü 2.mid\0\0Z:\\after.mid\0"));
        assert_eq!(
            names(&block(true, 0, &list)),
            Some(Names::Wide(vec![wide(path), wide(r"D:\ü 2.mid")]))
        );
        // Where the head says they start.
        assert_eq!(
            names(&block(true, 6, &utf16("a\0\0"))),
            Some(Names::Wide(vec![wide("a")]))
        );
    }

    #[test]
    fn the_names_of_a_narrow_block_are_its_bytes() {
        let list = b"C:\\a.mid\0C:\\\xe9.mid\0\0";
        assert_eq!(
            names(&block(false, 0, list)),
            Some(Names::Narrow(vec![
                b"C:\\a.mid".to_vec(),
                b"C:\\\xe9.mid".to_vec()
            ]))
        );
    }

    #[test]
    fn a_block_cut_short_gives_what_ended_in_it() {
        let list = utf16("C:\\a.mid\0C:\\b.m");
        assert_eq!(
            names(&block(true, 0, &list)),
            Some(Names::Wide(vec![wide("C:\\a.mid")]))
        );
        // Half a unit at the end.
        let mut list = utf16("C:\\a.mid\0");
        list.push(b'x');
        assert_eq!(
            names(&block(true, 0, &list)),
            Some(Names::Wide(vec![wide("C:\\a.mid")]))
        );
        assert_eq!(names(&block(true, 0, &[])), Some(Names::Wide(Vec::new())));
    }

    #[test]
    fn a_head_that_does_not_hold_is_no_list() {
        assert_eq!(names(&[0; HEAD - 1]), None);
        // The names would start inside the head, or past the end.
        let mut inside = block(true, 0, &utf16("a\0\0"));
        inside[..4].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(names(&inside), None);
        let mut past = block(true, 0, &utf16("a\0\0"));
        past[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(names(&past), None);
    }

    #[test]
    fn no_more_names_than_the_most_are_read() {
        let list = utf16(&"x\0".repeat(MOST_NAMES + 5));
        let Some(Names::Wide(read)) = names(&block(true, 0, &list)) else {
            panic!("a wide list");
        };
        assert_eq!(read.len(), MOST_NAMES);
    }

    #[test]
    fn only_files_let_go_outside_with_nothing_taking_them_went_out() {
        let out = Ending {
            result: DRAGDROP_S_DROP,
            effect: DROPEFFECT_NONE,
            released: true,
            escape: false,
            over_own: false,
        };
        assert!(out.went_out());
        // A source that gives up where it saw no target.
        let given_up = Ending {
            result: DRAGDROP_S_CANCEL,
            ..out
        };
        assert!(given_up.went_out());
        let taken = Ending { effect: 1, ..out };
        let escape = Ending {
            result: DRAGDROP_S_CANCEL,
            escape: true,
            ..out
        };
        let held = Ending {
            result: DRAGDROP_S_CANCEL,
            released: false,
            ..out
        };
        let own = Ending {
            over_own: true,
            ..out
        };
        let failed = Ending {
            result: 0x8000_4005_u32 as i32,
            ..out
        };
        for ending in [taken, escape, held, own, failed] {
            assert!(!ending.went_out(), "{ending:?}");
        }
    }

    #[test]
    fn what_went_out_is_taken_once() {
        let out = DraggedOut {
            window: Some(7),
            paths: vec!["/tmp/a.mid".into()],
        };
        push(out.clone());
        assert_eq!(take(), [out]);
        assert_eq!(take(), []);
    }
}
