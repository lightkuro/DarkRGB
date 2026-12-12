//! Devices on the network and the fixtures (strips, matrices) attached to them.

use serde::{Deserialize, Serialize};

/// Most pixels one device or fixture may have. Far above any real
/// controller, and low enough that a device (or a hand-edited file)
/// claiming billions cannot exhaust memory.
pub const MAX_PIXELS: u32 = 100_000;

/// What a device is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// A WLED controller on the network.
    #[default]
    Wled,
    /// Exists only in the preview. Nothing is ever sent for it. Used for
    /// the demo lights and for planning a layout before owning hardware.
    Virtual,
    /// A pixel controller that takes sACN (E1.31).
    Sacn,
    /// A pixel controller that takes Art-Net.
    Artnet,
    /// One of the devices of an OpenRGB server: the lights in and around
    /// a computer. `universe` is its number in OpenRGB's list.
    #[serde(rename = "openrgb")]
    OpenRgb,
    /// A strip on a serial port (a USB cable to an Arduino, an ESP or a
    /// WLED board), sent the Adalight protocol. `address` is the port's
    /// name and `baud` its speed.
    Serial,
}

/// Something that shows pixels: a controller on the network, or a
/// virtual light that exists only in the preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub kind: DeviceKind,
    /// True for the built-in demo lights, so they can be removed as a set.
    #[serde(default)]
    pub demo: bool,
    /// IP address or host name. Empty for a virtual light.
    pub address: String,
    /// UDP port for DDP. Real WLED devices always use 4048.
    #[serde(default = "default_ddp_port")]
    pub port: u16,
    /// Total pixels the device drives.
    pub pixel_count: u32,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Gamma applied before sending. LEDs are linear, screens are not.
    #[serde(default = "default_gamma")]
    pub gamma: f32,
    /// Upper limit on brightness for this device, 0..1.
    #[serde(default = "one")]
    pub brightness: f32,
    /// Hardware address, used to recognise a device whose IP changed.
    #[serde(default)]
    pub mac: Option<String>,
    /// Firmware version reported by the device, for display.
    #[serde(default)]
    pub version: Option<String>,
    /// For sACN and Art-Net: the universe its first pixel is in. The
    /// rest follow, 170 pixels to a universe.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub universe: u16,
    /// The order the controller wants a pixel's three colours in. WLED
    /// is always sent red, green, blue and sorts it out itself.
    #[serde(default, skip_serializing_if = "ColourOrder::is_rgb")]
    pub order: ColourOrder,
    /// The most current the lights may draw, in milliamps, by the
    /// estimate in [`estimated_milliamps`]. Zero is no limit.
    #[serde(default, skip_serializing_if = "is_zero32")]
    pub max_milliamps: u32,
    /// Frames are held back this long before they are sent, to line a
    /// quick device up with a slow one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delay_ms: u16,
    /// Dim levels that fall between two steps are made by showing each
    /// some of the time, so slow fades near black do not move in jumps.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dither: bool,
    /// For a serial strip: bits a second. Zero is [`DEFAULT_BAUD`].
    #[serde(default, skip_serializing_if = "is_zero32")]
    pub baud: u32,
}

/// The speeds a serial strip can be sent at. Adalight sketches and WLED
/// listen at 115200 unless told otherwise.
pub const BAUDS: [u32; 8] = [
    115_200, 230_400, 460_800, 500_000, 921_600, 1_000_000, 1_500_000, 2_000_000,
];
pub const DEFAULT_BAUD: u32 = 115_200;

fn is_zero(n: &u16) -> bool {
    *n == 0
}
fn is_zero32(n: &u32) -> bool {
    *n == 0
}
fn is_false(b: &bool) -> bool {
    !*b
}

/// The longest a device's frames can be held back.
pub const MAX_DEVICE_DELAY_MS: u16 = 1000;
/// The highest current limit that can be set: 500 amps.
pub const MAX_MILLIAMPS: u32 = 500_000;

/// What one colour of one pixel draws at full, and what a pixel draws
/// when dark. These are the figures for the common 5 volt strips
/// (WS2812 and its relatives): 60 mA for a pixel at full white.
pub const MILLIAMPS_PER_CHANNEL: f32 = 20.0;
pub const MILLIAMPS_IDLE: f32 = 1.0;

