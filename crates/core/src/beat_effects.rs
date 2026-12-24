//! Patterns that keep time. Each moves at a rate tied to the tempo, chosen
//! from four times a beat down to once every eight beats: a sine wave, parts
//! of the lights taking turns (left and right, sides and middle, and more),
//! a swell, a fill, and a step from colour to colour.
//!
//! With a tempo found or tapped, a cycle starts on the beat. With none, the
//! beat is taken as 120 a minute, so the rate still means something. Those
//! that light and darken a large part at once halve their rate until they are
//! under the show's flash limit, which keeps them on the beat.

use std::f32::consts::TAU;

use crate::color::{Pal, Rgb, palette};
use crate::effect::{Effect, EffectDef, EffectInfo, FlashUse, FrameCtx, IN_TIME, YOUR_OWN, smoothstep};
use crate::formula::{Formula, Input};
use crate::params::{ParamReader, ParamSpec};

pub(crate) fn all() -> Vec<EffectDef> {
    vec![
        SineWave::def(),
        SideToSide::def(),
        Swell::def(),
        FillUp::def(),
        ColourStep::def(),
    ]
}

/// The effect whose pattern is written by the user, or by an assistant
/// for them.
pub(crate) fn your_own() -> Vec<EffectDef> {
    vec![Written::def()]
}

/// The rates on offer, as the setting shows them: cycles a beat.
pub(crate) const RATES: [&str; 6] = ["4×", "2×", "1×", "½×", "¼×", "⅛×"];
const PER_BEAT: [f64; 6] = [4.0, 2.0, 1.0, 0.5, 0.25, 0.125];
/// Beats a second when no tempo is known: 120 a minute.
const NO_TEMPO: f64 = 2.0;

fn rate_spec() -> ParamSpec {
    ParamSpec::choice("rate", "Rate, × the tempo", &RATES).chosen("1×")
}

fn per_beat(choice: usize) -> f64 {
    PER_BEAT[choice.min(PER_BEAT.len() - 1)]
}

/// Beats a second: the music's, or 120 a minute when it has none.
fn beats_a_second(ctx: &FrameCtx) -> f64 {
    if ctx.audio.bpm > 0.0 {
        ctx.audio.bpm as f64 / 60.0
    } else {
        NO_TEMPO
    }
}

/// The rate to use for something that changes suddenly once a cycle: the
/// one chosen, halved until its changes come no faster than the flash
/// limit allows. Halving keeps it on the beat.
fn capped(per_beat: f64, ctx: &FrameCtx) -> f64 {
    let mut rate = per_beat;
    while rate * beats_a_second(ctx) > ctx.flash_cap as f64 && rate > 1.0 / 64.0 {
        rate /= 2.0;
    }
    rate
}

/// Counts cycles: from the music's beat count while there is a tempo, so a
/// cycle starts on a beat; from its own clock at 120 a minute otherwise,
/// carrying on from where the music left it.
#[derive(Default)]
struct Clock {
    cycles: f64,
}

impl Clock {
    fn update(&mut self, ctx: &FrameCtx, per_beat: f64) {
        if ctx.audio.bpm > 0.0 {
            self.cycles = ctx.beats * per_beat;
        } else {
            self.cycles += ctx.dt as f64 * per_beat * NO_TEMPO;
        }
    }

    /// How far through this cycle, 0..1.
    fn phase(&self) -> f32 {
        self.cycles.rem_euclid(1.0) as f32
    }

    /// Which cycle this is.
    fn count(&self) -> i64 {
        self.cycles.floor() as i64
    }
}

// ------------------------------------------------------------ Sine wave

struct SineWave {
    palette: Pal,
    rate: usize,
    waves: f32,
    direction: usize,
    line: bool,
    width: f32,
    depth: f32,
    clock: Clock,
}

