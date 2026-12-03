//! Macros made from the history (docs/architecture.md 27-29).
//!
//! A step of the history is the song before it, not something that can be done again. So
//! core keeps, beside each step that one intent of the screen made, that intent
//! (`play/macros.rs`), and a macro is a list of such intents without the ids they named
//! ([`Act`]): [`shape`] takes the ids out, [`aim`] puts in those of what is selected when the
//! macro runs. Only the intents listed in [`on_of`] can be done to another selection; the
//! others name a place or a thing of one song.
//!
//! Macros belong to the PC: `macros.json` next to the settings,
//! `{"version": 1, "macros": [{"name": "上に重ねて弱く", "steps": [{"kind": "intent", "on":
//! "notes", "intent": {"type": "moveNotes", "take": 0, "notes": [], …}}]}]}`. A macro with a
//! step that does not read is left out whole (half of it would be another macro), and written
//! back as it was.

use std::path::Path;

use meloet_protocol::{
    ArrangeCommand, AudioCommand, AutomationCommand, ClipField, Command, EffectRef, EffectsCommand,
    KeysCommand, MACRO_NAME_MAX, MACRO_STEPS_MAX, MacroOn, MacroView, MacrosView, MixerCommand,
    NotesCommand, StripRef, TimelineCommand, TracksCommand,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const FILE_NAME: &str = "macros.json";
pub(crate) const VERSION: u32 = 1;

/// What an intent is done to: which of its fields are taken out and put in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum On {
    /// `take` and `notes`: the shown take and its selected notes.
    Notes,
    /// `clips`: the selected clips.
    Clips,
    /// `clip`: done once to each selected clip.
    EachClip,
    /// `track`: the selected track.
    Track,
    /// `strip`, or the strip of `insert`: the selected track's strip when it named a
    /// track's; the master and the returns stay.
    Strip,
    /// Nothing: the intent names nothing of the song.
    Song,
}

/// One step of a macro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Act {
    /// An intent as the screen sent it, the ids `on` names set to 0 or left empty.
    Intent { on: On, intent: Command },
    /// `NotesCommand::Quantize` with the settings of the quantize panel it was done with
    /// (`settings` is that `NotesCommand::SetQuantize`): the panel's settings now are not the
    /// macro's, and stay as they are.
    Quantize { settings: Command },
    /// An effect put in from the shelf: it goes into the first free slot of the strip.
    /// `slot` is where it went when the step was made; the steps after it that name that
    /// slot of that strip go to where it went this time.
    AddEffect {
        strip: StripRef,
        slot: u8,
        effect: EffectRef,
    },
}

/// What is selected when a step of a macro has its turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    /// The take the piano roll shows.
    pub take: Option<u32>,
    pub notes: Vec<u32>,
    pub clips: Vec<u32>,
    pub track: Option<u32>,
}

/// Where the effects this run put in went: the strip and slot the macro has, and the slot
/// of this run.
pub type Slots = Vec<(StripRef, u8, u8)>;

/// The strip a mixer intent names.
fn strip_named(command: &Command) -> Option<StripRef> {
    use Command as C;
    match command {
        C::Mixer(MixerCommand::SetGain { strip, .. })
        | C::Mixer(MixerCommand::SetPan { strip, .. }) => Some(*strip),
        C::Effects(EffectsCommand::SetParam { insert, .. })
        | C::Effects(EffectsCommand::RemoveEffect { insert })
        | C::Effects(EffectsCommand::ToggleBypass { insert })
        | C::Effects(EffectsCommand::MoveInsert { insert, .. })
        | C::Effects(EffectsCommand::ApplyPreset { insert, .. })
        | C::Effects(EffectsCommand::SetEqBand { insert, .. })
        | C::Effects(EffectsCommand::AddEqBand { insert, .. })
        | C::Effects(EffectsCommand::RemoveEqBand { insert, .. }) => Some(insert.strip),
        _ => None,
    }
}