/// The current a frame of 8-bit colours would draw, by the figures above.
pub fn estimated_milliamps(bytes: &[u8]) -> f32 {
    let lit: u64 = bytes.iter().map(|b| *b as u64).sum();
    lit as f32 * (MILLIAMPS_PER_CHANNEL / 255.0) + (bytes.len() / 3) as f32 * MILLIAMPS_IDLE
}

/// Dims a frame, all of it alike, until it draws no more than `limit`
/// milliamps. Returns whether it had to. Zero is no limit.
pub fn limit_current(bytes: &mut [u8], limit: u32) -> bool {
    if limit == 0 {
        return false;
    }
    let lit: u64 = bytes.iter().map(|b| *b as u64).sum();
    let drawn = lit as f32 * (MILLIAMPS_PER_CHANNEL / 255.0);
    let room = (limit as f32 - (bytes.len() / 3) as f32 * MILLIAMPS_IDLE).max(0.0);
    if drawn <= room {
        return false;
    }
    // Rounded down, so the result is never over.
    let scale = ((room / drawn) * 65536.0) as u64;
    for b in bytes.iter_mut() {
        *b = ((*b as u64 * scale) >> 16) as u8;
    }
    true
}

/// The order a controller wants a pixel's colours in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourOrder {
    #[default]
    Rgb,
    Grb,
    Brg,
    Rbg,
    Gbr,
    Bgr,
}

impl ColourOrder {
    pub fn is_rgb(&self) -> bool {
        *self == Self::Rgb
    }

    /// Where red, green and blue go among a pixel's three bytes.
    pub fn places(self) -> [usize; 3] {
        match self {
            Self::Rgb => [0, 1, 2],
            Self::Grb => [1, 0, 2],
            Self::Brg => [1, 2, 0],
            Self::Rbg => [0, 2, 1],
            Self::Gbr => [2, 0, 1],
            Self::Bgr => [2, 1, 0],
        }
    }
}

/// Whole RGB pixels that fit in one universe of 512 channels.
pub const PIXELS_PER_UNIVERSE: u32 = 170;

/// How many universes this many pixels need.
pub fn universes(pixels: u32) -> u32 {
    pixels.div_ceil(PIXELS_PER_UNIVERSE).max(1)
}

impl DeviceKind {
    /// The first and last universe the protocol has, for the kinds that
    /// have universes at all.
    pub fn universe_range(self) -> Option<(u16, u16)> {
        match self {
            Self::Sacn => Some((1, 63999)),
            Self::Artnet => Some((0, 32767)),
            Self::Wled | Self::Virtual | Self::OpenRgb | Self::Serial => None,
        }
    }

    /// Whether `pixels` starting at universe `first` stay inside the
    /// universes the protocol has. On failure, the range and the last
    /// universe that would be needed.
    pub fn universes_fit(self, first: u16, pixels: u32) -> Result<(), (u16, u16, u32)> {
        let Some((low, high)) = self.universe_range() else {
            return Ok(());
        };
        let last = first as u32 + universes(pixels) - 1;
        if first < low || last > high as u32 {
            return Err((low, high, last));
        }
        Ok(())
    }
}

impl Device {
    /// A WLED device with default settings. `id` is assigned when the
    /// device is added to a show.
    pub fn wled(name: &str, address: &str, port: u16, pixel_count: u32) -> Self {
        Self {
            id: 0,
            name: name.to_string(),
            kind: DeviceKind::Wled,
            demo: false,
            address: address.to_string(),
            port,
            pixel_count,
            enabled: true,
            gamma: default_gamma(),
            brightness: 1.0,
            mac: None,
            version: None,
            universe: 0,
            order: ColourOrder::Rgb,
            max_milliamps: 0,
            delay_ms: 0,
            dither: false,
            baud: 0,
        }
    }

