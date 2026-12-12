//! Test patterns: what the lights are sent while they are being found and
//! wired, in place of the show. One LED by its number, stripes, blocks of
//! colour, the middle, the quarters, the ends, marks to count by, one
//! colour, a running dot. They belong to the engine's live state and are
//! never saved in a show.
//!
//! LEDs are counted along each light's wiring, from the first one the data
//! reaches, which is LED 0 here (the interface shows it as 1).

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::layout::{Fixture, MAX_PIXELS, Shape};
use crate::show::Show;

/// The longest run `every` can ask for.
pub const MAX_EVERY: u32 = 1000;

/// A colour a test pattern can be all of. Pure primaries, so a controller
/// set to the wrong colour order shows the wrong one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestColour {
    #[default]
    Red,
    Green,
    Blue,
    White,
}

/// The colours blocks take turns in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockColours {
    /// Red, green, blue: with the wrong colour order set, the first block
    /// is not red.
    #[default]
    Rgb,
    /// Red, yellow, blue.
    Ryb,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Pattern {
    /// One LED, by its place along the light's wiring (from 0).
    One { at: u32 },
    /// LEDs on and off in turn, `every` at a time.
    Zebra { every: u32 },
    /// Blocks of `every` LEDs, in three colours over and over.
    Blocks {
        every: u32,
        #[serde(default)]
        colours: BlockColours,
    },
    /// The middle LED of a strip (the two middle ones when it has an even
    /// number); a cross through the middle of a matrix.
    Middle,
    /// A strip in four quarters, a matrix in its four corners: red, green,
    /// blue, white, from its start (a matrix: top left, top right, bottom
    /// left, bottom right).
    Quarters,
    /// The first LED green and the last red, to see which way it runs.
    Ends,
    /// The first LED green, then every `every`th white and every fifth of
    /// those yellow, counted as the interface counts (from 1).
    Marks { every: u32 },
    /// Every LED one colour.
    Solid {
        #[serde(default)]
        colour: TestColour,
    },
    /// One LED running from the first to the last, `speed` LEDs a second,
    /// with a short fading tail behind it.
    Chase { speed: f32 },
}

/// A test pattern on one light or all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Test {
    pub pattern: Pattern,
    /// The light (fixture) it shows on; none for every light.
    #[serde(default)]
    pub light: Option<u32>,
    /// How bright, 0 to 1. Its own, not the show's master brightness, so a
    /// dimmed show does not hide it. Devices' own limits still apply.
    #[serde(default = "half")]
    pub level: f32,
    /// The other lights carry on with the show; otherwise they are dark.
    #[serde(default)]
    pub others: bool,
}

fn half() -> f32 {
    0.5
}

const RED: Rgb = Rgb::new(1.0, 0.0, 0.0);
const GREEN: Rgb = Rgb::new(0.0, 1.0, 0.0);
const BLUE: Rgb = Rgb::new(0.0, 0.0, 1.0);
const YELLOW: Rgb = Rgb::new(1.0, 1.0, 0.0);
const WHITE: Rgb = Rgb::WHITE;
const BLACK: Rgb = Rgb::BLACK;

impl Test {
    /// Puts what came from outside in range.
    pub fn mend(&mut self) {
        let every = |e: &mut u32| *e = (*e).clamp(1, MAX_EVERY);
        match &mut self.pattern {
            Pattern::One { at } => *at = (*at).min(MAX_PIXELS - 1),
            Pattern::Zebra { every: e } | Pattern::Blocks { every: e, .. } | Pattern::Marks { every: e } => every(e),
            Pattern::Chase { speed } => {
                *speed = if speed.is_finite() {
                    speed.clamp(0.5, 240.0)
                } else {
                    10.0
                }
            }
            Pattern::Middle | Pattern::Quarters | Pattern::Ends | Pattern::Solid { .. } => {}
        }
        self.level = if self.level.is_finite() {
            self.level.clamp(0.0, 1.0)
        } else {
            half()
        };
    }