/// What `command` is done to, when it can be done to another selection. The table of the
/// intents a macro can hold.
pub fn on_of(command: &Command) -> Option<On> {
    use Command as C;
    Some(match command {
        C::Notes(NotesCommand::MoveNotes { .. })
        | C::Notes(NotesCommand::ResizeNotes { .. })
        | C::Notes(NotesCommand::DeleteNotes { .. })
        | C::Notes(NotesCommand::ChangeVelocity { .. })
        | C::Notes(NotesCommand::Quantize { .. })
        | C::Notes(NotesCommand::Unquantize { .. })
        | C::Notes(NotesCommand::SetNotesField { .. })
        | C::Notes(NotesCommand::MatchVelocity { .. })
        | C::Notes(NotesCommand::MatchLength { .. })
        | C::Notes(NotesCommand::ScaleVelocity { .. })
        | C::Notes(NotesCommand::RampVelocity { .. })
        | C::Notes(NotesCommand::RandomVelocity { .. })
        | C::Notes(NotesCommand::Legato { .. })
        | C::Notes(NotesCommand::ShapeNotes { .. }) => On::Notes,
        C::Arrange(ArrangeCommand::MoveClips { .. })
        | C::Arrange(ArrangeCommand::DuplicateClips { .. })
        | C::Arrange(ArrangeCommand::RepeatClips { .. })
        | C::Audio(AudioCommand::ShiftClipGains { .. })
        | C::Audio(AudioCommand::SetClipGains { .. })
        | C::Audio(AudioCommand::SetClipsStretch { .. })
        | C::Arrange(ArrangeCommand::JoinClips { .. })
        | C::Audio(AudioCommand::NormalizeClips { .. })
        | C::Audio(AudioCommand::ReverseClips { .. }) => On::Clips,
        // Where a clip starts is a place of the song.
        C::Audio(AudioCommand::SetClipField {
            field: ClipField::Start,
            ..
        }) => return None,
        C::Arrange(ArrangeCommand::TrimClip { .. })
        | C::Arrange(ArrangeCommand::RenameClip { .. })
        | C::Audio(AudioCommand::SetClipField { .. })
        | C::Audio(AudioCommand::SetClipStretch { .. })
        | C::Arrange(ArrangeCommand::DeleteTake { .. })
        | C::Arrange(ArrangeCommand::DeleteOtherTakes { .. })
        | C::Audio(AudioCommand::ClearComp { .. })
        | C::Audio(AudioCommand::ClearLevel { .. })
        | C::Audio(AudioCommand::SetPitchMethod { .. }) => On::EachClip,
        C::Tracks(TracksCommand::RenameTrack { .. })
        | C::Tracks(TracksCommand::SetTrackColor { .. })
        | C::Mixer(MixerCommand::ToggleMute { .. })
        | C::Tracks(TracksCommand::DuplicateTrack { .. })
        | C::Tracks(TracksCommand::DeleteTrack { .. })
        | C::Mixer(MixerCommand::SetSend { .. })
        | C::Mixer(MixerCommand::SetSendPre { .. })
        | C::Keys(KeysCommand::SetArp { .. })
        | C::Effects(EffectsCommand::SetSoundKnob { .. })
        | C::Mixer(MixerCommand::SetVoicePreset { .. })
        | C::Mixer(MixerCommand::SetVoiceStrength { .. })
        | C::Tracks(TracksCommand::SetMonitorEffects { .. })
        | C::Timeline(TimelineCommand::SetFollowChords { .. }) => On::Track,
        C::Timeline(TimelineCommand::SetTempo { .. })
        | C::Timeline(TimelineCommand::SetMeter { .. })
        | C::Mixer(MixerCommand::LowerAllTracks { .. })
        | C::Automation(AutomationCommand::AddFadeOut { .. })
        | C::Mixer(MixerCommand::AddReturn)
        | C::Tracks(TracksCommand::AddVocalTrack) => On::Song,
        other => match strip_named(other)? {
            // A folder is a thing of one song.
            StripRef::Folder { .. } => return None,
            _ => On::Strip,
        },
    })
}

/// The fields of `command` as JSON, changed by `change`, read back.
fn with_fields(command: &Command, change: impl FnOnce(&mut Map<String, Value>)) -> Option<Command> {
    let Ok(Value::Object(mut fields)) = serde_json::to_value(command) else {
        return None;
    };
    change(&mut fields);
    serde_json::from_value(Value::Object(fields)).ok()
}