    /// Puts the settings a file edited by hand may have got wrong back in
    /// range. Returns whether anything changed.
    pub fn mend_output(&mut self) -> bool {
        let before = (self.order, self.max_milliamps, self.delay_ms);
        // WLED is told red, green, blue and has its own setting for the rest.
        if !matches!(self.kind, DeviceKind::Sacn | DeviceKind::Artnet | DeviceKind::Serial) {
            self.order = ColourOrder::Rgb;
        }
        let baud = if self.kind == DeviceKind::Serial && BAUDS.contains(&self.baud) {
            self.baud
        } else {
            0
        };
        let baud_changed = std::mem::replace(&mut self.baud, baud) != baud;
        self.max_milliamps = self.max_milliamps.min(MAX_MILLIAMPS);
        self.delay_ms = self.delay_ms.min(MAX_DEVICE_DELAY_MS);
        baud_changed || before != (self.order, self.max_milliamps, self.delay_ms)
    }

    /// Puts the first universe where the protocol allows it. Returns
    /// whether anything changed. For files edited by hand.
    pub fn mend_universe(&mut self) -> bool {
        let wanted = match self.kind.universe_range() {
            None => 0,
            Some((low, high)) => {
                let room = (high as u32 + 1)
                    .saturating_sub(universes(self.pixel_count))
                    .max(low as u32);
                (self.universe as u32).clamp(low as u32, room) as u16
            }
        };
        std::mem::replace(&mut self.universe, wanted) != wanted
    }

    /// A pixel controller that takes sACN or Art-Net, starting at `universe`.
    pub fn dmx(kind: DeviceKind, name: &str, address: &str, port: u16, pixel_count: u32, universe: u16) -> Self {
        Self {
            kind,
            universe,
            ..Self::wled(name, address, port, pixel_count)
        }
    }

    /// One of an OpenRGB server's devices: number `index` in its list.
    pub fn open_rgb(name: &str, address: &str, port: u16, pixel_count: u32, index: u16) -> Self {
        Self {
            kind: DeviceKind::OpenRgb,
            universe: index,
            ..Self::wled(name, address, port, pixel_count)
        }
    }

    /// A strip on a serial port, at `baud` bits a second.
    pub fn serial(name: &str, port: &str, pixel_count: u32, baud: u32) -> Self {
        Self {
            kind: DeviceKind::Serial,
            baud,
            ..Self::wled(name, port, 0, pixel_count)
        }
    }

    /// The speed a serial strip is sent at.
    pub fn baud(&self) -> u32 {
        if self.baud == 0 { DEFAULT_BAUD } else { self.baud }
    }

    /// A light that exists only in the preview.
    pub fn virtual_light(name: &str, pixel_count: u32) -> Self {
        Self {
            kind: DeviceKind::Virtual,
            ..Self::wled(name, "", default_ddp_port(), pixel_count)
        }
    }

    /// Whether frames should be sent over the network for this device.
    pub fn sends(&self) -> bool {
        self.kind != DeviceKind::Virtual && self.enabled
    }
}

pub fn default_ddp_port() -> u16 {
    4048
}
fn default_gamma() -> f32 {
    2.2
}
fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    /// Pixels in a line.
    Strip {
        count: u32,
        #[serde(default)]
        reverse: bool,
    },
    /// Pixels in a grid, row by row from the top left.
    Matrix {
        cols: u32,
        rows: u32,
        /// Every second row runs right to left. WLED untangles its own
        /// matrices, so this stays off for WLED.
        #[serde(default)]
        serpentine: bool,
    },
}

impl Shape {
    pub fn pixel_count(&self) -> u32 {
        match *self {
            Shape::Strip { count, .. } => count,
            Shape::Matrix { cols, rows, .. } => cols.saturating_mul(rows),
        }
    }
}

