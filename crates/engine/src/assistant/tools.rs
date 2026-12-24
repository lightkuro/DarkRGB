//! What an assistant can do: look at the show, make scenes, sets, patterns
//! and layouts, and check them. Everything is named the way a person sees
//! it, never by number, and what cannot be done is said in words the
//! assistant can act on.
//!
//! Changes go through the same checks as the interface's own and are one
//! step of undo each. What is not here is on purpose: the flash limit,
//! updates, files, songs, other devices and extensions stay with the
//! person, and lights' network addresses are never given out.

use std::sync::Arc;

use darkrgb_core::effect::OLDER;
use darkrgb_core::show::mend_links;
use darkrgb_core::{
    Blend, Fixture, Layer, Link, Mirror, Mood, Only, ParamKind, ParamSpec, ParamValue, Rgb, Scene, SceneSet, Shape,
    Show, Source, color, effects, formula,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::rehearsal::{self, Conditions, Rehearsal};
use super::shapes;
use crate::app::Shared;
use crate::commands::{self, Command, VirtualShape};
use crate::live::Run;

/// What a tool gives back.
#[derive(Debug, Default)]
pub struct Reply {
    pub text: String,
    /// A PNG.
    pub picture: Option<Vec<u8>>,
}

impl Reply {
    fn words(text: impl Into<String>) -> Result<Self, String> {
        Ok(Self {
            text: text.into(),
            picture: None,
        })
    }
}

/// The most effects in a scene an assistant makes. More is allowed by
/// hand; it is never needed for one look.
const MAX_EFFECTS: usize = 12;
/// The most scenes in one call.
const MAX_AT_ONCE: usize = 24;
/// The most LEDs a scene is tried on. A rehearsal of more would keep the
/// computer from its real work.
const MAX_REHEARSED: usize = 20_000;

/// Runs a tool. Blocks while a scene is being rehearsed.
pub fn call(shared: &Arc<Shared>, tool: &str, given: Value) -> Result<Reply, String> {
    let given = loosen(given);
    match tool {
        "get_show" => get_show(shared, read(given)?),
        "list_effects" => list_effects(read(given)?),
        "describe_effects" => describe_effects(read(given)?),
        "list_palettes" => list_palettes(shared),
        "check_formula" => check_formula(read(given)?),
        "preview" => preview(shared, read(given)?),
        "create_scenes" => create_scenes(shared, read(given)?),
        "set_layout" => set_layout(shared, read(given)?),
        "check_show" => check_show(shared, read(given)?),
        "save_palette" => save_palette(shared, read(given)?),
        "remove" => remove(shared, read(given)?),
        "play" => play(shared, read(given)?),
        "undo" => undo(shared),
        _ => Err(format!("there is no tool called {tool:?}")),
    }
}

/// Smaller models often write a list or an object as text. Reads those
/// back, and leaves everything else as it is.
fn loosen(given: Value) -> Value {
    match given {
        Value::Object(fields) => fields
            .into_iter()
            .map(|(key, value)| {
                let value = match &value {
                    Value::String(text) if text.trim_start().starts_with(['[', '{']) => {
                        serde_json::from_str(text).unwrap_or(value)
                    }
                    _ => value,
                };
                (key, value)
            })
            .collect::<Map<_, _>>()
            .into(),
        Value::Null => json!({}),
        other => other,
    }
}

fn read<T: DeserializeOwned>(given: Value) -> Result<T, String> {
    serde_json::from_value(given).map_err(|e| format!("that call is not right: {e}"))
}

/// The list of tools, as MCP describes them.
pub fn list() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let number = |about: &str| json!({ "type": "number", "description": about });
    let yes = |about: &str| json!({ "type": "boolean", "description": about });
    let names = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "description": about });
    let effect = json!({
        "type": "object",
        "properties": {
            "effect": text("Name of an effect from list_effects, such as \"Sine wave\" or \"Formula\"."),
            "settings": {
                "type": "object",
                "description": "Settings from describe_effects, by name. A palette is a name from list_palettes or a list of 2 to 8 colours like [\"#ff0000\", \"#0000ff\"]. Left out, a setting keeps its usual value.",
                "additionalProperties": true
            },
            "strength": number("0 to 1. Usually 1."),
            "blend": { "type": "string", "enum": ["normal", "add", "lighten", "multiply"], "description": "How it mixes with the effects before it. Usually normal for the first and add for the rest." },
            "lights": names("Names of the lights or groups it plays on. Left out: all of them."),
            "only": { "type": "string", "enum": ["any", "strips", "matrices"] },
            "each_light": yes("Draw the whole pattern on every light, rather than once across all of them."),
            "angle": number("Degrees the pattern is turned."),
            "spin": number("Degrees a second it keeps turning."),
            "mirror": { "type": "string", "enum": ["off", "across", "down", "both"] },
            "repeat": { "type": "integer", "description": "Copies side by side, 1 to 8." },
            "hue": number("Degrees its colours are shifted round the colour wheel."),
            "follow": {
                "type": "array",
                "description": "Settings that move with the music.",
                "items": {
                    "type": "object",
                    "properties": {
                        "setting": text("A number setting of the effect, or \"strength\", \"hue\" or \"angle\"."),
                        "source": { "type": "string", "enum": ["level", "bass", "mid", "high", "beat", "hit", "energy", "note", "wave", "ramp", "square", "random"] },
                        "amount": number("-1 to 1: how far it moves, as a share of its range."),
                        "beats": number("For wave, ramp, square and random: beats a cycle takes.")
                    },
                    "required": ["setting", "source", "amount"]
                }
            }
        },
        "required": ["effect"]
    });
    let effects = json!({
        "type": "array",
        "items": effect,
        "description": "The first is the base; each one after is drawn over it. One to three is usual."
    });
    let object = |properties: Value, required: Value| json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false });
    let tool = |name: &str, title: &str, description: &str, schema: Value, reads: bool, destroys: bool| {
        json!({
            "name": name,
            "title": title,
            "description": description,
            "inputSchema": schema,
            "annotations": {
                "title": title,
                "readOnlyHint": reads,
                "destructiveHint": destroys,
                "openWorldHint": false
            }
        })
    };
    json!([
        tool(
            "get_show",
            "Look at the show",
            "What is in the show now: lights and where they are, groups, scenes, sets, and what is playing. Give a scene's name to get its effects written the way create_scenes takes them, ready to change and send back.",
            object(json!({ "scene": text("A scene to describe in full.") }), json!([])),
            true,
            false
        ),
        tool(
            "list_effects",
            "List effects",
            "The effects there are, each in a line. Use describe_effects for their settings.",
            object(
                json!({ "search": text("Only effects with this in their name, description or section.") }),
                json!([])
            ),
            true,
            false
        ),
        tool(
            "describe_effects",
            "Describe effects",
            "Every setting of some effects, with its range and usual value. For \"Formula\" this includes the whole formula language.",
            object(
                json!({ "effects": names("Up to 8 names from list_effects.") }),
                json!(["effects"])
            ),
            true,
            false
        ),
        tool(
            "list_palettes",
            "List palettes",
            "The built-in palettes and the person's own, with their colours.",
            object(json!({}), json!([])),
            true,
            false
        ),
        tool(
            "check_formula",
            "Try a formula",
            "Test a formula for the Formula effect before using it: says what is wrong with it, or shows its values across the lights as the beat passes.",
            object(
                json!({ "formula": text("Such as wave(x * 2 - beat)") }),
                json!(["formula"])
            ),
            true,
            false
        ),
        tool(
            "preview",
            "Preview and check",
            "Play a saved scene or a draft off to the side, without changing the show or the lights. Returns a picture of it over a few beats and checks it: lights left dark, nothing moving, too much white, flashing over the limit. Use it on a draft before create_scenes, and fix what it finds.",
            object(
                json!({
                    "scene": text("A saved scene's name. Or give effects."),
                    "effects": effects,
                    "music": yes("With made-up music (usual) or in silence."),
                    "bpm": number("Tempo, 40 to 250. Usually 120."),
                    "beats": { "type": "integer", "description": "How long, 1 to 32 beats. Usually 4; use 16 for slow patterns." },
                    "picture": yes("False gives colours in words in place of a picture, for models that cannot see.")
                }),
                json!([])
            ),
            true,
            false
        ),
        tool(
            "create_scenes",
            "Create scenes",
            "Save one or more scenes, and file them in a set if one is named (made if it is new). Nothing changes on the lights until a scene is played. A good set has six: two calm, two steady, two big.",
            object(
                json!({
                    "scenes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": text("Short, its own in the show."),
                                "mood": { "type": "string", "enum": ["any", "calm", "steady", "big"], "description": "The parts of a song it suits. Autopilot chooses by this." },
                                "effects": effects
                            },
                            "required": ["name", "effects"]
                        }
                    },
                    "set": text("Name of the set to file them in."),
                    "replace": yes("Change scenes that already have these names. Otherwise a name in use is refused.")
                }),
                json!(["scenes"])
            ),
            false,
            false
        ),
        tool(
            "set_layout",
            "Lay out lights",
            "Add planned lights, and move, turn, resize or bend lights there are. x goes right and y goes DOWN, in stage units: a new straight strip is 1 wide. A light not in the show yet is added as a preview-only light, which the person can connect to hardware later. Returns a picture of the layout. Use try_only to see it first.",
            object(
                json!({
                    "lights": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": text("A light in the show, or a new name."),
                                "leds": { "type": "integer", "description": "A strip's number of LEDs. Needed for a new strip." },
                                "columns": { "type": "integer", "description": "For a matrix, with rows." },
                                "rows": { "type": "integer" },
                                "x": number("Its middle."),
                                "y": number("Its middle; larger is lower."),
                                "width": number("In stage units."),
                                "height": number("For a bent strip. A matrix keeps its LEDs square if this is left out."),
                                "rotation": number("Degrees, clockwise."),
                                "shape": { "type": "string", "enum": shapes::NAMES, "description": "For a strip: the line its LEDs follow inside its width and height." },
                                "points": { "type": "array", "description": "For a strip: 2 to 64 corners it runs through, first LED first, as [x, y] in stage units. In place of x, y, width, height and shape.", "items": { "type": "array", "items": { "type": "number" } } },
                                "closed": yes("The points run on from the last to the first."),
                                "group": text("Group to put it in, made if new.")
                            },
                            "required": ["name"]
                        }
                    },
                    "try_only": yes("Show the picture and change nothing.")
                }),
                json!(["lights"])
            ),
            false,
            false
        ),
        tool(
            "check_show",
            "Check the show",
            "Test saved scenes: plays each off to the side and lists problems, such as lights left dark, flashing over the limit, or effects aimed at lights that are gone. Also checks the layout. Use it after making a set.",
            object(
                json!({ "scenes": names("Only these. Left out: all of them.") }),
                json!([])
            ),
            true,
            false
        ),
        tool(
            "save_palette",
            "Save a palette",
            "Keep a palette on this computer for the person to use in any show.",
            object(
                json!({
                    "name": text("Its name. One already kept under it is replaced."),
                    "colours": names("2 to 8 colours like #ff8800."),
                    "loops": yes("The last colour blends back into the first, for patterns that go round.")
                }),
                json!(["name", "colours"])
            ),
            false,
            false
        ),
        tool(
            "remove",
            "Remove things",
            "Remove scenes, sets (their scenes stay), lights or groups (their lights stay), by name. Only when the person asked. Can be undone.",
            object(
                json!({
                    "scenes": names("Scenes."), "sets": names("Sets."), "lights": names("Lights."), "groups": names("Groups.")
                }),
                json!([])
            ),
            false,
            true
        ),
        tool(
            "play",
            "Play on the lights",
            "Change what the real lights do: play a scene, play, pause or stop the show, or set the brightness. Only when the person wants to see it.",
            object(
                json!({
                    "scene": text("A scene to switch to."),
                    "run": { "type": "string", "enum": ["playing", "paused", "stopped"], "description": "Stopped is dark." },
                    "brightness": number("0 to 1, for the whole show.")
                }),
                json!([])
            ),
            false,
            false
        ),
        tool(
            "undo",
            "Undo",
            "Take back your own last change to the show. The person's changes are never undone.",
            object(json!({}), json!([])),
            false,
            false
        ),
    ])
}

