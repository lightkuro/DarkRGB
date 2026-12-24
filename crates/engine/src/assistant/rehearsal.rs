//! Playing something off to the side: a scene is drawn frame by frame
//! against made-up music, without the lights showing any of it, then
//! measured and made into a picture. It is how an assistant sees what it
//! has made before anyone else does.

use darkrgb_core::safety::{self, luminance};
use darkrgb_core::{AudioFeatures, Renderer, Rgb, Show, font, preview};

/// Frames a second it is played at.
const RATE: f64 = 60.0;
/// Beats played first, so that effects with a history have got going.
const LEAD_IN: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conditions {
    /// Made-up music with a kick, a snare and hats; otherwise silence.
    pub music: bool,
    pub bpm: f32,
    pub beats: u32,
    /// How many moments to keep, spread evenly.
    pub moments: usize,
}

impl Default for Conditions {
    fn default() -> Self {
        Self {
            music: true,
            bpm: 120.0,
            beats: 4,
            moments: 8,
        }
    }
}

/// How one light did.
#[derive(Clone, Debug)]
pub struct Measured {
    pub name: String,
    pub leds: usize,
    /// Brightness over the whole time, 0 to 1.
    pub average: f32,
    /// The brightest one LED got.
    pub brightest: f32,
    /// How much an LED changes in a beat, on average, 0 to 1.
    pub moves: f32,
    /// Share of the time nothing on it was lit.
    pub dark: f32,
}

pub struct Rehearsal {
    /// Beats from the start, and the frame then.
    pub moments: Vec<(f64, Vec<Rgb>)>,
    pub lights: Vec<Measured>,
    /// The most flashes of the whole picture in any one second, before
    /// the flash limit holds any back.
    pub flashes: usize,
}

fn brightness(c: &Rgb) -> f32 {
    c.r.max(c.g).max(c.b).clamp(0.0, 1.0)
}