impl SineWave {
    /// Which way the wave rolls: rightwards, leftwards, out from the middle, in to it.
    const DIRECTIONS: [&'static str; 4] = ["Right", "Left", "Out", "In"];

    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "sine_wave",
                name: "Sine wave",
                description: "A smooth wave of light rolling across, one wave a cycle. On a matrix it can be drawn as a line.",
                category: IN_TIME,
                audio: false,
                flash: FlashUse::None,
                reacts: &[],
                params: vec![
                    ParamSpec::palette("palette", "Colours", "ocean"),
                    rate_spec(),
                    ParamSpec::float("waves", "Waves across", 0.5, 6.0, 1.0),
                    ParamSpec::choice("direction", "Moves", &Self::DIRECTIONS),
                    ParamSpec::choice("draw", "Drawn as", &["Brightness", "A line"]),
                    ParamSpec::float("width", "Line width", 0.02, 0.4, 0.1).advanced(),
                    ParamSpec::float("depth", "Dark between waves", 0.0, 1.0, 1.0).advanced(),
                ],
            },
            make: || {
                Box::new(SineWave {
                    palette: Pal::Borrowed(palette("ocean")),
                    rate: 2,
                    waves: 1.0,
                    direction: 0,
                    line: false,
                    width: 0.1,
                    depth: 1.0,
                    clock: Clock::default(),
                })
            },
        }
    }
}

/// Where a place is along a movement: from 0 where it starts to 1 where it
/// ends. Left to right, right to left, out from the middle, in to it.
fn along(x: f32, direction: usize) -> f32 {
    match direction {
        1 => 1.0 - x,
        2 => (x - 0.5).abs() * 2.0,
        3 => 1.0 - (x - 0.5).abs() * 2.0,
        _ => x,
    }
}

impl Effect for SineWave {
    fn configure(&mut self, p: &ParamReader) {
        self.palette = p.palette("palette");
        self.rate = p.choice("rate");
        self.waves = p.float("waves");
        self.direction = p.choice("direction");
        self.line = p.choice("draw") == 1;
        self.width = p.float("width");
        self.depth = p.float("depth");
    }

    fn update(&mut self, ctx: &FrameCtx) {
        self.clock.update(ctx, per_beat(self.rate));
    }

    fn shade(&self, x: f32, y: f32, ctx: &FrameCtx) -> Rgb {
        let u = along(x, self.direction);
        // A crest leaves the start on the beat and one wave passes each cycle.
        let angle = TAU * (u * self.waves - self.clock.phase());
        if self.line && !ctx.flat {
            let height = 0.5 - 0.4 * angle.cos();
            let distance = (y - height).abs();
            let half = self.width * 0.5;
            let lit = 1.0 - smoothstep(half * 0.5, half, distance);
            // Colour along the line, leaving out the palette's darkest end.
            return self.palette.sample(0.3 + 0.69 * u.clamp(0.0, 1.0)).scale(lit);
        }
        let wave = 0.5 + 0.5 * angle.cos();
        let level = 1.0 - self.depth * (1.0 - wave);
        // Crests and troughs take colours from the two ends of the palette.
        self.palette.sample(wave.clamp(0.0, 0.999)).scale(level * level)
    }
}

// --------------------------------------------------------- Side to side

struct SideToSide {
    colour: Rgb,
    second: Rgb,
    split: usize,
    rate: usize,
    fade: f32,
    waiting: f32,
    clock: Clock,
}