    /// Whether this test shows on `fixture`.
    pub fn covers(&self, fixture: &Fixture) -> bool {
        self.light.is_none_or(|id| id == fixture.id)
    }

    /// Draws the pattern into `frame` (the renderer's frame: every light's
    /// LEDs in turn, each in wiring order). The lights it covers are
    /// written whole; the rest are left as they are, or made dark unless
    /// `others` says the show goes on there. `time` is in seconds.
    pub fn paint(&self, show: &Show, frame: &mut [Rgb], time: f64) {
        let mut offset = 0usize;
        for fixture in &show.fixtures {
            let count = fixture.pixel_count() as usize;
            let end = (offset + count).min(frame.len());
            let pixels = &mut frame[offset.min(end)..end];
            if self.covers(fixture) {
                self.paint_light(fixture, pixels, time);
            } else if !self.others {
                pixels.fill(BLACK);
            }
            offset += count;
        }
    }

    fn paint_light(&self, fixture: &Fixture, pixels: &mut [Rgb], time: f64) {
        let n = pixels.len();
        if n == 0 {
            return;
        }
        let cells = fixture.cells();
        let grid = match fixture.shape {
            Shape::Matrix { cols, rows, .. } if cells.len() == n => Some((cols, rows)),
            _ => None,
        };
        // The middle place or places of a line of `len`.
        let middle = |at: u32, len: u32| at == len / 2 || (len.is_multiple_of(2) && at + 1 == len / 2);
        let chase_at = match self.pattern {
            Pattern::Chase { speed } => (time.max(0.0) * speed as f64) as u64 % n as u64,
            _ => 0,
        } as usize;
        for (i, px) in pixels.iter_mut().enumerate() {
            let colour = match self.pattern {
                Pattern::One { at } => {
                    if i as u32 == at {
                        WHITE
                    } else {
                        BLACK
                    }
                }
                Pattern::Zebra { every } => {
                    if (i as u32 / every.max(1)).is_multiple_of(2) {
                        WHITE
                    } else {
                        BLACK
                    }
                }
                Pattern::Blocks { every, colours } => {
                    let three = match colours {
                        BlockColours::Rgb => [RED, GREEN, BLUE],
                        BlockColours::Ryb => [RED, YELLOW, BLUE],
                    };
                    three[(i as u32 / every.max(1)) as usize % 3]
                }
                Pattern::Middle => {
                    let lit = match grid {
                        Some((cols, rows)) => {
                            let (col, row) = cells[i];
                            middle(col, cols) || middle(row, rows)
                        }
                        None => middle(i as u32, n as u32),
                    };
                    if lit { WHITE } else { BLACK }
                }
                Pattern::Quarters => {
                    let four = [RED, GREEN, BLUE, WHITE];
                    match grid {
                        Some((cols, rows)) => {
                            let (col, row) = cells[i];
                            let right = (col * 2 >= cols) as usize;
                            let low = (row * 2 >= rows) as usize;
                            four[low * 2 + right]
                        }
                        None => four[(i * 4 / n).min(3)],
                    }
                }
                Pattern::Ends => {
                    if i == 0 {
                        GREEN
                    } else if i + 1 == n {
                        RED
                    } else {
                        BLACK
                    }
                }
                Pattern::Marks { every } => {
                    let number = i as u32 + 1;
                    let every = every.max(1);
                    if i == 0 {
                        GREEN
                    } else if number.is_multiple_of(every.saturating_mul(5)) {
                        YELLOW
                    } else if number.is_multiple_of(every) {
                        WHITE
                    } else {
                        BLACK
                    }
                }
                Pattern::Solid { colour } => match colour {
                    TestColour::Red => RED,
                    TestColour::Green => GREEN,
                    TestColour::Blue => BLUE,
                    TestColour::White => WHITE,
                },
                Pattern::Chase { .. } => {
                    // The dot, and three behind it fading out.
                    let behind = (chase_at + n - i) % n;
                    match behind {
                        0 => WHITE,
                        1..=3 => WHITE.scale(0.5 / behind as f32),
                        _ => BLACK,
                    }
                }
            };
            *px = colour.scale(self.level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Corner, Wiring};

    fn strip(id: u32, count: u32) -> Fixture {
        Fixture {
            id,
            name: format!("strip {id}"),
            device: 1,
            start: 0,
            shape: Shape::Strip { count, reverse: false },
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 0.0,
            rotation: 0.0,
            group: None,
            path: Vec::new(),
            closed: false,
            wiring: Wiring::default(),
        }
    }

    fn show_of(fixtures: Vec<Fixture>) -> Show {
        Show {
            fixtures,
            ..Show::default()
        }
    }

    /// The pattern on a show of these lights, as letters: R G B Y W for
    /// the colours at full, . for dark, and the light's own letter where
    /// the show was left alone.
    fn paint(test: &Test, show: &Show) -> String {
        let total: usize = show.fixtures.iter().map(|f| f.pixel_count() as usize).sum();
        let untouched = Rgb::new(0.25, 0.25, 0.25);
        let mut frame = vec![untouched; total];
        test.paint(show, &mut frame, 0.0);
        frame
            .iter()
            .map(|px| match (px.r, px.g, px.b) {
                (r, g, b) if r == 0.0 && g == 0.0 && b == 0.0 => '.',
                (r, g, b) if r == 1.0 && g == 0.0 && b == 0.0 => 'R',
                (r, g, b) if r == 0.0 && g == 1.0 && b == 0.0 => 'G',
                (r, g, b) if r == 0.0 && g == 0.0 && b == 1.0 => 'B',
                (r, g, b) if r == 1.0 && g == 1.0 && b == 0.0 => 'Y',
                (r, g, b) if r == 1.0 && g == 1.0 && b == 1.0 => 'W',
                _ if *px == untouched => 's',
                _ => '?',
            })
            .collect()
    }

    fn test(pattern: Pattern) -> Test {
        Test {
            pattern,
            light: None,
            level: 1.0,
            others: false,
        }
    }

    #[test]
    fn strips_show_each_pattern_along_their_wiring() {
        let show = show_of(vec![strip(1, 12)]);
        assert_eq!(paint(&test(Pattern::One { at: 3 }), &show), "...W........");
        assert_eq!(paint(&test(Pattern::Zebra { every: 1 }), &show), "W.W.W.W.W.W.");
        assert_eq!(paint(&test(Pattern::Zebra { every: 3 }), &show), "WWW...WWW...");
        let blocks = |colours| test(Pattern::Blocks { every: 2, colours });
        assert_eq!(paint(&blocks(BlockColours::Rgb), &show), "RRGGBBRRGGBB");
        assert_eq!(paint(&blocks(BlockColours::Ryb), &show), "RRYYBBRRYYBB");
        assert_eq!(paint(&test(Pattern::Middle), &show), ".....WW.....");
        assert_eq!(paint(&test(Pattern::Middle), &show_of(vec![strip(1, 7)])), "...W...");
        assert_eq!(paint(&test(Pattern::Quarters), &show), "RRRGGGBBBWWW");
        assert_eq!(paint(&test(Pattern::Ends), &show), "G..........R");
        assert_eq!(paint(&test(Pattern::Marks { every: 2 }), &show), "GW.W.W.W.Y.W");
        let solid = |colour| test(Pattern::Solid { colour });
        assert_eq!(paint(&solid(TestColour::Blue), &show), "BBBBBBBBBBBB");
        // A number past the end lights nothing; one LED is both ends.
        assert_eq!(paint(&test(Pattern::One { at: 40 }), &show), "............");
        assert_eq!(paint(&test(Pattern::Ends), &show_of(vec![strip(1, 1)])), "G");
    }

    #[test]
    fn a_chase_runs_from_the_first_led_with_a_tail() {
        let show = show_of(vec![strip(1, 6)]);
        let chase = test(Pattern::Chase { speed: 2.0 });
        let at = |time: f64| {
            let mut frame = vec![Rgb::BLACK; 6];
            chase.paint(&show, &mut frame, time);
            frame.iter().map(|p| p.r).collect::<Vec<f32>>()
        };
        assert_eq!(at(0.0), [1.0, 0.0, 0.0, 0.5 / 3.0, 0.25, 0.5]);
        assert_eq!(at(1.0)[2], 1.0, "two LEDs a second");
        assert_eq!(at(3.0)[0], 1.0, "and round again");
    }

    #[test]
    fn a_matrix_is_split_by_its_rows_and_columns_whatever_its_wiring() {
        let mut m = strip(1, 0);
        m.shape = Shape::Matrix {
            cols: 4,
            rows: 2,
            serpentine: true,
        };
        // Snaked from the bottom right: the first LED is the bottom-right
        // corner, the bottom row runs right to left, the top left to right.
        m.wiring = Wiring {
            start: Corner::BottomRight,
            vertical: false,
            by_device: false,
        };
        let show = show_of(vec![m]);
        // Bottom row (wiring 0..4): right half white, left half blue;
        // top row (4..8): left red, right green.
        assert_eq!(paint(&test(Pattern::Quarters), &show), "WWBBRRGG");
        // Ends follow the wiring, not the picture.
        assert_eq!(paint(&test(Pattern::Ends), &show), "G......R");

        // The middle of a matrix is a cross: its middle column and row.
        let mut m = strip(1, 0);
        m.shape = Shape::Matrix {
            cols: 5,
            rows: 3,
            serpentine: false,
        };
        assert_eq!(paint(&test(Pattern::Middle), &show_of(vec![m])), "..W..WWWWW..W..");
    }

    #[test]
    fn one_light_is_tested_and_the_others_go_dark_or_play_on() {
        let show = show_of(vec![strip(1, 3), strip(2, 3)]);
        let mut t = test(Pattern::Solid {
            colour: TestColour::Green,
        });
        t.light = Some(2);
        assert_eq!(paint(&t, &show), "...GGG");
        t.others = true;
        assert_eq!(paint(&t, &show), "sssGGG");
        t.light = None;
        assert_eq!(paint(&t, &show), "GGGGGG");
        // The level scales every colour.
        t.level = 0.5;
        let mut frame = vec![Rgb::BLACK; 6];
        t.paint(&show, &mut frame, 0.0);
        assert_eq!(frame[0], Rgb::new(0.0, 0.5, 0.0));
    }

    #[test]
    fn what_comes_from_outside_is_put_in_range() {
        let mut t = test(Pattern::Zebra { every: 0 });
        t.level = f32::NAN;
        t.mend();
        assert_eq!((t.pattern.clone(), t.level), (Pattern::Zebra { every: 1 }, 0.5));
        let mut t = test(Pattern::Chase { speed: f32::INFINITY });
        t.level = 7.0;
        t.mend();
        assert_eq!((t.pattern.clone(), t.level), (Pattern::Chase { speed: 10.0 }, 1.0));
        let mut t = test(Pattern::Blocks {
            every: 1_000_000,
            colours: BlockColours::Rgb,
        });
        t.mend();
        assert_eq!(
            t.pattern,
            Pattern::Blocks {
                every: MAX_EVERY,
                colours: BlockColours::Rgb
            }
        );
        // As a client sends it: defaults fill in what is left out.
        let sent: Test = serde_json::from_str(r#"{"pattern":{"type":"blocks","every":5},"light":3}"#).unwrap();
        assert_eq!(sent.level, 0.5);
        assert_eq!(
            sent.pattern,
            Pattern::Blocks {
                every: 5,
                colours: BlockColours::Rgb
            }
        );
        assert!(!sent.others);
    }
}