/// The strip an intent names: its `strip`, or the `strip` of its `insert`.
fn strip_field(fields: &mut Map<String, Value>) -> Option<&mut Value> {
    if fields.contains_key("strip") {
        return fields.get_mut("strip");
    }
    fields.get_mut("insert")?.get_mut("strip")
}

fn to_track(strip: StripRef, track: u32) -> StripRef {
    match strip {
        StripRef::Track { .. } => StripRef::Track { id: track },
        other => other,
    }
}

/// `strip` (as JSON) when it is a track's, with the track `id`.
fn set_strip_track(strip: &mut Value, id: u32) {
    if strip.get("kind").and_then(Value::as_str) == Some("track") {
        strip["id"] = id.into();
    }
}

/// `command` with the ids `on` names: `take`, `notes`, `clips`, `clip`, `track`, the track of
/// a strip.
fn with_ids(
    on: On,
    command: &Command,
    take: u32,
    notes: &[u32],
    clips: &[u32],
    clip: u32,
    track: u32,
) -> Option<Command> {
    with_fields(command, |fields| match on {
        On::Notes => {
            fields.insert("take".into(), take.into());
            fields.insert("notes".into(), notes.into());
        }
        On::Clips => {
            fields.insert("clips".into(), clips.into());
        }
        On::EachClip => {
            fields.insert("clip".into(), clip.into());
        }
        On::Track => {
            fields.insert("track".into(), track.into());
        }
        On::Strip => {
            if let Some(strip) = strip_field(fields) {
                set_strip_track(strip, track);
            }
        }
        On::Song => {}
    })
}

/// The step of a macro the intent `command` becomes: its ids taken out. `None` when it
/// cannot be done to another selection. `NotesCommand::Quantize` and the shelf's
/// `ShelfCommand::ShelfConfirm` are shaped by who knows the panel's settings and the shelf
/// ([`Act::Quantize`], [`Act::AddEffect`]).
pub fn shape(command: &Command) -> Option<Act> {
    let on = on_of(command)?;
    let intent = with_ids(on, command, 0, &[], &[], 0, 0)?;
    Some(Act::Intent { on, intent })
}

/// [`Act::AddEffect`] of an effect that went into `slot` of `strip`. `None` for a folder's
/// strip.
pub fn shape_add_effect(strip: StripRef, slot: u8, effect: EffectRef) -> Option<Act> {
    if matches!(strip, StripRef::Folder { .. }) {
        return None;
    }
    Some(Act::AddEffect {
        strip: to_track(strip, 0),
        slot,
        effect,
    })
}

/// [`Act::Quantize`] with `settings`; `None` when they are not a `NotesCommand::SetQuantize`.
pub fn shape_quantize(settings: Command) -> Option<Act> {
    matches!(settings, Command::Notes(NotesCommand::SetQuantize { .. }))
        .then_some(Act::Quantize { settings })
}

impl Act {
    /// What has to be selected for the step to be done.
    pub fn needs(&self) -> Option<MacroOn> {
        let of_strip = |strip: &StripRef| match strip {
            StripRef::Track { .. } => Some(MacroOn::Track),
            _ => None,
        };
        match self {
            Act::Quantize { .. } => Some(MacroOn::Notes),
            Act::AddEffect { strip, .. } => of_strip(strip),
            Act::Intent { on, intent } => match on {
                On::Notes => Some(MacroOn::Notes),
                On::Clips | On::EachClip => Some(MacroOn::Clips),
                On::Track => Some(MacroOn::Track),
                On::Strip => of_strip(&strip_named(intent)?),
                On::Song => None,
            },
        }
    }

