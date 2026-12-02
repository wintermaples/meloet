//! A keys track's 「アルペジオ」 in the song file (still version 7): track `"arp": {"on":
//! true, "shape": "upDown", "rate": 16, "triplet": false, "octaves": 2, "hold": false}`,
//! `rate` steps to a whole note (4, 8, 16, 32). Left out when it holds the default; a song
//! without it reads with the default, which sounds as before, and a meloet of version 7 that
//! does not know it skips it. What is not understood reads as the default.

use meloet_model::{ARP_OCTAVES_MAX, Arp, ArpRate, ArpShape};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ArpFile {
    #[serde(default)]
    on: bool,
    #[serde(default)]
    shape: String,
    #[serde(default)]
    rate: u16,
    #[serde(default)]
    triplet: bool,
    #[serde(default)]
    octaves: u8,
    #[serde(default)]
    hold: bool,
}

const ARP_SHAPES: [(ArpShape, &str); 4] = [
    (ArpShape::Up, "up"),
    (ArpShape::Down, "down"),
    (ArpShape::UpDown, "upDown"),
    (ArpShape::Random, "random"),
];

pub(super) fn arp_file(arp: &Arp) -> Option<ArpFile> {
    (*arp != Arp::default()).then(|| ArpFile {
        on: arp.on,
        shape: (ARP_SHAPES.iter())
            .find(|(s, _)| *s == arp.shape)
            .map_or("up", |(_, n)| n)
            .to_owned(),
        rate: arp.rate.division(),
        triplet: arp.triplet,
        octaves: arp.octaves,
        hold: arp.hold,
    })
}

/// Each setting that is not understood takes its default on its own.
pub(super) fn arp_of(file: Option<ArpFile>) -> Arp {
    let default = Arp::default();
    let Some(f) = file else {
        return default;
    };
    Arp {
        on: f.on,
        shape: (ARP_SHAPES.iter())
            .find(|(_, n)| *n == f.shape)
            .map_or(default.shape, |(s, _)| *s),
        rate: ArpRate::from_division(f.rate).unwrap_or(default.rate),
        triplet: f.triplet,
        octaves: if (1..=ARP_OCTAVES_MAX).contains(&f.octaves) {
            f.octaves
        } else {
            default.octaves
        },
        hold: f.hold,
    }
}