/// Plays the show's layers as they are.
pub fn play(show: &Show, given: Conditions) -> Rehearsal {
    let mut show = show.clone();
    // The pattern at full brightness, not dimmed for a quiet part.
    show.master.brightness = 1.0;
    show.master.limit = 1.0;
    show.audio.dynamics = 0.0;
    let mut renderer = Renderer::new();
    renderer.sync(&show);
    let bpm = given.bpm.clamp(40.0, 250.0) as f64;
    let steps_a_beat = RATE * 60.0 / bpm;
    let lead_in = (LEAD_IN * steps_a_beat).round() as usize;
    let length = ((given.beats.clamp(1, 32) as f64) * steps_a_beat).round() as usize;
    let kept = given.moments.clamp(1, 32);

    let mut sizes = Vec::new();
    let mut lights: Vec<Measured> = Vec::new();
    for fixture in &show.fixtures {
        let leds = fixture.shape.pixel_count() as usize;
        sizes.push(leds);
        lights.push(Measured {
            name: fixture.name.clone(),
            leds,
            average: 0.0,
            brightest: 0.0,
            moves: 0.0,
            dark: 0.0,
        });
    }
    let mut moments = Vec::new();
    let mut levels = Vec::with_capacity(length);
    let mut last: Vec<Rgb> = Vec::new();
    for step in 0..lead_in + length {
        let time = step as f64 / RATE;
        let beat = time * bpm / 60.0;
        let audio = if given.music {
            AudioFeatures {
                bpm: bpm as f32,
                ..preview::music(beat * 60.0 / preview::BPM as f64)
            }
        } else {
            AudioFeatures::default()
        };
        let frame = renderer.render(&show, time, (1.0 / RATE) as f32, &audio);
        let Some(at) = step.checked_sub(lead_in) else { continue };
        if at * kept / length >= moments.len() {
            moments.push((beat - LEAD_IN, frame.to_vec()));
        }
        levels.push(luminance(frame));
        let mut from = 0;
        for (light, leds) in lights.iter_mut().zip(&sizes) {
            let own = &frame[from..from + leds];
            let count = (*leds).max(1) as f32;
            let lit = own.iter().map(brightness);
            let most = lit.clone().fold(0.0, f32::max);
            light.average += lit.sum::<f32>() / count;
            light.brightest = light.brightest.max(most);
            light.dark += f32::from(u8::from(most < 0.02));
            if last.len() == frame.len() {
                let change: f32 = own
                    .iter()
                    .zip(&last[from..from + leds])
                    .map(|(a, b)| ((a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs()) / 3.0)
                    .sum();
                light.moves += change / count;
            }
            from += leds;
        }
        last = frame.to_vec();
    }
    for light in &mut lights {
        light.average /= length as f32;
        light.dark /= length as f32;
        light.moves = (light.moves / length as f32 * steps_a_beat as f32).min(1.0);
    }
    Rehearsal {
        moments,
        lights,
        flashes: flashes(&levels),
    }
}

/// The most times in any one second the picture rises by a flash's worth
/// after falling by as much: the count the flash limit goes by.
fn flashes(levels: &[f32]) -> usize {
    let mut rises: Vec<usize> = Vec::new();
    let (mut up, mut rest) = (true, 0.0f32);
    for (at, level) in levels.iter().enumerate() {
        if up {
            rest = rest.max(*level);
            if *level <= rest - safety::STANDARD {
                (up, rest) = (false, *level);
            }
        } else {
            rest = rest.min(*level);
            if *level >= rest + safety::STANDARD {
                (up, rest) = (true, *level);
                rises.push(at);
            }
        }
    }
    let second = RATE as usize;
    rises
        .iter()
        .map(|from| rises.iter().filter(|at| **at >= *from && **at < from + second).count())
        .max()
        .unwrap_or(0)
}

/// Each light at each moment in a few letters: eight places along it, as
/// short hex colours. For models that cannot see pictures.
pub fn in_words(show: &Show, played: &Rehearsal) -> String {
    const PLACES: usize = 8;
    let mut out = String::from("Eight places along each light, first LED first, as #rgb:\n");
    let mut from = 0;
    for fixture in &show.fixtures {
        let leds = fixture.shape.pixel_count() as usize;
        out.push_str(&format!("{}\n", fixture.name));
        for (beat, frame) in &played.moments {
            let own = &frame[from..from + leds];
            let row: Vec<String> = (0..PLACES)
                .map(|i| {
                    let [r, g, b] = own[(i * leds / PLACES).min(leds.saturating_sub(1))].to_bytes();
                    format!("{:x}{:x}{:x}", r / 17, g / 17, b / 17)
                })
                .collect();
            out.push_str(&format!("  beat {beat:.2}: {}\n", row.join(" ")));
        }
        from += leds;
    }
    out
}

// ------------------------------------------------------------- Pictures

struct Canvas {
    width: usize,
    height: usize,
    dots: Vec<u8>,
}

const BACKGROUND: [u8; 3] = [9, 10, 13];
const PANEL: [u8; 3] = [3, 3, 5];
/// An LED that is off, so where the lights are can still be seen.
const UNLIT: [u8; 3] = [38, 41, 50];
const WORDS: [u8; 3] = [190, 196, 210];

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            dots: BACKGROUND.repeat(width * height),
        }
    }

    fn dot(&mut self, x: i64, y: i64, colour: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let at = (y as usize * self.width + x as usize) * 3;
            self.dots[at..at + 3].copy_from_slice(&colour);
        }
    }

    fn block(&mut self, x: usize, y: usize, width: usize, height: usize, colour: [u8; 3]) {
        for row in y..y + height {
            for column in x..x + width {
                self.dot(column as i64, row as i64, colour);
            }
        }
    }

    fn disc(&mut self, x: f32, y: f32, radius: f32, colour: [u8; 3]) {
        let reach = radius.ceil() as i64;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if (dx * dx + dy * dy) as f32 <= radius * radius {
                    self.dot(x.round() as i64 + dx, y.round() as i64 + dy, colour);
                }
            }
        }
    }

    fn write(&mut self, words: &str, x: i64, y: i64, size: usize, colour: [u8; 3]) {
        for (i, c) in words.chars().enumerate() {
            for column in 0..font::WIDTH {
                for row in 0..font::HEIGHT {
                    if font::lit(c, column, row) {
                        for step in 0..size * size {
                            let at = x + ((i * (font::WIDTH + 1) + column) * size + step % size) as i64;
                            self.dot(at, y + (row * size + step / size) as i64, colour);
                        }
                    }
                }
            }
        }
    }

    fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Balanced);
        let failed = |e: png::EncodingError| format!("could not make the picture: {e}");
        let mut writer = encoder.write_header().map_err(failed)?;
        writer.write_image_data(&self.dots).map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(out)
    }
}

