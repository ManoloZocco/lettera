//! The ambient mixer's state, as kept in the settings: the pure part of `src/lib/ambient-mix.ts` and
//! `src/lib/ambient-sounds.ts`.
//!
//! As in the app, reading a mix rebuilds it: channels and keys it does not know are dropped.

use std::collections::HashSet;

use lettera_model::js::{is_space, string_to_number};

use crate::{object, plain, Json, Text};

pub const MAX_SAVED_MIXES: usize = 20;
/// In UTF-16 units.
pub const MAX_MIX_NAME: usize = 40;
const DEFAULT_VOLUME: f64 = 0.5;
const MIGRATED_VOLUME: f64 = 0.7;
/// Volumes this close count as equal when telling which saved mix is active.
const VOLUME_TOLERANCE: f64 = 0.005;

/// The mixer's channels: one per place, and the noises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Rain,
    Storm,
    Fireplace,
    Stream,
    Waves,
    Cafe,
    Noise,
}

impl Channel {
    pub const ALL: [Channel; 7] = [
        Channel::Rain,
        Channel::Storm,
        Channel::Fireplace,
        Channel::Stream,
        Channel::Waves,
        Channel::Cafe,
        Channel::Noise,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Channel::Rain => "rain",
            Channel::Storm => "storm",
            Channel::Fireplace => "fireplace",
            Channel::Stream => "stream",
            Channel::Waves => "waves",
            Channel::Cafe => "cafe",
            Channel::Noise => "noise",
        }
    }

    /// The takes the channel can play, the first being its default.
    pub fn variants(self) -> &'static [Variant] {
        use Variant::*;
        match self {
            Channel::Rain => &[RainCountryside, RainCourtyard],
            Channel::Storm => &[StormBalcony, StormDistant],
            Channel::Fireplace => &[FireplaceRoom, FireplaceCrackle],
            Channel::Stream => &[StreamGentle, StreamForest],
            Channel::Waves => &[WavesSteady, WavesBaltic],
            Channel::Cafe => &[CafeCrowded, CafeTokyo],
            Channel::Noise => &[WhiteNoise, PinkNoise, BrownNoise],
        }
    }
}

/// Anything a mixer channel can play: three noises made in code and the recorded loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    WhiteNoise,
    PinkNoise,
    BrownNoise,
    RainCountryside,
    RainCourtyard,
    StormBalcony,
    StormDistant,
    FireplaceRoom,
    FireplaceCrackle,
    StreamGentle,
    StreamForest,
    WavesSteady,
    WavesBaltic,
    CafeCrowded,
    CafeTokyo,
}

impl Variant {
    pub fn id(self) -> &'static str {
        match self {
            Variant::WhiteNoise => "whitenoise",
            Variant::PinkNoise => "pinknoise",
            Variant::BrownNoise => "brownnoise",
            Variant::RainCountryside => "rain-countryside",
            Variant::RainCourtyard => "rain-courtyard",
            Variant::StormBalcony => "storm-balcony",
            Variant::StormDistant => "storm-distant",
            Variant::FireplaceRoom => "fireplace-room",
            Variant::FireplaceCrackle => "fireplace-crackle",
            Variant::StreamGentle => "stream-gentle",
            Variant::StreamForest => "stream-forest",
            Variant::WavesSteady => "waves-steady",
            Variant::WavesBaltic => "waves-baltic",
            Variant::CafeCrowded => "cafe-crowded",
            Variant::CafeTokyo => "cafe-tokyo",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Channel::ALL.into_iter().flat_map(Channel::variants).copied().find(|v| v.id() == id)
    }

    pub fn channel(self) -> Channel {
        Channel::ALL.into_iter().find(|c| c.variants().contains(&self)).unwrap_or(Channel::Noise)
    }

