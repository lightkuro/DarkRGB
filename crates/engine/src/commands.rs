//! Every change a client can ask for, and the checks applied before it
//! touches the show. Nothing here does I/O, so all of it is unit tested.

use darkrgb_core::color;
use darkrgb_core::effects;
use darkrgb_core::layout::{
    BAUDS, ColourOrder, Corner, MAX_DEVICE_DELAY_MS, MAX_MILLIAMPS, MAX_PATH_POINTS, MAX_PIXELS,
};
use darkrgb_core::params::{ParamKind, ParamValue};
use darkrgb_core::picture::{MAX_SIDE, Picture};
use darkrgb_core::show::{
    Blend, DEFAULT_LIVE_PANELS, FADERS, FRAME_RATES, LINK_ANGLE, LINK_HUE, LINK_STRENGTH, LIVE_PANELS, MAX_LINKS,
    MAX_SECTION_NAME, Mirror, PAGES, linkable, mend_links,
};
use darkrgb_core::timeline::{Clip, ClipKind, MAX_CLIPS, MAX_LENGTH, MIN_CLIP};
use darkrgb_core::{
    Action, Band, Device, DeviceKind, FlashSettings, KeyMode, Kind, Knob, KnobTarget, Launch, Layer, Link, MidiNote,
    Mood, NextWay, NumberKeys, Only, Rgb, SceneKind, SceneSet, Shape, Show, Sound, Source, Swatch, Transition,
};
use darkrgb_output::dmx;
use serde::Deserialize;

use crate::midi::LearnTarget;

const MAX_NAME: usize = 80;
/// The fastest a pattern may be set spinning, in degrees a second.
const MAX_SPIN: f32 = 360.0;
/// Most effects outside pinned folders, which is also the most a scene holds.
const MAX_LAYERS: usize = 32;
/// Most effects inside pinned folders. They play on top of every scene.
const MAX_PINNED: usize = 16;
pub(crate) const MAX_SCENES: usize = 200;
const MAX_SCENE_SETS: usize = 16;
/// The most zones one strip can be cut into at a time.
const MAX_ZONES: usize = 32;
const MAX_DEVICES: usize = 256;
const MAX_GROUPS: usize = 64;
const MAX_BINDINGS: usize = 128;

/// The two ways of sending to a commercial pixel controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelProtocol {
    Sacn,
    Artnet,
}

/// What a light in the show is connected to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConnectTo {
    /// A WLED device at this address. It is asked what it is first.
    Wled { address: String },
    /// A pixel controller that takes sACN or Art-Net.
    Pixels {
        protocol: PixelProtocol,
        address: String,
        #[serde(default)]
        port: Option<u16>,
        universe: u16,
    },
    /// Nothing: the light is shown in the preview only.
    Nothing,
}

/// What a device answered about itself, for [`rewire`].
pub(crate) struct Answered {
    pub mac: Option<String>,
    pub version: Option<String>,
    pub leds: u32,
}

/// Points a device at other hardware and leaves the rest of it alone.
/// A single strip takes the number of LEDs the hardware really has; any
/// other difference is returned as a note for the person to read.
pub(crate) fn rewire(
    show: &mut Show,
    id: u32,
    kind: DeviceKind,
    address: &str,
    port: u16,
    universe: u16,
    answered: Option<Answered>,
) -> Result<Option<String>, String> {
    let index = show
        .devices
        .iter()
        .position(|d| d.id == id)
        .ok_or("that light no longer exists")?;
    if kind != DeviceKind::Virtual {
        let taken = show.devices.iter().any(|d| {
            let same_mac = answered.as_ref().is_some_and(|a| a.mac.is_some() && a.mac == d.mac);
            let same_place = d.kind == kind && d.address == address && d.port == port && d.universe == universe;
            d.id != id && (same_mac || same_place)
        });
        if taken {
            return Err(format!("{address} is already one of this show's lights"));
        }
    }
    let planned = show.devices[index].pixel_count;
    let mut note = None;
    if let Some(real) = answered.as_ref().map(|a| a.leds).filter(|n| *n != planned && *n > 0) {
        let own: Vec<usize> = (0..show.fixtures.len())
            .filter(|i| show.fixtures[*i].device == id)
            .collect();
        let name = show.devices[index].name.clone();
        match own.as_slice() {
            [only] if matches!(show.fixtures[*only].shape, Shape::Strip { .. }) => {
                if let Shape::Strip { count, .. } = &mut show.fixtures[*only].shape {
                    *count = real.min(MAX_PIXELS);
                }
                show.devices[index].pixel_count = real.min(MAX_PIXELS);
                note = Some(format!(
                    "{name} was planned with {planned} LEDs and the device has {real}, so it now has {real}."
                ));
            }
            _ => {
                note = Some(format!(
                    "{name} was planned with {planned} LEDs and the device has {real}. \
                     The plan was kept: check the device's LED settings."
                ));
            }
        }
    }
    let device = &mut show.devices[index];
    device.kind = kind;
    device.address = address.to_string();
    device.port = port;
    device.universe = universe;
    device.demo = false;
    device.mac = answered.as_ref().and_then(|a| a.mac.clone());
    device.version = answered.and_then(|a| a.version);
    device.mend_universe();
    device.mend_output();
    Ok(note)
}

impl PixelProtocol {
    pub(crate) fn kind(self) -> DeviceKind {
        match self {
            Self::Sacn => DeviceKind::Sacn,
            Self::Artnet => DeviceKind::Artnet,
        }
    }

    fn of(kind: DeviceKind) -> Option<Self> {
        match kind {
            DeviceKind::Sacn => Some(Self::Sacn),
            DeviceKind::Artnet => Some(Self::Artnet),
            DeviceKind::Wled | DeviceKind::Virtual | DeviceKind::OpenRgb | DeviceKind::Serial => None,
        }
    }

    fn port(self) -> u16 {
        match self {
            Self::Sacn => dmx::SACN_PORT,
            Self::Artnet => dmx::ARTNET_PORT,
        }
    }
}

/// Checks that `pixels` starting at `first` stay inside the universes the
/// protocol has.
fn universes_fit(kind: DeviceKind, first: u16, pixels: u32) -> Result<(), String> {
    kind.universes_fit(first, pixels).map_err(|(low, high, last)| {
        format!("the universes must be between {low} and {high}; these lights would use {first} to {last}")
    })
}

/// A network address someone typed: a host name or an IPv4 address.
/// The name of a serial port: `/dev/ttyUSB0`, `COM3`.
fn port_name(text: &str) -> Result<String, String> {
    let text = text.trim();
    let plain = text.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:\\".contains(c));
    if text.is_empty() || text.len() > 128 || !plain {
        return Err("the port should be named like /dev/ttyUSB0 or COM3".into());
    }
    Ok(text.to_string())
}

/// A serial speed there is a choice of.
fn baud(baud: u32) -> Result<u32, String> {
    if BAUDS.contains(&baud) {
        Ok(baud)
    } else {
        Err(format!(
            "the speed should be one of {}",
            BAUDS.map(|b| b.to_string()).join(", ")
        ))
    }
}

/// The number of LEDs a new light has, and its columns and rows if a matrix.
fn shape_size(shape: &VirtualShape) -> Result<(u32, Option<(u32, u32)>), String> {
    match *shape {
        VirtualShape::Strip { count } if (1..=MAX_PIXELS).contains(&count) => Ok((count, None)),
        VirtualShape::Strip { .. } => Err(format!("a strip needs between 1 and {MAX_PIXELS} LEDs")),
        VirtualShape::Matrix { cols, rows }
            if cols >= 2 && rows >= 2 && cols.checked_mul(rows).is_some_and(|n| n <= MAX_PIXELS) =>
        {
            Ok((cols * rows, Some((cols, rows))))
        }
        VirtualShape::Matrix { .. } => Err(format!(
            "a matrix needs at least 2 by 2 LEDs and at most {MAX_PIXELS} in total"
        )),
    }
}

fn host(text: &str) -> Result<String, String> {
    let text = text.trim();
    let plain = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if text.is_empty() || text.len() > 253 || !plain || text.starts_with(['.', '-']) {
        return Err("the address should look like 192.168.1.50 or a host name".into());
    }
    Ok(text.to_string())
}

/// A new place or length for one clip.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct ClipChange {
    pub id: u32,
    #[serde(default)]
    pub start: Option<f32>,
    #[serde(default)]
    pub length: Option<f32>,
}

/// Checks a clip against the show it is for, and returns it as it will
/// be stored: inside the timeline, a scene clip without a length, a pad
/// clip with at least the shortest one.
fn checked_clip(show: &Show, start: f32, length: f32, what: ClipKind) -> Result<(f32, f32), String> {
    let start = finite(start, "Where a clip starts")?;
    let length = finite(length, "A clip's length")?;
    if !(0.0..=show.timeline.length).contains(&start) {
        return Err("a clip has to start inside the timeline".into());
    }
    match what {
        ClipKind::Scene { id } => {
            if !show.scenes.iter().any(|s| s.id == id) {
                return Err("that scene no longer exists".into());
            }
            Ok((start, 0.0))
        }
        ClipKind::Pad { id } => {
            let Some(pad) = show.bindings.iter().find(|b| b.id == id) else {
                return Err("that pad no longer exists".into());
            };
            // Scenes have a lane of their own, and these three are things
            // to do once, not things to hold.
            if matches!(
                pad.action,
                Action::Scene { .. }
                    | Action::TapTempo
                    | Action::NextScene
                    | Action::PrevScene
                    | Action::NextOf { .. }
                    | Action::NextOfKind { .. }
            ) {
                return Err("that pad cannot be put on the timeline".into());
            }
            Ok((start, length.clamp(MIN_CLIP, MAX_LENGTH)))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Looks the device up on the network, then adds it. Handled by the
    /// app because it needs the network; see `Shared::execute`.
    AddDevice {
        address: String,
    },
    /// Asks every address on a local network whether it is a WLED device.
    /// Handled by the app, like `AddDevice`.
    ScanNetwork {
        prefix: String,
    },
    /// Lets other devices on the network open darkRGB, or shuts them out,
    /// at once. Handled by the app, and only when asked from this computer.
    SetRemote {
        enabled: bool,
    },
    /// Forgets a paired device: it has to give the code again, and is
    /// disconnected now. Handled by the app, only from this computer.
    ForgetDevice {
        id: u32,
    },
    /// Forgets every paired device. Handled by the app, only from this
    /// computer.
    ForgetAllDevices,
    /// Starts the timeline, from `from` seconds or from where it stands.
    /// Handled by the app, like the other four that drive its clock.
    TimelinePlay {
        #[serde(default)]
        from: Option<f64>,
    },
    TimelineStop,
    /// Jumps to a place on the timeline, playing or not.
    TimelineSeek {
        position: f64,
    },
    /// Sent a few times a second by the window that is playing the song,
    /// saying where the song is, so the lights follow the sound.
    TimelineSync {
        position: f64,
    },
    /// Chooses the beat finder for songs darkRGB plays: "darkrgb" or
    /// "beat_this". Handled by the app, as is the next.
    SetBeatFinder {
        finder: String,
    },
    /// Fetches the Beat This! model (11 MB) and chooses it.
    InstallBeatFinder,
    /// Looks for a newer version of darkRGB. Handled by the app, and only
    /// from this computer, as are the next two.
    CheckUpdate,
    /// Downloads and installs the newer version found; darkRGB then closes.
    InstallUpdate,
    /// Whether to look for a newer version at start and once a day.
    SetUpdateCheck {
        on: bool,
    },
    /// Switches an optional part of darkRGB on or off on this computer
    /// (Settings, Extensions). Only the computer itself may.
    SetExtension {
        extension: crate::extensions::Extension,
        on: bool,
    },
    /// Plays a song from the music player's list, from the start or from
    /// `from` seconds. The rest of the player's commands follow. All are
    /// handled by the app.
    PlayTrack {
        file: String,
        #[serde(default)]
        from: Option<f64>,
    },
    PlayerPause,
    /// Plays on, or the first song if none has played.
    PlayerResume,
    PlayerSeek {
        position: f64,
    },
    /// Sent by the window playing the song: where it really is.
    PlayerSync {
        position: f64,
    },
    /// Sent by the window when the song has run out.
    PlayerEnded,
    PlayerNext,
    PlayerPrevious,
    SetPlayer {
        #[serde(default)]
        repeat: Option<crate::music::Repeat>,
        #[serde(default)]
        shuffle: Option<bool>,
        /// The lights listen to the song itself while it plays.
        #[serde(default)]
        listen: Option<bool>,
    },
    RemoveTrack {
        file: String,
    },
    MoveTrack {
        file: String,
        to: usize,
    },
    /// Sets a song's tempo by hand; `None` forgets the one set. The song is
    /// read again at it. Handled by the app.
    SetTrackTempo {
        file: String,
        #[serde(default)]
        bpm: Option<f32>,
    },
    /// Looks a song's tempo up online at GetSongBPM, with the user's key.
    /// Only from the computer itself. Handled by the app.
    LookUpTempo {
        file: String,
    },
    /// The user's GetSongBPM key; empty forgets it. Only from the computer
    /// itself. Handled by the app.
    SetTempoKey {
        key: String,
    },
    /// A small picture of the screen, from the window sharing it, for the
    /// "Screen colours" effect: `rgb` is three bytes a pixel, row by row
    /// from the top left, written as hexadecimal. Handled by the app.
    ScreenFrame {
        width: u32,
        height: u32,
        rgb: String,
    },
    /// The window has stopped sharing the screen.
    ScreenStop,
    /// While on and playing, scenes chosen and pads pressed are written
    /// onto the timeline as clips.
    TimelineRecord {
        on: bool,
    },
    /// The timeline's length in seconds, its beat grid, and whether it
    /// starts again at the end.
    SetTimeline {
        #[serde(default)]
        length: Option<f32>,
        #[serde(default)]
        bpm: Option<f32>,
        #[serde(default)]
        offset: Option<f32>,
        #[serde(default)]
        repeat: Option<bool>,
    },
    AddClip {
        start: f32,
        #[serde(default)]
        length: f32,
        what: ClipKind,
    },
    /// Moves or stretches clips. All of them, or none.
    UpdateClips {
        clips: Vec<ClipChange>,
    },
    RemoveClips {
        ids: Vec<u32>,
    },
    /// Takes every clip off the timeline. The song and grid stay.
    ClearTimeline,
    /// Lets go of the timeline's song. Its clips stay.
    RemoveSong,
    /// Forgets a moving picture kept on this computer.
    RemoveMovie {
        id: String,
    },
    /// A new song has started: the analysis starts afresh, and the beat
    /// follows the music again.
    NewSong,
    /// Holds the beat at a tempo: the one given, or the one it has now.
    /// `AutoTempo` lets go.
    LockTempo {
        #[serde(default)]
        bpm: Option<f32>,
    },
    /// Shows an effect first in the picker, or no longer. Kept on this
    /// computer, not in the show.
    PinEffect {
        effect: String,
        pinned: bool,
    },
    /// Keeps an effect out of the picker's sections, or puts it back.
    HideEffect {
        effect: String,
        hidden: bool,
    },
    /// Asks an OpenRGB server what devices it has and adds each as a
    /// light. The address is the computer OpenRGB runs on.
    AddOpenRgb {
        address: String,
    },
    /// Adds or removes the built-in demo lights.
    SetDemo {
        enabled: bool,
    },
    /// Sets the show up for the people it is for (see `set_up`), with the
    /// demo lights if asked. The first run's one click.
    Begin {
        kind: Kind,
        #[serde(default)]
        demo: bool,
    },
    /// Adds the starter scenes that are not there yet.
    AddLooks,
    /// Adds a light that exists only in the preview.
    AddVirtual {
        name: String,
        shape: VirtualShape,
    },
    /// Adds a pixel controller that takes sACN or Art-Net. Nothing is
    /// asked of the device: it is sent to from the next frame.
    AddPixels {
        name: String,
        protocol: PixelProtocol,
        address: String,
        /// Leave out for the protocol's usual port.
        #[serde(default)]
        port: Option<u16>,
        /// The universe of the first pixel.
        universe: u16,
        shape: VirtualShape,
    },
    /// Adds a strip on a serial port, sent the Adalight protocol.
    AddSerial {
        name: String,
        /// The port's name: `/dev/ttyUSB0`, `COM3`.
        port: String,
        /// Bits a second; leave out for 115200.
        #[serde(default)]
        baud: Option<u32>,
        shape: VirtualShape,
    },
    RemoveDevice {
        id: u32,
    },
    /// Says what a light is really connected to, keeping its place, its
    /// shape, its group and everything that plays on it. It is how a
    /// light planned on screen becomes a real one.
    Connect {
        device: u32,
        to: ConnectTo,
    },
    UpdateDevice {
        id: u32,
        name: Option<String>,
        enabled: Option<bool>,
        gamma: Option<f32>,
        brightness: Option<f32>,
        /// For sACN and Art-Net devices only.
        #[serde(default)]
        address: Option<String>,
        #[serde(default)]
        universe: Option<u16>,
        /// The order its colours go in. For sACN and Art-Net devices only.
        #[serde(default)]
        order: Option<ColourOrder>,
        /// The most current its lights may draw. Zero is no limit.
        #[serde(default)]
        max_milliamps: Option<u32>,
        /// How long its frames are held back.
        #[serde(default)]
        delay_ms: Option<u16>,
        /// Whether dim levels are made up over time.
        #[serde(default)]
        dither: Option<bool>,
        /// For serial strips only: bits a second.
        #[serde(default)]
        baud: Option<u32>,
    },
    UpdateFixture {
        id: u32,
        name: Option<String>,
        x: Option<f32>,
        y: Option<f32>,
        width: Option<f32>,
        height: Option<f32>,
        rotation: Option<f32>,
        reverse: Option<bool>,
    },
    /// Bends a strip through corners, each a place in its box from (0, 0)
    /// to (1, 1). No corners makes it straight again.
    SetPath {
        fixture: u32,
        points: Vec<[f32; 2]>,
        #[serde(default)]
        closed: bool,
    },
    /// Adds an effect on top of the stack, or on top of a folder's effects.
    AddLayer {
        effect: String,
        #[serde(default)]
        group: Option<u32>,
        /// The lights and groups it plays on; all of them when left out.
        #[serde(default)]
        targets: Option<Vec<u32>>,
    },
    RemoveLayer {
        id: u32,
    },
    UpdateLayer {
        id: u32,
        effect: Option<String>,
        opacity: Option<f32>,
        blend: Option<Blend>,
        enabled: Option<bool>,
        targets: Option<Vec<u32>>,
        /// Draw on each light by itself instead of once across all.
        #[serde(default)]
        each: Option<bool>,
        /// Lay it along the LEDs in the order they are wired.
        #[serde(default)]
        chain: Option<bool>,
        /// Keep to strips, to matrices, or to neither.
        #[serde(default)]
        only: Option<Only>,
        /// Degrees the pattern is turned, and degrees a second it keeps turning.
        #[serde(default)]
        angle: Option<f32>,
        #[serde(default)]
        spin: Option<f32>,
        /// Turn with each light, or stay upright in the room.
        #[serde(default)]
        turns: Option<bool>,
        #[serde(default)]
        mirror: Option<Mirror>,
        /// Copies of the pattern side by side, 1 to 8.
        #[serde(default)]
        repeat: Option<u8>,
        /// Wedges of a kaleidoscope: 0 for none, or 2 to 12.
        #[serde(default)]
        kaleido: Option<u8>,
        /// How far the pattern shifts from one light to the next, 0..1.
        #[serde(default)]
        spread: Option<f32>,
        /// Degrees every colour is shifted round the colour wheel.
        #[serde(default)]
        hue: Option<f32>,
        /// The pattern in this many blocks across: 0 for smooth, or 2 to 64.
        #[serde(default)]
        blocks: Option<u8>,
        /// How far the pattern is slid along, 0..1.
        #[serde(default)]
        slide: Option<f32>,
        /// 0..1: how much the pattern is softened.
        #[serde(default)]
        blur: Option<f32>,
    },
    /// Gives a layer a label. An empty name goes back to the effect's own.
    RenameLayer {
        id: u32,
        name: String,
    },
    /// Copies a layer, settings and all, and puts the copy just above it.
    DuplicateLayer {
        id: u32,
    },
    /// Changes what a layer hears and how strongly it responds.
    SetSound {
        layer: u32,
        band: Option<Band>,
        gain: Option<f32>,
        pulse: Option<f32>,
        /// Ignore the music; react only when fired by hand.
        manual: Option<bool>,
    },
    /// Puts the stack in a new order and files each layer in a folder or
    /// in none. Lists every layer once, bottom first.
    ArrangeLayers {
        order: Vec<Placement>,
    },
    /// Adds a folder for effects, optionally with one layer already in it.
    AddLayerGroup {
        name: String,
        #[serde(default)]
        layer: Option<u32>,
    },
    UpdateLayerGroup {
        id: u32,
        name: Option<String>,
        enabled: Option<bool>,
        opacity: Option<f32>,
        /// Keep the folder on top and through scene changes.
        pinned: Option<bool>,
    },
    /// Removes a folder. Its effects stay unless `keep_layers` is false.
    RemoveLayerGroup {
        id: u32,
        #[serde(default = "yes")]
        keep_layers: bool,
    },
    /// Adds a group of lights, optionally with fixtures already in it.
    AddLightGroup {
        name: String,
        #[serde(default)]
        fixtures: Vec<u32>,
    },
    UpdateLightGroup {
        id: u32,
        name: Option<String>,
        enabled: Option<bool>,
        brightness: Option<f32>,
    },
    /// Removes a group of lights. The lights stay.
    RemoveLightGroup {
        id: u32,
    },
    /// Files fixtures in a group of lights, or in none.
    GroupLights {
        fixtures: Vec<u32>,
        group: Option<u32>,
    },
    /// Gives something a pad in the live view, with a key or without. A
    /// thing has one pad, so this also changes the key or behaviour of
    /// the pad it has. A key does one thing: a pad that had it loses it.
    Bind {
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        label: String,
        action: Action,
        #[serde(default)]
        mode: KeyMode,
    },
    UpdateBinding {
        id: u32,
        mode: KeyMode,
    },
    /// Takes the key off a pad and keeps the pad.
    ClearKey {
        id: u32,
    },
    /// Removes a pad, and its key with it.
    Unbind {
        id: u32,
    },
    /// Puts the pads in a new order. Lists every pad once.
    ArrangePads {
        order: Vec<u32>,
    },
    /// Adds a ready-made pad together with the effect it plays.
    AddQuickPad {
        kind: QuickPad,
    },
    /// A key went down or came up. Handled by the app, which keeps track
    /// of what is being held.
    Trigger {
        binding: u32,
        down: bool,
    },
    /// Starts again with an empty show, keeping the lights if asked. The
    /// show as it was is kept in a file beside it. Handled by the app.
    NewShow {
        #[serde(default)]
        name: Option<String>,
        #[serde(default = "yes")]
        keep_lights: bool,
        /// Who the show is for; it is set up to suit. Left out: blank.
        #[serde(default)]
        kind: Option<Kind>,
    },
    /// Opens another show from the library. Handled by the app, as are
    /// the next three.
    OpenShow {
        file: String,
    },
    /// Makes a copy of a show in the library.
    DuplicateShow {
        file: String,
    },
    /// Moves a show to the library's trash folder.
    DeleteShow {
        file: String,
    },
    /// Renames a show in the library, open or not, and its file with it.
    RenameShowFile {
        file: String,
        name: String,
    },
    /// Asks for the list of shows to be sent again.
    RefreshLibrary,
    /// Keeps an effect, with its settings, to use in any show. Handled by
    /// the app, as are the other commands about kept things.
    SavePattern {
        layer: u32,
        #[serde(default)]
        name: Option<String>,
    },
    /// Keeps everything that is playing, bar what is pinned, as one look.
    SaveLook {
        name: String,
    },
    /// Uses something kept: an effect is added to what is playing (in a
    /// folder, if one is named), a look becomes a scene and is switched to.
    UsePattern {
        id: u32,
        #[serde(default)]
        group: Option<u32>,
    },
    RenamePattern {
        id: u32,
        name: String,
    },
    DeletePattern {
        id: u32,
    },
    /// Keeps a palette of the user's own under a name.
    SavePalette {
        name: String,
        value: String,
    },
    DeletePalette {
        id: u32,
    },
    /// Adds layers made elsewhere, as `UsePattern` does. Built by the app
    /// from what is kept; a client cannot send it.
    #[serde(skip)]
    Insert {
        layers: Vec<Layer>,
        group: Option<u32>,
        /// Add them as a scene of this name and switch to it.
        scene: Option<String>,
    },
    /// Writes a copy of the show to the Documents folder. Handled by the app.
    ExportShow,
    /// Does what a plain press of a pad for `action` would do, for things
    /// that have no pad of their own. Handled by the app.
    Perform {
        action: Action,
    },
    /// One tap of the tempo. Handled by the app.
    Tap,
    /// Fires a beat by hand. Handled by the app.
    Hit,
    /// Goes back to following the music's own tempo, as it is heard.
    /// Handled by the app, like the three after it.
    AutoTempo,
    /// Counts the music's beat at half speed (0.5), as heard (1) or double (2).
    TempoScale {
        scale: f32,
    },
    /// Moves the beat later by a part of a beat, or earlier if negative.
    Nudge {
        beats: f32,
    },
    /// Says the beat nearest now is the first of a bar.
    Downbeat,
    SetLive {
        launch: Option<Launch>,
        fade: Option<f32>,
        speed: Option<f32>,
        /// Autopilot: on or off, bars per scene, shuffled, change on a new section.
        auto: Option<bool>,
        every_bars: Option<u32>,
        shuffle: Option<bool>,
        on_drops: Option<bool>,
        /// Take the beat from a MIDI clock when one is arriving.
        #[serde(default)]
        midi_clock: Option<bool>,
        /// Which scene "next" goes to.
        #[serde(default)]
        next: Option<NextWay>,
        #[serde(default)]
        number_keys: Option<NumberKeys>,
        /// How a change of scene looks while it fades.
        #[serde(default)]
        transition: Option<Transition>,
    },
    /// Whether autopilot may switch to a scene.
    SetSceneAuto {
        id: u32,
        auto: bool,
    },
    /// Says which parts of a song autopilot should use a scene for.
    SetSceneMood {
        id: u32,
        mood: Mood,
    },
    /// The scene to change to when the music stops, and how long to wait.
    /// No scene means stay on whatever is playing.
    SetIdle {
        scene: Option<u32>,
        #[serde(default)]
        after: Option<f32>,
    },
    SetOutput {
        frame_rate: Option<u32>,
    },
    /// How this show treats fast flashing.
    SetFlash {
        /// Most flashes a second; 0 switches the limit off.
        #[serde(default)]
        limit: Option<f32>,
        /// Count small changes as flashes too, as guidance for screens does.
        #[serde(default)]
        strict: Option<bool>,
        /// Whether the maker of the show has been asked and has chosen.
        /// Left out, any change counts as a choice.
        #[serde(default)]
        decided: Option<bool>,
    },
    RenameScene {
        id: u32,
        name: String,
    },
    SetParam {
        layer: u32,
        param: String,
        value: ParamValue,
    },
    ResetParams {
        layer: u32,
    },
    /// Makes one slider of an effect follow a source: the music, a slow
    /// wave or a fader. `param` is the slider's id, or "opacity" for the
    /// effect's strength. A slider follows one source; setting another
    /// replaces it.
    SetLink {
        layer: u32,
        param: String,
        source: Source,
        /// -1..1: how far it moves, as a share of the slider's range.
        amount: f32,
        /// How much the source is smoothed, 0..1. Left out, a link keeps
        /// the smoothing it has.
        #[serde(default)]
        smooth: Option<f32>,
    },
    /// Lets a slider go back to staying where it is put.
    RemoveLink {
        layer: u32,
        param: String,
    },
    /// Ties a pad or key on a MIDI controller to a pad, or unties it. A
    /// note plays one pad: a pad that had it loses it.
    SetPadMidi {
        id: u32,
        midi: Option<MidiNote>,
    },
    /// Ties a knob or fader on a MIDI controller to something it moves.
    SetKnob {
        target: KnobTarget,
        channel: u8,
        cc: u8,
    },
    RemoveKnob {
        target: KnobTarget,
    },
    /// Waits for the next thing touched on a MIDI controller and ties it
    /// to this; nothing cancels the wait. Handled by the app.
    MidiLearn {
        target: Option<LearnTarget>,
    },
    /// Adds a pad that gives everything that is playing these colours:
    /// a built-in palette's id, or colours written out.
    AddColourPad {
        name: String,
        value: String,
    },
    /// Puts a pad on one page of pads (1 to 4), or on every page (0).
    SetPadPage {
        id: u32,
        page: u8,
    },
    /// Shows another page of pads.
    SetPage {
        page: u8,
    },
    /// Puts a pad in a named group in the Live view, or with an empty
    /// name in none.
    SetPadSection {
        id: u32,
        section: String,
    },
    /// Says which panels the Live view shows, and in what order. An
    /// empty list goes back to the usual ones.
    ArrangeLive {
        panels: Vec<String>,
    },
    /// The hours the lights keep each day, in minutes after midnight.
    SetSchedule {
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        on: Option<u16>,
        #[serde(default)]
        off: Option<u16>,
    },
    /// Takes back the last change to the show. Handled by the app.
    Undo,
    /// Puts back what `Undo` took back. Handled by the app.
    Redo,
    /// Moves one of the Live view's faders, numbered from 1.
    SetFader {
        n: u8,
        value: f32,
    },
    SetMaster {
        brightness: Option<f32>,
        limit: Option<f32>,
    },
    /// The transport: plays, pauses or stops the show; switches the lights'
    /// output (off sends black); connects or disconnects every light (off
    /// sends nothing at all, so devices go back to their own). Belongs to
    /// this computer, not the show; handled by the app.
    SetRun {
        #[serde(default)]
        run: Option<crate::live::Run>,
        #[serde(default)]
        output: Option<bool>,
        #[serde(default)]
        connected: Option<bool>,
    },
    /// Shows a test pattern on one light or all of them, in place of the
    /// show, until it is ended (`test` left out). For finding and wiring
    /// lights; not part of the show. Handled by the app.
    SetTest {
        #[serde(default)]
        test: Option<darkrgb_core::test_pattern::Test>,
    },
    /// Opens a WLED light's own web page in a window of the desktop app,
    /// or with `browser` in this computer's own browser. Not part of the
    /// show; only the computer darkRGB runs on may ask.
    OpenLightPage {
        id: u32,
        #[serde(default)]
        browser: bool,
    },
    SetAudio {
        source: Option<String>,
        sensitivity: Option<f32>,
        delay_ms: Option<f32>,
        dynamics: Option<f32>,
        /// Milliseconds the lights run ahead of the beat.
        #[serde(default)]
        lead_ms: Option<f32>,
    },
    SaveScene {
        name: String,
    },
    /// Writes what is in the effects panel into a scene that exists.
    UpdateScene {
        id: u32,
    },
    /// Adds a scene with one effect in it, to be built up. What is
    /// playing is left alone.
    AddScene {
        name: String,
    },
    /// Adds one starter scene, by its name.
    AddLook {
        name: String,
    },
    /// Loads a scene into the effects panel to be changed while the
    /// lights go on playing what they were playing.
    EditScene {
        id: u32,
    },
    /// Ends that: the changes are kept in the scene, and either it goes
    /// onto the lights or the panel returns to what the lights play. With
    /// `discard` the changes are thrown away instead.
    FinishEdit {
        play: bool,
        #[serde(default)]
        discard: bool,
    },
    AddSceneSet {
        name: String,
    },
    RenameSceneSet {
        id: u32,
        name: String,
    },
    /// Removes a set. Its scenes stay, in no set.
    RemoveSceneSet {
        id: u32,
    },
    /// Adds a set of six scenes for one kind of music, by its name, and
    /// starts using it, so Next and autopilot move between its scenes.
    AddPack {
        name: String,
    },
    /// Makes a kind of scene of the user's own.
    AddSceneKind {
        name: String,
    },
    RenameSceneKind {
        id: u32,
        name: String,
    },
    /// Removes a kind: its scenes are of no kind of their own after.
    RemoveSceneKind {
        id: u32,
    },
    /// Says what kind of the user's own a scene is, or none.
    SetSceneKind {
        scene: u32,
        kind: Option<u32>,
    },
    /// Files a scene in a set, or in none.
    FileScene {
        scene: u32,
        set: Option<u32>,
    },
    /// Chooses the set of scenes in use, or none for every scene.
    UseSceneSet {
        id: Option<u32>,
    },
    /// Changes what every effect in a folder plays on, in one go.
    UpdateFolderLayers {
        group: u32,
        #[serde(default)]
        targets: Option<Vec<u32>>,
        #[serde(default)]
        only: Option<Only>,
        /// The part of the sound every effect in the folder listens to.
        #[serde(default)]
        band: Option<Band>,
    },
    /// Cuts a straight strip into zones of these numbers of LEDs. Each
    /// zone is a light of its own from then on.
    SplitStrip {
        fixture: u32,
        parts: Vec<u32>,
    },
    /// Makes one strip again of a device's zones.
    JoinStrip {
        device: u32,
    },
    /// Changes how many LEDs a light has, after it was added: a strip's
    /// count, or a matrix's columns and rows. A light cut into zones gains
    /// or loses them at the end of its last zone.
    ResizeLight {
        device: u32,
        shape: VirtualShape,
    },
    /// Asks a WLED light how many LEDs it has now (and its matrix, if it
    /// is one), and changes the light in the show to match.
    ReadFromDevice {
        id: u32,
    },
    /// Says a light's LEDs are laid out another way: a strip snaked into
    /// a matrix, or a matrix treated as one strip. Same number of LEDs.
    Reshape {
        fixture: u32,
        shape: VirtualShape,
    },
    /// How a matrix is wired.
    SetWiring {
        fixture: u32,
        /// Every other line runs back the other way.
        #[serde(default)]
        serpentine: Option<bool>,
        /// The corner its first LED is in.
        #[serde(default)]
        start: Option<Corner>,
        /// The LEDs run up and down the columns, not along the rows.
        #[serde(default)]
        vertical: Option<bool>,
        /// The device puts its LEDs in order itself, so none of the
        /// above is applied.
        #[serde(default)]
        by_device: Option<bool>,
    },
    RecallScene {
        id: u32,
    },
    DeleteScene {
        id: u32,
    },
    RenameShow {
        name: String,
    },
}

/// Pads that come with their own effect, for playing without setting
/// anything up first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickPad {
    /// Everything white while held.
    Flash,
    /// A strobe while held.
    Strobe,
    /// A burst of colour on each press.
    Pulse,
    /// A burst of very fast flashes on each press. Needs the flash limit off.
    Lightning,
}

impl QuickPad {
    /// The effect behind the pad, what the pad is called, and what a press does.
    fn parts(self) -> (&'static str, &'static str, KeyMode) {
        match self {
            QuickPad::Flash => ("solid", "White flash", KeyMode::Hold),
            QuickPad::Strobe => ("strobe", "Strobe", KeyMode::Hold),
            QuickPad::Pulse => ("beat_pulse", "Pulse", KeyMode::Fire),
            QuickPad::Lightning => ("lightning", "Lightning", KeyMode::Fire),
        }
    }
}

/// The folder ready-made pads put their effects in.
const QUICK_FOLDER: &str = "Live";
/// Keys suggested for ready-made pads, in order of preference.
const QUICK_KEYS: [&str; 8] = ["KeyF", "KeyG", "KeyH", "KeyJ", "KeyK", "KeyL", "KeyV", "KeyN"];

/// Where one layer goes in the stack: see `Command::ArrangeLayers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Placement {
    pub id: u32,
    #[serde(default)]
    pub group: Option<u32>,
}

