//! Headers and opcodes into regions: what each region inherits from `<global>`, `<master>`
//! and `<group>`, what the opcodes this meloet follows say, and which opcodes it does not.
//!
//! Inheritance as sfizz has it: a `<global>` clears `<master>` and `<group>`, a `<master>`
//! clears `<group>`, a `<group>` takes the place of the one before, and a `<control>` starts
//! `default_path` again. Conditions this meloet does not follow while playing (key switches,
//! controllers, channels, bend) are taken as they are before anything is played: a region
//! that would not sound then is left out.

use std::collections::BTreeMap;

use super::parse::{Item, key};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoopMode {
    NoLoop,
    OneShot,
    Continuous,
    Sustain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Root {
    Key(i32),
    /// `pitch_keycenter=sample`: the key the file says it was recorded at.
    FromSample,
}

/// The volume envelope as SFZ gives it: seconds, and the sustain in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Env {
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

/// One region as the file gives it, after inheritance.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rule {
    /// `default_path` and `sample` together, `\` turned into `/`.
    pub sample: String,
    pub keys: (u8, u8),
    pub velocities: (u8, u8),
    pub root: Root,
    /// `tune` and `transpose` together.
    pub tune_cents: f32,
    pub keytrack_cents: f32,
    pub volume_db: f32,
    /// -1..1
    pub pan: f32,
    /// -1..1
    pub veltrack: f32,
    pub offset: u64,
    /// The last frame played.
    pub end: Option<u64>,
    pub loop_mode: Option<LoopMode>,
    /// The first and the last frame of the loop.
    pub loop_start: Option<u64>,
    pub loop_end: Option<u64>,
    pub env: Env,
    pub release_trigger: bool,
    pub rt_decay: f32,
    /// (position from 1, length) of `seq_position` and `seq_length`.
    pub seq: (u32, u32),
    /// `lorand` and `hirand`.
    pub rand: (f32, f32),
    pub group: i64,
    pub off_by: Option<i64>,
}

/// SFZ's defaults (sfzformat.com; sfizz `Defaults.cpp`).
const ENV: Env = Env {
    delay: 0.0,
    attack: 0.0,
    hold: 0.0,
    decay: 0.0,
    sustain: 100.0,
    release: 0.001,
};

/// What the opcodes of one region say beyond the rule: the conditions taken at rest.
#[derive(Default)]
struct Conditions {
    sw_last: Option<i32>,
    sw_default: Option<i32>,
    /// `sw_down`, `sw_previous`, `trigger=legato`, `key=-1`, `end=0`: never sounds at rest.
    never: bool,
    /// (controller, low, high).
    cc: Vec<(usize, f32, f32)>,
    channel: (i32, i32),
    bend: (i32, i32),
}

/// What the text holds.
#[derive(Debug, Default)]
pub(super) struct Read {
    pub rules: Vec<Rule>,
    /// Opcodes and headers this meloet does not follow, numbers in their names written `N`
    /// (`amp_velcurve_N`), with how many times each came.
    pub skipped: BTreeMap<String, u32>,
    /// Regions that do not sound before anything is played (key switches, controllers) or
    /// that never sound here (`trigger=legato`).
    pub left_out: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    None,
    Control,
    Global,
    Master,
    Group,
    Region,
    /// `<curve>`, `<effect>`, `<midi>`, `<sample>` and unknown headers: their opcodes are not
    /// read.
    Other,
}

type Opcodes = Vec<(String, String)>;

struct Walk {
    level: Level,
    global: Opcodes,
    master: Opcodes,
    group: Opcodes,
    region: Opcodes,
    default_path: String,
    key_offset: i32,
    note_offset: i32,
    octave_offset: i32,
    /// Controllers before anything is played, 0..1.
    cc: [f32; 128],
    read: Read,
}