/// A strip or matrix placed on the canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    pub id: u32,
    pub name: String,
    /// The device this fixture is wired to.
    pub device: u32,
    /// Index of the fixture's first pixel on that device.
    #[serde(default)]
    pub start: u32,
    pub shape: Shape,
    /// Centre on the canvas.
    pub x: f32,
    pub y: f32,
    /// Size on the canvas. A strip ignores `height`.
    pub width: f32,
    pub height: f32,
    /// Clockwise rotation in degrees.
    #[serde(default)]
    pub rotation: f32,
    /// The group of lights this fixture is filed under, if any.
    #[serde(default)]
    pub group: Option<u32>,
    /// For a strip that does not run straight: the corners it passes
    /// through, each as a place in the fixture's box from (0, 0) at the
    /// top left to (1, 1) at the bottom right. Its LEDs are spread evenly
    /// along the line through them. Empty for a straight strip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f32; 2]>,
    /// The line through `path` runs on from its last corner to its first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// For a matrix: where its first LED is and which way the LEDs run.
    #[serde(default, skip_serializing_if = "Wiring::is_usual")]
    pub wiring: Wiring,
}

/// A corner of a matrix, as it is seen with the matrix the right way up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// How the LEDs of a matrix are wired: the corner the first one is in,
/// and whether they run along the rows or up and down the columns.
/// Whether each line turns back on the one before it (a strip snaked
/// into a matrix) is the shape's `serpentine`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wiring {
    #[serde(default)]
    pub start: Corner,
    #[serde(default)]
    pub vertical: bool,
    /// The device itself puts the LEDs in order (WLED with its own 2D
    /// set-up): it is sent plain rows from the top left, whatever the
    /// rest of this says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_device: bool,
}

impl Wiring {
    fn is_usual(&self) -> bool {
        *self == Self::default()
    }
}

/// The most corners a strip's path can have.
pub const MAX_PATH_POINTS: usize = 64;

impl Fixture {
    pub fn pixel_count(&self) -> u32 {
        self.shape.pixel_count()
    }