impl SideToSide {
    /// Left and right, the sides and the middle, top and bottom, opposite
    /// corners, every other light.
    const SPLITS: [&'static str; 5] = ["Left/right", "Sides/middle", "Top/bottom", "Corners", "Lights"];

    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "side_to_side",
                name: "Side to side",
                description: "Two parts lit in turn, one each cycle: left and right, the sides and the middle, top and bottom, opposite corners, or every other light.",
                category: IN_TIME,
                audio: false,
                flash: FlashUse::Capped,
                reacts: &[],
                params: vec![
                    ParamSpec::color("colour", "Colour", "#ff2a6a"),
                    ParamSpec::color("second", "Other part's colour", "#2a7aff"),
                    ParamSpec::choice("split", "In turn", &Self::SPLITS),
                    rate_spec(),
                    ParamSpec::float("fade", "Fade between", 0.0, 1.0, 0.0),
                    ParamSpec::float("waiting", "Part waiting glows", 0.0, 0.5, 0.0).advanced(),
                ],
            },
            make: || {
                Box::new(SideToSide {
                    colour: Rgb::new(1.0, 0.16, 0.42),
                    second: Rgb::new(0.16, 0.48, 1.0),
                    split: 0,
                    rate: 2,
                    fade: 0.0,
                    waiting: 0.0,
                    clock: Clock::default(),
                })
            },
        }
    }

    /// Which of the two parts a place belongs to.
    fn part(&self, x: f32, y: f32, ctx: &FrameCtx) -> i64 {
        let left = x < 0.5;
        match self.split {
            // The middle half, between the two outer quarters.
            1 => i64::from((x - 0.5).abs() < 0.25),
            // A strip has no top and bottom: left and right instead.
            2 if ctx.flat => i64::from(!left),
            2 => i64::from(y >= 0.5),
            // A strip's corners are its quarters, every other one.
            3 if ctx.flat => (x * 4.0).floor().clamp(0.0, 3.0) as i64 % 2,
            3 => i64::from(left != (y < 0.5)),
            // Every other light; with only one light, its halves instead,
            // so a lone light is not switched wholly on and off.
            4 if ctx.lights >= 2 => i64::from(ctx.light % 2),
            _ => i64::from(!left),
        }
    }
}

impl Effect for SideToSide {
    fn configure(&mut self, p: &ParamReader) {
        self.colour = p.color("colour");
        self.second = p.color("second");
        self.split = p.choice("split");
        self.rate = p.choice("rate");
        self.fade = p.float("fade");
        self.waiting = p.float("waiting");
    }

    fn update(&mut self, ctx: &FrameCtx) {
        // Each change of part is a flash; under a flash limit they come
        // every second or fourth cycle instead, still on the beat.
        self.clock.update(ctx, capped(per_beat(self.rate), ctx));
    }

    fn shade(&self, x: f32, y: f32, ctx: &FrameCtx) -> Rgb {
        let part = self.part(x, y, ctx);
        let turn = self.clock.count().rem_euclid(2);
        // With a fade, the next part rises as this one falls, over the end
        // of the cycle.
        let next = if self.fade > 0.0 {
            smoothstep(1.0 - self.fade * 0.5, 1.0, self.clock.phase())
        } else {
            0.0
        };
        let lit = if part == turn { 1.0 - next } else { next };
        let level = self.waiting + (1.0 - self.waiting) * lit;
        let colour = if part == 0 { self.colour } else { self.second };
        colour.scale(level)
    }
}

// ---------------------------------------------------------------- Swell

struct Swell {
    palette: Pal,
    rate: usize,
    depth: f32,
    clock: Clock,
}

impl Swell {
    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "swell",
                name: "Swell",
                description: "Everything swelling and fading together, smoothly, brightest on the beat.",
                category: IN_TIME,
                audio: false,
                flash: FlashUse::Capped,
                reacts: &[],
                params: vec![
                    ParamSpec::palette("palette", "Colours", "neon"),
                    rate_spec().chosen("½×"),
                    ParamSpec::float("depth", "Depth", 0.0, 1.0, 0.85),
                ],
            },
            make: || {
                Box::new(Swell {
                    palette: Pal::Borrowed(palette("neon")),
                    rate: 3,
                    depth: 0.85,
                    clock: Clock::default(),
                })
            },
        }
    }
}

impl Effect for Swell {
    fn configure(&mut self, p: &ParamReader) {
        self.palette = p.palette("palette");
        self.rate = p.choice("rate");
        self.depth = p.float("depth");
    }

    fn update(&mut self, ctx: &FrameCtx) {
        // The whole picture rising and falling quickly is a flash, so it
        // keeps under the limit like the rest.
        self.clock.update(ctx, capped(per_beat(self.rate), ctx));
    }

    fn shade(&self, x: f32, _y: f32, ctx: &FrameCtx) -> Rgb {
        let level = 1.0 - self.depth * (0.5 - 0.5 * (self.clock.phase() * TAU).cos());
        let drift = (ctx.time * 0.02).rem_euclid(1.0) as f32;
        self.palette
            .sample((drift + x * 0.3).rem_euclid(1.0))
            .scale(level * level)
    }
}