/// Fits the stage into a box of the picture.
struct Fit {
    left: f32,
    top: f32,
    scale: f32,
}

/// The stage's edges: left, top, width and height, with a little room.
fn edges(places: &[[f32; 2]]) -> [f32; 4] {
    let mut low = [f32::INFINITY; 2];
    let mut high = [f32::NEG_INFINITY; 2];
    for place in places {
        for i in 0..2 {
            low[i] = low[i].min(place[i]);
            high[i] = high[i].max(place[i]);
        }
    }
    if places.is_empty() {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let room = 0.06 * (high[0] - low[0]).max(high[1] - low[1]).max(0.2);
    [
        low[0] - room,
        low[1] - room,
        high[0] - low[0] + 2.0 * room,
        high[1] - low[1] + 2.0 * room,
    ]
}

impl Fit {
    fn new(edges: [f32; 4], width: usize, height: usize) -> Self {
        let scale = (width as f32 / edges[2]).min(height as f32 / edges[3]);
        Self {
            left: edges[0] - (width as f32 / scale - edges[2]) / 2.0,
            top: edges[1] - (height as f32 / scale - edges[3]) / 2.0,
            scale,
        }
    }

    fn place(&self, at: [f32; 2]) -> (f32, f32) {
        ((at[0] - self.left) * self.scale, (at[1] - self.top) * self.scale)
    }

    /// How big to draw a light's LEDs: just short of touching.
    fn radius(&self, own: &[[f32; 2]]) -> f32 {
        let gap = own
            .windows(2)
            .map(|p| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]))
            .fold(f32::INFINITY, f32::min);
        let gap = if gap.is_finite() { gap * self.scale } else { 8.0 };
        (gap * 0.45).clamp(1.0, 7.0)
    }
}

/// The moments side by side, each with its beat, as a PNG.
pub fn picture(show: &Show, played: &Rehearsal) -> Result<Vec<u8>, String> {
    const ACROSS: usize = 4;
    const WIDTH: usize = 240;
    const GAP: usize = 8;
    const TITLE: usize = 18;
    let mut renderer = Renderer::new();
    renderer.sync(show);
    let places = renderer.positions().to_vec();
    let edges = edges(&places);
    let height = ((WIDTH as f32 * edges[3] / edges[2]) as usize).clamp(40, 240);
    let across = played.moments.len().clamp(1, ACROSS);
    let down = played.moments.len().div_ceil(across).max(1);
    let mut canvas = Canvas::new(GAP + across * (WIDTH + GAP), GAP + down * (TITLE + height + GAP));
    let fit = Fit::new(edges, WIDTH, height);
    for (i, (beat, frame)) in played.moments.iter().enumerate() {
        let left = GAP + (i % across) * (WIDTH + GAP);
        let top = GAP + (i / across) * (TITLE + height + GAP);
        canvas.write(&format!("beat {beat:.2}"), left as i64, top as i64, 1, WORDS);
        let top = top + TITLE - 4;
        canvas.block(left, top, WIDTH, height, PANEL);
        let mut from = 0;
        for fixture in &show.fixtures {
            let leds = fixture.shape.pixel_count() as usize;
            let own = &places[from..from + leds];
            let radius = fit.radius(own);
            for (place, colour) in own.iter().zip(&frame[from..from + leds]) {
                let (x, y) = fit.place(*place);
                let bytes = colour.to_bytes();
                let shown = if bytes.iter().all(|b| *b < 12) { UNLIT } else { bytes };
                canvas.disc(left as f32 + x, top as f32 + y, radius, shown);
            }
            from += leds;
        }
    }
    canvas.png()
}