fn yes() -> bool {
    true
}

/// Keys that can be tied to something: letters, digits, the number pad,
/// space and punctuation, named by where they sit on the keyboard. Keys
/// the browser or the app itself needs (Escape, Tab, Enter, arrows,
/// function keys) are left out.
pub fn valid_key(key: &str) -> bool {
    const NAMED: [&str; 12] = [
        "Space",
        "Minus",
        "Equal",
        "BracketLeft",
        "BracketRight",
        "Semicolon",
        "Quote",
        "Comma",
        "Period",
        "Slash",
        "Backslash",
        "Backquote",
    ];
    let one = |prefix: &str, ok: fn(&char) -> bool| {
        key.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.chars().all(|c| ok(&c)))
    };
    NAMED.contains(&key)
        || one("Key", char::is_ascii_uppercase)
        || one("Digit", char::is_ascii_digit)
        || one("Numpad", char::is_ascii_digit)
}

/// The shape of a virtual light, as the UI's form sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VirtualShape {
    Strip { count: u32 },
    Matrix { cols: u32, rows: u32 },
}

fn finite(value: f32, what: &str) -> Result<f32, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{what} must be a number"))
    }
}

pub(crate) fn name(value: &str, what: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{what} cannot be empty"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(format!("{what} contains characters that cannot be used"));
    }
    Ok(trimmed.chars().take(MAX_NAME).collect())
}

/// Adds a pad that comes with its own effect, in the pinned folder for
/// things played by hand.
fn add_quick_pad(show: &mut Show, kind: QuickPad) -> Result<(), String> {
    let has_folder = show.layer_groups.iter().any(|g| g.name == QUICK_FOLDER);
    if show.bindings.len() >= MAX_BINDINGS {
        return Err(format!("a show can have at most {MAX_BINDINGS} pads"));
    }
    if !has_folder && show.layer_groups.len() >= MAX_GROUPS {
        return Err(format!("a show can have at most {MAX_GROUPS} folders"));
    }
    // Pinned, so that changing scene does not take the pads away.
    let folder = match show.layer_groups.iter().find(|g| g.name == QUICK_FOLDER) {
        Some(folder) => folder.id,
        None => {
            let id = show.add_layer_group(QUICK_FOLDER);
            show.layer_groups.last_mut().expect("just added").pinned = true;
            id
        }
    };
    let (effect, label, mode) = kind.parts();
    let id = show.add_layer_in(effect, Some(folder));
    let layer = show.layer_mut(id).expect("just added");
    layer.name = Some(label.to_string());
    match kind {
        QuickPad::Flash => {
            // Off until its key is held; then it covers everything.
            layer.enabled = false;
            layer.blend = Blend::Normal;
            layer.params.insert("colour".into(), ParamValue::Text("#ffffff".into()));
        }
        QuickPad::Strobe => {
            layer.enabled = false;
            layer.blend = Blend::Normal;
            layer.params.insert("rate".into(), ParamValue::Number(10.0));
        }
        QuickPad::Pulse => {
            // On, dark, and deaf to the music: it lights when fired.
            layer.blend = Blend::Add;
            layer.sound.manual = true;
            layer.params.insert("floor".into(), ParamValue::Number(0.0));
        }
        QuickPad::Lightning => {
            layer.blend = Blend::Add;
            layer.sound.manual = true;
        }
    }
    let key = QUICK_KEYS
        .iter()
        .find(|k| !show.bindings.iter().any(|b| b.key.as_deref() == Some(**k)));
    let label = key.map(|k| k.trim_start_matches("Key").to_string()).unwrap_or_default();
    show.add_pad(key.copied(), &label, Action::Layer { id }, mode);
    Ok(())
}

/// Keys the built-in pads of a club show get, when they are free.
const CLUB_KEYS: [(Action, &str, &str); 5] = [
    (Action::Stop, "KeyB", "b"),
    (Action::TapTempo, "KeyT", "t"),
    (Action::Hit, "Space", ""),
    (Action::NextScene, "KeyX", "x"),
    (Action::Pause, "KeyZ", "z"),
];

/// Whether a command is something to take back with undo. Playing the
/// lights is not: brightness, blackout, faders, speed and the settings of
/// this computer are left alone by undo, and never fill its memory.
pub(crate) fn undoable(command: &Command) -> bool {
    !matches!(
        command,
        Command::SetMaster { .. }
            | Command::SetFader { .. }
            | Command::SetLive { .. }
            | Command::SetAudio { .. }
            | Command::SetOutput { .. }
            | Command::SetPage { .. }
    )
}

/// Chooses the scene the lights wait in when the music stops, unless one
/// is chosen already.
fn wait_in(show: &mut Show, scene: &str, after: f32) {
    if show.live.idle.scene.is_none() {
        show.live.idle.scene = show.scenes.iter().find(|s| s.name == scene).map(|s| s.id);
        show.live.idle.after = after;
    }
}

/// Sets a show up for the people it is for: its starter scenes, how its
/// scenes change, its pads, and how it treats flashing. Meant for a show
/// that has just been started; on one that is already in use it only adds
/// what is missing.
pub(crate) fn set_up(show: &mut Show, kind: Kind) -> Result<(), String> {
    show.kind = kind;
    if kind == Kind::Custom {
        return Ok(());
    }
    add_looks(show)?;
    show.live.auto.enabled = true;
    show.live.auto.on_drops = true;
    match kind {
        Kind::Room => {
            show.live.auto.every_bars = 8;
            show.live.fade = 1.0;
            wait_in(show, "Sunset", 30.0);
        }
        Kind::Display => {
            // Unhurried: long scenes and slow changes, for people walking past.
            show.live.auto.every_bars = 16;
            show.live.fade = 2.0;
            wait_in(show, "Warm glow", 20.0);
        }
        Kind::Club => {
            show.live.auto.every_bars = 8;
            show.live.fade = 0.0;
            show.live.launch = Launch::Beat;
            // Whoever runs a dance floor has chosen strobes.
            show.flash = FlashSettings::off();
            // And decides for themselves when the lights hold back: a show
            // being played by hand is not dimmed because the song went quiet.
            show.audio.dynamics = 0.0;
            for pad in [QuickPad::Flash, QuickPad::Strobe, QuickPad::Pulse, QuickPad::Lightning] {
                let (effect, _, _) = pad.parts();
                let there = show.layers.iter().any(|l| {
                    l.effect == effect
                        && l.group
                            .is_some_and(|g| show.layer_groups.iter().any(|f| f.id == g && f.name == QUICK_FOLDER))
                });
                if !there {
                    add_quick_pad(show, pad)?;
                }
            }
            for (action, key, label) in CLUB_KEYS {
                let free = !show.bindings.iter().any(|b| b.key.as_deref() == Some(key));
                if show.binding_for(action).is_none() && free && show.bindings.len() < MAX_BINDINGS {
                    show.add_pad(Some(key), label, action, KeyMode::Toggle);
                }
            }
        }
        Kind::Custom => {}
    }
    // Start on the first look, so there is something to see at once.
    let first = kind.looks().first().copied();
    if let Some(scene) = show
        .scenes
        .iter()
        .find(|s| Some(s.name.as_str()) == first)
        .map(|s| s.id)
    {
        show.recall_scene(scene);
    }
    Ok(())
}

fn add_looks(show: &mut Show) -> Result<(), String> {
    let missing = show
        .kind
        .looks()
        .iter()
        .filter(|look| !show.scenes.iter().any(|s| s.name == **look))
        .count();
    if show.scenes.len() + missing > MAX_SCENES {
        return Err(format!("a show can have at most {MAX_SCENES} scenes"));
    }
    show.add_looks();
    Ok(())
}

/// Checks a parameter value against the effect's declaration and returns
/// the value to store.
fn checked_param(effect: &str, param: &str, value: &ParamValue) -> Result<ParamValue, String> {
    let def = effects::find(effect).ok_or_else(|| format!("unknown effect {effect:?}"))?;
    let spec = def
        .info
        .params
        .iter()
        .find(|p| p.id == param)
        .ok_or_else(|| format!("{} has no setting called {param:?}", def.info.name))?;
    match (&spec.kind, value) {
        (ParamKind::Float { min, max, .. }, ParamValue::Number(v)) => {
            Ok(ParamValue::Number(finite(*v, spec.label)?.clamp(*min, *max)))
        }
        (ParamKind::Bool, ParamValue::Bool(v)) => Ok(ParamValue::Bool(*v)),
        (ParamKind::Color, ParamValue::Text(v)) => Rgb::from_hex(v)
            .map(|c| ParamValue::Text(c.to_hex()))
            .ok_or_else(|| format!("{v:?} is not a colour like #ff8800")),
        (ParamKind::Choice { options }, ParamValue::Text(v)) if options.contains(&v.as_str()) => {
            Ok(ParamValue::Text(v.clone()))
        }
        (ParamKind::Palette, ParamValue::Text(v)) if color::palettes().iter().any(|p| p.id == v) => {
            Ok(ParamValue::Text(v.clone()))
        }
        // A picture, stored tidied. The size is checked before it is unpacked.
        (ParamKind::Picture { .. }, ParamValue::Text(v)) => Picture::parse(v)
            .map(|picture| ParamValue::Text(picture.write()))
            .ok_or_else(|| format!("that is not a picture of at most {MAX_SIDE} by {MAX_SIDE} dots")),
        // A moving picture is named by its id. One that is not kept on
        // this computer is still a valid choice: a show can come from
        // another, and the effect plays its stand-in until the movie does.
        (ParamKind::Movie, ParamValue::Text(v)) if darkrgb_core::movie::id_ok(v) => Ok(ParamValue::Text(v.clone())),
        // Words: what was typed, without control characters, cut to length.
        (ParamKind::Words { max }, ParamValue::Text(v)) => Ok(ParamValue::Text(
            v.chars().filter(|c| !c.is_control()).take(*max).collect(),
        )),
        // A formula, kept as typed even while it cannot be read: the
        // pattern plays the last one that could.
        (ParamKind::Formula { max }, ParamValue::Text(v)) => Ok(ParamValue::Text(
            v.chars().filter(|c| !c.is_control()).take(*max).collect(),
        )),
        // The user's own colours, written out. Stored tidied.
        (ParamKind::Palette, ParamValue::Text(v)) => color::parse_custom(v)
            .map(|own| ParamValue::Text(color::write_custom(&own)))
            .ok_or_else(|| {
                format!(
                    "{v:?} is not a palette: pick one, or give 2 to {} colours",
                    color::MAX_STOPS
                )
            }),
        _ => Err(format!("{value:?} is not a valid value for {}", spec.label)),
    }
}

/// Applies a command to the show. On error the show is unchanged: the
/// work is done on a copy, which replaces the show only if all of it
/// succeeded.
pub fn apply(show: &mut Show, command: &Command) -> Result<(), String> {
    let mut next = show.clone();
    checked(&mut next, command)?;
    *show = next;
    Ok(())
}

fn checked(show: &mut Show, command: &Command) -> Result<(), String> {
    change(show, command)?;
    // Whatever was moved, added or pinned: folders stay together and
    // pinned ones on top.
    show.tidy_layers();
    // Checked here, after the fact, because many commands can add to
    // either count: adding, copying, moving between folders, pinning.
    let pinned = show
        .layers
        .iter()
        .filter(|l| {
            l.group
                .is_some_and(|g| show.layer_groups.iter().any(|x| x.id == g && x.pinned))
        })
        .count();
    if show.layers.len() - pinned > MAX_LAYERS {
        return Err(format!(
            "a show can have at most {MAX_LAYERS} effects outside pinned folders"
        ));
    }
    if pinned > MAX_PINNED {
        return Err(format!(
            "pinned folders can hold at most {MAX_PINNED} effects between them"
        ));
    }
    Ok(())
}