    /// Whether it is a recording to download; the noises are made on the spot.
    pub fn is_recorded(self) -> bool {
        self.channel() != Channel::Noise
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelState {
    pub on: bool,
    /// 0–1.
    pub volume: f64,
    pub variant: Variant,
}

/// Every channel is always there, so a channel switched off remembers its take and its volume.
#[derive(Debug, Clone, PartialEq)]
pub struct Mix([ChannelState; 7]);

impl Default for Mix {
    fn default() -> Self {
        Mix(Channel::ALL.map(|c| {
            let variant = c.variants().first().copied().unwrap_or(Variant::WhiteNoise);
            ChannelState { on: false, volume: DEFAULT_VOLUME, variant }
        }))
    }
}

impl std::ops::Index<Channel> for Mix {
    type Output = ChannelState;
    fn index(&self, channel: Channel) -> &ChannelState {
        &self.0[channel as usize]
    }
}

impl std::ops::IndexMut<Channel> for Mix {
    fn index_mut(&mut self, channel: Channel) -> &mut ChannelState {
        &mut self.0[channel as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedChannel {
    pub volume: f64,
    pub variant: Variant,
}

/// The channels a saved mix keeps: only those that were on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedChannels([Option<SavedChannel>; 7]);

impl SavedChannels {
    pub fn get(&self, channel: Channel) -> Option<SavedChannel> {
        self.0[channel as usize]
    }

    pub fn set(&mut self, channel: Channel, state: Option<SavedChannel>) {
        self.0[channel as usize] = state;
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedMix {
    /// [`Text`] and not `String`: a name cut at 40 units can end in half a surrogate pair.
    pub id: Text,
    pub name: Text,
    pub channels: SavedChannels,
}

fn channel_json(volume: f64, variant: Variant) -> [(&'static str, Json); 2] {
    [("volume", Json::Number(volume)), ("variant", Json::string(variant.id()))]
}

impl Mix {
    pub fn to_json(&self) -> Json {
        Json::Object(object(Channel::ALL.map(|c| {
            let s = self[c];
            let fields = [("on", Json::Bool(s.on))].into_iter().chain(channel_json(s.volume, s.variant));
            (c.id(), Json::Object(object(fields)))
        })))
    }
}

impl SavedMix {
    pub fn to_json(&self) -> Json {
        let channels = Channel::ALL.into_iter().filter_map(|c| {
            let s = self.channels.get(c)?;
            Some((c.id(), Json::Object(object(channel_json(s.volume, s.variant)))))
        });
        Json::Object(object([
            ("id", Json::String(self.id.clone())),
            ("name", Json::String(self.name.clone())),
            ("channels", Json::Object(object(channels))),
        ]))
    }
}

fn volume(value: Option<&Json>) -> f64 {
    let n = match value {
        Some(Json::Number(n)) => *n,
        // A string with a lone surrogate is not a number either.
        Some(Json::String(Text::Utf8(s))) if !s.trim_matches(is_space).is_empty() => string_to_number(s),
        _ => f64::NAN,
    };
    if n.is_finite() {
        n.clamp(0.0, 1.0)
    } else {
        DEFAULT_VOLUME
    }
}

/// A mix read from a file, brought back to a valid one.
pub fn normalize_mix(raw: Option<&Json>) -> Mix {
    let mut mix = Mix::default();
    for c in Channel::ALL {
        let Some(channel @ Json::Object(_)) = raw.and_then(|r| r.get(c.id())) else { continue };
        let fallback = mix[c].variant;
        let variant = plain(channel.get("variant")).and_then(Variant::from_id).filter(|v| v.channel() == c);
        mix[c] = ChannelState {
            on: channel.get("on") == Some(&Json::Bool(true)),
            volume: volume(channel.get("volume")),
            variant: variant.unwrap_or(fallback),
        };
    }
    mix
}

/// `String.prototype.trim` and then `slice(0, MAX_MIX_NAME)`.
fn mix_name(name: &Text) -> Text {
    let mut units: Vec<u16> = match name {
        Text::Utf8(s) => s.trim_matches(is_space).encode_utf16().take(MAX_MIX_NAME).collect(),
        Text::Utf16(u) => {
            // A lone surrogate is never white space.
            let space = |u: &u16| char::from_u32(u32::from(*u)).is_some_and(is_space);
            let start = u.iter().position(|u| !space(u)).unwrap_or(u.len());
            let end = u.iter().rposition(|u| !space(u)).map_or(start, |i| i + 1);
            u[start..end].to_vec()
        }
    };
    units.truncate(MAX_MIX_NAME);
    String::from_utf16(&units).map_or_else(|_| Text::Utf16(units), Text::Utf8)
}

fn is_empty(text: &Text) -> bool {
    matches!(text, Text::Utf8(s) if s.is_empty())
}

/// Same as [`normalize_mix`], for the saved mixes. `new_id` names those that have no identifier.
pub fn normalize_saved(raw: Option<&Json>, new_id: &mut dyn FnMut() -> String) -> Vec<SavedMix> {
    let mut out = Vec::new();
    let Some(Json::Array(items)) = raw else { return out };
    for item in items {
        if out.len() >= MAX_SAVED_MIXES {
            break;
        }
        let (Some(Json::String(name)), Some(saved @ Json::Object(_))) = (item.get("name"), item.get("channels"))
        else {
            continue;
        };
        let name = mix_name(name);
        if is_empty(&name) {
            continue;
        }
        let mut channels = SavedChannels::default();
        for c in Channel::ALL {
            let Some(channel @ Json::Object(_)) = saved.get(c.id()) else { continue };
            let Some(variant) = plain(channel.get("variant")).and_then(Variant::from_id) else { continue };
            if variant.channel() == c {
                channels.set(c, Some(SavedChannel { volume: volume(channel.get("volume")), variant }));
            }
        }
        if channels.is_empty() {
            continue;
        }
        let id = match item.get("id") {
            Some(Json::String(id)) if !is_empty(id) => id.clone(),
            _ => Text::Utf8(new_id()),
        };
        out.push(SavedMix { id, name, channels });
    }
    out
}

/// The sound of a settings file from before the recordings replaced the synthesized rain and forest;
/// `None` is silence.
pub fn migrate_sound(value: Option<&Json>) -> Option<Variant> {
    match plain(value)? {
        "rain" => Some(Variant::RainCountryside),
        "forest" => Some(Variant::StreamForest),
        id => Variant::from_id(id),
    }
}

/// The single `ambientSound` of earlier versions as a mix, and whether it was playing.
pub fn migrate_legacy(value: Option<&Json>) -> (Mix, bool) {
    let mut mix = Mix::default();
    let Some(variant) = migrate_sound(value) else { return (mix, false) };
    mix[variant.channel()] = ChannelState { on: true, volume: MIGRATED_VOLUME, variant };
    (mix, true)
}

/// The channels that are on, as a saved mix stores them.
pub fn active_channels(mix: &Mix) -> SavedChannels {
    let mut out = SavedChannels::default();
    for c in Channel::ALL {
        let ChannelState { on, volume, variant } = mix[c];
        if on {
            out.set(c, Some(SavedChannel { volume, variant }));
        }
    }
    out
}

fn same_channels(a: &SavedChannels, b: &SavedChannels) -> bool {
    if a.is_empty() && b.is_empty() {
        return false;
    }
    Channel::ALL.into_iter().all(|c| match (a.get(c), b.get(c)) {
        (None, None) => true,
        (Some(x), Some(y)) => x.variant == y.variant && (x.volume - y.volume).abs() < VOLUME_TOLERANCE,
        _ => false,
    })
}

/// The first saved mix whose channels are exactly those that are on.
pub fn find_active<'a>(mix: &Mix, saved: &'a [SavedMix]) -> Option<&'a SavedMix> {
    let active = active_channels(mix);
    saved.iter().find(|m| same_channels(&active, &m.channels))
}

/// The mix's channels on with their take and volume, every other channel off.
pub fn apply_saved(mix: &Mix, saved: &SavedMix) -> Mix {
    let mut out = mix.clone();
    for c in Channel::ALL {
        match saved.channels.get(c) {
            Some(SavedChannel { volume, variant }) => out[c] = ChannelState { on: true, volume, variant },
            None => out[c].on = false,
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    TooLong,
    Duplicate,
}

fn name_key(name: &Text) -> Text {
    match name {
        Text::Utf8(s) => Text::Utf8(s.trim_matches(is_space).to_lowercase()),
        other => other.clone(),
    }
}

/// `except_id` is the mix being renamed, which may keep its own name.
pub fn validate_name(name: &str, saved: &[SavedMix], except_id: Option<&str>) -> Option<NameError> {
    let trimmed = name.trim_matches(is_space);
    if trimmed.is_empty() {
        return Some(NameError::Empty);
    }
    if trimmed.encode_utf16().count() > MAX_MIX_NAME {
        return Some(NameError::TooLong);
    }
    let key = name_key(&Text::Utf8(trimmed.to_owned()));
    let except = |id: &Text| except_id.is_some_and(|e| matches!(id, Text::Utf8(id) if id == e));
    saved.iter().any(|m| !except(&m.id) && name_key(&m.name) == key).then_some(NameError::Duplicate)
}

/// "Mix 1", "Mix 2"…: the first numbered name no saved mix uses.
pub fn next_name(saved: &[SavedMix], base: &str) -> String {
    let taken: HashSet<Text> = saved.iter().map(|m| name_key(&m.name)).collect();
    let mut n = 1usize;
    loop {
        let candidate = format!("{base} {n}");
        if !taken.contains(&name_key(&Text::Utf8(candidate.clone()))) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// A saved mix of the channels that are on.
pub fn create_saved(name: &str, mix: &Mix, new_id: &mut dyn FnMut() -> String) -> SavedMix {
    SavedMix {
        id: Text::Utf8(new_id()),
        name: Text::Utf8(name.trim_matches(is_space).to_owned()),
        channels: active_channels(mix),
    }
}