/// Where the lights are, each in a colour of its own with its name, and
/// its first LED in white.
pub fn layout_picture(show: &Show) -> Result<Vec<u8>, String> {
    const WIDTH: usize = 800;
    const TONES: [[u8; 3]; 6] = [
        [255, 176, 32],
        [56, 214, 196],
        [255, 93, 140],
        [120, 150, 255],
        [79, 214, 122],
        [214, 120, 255],
    ];
    let mut renderer = Renderer::new();
    renderer.sync(show);
    let places = renderer.positions().to_vec();
    let edges = edges(&places);
    let height = ((WIDTH as f32 * edges[3] / edges[2]) as usize).clamp(120, 800);
    let mut canvas = Canvas::new(WIDTH, height);
    canvas.block(0, 0, WIDTH, height, PANEL);
    let fit = Fit::new(edges, WIDTH, height);
    let mut from = 0;
    let mut names = Vec::new();
    for (i, fixture) in show.fixtures.iter().enumerate() {
        let leds = fixture.shape.pixel_count() as usize;
        let own = &places[from..from + leds];
        let radius = fit.radius(own);
        for place in own {
            let (x, y) = fit.place(*place);
            canvas.disc(x, y, radius, TONES[i % TONES.len()]);
        }
        if let Some(first) = own.first() {
            let (x, y) = fit.place(*first);
            canvas.disc(x, y, radius + 1.5, [255, 255, 255]);
        }
        names.push((fixture.name.clone(), fit.place([fixture.x, fixture.y])));
        from += leds;
    }
    for (name, (x, y)) in names {
        let short: String = name.chars().take(24).collect();
        let wide = (short.chars().count() * (font::WIDTH + 1) * 2) as i64;
        let left = (x as i64 - wide / 2).clamp(2, (WIDTH as i64 - wide - 2).max(2));
        let top = (y as i64 - 22).clamp(2, height as i64 - 16);
        canvas.block(left.max(2) as usize - 2, top as usize - 2, wide as usize + 2, 18, PANEL);
        canvas.write(&short, left, top, 2, WORDS);
    }
    canvas.png()
}

#[cfg(test)]
mod tests {
    use super::*;
    use darkrgb_core::Shape;
    use darkrgb_core::params::ParamValue;

    fn show(effect: &str, params: &[(&str, &str)]) -> Show {
        let mut show = Show::default();
        show.layers.clear();
        show.flash.limit = 0.0;
        show.add_virtual(
            "Shelf",
            &Shape::Strip {
                count: 40,
                reverse: false,
            },
            false,
        );
        show.add_virtual(
            "Panel",
            &Shape::Matrix {
                cols: 8,
                rows: 8,
                serpentine: false,
            },
            false,
        );
        let id = show.add_layer(effect);
        for (key, value) in params {
            let layer = show.layer_mut(id).unwrap();
            layer.params.insert((*key).into(), ParamValue::Text((*value).into()));
        }
        show
    }

    #[test]
    fn it_tells_still_moving_dark_and_flashing_apart() {
        let play = |s: &Show| play(s, Conditions::default());
        let still = play(&show("solid", &[]));
        assert!(
            still
                .lights
                .iter()
                .all(|l| l.average > 0.5 && l.moves < 0.01 && l.dark == 0.0)
        );
        assert_eq!((still.flashes, still.moments.len()), (0, 8));
        assert_eq!(still.moments[2].0, 1.0, "every half beat of four");

        let wave = play(&show("sine_wave", &[]));
        assert!(wave.lights.iter().all(|l| l.moves > 0.05 && l.dark < 0.1));

        // Everything on and off twice a beat at 120: four flashes a second.
        let strobe = play(&show("formula", &[("bright", "pulse(beat * 2, 0.5)"), ("colour", "0")]));
        assert_eq!(strobe.flashes, 4);
        assert!((strobe.lights[0].dark - 0.5).abs() < 0.05);

        let mut unlit = show("solid", &[]);
        unlit.layers[0].only = darkrgb_core::Only::Strips;
        let unlit = play(&unlit);
        assert!(unlit.lights[0].average > 0.5 && unlit.lights[1].dark == 1.0);
    }

    #[test]
    fn its_pictures_can_be_opened_and_show_the_lights() {
        let show = show("solid", &[]);
        let played = play(&show, Conditions::default());
        for bytes in [picture(&show, &played).unwrap(), layout_picture(&show).unwrap()] {
            let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
            let mut dots = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut dots).unwrap();
            let bright = dots.chunks(3).filter(|p| p.iter().any(|b| *b > 200)).count();
            assert!(bright > 500, "{bright} bright dots");
            assert!(bytes.len() < 200_000, "{} bytes", bytes.len());
        }
        let words = in_words(&show, &played);
        assert_eq!(words.lines().filter(|l| l.contains("beat ")).count(), 16, "{words}");
        // With no lights at all there is still a picture and no crash.
        let mut empty = show.clone();
        empty.fixtures.clear();
        empty.devices.clear();
        let nothing = play(&empty, Conditions::default());
        assert!(picture(&empty, &nothing).is_ok() && layout_picture(&empty).is_ok());
    }
}