    /// The step makes what the steps after it are done to (a copy, a new track, an effect in
    /// a slot): when it cannot be made, they would be done to something else.
    pub fn makes(&self) -> bool {
        use Command as C;
        match self {
            Act::AddEffect { .. } => true,
            Act::Quantize { .. } => false,
            Act::Intent { intent, .. } => matches!(
                intent,
                C::Notes(NotesCommand::MoveNotes { copy: true, .. })
                    | C::Arrange(ArrangeCommand::MoveClips { copy: true, .. })
                    | C::Arrange(ArrangeCommand::DuplicateClips { .. })
                    | C::Arrange(ArrangeCommand::RepeatClips { .. })
                    | C::Arrange(ArrangeCommand::JoinClips { .. })
                    | C::Tracks(TracksCommand::DuplicateTrack { .. })
                    | C::Tracks(TracksCommand::AddVocalTrack)
            ),
        }
    }

    /// The step as it is kept: read from a file, it may name ids or be of an intent that is
    /// not in the table. `None` then.
    fn checked(self) -> Option<Act> {
        match self {
            Act::Intent { on, intent } => {
                // `Quantize` alone would be done with whatever the panel says then.
                if matches!(intent, Command::Notes(NotesCommand::Quantize { .. })) {
                    return None;
                }
                shape(&intent).filter(|act| matches!(act, Act::Intent { on: o, .. } if *o == on))
            }
            Act::Quantize { settings } => shape_quantize(settings),
            Act::AddEffect {
                strip,
                slot,
                effect,
            } => shape_add_effect(strip, slot, effect),
        }
    }
}

/// The slot of this run for `slot` of `strip` of the macro.
fn slot_now(slots: &Slots, strip: StripRef, slot: u8) -> u8 {
    (slots.iter().rev())
        .find(|(s, was, _)| *s == strip && *was == slot)
        .map_or(slot, |(_, _, now)| *now)
}

/// The intents that do the step `on`/`intent` to `target`, in order. Empty when what it is
/// done to is not selected.
pub fn aim(on: On, intent: &Command, target: &Target, slots: &Slots) -> Vec<Command> {
    let ids = |clip: u32| {
        let take = target.take.unwrap_or(0);
        let track = target.track.unwrap_or(0);
        with_ids(on, intent, take, &target.notes, &target.clips, clip, track)
    };
    let one = |command: Option<Command>| command.into_iter().collect();
    match on {
        On::Notes if target.take.is_none() || target.notes.is_empty() => Vec::new(),
        On::Clips if target.clips.is_empty() => Vec::new(),
        On::Track if target.track.is_none() => Vec::new(),
        On::EachClip => target.clips.iter().filter_map(|&c| ids(c)).collect(),
        On::Strip => {
            let Some(strip) = strip_named(intent) else {
                return Vec::new();
            };
            if matches!(strip, StripRef::Track { .. }) && target.track.is_none() {
                return Vec::new();
            }
            let aimed = ids(0).and_then(|command| {
                with_fields(&command, |fields| {
                    let slot = (fields.get("insert"))
                        .and_then(|i| i.get("slot"))
                        .and_then(Value::as_u64);
                    if let Some(slot) = slot.and_then(|s| u8::try_from(s).ok()) {
                        fields["insert"]["slot"] = slot_now(slots, strip, slot).into();
                    }
                })
            });
            one(aimed)
        }
        On::Notes | On::Clips | On::Track | On::Song => one(ids(0)),
    }
}