/// What an assistant is told about darkRGB when it connects.
pub const INSTRUCTIONS: &str = "\
darkRGB drives LED strips and matrices in time with music. A scene is a stack of one to three effects; a set is \
scenes that go together; a layout is where the lights are.\n\
To make something: 1) get_show for the lights there are. 2) list_effects, then describe_effects for the ones you \
want. 3) preview a draft, look at the picture and its checks, and fix what they find. 4) create_scenes. \
5) check_show once a set is done.\n\
For a pattern no effect has, use the effect \"Formula\": describe_effects explains the language and check_formula \
tests one.\n\
Changes are saved at once and can be undone. Nothing you save changes the lights until play is used, so say what you \
made and offer to play it. Fast flashing can harm people with photosensitive epilepsy: keep within the flash limit \
the checks report.";

/// A number to three places, for reading: 1.2, not 1.2000000476837158.
fn tidy(n: f32) -> f64 {
    (n as f64 * 1000.0).round() / 1000.0
}

// ------------------------------------------------------ Finding by name

/// Letters and digits only, small: how names are compared.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Finds something by its name: exactly, or by its letters alone. What it
/// says when there is none lists what there is.
fn named<'a, T>(items: &'a [T], name_of: impl Fn(&T) -> &str, wanted: &str, what: &str) -> Result<&'a T, String> {
    let exact = || items.iter().find(|i| name_of(i) == wanted);
    let near = || items.iter().find(|i| plain(name_of(i)) == plain(wanted));
    exact().or_else(near).ok_or_else(|| {
        if items.is_empty() {
            return format!("there is no {what} called {wanted:?}; there are none yet");
        }
        let there: Vec<&str> = items.iter().take(60).map(&name_of).collect();
        format!("there is no {what} called {wanted:?}; there are: {}", there.join(", "))
    })
}

fn effect_named(wanted: &str) -> Result<&'static darkrgb_core::effect::EffectDef, String> {
    let all = effects::registry();
    if let Some(def) = all
        .iter()
        .find(|d| d.info.id == wanted || plain(d.info.name) == plain(wanted))
    {
        return Ok(def);
    }
    // The nearest few: those sharing a word with what was asked for.
    let words: Vec<String> = wanted.split_whitespace().map(plain).filter(|w| w.len() > 2).collect();
    let near: Vec<&str> = all
        .iter()
        .filter(|d| words.iter().any(|w| plain(d.info.name).contains(w.as_str())))
        .map(|d| d.info.name)
        .take(8)
        .collect();
    Err(if near.is_empty() {
        format!("there is no effect called {wanted:?}; list_effects has them all")
    } else {
        format!("there is no effect called {wanted:?}; near it are: {}", near.join(", "))
    })
}

/// A light or a group of lights, by name.
fn target_named(show: &Show, wanted: &str) -> Result<u32, String> {
    if let Ok(group) = named(&show.light_groups, |g| &g.name, wanted, "group") {
        return Ok(group.id);
    }
    named(&show.fixtures, |f| &f.name, wanted, "light").map(|f| f.id)
}

fn one_of<T: Copy>(wanted: &str, what: &str, options: &[(&str, T)]) -> Result<T, String> {
    options
        .iter()
        .find(|(name, _)| plain(name) == plain(wanted))
        .map(|(_, value)| *value)
        .ok_or_else(|| {
            let names: Vec<&str> = options.iter().map(|(name, _)| *name).collect();
            format!("{what} is one of {}, not {wanted:?}", names.join(", "))
        })
}

// ------------------------------------------------------------- Settings