/// Reads the regions of the text.
pub(super) fn read(items: &[Item]) -> Read {
    let mut w = Walk {
        level: Level::None,
        global: Vec::new(),
        master: Vec::new(),
        group: Vec::new(),
        region: Vec::new(),
        default_path: String::new(),
        key_offset: 0,
        note_offset: 0,
        octave_offset: 0,
        cc: [0.0; 128],
        read: Read::default(),
    };
    let mut regions: Vec<(Opcodes, String, i32)> = Vec::new();
    for item in items {
        match item {
            Item::Header(name) => {
                if w.level == Level::Region {
                    regions.push((
                        std::mem::take(&mut w.region),
                        w.default_path.clone(),
                        w.key_offset,
                    ));
                }
                w.level = match name.as_str() {
                    "control" => {
                        w.default_path.clear();
                        Level::Control
                    }
                    "global" => {
                        w.global.clear();
                        w.master.clear();
                        w.group.clear();
                        Level::Global
                    }
                    "master" => {
                        w.master.clear();
                        w.group.clear();
                        Level::Master
                    }
                    "group" => {
                        w.group.clear();
                        Level::Group
                    }
                    "region" => {
                        w.region = w
                            .global
                            .iter()
                            .chain(&w.master)
                            .chain(&w.group)
                            .cloned()
                            .collect();
                        Level::Region
                    }
                    other => {
                        *w.read.skipped.entry(format!("<{other}>")).or_default() += 1;
                        Level::Other
                    }
                };
            }
            Item::Opcode { name, value } => {
                let pair = (name.to_ascii_lowercase(), value.clone());
                match w.level {
                    Level::Control => w.control(&pair.0, &pair.1),
                    Level::Global => w.global.push(pair),
                    Level::Master => w.master.push(pair),
                    Level::Group => w.group.push(pair),
                    Level::Region => w.region.push(pair),
                    Level::None | Level::Other => {}
                }
            }
        }
    }
    if w.level == Level::Region {
        regions.push((
            std::mem::take(&mut w.region),
            w.default_path.clone(),
            w.key_offset,
        ));
    }
    let cc = w.cc;
    let mut read = w.read;
    let mut sw_default: Option<i32> = None;
    let mut made: Vec<(Rule, Conditions)> = Vec::new();
    for (opcodes, default_path, key_offset) in regions {
        let (rule, conditions) = region(&opcodes, &default_path, key_offset, &mut read.skipped);
        if conditions.sw_default.is_some() {
            sw_default = conditions.sw_default;
        }
        made.push((rule, conditions));
    }
    // With no `sw_default`, the lowest key switch any region asks for counts as pressed.
    let pressed = sw_default.or_else(|| made.iter().filter_map(|(_, c)| c.sw_last).min());
    for (rule, c) in made {
        let at_rest = !c.never
            && c.sw_last.is_none_or(|k| Some(k) == pressed)
            && c.cc.iter().all(|&(n, lo, hi)| (lo..=hi).contains(&cc[n]))
            && (c.channel.0..=c.channel.1).contains(&1)
            && (c.bend.0..=c.bend.1).contains(&0);
        if at_rest && !rule.sample.is_empty() {
            read.rules.push(rule);
        } else {
            read.left_out += 1;
        }
    }
    read
}

impl Walk {
    fn control(&mut self, name: &str, value: &str) {
        match name {
            "default_path" => self.default_path = value.replace('\\', "/"),
            "note_offset" => {
                if let Ok(n) = value.parse::<i32>() {
                    self.note_offset = n.clamp(-127, 127);
                }
            }
            "octave_offset" => {
                if let Ok(n) = value.parse::<i32>() {
                    self.octave_offset = n.clamp(-10, 10);
                }
            }
            _ => {
                if let Some(n) = cc_number(name, "set_cc") {
                    if let Ok(v) = value.parse::<f32>() {
                        self.cc[n] = (v / 127.0).clamp(0.0, 1.0);
                    }
                } else if let Some(n) = cc_number(name, "set_hdcc") {
                    if let Ok(v) = value.parse::<f32>() {
                        self.cc[n] = v.clamp(0.0, 1.0);
                    }
                } else if !silent(name) {
                    *self.read.skipped.entry(numbers_as_n(name)).or_default() += 1;
                }
            }
        }
        self.key_offset = self.octave_offset * 12 + self.note_offset;
    }
}

/// Opcodes that change nothing heard: names for the screens of other players.
fn silent(name: &str) -> bool {
    name.ends_with("_label")
        || name.starts_with("label_")
        || name.starts_with("hint_")
        || name == "image"
        || name == "define"
}

/// `set_cc64` with `set_cc` is 64; `None` past 127.
fn cc_number(name: &str, prefix: &str) -> Option<usize> {
    let n: usize = name.strip_prefix(prefix)?.parse().ok()?;
    (n < 128).then_some(n)
}

/// `amp_velcurve_64` is `amp_velcurve_N`.
fn numbers_as_n(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_number = false;
    for c in name.chars() {
        if c.is_ascii_digit() {
            if !in_number {
                out.push('N');
            }
            in_number = true;
        } else {
            out.push(c);
            in_number = false;
        }
    }
    out
}