fn change(show: &mut Show, command: &Command) -> Result<(), String> {
    match command {
        Command::Connect {
            device,
            to: ConnectTo::Nothing,
        } => rewire(
            show,
            *device,
            DeviceKind::Virtual,
            "",
            darkrgb_core::layout::default_ddp_port(),
            0,
            None,
        )
        .map(|_| ()),

        Command::Connect {
            device,
            to:
                ConnectTo::Pixels {
                    protocol,
                    address,
                    port,
                    universe,
                },
        } => {
            let address = host(address)?;
            if *port == Some(0) {
                return Err("the port cannot be 0".into());
            }
            let kind = protocol.kind();
            let pixels = show.device(*device).ok_or("that light no longer exists")?.pixel_count;
            universes_fit(kind, *universe, pixels)?;
            rewire(
                show,
                *device,
                kind,
                &address,
                port.unwrap_or(protocol.port()),
                *universe,
                None,
            )
            .map(|_| ())
        }

        Command::Connect {
            to: ConnectTo::Wled { .. },
            ..
        }
        | Command::AddDevice { .. }
        | Command::ReadFromDevice { .. }
        | Command::ScanNetwork { .. }
        | Command::SetRemote { .. }
        | Command::ForgetDevice { .. }
        | Command::ForgetAllDevices => Err("that command needs the network".into()),
        Command::SetRun { .. } => Err("playing and stopping belong to the engine, not the show".into()),
        Command::SetTest { .. } => Err("test patterns belong to the engine, not the show".into()),
        Command::OpenLightPage { .. } => Err("a light's page opens in a window, not in the show".into()),
        Command::TimelinePlay { .. }
        | Command::TimelineStop
        | Command::TimelineSeek { .. }
        | Command::TimelineSync { .. }
        | Command::TimelineRecord { .. } => Err("that command needs the engine's clock".into()),
        Command::PlayTrack { .. }
        | Command::PlayerPause
        | Command::PlayerResume
        | Command::PlayerSeek { .. }
        | Command::PlayerSync { .. }
        | Command::PlayerEnded
        | Command::PlayerNext
        | Command::PlayerPrevious
        | Command::SetPlayer { .. }
        | Command::RemoveTrack { .. }
        | Command::MoveTrack { .. }
        | Command::SetTrackTempo { .. }
        | Command::LookUpTempo { .. }
        | Command::SetTempoKey { .. } => Err("the music player is the app's, not the show's".into()),
        Command::SetBeatFinder { .. } | Command::InstallBeatFinder => {
            Err("the beat finder belongs to this computer, not the show".into())
        }
        Command::CheckUpdate | Command::InstallUpdate | Command::SetUpdateCheck { .. } => {
            Err("updating is the app's business, not the show's".into())
        }
        Command::SetExtension { .. } => Err("extensions belong to this computer, not the show".into()),
        Command::ScreenFrame { .. } | Command::ScreenStop => {
            Err("the screen is shared with the engine, not the show".into())
        }

        Command::SetTimeline {
            length,
            bpm,
            offset,
            repeat,
        } => {
            let length = length.map(|v| finite(v, "The length")).transpose()?;
            let bpm = bpm.map(|v| finite(v, "The tempo")).transpose()?;
            let offset = offset.map(|v| finite(v, "The first beat")).transpose()?;
            if length.is_some_and(|l| !(1.0..=MAX_LENGTH).contains(&l)) {
                return Err("a timeline is between a second and six hours long".into());
            }
            // No tempo means no grid.
            if bpm.is_some_and(|b| b != 0.0 && !(20.0..=400.0).contains(&b)) {
                return Err("the tempo should be between 20 and 400 beats a minute, or 0 for no grid".into());
            }
            let timeline = &mut show.timeline;
            if let Some(length) = length {
                timeline.length = length;
            }
            if let Some(bpm) = bpm {
                timeline.bpm = bpm;
            }
            if let Some(offset) = offset {
                timeline.offset = offset;
            }
            if let Some(repeat) = repeat {
                timeline.repeat = *repeat;
            }
            // Shortening the timeline brings what stuck out back inside.
            timeline.repair();
            Ok(())
        }

        Command::AddClip { start, length, what } => {
            if show.timeline.clips.len() >= MAX_CLIPS {
                return Err(format!("a timeline holds at most {MAX_CLIPS} clips"));
            }
            let (start, length) = checked_clip(show, *start, *length, *what)?;
            let id = show.alloc_id();
            show.timeline.clips.push(Clip {
                id,
                start,
                length,
                what: *what,
            });
            Ok(())
        }

        Command::UpdateClips { clips } => {
            if clips.is_empty() || clips.len() > MAX_CLIPS {
                return Err("no clips to change".into());
            }
            let mut next = show.timeline.clips.clone();
            for change in clips {
                let Some(clip) = next.iter_mut().find(|c| c.id == change.id) else {
                    return Err("one of those clips is no longer there".into());
                };
                let (start, length) = checked_clip(
                    show,
                    change.start.unwrap_or(clip.start),
                    change.length.unwrap_or(clip.length),
                    clip.what,
                )?;
                (clip.start, clip.length) = (start, length);
            }
            show.timeline.clips = next;
            Ok(())
        }

        Command::RemoveClips { ids } => {
            let before = show.timeline.clips.len();
            show.timeline.clips.retain(|c| !ids.contains(&c.id));
            if show.timeline.clips.len() == before {
                return Err("those clips are no longer there".into());
            }
            Ok(())
        }

        Command::ClearTimeline => {
            show.timeline.clips.clear();
            Ok(())
        }

        Command::RemoveSong => {
            show.timeline.song = None;
            Ok(())
        }
        Command::RemoveMovie { .. }
        | Command::NewSong
        | Command::LockTempo { .. }
        | Command::PinEffect { .. }
        | Command::HideEffect { .. }
        | Command::AddOpenRgb { .. }
        | Command::Trigger { .. }
        | Command::Perform { .. }
        | Command::Tap
        | Command::Hit
        | Command::AutoTempo
        | Command::TempoScale { .. }
        | Command::Nudge { .. }
        | Command::Downbeat
        | Command::NewShow { .. }
        | Command::OpenShow { .. }
        | Command::DuplicateShow { .. }
        | Command::DeleteShow { .. }
        | Command::RenameShowFile { .. }
        | Command::MidiLearn { .. }
        | Command::Undo
        | Command::Redo
        | Command::SavePattern { .. }
        | Command::SaveLook { .. }
        | Command::UsePattern { .. }
        | Command::RenamePattern { .. }
        | Command::DeletePattern { .. }
        | Command::SavePalette { .. }
        | Command::DeletePalette { .. }
        | Command::RefreshLibrary
        | Command::ExportShow => Err("that command needs the running app".into()),

        Command::SetDemo { enabled } => {
            if *enabled && show.devices.len() + 3 > MAX_DEVICES {
                return Err(format!("a show can have at most {MAX_DEVICES} devices"));
            }
            show.set_demo(*enabled);
            Ok(())
        }

        Command::Begin { kind, demo } => {
            if *demo {
                if !show.has_demo() && show.devices.len() + 3 > MAX_DEVICES {
                    return Err(format!("a show can have at most {MAX_DEVICES} devices"));
                }
                show.set_demo(true);
            }
            set_up(show, *kind)
        }

        Command::AddLooks => add_looks(show),

        Command::AddVirtual {
            name: light_name,
            shape,
        } => {
            let light_name = name(light_name, "The name")?;
            if show.devices.len() >= MAX_DEVICES {
                return Err(format!("a show can have at most {MAX_DEVICES} devices"));
            }
            let shape = match *shape {
                VirtualShape::Strip { count } if (1..=MAX_PIXELS).contains(&count) => {
                    Shape::Strip { count, reverse: false }
                }
                VirtualShape::Strip { .. } => return Err(format!("a strip needs between 1 and {MAX_PIXELS} LEDs")),
                VirtualShape::Matrix { cols, rows }
                    if cols >= 2 && rows >= 2 && cols.checked_mul(rows).is_some_and(|n| n <= MAX_PIXELS) =>
                {
                    Shape::Matrix {
                        cols,
                        rows,
                        serpentine: false,
                    }
                }
                VirtualShape::Matrix { .. } => {
                    return Err(format!(
                        "a matrix needs at least 2 by 2 LEDs and at most {MAX_PIXELS} in total"
                    ));
                }
            };
            show.add_virtual(&light_name, &shape, false);
            Ok(())
        }

        Command::AddPixels {
            name: light_name,
            protocol,
            address,
            port,
            universe,
            shape,
        } => {
            let light_name = name(light_name, "The name")?;
            let address = host(address)?;
            if show.devices.len() >= MAX_DEVICES {
                return Err(format!("a show can have at most {MAX_DEVICES} devices"));
            }
            if *port == Some(0) {
                return Err("the port cannot be 0".into());
            }
            let (pixels, matrix) = shape_size(shape)?;
            let kind = protocol.kind();
            universes_fit(kind, *universe, pixels)?;
            let port = port.unwrap_or(protocol.port());
            if show
                .devices
                .iter()
                .any(|d| d.kind == kind && d.address == address && d.port == port && d.universe == *universe)
            {
                return Err(format!("{address} universe {universe} is already in the show"));
            }
            show.add_device(
                Device::dmx(kind, &light_name, &address, port, pixels, *universe),
                matrix,
            );
            Ok(())
        }

        Command::AddSerial {
            name: light_name,
            port,
            baud: speed,
            shape,
        } => {
            let light_name = name(light_name, "The name")?;
            let port = port_name(port)?;
            let speed = baud(speed.unwrap_or(darkrgb_core::layout::DEFAULT_BAUD))?;
            if show.devices.len() >= MAX_DEVICES {
                return Err(format!("a show can have at most {MAX_DEVICES} devices"));
            }
            let (pixels, matrix) = shape_size(shape)?;
            if show
                .devices
                .iter()
                .any(|d| d.kind == DeviceKind::Serial && d.address == port)
            {
                return Err(format!("{port} is already in the show"));
            }
            show.add_device(Device::serial(&light_name, &port, pixels, speed), matrix);
            Ok(())
        }

        Command::RemoveDevice { id } => {
            if show.device(*id).is_none() {
                return Err("that device no longer exists".into());
            }
            show.remove_device(*id);
            Ok(())
        }

        Command::UpdateDevice {
            id,
            name: new_name,
            enabled,
            gamma,
            brightness,
            address,
            universe,
            order,
            max_milliamps,
            delay_ms,
            dither,
            baud: speed,
        } => {
            // Validate everything before changing anything.
            let new_name = new_name.as_deref().map(|n| name(n, "The name")).transpose()?;
            let gamma = gamma.map(|g| finite(g, "Gamma")).transpose()?;
            let brightness = brightness.map(|b| finite(b, "Brightness")).transpose()?;
            let speed = speed.map(baud).transpose()?;
            let serial = show.device(*id).is_some_and(|d| d.kind == DeviceKind::Serial);
            let address = match address.as_deref() {
                Some(a) if serial => Some(port_name(a)?),
                Some(a) => Some(host(a)?),
                None => None,
            };
            if let Some(a) = &address
                && serial
                && show
                    .devices
                    .iter()
                    .any(|d| d.id != *id && d.kind == DeviceKind::Serial && d.address == *a)
            {
                return Err(format!("{a} is already in the show"));
            }
            let device = show
                .devices
                .iter_mut()
                .find(|d| d.id == *id)
                .ok_or("that device no longer exists")?;
            let pixel_controller = PixelProtocol::of(device.kind).is_some();
            if universe.is_some() && !pixel_controller {
                return Err("only sACN and Art-Net devices have a universe to change".into());
            }
            if address.is_some() && !pixel_controller && !serial {
                return Err("only sACN, Art-Net and serial devices have an address to change here".into());
            }
            if order.is_some() && !pixel_controller && !serial {
                return Err(
                    "only sACN, Art-Net and serial devices have a colour order to set here: WLED has its own".into(),
                );
            }
            if speed.is_some() && !serial {
                return Err("only serial strips have a speed".into());
            }
            if let Some(b) = speed {
                device.baud = b;
            }
            if let Some(u) = universe {
                universes_fit(device.kind, *u, device.pixel_count)?;
                device.universe = *u;
            }
            if let Some(a) = address {
                device.address = a;
            }
            if let Some(o) = order {
                device.order = *o;
            }
            if let Some(m) = max_milliamps {
                device.max_milliamps = (*m).min(MAX_MILLIAMPS);
            }
            if let Some(d) = delay_ms {
                device.delay_ms = (*d).min(MAX_DEVICE_DELAY_MS);
            }
            if let Some(d) = dither {
                device.dither = *d;
            }
            let mut renamed = None;
            if let Some(n) = new_name {
                renamed = Some((std::mem::replace(&mut device.name, n.clone()), n));
            }
            if let Some(e) = enabled {
                device.enabled = *e;
            }
            if let Some(g) = gamma {
                device.gamma = g.clamp(1.0, 4.0);
            }
            if let Some(b) = brightness {
                device.brightness = b.clamp(0.0, 1.0);
            }
            // A fixture that still carries its device's old name follows
            // the rename, so the lists that name fixtures stay in step.
            if let Some((old, new)) = renamed {
                for fixture in show.fixtures.iter_mut().filter(|f| f.device == *id && f.name == old) {
                    fixture.name = new.clone();
                }
            }
            Ok(())
        }

        Command::UpdateFixture {
            id,
            name: new_name,
            x,
            y,
            width,
            height,
            rotation,
            reverse,
        } => {
            let new_name = new_name.as_deref().map(|n| name(n, "The name")).transpose()?;
            let x = x.map(|v| finite(v, "Position")).transpose()?;
            let y = y.map(|v| finite(v, "Position")).transpose()?;
            let width = width.map(|v| finite(v, "Width")).transpose()?;
            let height = height.map(|v| finite(v, "Height")).transpose()?;
            let rotation = rotation.map(|v| finite(v, "Rotation")).transpose()?;
            let fixture = show.fixture_mut(*id).ok_or("that fixture no longer exists")?;
            if let Some(n) = new_name {
                fixture.name = n;
            }
            if let Some(v) = x {
                fixture.x = v.clamp(-1000.0, 1000.0);
            }
            if let Some(v) = y {
                fixture.y = v.clamp(-1000.0, 1000.0);
            }
            if let Some(v) = width {
                fixture.width = v.clamp(0.01, 100.0);
            }
            if let Some(v) = height {
                // A straight strip has no height; keep its box flat.
                fixture.height = match fixture.shape {
                    Shape::Strip { .. } if !fixture.bent() => 0.0,
                    _ => v.clamp(0.01, 100.0),
                };
            }
            if let Some(v) = rotation {
                fixture.rotation = v.rem_euclid(360.0);
            }
            if let (Some(r), Shape::Strip { reverse, .. }) = (reverse, &mut fixture.shape) {
                *reverse = *r;
            }
            Ok(())
        }

        Command::SetPath {
            fixture,
            points,
            closed,
        } => {
            if points.len() == 1 || points.len() > MAX_PATH_POINTS {
                return Err(format!("a shape needs between 2 and {MAX_PATH_POINTS} corners"));
            }
            if points.iter().flatten().any(|v| !v.is_finite()) {
                return Err("a corner of that shape is not a place".into());
            }
            let fixture = show.fixture_mut(*fixture).ok_or("that light no longer exists")?;
            if !matches!(fixture.shape, Shape::Strip { .. }) {
                return Err("only a strip can be bent into a shape".into());
            }
            let points: Vec<[f32; 2]> = points
                .iter()
                .map(|p| [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)])
                .collect();
            if !points.is_empty() && points.iter().all(|p| *p == points[0]) {
                return Err("the corners of a shape cannot all be in one place".into());
            }
            let was_bent = fixture.bent();
            fixture.closed = *closed && points.len() >= 3;
            fixture.path = points;
            // A straight strip's box is flat. Bent, it gets a box as high
            // as it is wide to begin with; straight again, a flat one.
            if fixture.bent() && !was_bent {
                fixture.height = fixture.width;
            } else if !fixture.bent() {
                fixture.height = 0.0;
            }
            Ok(())
        }

        Command::AddLayer { effect, group, targets } => {
            if effects::find(effect).is_none() {
                return Err(format!("unknown effect {effect:?}"));
            }
            if let Some(group) = group
                && !show.layer_groups.iter().any(|g| g.id == *group)
            {
                return Err("that folder no longer exists".into());
            }
            if let Some(targets) = targets {
                let known = |id: &u32| {
                    show.fixtures.iter().any(|f| f.id == *id) || show.light_groups.iter().any(|g| g.id == *id)
                };
                if targets.len() > 1024 || !targets.iter().all(known) {
                    return Err("those lights are not all in the show".into());
                }
            }
            let id = show.add_layer_in(effect, *group);
            if let Some(targets) = targets
                && let Some(layer) = show.layer_mut(id)
            {
                layer.targets = targets.clone();
            }
            Ok(())
        }

        Command::Insert { layers, group, scene } => {
            if layers.is_empty() {
                return Err("there is nothing in that pattern".into());
            }
            if let Some(group) = group
                && !show.layer_groups.iter().any(|g| g.id == *group)
            {
                return Err("that folder no longer exists".into());
            }
            // Whatever the file said, only what a command could have made
            // gets in: known effects, settings in range, no lights named.
            let mut made = Vec::new();
            for template in layers {
                let Some(def) = effects::find(&template.effect) else {
                    return Err(format!(
                        "that pattern uses an effect this version does not have ({})",
                        template.effect
                    ));
                };
                let mut layer = template.clone();
                layer.id = show.alloc_id();
                layer.targets.clear();
                layer.group = None;
                layer.name = layer.name.and_then(|n| name(&n, "The name").ok());
                layer.opacity = if layer.opacity.is_finite() {
                    layer.opacity.clamp(0.0, 1.0)
                } else {
                    1.0
                };
                layer.sound = Sound {
                    gain: if layer.sound.gain.is_finite() {
                        layer.sound.gain.clamp(0.25, 4.0)
                    } else {
                        1.0
                    },
                    pulse: if layer.sound.pulse.is_finite() {
                        layer.sound.pulse.clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                    band: match layer.sound.band {
                        Band::Range { low, high } if low >= high || high as usize > darkrgb_core::BANDS => Band::All,
                        band => band,
                    },
                    ..layer.sound
                };
                layer.params = template
                    .params
                    .iter()
                    .filter_map(|(id, value)| Some((id.clone(), checked_param(def.info.id, id, value).ok()?)))
                    .collect();
                mend_links(&mut layer);
                made.push(layer);
            }
            match scene {
                Some(scene_name) => {
                    if show.scenes.len() >= MAX_SCENES {
                        return Err(format!("a show can have at most {MAX_SCENES} scenes"));
                    }
                    // A scene's name is how it is known, so it must be its own.
                    let wanted = name(scene_name, "The scene name")?;
                    let mut unique = wanted.clone();
                    let mut n = 2;
                    while show.scenes.iter().any(|s| s.name == unique) {
                        unique = format!("{wanted} {n}");
                        n += 1;
                    }
                    let id = show.push_scene(&unique, made, Vec::new());
                    show.recall_scene(id);
                }
                None => {
                    for layer in made {
                        let id = show.add_layer_in(&layer.effect, *group);
                        let slot = show.layer_mut(id).expect("just added");
                        *slot = Layer {
                            id,
                            group: slot.group,
                            ..layer
                        };
                    }
                }
            }
            Ok(())
        }

        Command::RemoveLayer { id } => {
            let before = show.layers.len();
            show.layers.retain(|l| l.id != *id);
            if show.layers.len() == before {
                return Err("that layer no longer exists".into());
            }
            show.prune_bindings();
            Ok(())
        }

        Command::UpdateLayer {
            id,
            effect,
            opacity,
            blend,
            enabled,
            targets,
            each,
            chain,
            only,
            angle,
            spin,
            turns,
            mirror,
            repeat,
            kaleido,
            spread,
            hue,
            blocks,
            slide,
            blur,
        } => {
            let angle = angle.map(|a| finite(a, "The angle")).transpose()?;
            let spin = spin.map(|s| finite(s, "The spin")).transpose()?;
            let spread = spread.map(|s| finite(s, "The spread")).transpose()?;
            let hue = hue.map(|h| finite(h, "The hue")).transpose()?;
            let slide = slide.map(|s| finite(s, "The slide")).transpose()?;
            let blur = blur.map(|b| finite(b, "The blur")).transpose()?;
            if blocks.is_some_and(|b| b > 64) {
                return Err("a pattern can be made of at most 64 blocks".into());
            }
            if repeat.is_some_and(|r| !(1..=8).contains(&r)) {
                return Err("a pattern can be repeated up to 8 times".into());
            }
            if kaleido.is_some_and(|k| k == 1 || k > 12) {
                return Err("a kaleidoscope has between 2 and 12 wedges, or none".into());
            }
            if let Some(effect) = effect
                && effects::find(effect).is_none()
            {
                return Err(format!("unknown effect {effect:?}"));
            }
            let opacity = opacity.map(|o| finite(o, "Opacity")).transpose()?;
            // A target is a light or a group of lights.
            if let Some(targets) = targets
                && targets
                    .iter()
                    .any(|t| !show.fixtures.iter().any(|f| f.id == *t) && !show.light_groups.iter().any(|g| g.id == *t))
            {
                return Err("one of those lights no longer exists".into());
            }
            let layer = show.layer_mut(*id).ok_or("that layer no longer exists")?;
            if let Some(effect) = effect
                && *effect != layer.effect
            {
                // Settings belong to the old effect, and so do the links to
                // them. A link to the strength carries over.
                layer.effect = effect.clone();
                layer.params.clear();
                layer
                    .links
                    .retain(|l| [LINK_STRENGTH, LINK_ANGLE, LINK_HUE].contains(&l.param.as_str()));
            }
            if let Some(o) = opacity {
                layer.opacity = o.clamp(0.0, 1.0);
            }
            if let Some(b) = blend {
                layer.blend = *b;
            }
            if let Some(e) = enabled {
                layer.enabled = *e;
            }
            if let Some(t) = targets {
                let mut t = t.clone();
                t.sort_unstable();
                t.dedup();
                layer.targets = t;
            }
            if let Some(e) = each {
                layer.each = *e;
            }
            if let Some(c) = chain {
                layer.chain = *c;
            }
            if let Some(o) = only {
                layer.only = *o;
            }
            if let Some(a) = angle {
                layer.angle = a.rem_euclid(360.0);
            }
            if let Some(s) = spin {
                layer.spin = s.clamp(-MAX_SPIN, MAX_SPIN);
            }
            if let Some(t) = turns {
                layer.turns = *t;
            }
            if let Some(m) = mirror {
                layer.mirror = *m;
            }
            if let Some(r) = repeat {
                layer.repeat = *r;
            }
            if let Some(k) = kaleido {
                layer.kaleido = *k;
            }
            if let Some(s) = spread {
                layer.spread = s.clamp(0.0, 1.0);
            }
            if let Some(h) = hue {
                layer.hue = h.rem_euclid(360.0);
            }
            if let Some(b) = blocks {
                // One block is no blocks at all.
                layer.blocks = if *b < 2 { 0 } else { *b };
            }
            if let Some(s) = slide {
                layer.slide = s.rem_euclid(1.0);
            }
            if let Some(b) = blur {
                layer.blur = b.clamp(0.0, 1.0);
            }
            Ok(())
        }

        Command::RenameLayer { id, name: label } => {
            // Empty means "use the effect's name again".
            let label = if label.trim().is_empty() {
                None
            } else {
                Some(name(label, "The name")?)
            };
            show.layer_mut(*id).ok_or("that layer no longer exists")?.name = label;
            Ok(())
        }

        Command::DuplicateLayer { id } => {
            let at = show
                .layers
                .iter()
                .position(|l| l.id == *id)
                .ok_or("that layer no longer exists")?;
            let mut copy = show.layers[at].clone();
            copy.id = show.alloc_id();
            show.layers.insert(at + 1, copy);
            Ok(())
        }

        Command::SetSound {
            layer,
            band,
            gain,
            pulse,
            manual,
        } => {
            let gain = gain.map(|g| finite(g, "Sensitivity")).transpose()?;
            let pulse = pulse.map(|p| finite(p, "Brightness follows sound")).transpose()?;
            let band = match band {
                Some(Band::Range { low, high }) => {
                    let (low, high) = (finite(*low, "The range")?, finite(*high, "The range")?);
                    let (low, high) = (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0));
                    Some(Band::Range {
                        low: low.min(high),
                        high: low.max(high),
                    })
                }
                other => *other,
            };
            let sound = &mut show.layer_mut(*layer).ok_or("that layer no longer exists")?.sound;
            if let Some(b) = band {
                sound.band = b;
            }
            if let Some(g) = gain {
                sound.gain = g.clamp(0.25, 4.0);
            }
            if let Some(p) = pulse {
                sound.pulse = p.clamp(0.0, 1.0);
            }
            if let Some(m) = manual {
                sound.manual = *m;
            }
            Ok(())
        }

        Command::ArrangeLayers { order } => {
            // The list must name exactly the layers there are; otherwise it
            // was made from a stack that has since changed.
            let mut wanted: Vec<u32> = order.iter().map(|p| p.id).collect();
            let mut have: Vec<u32> = show.layers.iter().map(|l| l.id).collect();
            wanted.sort_unstable();
            have.sort_unstable();
            if wanted != have {
                return Err("the effects changed in the meantime; try again".into());
            }
            if order
                .iter()
                .filter_map(|p| p.group)
                .any(|g| !show.layer_groups.iter().any(|x| x.id == g))
            {
                return Err("that folder no longer exists".into());
            }
            let mut layers = std::mem::take(&mut show.layers);
            for place in order {
                let at = layers.iter().position(|l| l.id == place.id).expect("checked above");
                let mut layer = layers.remove(at);
                layer.group = place.group;
                show.layers.push(layer);
            }
            show.tidy_layers();
            Ok(())
        }

        Command::AddLayerGroup { name: folder, layer } => {
            let folder = name(folder, "The name")?;
            if show.layer_groups.len() >= MAX_GROUPS {
                return Err(format!("a show can have at most {MAX_GROUPS} folders"));
            }
            if let Some(layer) = layer
                && !show.layers.iter().any(|l| l.id == *layer)
            {
                return Err("that layer no longer exists".into());
            }
            let id = show.add_layer_group(&folder);
            if let Some(layer) = layer {
                show.layer_mut(*layer).expect("checked above").group = Some(id);
                show.tidy_layers();
            }
            Ok(())
        }

        Command::UpdateLayerGroup {
            id,
            name: new_name,
            enabled,
            opacity,
            pinned,
        } => {
            let new_name = new_name.as_deref().map(|n| name(n, "The name")).transpose()?;
            let opacity = opacity.map(|o| finite(o, "Strength")).transpose()?;
            let folder = show
                .layer_groups
                .iter_mut()
                .find(|g| g.id == *id)
                .ok_or("that folder no longer exists")?;
            if let Some(n) = new_name {
                folder.name = n;
            }
            if let Some(e) = enabled {
                folder.enabled = *e;
            }
            if let Some(o) = opacity {
                folder.opacity = o.clamp(0.0, 1.0);
            }
            if let Some(p) = pinned {
                folder.pinned = *p;
            }
            Ok(())
        }

        Command::RemoveLayerGroup { id, keep_layers } => {
            if !show.layer_groups.iter().any(|g| g.id == *id) {
                return Err("that folder no longer exists".into());
            }
            show.remove_layer_group(*id, *keep_layers);
            Ok(())
        }

        Command::AddLightGroup { name: group, fixtures } => {
            let group = name(group, "The name")?;
            if show.light_groups.len() >= MAX_GROUPS {
                return Err(format!("a show can have at most {MAX_GROUPS} groups of lights"));
            }
            if fixtures.iter().any(|id| !show.fixtures.iter().any(|f| f.id == *id)) {
                return Err("one of those lights no longer exists".into());
            }
            let id = show.add_light_group(&group);
            for fixture in show.fixtures.iter_mut().filter(|f| fixtures.contains(&f.id)) {
                fixture.group = Some(id);
            }
            Ok(())
        }

        Command::UpdateLightGroup {
            id,
            name: new_name,
            enabled,
            brightness,
        } => {
            let new_name = new_name.as_deref().map(|n| name(n, "The name")).transpose()?;
            let brightness = brightness.map(|b| finite(b, "Brightness")).transpose()?;
            let group = show
                .light_groups
                .iter_mut()
                .find(|g| g.id == *id)
                .ok_or("that group no longer exists")?;
            if let Some(n) = new_name {
                group.name = n;
            }
            if let Some(e) = enabled {
                group.enabled = *e;
            }
            if let Some(b) = brightness {
                group.brightness = b.clamp(0.0, 1.0);
            }
            Ok(())
        }

        Command::RemoveLightGroup { id } => {
            if !show.light_groups.iter().any(|g| g.id == *id) {
                return Err("that group no longer exists".into());
            }
            show.remove_light_group(*id);
            Ok(())
        }

        Command::GroupLights { fixtures, group } => {
            if let Some(group) = group
                && !show.light_groups.iter().any(|g| g.id == *group)
            {
                return Err("that group no longer exists".into());
            }
            if fixtures.iter().any(|id| !show.fixtures.iter().any(|f| f.id == *id)) {
                return Err("one of those lights no longer exists".into());
            }
            for fixture in show.fixtures.iter_mut().filter(|f| fixtures.contains(&f.id)) {
                fixture.group = *group;
            }
            Ok(())
        }

        Command::Bind {
            key,
            label,
            action,
            mode,
        } => {
            if let Some(key) = key
                && !valid_key(key)
            {
                return Err("that key cannot be used; pick a letter, a number, space or punctuation".into());
            }
            let exists = match *action {
                Action::Scene { id } => show.scenes.iter().any(|s| s.id == id),
                Action::Layer { id } => show.layers.iter().any(|l| l.id == id),
                Action::LayerGroup { id } => show.layer_groups.iter().any(|g| g.id == id),
                Action::LightGroup { id } => show.light_groups.iter().any(|g| g.id == id),
                Action::NextOfKind { id } => show.scene_kinds.iter().any(|k| k.id == id),
                Action::Colours { id } => show.live.swatches.iter().any(|s| s.id == id),
                Action::Stop
                | Action::Output
                | Action::TapTempo
                | Action::Hit
                | Action::NextScene
                | Action::PrevScene
                | Action::NextOf { .. }
                | Action::Pause
                | Action::Downbeat => true,
            };
            if !exists {
                return Err("the thing that pad was for no longer exists".into());
            }
            // Changing the pad a thing already has does not add to the count.
            let has_pad = show.bindings.iter().any(|b| b.action == *action);
            if !has_pad && show.bindings.len() >= MAX_BINDINGS {
                return Err(format!("a show can have at most {MAX_BINDINGS} pads"));
            }
            // What is printed on the key: a character or two, never markup.
            let label: String = label.trim().chars().filter(|c| !c.is_control()).take(8).collect();
            show.add_pad(key.as_deref(), &label, *action, *mode);
            Ok(())
        }

        Command::UpdateBinding { id, mode } => {
            let binding = show
                .bindings
                .iter_mut()
                .find(|b| b.id == *id)
                .ok_or("that key is no longer set up")?;
            binding.mode = binding.action.allowed(*mode);
            Ok(())
        }

        Command::ClearKey { id } => {
            let binding = show
                .bindings
                .iter_mut()
                .find(|b| b.id == *id)
                .ok_or("that pad no longer exists")?;
            binding.key = None;
            binding.label.clear();
            Ok(())
        }

        Command::ArrangePads { order } => {
            let mut wanted = order.clone();
            let mut have: Vec<u32> = show.bindings.iter().map(|b| b.id).collect();
            wanted.sort_unstable();
            have.sort_unstable();
            if wanted != have {
                return Err("the pads changed in the meantime; try again".into());
            }
            let mut pads = std::mem::take(&mut show.bindings);
            for id in order {
                let at = pads.iter().position(|b| b.id == *id).expect("checked above");
                show.bindings.push(pads.remove(at));
            }
            Ok(())
        }

        Command::AddQuickPad { kind } => add_quick_pad(show, *kind),

        Command::Unbind { id } => {
            let before = show.bindings.len();
            show.bindings.retain(|b| b.id != *id);
            if show.bindings.len() == before {
                return Err("that key is no longer set up".into());
            }
            // A colour pad takes its swatch with it.
            show.prune_bindings();
            Ok(())
        }

        Command::SetLive {
            launch,
            fade,
            speed,
            auto,
            every_bars,
            shuffle,
            on_drops,
            midi_clock,
            next,
            number_keys,
            transition,
        } => {
            let fade = fade.map(|f| finite(f, "The fade time")).transpose()?;
            let speed = speed.map(|s| finite(s, "The speed")).transpose()?;
            if let Some(l) = launch {
                show.live.launch = *l;
            }
            if let Some(f) = fade {
                show.live.fade = f.clamp(0.0, 10.0);
            }
            if let Some(s) = speed {
                show.live.speed = s.clamp(0.25, 4.0);
            }
            if let Some(on) = auto {
                show.live.auto.enabled = *on;
            }
            if let Some(bars) = every_bars {
                show.live.auto.every_bars = (*bars).clamp(1, 64);
            }
            if let Some(on) = shuffle {
                show.live.auto.shuffle = *on;
            }
            if let Some(on) = on_drops {
                show.live.auto.on_drops = *on;
            }
            if let Some(on) = midi_clock {
                show.live.midi_clock = *on;
            }
            if let Some(way) = next {
                show.live.next = *way;
            }
            if let Some(keys) = number_keys {
                show.live.number_keys = *keys;
            }
            if let Some(kind) = transition {
                show.live.transition = *kind;
            }
            Ok(())
        }

        Command::SetSceneAuto { id, auto } => {
            show.scenes
                .iter_mut()
                .find(|s| s.id == *id)
                .ok_or("that scene no longer exists")?
                .auto = *auto;
            Ok(())
        }

        Command::SetSceneMood { id, mood } => {
            show.scenes
                .iter_mut()
                .find(|s| s.id == *id)
                .ok_or("that scene no longer exists")?
                .mood = *mood;
            Ok(())
        }

        Command::SetIdle { scene, after } => {
            let after = after.map(|a| finite(a, "The wait")).transpose()?;
            if let Some(id) = scene
                && !show.scenes.iter().any(|s| s.id == *id)
            {
                return Err("that scene no longer exists".into());
            }
            show.live.idle.scene = *scene;
            if let Some(after) = after {
                show.live.idle.after = after.clamp(3.0, 600.0);
            }
            Ok(())
        }

        Command::SetOutput { frame_rate } => {
            if let Some(rate) = frame_rate {
                if !FRAME_RATES.contains(rate) {
                    return Err(format!("the frame rate can be one of {FRAME_RATES:?}"));
                }
                show.output.frame_rate = *rate;
            }
            Ok(())
        }

        Command::SetFlash { limit, strict, decided } => {
            let limit = limit.map(|l| finite(l, "The flash limit")).transpose()?;
            if let Some(limit) = limit {
                // Zero is off. Anything else is a whole number of flashes.
                show.flash.limit = if limit < 1.0 { 0.0 } else { limit.round().min(30.0) };
            }
            if let Some(strict) = strict {
                show.flash.strict = *strict;
            }
            // Touching the setting is a choice, unless the command says otherwise.
            show.flash.decided = decided.unwrap_or(true);
            Ok(())
        }

        Command::RenameScene { id, name: scene_name } => {
            let scene_name = name(scene_name, "The scene name")?;
            if show.scenes.iter().any(|s| s.name == scene_name && s.id != *id) {
                return Err(format!("there is already a scene called {scene_name}"));
            }
            show.scenes
                .iter_mut()
                .find(|s| s.id == *id)
                .ok_or("that scene no longer exists")?
                .name = scene_name;
            Ok(())
        }

        Command::SetParam { layer, param, value } => {
            let effect = show
                .layers
                .iter()
                .find(|l| l.id == *layer)
                .ok_or("that layer no longer exists")?
                .effect
                .clone();
            let value = checked_param(&effect, param, value)?;
            show.layer_mut(*layer)
                .expect("checked above")
                .params
                .insert(param.clone(), value);
            Ok(())
        }

        Command::ResetParams { layer } => {
            let layer = show.layer_mut(*layer).ok_or("that layer no longer exists")?;
            layer.params.clear();
            layer.links.clear();
            Ok(())
        }

        Command::SetLink {
            layer,
            param,
            source,
            amount,
            smooth,
        } => {
            let amount = finite(*amount, "The amount")?.clamp(-1.0, 1.0);
            let smooth = smooth.map(|s| finite(s, "The smoothing")).transpose()?;
            let length = |beats: f32| Ok::<f32, String>(finite(beats, "The length of the wave")?.clamp(0.25, 64.0));
            let source = match *source {
                Source::Wave { beats } => Source::Wave { beats: length(beats)? },
                Source::Ramp { beats } => Source::Ramp { beats: length(beats)? },
                Source::Square { beats } => Source::Square { beats: length(beats)? },
                Source::Random { beats } => Source::Random { beats: length(beats)? },
                Source::Fader { n } if !(1..=FADERS as u8).contains(&n) => {
                    return Err(format!("there are {FADERS} faders"));
                }
                other => other,
            };
            let layer = show.layer_mut(*layer).ok_or("that layer no longer exists")?;
            if !linkable(&layer.effect, param) {
                return Err("that setting cannot follow anything".into());
            }
            match layer.links.iter_mut().find(|l| l.param == *param) {
                Some(link) => {
                    link.source = source;
                    link.amount = amount;
                    if let Some(smooth) = smooth {
                        link.smooth = smooth.clamp(0.0, 1.0);
                    }
                }
                None => {
                    if layer.links.len() >= MAX_LINKS {
                        return Err(format!(
                            "an effect can have at most {MAX_LINKS} settings that follow something"
                        ));
                    }
                    layer.links.push(Link {
                        param: param.clone(),
                        source,
                        amount,
                        smooth: smooth.unwrap_or(0.0).clamp(0.0, 1.0),
                    });
                }
            }
            Ok(())
        }

        Command::RemoveLink { layer, param } => {
            let layer = show.layer_mut(*layer).ok_or("that layer no longer exists")?;
            layer.links.retain(|l| l.param != *param);
            Ok(())
        }

        Command::AddColourPad { name: pad_name, value } => {
            let pad_name = name(pad_name, "The name")?;
            let value = if color::palettes().iter().any(|p| p.id == value) {
                value.clone()
            } else {
                color::parse_custom(value)
                    .map(|own| color::write_custom(&own))
                    .ok_or("those are not colours: pick a palette, or give 2 to 8 colours")?
            };
            if show.bindings.len() >= MAX_BINDINGS {
                return Err(format!("a show can have at most {MAX_BINDINGS} pads"));
            }
            if show.live.swatches.iter().any(|s| s.value == value) {
                return Err("there is a pad for those colours already".into());
            }
            let id = show.alloc_id();
            show.live.swatches.push(Swatch {
                id,
                name: pad_name,
                value,
            });
            show.add_pad(None, "", Action::Colours { id }, KeyMode::Toggle);
            Ok(())
        }

        Command::SetPadMidi { id, midi } => {
            if let Some(note) = midi
                && (note.channel > 15 || note.note > 127)
            {
                return Err("that is not a MIDI note".into());
            }
            if !show.bindings.iter().any(|b| b.id == *id) {
                return Err("that pad is no longer set up".into());
            }
            let page = show.bindings.iter().find(|b| b.id == *id).map_or(0, |b| b.page);
            for binding in &mut show.bindings {
                if binding.id == *id {
                    binding.midi = *midi;
                } else if midi.is_some() && binding.midi == *midi && binding.shares_a_page_with(page) {
                    binding.midi = None;
                }
            }
            Ok(())
        }

        Command::SetPadSection { id, section } => {
            // What was typed, tidied: no control characters, no more
            // than fits on a heading.
            let section: String = section
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_SECTION_NAME)
                .collect();
            show.bindings
                .iter_mut()
                .find(|b| b.id == *id)
                .ok_or("that pad is no longer set up")?
                .section = section.trim().to_string();
            Ok(())
        }

        Command::ArrangeLive { panels } => {
            let mut seen: Vec<String> = Vec::new();
            for panel in panels {
                if !LIVE_PANELS.contains(&panel.as_str()) {
                    return Err(format!("the Live view has no panel called {panel:?}"));
                }
                if !seen.contains(panel) {
                    seen.push(panel.clone());
                }
            }
            // The usual ones in the usual order are kept as "not arranged".
            let usual = seen
                .iter()
                .map(String::as_str)
                .eq(LIVE_PANELS[..DEFAULT_LIVE_PANELS].iter().copied());
            show.live.panels = if usual { Vec::new() } else { seen };
            Ok(())
        }

        Command::SetPadPage { id, page } => {
            if *page > PAGES {
                return Err(format!("there are {PAGES} pages of pads"));
            }
            let at = show
                .bindings
                .iter()
                .position(|b| b.id == *id)
                .ok_or("that pad is no longer set up")?;
            show.bindings[at].page = *page;
            // Where it now shares a page with a pad that has the same key
            // or note, the pad that moved gives its up.
            let (key, midi) = (show.bindings[at].key.clone(), show.bindings[at].midi);
            let taken = |other: &darkrgb_core::Binding| other.id != *id && other.shares_a_page_with(*page);
            if key.is_some() && show.bindings.iter().any(|b| taken(b) && b.key == key) {
                show.bindings[at].key = None;
                show.bindings[at].label.clear();
            }
            if midi.is_some() && show.bindings.iter().any(|b| taken(b) && b.midi == midi) {
                show.bindings[at].midi = None;
            }
            Ok(())
        }

        Command::SetSchedule { enabled, on, off } => {
            if on.is_some_and(|m| m >= 1440) || off.is_some_and(|m| m >= 1440) {
                return Err("that is not a time of day".into());
            }
            if let Some(enabled) = enabled {
                show.schedule.enabled = *enabled;
            }
            if let Some(on) = on {
                show.schedule.on = *on;
            }
            if let Some(off) = off {
                show.schedule.off = *off;
            }
            Ok(())
        }

        Command::SetPage { page } => {
            if !(1..=PAGES).contains(page) {
                return Err(format!("there are {PAGES} pages of pads"));
            }
            show.live.page = *page;
            Ok(())
        }

        Command::SetKnob { target, channel, cc } => {
            if *channel > 15 || *cc > 127 {
                return Err("that is not a MIDI controller number".into());
            }
            if let KnobTarget::Fader { n } = target
                && !(1..=FADERS as u8).contains(n)
            {
                return Err(format!("there are {FADERS} faders"));
            }
            // A knob moves one thing, and a thing has one knob.
            show.live
                .knobs
                .retain(|k| k.target != *target && (k.channel, k.cc) != (*channel, *cc));
            show.live.knobs.push(Knob {
                channel: *channel,
                cc: *cc,
                target: *target,
            });
            Ok(())
        }

        Command::RemoveKnob { target } => {
            show.live.knobs.retain(|k| k.target != *target);
            Ok(())
        }

        Command::SetFader { n, value } => {
            let value = finite(*value, "The fader")?.clamp(0.0, 1.0);
            let fader = show
                .live
                .faders
                .get_mut((*n as usize).wrapping_sub(1))
                .ok_or_else(|| format!("there are {FADERS} faders"))?;
            *fader = value;
            Ok(())
        }

        Command::SetMaster { brightness, limit } => {
            let brightness = brightness.map(|b| finite(b, "Brightness")).transpose()?;
            let limit = limit.map(|l| finite(l, "The brightness limit")).transpose()?;
            if let Some(b) = brightness {
                show.master.brightness = b.clamp(0.0, 1.0);
            }
            if let Some(l) = limit {
                // Never zero, or the lights could not be turned back up.
                show.master.limit = l.clamp(0.05, 1.0);
            }
            Ok(())
        }

        Command::SetAudio {
            source,
            sensitivity,
            delay_ms,
            dynamics,
            lead_ms,
        } => {
            let sensitivity = sensitivity.map(|s| finite(s, "Sensitivity")).transpose()?;
            let delay_ms = delay_ms.map(|d| finite(d, "The delay")).transpose()?;
            let dynamics = dynamics.map(|d| finite(d, "That setting")).transpose()?;
            let lead_ms = lead_ms.map(|d| finite(d, "The lead")).transpose()?;
            if let Some(l) = lead_ms {
                show.audio.lead_ms = l.clamp(0.0, 250.0);
            }
            if let Some(d) = delay_ms {
                show.audio.delay_ms = d.clamp(0.0, 1000.0);
            }
            if let Some(d) = dynamics {
                show.audio.dynamics = d.clamp(0.0, 1.0);
            }
            if let Some(source) = source {
                if source.is_empty() || source.len() > 512 || source.chars().any(char::is_control) {
                    return Err("that audio source is not valid".into());
                }
                show.audio.source = source.clone();
            }
            if let Some(s) = sensitivity {
                show.audio.sensitivity = s.clamp(0.25, 4.0);
            }
            Ok(())
        }

        Command::SaveScene { name: scene_name } => {
            let scene_name = name(scene_name, "The scene name")?;
            if show.scenes.len() >= MAX_SCENES {
                return Err(format!("a show can have at most {MAX_SCENES} scenes"));
            }
            // Saving under an existing name replaces that scene.
            let (layers, groups) = show.scene_part();
            if let Some(existing) = show.scenes.iter_mut().find(|s| s.name == scene_name) {
                existing.layers = layers;
                existing.groups = groups;
                show.prune_bindings();
            } else {
                show.save_scene(&scene_name);
            }
            Ok(())
        }

        Command::UpdateScene { id } => {
            let (layers, groups) = show.scene_part();
            let scene = show
                .scenes
                .iter_mut()
                .find(|s| s.id == *id)
                .ok_or("that scene no longer exists")?;
            scene.layers = layers;
            scene.groups = groups;
            show.prune_bindings();
            Ok(())
        }

        Command::AddScene { name: scene_name } => {
            let scene_name = name(scene_name, "The scene name")?;
            if show.scenes.len() >= MAX_SCENES {
                return Err(format!("a show can have at most {MAX_SCENES} scenes"));
            }
            if show.scenes.iter().any(|s| s.name == scene_name) {
                return Err(format!("there is already a scene called {scene_name}"));
            }
            // Built in the place of what is playing, saved, and what was
            // playing put back: the scene's effect gets an id of its own.
            let playing = (show.layers.clone(), show.layer_groups.clone());
            let (kept, pinned): (Vec<Layer>, Vec<_>) = (
                show.layers.iter().filter(|l| show.is_pinned(l)).cloned().collect(),
                show.layer_groups.iter().filter(|g| g.pinned).cloned().collect(),
            );
            (show.layers, show.layer_groups) = (kept, pinned);
            show.add_layer(effects::DEFAULT_EFFECT);
            show.save_scene(&scene_name);
            (show.layers, show.layer_groups) = playing;
            Ok(())
        }

        Command::AddLook { name: look_name } => {
            let look = darkrgb_core::looks::look(look_name).ok_or("there is no starter scene of that name")?;
            if show.scenes.len() >= MAX_SCENES {
                return Err(format!("a show can have at most {MAX_SCENES} scenes"));
            }
            match show.add_look(look) {
                Some(_) => Ok(()),
                None => Err(format!("this show already has a scene called {}", look.name)),
            }
        }

        Command::EditScene { .. } | Command::FinishEdit { .. } => {
            Err("that command needs the engine that is running the lights".into())
        }

        Command::AddSceneSet { name: set_name } => {
            let set_name = name(set_name, "The name")?;
            if show.scene_sets.len() >= MAX_SCENE_SETS {
                return Err(format!("a show can have at most {MAX_SCENE_SETS} sets of scenes"));
            }
            if show.scene_sets.iter().any(|s| s.name == set_name) {
                return Err(format!("there is already a set called {set_name}"));
            }
            let id = show.alloc_id();
            show.scene_sets.push(SceneSet { id, name: set_name });
            Ok(())
        }

        Command::RenameSceneSet { id, name: set_name } => {
            let set_name = name(set_name, "The name")?;
            if show.scene_sets.iter().any(|s| s.name == set_name && s.id != *id) {
                return Err(format!("there is already a set called {set_name}"));
            }
            let set = show
                .scene_sets
                .iter_mut()
                .find(|s| s.id == *id)
                .ok_or("that set no longer exists")?;
            set.name = set_name;
            Ok(())
        }

        Command::RemoveSceneSet { id } => {
            if !show.scene_sets.iter().any(|s| s.id == *id) {
                return Err("that set no longer exists".into());
            }
            show.scene_sets.retain(|s| s.id != *id);
            for scene in show.scenes.iter_mut().filter(|s| s.set == Some(*id)) {
                scene.set = None;
            }
            if show.live.scene_set == Some(*id) {
                show.live.scene_set = None;
            }
            Ok(())
        }

        Command::AddPack { name: pack_name } => {
            let pack = darkrgb_core::looks::pack(pack_name).ok_or("there is no set of scenes called that")?;
            if show.scene_sets.len() >= MAX_SCENE_SETS {
                return Err(format!("a show can have at most {MAX_SCENE_SETS} sets of scenes"));
            }
            let set = show
                .add_pack(pack)
                .ok_or_else(|| format!("the show already has a set called {}", pack.name))?;
            show.live.scene_set = Some(set);
            Ok(())
        }

        Command::AddSceneKind { name: kind_name } => {
            let kind_name = name(kind_name, "The name")?;
            if show.scene_kinds.len() >= MAX_SCENE_SETS {
                return Err(format!("a show can have at most {MAX_SCENE_SETS} kinds of scene"));
            }
            if show.scene_kinds.iter().any(|k| k.name == kind_name) {
                return Err(format!("there is already a kind called {kind_name}"));
            }
            let id = show.alloc_id();
            show.scene_kinds.push(SceneKind { id, name: kind_name });
            Ok(())
        }

        Command::RenameSceneKind { id, name: kind_name } => {
            let kind_name = name(kind_name, "The name")?;
            if show.scene_kinds.iter().any(|k| k.name == kind_name && k.id != *id) {
                return Err(format!("there is already a kind called {kind_name}"));
            }
            show.scene_kinds
                .iter_mut()
                .find(|k| k.id == *id)
                .ok_or("that kind no longer exists")?
                .name = kind_name;
            Ok(())
        }

        Command::RemoveSceneKind { id } => {
            if !show.scene_kinds.iter().any(|k| k.id == *id) {
                return Err("that kind no longer exists".into());
            }
            show.scene_kinds.retain(|k| k.id != *id);
            for scene in show.scenes.iter_mut().filter(|s| s.kind == Some(*id)) {
                scene.kind = None;
            }
            // Pads that stepped through it go with it.
            show.prune_bindings();
            Ok(())
        }

        Command::SetSceneKind { scene, kind } => {
            if let Some(kind) = kind
                && !show.scene_kinds.iter().any(|k| k.id == *kind)
            {
                return Err("that kind no longer exists".into());
            }
            show.scenes
                .iter_mut()
                .find(|s| s.id == *scene)
                .ok_or("that scene no longer exists")?
                .kind = *kind;
            Ok(())
        }

        Command::FileScene { scene, set } => {
            if let Some(set) = set
                && !show.scene_sets.iter().any(|s| s.id == *set)
            {
                return Err("that set no longer exists".into());
            }
            let scene = show
                .scenes
                .iter_mut()
                .find(|s| s.id == *scene)
                .ok_or("that scene no longer exists")?;
            scene.set = *set;
            Ok(())
        }

        Command::UseSceneSet { id } => {
            if let Some(id) = id
                && !show.scene_sets.iter().any(|s| s.id == *id)
            {
                return Err("that set no longer exists".into());
            }
            show.live.scene_set = *id;
            Ok(())
        }

        Command::SplitStrip { fixture, parts } => {
            if parts.len() > MAX_ZONES {
                return Err(format!("a strip can be cut into at most {MAX_ZONES} zones"));
            }
            show.split_strip(*fixture, parts).map(|_| ())
        }

        Command::JoinStrip { device } => show.join_strip(*device).map(|_| ()),

        Command::ResizeLight { device, shape } => {
            let size = match *shape {
                VirtualShape::Strip { count } => Shape::Strip { count, reverse: false },
                VirtualShape::Matrix { cols, rows } => Shape::Matrix {
                    cols,
                    rows,
                    serpentine: false,
                },
            };
            show.resize_light(*device, &size)
        }
        Command::Reshape { fixture, shape } => {
            let shape = match *shape {
                VirtualShape::Strip { count } => Shape::Strip { count, reverse: false },
                VirtualShape::Matrix { cols, rows } if cols >= 2 && rows >= 2 && cols.checked_mul(rows).is_some() => {
                    // A strip laid out as a matrix is nearly always snaked.
                    Shape::Matrix {
                        cols,
                        rows,
                        serpentine: true,
                    }
                }
                VirtualShape::Matrix { .. } => return Err("a matrix needs at least 2 by 2 LEDs".into()),
            };
            let zones = show
                .fixtures
                .iter()
                .find(|f| f.id == *fixture)
                .map(|f| show.fixtures.iter().filter(|o| o.device == f.device).count());
            if zones.is_some_and(|n| n > 1) {
                return Err("join its zones into one strip before changing its shape".into());
            }
            show.reshape(*fixture, shape)
        }

        Command::SetWiring {
            fixture,
            serpentine,
            start,
            vertical,
            by_device,
        } => {
            let f = show
                .fixtures
                .iter_mut()
                .find(|f| f.id == *fixture)
                .ok_or("that light no longer exists")?;
            let Shape::Matrix { serpentine: snaked, .. } = &mut f.shape else {
                return Err("only a matrix has wiring to set; a strip has Reverse".into());
            };
            if let Some(s) = serpentine {
                *snaked = *s;
            }
            if let Some(s) = start {
                f.wiring.start = *s;
            }
            if let Some(v) = vertical {
                f.wiring.vertical = *v;
            }
            if let Some(d) = by_device {
                f.wiring.by_device = *d;
            }
            Ok(())
        }

        Command::UpdateFolderLayers {
            group,
            targets,
            only,
            band,
        } => {
            let band = match band {
                Some(Band::Range { low, high }) => {
                    let (low, high) = (finite(*low, "The range")?, finite(*high, "The range")?);
                    let (low, high) = (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0));
                    Some(Band::Range {
                        low: low.min(high),
                        high: low.max(high),
                    })
                }
                other => *other,
            };
            if !show.layer_groups.iter().any(|g| g.id == *group) {
                return Err("that folder no longer exists".into());
            }
            if let Some(targets) = targets
                && targets
                    .iter()
                    .any(|t| !show.fixtures.iter().any(|f| f.id == *t) && !show.light_groups.iter().any(|g| g.id == *t))
            {
                return Err("one of those lights no longer exists".into());
            }
            let targets = targets.clone().map(|mut t| {
                t.sort_unstable();
                t.dedup();
                t
            });
            for layer in show.layers.iter_mut().filter(|l| l.group == Some(*group)) {
                if let Some(t) = &targets {
                    layer.targets = t.clone();
                }
                if let Some(o) = only {
                    layer.only = *o;
                }
                if let Some(b) = band {
                    layer.sound.band = b;
                }
            }
            Ok(())
        }

        Command::RecallScene { id } => {
            if show.recall_scene(*id) {
                Ok(())
            } else {
                Err("that scene no longer exists".into())
            }
        }

        Command::DeleteScene { id } => {
            if show.delete_scene(*id) {
                Ok(())
            } else {
                Err("that scene no longer exists".into())
            }
        }

        Command::RenameShow { name: show_name } => {
            show.name = name(show_name, "The show name")?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use darkrgb_core::Device;

    fn show_with_device() -> Show {
        let mut show = Show::default();
        show.add_device(Device::wled("Strip", "127.0.0.1", 4048, 30), None);
        show
    }

    fn parse(json: &str) -> Command {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn clips_are_put_on_the_timeline_moved_and_taken_off() {
        let mut show = Show::default();
        show.save_scene("Verse");
        show.save_scene("Chorus");
        let (verse, chorus) = (show.scenes[0].id, show.scenes[1].id);
        let flash = show.bind("KeyF", "", Action::Stop, KeyMode::Hold);
        let tap = show.bind("KeyT", "", Action::TapTempo, KeyMode::Toggle);
        let add = |start: f32, length: f32, what: ClipKind| Command::AddClip { start, length, what };

        // What the UI sends.
        let parsed: Command = serde_json::from_str(&format!(
            r#"{{"type":"add_clip","start":0,"what":{{"type":"scene","id":{verse}}}}}"#
        ))
        .unwrap();
        apply(&mut show, &parsed).unwrap();
        apply(&mut show, &add(30.0, 99.0, ClipKind::Scene { id: chorus })).unwrap();
        apply(&mut show, &add(31.0, 0.5, ClipKind::Pad { id: flash })).unwrap();
        apply(&mut show, &add(40.0, 0.0, ClipKind::Pad { id: flash })).unwrap();
        let clips = show.timeline.clips.clone();
        assert_eq!(clips.len(), 4);
        assert_eq!(clips[1].length, 0.0, "a scene clip has no length");
        assert_eq!(clips[3].length, MIN_CLIP, "a pad clip has at least the shortest");
        assert_eq!(show.timeline.at(31.2).scene, Some(chorus));
        assert_eq!(show.timeline.at(31.2).pads, [flash]);

        let before = show.clone();
        for bad in [
            add(-1.0, 1.0, ClipKind::Scene { id: verse }),
            add(181.0, 1.0, ClipKind::Scene { id: verse }),
            add(f32::NAN, 1.0, ClipKind::Scene { id: verse }),
            add(1.0, f32::INFINITY, ClipKind::Pad { id: flash }),
            add(1.0, 1.0, ClipKind::Scene { id: 9999 }),
            add(1.0, 1.0, ClipKind::Pad { id: 9999 }),
            add(1.0, 1.0, ClipKind::Pad { id: tap }),
        ] {
            assert!(apply(&mut show, &bad).is_err(), "{bad:?}");
            assert_eq!(show, before);
        }

        // Moving two at once; one bad change and neither moves.
        let change = |id: u32, start: Option<f32>, length: Option<f32>| ClipChange { id, start, length };
        let moved = Command::UpdateClips {
            clips: vec![
                change(clips[2].id, Some(32.0), None),
                change(clips[3].id, None, Some(2.0)),
            ],
        };
        apply(&mut show, &moved).unwrap();
        assert_eq!(
            (show.timeline.clips[2].start, show.timeline.clips[2].length),
            (32.0, 0.5)
        );
        assert_eq!(
            (show.timeline.clips[3].start, show.timeline.clips[3].length),
            (40.0, 2.0)
        );
        let before = show.clone();
        let half_bad = Command::UpdateClips {
            clips: vec![
                change(clips[2].id, Some(10.0), None),
                change(clips[3].id, Some(-5.0), None),
            ],
        };
        assert!(apply(&mut show, &half_bad).is_err());
        assert_eq!(show, before);

        // The grid and the length. A shorter timeline pulls its clips in.
        apply(
            &mut show,
            &Command::SetTimeline {
                length: Some(35.0),
                bpm: Some(128.0),
                offset: Some(0.25),
                repeat: Some(true),
            },
        )
        .unwrap();
        let t = &show.timeline;
        assert_eq!((t.length, t.bpm, t.offset, t.repeat), (35.0, 128.0, 0.25, true));
        assert_eq!(t.clips[3].start, 35.0);
        for bad in [
            (Some(0.5), None),
            (Some(1.0e9), None),
            (None, Some(5.0)),
            (None, Some(f32::NAN)),
        ] {
            let command = Command::SetTimeline {
                length: bad.0,
                bpm: bad.1,
                offset: None,
                repeat: None,
            };
            assert!(apply(&mut show, &command).is_err(), "{bad:?}");
        }

        // Deleting a scene or a pad takes its clips with it.
        apply(&mut show, &Command::DeleteScene { id: chorus }).unwrap();
        assert!(
            show.timeline
                .clips
                .iter()
                .all(|c| c.what != ClipKind::Scene { id: chorus })
        );
        apply(&mut show, &Command::Unbind { id: flash }).unwrap();
        assert_eq!(show.timeline.clips.len(), 1);
        let last = show.timeline.clips[0].id;
        assert!(apply(&mut show, &Command::RemoveClips { ids: vec![4242] }).is_err());
        apply(&mut show, &Command::RemoveClips { ids: vec![last, 4242] }).unwrap();
        assert!(show.timeline.clips.is_empty());
        // The grid outlives the clips, so the show still has a timeline to save.
        assert!(!show.timeline.is_untouched());
    }

    #[test]
    fn a_strip_can_be_bent_into_a_shape_and_straightened() {
        let mut show = show_with_device();
        let strip = show.fixtures[0].id;
        let bend = |points: Vec<[f32; 2]>, closed: bool| Command::SetPath {
            fixture: strip,
            points,
            closed,
        };
        let width = show.fixtures[0].width;
        assert_eq!(show.fixtures[0].height, 0.0);
        // What the UI sends. Corners outside the box are brought inside.
        let parsed: Command = serde_json::from_str(&format!(
            r#"{{"type":"set_path","fixture":{strip},"points":[[0,0],[0.5,1.4],[1,0]]}}"#
        ))
        .unwrap();
        apply(&mut show, &parsed).unwrap();
        let f = &show.fixtures[0];
        assert_eq!(f.path, vec![[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]]);
        assert!(f.bent() && !f.closed);
        assert_eq!(f.height, width, "a bent strip gets a box to be bent in");
        // Its box can now be made taller or flatter, unlike a straight strip's.
        apply(
            &mut show,
            &Command::UpdateFixture {
                id: strip,
                name: None,
                x: None,
                y: None,
                width: None,
                height: Some(0.25),
                rotation: None,
                reverse: None,
            },
        )
        .unwrap();
        assert_eq!(show.fixtures[0].height, 0.25);
        apply(
            &mut show,
            &bend(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], true),
        )
        .unwrap();
        assert!(show.fixtures[0].closed);
        assert_eq!(show.fixtures[0].height, 0.25, "reshaping keeps the size");
        // Two corners cannot close.
        apply(&mut show, &bend(vec![[0.0, 0.0], [1.0, 1.0]], true)).unwrap();
        assert!(!show.fixtures[0].closed);

        let before = show.clone();
        for bad in [
            bend(vec![[0.5, 0.5]], false),
            bend(vec![[0.5, 0.5], [0.5, 0.5]], false),
            bend(vec![[0.0, f32::NAN], [1.0, 1.0]], false),
            bend(vec![[0.1, 0.1]; MAX_PATH_POINTS + 1], false),
            Command::SetPath {
                fixture: 9999,
                points: vec![[0.0, 0.0], [1.0, 1.0]],
                closed: false,
            },
        ] {
            assert!(apply(&mut show, &bad).is_err(), "{bad:?}");
            assert_eq!(show, before);
        }
        // Straight again: no corners, a flat box.
        apply(&mut show, &bend(Vec::new(), false)).unwrap();
        assert!(!show.fixtures[0].bent());
        assert_eq!(show.fixtures[0].height, 0.0);
        // A matrix cannot be bent.
        show.add_device(Device::wled("m", "127.0.0.9", 4048, 16), Some((4, 4)));
        let matrix = show.fixtures.last().unwrap().id;
        let bad = Command::SetPath {
            fixture: matrix,
            points: vec![[0.0, 0.0], [1.0, 1.0]],
            closed: false,
        };
        assert!(apply(&mut show, &bad).is_err());
    }

    #[test]
    fn a_pattern_can_be_mirrored_repeated_wrapped_spread_and_recoloured() {
        let mut show = Show::default();
        let layer = show.layers[0].id;
        let send = |show: &mut Show, json: &str| {
            let command: Command =
                serde_json::from_str(&format!(r#"{{"type":"update_layer","id":{layer},{json}}}"#)).unwrap();
            apply(show, &command)
        };
        send(
            &mut show,
            r#""mirror":"both","repeat":3,"kaleido":6,"spread":0.25,"hue":-90"#,
        )
        .unwrap();
        let l = &show.layers[0];
        assert_eq!(
            (l.mirror, l.repeat, l.kaleido, l.spread, l.hue),
            (Mirror::Both, 3, 6, 0.25, 270.0)
        );
        // Out of range is refused or brought in, and changes nothing else.
        let before = show.clone();
        for bad in [r#""repeat":0"#, r#""repeat":9"#, r#""kaleido":1"#, r#""kaleido":13"#] {
            assert!(send(&mut show, bad).is_err(), "{bad}");
            assert_eq!(show, before);
        }
        send(&mut show, r#""spread":7,"hue":725"#).unwrap();
        assert_eq!((show.layers[0].spread, show.layers[0].hue), (1.0, 5.0));
        // Back to plain, none of it is written to the file.
        send(&mut show, r#""mirror":"off","repeat":1,"kaleido":0,"spread":0,"hue":0"#).unwrap();
        let text = serde_json::to_string(&show.layers[0]).unwrap();
        for word in ["mirror", "repeat", "kaleido", "spread", "hue"] {
            assert!(!text.contains(word), "{word} in {text}");
        }

        // A hue can follow something; a link can be smoothed; the new
        // waves are kept to a sane length.
        let link = |show: &mut Show, source: Source, smooth: Option<f32>| {
            apply(
                show,
                &Command::SetLink {
                    layer,
                    param: "hue".into(),
                    source,
                    amount: 0.5,
                    smooth,
                },
            )
        };
        link(&mut show, Source::Ramp { beats: 1000.0 }, Some(0.4)).unwrap();
        let l = &show.layers[0].links[0];
        assert_eq!((l.source, l.smooth), (Source::Ramp { beats: 64.0 }, 0.4));
        // Changing the source alone keeps the smoothing.
        link(&mut show, Source::Random { beats: 0.0 }, None).unwrap();
        let l = &show.layers[0].links[0];
        assert_eq!((l.source, l.smooth), (Source::Random { beats: 0.25 }, 0.4));
        link(&mut show, Source::Square { beats: 2.0 }, Some(9.0)).unwrap();
        assert_eq!(show.layers[0].links[0].smooth, 1.0);
        assert!(link(&mut show, Source::Bass, Some(f32::NAN)).is_err());
        // The hue's link survives a change of effect, as the strength's does.
        send(&mut show, r#""effect":"fire""#).unwrap();
        assert_eq!(show.layers[0].links.len(), 1);
    }

    #[test]
    fn a_pattern_can_be_turned_and_set_spinning() {
        let mut show = Show::default();
        let layer = show.layers[0].id;
        let turn = |angle: Option<f32>, spin: Option<f32>, turns: Option<bool>| Command::UpdateLayer {
            id: layer,
            effect: None,
            opacity: None,
            blend: None,
            enabled: None,
            targets: None,
            each: None,
            only: None,
            angle,
            spin,
            turns,
            mirror: None,
            repeat: None,
            kaleido: None,
            spread: None,
            hue: None,
            chain: None,
            blocks: None,
            slide: None,
            blur: None,
        };
        apply(&mut show, &turn(Some(45.0), Some(20.0), Some(true))).unwrap();
        let l = &show.layers[0];
        assert_eq!((l.angle, l.spin, l.turns), (45.0, 20.0, true));
        // Angles wrap round; a spin is held to one turn a second.
        apply(&mut show, &turn(Some(-90.0), Some(9000.0), None)).unwrap();
        assert_eq!((show.layers[0].angle, show.layers[0].spin), (270.0, 360.0));
        apply(&mut show, &turn(Some(725.0), Some(-9000.0), None)).unwrap();
        assert_eq!((show.layers[0].angle, show.layers[0].spin), (5.0, -360.0));
        let before = show.clone();
        assert!(apply(&mut show, &turn(Some(f32::NAN), None, None)).is_err());
        assert!(apply(&mut show, &turn(None, Some(f32::INFINITY), None)).is_err());
        assert_eq!(show, before);
        // What the UI sends, and a show from before patterns could turn.
        let parsed: Command = serde_json::from_str(r#"{"type":"update_layer","id":1,"angle":30}"#).unwrap();
        assert!(matches!(parsed, Command::UpdateLayer { angle: Some(a), spin: None, .. } if a == 30.0));
        apply(&mut show, &turn(Some(0.0), Some(0.0), Some(false))).unwrap();
        let text = serde_json::to_string(&show.layers[0]).unwrap();
        assert!(
            !text.contains("angle") && !text.contains("spin") && !text.contains("turns"),
            "{text}"
        );
        // The angle can follow the music like any slider.
        apply(
            &mut show,
            &Command::SetLink {
                layer,
                param: "angle".into(),
                source: Source::Bass,
                amount: 0.5,
                smooth: None,
            },
        )
        .unwrap();
        assert_eq!(show.layers[0].links[0].param, "angle");
    }

    #[test]
    fn a_picture_setting_takes_only_small_pictures() {
        let mut show = Show::default();
        let layer = show.add_layer("picture");
        let set = |show: &mut Show, value: &str| {
            apply(
                show,
                &Command::SetParam {
                    layer,
                    param: "picture".into(),
                    value: ParamValue::Text(value.into()),
                },
            )
        };
        // Unpadded, as some browsers write it; stored the one way we write it.
        set(&mut show, "2x1:/wAAAAD/").unwrap();
        let stored = show.layers.iter().find(|l| l.id == layer).unwrap().params["picture"].clone();
        assert_eq!(stored, ParamValue::Text("2x1:/wAAAAD/".into()));
        let big = Picture {
            width: MAX_SIDE,
            height: MAX_SIDE,
            rgb: vec![7; (MAX_SIDE * MAX_SIDE * 3) as usize],
        };
        set(&mut show, &big.write()).unwrap();
        let before = show.clone();
        for bad in ["", "a photo", "65x65:AAAA", "2x1:AAAA", "1x1:!!!!"] {
            assert!(set(&mut show, bad).is_err(), "{bad:?}");
        }
        let huge = format!("64x64:{}", "A".repeat(40_000));
        assert!(set(&mut show, &huge).is_err());
        assert_eq!(show, before);
    }

    #[test]
    fn pixel_controllers_are_added_with_their_universes_checked() {
        let mut show = Show::default();
        let add = |protocol: &str, address: &str, universe: u32, shape: &str| -> Command {
            serde_json::from_str(&format!(
                r#"{{"type":"add_pixels","name":"Roof","protocol":"{protocol}","address":"{address}","universe":{universe},"shape":{shape}}}"#
            ))
            .unwrap()
        };
        let strip = |count: u32| format!(r#"{{"type":"strip","count":{count}}}"#);
        apply(&mut show, &add("sacn", " 10.0.0.9 ", 1, &strip(400))).unwrap();
        let roof = &show.devices[0];
        assert_eq!(
            (
                roof.kind,
                roof.address.as_str(),
                roof.port,
                roof.universe,
                roof.pixel_count
            ),
            (DeviceKind::Sacn, "10.0.0.9", 5568, 1, 400)
        );
        assert!(roof.sends());
        apply(
            &mut show,
            &add("artnet", "lights.local", 0, r#"{"type":"matrix","cols":16,"rows":16}"#),
        )
        .unwrap();
        let wall = &show.devices[1];
        assert_eq!(
            (wall.kind, wall.port, wall.universe, wall.pixel_count),
            (DeviceKind::Artnet, 6454, 0, 256)
        );
        assert!(matches!(
            show.fixtures[1].shape,
            Shape::Matrix { cols: 16, rows: 16, .. }
        ));

        // sACN has no universe 0, and neither protocol runs off its end.
        let before = show.clone();
        for bad in [
            add("sacn", "10.0.0.9", 0, &strip(10)),
            add("sacn", "10.0.0.9", 63999, &strip(171)),
            add("artnet", "10.0.0.9", 32767, &strip(171)),
            add("artnet", "10.0.0.9", 40000, &strip(1)),
            add("sacn", "", 1, &strip(10)),
            add("sacn", "not a host", 1, &strip(10)),
            add("sacn", "http://10.0.0.9", 1, &strip(10)),
            add("sacn", "10.0.0.9", 1, &strip(0)),
            // The same place twice.
            add("sacn", "10.0.0.9", 1, &strip(30)),
        ] {
            assert!(apply(&mut show, &bad).is_err(), "{bad:?}");
            assert_eq!(show, before);
        }
        // The last universe is still usable.
        apply(&mut show, &add("sacn", "10.0.0.9", 63999, &strip(170))).unwrap();
        apply(&mut show, &add("artnet", "10.0.0.9", 32766, &strip(340))).unwrap();

        // The address and the universe can be changed later, for these only.
        let roof = show.devices[0].id;
        let change = |id: u32, address: Option<&str>, universe: Option<u16>| Command::UpdateDevice {
            id,
            name: None,
            enabled: None,
            gamma: None,
            brightness: None,
            address: address.map(str::to_string),
            universe,
            order: None,
            max_milliamps: None,
            delay_ms: None,
            dither: None,
            baud: None,
        };
        apply(&mut show, &change(roof, Some("10.0.0.20"), Some(9))).unwrap();
        assert_eq!(
            (show.devices[0].address.as_str(), show.devices[0].universe),
            ("10.0.0.20", 9)
        );
        let before = show.clone();
        assert!(apply(&mut show, &change(roof, Some("10.0.0.21"), Some(0))).is_err());
        assert!(apply(&mut show, &change(roof, Some("no good"), Some(3))).is_err());
        assert_eq!(show, before, "a refused change changes nothing");
        show.add_device(Device::wled("d", "127.0.0.1", 4048, 10), None);
        let wled = show.devices.last().unwrap().id;
        assert!(apply(&mut show, &change(wled, None, Some(3))).is_err());
        assert!(apply(&mut show, &change(wled, Some("10.0.0.1"), None)).is_err());
    }

    #[test]
    fn a_device_can_be_given_a_colour_order_a_current_limit_a_delay_and_smoother_dimming() {
        let mut show = Show::default();
        apply(
            &mut show,
            &parse(
                r#"{"type":"add_pixels","name":"Roof","protocol":"sacn","address":"10.0.0.20","universe":1,"shape":{"type":"strip","count":300}}"#,
            ),
        )
        .unwrap();
        let roof = show.devices[0].id;
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_device","id":{roof},"order":"grb","max_milliamps":4000,"delay_ms":80,"dither":true}}"#
            )),
        )
        .unwrap();
        let d = &show.devices[0];
        assert_eq!(
            (d.order, d.max_milliamps, d.delay_ms, d.dither),
            (ColourOrder::Grb, 4000, 80, true)
        );
        // What is out of range is brought in.
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_device","id":{roof},"max_milliamps":4000000000,"delay_ms":60000}}"#
            )),
        )
        .unwrap();
        let d = &show.devices[0];
        assert_eq!((d.max_milliamps, d.delay_ms), (MAX_MILLIAMPS, MAX_DEVICE_DELAY_MS));
        // The settings travel with the show, and a show from before them opens.
        let saved = serde_json::to_string(&show).unwrap();
        assert_eq!(serde_json::from_str::<Show>(&saved).unwrap(), show);
        let plain = serde_json::to_string(&Device::wled("d", "127.0.0.1", 4048, 10)).unwrap();
        assert!(!plain.contains("order") && !plain.contains("milliamps") && !plain.contains("dither"));
        // WLED keeps its own colour order; the rest it can have.
        show.add_device(Device::wled("d", "127.0.0.1", 4048, 10), None);
        let wled = show.devices[1].id;
        let before = show.clone();
        let refused = apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_device","id":{wled},"order":"grb","delay_ms":50}}"#
            )),
        );
        assert!(refused.is_err());
        assert_eq!(show, before, "a refused change changes nothing");
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_device","id":{wled},"delay_ms":50,"max_milliamps":900}}"#
            )),
        )
        .unwrap();
        assert_eq!((show.devices[1].delay_ms, show.devices[1].max_milliamps), (50, 900));
    }

    #[test]
    fn a_planned_light_can_be_connected_to_hardware_and_keeps_everything_else() {
        let mut show = Show::default();
        apply(
            &mut show,
            &parse(r#"{"type":"add_virtual","name":"Eaves","shape":{"type":"strip","count":120}}"#),
        )
        .unwrap();
        apply(
            &mut show,
            &parse(r#"{"type":"add_virtual","name":"Sign","shape":{"type":"matrix","cols":16,"rows":16}}"#),
        )
        .unwrap();
        let (eaves, sign) = (show.devices[0].id, show.devices[1].id);
        show.fixtures[0].x = 3.25;
        show.fixtures[0].rotation = 30.0;
        show.devices[0].brightness = 0.4;
        let planned = show.clone();
        // To a pixel controller: only what it is connected to changes.
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"connect","device":{eaves},"to":{{"type":"pixels","protocol":"sacn","address":"10.0.0.20","universe":3}}}}"#
            )),
        )
        .unwrap();
        let d = &show.devices[0];
        assert_eq!(
            (d.kind, d.address.as_str(), d.port, d.universe),
            (DeviceKind::Sacn, "10.0.0.20", 5568, 3)
        );
        assert_eq!((d.id, d.name.as_str(), d.brightness), (eaves, "Eaves", 0.4));
        assert_eq!(show.fixtures, planned.fixtures, "place, angle and shape are kept");
        assert_eq!(show.layers, planned.layers);
        // The same address and universe cannot be two lights.
        let before = show.clone();
        let again = parse(&format!(
            r#"{{"type":"connect","device":{sign},"to":{{"type":"pixels","protocol":"sacn","address":"10.0.0.20","universe":3}}}}"#
        ));
        assert!(apply(&mut show, &again).is_err());
        // Universes that do not exist are refused.
        let bad = parse(&format!(
            r#"{{"type":"connect","device":{sign},"to":{{"type":"pixels","protocol":"sacn","address":"10.0.0.21","universe":0}}}}"#
        ));
        assert!(apply(&mut show, &bad).is_err());
        assert_eq!(show, before);
        // And back to the preview only.
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"connect","device":{eaves},"to":{{"type":"nothing"}}}}"#
            )),
        )
        .unwrap();
        assert_eq!(show.devices[0], planned.devices[0]);
        // A WLED device that answers with another number of LEDs: a lone
        // strip takes the real number, a matrix keeps its plan and says so.
        let answered = |mac: &str, leds| {
            Some(Answered {
                mac: Some(mac.into()),
                version: Some("0.15".into()),
                leds,
            })
        };
        let note = rewire(
            &mut show,
            eaves,
            DeviceKind::Wled,
            "10.0.0.30",
            4048,
            0,
            answered("aa", 150),
        )
        .unwrap();
        assert!(note.unwrap().contains("150"));
        assert_eq!(show.devices[0].pixel_count, 150);
        assert_eq!(show.fixtures[0].pixel_count(), 150);
        assert_eq!(show.fixtures[0].x, 3.25);
        assert!(show.validate().is_ok());
        let note = rewire(
            &mut show,
            sign,
            DeviceKind::Wled,
            "10.0.0.31",
            4048,
            0,
            answered("bb", 64),
        )
        .unwrap();
        assert!(note.unwrap().contains("plan was kept"));
        assert_eq!(show.devices[1].pixel_count, 256);
        // A light may be pointed at its own hardware again, at a new address;
        // hardware that is already another light is refused.
        assert!(
            rewire(
                &mut show,
                sign,
                DeviceKind::Wled,
                "10.0.0.99",
                4048,
                0,
                answered("bb", 256)
            )
            .is_ok()
        );
        let before = show.clone();
        assert!(
            rewire(
                &mut show,
                eaves,
                DeviceKind::Wled,
                "10.0.0.98",
                4048,
                0,
                answered("bb", 150)
            )
            .is_err()
        );
        assert!(
            rewire(
                &mut show,
                eaves,
                DeviceKind::Wled,
                "10.0.0.99",
                4048,
                0,
                answered("cc", 150)
            )
            .is_err()
        );
        assert_eq!(show, before);
    }

    #[test]
    fn scenes_can_be_filed_in_sets_and_one_set_is_in_use() {
        let mut show = Show::default();
        for name in ["Dinner", "Candles", "Party", "Strobe night"] {
            apply(&mut show, &Command::AddScene { name: name.into() }).unwrap();
        }
        let ids: Vec<u32> = show.scenes.iter().map(|s| s.id).collect();
        assert_eq!(show.layers.len(), 1, "adding a scene leaves what is playing alone");
        assert!(
            show.scenes
                .iter()
                .all(|s| s.layers.len() == 1 && s.layers[0].id != show.layers[0].id)
        );
        assert!(apply(&mut show, &Command::AddScene { name: "Dinner".into() }).is_err());

        apply(&mut show, &Command::AddSceneSet { name: "Quiet".into() }).unwrap();
        apply(&mut show, &Command::AddSceneSet { name: "Loud".into() }).unwrap();
        assert!(apply(&mut show, &Command::AddSceneSet { name: "Loud".into() }).is_err());
        let (quiet, loud) = (show.scene_sets[0].id, show.scene_sets[1].id);
        let file = |show: &mut Show, scene, set| apply(show, &Command::FileScene { scene, set });
        file(&mut show, ids[0], Some(quiet)).unwrap();
        file(&mut show, ids[1], Some(quiet)).unwrap();
        file(&mut show, ids[2], Some(loud)).unwrap();
        assert!(file(&mut show, ids[3], Some(9999)).is_err());
        // With no set in use every scene is on offer; with one, its own
        // and those filed nowhere.
        let on_offer =
            |show: &Show| -> Vec<u32> { show.scenes.iter().filter(|s| show.in_use(s)).map(|s| s.id).collect() };
        assert_eq!(on_offer(&show), ids);
        apply(&mut show, &Command::UseSceneSet { id: Some(quiet) }).unwrap();
        assert_eq!(on_offer(&show), [ids[0], ids[1], ids[3]]);
        // Next and previous keep to the set.
        show.recall_scene(ids[1]);
        assert_eq!(show.scene_after(None, 1), Some(ids[3]));
        show.recall_scene(ids[3]);
        assert_eq!(
            show.scene_after(None, 1),
            Some(ids[0]),
            "round to the first of the set, past Party"
        );
        // A scene saved while a set is in use joins it.
        apply(&mut show, &Command::SaveScene { name: "Late".into() }).unwrap();
        assert_eq!(show.scenes.last().unwrap().set, Some(quiet));
        // Removing a set keeps its scenes, in no set, and nothing is left pointing at it.
        apply(&mut show, &Command::RemoveSceneSet { id: quiet }).unwrap();
        assert!(show.scenes.iter().all(|s| s.set != Some(quiet)));
        assert_eq!(show.live.scene_set, None);
        assert_eq!(show.scenes.len(), 5);
        let saved = serde_json::to_string(&show).unwrap();
        assert_eq!(serde_json::from_str::<Show>(&saved).unwrap(), show);
        // One starter scene can be added by name, once.
        apply(&mut show, &Command::AddLook { name: "Storm".into() }).unwrap();
        assert!(apply(&mut show, &Command::AddLook { name: "Storm".into() }).is_err());
        assert!(apply(&mut show, &Command::AddLook { name: "Nope".into() }).is_err());
    }

    #[test]
    fn a_folder_can_point_all_its_effects_at_the_same_lights() {
        let mut show = Show::default();
        show.add_virtual(
            "a",
            &Shape::Strip {
                count: 10,
                reverse: false,
            },
            false,
        );
        show.add_virtual(
            "b",
            &Shape::Strip {
                count: 10,
                reverse: false,
            },
            false,
        );
        let (a, b) = (show.fixtures[0].id, show.fixtures[1].id);
        let folder = show.add_layer_group("Roof");
        let inside = [
            show.add_layer_in("sparkle", Some(folder)),
            show.add_layer_in("fire", Some(folder)),
        ];
        let outside = show.layers.iter().find(|l| l.group.is_none()).unwrap().id;
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_folder_layers","group":{folder},"targets":[{b},{a},{b}],"only":"strips"}}"#
            )),
        )
        .unwrap();
        for id in inside {
            let layer = show.layers.iter().find(|l| l.id == id).unwrap();
            assert_eq!(
                (layer.targets.as_slice(), layer.only),
                ([a, b].as_slice(), Only::Strips)
            );
        }
        let other = show.layers.iter().find(|l| l.id == outside).unwrap();
        assert!(other.targets.is_empty() && other.only == Only::Any);
        let before = show.clone();
        let bad = parse(&format!(
            r#"{{"type":"update_folder_layers","group":{folder},"targets":[4242]}}"#
        ));
        assert!(apply(&mut show, &bad).is_err());
        assert!(
            apply(
                &mut show,
                &parse(r#"{"type":"update_folder_layers","group":4242,"targets":[]}"#)
            )
            .is_err()
        );
        assert_eq!(show, before);
    }

    #[test]
    fn zones_wiring_and_shape_are_set_by_commands_and_refused_when_they_make_no_sense() {
        let mut show = Show::default();
        apply(
            &mut show,
            &parse(r#"{"type":"add_virtual","name":"Shelf","shape":{"type":"strip","count":120}}"#),
        )
        .unwrap();
        let (device, strip) = (show.devices[0].id, show.fixtures[0].id);
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"split_strip","fixture":{strip},"parts":[30,60,30]}}"#
            )),
        )
        .unwrap();
        assert_eq!(show.fixtures.len(), 3);
        // Cut into zones, it cannot be made a matrix until it is one strip again.
        let before = show.clone();
        let matrix = |fixture: u32, cols: u32, rows: u32| {
            parse(&format!(
                r#"{{"type":"reshape","fixture":{fixture},"shape":{{"type":"matrix","cols":{cols},"rows":{rows}}}}}"#
            ))
        };
        assert!(apply(&mut show, &matrix(strip, 5, 6)).is_err());
        let too_many = Command::SplitStrip {
            fixture: show.fixtures[1].id,
            parts: vec![1; 33],
        };
        assert!(apply(&mut show, &too_many).is_err());
        assert_eq!(show, before);
        apply(
            &mut show,
            &parse(&format!(r#"{{"type":"join_strip","device":{device}}}"#)),
        )
        .unwrap();
        assert_eq!(show.fixtures.len(), 1);
        // 120 LEDs snaked into 12 by 10. Wiring is only for a matrix.
        let wire = |fixture: u32| {
            parse(&format!(
                r#"{{"type":"set_wiring","fixture":{fixture},"start":"bottom_right","vertical":true,"serpentine":false}}"#
            ))
        };
        assert!(apply(&mut show, &wire(strip)).is_err());
        assert!(apply(&mut show, &matrix(strip, 12, 11)).is_err());
        apply(&mut show, &matrix(strip, 12, 10)).unwrap();
        assert_eq!(
            show.fixtures[0].shape,
            Shape::Matrix {
                cols: 12,
                rows: 10,
                serpentine: true
            }
        );
        apply(&mut show, &wire(strip)).unwrap();
        let f = &show.fixtures[0];
        assert_eq!((f.wiring.start, f.wiring.vertical), (Corner::BottomRight, true));
        assert!(matches!(f.shape, Shape::Matrix { serpentine: false, .. }));
        let saved = serde_json::to_string(&show).unwrap();
        assert_eq!(serde_json::from_str::<Show>(&saved).unwrap(), show);
        // The device's bytes follow the wiring: its first LED is bottom right.
        let positions = f.pixel_positions();
        assert!(positions[0][0] > f.x && positions[0][1] > f.y);
        // A folder sets what all its effects listen to, and how they are laid on the lights.
        let folder = show.add_layer_group("Edges");
        let inside = [
            show.add_layer_in("sparkle", Some(folder)),
            show.add_layer_in("meter", Some(folder)),
        ];
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"update_folder_layers","group":{folder},"band":{{"type":"bass"}}}}"#
            )),
        )
        .unwrap();
        for id in inside {
            assert_eq!(show.layers.iter().find(|l| l.id == id).unwrap().sound.band, Band::Bass);
        }
        apply(
            &mut show,
            &parse(&format!(r#"{{"type":"update_layer","id":{},"chain":true}}"#, inside[0])),
        )
        .unwrap();
        assert!(show.layers.iter().find(|l| l.id == inside[0]).unwrap().chain);
    }

    #[test]
    fn commands_parse_from_what_the_ui_sends() {
        assert_eq!(
            parse(r#"{"type":"add_device","address":"192.168.1.50"}"#),
            Command::AddDevice {
                address: "192.168.1.50".into()
            }
        );
        assert_eq!(
            parse(r##"{"type":"set_param","layer":3,"param":"colour","value":"#ff0000"}"##),
            Command::SetParam {
                layer: 3,
                param: "colour".into(),
                value: ParamValue::Text("#ff0000".into())
            }
        );
        // Extra fields such as a request id are ignored, and so is the
        // blackout switch older windows send.
        assert_eq!(
            parse(r#"{"id":7,"type":"set_master","brightness":0.5,"blackout":true}"#),
            Command::SetMaster {
                brightness: Some(0.5),
                limit: None
            }
        );
        assert!(serde_json::from_str::<Command>(r#"{"type":"format_disk"}"#).is_err());
    }

    #[test]
    fn params_are_checked_against_the_effect() {
        let mut show = show_with_device();
        let layer = show.add_layer("sparkle");
        let set = |show: &mut Show, param: &str, value: ParamValue| {
            apply(
                show,
                &Command::SetParam {
                    layer,
                    param: param.into(),
                    value,
                },
            )
        };
        assert!(set(&mut show, "colour", ParamValue::Text("#00FF00".into())).is_ok());
        assert_eq!(
            show.layer_mut(layer).unwrap().params["colour"],
            ParamValue::Text("#00ff00".into())
        );
        assert!(set(&mut show, "colour", ParamValue::Text("green".into())).is_err());
        assert!(set(&mut show, "colour", ParamValue::Number(1.0)).is_err());
        assert!(set(&mut show, "no_such", ParamValue::Number(1.0)).is_err());
        assert!(set(&mut show, "density", ParamValue::Number(f32::NAN)).is_err());
        assert!(set(&mut show, "density", ParamValue::Number(50.0)).is_ok());
        assert_eq!(
            show.layer_mut(layer).unwrap().params["density"],
            ParamValue::Number(1.0)
        );
    }

    #[test]
    fn choices_and_palettes_must_be_known() {
        let mut show = show_with_device();
        let layer = show.add_layer("scroll");
        let set = |show: &mut Show, param: &str, value: &str| {
            apply(
                show,
                &Command::SetParam {
                    layer,
                    param: param.into(),
                    value: ParamValue::Text(value.into()),
                },
            )
        };
        assert!(set(&mut show, "origin", "Left").is_ok());
        assert!(set(&mut show, "origin", "Sideways").is_err());
        let plasma = show.layers[0].id;
        let palette = |show: &mut Show, value: &str| {
            apply(
                show,
                &Command::SetParam {
                    layer: plasma,
                    param: "palette".into(),
                    value: ParamValue::Text(value.into()),
                },
            )
        };
        assert!(palette(&mut show, "fire").is_ok());
        assert!(palette(&mut show, "nope").is_err());
    }

    #[test]
    fn changing_a_layers_effect_clears_its_settings() {
        let mut show = show_with_device();
        let layer = show.add_layer("flow");
        apply(
            &mut show,
            &Command::SetParam {
                layer,
                param: "speed".into(),
                value: ParamValue::Number(0.5),
            },
        )
        .unwrap();
        let update = |effect: &str| Command::UpdateLayer {
            id: layer,
            effect: Some(effect.into()),
            opacity: None,
            blend: None,
            enabled: None,
            targets: None,
            each: None,
            only: None,
            angle: None,
            spin: None,
            turns: None,
            mirror: None,
            repeat: None,
            kaleido: None,
            spread: None,
            hue: None,
            chain: None,
            blocks: None,
            slide: None,
            blur: None,
        };
        // Same effect: settings stay.
        apply(&mut show, &update("flow")).unwrap();
        assert_eq!(show.layer_mut(layer).unwrap().params.len(), 1);
        apply(&mut show, &update("spectrum")).unwrap();
        assert!(show.layer_mut(layer).unwrap().params.is_empty());
        assert!(apply(&mut show, &update("nope")).is_err());
    }

    #[test]
    fn a_failed_update_changes_nothing() {
        let mut show = show_with_device();
        let before = show.clone();
        let id = show.devices[0].id;
        let result = apply(
            &mut show,
            &Command::UpdateDevice {
                id,
                name: Some("New name".into()),
                enabled: Some(false),
                gamma: Some(f32::INFINITY),
                brightness: None,
                address: None,
                universe: None,
                order: None,
                max_milliamps: None,
                delay_ms: None,
                dither: None,
                baud: None,
            },
        );
        assert!(result.is_err());
        assert_eq!(show, before);
    }

    #[test]
    fn values_are_clamped_to_safe_ranges() {
        let mut show = show_with_device();
        let device = show.devices[0].id;
        let fixture = show.fixtures[0].id;
        apply(
            &mut show,
            &Command::UpdateDevice {
                id: device,
                name: Some("  Desk  ".into()),
                enabled: None,
                gamma: Some(99.0),
                brightness: Some(-3.0),
                address: None,
                universe: None,
                order: None,
                max_milliamps: None,
                delay_ms: None,
                dither: None,
                baud: None,
            },
        )
        .unwrap();
        assert_eq!(show.devices[0].name, "Desk");
        assert_eq!(show.devices[0].gamma, 4.0);
        assert_eq!(show.devices[0].brightness, 0.0);

        apply(
            &mut show,
            &Command::UpdateFixture {
                id: fixture,
                name: None,
                x: Some(1e9),
                y: None,
                width: Some(0.0),
                height: Some(5.0),
                rotation: Some(-90.0),
                reverse: Some(true),
            },
        )
        .unwrap();
        let f = &show.fixtures[0];
        assert_eq!(f.x, 1000.0);
        assert_eq!(f.width, 0.01);
        assert_eq!(f.height, 0.0, "a strip stays flat");
        assert_eq!(f.rotation, 270.0);
        assert!(matches!(f.shape, Shape::Strip { reverse: true, .. }));
    }

    #[test]
    fn renaming_a_device_renames_the_fixture_named_after_it() {
        let mut show = show_with_device();
        let id = show.devices[0].id;
        let rename = |name: &str| Command::UpdateDevice {
            id,
            name: Some(name.into()),
            enabled: None,
            gamma: None,
            brightness: None,
            address: None,
            universe: None,
            order: None,
            max_milliamps: None,
            delay_ms: None,
            dither: None,
            baud: None,
        };
        apply(&mut show, &rename("Desk")).unwrap();
        assert_eq!(show.fixtures[0].name, "Desk");
        // A fixture the user named separately keeps its own name.
        show.fixtures[0].name = "Left half".into();
        apply(&mut show, &rename("Desk 2")).unwrap();
        assert_eq!(show.devices[0].name, "Desk 2");
        assert_eq!(show.fixtures[0].name, "Left half");
    }

    #[test]
    fn new_commands_parse_from_what_the_ui_sends() {
        assert_eq!(
            parse(r#"{"type":"set_demo","enabled":true}"#),
            Command::SetDemo { enabled: true }
        );
        assert_eq!(
            parse(r#"{"type":"add_virtual","name":"Ceiling","shape":{"type":"matrix","cols":30,"rows":10}}"#),
            Command::AddVirtual {
                name: "Ceiling".into(),
                shape: VirtualShape::Matrix { cols: 30, rows: 10 }
            }
        );
        assert_eq!(
            parse(r#"{"type":"set_sound","layer":4,"band":{"type":"treble"}}"#),
            Command::SetSound {
                layer: 4,
                band: Some(Band::Treble),
                gain: None,
                pulse: None,
                manual: None,
            }
        );
        assert_eq!(
            parse(r#"{"type":"set_sound","layer":4,"band":{"type":"range","low":0.2,"high":0.6},"gain":2}"#),
            Command::SetSound {
                layer: 4,
                band: Some(Band::Range { low: 0.2, high: 0.6 }),
                gain: Some(2.0),
                pulse: None,
                manual: None,
            }
        );
        assert_eq!(
            parse(r#"{"type":"scan_network","prefix":"192.168.1."}"#),
            Command::ScanNetwork {
                prefix: "192.168.1.".into()
            }
        );
    }

    #[test]
    fn virtual_lights_are_checked_for_size() {
        let mut show = Show::default();
        let add = |show: &mut Show, shape| {
            apply(
                show,
                &Command::AddVirtual {
                    name: "Plan".into(),
                    shape,
                },
            )
        };
        assert!(add(&mut show, VirtualShape::Strip { count: 60 }).is_ok());
        assert!(add(&mut show, VirtualShape::Matrix { cols: 32, rows: 8 }).is_ok());
        assert!(add(&mut show, VirtualShape::Strip { count: 0 }).is_err());
        assert!(add(&mut show, VirtualShape::Strip { count: MAX_PIXELS + 1 }).is_err());
        assert!(add(&mut show, VirtualShape::Matrix { cols: 1, rows: 50 }).is_err());
        assert!(
            add(
                &mut show,
                VirtualShape::Matrix {
                    cols: 70_000,
                    rows: 70_000
                }
            )
            .is_err()
        );
        assert_eq!(show.devices.len(), 2);
        assert!(show.devices.iter().all(|d| !d.sends() && !d.demo));
        assert!(show.validate().is_ok());
    }

    #[test]
    fn demo_lights_switch_on_and_off() {
        let mut show = show_with_device();
        apply(&mut show, &Command::SetDemo { enabled: true }).unwrap();
        assert_eq!(show.devices.iter().filter(|d| d.demo).count(), 3);
        apply(&mut show, &Command::SetDemo { enabled: false }).unwrap();
        assert_eq!(show.devices.len(), 1);
    }

    #[test]
    fn sound_settings_are_clamped_and_ranges_put_in_order() {
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        apply(
            &mut show,
            &Command::SetSound {
                layer,
                band: Some(Band::Range { low: 0.9, high: -3.0 }),
                gain: Some(100.0),
                pulse: Some(7.0),
                manual: None,
            },
        )
        .unwrap();
        let sound = show.layers[0].sound;
        assert_eq!(sound.band, Band::Range { low: 0.0, high: 0.9 });
        assert_eq!((sound.gain, sound.pulse), (4.0, 1.0));
        let before = show.clone();
        let bad = Command::SetSound {
            layer,
            band: Some(Band::Range {
                low: f32::NAN,
                high: 1.0,
            }),
            gain: Some(1.0),
            pulse: None,
            manual: None,
        };
        assert!(apply(&mut show.clone(), &bad).is_err());
        assert_eq!(show, before);
    }

    #[test]
    fn layers_can_be_named_and_duplicated() {
        let mut show = show_with_device();
        let first = show.layers[0].id;
        let top = show.add_layer("solid");
        apply(
            &mut show,
            &Command::RenameLayer {
                id: first,
                name: "  Wash  ".into(),
            },
        )
        .unwrap();
        assert_eq!(show.layers[0].name.as_deref(), Some("Wash"));
        apply(&mut show, &Command::DuplicateLayer { id: first }).unwrap();
        // The copy sits just above the original and has its own id.
        assert_eq!(show.layers.len(), 3);
        assert_eq!(show.layers[1].name.as_deref(), Some("Wash"));
        assert_ne!(show.layers[1].id, first);
        assert_eq!(show.layers[2].id, top);
        apply(
            &mut show,
            &Command::RenameLayer {
                id: first,
                name: " ".into(),
            },
        )
        .unwrap();
        assert_eq!(show.layers[0].name, None);
    }

    #[test]
    fn names_cannot_be_empty_or_huge() {
        let mut show = show_with_device();
        assert!(apply(&mut show, &Command::RenameShow { name: "   ".into() }).is_err());
        assert!(apply(&mut show, &Command::RenameShow { name: "a\nb".into() }).is_err());
        apply(&mut show, &Command::RenameShow { name: "x".repeat(500) }).unwrap();
        assert_eq!(show.name.len(), MAX_NAME);
    }

    #[test]
    fn layers_can_be_reordered_and_removed() {
        let mut show = show_with_device();
        let a = show.layers[0].id;
        let b = show.add_layer("solid");
        let c = show.add_layer("flow");
        let arrange = |show: &mut Show, order: &[(u32, Option<u32>)]| {
            let order = order.iter().map(|&(id, group)| Placement { id, group }).collect();
            apply(show, &Command::ArrangeLayers { order })
        };
        let ids = |show: &Show| show.layers.iter().map(|l| l.id).collect::<Vec<_>>();
        arrange(&mut show, &[(c, None), (a, None), (b, None)]).unwrap();
        assert_eq!(ids(&show), [c, a, b]);
        // A list that leaves a layer out, repeats one or invents one was
        // made from an older stack and is refused.
        assert!(arrange(&mut show, &[(c, None), (a, None)]).is_err());
        assert!(arrange(&mut show, &[(c, None), (a, None), (a, None)]).is_err());
        assert!(arrange(&mut show, &[(c, None), (a, None), (9999, None)]).is_err());
        assert!(arrange(&mut show, &[(c, Some(9999)), (a, None), (b, None)]).is_err());
        assert_eq!(ids(&show), [c, a, b]);

        apply(&mut show, &Command::RemoveLayer { id: b }).unwrap();
        assert!(apply(&mut show, &Command::RemoveLayer { id: b }).is_err());
        assert_eq!(show.layers.len(), 2);
    }

    #[test]
    fn effects_can_be_filed_in_folders() {
        let mut show = show_with_device();
        let a = show.layers[0].id;
        let b = show.add_layer("solid");
        let c = show.add_layer("flow");
        apply(
            &mut show,
            &Command::AddLayerGroup {
                name: " Chorus ".into(),
                layer: Some(c),
            },
        )
        .unwrap();
        let folder = show.layer_groups[0].id;
        assert_eq!(show.layer_groups[0].name, "Chorus");
        assert_eq!(show.layers.iter().find(|l| l.id == c).unwrap().group, Some(folder));

        // Filing a and c together pulls them next to each other.
        let order = vec![
            Placement {
                id: a,
                group: Some(folder),
            },
            Placement { id: b, group: None },
            Placement {
                id: c,
                group: Some(folder),
            },
        ];
        apply(&mut show, &Command::ArrangeLayers { order }).unwrap();
        assert_eq!(show.layers.iter().map(|l| l.id).collect::<Vec<_>>(), [a, c, b]);

        // A new effect can go straight into the folder.
        apply(
            &mut show,
            &Command::AddLayer {
                effect: "sparkle".into(),
                group: Some(folder),
                targets: None,
            },
        )
        .unwrap();
        assert_eq!(show.layers[2].effect, "sparkle");
        assert!(
            apply(
                &mut show,
                &Command::AddLayer {
                    effect: "sparkle".into(),
                    group: Some(9999),
                    targets: None,
                }
            )
            .is_err()
        );

        apply(
            &mut show,
            &Command::UpdateLayerGroup {
                id: folder,
                name: None,
                enabled: Some(false),
                opacity: Some(7.0),
                pinned: None,
            },
        )
        .unwrap();
        assert_eq!(
            (show.layer_groups[0].enabled, show.layer_groups[0].opacity),
            (false, 1.0)
        );

        // Removing the folder keeps its effects unless told otherwise.
        let mut kept = show.clone();
        apply(
            &mut kept,
            &parse(&format!(r#"{{"type":"remove_layer_group","id":{folder}}}"#)),
        )
        .unwrap();
        assert_eq!(kept.layers.len(), 4);
        apply(
            &mut show,
            &Command::RemoveLayerGroup {
                id: folder,
                keep_layers: false,
            },
        )
        .unwrap();
        assert_eq!(show.layers.iter().map(|l| l.id).collect::<Vec<_>>(), [b]);
    }

    #[test]
    fn lights_can_be_grouped_and_effects_aimed_at_the_group() {
        let mut show = show_with_device();
        show.add_device(Device::wled("Second", "127.0.0.2", 4048, 30), None);
        let (first, second) = (show.fixtures[0].id, show.fixtures[1].id);
        apply(&mut show, &parse(r#"{"type":"add_light_group","name":"Ceiling"}"#)).unwrap();
        let group = show.light_groups[0].id;
        let file = |show: &mut Show, fixtures: Vec<u32>, group| apply(show, &Command::GroupLights { fixtures, group });
        file(&mut show, vec![first, second], Some(group)).unwrap();
        assert!(show.fixtures.iter().all(|f| f.group == Some(group)));
        assert!(file(&mut show, vec![first], Some(9999)).is_err());
        assert!(file(&mut show, vec![9999], Some(group)).is_err());
        file(&mut show, vec![second], None).unwrap();
        assert_eq!(show.fixtures[1].group, None);

        let layer = show.layers[0].id;
        let aim = |show: &mut Show, targets: Vec<u32>| {
            apply(
                show,
                &Command::UpdateLayer {
                    id: layer,
                    effect: None,
                    opacity: None,
                    blend: None,
                    enabled: None,
                    targets: Some(targets),
                    each: None,
                    only: None,
                    angle: None,
                    spin: None,
                    turns: None,
                    mirror: None,
                    repeat: None,
                    kaleido: None,
                    spread: None,
                    hue: None,
                    chain: None,
                    blocks: None,
                    slide: None,
                    blur: None,
                },
            )
        };
        aim(&mut show, vec![group, second]).unwrap();
        assert!(aim(&mut show, vec![layer]).is_err(), "a layer is not a light");

        apply(
            &mut show,
            &Command::UpdateLightGroup {
                id: group,
                name: Some("Roof".into()),
                enabled: None,
                brightness: Some(-3.0),
            },
        )
        .unwrap();
        assert_eq!(
            (show.light_groups[0].name.as_str(), show.light_groups[0].brightness),
            ("Roof", 0.0)
        );

        apply(&mut show, &Command::RemoveLightGroup { id: group }).unwrap();
        assert_eq!(show.layers[0].targets, [first, second]);
        assert!(apply(&mut show, &Command::RemoveLightGroup { id: group }).is_err());

        // A group can be made from a selection in one go; a light moves out of its old group.
        let make = |show: &mut Show, fixtures: Vec<u32>| {
            apply(
                show,
                &Command::AddLightGroup {
                    name: "Picked".into(),
                    fixtures,
                },
            )
        };
        make(&mut show, vec![first, second]).unwrap();
        let picked = show.light_groups.last().unwrap().id;
        assert!(show.fixtures.iter().all(|f| f.group == Some(picked)));
        assert!(make(&mut show, vec![first, 9999]).is_err());
        assert_eq!(show.light_groups.len(), 1, "a refused group is not left behind");
    }

    #[test]
    fn keys_are_checked_and_follow_what_they_are_tied_to() {
        for key in ["KeyA", "KeyZ", "Digit0", "Numpad7", "Space", "Slash"] {
            assert!(valid_key(key), "{key}");
        }
        for key in [
            "",
            "Key",
            "Keya",
            "KeyAB",
            "Escape",
            "Tab",
            "Enter",
            "F5",
            "ArrowUp",
            "Digit12",
            "a",
            "Key\u{e9}",
        ] {
            assert!(!valid_key(key), "{key}");
        }

        let mut show = show_with_device();
        let layer = show.layers[0].id;
        let bind = |show: &mut Show, key: &str, action, mode| {
            apply(
                show,
                &Command::Bind {
                    key: Some(key.into()),
                    label: "  \u{7}Q  and far too long ".into(),
                    action,
                    mode,
                },
            )
        };
        assert!(bind(&mut show, "Escape", Action::Stop, KeyMode::Toggle).is_err());
        assert!(bind(&mut show, "KeyQ", Action::Layer { id: 9999 }, KeyMode::Toggle).is_err());
        assert!(bind(&mut show, "KeyQ", Action::Scene { id: layer }, KeyMode::Toggle).is_err());
        bind(&mut show, "KeyQ", Action::Layer { id: layer }, KeyMode::Hold).unwrap();
        assert_eq!(
            show.bindings[0].label, "Q  and f",
            "trimmed, no control characters, short"
        );
        assert_eq!(show.bindings[0].mode, KeyMode::Hold);

        // Things with nothing to flip cannot be held.
        bind(&mut show, "KeyT", Action::TapTempo, KeyMode::Hold).unwrap();
        let tap = show.binding_for(Action::TapTempo).unwrap().id;
        assert_eq!(show.binding_for(Action::TapTempo).unwrap().mode, KeyMode::Toggle);
        apply(
            &mut show,
            &Command::UpdateBinding {
                id: tap,
                mode: KeyMode::Hold,
            },
        )
        .unwrap();
        assert_eq!(show.binding_for(Action::TapTempo).unwrap().mode, KeyMode::Toggle);

        // Removing the effect removes its pad; unbinding removes the other.
        apply(&mut show, &Command::RemoveLayer { id: layer }).unwrap();
        assert_eq!(show.bindings.len(), 1);
        // A key can be taken off a pad without removing the pad.
        apply(&mut show, &Command::ClearKey { id: tap }).unwrap();
        assert_eq!(show.bindings[0].key, None);
        assert!(apply(&mut show, &Command::ClearKey { id: 9999 }).is_err());
        apply(&mut show, &Command::Unbind { id: tap }).unwrap();
        assert!(apply(&mut show, &Command::Unbind { id: tap }).is_err());
        assert!(show.bindings.is_empty());
    }

    #[test]
    fn pads_can_be_made_without_keys_reordered_and_added_ready_made() {
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        // A pad with no key, as a touch screen would add it.
        apply(
            &mut show,
            &parse(&format!(
                r#"{{"type":"bind","action":{{"type":"layer","id":{layer}}},"mode":"fire"}}"#
            )),
        )
        .unwrap();
        assert_eq!(
            (show.bindings[0].key.clone(), show.bindings[0].mode),
            (None, KeyMode::Fire)
        );

        // Ready-made pads bring their effect, in a folder of their own, with a key suggested.
        for kind in [QuickPad::Flash, QuickPad::Strobe, QuickPad::Pulse] {
            apply(&mut show, &Command::AddQuickPad { kind }).unwrap();
        }
        assert_eq!(show.layer_groups.len(), 1, "one folder for all of them");
        assert_eq!(show.layer_groups[0].name, "Live");
        assert!(
            show.layer_groups[0].pinned,
            "so that scene changes leave the pads alone"
        );
        // Saving and switching scenes keeps every ready-made pad.
        let pads_before = show.bindings.clone();
        apply(&mut show, &Command::SaveScene { name: "A".into() }).unwrap();
        apply(
            &mut show,
            &Command::AddLayer {
                effect: "flow".into(),
                group: None,
                targets: None,
            },
        )
        .unwrap();
        let scene = show.scenes[0].id;
        apply(&mut show, &Command::RecallScene { id: scene }).unwrap();
        assert_eq!(show.bindings[..pads_before.len()], pads_before[..]);
        assert_eq!(show.layers.iter().filter(|l| l.group.is_some()).count(), 3);
        show.scenes.clear();
        show.prune_bindings();
        let made: Vec<_> = show.layers.iter().filter(|l| l.group.is_some()).collect();
        assert_eq!(
            made.iter().map(|l| l.name.clone().unwrap()).collect::<Vec<_>>(),
            ["White flash", "Strobe", "Pulse"]
        );
        assert!(!made[0].enabled && !made[1].enabled, "held pads start switched off");
        assert!(made[2].enabled && made[2].sound.manual, "the pulse waits to be fired");
        let keys: Vec<_> = show.bindings[1..]
            .iter()
            .map(|b| (b.key.clone().unwrap(), b.mode))
            .collect();
        assert_eq!(
            keys,
            [
                ("KeyF".to_string(), KeyMode::Hold),
                ("KeyG".to_string(), KeyMode::Hold),
                ("KeyH".to_string(), KeyMode::Fire)
            ]
        );
        assert_eq!(show.bindings[1].label, "F");
        // A suggested key that is taken is skipped.
        apply(&mut show, &Command::AddQuickPad { kind: QuickPad::Flash }).unwrap();
        assert_eq!(show.bindings.last().unwrap().key.as_deref(), Some("KeyJ"));

        // Reordering needs every pad named once.
        let ids: Vec<u32> = show.bindings.iter().map(|b| b.id).collect();
        let mut reversed = ids.clone();
        reversed.reverse();
        apply(
            &mut show,
            &Command::ArrangePads {
                order: reversed.clone(),
            },
        )
        .unwrap();
        assert_eq!(show.bindings.iter().map(|b| b.id).collect::<Vec<_>>(), reversed);
        assert!(
            apply(
                &mut show,
                &Command::ArrangePads {
                    order: ids[1..].to_vec()
                }
            )
            .is_err()
        );
        assert!(
            apply(
                &mut show,
                &Command::ArrangePads {
                    order: vec![ids[0]; ids.len()]
                }
            )
            .is_err()
        );
        let mut mended = show.clone();
        mended.repair();
        assert_eq!(mended, show);
    }

    #[test]
    fn settings_are_kept_within_what_makes_sense() {
        let mut show = show_with_device();
        apply(
            &mut show,
            &Command::SetMaster {
                brightness: None,
                limit: Some(0.0),
            },
        )
        .unwrap();
        assert_eq!(show.master.limit, 0.05, "never so low the lights cannot come back");
        apply(
            &mut show,
            &Command::SetAudio {
                source: None,
                sensitivity: None,
                delay_ms: Some(5000.0),
                dynamics: None,
                lead_ms: None,
            },
        )
        .unwrap();
        assert_eq!(show.audio.delay_ms, 1000.0);
        apply(
            &mut show,
            &Command::SetLive {
                launch: Some(Launch::Bar),
                fade: Some(-1.0),
                speed: Some(100.0),
                auto: None,
                every_bars: None,
                shuffle: None,
                on_drops: None,
                midi_clock: None,
                next: None,
                number_keys: None,
                transition: None,
            },
        )
        .unwrap();
        assert_eq!(
            (show.live.launch, show.live.fade, show.live.speed),
            (Launch::Bar, 0.0, 4.0)
        );
        let output = |show: &mut Show, frame_rate| apply(show, &Command::SetOutput { frame_rate });
        assert!(output(&mut show, Some(1000)).is_err());
        assert!(output(&mut show, Some(0)).is_err());
        output(&mut show, Some(40)).unwrap();
        output(&mut show, Some(120)).unwrap();
        assert_eq!(show.output.frame_rate, 120);
        // The flash limit: on at three and not yet chosen to begin with;
        // zero is off; never a fraction or absurd.
        let flash =
            |show: &mut Show, limit, strict, decided| apply(show, &Command::SetFlash { limit, strict, decided });
        assert_eq!((show.flash.limit, show.flash.decided), (3.0, false));
        assert!(show.flash.on() && show.flash.cap() < 3.0);
        flash(&mut show, Some(0.4), None, None).unwrap();
        assert_eq!(
            (show.flash.limit, show.flash.decided),
            (0.0, true),
            "a change is a choice"
        );
        assert!(!show.flash.on() && show.flash.cap().is_infinite());
        flash(&mut show, Some(4.4), None, None).unwrap();
        assert_eq!(show.flash.limit, 4.0);
        flash(&mut show, Some(1e9), None, None).unwrap();
        assert_eq!(show.flash.limit, 30.0);
        assert!(flash(&mut show, Some(f32::NAN), None, None).is_err());
        flash(&mut show, None, Some(true), Some(false)).unwrap();
        assert_eq!(
            (show.flash.limit, show.flash.strict, show.flash.decided),
            (30.0, true, false)
        );
        assert_eq!(show.output.frame_rate, 120);
        // Commands that need the running app are refused here.
        assert!(apply(&mut show, &Command::Tap).is_err());
        assert!(apply(&mut show, &Command::Trigger { binding: 1, down: true }).is_err());
    }

    #[test]
    fn scenes_can_be_renamed_but_not_to_a_name_in_use() {
        let mut show = show_with_device();
        apply(&mut show, &Command::SaveScene { name: "Intro".into() }).unwrap();
        apply(&mut show, &Command::SaveScene { name: "Drop".into() }).unwrap();
        let (intro, drop) = (show.scenes[0].id, show.scenes[1].id);
        let rename = |show: &mut Show, id, name: &str| apply(show, &Command::RenameScene { id, name: name.into() });
        assert!(rename(&mut show, drop, "Intro").is_err());
        rename(&mut show, drop, "Drop").unwrap();
        rename(&mut show, intro, "Opening").unwrap();
        assert_eq!(show.scenes[0].name, "Opening");
        assert!(rename(&mut show, 9999, "x").is_err());
    }

    #[test]
    fn layer_targets_must_exist_and_are_deduplicated() {
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        let fixture = show.fixtures[0].id;
        let target = |targets: Vec<u32>| Command::UpdateLayer {
            id: layer,
            effect: None,
            opacity: None,
            blend: None,
            enabled: None,
            targets: Some(targets),
            each: None,
            only: None,
            angle: None,
            spin: None,
            turns: None,
            mirror: None,
            repeat: None,
            kaleido: None,
            spread: None,
            hue: None,
            chain: None,
            blocks: None,
            slide: None,
            blur: None,
        };
        assert!(apply(&mut show, &target(vec![9999])).is_err());
        apply(&mut show, &target(vec![fixture, fixture])).unwrap();
        assert_eq!(show.layers[0].targets, [fixture]);
    }

    #[test]
    fn saving_a_scene_under_the_same_name_replaces_it() {
        let mut show = show_with_device();
        apply(&mut show, &Command::SaveScene { name: "Chill".into() }).unwrap();
        show.add_layer("solid");
        apply(&mut show, &Command::SaveScene { name: " Chill ".into() }).unwrap();
        assert_eq!(show.scenes.len(), 1);
        assert_eq!(show.scenes[0].layers.len(), 2);
        let id = show.scenes[0].id;
        apply(&mut show, &Command::DeleteScene { id }).unwrap();
        assert!(apply(&mut show, &Command::RecallScene { id }).is_err());
    }

    /// A small repeatable source of awkward values for the test below.
    struct Awkward(u32);

    impl Awkward {
        const NUMBERS: [f32; 10] = [
            0.0,
            1.0,
            -1.0,
            0.5,
            1e30,
            -1e30,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MIN_POSITIVE,
        ];
        const TEXTS: [&'static str; 13] = [
            "", " ", "x", "#ff0000", "#GGGGGG", "plasma", "solid", "scroll", "nope", "Left", "fire", "system", "a\nb",
        ];

        fn next(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            self.0 >> 8
        }
        fn flag(&mut self) -> bool {
            self.next().is_multiple_of(2)
        }
        fn number(&mut self) -> f32 {
            Self::NUMBERS[self.next() as usize % Self::NUMBERS.len()]
        }
        fn text(&mut self) -> String {
            Self::TEXTS[self.next() as usize % Self::TEXTS.len()].to_string()
        }
        fn maybe<T>(&mut self, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
            if self.flag() { Some(make(self)) } else { None }
        }
        /// Mostly an id that exists, sometimes one that does not.
        fn id(&mut self, ids: Vec<u32>) -> u32 {
            let n = self.next();
            if n.is_multiple_of(5) || ids.is_empty() {
                n % 50
            } else {
                ids[n as usize % ids.len()]
            }
        }
    }

    /// Whatever commands arrive, in whatever order and with whatever
    /// values, the show stays one that could be saved and loaded again.
    #[test]
    fn no_sequence_of_commands_can_make_the_show_invalid() {
        let mut r = Awkward(0x2545_F491);
        let blends = [Blend::Normal, Blend::Add, Blend::Lighten, Blend::Multiply];
        let modes = [KeyMode::Toggle, KeyMode::Hold, KeyMode::Fire];
        let params = ["speed", "colour", "palette", "origin", "mirror", "nope"];

        let mut show = show_with_device();
        show.add_layer("scroll");
        let mut accepted = 0;
        let (mut seen_folders, mut seen_groups, mut seen_keys) = (false, false, false);
        for _ in 0..30_000 {
            let layer = r.id(show.layers.iter().map(|l| l.id).collect());
            let device = r.id(show.devices.iter().map(|d| d.id).collect());
            let fixture = r.id(show.fixtures.iter().map(|f| f.id).collect());
            let scene = r.id(show.scenes.iter().map(|s| s.id).collect());
            let folder = r.id(show.layer_groups.iter().map(|g| g.id).collect());
            let group = r.id(show.light_groups.iter().map(|g| g.id).collect());
            let binding = r.id(show.bindings.iter().map(|b| b.id).collect());
            let clip = r.id(show.timeline.clips.iter().map(|c| c.id).collect());
            let set = r.id(show.scene_sets.iter().map(|s| s.id).collect());
            let scene_id = r.id(show.scenes.iter().map(|s| s.id).collect());
            let command = match r.next() % 80 {
                70 => Command::SplitStrip {
                    fixture,
                    parts: (0..r.next() % 4)
                        .map(|_| [0, 1, 5, 10, 30][r.next() as usize % 5])
                        .collect(),
                },
                71 => Command::JoinStrip { device },
                72 => Command::Reshape {
                    fixture,
                    shape: if r.flag() {
                        VirtualShape::Strip {
                            count: [0, 10, 30, 64][r.next() as usize % 4],
                        }
                    } else {
                        VirtualShape::Matrix {
                            cols: [0, 2, 5, 8, 65536][r.next() as usize % 5],
                            rows: [0, 2, 6, 8, 65536][r.next() as usize % 5],
                        }
                    },
                },
                73 => Command::SetWiring {
                    fixture,
                    serpentine: r.maybe(Awkward::flag),
                    start: r.maybe(|r| {
                        [
                            Corner::TopLeft,
                            Corner::TopRight,
                            Corner::BottomLeft,
                            Corner::BottomRight,
                        ][r.next() as usize % 4]
                    }),
                    vertical: r.maybe(Awkward::flag),
                    by_device: r.maybe(Awkward::flag),
                },
                62 => Command::UpdateScene { id: scene_id },
                63 => Command::AddScene { name: r.text() },
                64 => Command::AddLook {
                    name: ["Pulse", "Storm", "no such look", "Calm"][r.next() as usize % 4].into(),
                },
                65 => Command::AddSceneSet { name: r.text() },
                66 => {
                    if r.flag() {
                        Command::RenameSceneSet {
                            id: set,
                            name: r.text(),
                        }
                    } else {
                        Command::RemoveSceneSet { id: set }
                    }
                }
                67 => Command::FileScene {
                    scene: scene_id,
                    set: r.maybe(|_| set),
                },
                68 => Command::UseSceneSet { id: r.maybe(|_| set) },
                69 => Command::UpdateFolderLayers {
                    group: folder,
                    targets: r.maybe(|r| vec![fixture, r.next() % 50]),
                    only: r.maybe(|r| [Only::Any, Only::Strips, Only::Matrices][r.next() as usize % 3]),
                    band: r.maybe(|r| [Band::All, Band::Bass, Band::Treble][r.next() as usize % 3]),
                },
                61 => Command::Connect {
                    device,
                    to: if r.flag() {
                        ConnectTo::Nothing
                    } else {
                        ConnectTo::Pixels {
                            protocol: if r.flag() {
                                PixelProtocol::Sacn
                            } else {
                                PixelProtocol::Artnet
                            },
                            address: ["10.0.0.9", "", "bad host!", "lights.local"][r.next() as usize % 4].into(),
                            port: r.maybe(|r| [0, 5568, 6454][r.next() as usize % 3]),
                            universe: [0, 1, 7, 32767, 63999, 65535][r.next() as usize % 6],
                        }
                    },
                },
                57 => Command::SetTimeline {
                    length: r.maybe(Awkward::number),
                    bpm: r.maybe(Awkward::number),
                    offset: r.maybe(Awkward::number),
                    repeat: r.maybe(Awkward::flag),
                },
                58 => Command::AddClip {
                    start: r.number(),
                    length: r.number(),
                    what: if r.flag() {
                        ClipKind::Scene { id: scene }
                    } else {
                        ClipKind::Pad { id: binding }
                    },
                },
                59 => Command::UpdateClips {
                    clips: (0..r.next() % 3)
                        .map(|_| ClipChange {
                            id: clip,
                            start: r.maybe(Awkward::number),
                            length: r.maybe(Awkward::number),
                        })
                        .collect(),
                },
                60 => {
                    if r.flag() {
                        Command::RemoveClips { ids: vec![clip] }
                    } else {
                        Command::ClearTimeline
                    }
                }
                56 => Command::SetPath {
                    fixture,
                    points: (0..[0, 1, 2, 3, 5, 64, 65][r.next() as usize % 7])
                        .map(|_| [r.number(), r.number()])
                        .collect(),
                    closed: r.flag(),
                },
                20 => Command::ArrangeLayers {
                    // Usually every layer once, shuffled and refiled; sometimes not.
                    order: {
                        let mut order: Vec<Placement> = show
                            .layers
                            .iter()
                            .map(|l| Placement {
                                id: l.id,
                                group: r.flag().then_some(folder),
                            })
                            .collect();
                        if !order.is_empty() {
                            let (a, b) = (r.next() as usize % order.len(), r.next() as usize % order.len());
                            order.swap(a, b);
                        }
                        if r.next().is_multiple_of(7) {
                            order.pop();
                        }
                        order
                    },
                },
                21 => Command::AddLayerGroup {
                    name: r.text(),
                    layer: r.maybe(|_| layer),
                },
                22 => Command::UpdateLayerGroup {
                    id: folder,
                    name: r.maybe(Awkward::text),
                    enabled: r.maybe(Awkward::flag),
                    opacity: r.maybe(Awkward::number),
                    pinned: r.maybe(Awkward::flag),
                },
                23 => Command::RemoveLayerGroup {
                    id: folder,
                    keep_layers: r.flag(),
                },
                24 => Command::AddLightGroup {
                    name: r.text(),
                    fixtures: if r.flag() { vec![fixture] } else { Vec::new() },
                },
                25 => Command::UpdateLightGroup {
                    id: group,
                    name: r.maybe(Awkward::text),
                    enabled: r.maybe(Awkward::flag),
                    brightness: r.maybe(Awkward::number),
                },
                26 => Command::RemoveLightGroup { id: group },
                27 => Command::GroupLights {
                    fixtures: vec![fixture],
                    group: r.maybe(|_| group),
                },
                28 | 29 => Command::Bind {
                    key: r.maybe(|r| {
                        ["KeyA", "KeyB", "Digit1", "Space", "Escape", "", "Keyzz"][r.next() as usize % 7].into()
                    }),
                    label: r.text(),
                    action: match r.next() % 11 {
                        0 => Action::Scene { id: scene },
                        9 => Action::NextOf {
                            mood: [Mood::Calm, Mood::Steady, Mood::Big][r.next() as usize % 3],
                        },
                        1 => Action::Layer { id: layer },
                        2 => Action::LayerGroup { id: folder },
                        3 => Action::LightGroup { id: group },
                        4 => Action::Stop,
                        5 => Action::TapTempo,
                        6 => Action::NextScene,
                        7 => Action::PrevScene,
                        8 => Action::Pause,
                        _ => Action::Hit,
                    },
                    mode: modes[r.next() as usize % 3],
                },
                30 => Command::UpdateBinding {
                    id: binding,
                    mode: modes[r.next() as usize % 3],
                },
                36 => Command::ClearKey { id: binding },
                37 => Command::ArrangePads {
                    order: {
                        let mut order: Vec<u32> = show.bindings.iter().map(|b| b.id).collect();
                        order.reverse();
                        if r.next().is_multiple_of(5) {
                            order.pop();
                        }
                        order
                    },
                },
                38 => Command::AddQuickPad {
                    kind: [QuickPad::Flash, QuickPad::Strobe, QuickPad::Pulse, QuickPad::Lightning]
                        [r.next() as usize % 4],
                },
                31 => Command::Unbind { id: binding },
                32 => Command::SetLive {
                    launch: r.maybe(|r| [Launch::Now, Launch::Beat, Launch::Bar][r.next() as usize % 3]),
                    fade: r.maybe(Awkward::number),
                    speed: r.maybe(Awkward::number),
                    auto: r.maybe(Awkward::flag),
                    every_bars: r.maybe(|r| [0, 1, 8, 64, 65, u32::MAX][r.next() as usize % 6]),
                    shuffle: r.maybe(Awkward::flag),
                    on_drops: r.maybe(Awkward::flag),
                    midi_clock: None,
                    next: None,
                    number_keys: None,
                    transition: None,
                },
                39 => Command::SetSceneAuto {
                    id: scene,
                    auto: r.flag(),
                },
                40 => Command::AddLooks,
                41 => Command::Begin {
                    kind: Kind::ALL[r.next() as usize % 4],
                    demo: r.flag(),
                },
                33 => Command::SetOutput {
                    frame_rate: r.maybe(|r| [0, 30, 40, 60, 61, 120, u32::MAX][r.next() as usize % 7]),
                },
                43 => Command::SetLink {
                    layer,
                    param: ["opacity", "speed", "palette", "floor", "decay", "nope"][r.next() as usize % 6].into(),
                    source: match r.next() % 8 {
                        0 => Source::Level,
                        6 => Source::Note,
                        1 => Source::Beat,
                        2 => Source::Energy,
                        3 => Source::Wave { beats: r.number() },
                        4 => Source::Fader { n: r.next() as u8 },
                        5 => Source::Random { beats: r.number() },
                        _ => Source::Bass,
                    },
                    amount: r.number(),
                    smooth: r.maybe(Awkward::number),
                },
                44 => Command::RemoveLink {
                    layer,
                    param: ["opacity", "speed", "floor"][r.next() as usize % 3].into(),
                },
                46 => Command::SetSceneMood {
                    id: scene,
                    mood: [Mood::Any, Mood::Calm, Mood::Steady, Mood::Big][r.next() as usize % 4],
                },
                47 => Command::SetIdle {
                    scene: r.maybe(|_| scene),
                    after: r.maybe(Awkward::number),
                },
                51 => Command::AddColourPad {
                    name: r.text(),
                    value: ["neon", "#ff0000,#00ff00", "nope", "#12"][r.next() as usize % 4].into(),
                },
                52 => Command::SetPadPage {
                    id: binding,
                    page: r.next() as u8 % 6,
                },
                76 => {
                    if r.flag() {
                        Command::AddPack {
                            name: ["Rock", "Chill and lounge", "Nope"][r.next() as usize % 3].into(),
                        }
                    } else {
                        Command::AddSceneKind { name: r.text() }
                    }
                }
                77 => Command::RenameSceneKind {
                    id: show.scene_kinds.first().map_or(9999, |k| k.id),
                    name: r.text(),
                },
                78 => Command::RemoveSceneKind {
                    id: show.scene_kinds.first().map_or(9999, |k| k.id),
                },
                79 => Command::SetSceneKind {
                    scene: scene_id,
                    kind: r.maybe(|_| show.scene_kinds.first().map_or(9999, |k| k.id)),
                },
                74 => Command::SetPadSection {
                    id: binding,
                    section: r.text(),
                },
                75 => Command::ArrangeLive {
                    panels: (0..r.next() % 5)
                        .map(|_| {
                            ["scenes", "pads", "song", "faders", "nope", "next", "music"][r.next() as usize % 7]
                                .to_string()
                        })
                        .collect(),
                },
                54 => Command::SetSchedule {
                    enabled: r.maybe(Awkward::flag),
                    on: r.maybe(|r| r.next() as u16 % 2000),
                    off: r.maybe(|r| r.next() as u16 % 2000),
                },
                53 => Command::SetPage {
                    page: r.next() as u8 % 6,
                },
                48 => Command::SetPadMidi {
                    id: binding,
                    midi: r.maybe(|r| MidiNote {
                        channel: r.next() as u8 % 20,
                        note: r.next() as u8 % 140,
                    }),
                },
                49 => Command::SetKnob {
                    target: match r.next() % 4 {
                        0 => KnobTarget::Brightness,
                        1 => KnobTarget::Speed,
                        2 => KnobTarget::Sensitivity,
                        _ => KnobTarget::Fader { n: r.next() as u8 % 6 },
                    },
                    channel: r.next() as u8 % 20,
                    cc: r.next() as u8 % 140,
                },
                50 => Command::RemoveKnob {
                    target: KnobTarget::Fader { n: r.next() as u8 % 6 },
                },
                45 => Command::SetFader {
                    n: r.next() as u8 % 6,
                    value: r.number(),
                },
                42 => Command::SetFlash {
                    limit: r.maybe(Awkward::number),
                    strict: r.maybe(Awkward::flag),
                    decided: r.maybe(Awkward::flag),
                },
                34 => Command::RenameScene {
                    id: scene,
                    name: r.text(),
                },
                35 => Command::Trigger {
                    binding,
                    down: r.flag(),
                },
                15 => Command::SetDemo { enabled: r.flag() },
                55 if r.flag() => Command::AddSerial {
                    name: r.text(),
                    port: ["/dev/ttyUSB0", "COM3", "", "bad port!", "/dev/ttyACM1"][r.next() as usize % 5].into(),
                    baud: r.maybe(|r| [115_200, 921_600, 9600, 0][r.next() as usize % 4]),
                    shape: VirtualShape::Strip {
                        count: [0, 1, 60, 100_001][r.next() as usize % 4],
                    },
                },
                55 => Command::AddPixels {
                    name: r.text(),
                    protocol: if r.flag() {
                        PixelProtocol::Sacn
                    } else {
                        PixelProtocol::Artnet
                    },
                    address: ["10.0.0.9", "", "bad host!", "lights.local", "-x"][r.next() as usize % 5].into(),
                    port: r.maybe(|r| [0, 5568, 6454, 65535][r.next() as usize % 4]),
                    universe: [0, 1, 7, 32767, 63999, 65535][r.next() as usize % 6],
                    shape: if r.flag() {
                        VirtualShape::Strip {
                            count: [0, 1, 170, 171, 100_000, 100_001][r.next() as usize % 6],
                        }
                    } else {
                        VirtualShape::Matrix {
                            cols: [0, 1, 2, 16, 70_000][r.next() as usize % 5],
                            rows: [0, 1, 2, 16, 70_000][r.next() as usize % 5],
                        }
                    },
                },
                16 => Command::AddVirtual {
                    name: r.text(),
                    shape: if r.flag() {
                        VirtualShape::Strip {
                            count: [0, 1, 30, 100_000, 100_001, u32::MAX][r.next() as usize % 6],
                        }
                    } else {
                        VirtualShape::Matrix {
                            cols: [0, 1, 2, 16, 70_000, u32::MAX][r.next() as usize % 6],
                            rows: [0, 1, 2, 16, 70_000, u32::MAX][r.next() as usize % 6],
                        }
                    },
                },
                17 => Command::RenameLayer {
                    id: layer,
                    name: r.text(),
                },
                18 => Command::DuplicateLayer { id: layer },
                19 => Command::SetSound {
                    layer,
                    band: r.maybe(|r| match r.next() % 5 {
                        0 => Band::All,
                        1 => Band::Bass,
                        2 => Band::Mid,
                        3 => Band::Treble,
                        _ => Band::Range {
                            low: r.number(),
                            high: r.number(),
                        },
                    }),
                    gain: r.maybe(Awkward::number),
                    pulse: r.maybe(Awkward::number),
                    manual: r.maybe(Awkward::flag),
                },
                0 => Command::UpdateDevice {
                    id: device,
                    name: r.maybe(Awkward::text),
                    enabled: r.maybe(Awkward::flag),
                    gamma: r.maybe(Awkward::number),
                    brightness: r.maybe(Awkward::number),
                    address: r.maybe(|r| ["10.0.0.9", "", "bad host!", "lights.local"][r.next() as usize % 4].into()),
                    universe: r.maybe(|r| [0, 1, 7, 32767, 63999, 65535][r.next() as usize % 6]),
                    order: r.maybe(|r| [ColourOrder::Rgb, ColourOrder::Grb, ColourOrder::Bgr][r.next() as usize % 3]),
                    max_milliamps: r.maybe(|r| [0, 1, 2500, u32::MAX][r.next() as usize % 4]),
                    delay_ms: r.maybe(|r| [0, 40, 1000, u16::MAX][r.next() as usize % 4]),
                    dither: r.maybe(Awkward::flag),
                    baud: r.maybe(|r| [115_200, 2_000_000, 9600, 0][r.next() as usize % 4]),
                },
                1 => Command::UpdateFixture {
                    id: fixture,
                    name: r.maybe(Awkward::text),
                    x: r.maybe(Awkward::number),
                    y: r.maybe(Awkward::number),
                    width: r.maybe(Awkward::number),
                    height: r.maybe(Awkward::number),
                    rotation: r.maybe(Awkward::number),
                    reverse: r.maybe(Awkward::flag),
                },
                2 => Command::AddLayer {
                    effect: r.text(),
                    group: r.maybe(|_| folder),
                    targets: None,
                },
                3 => Command::RemoveLayer { id: layer },
                4 => Command::UpdateLayer {
                    id: layer,
                    effect: r.maybe(Awkward::text),
                    opacity: r.maybe(Awkward::number),
                    blend: r.maybe(|r| blends[r.next() as usize % 4]),
                    enabled: r.maybe(Awkward::flag),
                    targets: r.maybe(|r| vec![fixture, if r.flag() { group } else { r.next() % 50 }]),
                    each: r.maybe(Awkward::flag),
                    only: r.maybe(|r| [Only::Any, Only::Strips, Only::Matrices][r.next() as usize % 3]),
                    angle: r.maybe(Awkward::number),
                    spin: r.maybe(Awkward::number),
                    turns: r.maybe(Awkward::flag),
                    mirror: r
                        .maybe(|r| [Mirror::Off, Mirror::Across, Mirror::Down, Mirror::Both][r.next() as usize % 4]),
                    repeat: r.maybe(|r| [0, 1, 2, 8, 9, 255][r.next() as usize % 6]),
                    kaleido: r.maybe(|r| [0, 1, 2, 12, 13, 255][r.next() as usize % 6]),
                    spread: r.maybe(Awkward::number),
                    hue: r.maybe(Awkward::number),
                    chain: r.maybe(Awkward::flag),
                    blocks: r.maybe(|r| [0, 1, 2, 64, 65, 255][r.next() as usize % 6]),
                    slide: r.maybe(Awkward::number),
                    blur: r.maybe(Awkward::number),
                },
                5 => Command::RemoveDevice { id: device },
                6 | 7 => Command::SetParam {
                    layer,
                    param: params[r.next() as usize % params.len()].into(),
                    value: match r.next() % 3 {
                        0 => ParamValue::Number(r.number()),
                        1 => ParamValue::Text(r.text()),
                        _ => ParamValue::Bool(r.flag()),
                    },
                },
                8 => Command::ResetParams { layer },
                9 => Command::SetMaster {
                    brightness: r.maybe(Awkward::number),
                    limit: r.maybe(Awkward::number),
                },
                10 => Command::SetAudio {
                    source: r.maybe(Awkward::text),
                    sensitivity: r.maybe(Awkward::number),
                    delay_ms: r.maybe(Awkward::number),
                    dynamics: r.maybe(Awkward::number),
                    lead_ms: None,
                },
                11 => Command::SaveScene { name: r.text() },
                12 => Command::RecallScene { id: scene },
                13 => Command::DeleteScene { id: scene },
                _ => Command::RenameShow { name: r.text() },
            };
            // Like the server, apply to a copy and keep it only on success.
            let mut next = show.clone();
            if apply(&mut next, &command).is_ok() {
                accepted += 1;
                show = next;
            }
            if let Err(problem) = show.validate() {
                panic!("{command:?} left the show invalid: {problem}");
            }
            let pinned = show
                .layers
                .iter()
                .filter(|l| show.layer_groups.iter().any(|g| Some(g.id) == l.group && g.pinned))
                .count();
            assert!(
                show.layers.len() - pinned <= MAX_LAYERS && pinned <= MAX_PINNED,
                "{command:?}"
            );
            assert!(show.scenes.iter().all(|s| s.layers.len() <= MAX_LAYERS), "{command:?}");
            assert!(show.scenes.len() <= MAX_SCENES);
            assert!(show.layer_groups.len() <= MAX_GROUPS && show.light_groups.len() <= MAX_GROUPS);
            assert!(show.bindings.len() <= MAX_BINDINGS);
            for layer in &show.layers {
                assert!((0.0..=1.0).contains(&layer.opacity), "{command:?}");
                assert!(
                    layer.targets.iter().all(|t| {
                        show.fixtures.iter().any(|f| f.id == *t) || show.light_groups.iter().any(|g| g.id == *t)
                    }),
                    "{command:?} left a target that does not exist"
                );
            }
            assert!((0.05..=1.0).contains(&show.master.limit), "{command:?}");
            assert!(
                show.bindings.iter().flat_map(|b| &b.key).all(|k| valid_key(k)),
                "{command:?}"
            );
            assert!((0.25..=4.0).contains(&show.live.speed), "{command:?}");
            assert!((0.0..=1.0).contains(&show.audio.dynamics), "{command:?}");
            assert!((1..=64).contains(&show.live.auto.every_bars), "{command:?}");
            assert!(
                show.bindings.iter().all(|b| b.action.allowed(b.mode) == b.mode),
                "{command:?} left a pad doing something its thing cannot"
            );
            for (i, b) in show.bindings.iter().enumerate() {
                // A key or a MIDI note may be used again on another page,
                // never by two pads that can be showing together.
                let clash = show.bindings[..i].iter().any(|x| {
                    let together = x.shares_a_page_with(b.page);
                    (together && b.key.is_some() && x.key == b.key)
                        || (together && b.midi.is_some() && x.midi == b.midi)
                        || x.action == b.action
                });
                assert!(!clash, "{command:?} left two keys for one thing, or one key for two");
                assert!(b.page <= PAGES, "{command:?}");
            }
            // Nothing dangles: every folder, group and key points at
            // something, and a folder's effects sit together. Mending a
            // show that needs no mending changes nothing.
            let mut mended = show.clone();
            mended.repair();
            assert_eq!(mended, show, "{command:?} left something for repair to fix");
            seen_folders |= !show.layer_groups.is_empty();
            seen_groups |= !show.light_groups.is_empty();
            seen_keys |= !show.bindings.is_empty();
        }
        assert!(
            seen_folders && seen_groups && seen_keys,
            "the new things were never exercised"
        );
        assert!(
            accepted > 2_000,
            "only {accepted} commands were accepted; the test is not exercising much"
        );
    }

    #[test]
    fn pinned_folders_have_their_own_smaller_limit() {
        let mut show = show_with_device();
        apply(
            &mut show,
            &Command::AddLayerGroup {
                name: "Live".into(),
                layer: None,
            },
        )
        .unwrap();
        let folder = show.layer_groups[0].id;
        let pin = |show: &mut Show, pinned| {
            apply(
                show,
                &Command::UpdateLayerGroup {
                    id: folder,
                    name: None,
                    enabled: None,
                    opacity: None,
                    pinned: Some(pinned),
                },
            )
        };
        let add = |show: &mut Show, group| {
            apply(
                show,
                &Command::AddLayer {
                    effect: "solid".into(),
                    group,
                    targets: None,
                },
            )
        };
        pin(&mut show, true).unwrap();
        for _ in 0..MAX_PINNED {
            add(&mut show, Some(folder)).unwrap();
        }
        assert!(add(&mut show, Some(folder)).unwrap_err().contains("pinned"));
        // The ordinary limit is separate: the stack can still fill up.
        while show.layers.len() < MAX_LAYERS + MAX_PINNED {
            add(&mut show, None).unwrap();
        }
        assert!(add(&mut show, None).is_err());
        // Unpinning would put too many effects in the ordinary part.
        assert!(pin(&mut show, false).is_err());
        assert!(show.layer_groups[0].pinned);
        // Pinned effects are always on top.
        assert!(show.layers[MAX_LAYERS..].iter().all(|l| l.group == Some(folder)));
    }

    #[test]
    fn a_palette_can_be_one_of_ours_or_colours_of_the_users_own() {
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        let set = |show: &mut Show, value: &str| {
            apply(
                show,
                &Command::SetParam {
                    layer,
                    param: "palette".into(),
                    value: ParamValue::Text(value.into()),
                },
            )
        };
        set(&mut show, "ocean").unwrap();
        // Stored tidied, so the same palette is always written the same way.
        set(&mut show, "#FF0000,#00ff00,#0000FF|loop").unwrap();
        assert_eq!(
            show.layers[0].params["palette"],
            ParamValue::Text("#ff0000,#00ff00,#0000ff|loop".into())
        );
        for bad in ["no-such-palette", "#ff0000", "#ff0000,red", "", "#ff0000,#00ff00|spin"] {
            assert!(set(&mut show, bad).is_err(), "{bad:?}");
        }
        let nine = ["#101010"; 9].join(",");
        assert!(set(&mut show, &nine).is_err());
        assert_eq!(
            show.layers[0].params["palette"],
            ParamValue::Text("#ff0000,#00ff00,#0000ff|loop".into()),
            "a refused value changes nothing"
        );
    }

    #[test]
    fn colour_pads_and_pages_of_pads() {
        let mut show = show_with_device();
        let colours = |show: &mut Show, name: &str, value: &str| {
            apply(
                show,
                &Command::AddColourPad {
                    name: name.into(),
                    value: value.into(),
                },
            )
        };
        colours(&mut show, "Neon", "neon").unwrap();
        colours(&mut show, "Flag", "#FF0000,#ffffff").unwrap();
        assert_eq!(show.live.swatches.len(), 2);
        assert_eq!(
            show.live.swatches[1].value, "#ff0000,#ffffff",
            "tidied like any palette"
        );
        assert!(
            colours(&mut show, "Again", "neon").is_err(),
            "one pad for one set of colours"
        );
        assert!(colours(&mut show, "Bad", "no-such").is_err());
        let pad = |show: &Show, n: usize| {
            let id = show.live.swatches[n].id;
            show.binding_for(Action::Colours { id }).unwrap().id
        };
        let (neon, flag) = (pad(&show, 0), pad(&show, 1));
        // Removing the pad removes the colours it stood for, in force or not.
        show.live.colours = Some(show.live.swatches[0].id);
        apply(&mut show, &Command::Unbind { id: neon }).unwrap();
        assert_eq!((show.live.swatches.len(), show.live.colours), (1, None));

        // Pages: the same key can be given to pads on different pages.
        let layer = show.layers[0].id;
        let bind = |show: &mut Show, action| {
            apply(
                show,
                &Command::Bind {
                    key: Some("KeyQ".into()),
                    label: "q".into(),
                    action,
                    mode: KeyMode::Toggle,
                },
            )
        };
        let page = |show: &mut Show, id, page| apply(show, &Command::SetPadPage { id, page });
        let swatch = show.live.swatches[0].id;
        bind(&mut show, Action::Layer { id: layer }).unwrap();
        let effect_pad = show.binding_for(Action::Layer { id: layer }).unwrap().id;
        page(&mut show, effect_pad, 1).unwrap();
        page(&mut show, flag, 2).unwrap();
        bind(&mut show, Action::Colours { id: swatch }).unwrap();
        let key = |show: &Show, id: u32| show.bindings.iter().find(|b| b.id == id).unwrap().key.clone();
        assert_eq!(key(&show, effect_pad).as_deref(), Some("KeyQ"), "page 1 keeps its Q");
        assert_eq!(
            key(&show, flag).as_deref(),
            Some("KeyQ"),
            "and page 2 has a Q of its own"
        );
        // Moved onto the same page, the pad that moved gives the key up.
        page(&mut show, flag, 1).unwrap();
        assert_eq!((key(&show, effect_pad).is_some(), key(&show, flag)), (true, None));
        // A pad on every page shares a page with all of them.
        page(&mut show, flag, 2).unwrap();
        bind(&mut show, Action::Colours { id: swatch }).unwrap();
        page(&mut show, flag, 0).unwrap();
        assert_eq!(key(&show, flag), None);
        assert!(page(&mut show, flag, 9).is_err());
        assert!(page(&mut show, 9999, 1).is_err());
        // Which page is showing.
        apply(&mut show, &Command::SetPage { page: 3 }).unwrap();
        assert_eq!(show.live.page, 3);
        assert!(apply(&mut show, &Command::SetPage { page: 0 }).is_err());
        assert!(apply(&mut show, &Command::SetPage { page: 5 }).is_err());
        let mut mended = show.clone();
        mended.repair();
        assert_eq!(mended, show);
    }

    #[test]
    fn an_effect_can_be_added_for_chosen_lights_in_one_step() {
        let mut show = Show::default();
        show.add_virtual(
            "a",
            &Shape::Strip {
                count: 4,
                reverse: false,
            },
            false,
        );
        show.add_virtual(
            "b",
            &Shape::Strip {
                count: 4,
                reverse: false,
            },
            false,
        );
        let (a, b) = (show.fixtures[0].id, show.fixtures[1].id);
        let add = |show: &mut Show, targets| {
            apply(
                show,
                &Command::AddLayer {
                    effect: "lf_energy".into(),
                    group: None,
                    targets,
                },
            )
        };
        add(&mut show, Some(vec![b])).unwrap();
        let layer = show.layers.last().unwrap();
        assert_eq!((layer.effect.as_str(), layer.targets.clone()), ("lf_energy", vec![b]));
        assert!(Show::layer_hits(layer, &show.fixtures[1]) && !Show::layer_hits(layer, &show.fixtures[0]));
        let count = show.layers.len();
        assert!(add(&mut show, Some(vec![a, 9999])).is_err());
        assert_eq!(show.layers.len(), count, "nothing added when a light is unknown");
        add(&mut show, None).unwrap();
        assert!(show.layers.last().unwrap().targets.is_empty());
    }

    #[test]
    fn a_strip_on_a_serial_port_is_added_and_its_port_and_speed_changed() {
        let mut show = Show::default();
        let add = |show: &mut Show, port: &str, baud: Option<u32>| {
            apply(
                show,
                &Command::AddSerial {
                    name: "Desk".into(),
                    port: port.into(),
                    baud,
                    shape: VirtualShape::Strip { count: 60 },
                },
            )
        };
        add(&mut show, "/dev/ttyUSB0", None).unwrap();
        let d = show.devices[0].clone();
        assert_eq!(
            (d.kind, d.address.as_str(), d.baud(), d.pixel_count),
            (DeviceKind::Serial, "/dev/ttyUSB0", 115_200, 60)
        );
        assert!(add(&mut show, "/dev/ttyUSB0", None).is_err(), "one light to a port");
        assert!(add(&mut show, "COM3", Some(9600)).is_err(), "only the speeds offered");
        assert!(add(&mut show, "rm -rf /", None).is_err());
        add(&mut show, "COM3", Some(921_600)).unwrap();
        let update = |id, address: Option<&str>, baud: Option<u32>, order: Option<ColourOrder>| Command::UpdateDevice {
            id,
            name: None,
            enabled: None,
            gamma: None,
            brightness: None,
            address: address.map(str::to_string),
            universe: None,
            order,
            max_milliamps: None,
            delay_ms: None,
            dither: None,
            baud,
        };
        apply(
            &mut show,
            &update(d.id, Some("/dev/ttyACM0"), Some(2_000_000), Some(ColourOrder::Grb)),
        )
        .unwrap();
        let d = show.devices[0].clone();
        assert_eq!(
            (d.address.as_str(), d.baud, d.order),
            ("/dev/ttyACM0", 2_000_000, ColourOrder::Grb)
        );
        assert!(
            apply(&mut show, &update(d.id, Some("COM3"), None, None)).is_err(),
            "taken by the other"
        );
        let mut mended = show.clone();
        mended.repair();
        assert_eq!(mended, show);
        // A WLED device has no speed.
        let mut wled = show_with_device();
        let id = wled.devices[0].id;
        assert!(apply(&mut wled, &update(id, None, Some(115_200), None)).is_err());
    }

    #[test]
    fn a_set_for_a_kind_of_music_is_added_and_used_once() {
        let mut show = show_with_device();
        apply(
            &mut show,
            &Command::AddPack {
                name: "Chill and lounge".into(),
            },
        )
        .unwrap();
        let set = show
            .scene_sets
            .iter()
            .find(|s| s.name == "Chill and lounge")
            .unwrap()
            .id;
        assert_eq!(show.live.scene_set, Some(set), "the new set is the one in use");
        assert_eq!(show.scenes.iter().filter(|s| s.set == Some(set)).count(), 6);
        assert!(
            apply(
                &mut show,
                &Command::AddPack {
                    name: "Chill and lounge".into()
                }
            )
            .is_err()
        );
        assert!(apply(&mut show, &Command::AddPack { name: "Polka".into() }).is_err());
        assert!(show.validate().is_ok());
    }

    #[test]
    fn kinds_of_scene_can_be_made_given_renamed_and_removed() {
        let mut show = Show::default();
        let a = show.save_scene("A");
        let b = show.save_scene("B");
        apply(&mut show, &Command::AddSceneKind { name: "Chorus".into() }).unwrap();
        assert!(
            apply(&mut show, &Command::AddSceneKind { name: "Chorus".into() }).is_err(),
            "names are not repeated"
        );
        let chorus = show.scene_kinds[0].id;
        apply(
            &mut show,
            &Command::SetSceneKind {
                scene: a,
                kind: Some(chorus),
            },
        )
        .unwrap();
        assert!(
            apply(
                &mut show,
                &Command::SetSceneKind {
                    scene: b,
                    kind: Some(9999)
                }
            )
            .is_err()
        );
        apply(
            &mut show,
            &Command::RenameSceneKind {
                id: chorus,
                name: "Big chorus".into(),
            },
        )
        .unwrap();
        assert_eq!(show.scene_kinds[0].name, "Big chorus");
        // A pad that steps through the kind goes when the kind does.
        apply(
            &mut show,
            &Command::Bind {
                key: None,
                label: String::new(),
                action: Action::NextOfKind { id: chorus },
                mode: KeyMode::Toggle,
            },
        )
        .unwrap();
        assert_eq!(show.scenes.iter().find(|s| s.id == a).unwrap().kind, Some(chorus));
        apply(&mut show, &Command::RemoveSceneKind { id: chorus }).unwrap();
        assert!(show.scene_kinds.is_empty());
        assert_eq!(show.scenes.iter().find(|s| s.id == a).unwrap().kind, None);
        assert!(
            show.bindings
                .iter()
                .all(|b| b.action != Action::NextOfKind { id: chorus })
        );
        // A file that names a kind that is not there is put right.
        show.scenes[0].kind = Some(4242);
        show.repair();
        assert_eq!(show.scenes[0].kind, None);
    }

    #[test]
    fn pads_can_be_grouped_and_the_live_view_arranged() {
        let mut show = Show::default();
        apply(
            &mut show,
            &Command::Bind {
                key: None,
                label: String::new(),
                action: Action::Stop,
                mode: KeyMode::Toggle,
            },
        )
        .unwrap();
        let pad = show.bindings[0].id;
        let section = |show: &mut Show, id, name: &str| {
            apply(
                show,
                &Command::SetPadSection {
                    id,
                    section: name.into(),
                },
            )
        };
        section(&mut show, pad, "  Flashes \u{7} ").unwrap();
        assert_eq!(show.bindings[0].section, "Flashes");
        section(&mut show, pad, &"x".repeat(100)).unwrap();
        assert_eq!(show.bindings[0].section.len(), MAX_SECTION_NAME);
        section(&mut show, pad, "").unwrap();
        assert_eq!(show.bindings[0].section, "");
        assert!(section(&mut show, 9999, "Flashes").is_err());

        let arrange = |show: &mut Show, panels: &[&str]| {
            apply(
                show,
                &Command::ArrangeLive {
                    panels: panels.iter().map(|p| (*p).to_string()).collect(),
                },
            )
        };
        // Named twice counts once; a panel that does not exist is refused.
        arrange(&mut show, &["song", "scenes", "song", "pads"]).unwrap();
        assert_eq!(show.live.panels, ["song", "scenes", "pads"]);
        assert!(arrange(&mut show, &["scenes", "lasers"]).is_err());
        assert_eq!(show.live.panels, ["song", "scenes", "pads"]);
        // The usual ones in the usual order are kept as "not arranged",
        // and so is an empty list.
        arrange(&mut show, &LIVE_PANELS[..DEFAULT_LIVE_PANELS]).unwrap();
        assert!(show.live.panels.is_empty());
        arrange(&mut show, &["scenes"]).unwrap();
        arrange(&mut show, &[]).unwrap();
        assert!(show.live.panels.is_empty());
        // A file edited by hand is put right.
        show.live.panels = vec!["scenes".into(), "nope".into(), "scenes".into()];
        show.bindings[0].section = "y".repeat(60);
        show.repair();
        assert_eq!(show.live.panels, ["scenes"]);
        assert_eq!(show.bindings[0].section.len(), MAX_SECTION_NAME);
    }

    #[test]
    fn a_slider_can_follow_a_source_and_be_let_go() {
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        let link = |show: &mut Show, param: &str, source, amount| {
            apply(
                show,
                &Command::SetLink {
                    layer,
                    param: param.into(),
                    source,
                    amount,
                    smooth: None,
                },
            )
        };
        // The default effect has a speed; anything has a strength.
        link(&mut show, "speed", Source::Bass, 0.4).unwrap();
        link(&mut show, "opacity", Source::Fader { n: 1 }, -5.0).unwrap();
        assert_eq!(show.layers[0].links.len(), 2);
        assert_eq!(show.layers[0].links[1].amount, -1.0, "amounts are kept in range");
        // The same slider again replaces what it follows.
        link(&mut show, "speed", Source::Wave { beats: 1000.0 }, 0.2).unwrap();
        assert_eq!(show.layers[0].links.len(), 2);
        assert_eq!(show.layers[0].links[0].source, Source::Wave { beats: 64.0 });
        // Things that are not sliders, and faders that do not exist, are refused.
        assert!(link(&mut show, "palette", Source::Bass, 0.5).is_err());
        assert!(link(&mut show, "nope", Source::Bass, 0.5).is_err());
        assert!(link(&mut show, "speed", Source::Fader { n: 0 }, 0.5).is_err());
        assert!(link(&mut show, "speed", Source::Fader { n: 5 }, 0.5).is_err());
        assert!(link(&mut show, "speed", Source::Bass, f32::NAN).is_err());
        assert!(
            apply(
                &mut show,
                &Command::SetLink {
                    layer: 9999,
                    param: "speed".into(),
                    source: Source::Bass,
                    amount: 0.5,
                    smooth: None,
                }
            )
            .is_err()
        );
        // The wire format the UI sends.
        let sent =
            parse(r#"{"type":"set_link","layer":1,"param":"speed","source":{"type":"wave","beats":8},"amount":0.5}"#);
        assert!(matches!(
            sent,
            Command::SetLink {
                source: Source::Wave { .. },
                ..
            }
        ));
        let sent = parse(r#"{"type":"set_link","layer":1,"param":"speed","source":{"type":"fader","n":2},"amount":1}"#);
        assert!(matches!(
            sent,
            Command::SetLink {
                source: Source::Fader { n: 2 },
                ..
            }
        ));

        // Changing the effect drops links to the old effect's sliders, not the one to its strength.
        apply(
            &mut show,
            &Command::UpdateLayer {
                id: layer,
                effect: Some("solid".into()),
                opacity: None,
                blend: None,
                enabled: None,
                targets: None,
                each: None,
                only: None,
                angle: None,
                spin: None,
                turns: None,
                mirror: None,
                repeat: None,
                kaleido: None,
                spread: None,
                hue: None,
                chain: None,
                blocks: None,
                slide: None,
                blur: None,
            },
        )
        .unwrap();
        assert_eq!(show.layers[0].links.len(), 1);
        assert_eq!(show.layers[0].links[0].param, "opacity");
        // Letting go, and resetting, clear them.
        apply(
            &mut show,
            &Command::RemoveLink {
                layer,
                param: "opacity".into(),
            },
        )
        .unwrap();
        assert!(show.layers[0].links.is_empty());
        link(&mut show, "opacity", Source::Level, 0.5).unwrap();
        apply(&mut show, &Command::ResetParams { layer }).unwrap();
        assert!(show.layers[0].links.is_empty());

        // Faders: four of them, kept between nothing and full.
        let fader = |show: &mut Show, n, value| apply(show, &Command::SetFader { n, value });
        fader(&mut show, 1, 0.5).unwrap();
        fader(&mut show, 4, 7.0).unwrap();
        assert_eq!(show.live.faders, [0.5, 0.0, 0.0, 1.0]);
        assert!(fader(&mut show, 0, 0.5).is_err());
        assert!(fader(&mut show, 5, 0.5).is_err());
        assert!(fader(&mut show, 2, f32::NAN).is_err());

        // No more than eight on one effect.
        let mut show = show_with_device();
        let layer = show.layers[0].id;
        show.layers[0].links = (0..MAX_LINKS)
            .map(|i| Link {
                param: format!("made_up_{i}"),
                source: Source::Bass,
                amount: 0.1,
                smooth: 0.0,
            })
            .collect();
        assert!(
            apply(
                &mut show,
                &Command::SetLink {
                    layer,
                    param: "speed".into(),
                    source: Source::Bass,
                    amount: 0.5,
                    smooth: None,
                }
            )
            .is_err()
        );
    }

    fn calm_id(show: &Show) -> u32 {
        show.scenes.iter().find(|s| s.name == "Sunset").unwrap().id
    }

    #[test]
    fn a_show_begins_set_up_for_the_people_it_is_for() {
        let begin = |kind, demo| {
            let mut show = Show::default();
            apply(&mut show, &Command::Begin { kind, demo }).unwrap();
            show
        };
        // A room: demo lights, its scenes, autopilot, and the first look playing.
        let mut show = begin(Kind::Room, true);
        assert_eq!((show.kind, show.devices.len()), (Kind::Room, 3));
        let looks = Kind::Room.looks();
        assert_eq!(
            show.scenes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            looks,
            "its own scenes, in its own order"
        );
        assert!(show.live.auto.enabled);
        assert_eq!(
            show.current_scene(),
            Some(show.scenes[0].id),
            "the first look is playing"
        );
        assert!(
            show.flash.on() && !show.flash.decided,
            "the flash choice is still to be made"
        );
        assert!(show.bindings.iter().all(|b| matches!(b.action, Action::Scene { .. })));
        // Doing it again changes nothing.
        let before = show.clone();
        apply(
            &mut show,
            &Command::Begin {
                kind: Kind::Room,
                demo: true,
            },
        )
        .unwrap();
        assert_eq!(show, before);

        // When the music stops, a room waits in its calm scene.
        let calm = show.scenes.iter().find(|s| s.name == "Sunset").unwrap();
        assert_eq!(show.live.idle.scene, Some(calm.id));
        assert_eq!(calm.mood, Mood::Calm);
        assert_eq!(
            show.scenes.iter().find(|s| s.name == "Peak time").unwrap().mood,
            Mood::Big
        );
        // Which a command can change, or switch off; a scene that is gone is refused.
        let fire = show.scenes.iter().find(|s| s.name == "Riff").unwrap().id;
        let idle = |show: &mut Show, scene, after| apply(show, &Command::SetIdle { scene, after });
        idle(&mut show, Some(fire), Some(1.0)).unwrap();
        assert_eq!((show.live.idle.scene, show.live.idle.after), (Some(fire), 3.0));
        assert!(idle(&mut show, Some(9999), None).is_err());
        assert!(idle(&mut show, Some(fire), Some(f32::NAN)).is_err());
        // Deleting the scene the lights wait in switches the waiting off.
        apply(&mut show, &Command::DeleteScene { id: fire }).unwrap();
        assert_eq!(show.live.idle.scene, None);
        idle(&mut show, None, Some(45.0)).unwrap();
        assert_eq!(show.live.idle.after, 45.0);
        let calm = calm_id(&show);
        apply(
            &mut show,
            &Command::SetSceneMood {
                id: calm,
                mood: Mood::Any,
            },
        )
        .unwrap();
        assert_eq!(show.scenes.iter().find(|s| s.name == "Sunset").unwrap().mood, Mood::Any);
        assert!(
            apply(
                &mut show,
                &Command::SetSceneMood {
                    id: 9999,
                    mood: Mood::Big
                }
            )
            .is_err()
        );

        // A light show for passers-by: slower, and no demo lights unless asked.
        let show = begin(Kind::Display, false);
        assert_eq!(show.devices.len(), 0);
        assert_eq!(show.scenes.len(), Kind::Display.looks().len());
        assert_eq!(show.scenes[0].name, "Fairy lights");
        assert!(show.live.fade >= 1.5 && show.live.auto.every_bars >= 16);
        assert!(show.flash.on());

        // A dance floor: the limit off, pads to play, changes on the beat.
        let mut show = begin(Kind::Club, true);
        assert!(!show.flash.on() && show.flash.decided);
        assert_eq!(show.live.launch, Launch::Beat);
        // Strip effects go on the strips and matrix effects on the matrix.
        let drop = show.scenes.iter().find(|s| s.name == "The drop").unwrap();
        let only = |effect: &str| drop.layers.iter().find(|l| l.effect == effect).unwrap().only;
        assert_eq!((only("lf_multibar"), only("beams")), (Only::Any, Only::Matrices));
        let live: Vec<&str> = show
            .layers
            .iter()
            .filter(|l| l.group.is_some())
            .filter_map(|l| l.name.as_deref())
            .collect();
        assert_eq!(live, ["White flash", "Strobe", "Pulse", "Lightning"]);
        for action in [
            Action::Stop,
            Action::TapTempo,
            Action::Hit,
            Action::NextScene,
            Action::Pause,
        ] {
            assert!(show.binding_for(action).is_some_and(|b| b.key.is_some()), "{action:?}");
        }
        let mut mended = show.clone();
        mended.repair();
        assert_eq!(mended, show);
        // Again: no second set of pads.
        let pads = show.bindings.len();
        apply(
            &mut show,
            &Command::Begin {
                kind: Kind::Club,
                demo: false,
            },
        )
        .unwrap();
        assert_eq!(show.bindings.len(), pads);
        assert_eq!(show.layers.iter().filter(|l| l.effect == "lightning").count(), 1);

        // Blank: the kind is noted and nothing else happens.
        let show = begin(Kind::Custom, false);
        assert_eq!((show.scenes.len(), show.devices.len()), (0, 0));
        assert!(!show.live.auto.enabled);

        // The starter scenes can be added to a show that has its own.
        let mut own = show_with_device();
        apply(&mut own, &Command::SaveScene { name: "Mine".into() }).unwrap();
        apply(&mut own, &Command::AddLooks).unwrap();
        assert_eq!(own.scenes.len(), Kind::Custom.looks().len() + 1);
        assert_eq!(own.scenes[0].name, "Mine");
        assert!(!own.live.auto.enabled, "adding scenes does not switch autopilot on");
    }

    #[test]
    fn layer_count_is_capped() {
        let mut show = show_with_device();
        while show.layers.len() < MAX_LAYERS {
            apply(&mut show, &parse(r#"{"type":"add_layer","effect":"solid"}"#)).unwrap();
        }
        assert!(apply(&mut show, &parse(r#"{"type":"add_layer","effect":"solid"}"#)).is_err());
    }
}