/// How a choice compares: "1/2x", "0.5" and "½×" are all the same.
fn choice_key(text: &str) -> String {
    let mut key: String = text
        .to_lowercase()
        .replace('½', "0.5")
        .replace('¼', "0.25")
        .replace('⅛', "0.125")
        .replace("1/2", "0.5")
        .replace("1/4", "0.25")
        .replace("1/8", "0.125");
    key.retain(|c| c.is_alphanumeric() || c == '.');
    if let Some(number) = key.strip_suffix('x').filter(|n| n.parse::<f64>().is_ok()) {
        key = number.to_string();
    }
    key
}

fn hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().trim_start_matches('#');
    let full = if digits.chars().count() == 3 {
        digits.chars().flat_map(|c| [c, c]).collect()
    } else {
        digits.to_string()
    };
    Rgb::from_hex(&format!("#{full}"))
}

/// A palette as an assistant gives one: a name, the person's own by name,
/// or its colours.
fn palette_value(shared: &Shared, given: &Value) -> Result<String, String> {
    let colours = |list: &[Value], loops: bool| -> Result<String, String> {
        let stops: Vec<Rgb> = list
            .iter()
            .map(|c| {
                c.as_str()
                    .and_then(hex)
                    .ok_or_else(|| format!("{c} is not a colour like \"#ff8800\""))
            })
            .collect::<Result<_, _>>()?;
        let text: Vec<String> = stops.iter().map(|c| c.to_hex()).collect();
        let text = format!("{}{}", text.join(","), if loops { "|loop" } else { "" });
        color::parse_custom(&text)
            .map(|own| color::write_custom(&own))
            .ok_or_else(|| format!("a palette has 2 to {} colours, not {}", color::MAX_STOPS, list.len()))
    };
    match given {
        Value::Array(list) => colours(list, false),
        Value::Object(fields) => match fields.get("colours").or(fields.get("colors")) {
            Some(Value::Array(list)) => colours(list, fields.get("loops").and_then(Value::as_bool).unwrap_or(false)),
            _ => Err("a palette is a name or a list of colours".into()),
        },
        Value::String(text) if text.trim_start().starts_with('#') => {
            let (list, loops) = match text.trim().strip_suffix("|loop") {
                Some(list) => (list, true),
                None => (text.trim(), false),
            };
            let list: Vec<Value> = list.split(',').map(|c| c.trim().into()).collect();
            colours(&list, loops)
        }
        Value::String(text) => {
            let built_in = color::palettes()
                .iter()
                .find(|p| p.id == text || plain(p.name) == plain(text));
            if let Some(palette) = built_in {
                return Ok(palette.id.to_string());
            }
            let saved = shared.saved.lock().unwrap();
            saved
                .palettes
                .iter()
                .find(|p| plain(&p.name) == plain(text))
                .map(|p| p.value.clone())
                .ok_or_else(|| {
                    format!("there is no palette called {text:?}; see list_palettes, or give 2 to 8 colours")
                })
        }
        _ => Err("a palette is a name or a list of colours".into()),
    }
}

/// One setting's value, brought to the form the effect keeps. Numbers out
/// of range are brought into it, with a note.
fn setting(shared: &Shared, spec: &ParamSpec, given: &Value, notes: &mut Vec<String>) -> Result<ParamValue, String> {
    let words = |what: &str| {
        given
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{} is {what}, not {given}", spec.id))
    };
    Ok(match &spec.kind {
        ParamKind::Float { min, max, .. } => {
            let number = given
                .as_f64()
                .or_else(|| given.as_str().and_then(|t| t.trim().parse().ok()))
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{} is a number from {min} to {max}, not {given}", spec.id))?
                as f32;
            if !(*min..=*max).contains(&number) {
                notes.push(format!(
                    "{} goes from {min} to {max}, so {number} became {}",
                    spec.id,
                    number.clamp(*min, *max)
                ));
            }
            ParamValue::Number(number.clamp(*min, *max))
        }
        ParamKind::Bool => ParamValue::Bool(match given {
            Value::Bool(b) => *b,
            Value::String(t) if ["true", "yes", "on"].contains(&plain(t).as_str()) => true,
            Value::String(t) if ["false", "no", "off"].contains(&plain(t).as_str()) => false,
            _ => return Err(format!("{} is true or false, not {given}", spec.id)),
        }),
        ParamKind::Choice { options } => {
            let asked = match given {
                Value::String(t) => t.clone(),
                other => other.to_string(),
            };
            let found = options
                .iter()
                .find(|o| **o == asked)
                .or_else(|| options.iter().find(|o| choice_key(o) == choice_key(&asked)));
            let found = found.ok_or_else(|| format!("{} is one of {}, not {asked:?}", spec.id, options.join(", ")))?;
            ParamValue::Text((*found).to_string())
        }
        ParamKind::Color => {
            let text = words("a colour like \"#ff8800\"")?;
            let colour = hex(&text).ok_or_else(|| format!("{} is a colour like \"#ff8800\", not {text:?}", spec.id))?;
            ParamValue::Text(colour.to_hex())
        }
        ParamKind::Palette => ParamValue::Text(palette_value(shared, given)?),
        ParamKind::Formula { .. } => {
            let text = match given {
                Value::Number(n) => n.to_string(),
                _ => words("a formula such as \"wave(x - beat)\"")?,
            };
            formula::Formula::read(&text).map_err(|e| format!("{} = {text:?}: {e}", spec.id))?;
            ParamValue::Text(text)
        }
        ParamKind::Words { .. } => ParamValue::Text(words("text")?),
        ParamKind::Picture { .. } | ParamKind::Movie => {
            return Err(format!("{} can only be chosen by the person, in darkRGB", spec.id));
        }
    })
}