fn number(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn whole(value: &str) -> Option<i64> {
    let v = value.trim();
    v.parse::<i64>()
        .ok()
        .or_else(|| number(v).map(|f| f as i64))
}

fn key_of(value: &str, offset: i32) -> Option<i32> {
    key(value).map(|k| k.saturating_add(offset))
}

fn to_key(k: i32) -> u8 {
    k.clamp(0, 127) as u8
}

fn region(
    opcodes: &Opcodes,
    default_path: &str,
    key_offset: i32,
    skipped: &mut BTreeMap<String, u32>,
) -> (Rule, Conditions) {
    let mut sample = String::new();
    let (mut lokey, mut hikey, mut center) = (0, 127, Root::Key(60));
    let (mut lovel, mut hivel) = (1_i64, 127_i64);
    let (mut tune, mut transpose) = (0.0_f32, 0.0_f32);
    let mut rule = Rule {
        sample: String::new(),
        keys: (0, 127),
        velocities: (1, 127),
        root: Root::Key(60),
        tune_cents: 0.0,
        keytrack_cents: 100.0,
        volume_db: 0.0,
        pan: 0.0,
        veltrack: 1.0,
        offset: 0,
        end: None,
        loop_mode: None,
        loop_start: None,
        loop_end: None,
        env: ENV,
        release_trigger: false,
        rt_decay: 0.0,
        seq: (1, 1),
        rand: (0.0, 1.0),
        group: 0,
        off_by: None,
    };
    let mut c = Conditions {
        channel: (1, 16),
        bend: (-8192, 8191),
        ..Conditions::default()
    };
    let mut cc_low: BTreeMap<usize, f32> = BTreeMap::new();
    let mut cc_high: BTreeMap<usize, f32> = BTreeMap::new();
    for (name, value) in opcodes {
        let mut followed = true;
        let mut bad = false;
        {
            let mut set_f32 = |to: &mut f32, lo: f32, hi: f32| match number(value) {
                Some(v) => *to = v.clamp(lo, hi),
                None => bad = true,
            };
            match name.as_str() {
                "sample" => sample = value.trim().to_owned(),
                "lokey" => match key_of(value, key_offset) {
                    Some(k) => lokey = k,
                    None => bad = true,
                },
                "hikey" => match key_of(value, key_offset) {
                    Some(k) => hikey = k,
                    None => bad = true,
                },
                "key" => match key(value) {
                    Some(-1) => c.never = true,
                    Some(k) => {
                        let k = k.saturating_add(key_offset);
                        (lokey, hikey, center) = (k, k, Root::Key(k));
                    }
                    None => bad = true,
                },
                "pitch_keycenter" => {
                    if value.trim().eq_ignore_ascii_case("sample") {
                        center = Root::FromSample;
                    } else {
                        match key_of(value, key_offset) {
                            Some(k) => center = Root::Key(k),
                            None => bad = true,
                        }
                    }
                }
                "lovel" => match whole(value) {
                    Some(v) => lovel = v,
                    None => bad = true,
                },
                "hivel" => match whole(value) {
                    Some(v) => hivel = v,
                    None => bad = true,
                },
                "tune" | "pitch" => set_f32(&mut tune, -2400.0, 2400.0),
                "transpose" => set_f32(&mut transpose, -127.0, 127.0),
                "pitch_keytrack" => set_f32(&mut rule.keytrack_cents, -1200.0, 1200.0),
                "volume" | "gain" => set_f32(&mut rule.volume_db, -144.0, 24.0),
                "pan" => {
                    let mut pan = 0.0;
                    set_f32(&mut pan, -100.0, 100.0);
                    rule.pan = pan / 100.0;
                }
                "amp_veltrack" => {
                    let mut track = 100.0;
                    set_f32(&mut track, -100.0, 100.0);
                    rule.veltrack = track / 100.0;
                }
                "offset" => match whole(value) {
                    Some(v) => rule.offset = v.max(0) as u64,
                    None => bad = true,
                },
                "end" => match whole(value) {
                    Some(v) if v <= 0 => c.never = true,
                    Some(v) => rule.end = Some(v as u64),
                    None => bad = true,
                },
                "count" => rule.loop_mode = Some(LoopMode::OneShot),
                "loop_mode" | "loopmode" => {
                    rule.loop_mode = match value.trim() {
                        "no_loop" => Some(LoopMode::NoLoop),
                        "one_shot" => Some(LoopMode::OneShot),
                        "loop_continuous" => Some(LoopMode::Continuous),
                        "loop_sustain" => Some(LoopMode::Sustain),
                        _ => {
                            bad = true;
                            rule.loop_mode
                        }
                    }
                }
                "loop_start" | "loopstart" => match whole(value) {
                    Some(v) => rule.loop_start = Some(v.max(0) as u64),
                    None => bad = true,
                },
                "loop_end" | "loopend" => match whole(value) {
                    Some(v) => rule.loop_end = Some(v.max(0) as u64),
                    None => bad = true,
                },
                "ampeg_delay" => set_f32(&mut rule.env.delay, 0.0, 100.0),
                "ampeg_attack" => set_f32(&mut rule.env.attack, 0.0, 100.0),
                "ampeg_hold" => set_f32(&mut rule.env.hold, 0.0, 100.0),
                "ampeg_decay" => set_f32(&mut rule.env.decay, 0.0, 100.0),
                "ampeg_sustain" => set_f32(&mut rule.env.sustain, 0.0, 100.0),
                "ampeg_release" => set_f32(&mut rule.env.release, 0.0, 100.0),
                "trigger" => match value.trim() {
                    "attack" => rule.release_trigger = false,
                    "release" => rule.release_trigger = true,
                    // Taken as `release`: the pedal still holds it here.
                    "release_key" => {
                        rule.release_trigger = true;
                        followed = false;
                    }
                    // Taken as `attack`: it also sounds while another key is down.
                    "first" => {
                        rule.release_trigger = false;
                        followed = false;
                    }
                    "legato" => {
                        c.never = true;
                        followed = false;
                    }
                    _ => bad = true,
                },
                "rt_decay" => set_f32(&mut rule.rt_decay, 0.0, 200.0),
                "seq_length" => match whole(value) {
                    Some(v) => rule.seq.1 = v.clamp(1, 100) as u32,
                    None => bad = true,
                },
                "seq_position" => match whole(value) {
                    Some(v) => rule.seq.0 = v.clamp(1, 100) as u32,
                    None => bad = true,
                },
                "lorand" => set_f32(&mut rule.rand.0, 0.0, 1.0),
                "hirand" => set_f32(&mut rule.rand.1, 0.0, 1.0),
                "group" | "polyphony_group" => match whole(value) {
                    Some(v) => rule.group = v,
                    None => bad = true,
                },
                "off_by" | "offby" => match whole(value) {
                    Some(v) => rule.off_by = Some(v),
                    None => bad = true,
                },
                // Voices of a group always stop fast here.
                "off_mode" => followed = value.trim() == "fast",
                "sw_last" => {
                    followed = false;
                    match key_of(value, key_offset) {
                        Some(k) => c.sw_last = Some(k),
                        None => bad = true,
                    }
                }
                "sw_lokey" | "sw_hikey" => followed = false,
                "sw_default" => {
                    followed = false;
                    c.sw_default = key_of(value, key_offset);
                }
                "sw_down" | "sw_previous" => {
                    followed = false;
                    c.never = true;
                }
                // At rest no key is down.
                "sw_up" => followed = false,
                "lochan" | "hichan" => {
                    followed = false;
                    if let Some(v) = whole(value) {
                        let v = v.clamp(1, 16) as i32;
                        if name == "lochan" {
                            c.channel.0 = v;
                        } else {
                            c.channel.1 = v;
                        }
                    }
                }
                "lobend" | "hibend" => {
                    followed = false;
                    if let Some(v) = whole(value) {
                        let v = v.clamp(-8192, 8191) as i32;
                        if name == "lobend" {
                            c.bend.0 = v;
                        } else {
                            c.bend.1 = v;
                        }
                    }
                }
                other if silent(other) => {}
                other => {
                    followed = false;
                    let low = cc_number(other, "locc").map(|n| (n, true));
                    let high = cc_number(other, "hicc").map(|n| (n, false));
                    if let Some((n, is_low)) = low.or(high)
                        && let Some(v) = number(value)
                    {
                        let v = (v / 127.0).clamp(0.0, 1.0);
                        if is_low {
                            cc_low.insert(n, v);
                        } else {
                            cc_high.insert(n, v);
                        }
                    }
                }
            }
        }
        if !followed || bad {
            *skipped.entry(numbers_as_n(name)).or_default() += 1;
        }
    }
    for (&n, &lo) in &cc_low {
        c.cc.push((n, lo, cc_high.get(&n).copied().unwrap_or(1.0)));
    }
    for (&n, &hi) in &cc_high {
        if !cc_low.contains_key(&n) {
            c.cc.push((n, 0.0, hi));
        }
    }
    if lokey > hikey || hikey < 0 || lokey > 127 {
        c.never = true;
    }
    let lovel = lovel.clamp(1, 127) as u8;
    let hivel = hivel.clamp(0, 127) as u8;
    if hivel < lovel {
        c.never = true;
    }
    rule.sample = if sample.is_empty() {
        String::new()
    } else if sample.starts_with('*') {
        // Waves SFZ players make themselves (`*sine`, `*noise`): not here.
        *skipped.entry(format!("sample={sample}")).or_default() += 1;
        String::new()
    } else {
        format!("{default_path}{sample}").replace('\\', "/")
    };
    rule.keys = (to_key(lokey), to_key(hikey));
    rule.velocities = (lovel, hivel.max(lovel));
    rule.root = center;
    rule.tune_cents = tune + transpose * 100.0;
    (rule, c)
}

#[cfg(test)]
mod tests;