/// The strip of `target` an [`Act::AddEffect`] of `strip` goes to. `None` when it is a
/// track's and no track is selected.
pub fn aim_strip(strip: StripRef, target: &Target) -> Option<StripRef> {
    match strip {
        StripRef::Track { .. } => Some(StripRef::Track { id: target.track? }),
        other => Some(other),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Macro {
    pub name: String,
    pub acts: Vec<Act>,
}

impl Macro {
    /// What has to be selected when it runs, each once.
    pub fn needs(&self) -> Vec<MacroOn> {
        let mut needs: Vec<MacroOn> = self.acts.iter().filter_map(Act::needs).collect();
        needs.sort();
        needs.dedup();
        needs
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Macros {
    /// In the order they were kept; no two of one name.
    list: Vec<Macro>,
    /// The macros of the file this meloet does not read (a newer meloet's), as they were.
    other: Vec<Value>,
}

/// A name as it is kept: without spaces at its ends, at most `MACRO_NAME_MAX` characters.
/// `None` when nothing is left.
pub fn name_of(text: &str) -> Option<String> {
    let name: String = text.trim().chars().take(MACRO_NAME_MAX).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

impl Macros {
    pub fn get(&self, name: &str) -> Option<&Macro> {
        self.list.iter().find(|m| m.name == name)
    }

    pub fn list(&self) -> &[Macro] {
        &self.list
    }

    /// Keeps `acts` under `name` (already [`name_of`]) at the end. `false`, and nothing is
    /// kept, when a macro has that name, or there are no steps or more than
    /// `MACRO_STEPS_MAX`.
    pub fn keep(&mut self, name: String, acts: Vec<Act>) -> bool {
        if self.get(&name).is_some() || acts.is_empty() || acts.len() > MACRO_STEPS_MAX {
            return false;
        }
        self.list.push(Macro { name, acts });
        true
    }

    /// Whether there was one of that name.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|m| m.name != name);
        self.list.len() != before
    }

    pub fn view(&self) -> MacrosView {
        MacrosView {
            list: (self.list.iter())
                .map(|m| MacroView {
                    name: m.name.clone(),
                    steps: m.acts.len() as u32,
                    needs: m.needs(),
                })
                .collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    #[serde(default)]
    macros: Vec<Value>,
}

#[derive(Serialize, Deserialize)]
struct MacroFile {
    name: String,
    steps: Vec<Value>,
}

/// A missing, unreadable or broken file, or one of another version, has no macros. A file
/// there that does not read is copied beside it first ([`meloet_os::fs::read_or_keep`]).
pub fn load(dir: &Path) -> Macros {
    meloet_os::fs::read_or_keep(&dir.join(FILE_NAME), |text| {
        serde_json::from_str(text).ok().and_then(from_value)
    })
    .unwrap_or_default()
}

/// The file's content, `version` among it, as [`load`] reads it. `None` when it is not an
/// object of this version. A macro with no name or with a step that does not read (an intent
/// this meloet does not know, or one that cannot be done to another selection) is left out
/// of the list, and written back as it was; one with a name another before it has is left
/// out.
pub(crate) fn from_value(value: Value) -> Option<Macros> {
    let disk = match serde_json::from_value::<OnDisk>(value) {
        Ok(disk) if disk.version == VERSION => disk,
        _ => return None,
    };
    let mut macros = Macros::default();
    for one in disk.macros {
        match macro_of(&one) {
            Some((name, acts)) => {
                macros.keep(name, acts);
            }
            None => macros.other.push(one),
        }
    }
    Some(macros)
}

/// The name and the steps of a macro of the file, when this meloet reads them.
fn macro_of(one: &Value) -> Option<(String, Vec<Act>)> {
    let file = MacroFile::deserialize(one).ok()?;
    let name = name_of(&file.name)?;
    let acts: Option<Vec<Act>> = (file.steps.into_iter())
        .map(|step| serde_json::from_value::<Act>(step).ok()?.checked())
        .collect();
    Some((name, acts?))
}

/// The file's content, `version` among it.
pub(crate) fn to_value(macros: &Macros) -> std::io::Result<Value> {
    let list = (macros.list.iter())
        .map(|m| {
            let steps = (m.acts.iter())
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?;
            serde_json::to_value(MacroFile {
                name: m.name.clone(),
                steps,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(std::io::Error::other)?;
    let disk = OnDisk {
        version: VERSION,
        macros: [list, macros.other.clone()].concat(),
    };
    serde_json::to_value(disk).map_err(std::io::Error::other)
}

/// As the settings are written: a whole temporary file, synced, renamed over the old one,
/// and the folder synced.
pub fn save(dir: &Path, macros: &Macros) -> std::io::Result<()> {
    let mut text =
        serde_json::to_string_pretty(&to_value(macros)?).map_err(std::io::Error::other)?;
    text.push('\n');
    std::fs::create_dir_all(dir)?;
    meloet_os::fs::write_whole(&dir.join(FILE_NAME), text.as_bytes())
}

#[cfg(test)]
mod tests;