// -------------------------------------------------------------- Fill up

struct FillUp {
    palette: Pal,
    rate: usize,
    from: usize,
    soft: f32,
    clock: Clock,
}

impl FillUp {
    const FROM: [&'static str; 4] = ["Left", "Right", "Middle", "Sides"];

    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "fill_up",
                name: "Fill up",
                description: "Light filling the lights from one side, the middle or the sides, then draining away, once a cycle.",
                category: IN_TIME,
                audio: false,
                flash: FlashUse::Capped,
                reacts: &[],
                params: vec![
                    ParamSpec::palette("palette", "Colours", "neon"),
                    rate_spec().chosen("¼×"),
                    ParamSpec::choice("from", "Fills from", &Self::FROM),
                    ParamSpec::float("soft", "Soft edge", 0.0, 0.5, 0.08).advanced(),
                ],
            },
            make: || {
                Box::new(FillUp {
                    palette: Pal::Borrowed(palette("neon")),
                    rate: 4,
                    from: 0,
                    soft: 0.08,
                    clock: Clock::default(),
                })
            },
        }
    }
}

impl Effect for FillUp {
    fn configure(&mut self, p: &ParamReader) {
        self.palette = p.palette("palette");
        self.rate = p.choice("rate");
        self.from = p.choice("from");
        self.soft = p.float("soft");
    }

    fn update(&mut self, ctx: &FrameCtx) {
        // Everything lit and then dark again is a flash when it is quick.
        self.clock.update(ctx, capped(per_beat(self.rate), ctx));
    }

    fn shade(&self, x: f32, _y: f32, _ctx: &FrameCtx) -> Rgb {
        // From the middle is out from it; from the sides is in to it.
        let u = along(x, self.from.min(3));
        // Full at half way through the cycle; the start empties first, so
        // the light runs on in the same direction as it drains.
        let t = self.clock.phase();
        let eased = |v: f32| 0.5 - 0.5 * (v * std::f32::consts::PI).cos();
        let soft = self.soft.max(0.001);
        let lit = if t < 0.5 {
            let front = eased(t * 2.0) * (1.0 + soft);
            1.0 - smoothstep(front - soft, front, u)
        } else {
            let back = eased((t - 0.5) * 2.0) * (1.0 + soft);
            smoothstep(back - soft, back, u)
        };
        self.palette.sample(u.clamp(0.0, 0.999)).scale(lit)
    }
}

// ---------------------------------------------------------- Colour step

struct ColourStep {
    palette: Pal,
    rate: usize,
    steps: f32,
    fade: f32,
    spread: f32,
    clock: Clock,
}

impl ColourStep {
    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "colour_step",
                name: "Colour step",
                description: "Every light changing to the next colour of the palette, once a cycle.",
                category: IN_TIME,
                audio: false,
                flash: FlashUse::Capped,
                reacts: &[],
                params: vec![
                    ParamSpec::palette("palette", "Colours", "rainbow"),
                    rate_spec(),
                    ParamSpec::float("steps", "Colours in turn", 2.0, 12.0, 4.0),
                    ParamSpec::float("fade", "Fade between", 0.0, 1.0, 0.2),
                    ParamSpec::float("spread", "Spread across the lights", 0.0, 1.0, 0.0).advanced(),
                ],
            },
            make: || {
                Box::new(ColourStep {
                    palette: Pal::Borrowed(palette("rainbow")),
                    rate: 2,
                    steps: 4.0,
                    fade: 0.2,
                    spread: 0.0,
                    clock: Clock::default(),
                })
            },
        }
    }
}

impl Effect for ColourStep {
    fn configure(&mut self, p: &ParamReader) {
        self.palette = p.palette("palette");
        self.rate = p.choice("rate");
        self.steps = p.float("steps").round().max(2.0);
        self.fade = p.float("fade");
        self.spread = p.float("spread");
    }

    fn update(&mut self, ctx: &FrameCtx) {
        self.clock.update(ctx, capped(per_beat(self.rate), ctx));
    }