    /// Puts right a path from a file edited by hand: corners inside the
    /// box, not too many of them, and none at all on a matrix.
    pub fn mend_path(&mut self) {
        if !matches!(self.shape, Shape::Strip { .. }) {
            self.path.clear();
        }
        self.path.retain(|p| p[0].is_finite() && p[1].is_finite());
        self.path.truncate(MAX_PATH_POINTS);
        if self.path.len() < 2 {
            self.path.clear();
        }
        for p in &mut self.path {
            *p = [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)];
        }
        self.closed &= self.path.len() >= 3;
        if self.bent() && !(self.height.is_finite() && self.height > 0.0) {
            self.height = self.width;
        }
    }

    /// A strip that follows a path instead of running straight.
    pub fn bent(&self) -> bool {
        matches!(self.shape, Shape::Strip { .. }) && self.path.len() >= 2
    }

    /// The corners of a bent strip in the fixture's own frame, centred on
    /// zero, with the first repeated at the end when the path is closed.
    fn corners(&self) -> Vec<[f32; 2]> {
        let mut corners: Vec<[f32; 2]> = self
            .path
            .iter()
            .map(|p| [(p[0] - 0.5) * self.width, (p[1] - 0.5) * self.height])
            .collect();
        if self.closed && corners.len() >= 2 {
            corners.push(corners[0]);
        }
        corners
    }

    /// How long a bent strip's path is on the canvas. For a straight one,
    /// its width.
    pub fn run_length(&self) -> f32 {
        if !self.bent() {
            return self.width;
        }
        let corners = self.corners();
        corners
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum()
    }

    /// Where each of `count` LEDs sits along the path, in the fixture's
    /// own frame: evenly spaced by distance, half a step in from each end.
    fn along_path(&self, count: u32) -> Vec<[f32; 2]> {
        let corners = self.corners();
        let total = self.run_length();
        let mut out = Vec::with_capacity(count as usize);
        if total <= 1e-9 {
            out.resize(count as usize, corners[0]);
            return out;
        }
        let (mut leg, mut before) = (0usize, 0.0f32);
        for i in 0..count {
            let at = (i as f32 + 0.5) / count as f32 * total;
            // Walk on to the leg this distance falls in.
            loop {
                let (a, b) = (corners[leg], corners[leg + 1]);
                let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                if at <= before + length || leg + 2 >= corners.len() {
                    let t = if length > 1e-9 {
                        ((at - before) / length).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                    break;
                }
                before += length;
                leg += 1;
            }
        }
        out
    }

    /// Canvas position of every pixel, in wiring order.
    pub fn pixel_positions(&self) -> Vec<[f32; 2]> {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let place = |lx: f32, ly: f32| [self.x + lx * cos - ly * sin, self.y + lx * sin + ly * cos];
        // Centre of cell `i` out of `n`, across a span centred on zero.
        let cell = |i: u32, n: u32, span: f32| ((i as f32 + 0.5) / n as f32 - 0.5) * span;

        match self.shape {
            Shape::Strip { count, reverse } if self.bent() => {
                let mut along = self.along_path(count);
                if reverse {
                    along.reverse();
                }
                along.into_iter().map(|[lx, ly]| place(lx, ly)).collect()
            }
            Shape::Strip { count, reverse } => (0..count)
                .map(|i| {
                    let i = if reverse { count - 1 - i } else { i };
                    place(cell(i, count, self.width), 0.0)
                })
                .collect(),
            Shape::Matrix { cols, rows, .. } => self
                .cells()
                .into_iter()
                .map(|(col, row)| place(cell(col, cols, self.width), cell(row, rows, self.height)))
                .collect(),
        }
    }

    /// For a matrix: the column and row of every LED, in wiring order,
    /// counted from the top left with the matrix the right way up. Empty
    /// for a strip.
    pub fn cells(&self) -> Vec<(u32, u32)> {
        let Shape::Matrix { cols, rows, serpentine } = self.shape else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity((cols * rows) as usize);
        // The LEDs run in lines: rows, or columns when wired up and down.
        // A snaked matrix turns back on every other line.
        let Wiring {
            start,
            vertical,
            by_device,
        } = self.wiring;
        let (start, vertical, serpentine) = if by_device {
            (Corner::TopLeft, false, false)
        } else {
            (start, vertical, serpentine)
        };
        let (lines, per_line) = if vertical { (cols, rows) } else { (rows, cols) };
        let from_right = matches!(start, Corner::TopRight | Corner::BottomRight);
        let from_bottom = matches!(start, Corner::BottomLeft | Corner::BottomRight);
        for line in 0..lines {
            for step in 0..per_line {
                let step = if serpentine && line % 2 == 1 {
                    per_line - 1 - step
                } else {
                    step
                };
                let (col, row) = if vertical { (line, step) } else { (step, line) };
                let col = if from_right { cols - 1 - col } else { col };
                let row = if from_bottom { rows - 1 - row } else { row };
                out.push((col, row));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(shape: Shape) -> Fixture {
        Fixture {
            id: 1,
            name: "f".into(),
            device: 1,
            start: 0,
            shape,
            x: 10.0,
            y: 5.0,
            width: 4.0,
            height: 2.0,
            rotation: 0.0,
            group: None,
            path: Vec::new(),
            closed: false,
            wiring: Wiring::default(),
        }
    }

    #[test]
    fn a_matrix_can_be_wired_from_any_corner_along_rows_or_columns_snaked_or_not() {
        // Three wide and two high, in a box 3 by 2 centred on (10, 5):
        // cells are one apart, so a cell is named by its column and row.
        let cells = |serpentine: bool, start: Corner, vertical: bool| -> Vec<(i32, i32)> {
            let mut f = fixture(Shape::Matrix {
                cols: 3,
                rows: 2,
                serpentine,
            });
            (f.width, f.height) = (3.0, 2.0);
            f.wiring = Wiring {
                start,
                vertical,
                by_device: false,
            };
            let mine: Vec<(i32, i32)> = f
                .pixel_positions()
                .iter()
                .map(|[x, y]| ((x - 9.0).round() as i32, (y - 4.5).round() as i32))
                .collect();
            // Left to the device, none of it applies: plain rows from
            // the top left.
            f.wiring.by_device = true;
            let plain: Vec<[f32; 2]> = f.pixel_positions();
            f.wiring = Wiring::default();
            if let Shape::Matrix { serpentine, .. } = &mut f.shape {
                *serpentine = false;
            }
            assert_eq!(plain, f.pixel_positions());
            mine
        };
        use Corner::*;
        // Plain: row by row from the top left.
        assert_eq!(
            cells(false, TopLeft, false),
            [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]
        );
        // Snaked: the second row runs back.
        assert_eq!(
            cells(true, TopLeft, false),
            [(0, 0), (1, 0), (2, 0), (2, 1), (1, 1), (0, 1)]
        );
        // A strip that starts bottom right and snakes upward.
        assert_eq!(
            cells(true, BottomRight, false),
            [(2, 1), (1, 1), (0, 1), (0, 0), (1, 0), (2, 0)]
        );
        // Wired in columns, snaked, from the top left: down, then up.
        assert_eq!(
            cells(true, TopLeft, true),
            [(0, 0), (0, 1), (1, 1), (1, 0), (2, 0), (2, 1)]
        );
        // Columns from the bottom left, not snaked: every column runs up.
        assert_eq!(
            cells(false, BottomLeft, true),
            [(0, 1), (0, 0), (1, 1), (1, 0), (2, 1), (2, 0)]
        );
        assert_eq!(
            cells(false, TopRight, false),
            [(2, 0), (1, 0), (0, 0), (2, 1), (1, 1), (0, 1)]
        );
        // Whatever the wiring, every cell is lit once.
        for (serpentine, start, vertical) in [
            (true, TopRight, true),
            (false, BottomRight, true),
            (true, BottomLeft, false),
        ] {
            let mut seen = cells(serpentine, start, vertical);
            seen.sort_unstable();
            assert_eq!(seen, [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
        }
        // The usual wiring is left out of files, and old files open.
        let plain = serde_json::to_string(&fixture(Shape::Strip {
            count: 4,
            reverse: false,
        }))
        .unwrap();
        assert!(!plain.contains("wiring"));
        assert_eq!(
            serde_json::from_str::<Fixture>(&plain).unwrap().wiring,
            Wiring::default()
        );
    }

    #[test]
    fn a_bent_strip_spreads_its_leds_evenly_along_its_corners() {
        // An L in a box 4 wide and 2 high: down the left side (2 long),
        // then along the bottom (4 long). Six LEDs, one for each unit.
        let mut f = fixture(Shape::Strip {
            count: 6,
            reverse: false,
        });
        f.path = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        assert!(f.bent());
        assert!((f.run_length() - 6.0).abs() < 1e-5);
        let p = f.pixel_positions();
        let expect = [[8.0, 4.5], [8.0, 5.5], [8.5, 6.0], [9.5, 6.0], [10.5, 6.0], [11.5, 6.0]];
        for (got, want) in p.iter().zip(expect) {
            assert!(close(*got, want), "{got:?} should be {want:?}");
        }
        // Wired from the other end.
        f.shape = Shape::Strip {
            count: 6,
            reverse: true,
        };
        assert!(close(f.pixel_positions()[0], [11.5, 6.0]));

        // Closed, the line runs back to where it began: a square of 12.
        let mut f = fixture(Shape::Strip {
            count: 12,
            reverse: false,
        });
        f.path = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        f.closed = true;
        assert!((f.run_length() - 12.0).abs() < 1e-5);
        let p = f.pixel_positions();
        assert!(
            close(p[0], [8.5, 4.0]) && close(p[11], [8.0, 4.5]),
            "{:?} {:?}",
            p[0],
            p[11]
        );
        // Turned a quarter, the whole shape turns about the fixture's centre.
        f.rotation = 90.0;
        assert!(
            close(f.pixel_positions()[0], [11.0, 3.5]),
            "{:?}",
            f.pixel_positions()[0]
        );

        // Corners on top of each other do no harm, and one corner is no path.
        let mut f = fixture(Shape::Strip {
            count: 3,
            reverse: false,
        });
        f.path = vec![[0.5, 0.5], [0.5, 0.5]];
        assert!(f.pixel_positions().iter().all(|p| close(*p, [10.0, 5.0])));
        f.path = vec![[0.2, 0.2]];
        assert!(!f.bent());
        assert!(close(f.pixel_positions()[0], [10.0 - 4.0 / 3.0, 5.0]));
        // A matrix takes no notice of a path, and a show from before has none.
        let mut m = fixture(Shape::Matrix {
            cols: 2,
            rows: 2,
            serpentine: false,
        });
        let before = m.pixel_positions();
        m.path = vec![[0.0, 0.0], [1.0, 1.0]];
        assert_eq!(m.pixel_positions(), before);
        let text = serde_json::to_string(&fixture(Shape::Strip {
            count: 3,
            reverse: false,
        }))
        .unwrap();
        assert!(!text.contains("path") && !text.contains("closed"));
        assert!(serde_json::from_str::<Fixture>(&text).unwrap().path.is_empty());
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn universes_hold_170_pixels_and_stay_in_range() {
        assert_eq!(
            (
                universes(0),
                universes(1),
                universes(170),
                universes(171),
                universes(1000)
            ),
            (1, 1, 1, 2, 6)
        );
        assert_eq!(DeviceKind::Sacn.universes_fit(1, 170), Ok(()));
        assert_eq!(DeviceKind::Sacn.universes_fit(0, 1), Err((1, 63999, 0)));
        assert_eq!(DeviceKind::Sacn.universes_fit(63999, 171), Err((1, 63999, 64000)));
        assert_eq!(DeviceKind::Artnet.universes_fit(0, 1), Ok(()));
        assert_eq!(DeviceKind::Artnet.universes_fit(32767, 171), Err((0, 32767, 32768)));
        // The others have no universes to get wrong.
        assert_eq!(DeviceKind::Wled.universes_fit(9, 100_000), Ok(()));

        // A file edited by hand is put right.
        let mut device = Device::dmx(DeviceKind::Sacn, "d", "10.0.0.9", 5568, 400, 0);
        assert!(device.mend_universe());
        assert_eq!(device.universe, 1);
        assert!(!device.mend_universe());
        device.universe = 63999;
        assert!(device.mend_universe());
        assert_eq!(device.universe, 63997, "three universes end at the last one");
        let mut wled = Device::wled("d", "10.0.0.9", 4048, 10);
        wled.universe = 5;
        assert!(wled.mend_universe());
        assert_eq!(wled.universe, 0);
        // And a file from before universes existed still opens.
        let old = serde_json::to_string(&Device::wled("d", "10.0.0.9", 4048, 10)).unwrap();
        assert!(!old.contains("universe"));
        assert_eq!(serde_json::from_str::<Device>(&old).unwrap().universe, 0);
        let kinds = serde_json::to_string(&[DeviceKind::Sacn, DeviceKind::Artnet]).unwrap();
        assert_eq!(kinds, r#"["sacn","artnet"]"#);
    }

    #[test]
    fn strip_runs_left_to_right() {
        let f = fixture(Shape::Strip {
            count: 4,
            reverse: false,
        });
        let p = f.pixel_positions();
        assert_eq!(p.len(), 4);
        assert!(close(p[0], [8.5, 5.0]));
        assert!(close(p[3], [11.5, 5.0]));
    }

    #[test]
    fn reversed_strip_runs_right_to_left() {
        let f = fixture(Shape::Strip {
            count: 4,
            reverse: true,
        });
        let p = f.pixel_positions();
        assert!(close(p[0], [11.5, 5.0]));
        assert!(close(p[3], [8.5, 5.0]));
    }

    #[test]
    fn rotated_strip_runs_downward() {
        let mut f = fixture(Shape::Strip {
            count: 2,
            reverse: false,
        });
        f.rotation = 90.0;
        let p = f.pixel_positions();
        assert!(close(p[0], [10.0, 4.0]));
        assert!(close(p[1], [10.0, 6.0]));
    }

    #[test]
    fn matrix_is_row_major_from_top_left() {
        let f = fixture(Shape::Matrix {
            cols: 2,
            rows: 2,
            serpentine: false,
        });
        let p = f.pixel_positions();
        assert!(close(p[0], [9.0, 4.5]));
        assert!(close(p[1], [11.0, 4.5]));
        assert!(close(p[2], [9.0, 5.5]));
        assert!(close(p[3], [11.0, 5.5]));
    }

    #[test]
    fn serpentine_matrix_flips_odd_rows() {
        let f = fixture(Shape::Matrix {
            cols: 2,
            rows: 2,
            serpentine: true,
        });
        let p = f.pixel_positions();
        assert!(close(p[2], [11.0, 5.5]));
        assert!(close(p[3], [9.0, 5.5]));
    }
}
