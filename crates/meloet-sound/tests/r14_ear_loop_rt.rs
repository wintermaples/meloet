//! The audio thread's rule for the ear-copy desk's loop (round 14 E12): it never allocates or
//! frees, whatever the block sizes. One test only, so nothing else runs in this binary while
//! the counts are taken.

#[path = "../../meloet-engine/tests/common/mod.rs"]
mod common;

use std::sync::Arc;

use meloet_engine::Instrument;
use meloet_sound::material::{MaterialLoop, MaterialSound};

#[test]
fn the_loop_does_not_allocate() {
    let left: Vec<f32> = (0..4_801).map(|i| (i as f32 * 0.01).sin()).collect();
    let right = left.iter().map(|s| -s).collect();
    let mut player = MaterialLoop::new(Arc::new(MaterialSound::new(left, right)));
    player.prepare(48_000.0, 256);
    let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
    assert_eq!(common::audio_block_counts(), (0, 0));
    let mut heard = 0.0f32;
    {
        let _block = meloet_engine::rt::enter();
        for block in 0..4000_usize {
            let frames = [256, 1, 64, 200, 33][block % 5];
            player.render(&mut l[..frames], &mut r[..frames]);
            heard += l[..frames].iter().map(|s| s.abs()).sum::<f32>();
        }
        player.reset();
        player.render(&mut l, &mut r);
    }
    assert_eq!(common::audio_block_counts(), (0, 0));
    assert!(heard > 1000.0);
    assert!(l.iter().chain(&r).all(|s| *s == 0.0));
}