    fn shade(&self, x: f32, _y: f32, _ctx: &FrameCtx) -> Rgb {
        let steps = self.steps;
        let step = self.clock.count().rem_euclid(steps as i64) as f32;
        let colour_of = |step: f32| {
            let at = (step + 0.5) / steps + x * self.spread;
            self.palette.sample(at.rem_euclid(1.0))
        };
        let now = colour_of(step);
        if self.fade <= 0.0 {
            return now;
        }
        let blend = smoothstep(1.0 - self.fade * 0.5, 1.0, self.clock.phase());
        now.lerp(colour_of((step + 1.0) % steps), blend)
    }
}

// -------------------------------------------------------------- Formula

/// A pattern written as two formulas: where on the palette each LED is,
/// and how bright.
struct Written {
    palette: Pal,
    rate: usize,
    colour: Line,
    bright: Line,
    clock: Clock,
    /// What the formulas read that is the same for every LED of a frame.
    frame: Input,
}

/// One formula: as it was written, and as it was last understood. While
/// one is being typed it cannot always be read; the pattern then carries
/// on with the last that could.
struct Line {
    text: String,
    formula: Formula,
}

impl Line {
    fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            formula: Formula::read(text).expect("the formulas an effect starts with can be read"),
        }
    }

    fn set(&mut self, text: &str) {
        if self.text != text {
            self.text = text.to_string();
            if let Ok(formula) = Formula::read(text) {
                self.formula = formula;
            }
        }
    }
}

impl Written {
    const COLOUR: &'static str = "x + bar / 8";
    const BRIGHT: &'static str = "wave(x * 2 - beat)";

    fn def() -> EffectDef {
        EffectDef {
            info: EffectInfo {
                id: "formula",
                name: "Formula",
                description: "A pattern you write: one formula for the colour of each LED and one for how bright it is.",
                category: YOUR_OWN,
                audio: false,
                flash: FlashUse::None,
                reacts: &[],
                params: vec![
                    ParamSpec::palette("palette", "Colours", "neon"),
                    ParamSpec::formula("colour", "Colour, 0 to 1 along the palette", Self::COLOUR),
                    ParamSpec::formula("bright", "Brightness, 0 to 1", Self::BRIGHT),
                    rate_spec(),
                ],
            },
            make: || {
                Box::new(Written {
                    palette: Pal::Borrowed(palette("neon")),
                    rate: 2,
                    colour: Line::new(Self::COLOUR),
                    bright: Line::new(Self::BRIGHT),
                    clock: Clock::default(),
                    frame: Input::default(),
                })
            },
        }
    }
}

impl Effect for Written {
    fn configure(&mut self, p: &ParamReader) {
        self.palette = p.palette("palette");
        self.rate = p.choice("rate");
        self.colour.set(p.formula("colour"));
        self.bright.set(p.formula("bright"));
    }

    fn update(&mut self, ctx: &FrameCtx) {
        self.clock.update(ctx, per_beat(self.rate));
        let beat = self.clock.cycles;
        let sound = &ctx.audio;
        // In the order of `formula::VARIABLES`.
        self.frame = Input([
            0.0,
            0.0,
            0.0,
            0.0,
            ctx.time,
            beat,
            beat / 4.0,
            sound.level as f64,
            sound.bass as f64,
            sound.mid as f64,
            sound.treble as f64,
            sound.beat as f64,
            sound.onset as f64,
            sound.intensity as f64,
            0.0,
            ctx.lights as f64,
            std::f64::consts::PI,
            std::f64::consts::TAU,
        ]);
    }