// --------------------------------------------------------------- Scenes

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectGiven {
    effect: String,
    #[serde(default)]
    settings: Map<String, Value>,
    strength: Option<f32>,
    blend: Option<String>,
    lights: Option<Vec<String>>,
    only: Option<String>,
    each_light: Option<bool>,
    angle: Option<f32>,
    spin: Option<f32>,
    mirror: Option<String>,
    repeat: Option<u8>,
    hue: Option<f32>,
    #[serde(default)]
    follow: Vec<FollowGiven>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FollowGiven {
    setting: String,
    source: String,
    amount: f32,
    beats: Option<f32>,
}

const BLENDS: [(&str, Blend); 4] = [
    ("normal", Blend::Normal),
    ("add", Blend::Add),
    ("lighten", Blend::Lighten),
    ("multiply", Blend::Multiply),
];
const ONLY: [(&str, Only); 3] = [
    ("any", Only::Any),
    ("strips", Only::Strips),
    ("matrices", Only::Matrices),
];
const MIRRORS: [(&str, Mirror); 4] = [
    ("off", Mirror::Off),
    ("across", Mirror::Across),
    ("down", Mirror::Down),
    ("both", Mirror::Both),
];
const MOODS: [(&str, Mood); 4] = [
    ("any", Mood::Any),
    ("calm", Mood::Calm),
    ("steady", Mood::Steady),
    ("big", Mood::Big),
];

fn name_in<T: PartialEq>(options: &[(&'static str, T)], value: &T) -> &'static str {
    options.iter().find(|(_, v)| v == value).map_or("", |(name, _)| name)
}

fn source_named(name: &str, beats: Option<f32>) -> Result<Source, String> {
    let beats = beats.unwrap_or(4.0);
    one_of(
        name,
        "a source",
        &[
            ("level", Source::Level),
            ("bass", Source::Bass),
            ("mid", Source::Mid),
            ("high", Source::Treble),
            ("beat", Source::Beat),
            ("hit", Source::Hit),
            ("energy", Source::Energy),
            ("note", Source::Note),
            ("wave", Source::Wave { beats }),
            ("ramp", Source::Ramp { beats }),
            ("square", Source::Square { beats }),
            ("random", Source::Random { beats }),
        ],
    )
}

/// Makes the layers of a scene from what an assistant gave. Their ids are
/// new ones of `show`'s.
fn layers(
    shared: &Shared,
    show: &mut Show,
    given: &[EffectGiven],
    notes: &mut Vec<String>,
) -> Result<Vec<Layer>, String> {
    if given.is_empty() || given.len() > MAX_EFFECTS {
        return Err(format!(
            "a scene has from 1 to {MAX_EFFECTS} effects, not {}",
            given.len()
        ));
    }
    // Layers are made in a show of their own, so they start as any new
    // effect does.
    let mut bench = Show::default();
    let mut made = Vec::new();
    for (i, part) in given.iter().enumerate() {
        let def = effect_named(&part.effect)?;
        let within = |e: String| format!("{}: {e}", def.info.name);
        let id = bench.add_layer(def.info.id);
        let mut layer = bench.layer_mut(id).expect("just added").clone();
        layer.id = show.alloc_id();
        for (key, value) in &part.settings {
            let wanted = plain(key);
            let spec = def
                .info
                .params
                .iter()
                .find(|p| p.id == key || plain(p.id) == wanted || plain(p.label) == wanted)
                .ok_or_else(|| {
                    let there: Vec<&str> = def.info.params.iter().map(|p| p.id).collect();
                    within(format!("it has no setting {key:?}; it has {}", there.join(", ")))
                })?;
            let value = setting(shared, spec, value, notes).map_err(within)?;
            layer.params.insert(spec.id.to_string(), value);
        }
        let number = |value: Option<f32>, usual: f32, low: f32, high: f32| {
            value.filter(|v| v.is_finite()).unwrap_or(usual).clamp(low, high)
        };
        layer.opacity = number(part.strength, 1.0, 0.0, 1.0);
        let usual = if i == 0 { Blend::Normal } else { Blend::Add };
        layer.blend = match &part.blend {
            // Nothing lies under the first for it to mix with.
            Some(blend) if i > 0 => one_of(blend, "blend", &BLENDS).map_err(within)?,
            _ => usual,
        };
        layer.only = part
            .only
            .as_deref()
            .map_or(Ok(Only::Any), |o| one_of(o, "only", &ONLY))
            .map_err(within)?;
        layer.mirror = part
            .mirror
            .as_deref()
            .map_or(Ok(Mirror::Off), |m| one_of(m, "mirror", &MIRRORS))
            .map_err(within)?;
        layer.each = part.each_light.unwrap_or(false);
        layer.angle = number(part.angle, 0.0, -3600.0, 3600.0).rem_euclid(360.0);
        layer.spin = number(part.spin, 0.0, -360.0, 360.0);
        layer.hue = number(part.hue, 0.0, -3600.0, 3600.0).rem_euclid(360.0);
        layer.repeat = part.repeat.unwrap_or(1).clamp(1, 8);
        for light in part.lights.iter().flatten() {
            layer.targets.push(target_named(show, light).map_err(within)?);
        }
        for follow in &part.follow {
            let wanted = plain(&follow.setting);
            let param = match wanted.as_str() {
                "strength" | "opacity" => darkrgb_core::show::LINK_STRENGTH.to_string(),
                "hue" | "angle" => wanted.clone(),
                _ => def
                    .info
                    .params
                    .iter()
                    .find(|p| plain(p.id) == wanted || plain(p.label) == wanted)
                    .map(|p| p.id.to_string())
                    .ok_or_else(|| {
                        within(format!(
                            "it has no setting {:?} to follow the music with",
                            follow.setting
                        ))
                    })?,
            };
            if !darkrgb_core::show::linkable(def.info.id, &param) {
                return Err(within(format!(
                    "{param} is not a number, so it cannot follow the music"
                )));
            }
            layer.links.push(Link {
                param,
                source: source_named(&follow.source, follow.beats).map_err(within)?,
                amount: number(Some(follow.amount), 0.0, -1.0, 1.0),
                smooth: 0.0,
            });
        }
        mend_links(&mut layer);
        made.push(layer);
    }
    Ok(made)
}

/// A scene's effects, written the way [`layers`] reads them.
fn describe_layers(show: &Show, layers: &[Layer]) -> Vec<Value> {
    layers
        .iter()
        .filter(|l| l.enabled)
        .map(|layer| {
            let name = effects::find(&layer.effect).map_or(layer.effect.as_str(), |d| d.info.name);
            let settings: Map<String, Value> = layer
                .params
                .iter()
                .map(|(key, value)| {
                    let value = match value {
                        ParamValue::Number(n) => json!(tidy(*n)),
                        other => json!(other),
                    };
                    (key.clone(), value)
                })
                .collect();
            let mut out = json!({ "effect": name, "settings": settings });
            let mut put = |key: &str, value: Value, usual: bool| {
                if !usual {
                    out[key] = value;
                }
            };
            put("strength", json!(tidy(layer.opacity)), layer.opacity >= 1.0);
            put(
                "blend",
                json!(name_in(&BLENDS, &layer.blend)),
                layer.blend == Blend::Normal,
            );
            put("only", json!(name_in(&ONLY, &layer.only)), layer.only == Only::Any);
            put(
                "mirror",
                json!(name_in(&MIRRORS, &layer.mirror)),
                layer.mirror == Mirror::Off,
            );
            put("each_light", json!(true), !layer.each);
            put("angle", json!(tidy(layer.angle)), layer.angle == 0.0);
            put("spin", json!(tidy(layer.spin)), layer.spin == 0.0);
            put("hue", json!(tidy(layer.hue)), layer.hue == 0.0);
            put("repeat", json!(layer.repeat), layer.repeat <= 1);
            let lights: Vec<&str> = layer
                .targets
                .iter()
                .filter_map(|id| {
                    let light = show.fixtures.iter().find(|f| f.id == *id).map(|f| f.name.as_str());
                    light.or_else(|| show.light_groups.iter().find(|g| g.id == *id).map(|g| g.name.as_str()))
                })
                .collect();
            put("lights", json!(lights), layer.targets.is_empty());
            let follow: Vec<Value> = layer
                .links
                .iter()
                .filter_map(|link| {
                    let (source, beats) = match link.source {
                        Source::Level => ("level", None),
                        Source::Bass => ("bass", None),
                        Source::Mid => ("mid", None),
                        Source::Treble => ("high", None),
                        Source::Beat => ("beat", None),
                        Source::Hit => ("hit", None),
                        Source::Energy => ("energy", None),
                        Source::Note => ("note", None),
                        Source::Wave { beats } => ("wave", Some(beats)),
                        Source::Ramp { beats } => ("ramp", Some(beats)),
                        Source::Square { beats } => ("square", Some(beats)),
                        Source::Random { beats } => ("random", Some(beats)),
                        Source::Fader { .. } => return None,
                    };
                    let setting = if link.param == darkrgb_core::show::LINK_STRENGTH {
                        "strength"
                    } else {
                        &link.param
                    };
                    let mut out = json!({ "setting": setting, "source": source, "amount": tidy(link.amount) });
                    if let Some(beats) = beats {
                        out["beats"] = json!(tidy(beats));
                    }
                    Some(out)
                })
                .collect();
            put("follow", json!(follow), follow.is_empty());
            out
        })
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneGiven {
    name: String,
    mood: Option<String>,
    effects: Vec<EffectGiven>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenesGiven {
    scenes: Vec<SceneGiven>,
    set: Option<String>,
    #[serde(default)]
    replace: bool,
}

fn create_scenes(shared: &Arc<Shared>, given: ScenesGiven) -> Result<Reply, String> {
    if given.scenes.is_empty() || given.scenes.len() > MAX_AT_ONCE {
        return Err(format!("give from 1 to {MAX_AT_ONCE} scenes at a time"));
    }
    let mut notes = Vec::new();
    let mut done = Vec::new();
    shared.assistant_change(|show| {
        let set = match &given.set {
            Some(wanted) => {
                let wanted = commands::name(wanted, "The set's name")?;
                let found = show.scene_sets.iter().find(|s| plain(&s.name) == plain(&wanted));
                Some(match found {
                    Some(set) => set.id,
                    None => {
                        commands::apply(show, &Command::AddSceneSet { name: wanted.clone() })?;
                        let id = show.scene_sets.last().map(|s: &SceneSet| s.id).unwrap_or_default();
                        // As when a ready-made set is added, it is the one in use.
                        show.live.scene_set = Some(id);
                        id
                    }
                })
            }
            None => None,
        };
        for scene in &given.scenes {
            let name = commands::name(&scene.name, "A scene's name")?;
            let within = |e: String| format!("scene {name:?}, {e}");
            let mood = scene
                .mood
                .as_deref()
                .map(|m| one_of(m, "mood", &MOODS))
                .transpose()
                .map_err(within)?;
            let made = layers(shared, show, &scene.effects, &mut notes).map_err(within)?;
            let there = show.scenes.iter().position(|s| plain(&s.name) == plain(&name));
            let at = match there {
                Some(at) if given.replace => {
                    show.scenes[at].layers = made;
                    show.scenes[at].groups.clear();
                    done.push(format!("changed {name:?}"));
                    at
                }
                Some(_) => {
                    return Err(format!(
                        "there is already a scene called {name:?}; choose another name, or give replace: true to change it"
                    ));
                }
                None => {
                    if show.scenes.len() >= commands::MAX_SCENES {
                        return Err(format!("a show can have at most {} scenes", commands::MAX_SCENES));
                    }
                    show.push_scene(&name, made, Vec::new());
                    done.push(format!("made {name:?}"));
                    show.scenes.len() - 1
                }
            };
            if let Some(mood) = mood {
                show.scenes[at].mood = mood;
            }
            if set.is_some() {
                show.scenes[at].set = set;
            }
        }
        show.prune_bindings();
        Ok(())
    })?;
    let mut text = format!("Done: {}.", done.join(", "));
    if let Some(set) = &given.set {
        text.push_str(&format!(" Filed in the set {set:?}, which is in use."));
    }
    for note in notes {
        text.push_str(&format!("\nNote: {note}."));
    }
    text.push_str("\nThe lights have not changed. Use check_show to test these, and play to show one.");
    Reply::words(text)
}

// ------------------------------------------------------------- Checking

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewGiven {
    scene: Option<String>,
    effects: Option<Vec<EffectGiven>>,
    music: Option<bool>,
    bpm: Option<f32>,
    beats: Option<u32>,
    picture: Option<bool>,
}

/// The show with only these layers playing.
fn staged(show: &Show, layers: Vec<Layer>, scene: Option<&Scene>) -> Result<Show, String> {
    let leds: u32 = show.fixtures.iter().map(|f| f.shape.pixel_count()).sum();
    if show.fixtures.is_empty() {
        return Err("the show has no lights yet: add some with set_layout first".into());
    }
    if leds as usize > MAX_REHEARSED {
        return Err(format!(
            "this show has {leds} LEDs, more than the {MAX_REHEARSED} a preview can be made for"
        ));
    }
    let mut stage = show.clone();
    stage.layers = layers;
    stage.layer_groups = scene.map(|s| s.groups.clone()).unwrap_or_default();
    stage.scenes.clear();
    // Lights switched off by hand still belong to the picture.
    for group in &mut stage.light_groups {
        group.enabled = true;
        group.brightness = 1.0;
    }
    Ok(stage)
}

/// What is wrong with how a scene played, in words. Each line is one
/// problem; none is a clean bill.
fn problems(stage: &Show, played: &Rehearsal, music: bool) -> Vec<String> {
    let mut found = Vec::new();
    let limit = stage.flash.limit;
    if limit > 0.0 && played.flashes as f32 > limit {
        found.push(format!(
            "it flashes {} times a second and this show's limit is {limit}, so darkRGB will hold it back: \
             slow it down or change less of the picture at once",
            played.flashes
        ));
    }
    for (light, fixture) in played.lights.iter().zip(&stage.fixtures) {
        let name = &light.name;
        let reached = stage.layers.iter().any(|l| l.enabled && Show::layer_hits(l, fixture));
        if !reached {
            found.push(format!("{name} stays dark: none of the effects play on it"));
        } else if light.dark >= 0.999 {
            found.push(format!(
                "{name} stays dark the whole time{}",
                if music { "" } else { ", in silence" }
            ));
        } else if light.dark > 0.6 {
            found.push(format!("{name} is dark {:.0}% of the time", light.dark * 100.0));
        } else if light.brightest < 0.25 {
            found.push(format!(
                "{name} is dim: it never passes {:.0}%",
                light.brightest * 100.0
            ));
        }
    }
    let lit: Vec<_> = played.lights.iter().filter(|l| l.dark < 0.999).collect();
    if !lit.is_empty() && lit.iter().all(|l| l.moves < 0.004) {
        found.push("nothing moves: it is a still picture".into());
    }
    let whites: Vec<f32> = played
        .moments
        .iter()
        .map(|(_, frame)| {
            let white = frame.iter().filter(|c| c.r.min(c.g).min(c.b) > 0.9).count();
            white as f32 / frame.len().max(1) as f32
        })
        .collect();
    let white = whites.iter().sum::<f32>() / whites.len().max(1) as f32;
    if white > 0.5 {
        found.push(format!(
            "{:.0}% of the LEDs are white: effects that add up wash each other out, so lower a strength",
            white * 100.0
        ));
    }
    found
}

fn preview(shared: &Arc<Shared>, given: PreviewGiven) -> Result<Reply, String> {
    let mut show = shared.show.lock().unwrap().clone();
    let mut notes = Vec::new();
    let (title, stage) = match (&given.scene, &given.effects) {
        (None, Some(effects)) => {
            let made = layers(shared, &mut show, effects, &mut notes)?;
            ("The draft".to_string(), staged(&show, made, None)?)
        }
        (Some(name), None) => {
            let scene = named(&show.scenes, |s| &s.name, name, "scene")?.clone();
            (
                format!("{:?}", scene.name),
                staged(&show, scene.layers.clone(), Some(&scene))?,
            )
        }
        _ => return Err("give a scene's name or a list of effects, one or the other".into()),
    };
    let conditions = Conditions {
        music: given.music.unwrap_or(true),
        bpm: given.bpm.filter(|b| b.is_finite()).unwrap_or(120.0),
        beats: given.beats.unwrap_or(4).clamp(1, 32),
        moments: 8,
    };
    let played = rehearsal::play(&stage, conditions);
    let mut text = format!(
        "{title} over {} beats at {:.0} a minute, {}.\n",
        conditions.beats,
        conditions.bpm.clamp(40.0, 250.0),
        if conditions.music {
            "with made-up music"
        } else {
            "in silence"
        },
    );
    let found = problems(&stage, &played, conditions.music);
    if found.is_empty() {
        text.push_str("Checks: nothing wrong found.\n");
    }
    for problem in found {
        text.push_str(&format!("Problem: {problem}.\n"));
    }
    for note in notes {
        text.push_str(&format!("Note: {note}.\n"));
    }
    text.push_str(&format!("Flashes a second at most: {}.\n", played.flashes));
    for light in &played.lights {
        text.push_str(&format!(
            "{} ({} LEDs): average {:.0}%, brightest {:.0}%, changes {:.0}% a beat, dark {:.0}% of the time\n",
            light.name,
            light.leds,
            light.average * 100.0,
            light.brightest * 100.0,
            light.moves * 100.0,
            light.dark * 100.0
        ));
    }
    let picture = if given.picture.unwrap_or(true) {
        Some(rehearsal::picture(&stage, &played)?)
    } else {
        text.push_str(&rehearsal::in_words(&stage, &played));
        None
    };
    Ok(Reply { text, picture })
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckGiven {
    scenes: Option<Vec<String>>,
}

fn check_show(shared: &Arc<Shared>, given: CheckGiven) -> Result<Reply, String> {
    /// Long enough for a large show, short enough that nobody gives up.
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);
    let show = shared.show.lock().unwrap().clone();
    let mut text = String::new();
    let layout = layout_problems(&show);
    for problem in &layout {
        text.push_str(&format!("Layout: {problem}.\n"));
    }
    let wanted: Vec<&Scene> = match &given.scenes {
        Some(names) => names
            .iter()
            .map(|n| named(&show.scenes, |s| &s.name, n, "scene"))
            .collect::<Result<_, _>>()?,
        None => show.scenes.iter().collect(),
    };
    let started = std::time::Instant::now();
    let (mut good, mut bad, mut left) = (0, 0, Vec::new());
    for scene in &wanted {
        if started.elapsed() > PATIENCE {
            left.push(scene.name.as_str());
            continue;
        }
        let stage = staged(&show, scene.layers.clone(), Some(scene))?;
        let conditions = Conditions {
            beats: 8,
            moments: 16,
            ..Conditions::default()
        };
        let played = rehearsal::play(&stage, conditions);
        let mut found = problems(&stage, &played, true);
        for layer in &scene.layers {
            let known =
                |id: &u32| show.fixtures.iter().any(|f| f.id == *id) || show.light_groups.iter().any(|g| g.id == *id);
            let gone = layer.targets.iter().filter(|id| !known(id)).count();
            if gone > 0 {
                found.push(format!("an effect is aimed at {gone} light(s) no longer in the show"));
            }
            if effects::find(&layer.effect).is_none() {
                found.push(format!("this version has no effect {:?}", layer.effect));
            }
        }
        if found.is_empty() {
            good += 1;
        } else {
            bad += 1;
            for problem in found {
                text.push_str(&format!("{:?}: {problem}.\n", scene.name));
            }
        }
    }
    let mut head = format!(
        "Checked {} scenes: {good} fine, {bad} with something to look at.\n",
        good + bad
    );
    if layout.is_empty() {
        head.push_str("Layout: nothing wrong found.\n");
    }
    if !left.is_empty() {
        head.push_str(&format!(
            "Not checked, to save time; ask for them by name: {}.\n",
            left.join(", ")
        ));
    }
    for set in &show.scene_sets {
        let own: Vec<&Scene> = show.scenes.iter().filter(|s| s.set == Some(set.id)).collect();
        for (name, mood) in &MOODS[1..] {
            if !own.is_empty() && !own.iter().any(|s| s.mood == *mood || s.mood == Mood::Any) {
                text.push_str(&format!(
                    "Set {:?}: no {name} scene, so autopilot has nothing for the {name} parts of a song.\n",
                    set.name
                ));
            }
        }
    }
    Reply::words(head + &text)
}

fn layout_problems(show: &Show) -> Vec<String> {
    let mut found = Vec::new();
    if show.fixtures.is_empty() {
        found.push("there are no lights yet".to_string());
    }
    for (i, a) in show.fixtures.iter().enumerate() {
        for b in &show.fixtures[i + 1..] {
            if a.name == b.name {
                found.push(format!(
                    "two lights are called {:?}, so they cannot be told apart by name",
                    a.name
                ));
            }
            if (a.x - b.x).hypot(a.y - b.y) < 0.01 && a.rotation == b.rotation && a.path == b.path {
                found.push(format!("{} and {} are in the same place", a.name, b.name));
            }
        }
    }
    found
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormulaGiven {
    formula: String,
}

fn check_formula(given: FormulaGiven) -> Result<Reply, String> {
    let read = formula::Formula::read(&given.formula)?;
    let place = |name: &str| {
        formula::VARIABLES
            .iter()
            .position(|(n, _)| *n == name)
            .expect("a variable there is")
    };
    let value = |x: f64, y: f64, beat: f64| {
        let sound = darkrgb_core::preview::music(beat / 2.0);
        let (dx, dy) = (x - 0.5, y - 0.5);
        let mut input = formula::Input::default();
        for (name, value) in [
            ("x", x),
            ("y", y),
            ("r", (dx * dx + dy * dy).sqrt() * 2.0),
            ("a", (dy.atan2(dx) / std::f64::consts::TAU).rem_euclid(1.0)),
            ("t", beat / 2.0),
            ("beat", beat),
            ("bar", beat / 4.0),
            ("level", sound.level as f64),
            ("bass", sound.bass as f64),
            ("mid", sound.mid as f64),
            ("high", sound.treble as f64),
            ("kick", sound.beat as f64),
            ("hit", sound.onset as f64),
            ("energy", sound.intensity as f64),
            ("lights", 1.0),
            ("pi", std::f64::consts::PI),
            ("tau", std::f64::consts::TAU),
        ] {
            input.0[place(name)] = value;
        }
        read.value(&input)
    };
    let mut text = String::from("It can be read. Values halfway down the lights, from x = 0 to x = 1:\n");
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut over_time, mut over_place) = (0.0f64, 0.0f64);
    for step in 0..32 {
        let beat = step as f64 / 4.0;
        let across: Vec<f64> = (0..=8).map(|i| value(i as f64 / 8.0, 0.5, beat)).collect();
        for (i, v) in across.iter().enumerate() {
            low = low.min(*v);
            high = high.max(*v);
            over_time = over_time.max((v - value(i as f64 / 8.0, 0.5, 0.0)).abs());
        }
        for y in [0.0, 1.0] {
            over_place = over_place.max((value(0.5, y, beat) - across[4]).abs());
        }
        over_place = across
            .iter()
            .fold(over_place, |most, v| most.max((v - across[0]).abs()));
        if step < 16 && step % 2 == 0 {
            let row: Vec<String> = across.iter().map(|v| format!("{v:.2}")).collect();
            text.push_str(&format!("beat {beat:.1}: {}\n", row.join(" ")));
        }
    }
    text.push_str(&format!("Over 8 beats it goes from {low:.2} to {high:.2}.\n"));
    if over_time < 0.01 {
        text.push_str("It never changes with time: use beat, bar, t or something heard to make it move.\n");
    }
    if over_place < 0.01 {
        text.push_str("It is the same all over: use x, y, r or a to make a shape.\n");
    }
    if low >= 0.98 {
        text.push_str("As a brightness it is always full.\n");
    } else if high <= 0.02 {
        text.push_str("As a brightness it is always dark.\n");
    } else if low < -0.001 || high > 1.001 {
        text.push_str(
            "As a brightness, below 0 is dark and above 1 is full. As a colour, it goes round the palette.\n",
        );
    }
    Reply::words(text)
}

// -------------------------------------------------------------- Looking

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowGiven {
    scene: Option<String>,
}

fn light_words(show: &Show, fixture: &Fixture) -> Value {
    let device = show.devices.iter().find(|d| d.id == fixture.device);
    let mut out = json!({
        "name": fixture.name,
        "x": tidy(fixture.x),
        "y": tidy(fixture.y),
        "width": tidy(fixture.width),
    });
    match fixture.shape {
        Shape::Strip { count, .. } => {
            out["leds"] = count.into();
            if fixture.bent() {
                out["height"] = json!(tidy(fixture.height));
                out["bent"] = true.into();
            }
        }
        Shape::Matrix { cols, rows, .. } => {
            out["columns"] = cols.into();
            out["rows"] = rows.into();
            out["height"] = json!(tidy(fixture.height));
        }
    }
    if fixture.rotation != 0.0 {
        out["rotation"] = json!(tidy(fixture.rotation));
    }
    if let Some(group) = fixture.group.and_then(|g| show.light_groups.iter().find(|x| x.id == g)) {
        out["group"] = group.name.clone().into();
    }
    if device.is_none_or(|d| d.kind == darkrgb_core::DeviceKind::Virtual) {
        out["preview_only"] = true.into();
    }
    out
}

fn get_show(shared: &Arc<Shared>, given: ShowGiven) -> Result<Reply, String> {
    let show = shared.show.lock().unwrap().clone();
    let set_of = |scene: &Scene| {
        show.scene_sets
            .iter()
            .find(|s| Some(s.id) == scene.set)
            .map(|s| s.name.clone())
    };
    if let Some(name) = given.scene {
        let scene = named(&show.scenes, |s| &s.name, &name, "scene")?;
        let out = json!({
            "name": scene.name,
            "mood": name_in(&MOODS, &scene.mood),
            "set": set_of(scene),
            "effects": describe_layers(&show, &scene.layers),
        });
        return Reply::words(out.to_string());
    }
    let playing = show
        .current_scene()
        .and_then(|id| show.scenes.iter().find(|s| s.id == id))
        .map(|s| s.name.clone());
    let run = shared.live.lock().unwrap().run;
    let scenes: Vec<Value> = show
        .scenes
        .iter()
        .map(|s| {
            let effects: Vec<&str> = s
                .layers
                .iter()
                .map(|l| effects::find(&l.effect).map_or(l.effect.as_str(), |d| d.info.name))
                .collect();
            json!({ "name": s.name, "mood": name_in(&MOODS, &s.mood), "set": set_of(s), "effects": effects })
        })
        .collect();
    let lights: Vec<Value> = show.fixtures.iter().map(|f| light_words(&show, f)).collect();
    let flash = if show.flash.limit > 0.0 {
        json!(show.flash.limit)
    } else {
        json!("none")
    };
    let groups: Vec<&str> = show.light_groups.iter().map(|g| g.name.as_str()).collect();
    let sets: Vec<&str> = show.scene_sets.iter().map(|s| s.name.as_str()).collect();
    let out = json!({
        "show": show.name,
        "run": run,
        "scene_playing": playing,
        "brightness": tidy(show.master.brightness),
        "flashes_a_second_allowed": flash,
        "lights": lights,
        "groups": groups,
        "sets": sets,
        "scenes": scenes,
    });
    Reply::words(out.to_string())
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchGiven {
    search: Option<String>,
}

fn list_effects(given: SearchGiven) -> Result<Reply, String> {
    let wanted = given.search.map(|s| s.to_lowercase()).filter(|s| !s.trim().is_empty());
    let mut text = String::new();
    let mut section = "";
    for def in effects::registry() {
        let info = &def.info;
        let fits = match &wanted {
            Some(search) => search.split_whitespace().any(|word| {
                format!("{} {} {}", info.name, info.description, info.category)
                    .to_lowercase()
                    .contains(word)
            }),
            None => info.category != OLDER,
        };
        if !fits {
            continue;
        }
        if section != info.category {
            section = info.category;
            text.push_str(&format!("## {section}\n"));
        }
        let hears = info.reacts.join(", ");
        text.push_str(&format!("{}: {} [follows: {hears}]\n", info.name, info.description));
    }
    if text.is_empty() {
        return Err("no effect fits that; leave search out for all of them".into());
    }
    Reply::words(text)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsGiven {
    effects: Vec<String>,
}

fn describe_effects(given: EffectsGiven) -> Result<Reply, String> {
    if given.effects.is_empty() || given.effects.len() > 8 {
        return Err("give from 1 to 8 effects at a time".into());
    }
    let mut text = String::new();
    for name in &given.effects {
        let info = &effect_named(name)?.info;
        text.push_str(&format!("## {}\n{}\n", info.name, info.description));
        for spec in &info.params {
            let what = match &spec.kind {
                ParamKind::Float { min, max, .. } => format!("number, {min} to {max}"),
                ParamKind::Bool => "true or false".into(),
                ParamKind::Color => "colour like \"#ff8800\"".into(),
                ParamKind::Choice { options } => format!("one of {}", options.join(" | ")),
                ParamKind::Palette => "palette name, or 2 to 8 colours".into(),
                ParamKind::Formula { max } => format!("formula, up to {max} characters"),
                ParamKind::Words { max } => format!("text, up to {max} characters"),
                ParamKind::Picture { .. } | ParamKind::Movie => "chosen by the person only".into(),
            };
            let usual = match &spec.default {
                ParamValue::Number(n) => n.to_string(),
                ParamValue::Bool(b) => b.to_string(),
                ParamValue::Text(t) => format!("{t:?}"),
            };
            text.push_str(&format!("- {} ({}): {what}; usually {usual}\n", spec.id, spec.label));
        }
        if info.params.iter().any(|p| matches!(p.kind, ParamKind::Formula { .. })) {
            text.push_str(
                "A formula gives one number for each LED. It has + - * / % ^, < <= > >= == !=, && || !, c ? p : q, \
                 brackets, these values:\n",
            );
            for (name, about) in formula::VARIABLES {
                text.push_str(&format!("  {name}: {about}\n"));
            }
            text.push_str("and these functions:\n");
            for (form, about) in formula::FUNCTIONS {
                text.push_str(&format!("  {form}: {about}\n"));
            }
            text.push_str(
                "Examples of bright: wave(x * 2 - beat) a wave rolling right; near(tri(beat / 4), x, 0.15) a dot going \
                 to and fro; pulse(r * 3 - beat, 0.3) rings going out; (rand(floor(x * 20) + floor(beat) * 31) > 0.7) \
                 * (1 - saw(beat)) blocks picked at random each beat; smoothstep(y - 0.1, y, 1 - bass) for bars, use \
                 y > 1 - bass.\nExamples of colour: x + bar / 8 colours drifting along; r - beat / 4; light / lights \
                 a colour for each light.\n",
            );
        }
    }
    Reply::words(text)
}

fn list_palettes(shared: &Arc<Shared>) -> Result<Reply, String> {
    let line = |name: &str, palette: &color::Palette| {
        let stops: Vec<String> = palette.stops.iter().map(|c| c.to_hex()).collect();
        let round = if palette.cyclic { " (loops)" } else { "" };
        format!("{name}: {}{round}\n", stops.join(" "))
    };
    let mut text: String = color::palettes().iter().map(|p| line(p.id, p)).collect();
    let saved = shared.saved.lock().unwrap();
    if !saved.palettes.is_empty() {
        text.push_str("The person's own:\n");
    }
    for own in &saved.palettes {
        if let Some(palette) = color::parse_custom(&own.value) {
            text.push_str(&line(&own.name, &palette));
        }
    }
    Reply::words(text)
}

// --------------------------------------------------------------- Layout

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LightGiven {
    name: String,
    leds: Option<u32>,
    columns: Option<u32>,
    rows: Option<u32>,
    x: Option<f32>,
    y: Option<f32>,
    width: Option<f32>,
    height: Option<f32>,
    rotation: Option<f32>,
    shape: Option<String>,
    points: Option<Vec<[f32; 2]>>,
    #[serde(default)]
    closed: bool,
    group: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutGiven {
    lights: Vec<LightGiven>,
    #[serde(default)]
    try_only: bool,
}

/// Puts one light where it was asked for, adding it if it is new.
fn lay_out(show: &mut Show, given: &LightGiven) -> Result<String, String> {
    let name = commands::name(&given.name, "A light's name")?;
    let size = match (given.leds, given.columns, given.rows) {
        (Some(count), None, None) => Some(VirtualShape::Strip { count }),
        (None, Some(cols), Some(rows)) => Some(VirtualShape::Matrix { cols, rows }),
        (None, None, None) => None,
        _ => return Err("give leds for a strip, or columns and rows for a matrix".into()),
    };
    let there = show.fixtures.iter().find(|f| plain(&f.name) == plain(&name)).cloned();
    let (id, what) = match (there, size) {
        (Some(fixture), size) => {
            let same = match (&size, &fixture.shape) {
                (None, _) => true,
                (Some(VirtualShape::Strip { count }), Shape::Strip { count: now, .. }) => count == now,
                (Some(VirtualShape::Matrix { cols, rows }), Shape::Matrix { cols: c, rows: r, .. }) => {
                    (cols, rows) == (c, r)
                }
                _ => false,
            };
            if let (false, Some(shape)) = (same, size) {
                let real = show
                    .devices
                    .iter()
                    .any(|d| d.id == fixture.device && d.kind != darkrgb_core::DeviceKind::Virtual);
                if real {
                    return Err(
                        "it is a real light, so its number of LEDs is the hardware's: leave leds, columns \
                                and rows out"
                            .into(),
                    );
                }
                commands::apply(
                    show,
                    &Command::ResizeLight {
                        device: fixture.device,
                        shape,
                    },
                )?;
            }
            (fixture.id, "moved")
        }
        (None, Some(shape)) => {
            commands::apply(
                show,
                &Command::AddVirtual {
                    name: name.clone(),
                    shape,
                },
            )?;
            (show.fixtures.last().map(|f| f.id).unwrap_or_default(), "added")
        }
        (None, None) => {
            let there: Vec<&str> = show.fixtures.iter().map(|f| f.name.as_str()).collect();
            return Err(format!(
                "it is not in the show, so a new light needs leds, or columns and rows. There are: {}",
                if there.is_empty() {
                    "none yet".into()
                } else {
                    there.join(", ")
                }
            ));
        }
    };
    let fixture = show
        .fixtures
        .iter()
        .find(|f| f.id == id)
        .ok_or("that light is gone")?
        .clone();
    let strip = matches!(fixture.shape, Shape::Strip { .. });
    if !strip && (given.shape.is_some() || given.points.is_some()) {
        return Err("only a strip can be bent into a shape".into());
    }
    let mut to = Command::UpdateFixture {
        id,
        name: None,
        x: given.x,
        y: given.y,
        width: given.width,
        height: given.height,
        rotation: given.rotation,
        reverse: None,
    };
    let mut path = None;
    if let Some(points) = &given.points {
        if points.len() < 2 || points.iter().flatten().any(|v| !v.is_finite()) {
            return Err("points needs at least two places, each [x, y]".into());
        }
        let line = shapes::from_points(points);
        if let Command::UpdateFixture {
            x,
            y,
            width,
            height,
            rotation,
            ..
        } = &mut to
        {
            (*x, *y) = (Some(line.x), Some(line.y));
            (*width, *height, *rotation) = (Some(line.width), Some(line.height), Some(line.rotation));
        }
        path = Some((line.path, given.closed));
    } else if let Some(shape) = &given.shape {
        let (points, closed) = shapes::named(shape)?;
        if !points.is_empty()
            && let Command::UpdateFixture { width, height, .. } = &mut to
        {
            // As high as it is wide, unless it was said.
            let wide = width.unwrap_or(if fixture.bent() { fixture.width } else { 0.6 });
            *width = Some(wide);
            *height = Some(height.unwrap_or(wide));
        }
        path = Some((points, closed));
    } else if let (false, Some(wide), None) = (strip, given.width, given.height)
        && let Command::UpdateFixture { height, .. } = &mut to
    {
        // A matrix keeps its proportions.
        *height = Some(wide * fixture.height / fixture.width.max(0.001));
    }
    if let Some((points, closed)) = path {
        commands::apply(
            show,
            &Command::SetPath {
                fixture: id,
                points,
                closed,
            },
        )?;
    }
    commands::apply(show, &to)?;
    if let Some(group) = &given.group {
        let group = commands::name(group, "A group's name")?;
        let found = show
            .light_groups
            .iter()
            .find(|g| plain(&g.name) == plain(&group))
            .map(|g| g.id);
        let command = match found {
            Some(found) => Command::GroupLights {
                fixtures: vec![id],
                group: Some(found),
            },
            None => Command::AddLightGroup {
                name: group,
                fixtures: vec![id],
            },
        };
        commands::apply(show, &command)?;
    }
    Ok(format!("{what} {name:?}"))
}

fn set_layout(shared: &Arc<Shared>, given: LayoutGiven) -> Result<Reply, String> {
    if given.lights.is_empty() || given.lights.len() > 100 {
        return Err("give from 1 to 100 lights at a time".into());
    }
    let mut done = Vec::new();
    let mut change = |show: &mut Show| {
        for light in &given.lights {
            done.push(lay_out(show, light).map_err(|e| format!("light {:?}: {e}", light.name))?);
        }
        Ok(show.clone())
    };
    let after = if given.try_only {
        let mut show = shared.show.lock().unwrap().clone();
        change(&mut show)?
    } else {
        shared.assistant_change(change)?
    };
    let mut text = if given.try_only {
        "This is how it would look. Nothing has changed.\n".to_string()
    } else {
        format!("Done: {}.\n", done.join(", "))
    };
    for problem in layout_problems(&after) {
        text.push_str(&format!("Problem: {problem}.\n"));
    }
    let lights: Vec<String> = after
        .fixtures
        .iter()
        .map(|f| light_words(&after, f).to_string())
        .collect();
    text.push_str(&format!(
        "Lights now, y going down; the white dot in the picture is each light's first LED:\n{}",
        lights.join("\n")
    ));
    let leds: u32 = after.fixtures.iter().map(|f| f.shape.pixel_count()).sum();
    let picture = (leds as usize <= MAX_REHEARSED)
        .then(|| rehearsal::layout_picture(&after))
        .transpose()?;
    Ok(Reply { text, picture })
}

// --------------------------------------------------------- Other changes

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaletteGiven {
    name: String,
    colours: Vec<Value>,
    #[serde(default)]
    loops: bool,
}

fn save_palette(shared: &Arc<Shared>, given: PaletteGiven) -> Result<Reply, String> {
    let value = palette_value(shared, &json!({ "colours": given.colours, "loops": given.loops }))?;
    shared.execute(&Command::SavePalette {
        name: given.name.clone(),
        value,
    })?;
    Reply::words(format!(
        "Kept {:?}. Use it by that name in any palette setting.",
        given.name
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RemoveGiven {
    scenes: Vec<String>,
    sets: Vec<String>,
    lights: Vec<String>,
    groups: Vec<String>,
}

fn remove(shared: &Arc<Shared>, given: RemoveGiven) -> Result<Reply, String> {
    let count = given.scenes.len() + given.sets.len() + given.lights.len() + given.groups.len();
    if count == 0 {
        return Err("say what to remove, by name".into());
    }
    shared.assistant_change(|show| {
        for name in &given.scenes {
            let id = named(&show.scenes, |s| &s.name, name, "scene")?.id;
            commands::apply(show, &Command::DeleteScene { id })?;
        }
        for name in &given.sets {
            let id = named(&show.scene_sets, |s| &s.name, name, "set")?.id;
            commands::apply(show, &Command::RemoveSceneSet { id })?;
        }
        for name in &given.lights {
            let id = named(&show.fixtures, |f| &f.name, name, "light")?.device;
            commands::apply(show, &Command::RemoveDevice { id })?;
        }
        for name in &given.groups {
            let id = named(&show.light_groups, |g| &g.name, name, "group")?.id;
            commands::apply(show, &Command::RemoveLightGroup { id })?;
        }
        Ok(())
    })?;
    Reply::words(format!("Removed {count}. undo brings it back."))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayGiven {
    scene: Option<String>,
    run: Option<String>,
    brightness: Option<f32>,
}

fn play(shared: &Arc<Shared>, given: PlayGiven) -> Result<Reply, String> {
    if given.scene.is_none() && given.run.is_none() && given.brightness.is_none() {
        return Err("give a scene, run or brightness".into());
    }
    let mut said = Vec::new();
    if let Some(name) = &given.scene {
        let (id, name) = {
            let show = shared.show.lock().unwrap();
            let scene = named(&show.scenes, |s| &s.name, name, "scene")?;
            (scene.id, scene.name.clone())
        };
        shared.execute(&Command::RecallScene { id })?;
        said.push(format!("switched to {name:?}"));
    }
    if let Some(brightness) = given.brightness.filter(|b| b.is_finite()) {
        shared.execute(&Command::SetMaster {
            brightness: Some(brightness.clamp(0.0, 1.0)),
            limit: None,
        })?;
        said.push(format!("brightness {:.0}%", brightness.clamp(0.0, 1.0) * 100.0));
    }
    if let Some(run) = &given.run {
        let run = one_of(
            run,
            "run",
            &[
                ("playing", Run::Playing),
                ("paused", Run::Paused),
                ("stopped", Run::Stopped),
            ],
        )?;
        shared.execute(&Command::SetRun {
            run: Some(run),
            output: None,
            connected: None,
        })?;
        said.push(format!("now {}", json!(run).as_str().unwrap_or_default()));
    }
    let live = shared.live.lock().unwrap();
    let mut text = format!("Done: {}.", said.join(", "));
    if live.run == Run::Stopped && given.run.is_none() {
        text.push_str(" The show is stopped, so the lights are dark until run is \"playing\".");
    }
    Reply::words(text)
}

fn undo(shared: &Arc<Shared>) -> Result<Reply, String> {
    shared.assistant_undo()?;
    Reply::words("Your last change was taken back.")
}
