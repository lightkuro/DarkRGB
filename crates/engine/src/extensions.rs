//! Extensions: optional parts of darkRGB that can be switched off on their
//! own (Settings, Extensions), for when one causes trouble on a computer.
//!
//! Each is on unless switched off, but for AI assistants, which are off
//! until switched on. Switched off, it stops what it does in
//! the background, its commands are refused, and the UI leaves it out; the
//! rest of darkRGB works without it. The choice belongs to the computer
//! darkRGB runs on: it is kept with the library (`Saved::extensions_off`
//! and `extensions_on`, by name, so a name a later version adds or drops is harmless) and only
//! that computer may change it.

use serde::{Deserialize, Serialize};

/// One optional part of darkRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extension {
    /// Finding WLED lights on the network by themselves (mDNS).
    Discovery,
    /// Listening to MIDI controllers.
    Midi,
    /// Lights in and around a computer, through an OpenRGB server.
    #[serde(rename = "openrgb")]
    OpenRgb,
    /// Strips on a USB cable (serial, Adalight).
    Serial,
    /// Other devices opening darkRGB over Tailscale.
    Tailscale,
    /// The Beat This! beat finder, fetched on request.
    BeatThis,
    /// Looking up a song's tempo at GetSongBPM.
    TempoLookup,
    /// A WLED light's own page in a window of the desktop app.
    LightPages,
    /// Test patterns for finding and wiring LEDs.
    TestPatterns,
    /// AI assistants making scenes and layouts, over MCP.
    Assistants,
}

impl Extension {
    pub const ALL: [Extension; 10] = [
        Extension::Discovery,
        Extension::Midi,
        Extension::OpenRgb,
        Extension::Serial,
        Extension::Tailscale,
        Extension::BeatThis,
        Extension::TempoLookup,
        Extension::LightPages,
        Extension::TestPatterns,
        Extension::Assistants,
    ];

    /// The name it is kept and sent by.
    pub fn id(self) -> &'static str {
        match self {
            Extension::Discovery => "discovery",
            Extension::Midi => "midi",
            Extension::OpenRgb => "openrgb",
            Extension::Serial => "serial",
            Extension::Tailscale => "tailscale",
            Extension::BeatThis => "beat_this",
            Extension::TempoLookup => "tempo_lookup",
            Extension::LightPages => "light_pages",
            Extension::TestPatterns => "test_patterns",
            Extension::Assistants => "assistants",
        }
    }

    /// Whether it is on until someone chooses otherwise. Another program
    /// changing the show is something to ask for, not to find.
    pub fn usually_on(self) -> bool {
        self != Extension::Assistants
    }

    fn bit(self) -> u32 {
        1 << Extension::ALL.iter().position(|e| *e == self).unwrap_or(0)
    }

    /// What is said when something it does is asked for while it is off.
    pub fn off_message(self) -> String {
        let what = match self {
            Extension::Discovery => "Finding WLED lights by themselves",
            Extension::Midi => "MIDI controllers",
            Extension::OpenRgb => "OpenRGB lights",
            Extension::Serial => "USB strips",
            Extension::Tailscale => "Tailscale",
            Extension::BeatThis => "Beat This!",
            Extension::TempoLookup => "Tempo lookup",
            Extension::LightPages => "WLED page windows",
            Extension::TestPatterns => "Test patterns",
            Extension::Assistants => "AI assistants",
        };
        let verb = if matches!(
            self,
            Extension::Midi | Extension::OpenRgb | Extension::Serial | Extension::Assistants
        ) {
            "are"
        } else {
            "is"
        };
        format!("{what} {verb} switched off in Settings, Extensions")
    }
}

/// Which extensions are on: kept as those that are not as they usually
/// are, a bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switched(u32);

impl Switched {
    /// Every extension as it is until someone chooses.
    pub const USUAL: Switched = Switched(0);

    /// From the names kept with the library: those switched off, and
    /// those switched on that usually are not. Names it does not know are
    /// left out.
    pub fn from_ids(off: &[String], on: &[String]) -> Self {
        let bits = Extension::ALL
            .iter()
            .filter(|e| if e.usually_on() { off } else { on }.iter().any(|name| name == e.id()))
            .fold(0, |bits, e| bits | e.bit());
        Switched(bits)
    }

    /// The names of those switched off, and of those switched on that
    /// usually are not, each in a fixed order.
    pub fn ids(self) -> (Vec<String>, Vec<String>) {
        let changed = |usually_on: bool| {
            Extension::ALL
                .iter()
                .filter(|e| e.usually_on() == usually_on && self.on(**e) != usually_on)
                .map(|e| e.id().to_string())
                .collect()
        };
        (changed(true), changed(false))
    }

    pub fn on(self, extension: Extension) -> bool {
        (self.0 & extension.bit() == 0) == extension.usually_on()
    }

    #[must_use]
    pub fn with(self, extension: Extension, on: bool) -> Self {
        if on == extension.usually_on() {
            Switched(self.0 & !extension.bit())
        } else {
            Switched(self.0 | extension.bit())
        }
    }

    /// Each extension by name, and whether it is on: for the UI.
    pub fn to_json(self) -> serde_json::Value {
        Extension::ALL
            .iter()
            .map(|e| (e.id().to_string(), serde_json::Value::Bool(self.on(*e))))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_extension_is_on_until_switched_off_and_kept_by_name() {
        // All but one: AI assistants are for asking for.
        for e in Extension::ALL {
            assert_eq!(Switched::USUAL.on(e), e != Extension::Assistants);
        }
        let off = Switched::USUAL
            .with(Extension::Midi, false)
            .with(Extension::OpenRgb, false);
        assert!(!off.on(Extension::Midi) && !off.on(Extension::OpenRgb) && off.on(Extension::Discovery));
        assert_eq!(off.ids(), (vec!["midi".to_string(), "openrgb".to_string()], vec![]));
        let again = |s: Switched| Switched::from_ids(&s.ids().0, &s.ids().1);
        assert_eq!(again(off), off);
        assert_eq!(off.with(Extension::Midi, true).ids().0, vec!["openrgb".to_string()]);
        // The one that is usually off is kept by being on.
        let asked = off.with(Extension::Assistants, true);
        assert!(asked.on(Extension::Assistants) && !asked.on(Extension::Midi));
        assert_eq!(asked.ids().1, vec!["assistants".to_string()]);
        assert_eq!(again(asked), asked);
        assert_eq!(asked.with(Extension::Assistants, false), off);
        // A name a later version added, or one that no longer exists, does no harm.
        let kept = vec!["midi".to_string(), "holograms".to_string()];
        assert_eq!(
            Switched::from_ids(&kept, &kept),
            Switched::USUAL.with(Extension::Midi, false)
        );
        // Every extension has a name of its own, and serde uses the same names.
        for e in Extension::ALL {
            assert_eq!(
                serde_json::to_value(e).unwrap(),
                serde_json::Value::String(e.id().into())
            );
            assert_eq!(Extension::ALL.iter().filter(|o| o.id() == e.id()).count(), 1);
        }
        let json = off.to_json();
        assert_eq!(
            (json["midi"].as_bool(), json["discovery"].as_bool()),
            (Some(false), Some(true))
        );
        assert!(Extension::Midi.off_message().contains("are switched off"));
        assert!(Extension::BeatThis.off_message().contains("is switched off"));
    }
}