    fn shade(&self, x: f32, y: f32, ctx: &FrameCtx) -> Rgb {
        let mut input = self.frame;
        // The angle is measured on the lights as they lie, like the radius.
        let (dx, dy) = (x - 0.5, y - 0.5);
        let (dx, dy) = if ctx.aspect >= 1.0 {
            (dx, dy / ctx.aspect)
        } else {
            (dx * ctx.aspect, dy)
        };
        input.0[0] = x as f64;
        input.0[1] = y as f64;
        input.0[2] = ctx.radius(x, y) as f64;
        input.0[3] = (dy.atan2(dx) / TAU).rem_euclid(1.0) as f64;
        input.0[14] = ctx.light as f64;
        input.0[15] = ctx.lights as f64;
        let level = self.bright.formula.value(&input).clamp(0.0, 1.0) as f32;
        if level <= 0.0 {
            return Rgb::BLACK;
        }
        // Past the end of the palette: round again when it loops, and back
        // the way it came when it does not, so no colour jumps.
        let at = self.colour.formula.value(&input);
        let at = if self.palette.cyclic {
            at.rem_euclid(1.0)
        } else {
            1.0 - (at.rem_euclid(2.0) - 1.0).abs()
        };
        self.palette.sample(at as f32).scale(level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioFeatures;
    use crate::params::{ParamValue, Params};

    fn ctx(beats: f64, bpm: f32, flat: bool) -> FrameCtx {
        FrameCtx {
            time: beats / 2.0,
            dt: 1.0 / 60.0,
            audio: AudioFeatures {
                bpm,
                active: bpm > 0.0,
                ..AudioFeatures::default()
            },
            beats,
            aspect: 2.0,
            flat,
            flash_cap: f32::INFINITY,
            light: 0,
            lights: 1,
        }
    }

    fn make(id: &str, set: &[(&str, ParamValue)]) -> Box<dyn Effect> {
        let def = crate::effects::find(id).unwrap();
        let mut values = Params::new();
        for (key, value) in set {
            values.insert((*key).to_string(), value.clone());
        }
        let mut fx = (def.make)();
        fx.configure(&ParamReader::new(&def.info.params, &values));
        fx
    }

    fn text(s: &str) -> ParamValue {
        ParamValue::Text(s.into())
    }

    fn bright(c: Rgb) -> f32 {
        c.r.max(c.g).max(c.b)
    }

    #[test]
    fn every_rate_is_offered_and_counts_cycles_a_beat() {
        assert_eq!(RATES.len(), PER_BEAT.len());
        assert_eq!(PER_BEAT, [4.0, 2.0, 1.0, 0.5, 0.25, 0.125]);
        for def in all() {
            let rate = def
                .info
                .params
                .iter()
                .find(|p| p.id == "rate")
                .expect("each has a rate");
            assert!(matches!(&rate.kind, crate::params::ParamKind::Choice { options } if options == &RATES));
            assert_eq!(def.info.category, IN_TIME);
        }
        // Locked to the music: at 2× a cycle is half a beat, at ⅛× eight beats.
        let mut clock = Clock::default();
        clock.update(&ctx(3.25, 120.0, true), 2.0);
        assert_eq!((clock.count(), clock.phase()), (6, 0.5));
        clock.update(&ctx(12.0, 120.0, true), 0.125);
        assert_eq!((clock.count(), clock.phase()), (1, 0.5));
        // With no tempo the clock runs on by itself, at 120 a minute: a
        // second at 1× is two cycles.
        let mut alone = Clock::default();
        for _ in 0..60 {
            alone.update(&ctx(0.0, 0.0, true), 1.0);
        }
        assert!((alone.cycles - 2.0).abs() < 1e-6, "{}", alone.cycles);
    }

    #[test]
    fn side_to_side_lights_each_part_in_turn_at_the_chosen_rate() {
        let at = |fx: &mut Box<dyn Effect>, beats: f64, x: f32, y: f32| {
            let c = ctx(beats, 120.0, false);
            fx.update(&c);
            bright(fx.shade(x, y, &c))
        };
        // Left and right, once a beat: left on beat 0, right on beat 1.
        let mut fx = make("side_to_side", &[]);
        assert!(at(&mut fx, 0.1, 0.2, 0.5) > 0.9 && at(&mut fx, 0.1, 0.8, 0.5) < 0.01);
        assert!(at(&mut fx, 1.1, 0.2, 0.5) < 0.01 && at(&mut fx, 1.1, 0.8, 0.5) > 0.9);
        // At 2× the turn changes every half beat.
        let mut fast = make("side_to_side", &[("rate", text("2×"))]);
        assert!(at(&mut fast, 0.6, 0.2, 0.5) < 0.01 && at(&mut fast, 0.6, 0.8, 0.5) > 0.9);
        // At ⅛× each part keeps its turn for eight beats.
        let mut slow = make("side_to_side", &[("rate", text("⅛×"))]);
        assert!(at(&mut slow, 7.9, 0.2, 0.5) > 0.9 && at(&mut slow, 8.1, 0.8, 0.5) > 0.9);
        // Sides and middle: the outer quarters, then the middle half.
        let mut sides = make("side_to_side", &[("split", text("Sides/middle"))]);
        let (side, middle) = (at(&mut sides, 0.1, 0.1, 0.5), at(&mut sides, 0.1, 0.5, 0.5));
        assert!(side > 0.9 && middle < 0.01, "{side} {middle}");
        let (side, middle) = (at(&mut sides, 1.1, 0.9, 0.5), at(&mut sides, 1.1, 0.45, 0.5));
        assert!(side < 0.01 && middle > 0.9, "{side} {middle}");
        // Top and bottom on a matrix.
        let mut rows = make("side_to_side", &[("split", text("Top/bottom"))]);
        assert!(at(&mut rows, 0.1, 0.5, 0.2) > 0.9 && at(&mut rows, 0.1, 0.5, 0.8) < 0.01);
        // Light by light: every other light, or a lone light's halves.
        let mut lights = make("side_to_side", &[("split", text("Lights"))]);
        let on = |fx: &mut Box<dyn Effect>, beats: f64, light: u32, lights: u32, x: f32| {
            let mut c = ctx(beats, 120.0, true);
            (c.light, c.lights) = (light, lights);
            fx.update(&c);
            bright(fx.shade(x, 0.5, &c))
        };
        assert!(on(&mut lights, 0.1, 0, 3, 0.9) > 0.9 && on(&mut lights, 0.1, 1, 3, 0.1) < 0.01);
        assert!(on(&mut lights, 1.1, 1, 3, 0.1) > 0.9 && on(&mut lights, 1.1, 2, 3, 0.9) < 0.01);
        assert!(on(&mut lights, 0.1, 0, 1, 0.2) > 0.9 && on(&mut lights, 0.1, 0, 1, 0.8) < 0.01);
    }

    #[test]
    fn what_flashes_slows_to_the_flash_limit_in_whole_steps_and_stays_on_the_beat() {
        // 4× at 120 a minute is eight changes a second; a limit of three a
        // second (2.7 with its margin) halves it twice, to two a second.
        let mut c = ctx(0.0, 120.0, true);
        c.flash_cap = 2.7;
        assert_eq!(capped(4.0, &c), 1.0);
        assert_eq!(capped(0.5, &c), 0.5);
        c.flash_cap = f32::INFINITY;
        assert_eq!(capped(4.0, &c), 4.0);
        // Counting the changes of Side to side over four seconds at 4×.
        for (cap, most) in [(f32::INFINITY, 33), (2.7, 9)] {
            let mut fx = make("side_to_side", &[("rate", text("4×"))]);
            let mut changes = 0;
            let mut last = None;
            for frame in 0..240 {
                let mut c = ctx(frame as f64 / 30.0, 120.0, true);
                c.flash_cap = cap;
                fx.update(&c);
                let left = bright(fx.shade(0.2, 0.5, &c)) > 0.5;
                if last.is_some_and(|l| l != left) {
                    changes += 1;
                }
                last = Some(left);
            }
            assert!(changes <= most && changes >= most - 2, "cap {cap}: {changes} changes");
        }
    }

    #[test]
    fn the_sine_wave_rolls_one_wave_a_cycle_and_draws_a_line_on_a_matrix() {
        let mut fx = make("sine_wave", &[]);
        let level = |fx: &mut Box<dyn Effect>, beats: f64, x: f32| {
            let c = ctx(beats, 120.0, true);
            fx.update(&c);
            bright(fx.shade(x, 0.5, &c))
        };
        // On the beat the crest is at the start; half a beat on, half way.
        assert!(level(&mut fx, 4.0, 0.0) > 0.95 && level(&mut fx, 4.0, 0.5) < 0.05);
        assert!(level(&mut fx, 4.5, 0.5) > 0.95 && level(&mut fx, 4.5, 0.0) < 0.05);
        // Right to left mirrors it.
        let mut back = make("sine_wave", &[("direction", text("Left"))]);
        assert!(level(&mut back, 4.0, 1.0) > 0.95);
        // Drawn as a line, a matrix is lit near the curve and dark away from it.
        let mut line = make("sine_wave", &[("draw", text("A line"))]);
        let c = ctx(0.0, 120.0, false);
        line.update(&c);
        // At x = 0 on the beat the curve is at its top, a tenth of the way down.
        assert!(bright(line.shade(0.0, 0.1, &c)) > 0.5 && bright(line.shade(0.0, 0.6, &c)) < 0.01);
    }

    #[test]
    fn a_written_pattern_follows_its_formulas_and_keeps_the_last_good_one_while_typing() {
        let def = crate::effects::find("formula").unwrap();
        let mut fx = (def.make)();
        let mut shown = |bright: &str, x: f32, beats: f64| {
            let mut values = Params::new();
            values.insert("bright".into(), text(bright));
            values.insert("colour".into(), text("0"));
            fx.configure(&ParamReader::new(&def.info.params, &values));
            let c = ctx(beats, 120.0, true);
            fx.update(&c);
            let lit = fx.shade(x, 0.5, &c);
            lit.r.max(lit.g).max(lit.b)
        };
        assert!(shown("x < 0.5", 0.2, 0.0) > 0.9 && shown("x < 0.5", 0.8, 0.0) < 0.01);
        assert!(shown("saw(beat)", 0.5, 7.75) > 0.7 && shown("saw(beat)", 0.5, 8.1) < 0.15);
        // Half typed: what could last be read plays on.
        assert!(shown("x < 0.5", 0.2, 0.0) > 0.9);
        assert!(shown("x < 0.5 +", 0.2, 0.0) > 0.9 && shown("x < 0.5 +", 0.8, 0.0) < 0.01);
        // Past 1 is full, and below 0 is dark.
        assert!(shown("50", 0.5, 0.0) <= 1.0 && shown("-5", 0.5, 0.0) == 0.0);
    }

    #[test]
    fn fill_up_fills_by_half_way_and_is_empty_at_the_end() {
        let mut fx = make("fill_up", &[("rate", text("1×")), ("from", text("Middle"))]);
        let lit = |fx: &mut Box<dyn Effect>, beats: f64, x: f32| {
            let c = ctx(beats, 120.0, true);
            fx.update(&c);
            bright(fx.shade(x, 0.5, &c))
        };
        // From the middle: a quarter beat in, the middle is lit and the ends not yet.
        assert!(lit(&mut fx, 0.25, 0.5) > 0.5 && lit(&mut fx, 0.25, 0.0) < 0.01);
        // Half way, all of it.
        assert!(lit(&mut fx, 0.5, 0.02) > 0.5 && lit(&mut fx, 0.5, 0.98) > 0.5);
        // Draining, the middle goes first.
        assert!(lit(&mut fx, 0.75, 0.5) < 0.01 && lit(&mut fx, 0.75, 0.02) > 0.5);
    }

    #[test]
    fn colour_step_and_swell_change_once_a_cycle() {
        let mut fx = make("colour_step", &[("fade", ParamValue::Number(0.0))]);
        let colour = |fx: &mut Box<dyn Effect>, beats: f64| {
            let c = ctx(beats, 120.0, true);
            fx.update(&c);
            fx.shade(0.5, 0.5, &c)
        };
        let (a, b, a_again) = (colour(&mut fx, 0.2), colour(&mut fx, 1.2), colour(&mut fx, 4.2));
        assert!(
            (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() > 0.3,
            "{a:?} {b:?}"
        );
        assert_eq!(a, a_again, "four colours, then round again");
        // Swell: brightest on the beat at ½×, dimmest a beat later.
        let mut swell = make("swell", &[]);
        let (top, low) = (bright(colour(&mut swell, 2.0)), bright(colour(&mut swell, 3.0)));
        assert!(top > 0.8 && low < 0.1, "{top} {low}");
    }
}
