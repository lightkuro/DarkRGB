//! Lines a strip can be bent along, so an assistant can ask for a star
//! without working out its corners, and the way from corners on the stage
//! to a light's own box.

use std::f32::consts::{PI, TAU};

/// The shapes there are, straight first.
pub const NAMES: [&str; 11] = [
    "straight", "circle", "arc", "triangle", "square", "hexagon", "star", "heart", "zigzag", "wave", "spiral",
];

/// A shape's corners inside a box from (0, 0) at the top left to (1, 1),
/// and whether it joins up. Straight has none.
pub fn named(name: &str) -> Result<(Vec<[f32; 2]>, bool), String> {
    // Round the middle, from the top, clockwise.
    let round = |corners: usize, reach: &dyn Fn(usize) -> f32| -> Vec<[f32; 2]> {
        let place = |i: usize| {
            let turn = i as f32 / corners as f32 * TAU - PI / 2.0;
            [0.5 + 0.5 * reach(i) * turn.cos(), 0.5 + 0.5 * reach(i) * turn.sin()]
        };
        (0..corners).map(place).collect()
    };
    let along = |steps: usize, height: &dyn Fn(f32) -> f32| -> Vec<[f32; 2]> {
        (0..=steps)
            .map(|i| {
                let x = i as f32 / steps as f32;
                [x, height(x)]
            })
            .collect()
    };
    Ok(match name.trim().to_lowercase().as_str() {
        "straight" => (Vec::new(), false),
        "circle" => (round(48, &|_| 1.0), true),
        "triangle" => (fill(round(3, &|_| 1.0)), true),
        "square" => (vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], true),
        "hexagon" => (fill(round(6, &|_| 1.0)), true),
        "star" => (fill(round(10, &|i| if i % 2 == 0 { 1.0 } else { 0.42 })), true),
        "arc" => (fill(along(32, &|x| 1.0 - (PI * x).sin())), false),
        "zigzag" => (along(8, &|x| ((x * 8.0).round() as i32 % 2) as f32), false),
        "wave" => (along(48, &|x| 0.5 - 0.5 * (2.0 * TAU * x).sin()), false),
        "spiral" => {
            let turn = |i: i32| {
                let k = i as f32 / 60.0;
                let angle = k * 3.0 * TAU;
                [0.5 + 0.5 * k * angle.cos(), 0.5 + 0.5 * k * angle.sin()]
            };
            (fill((0..=60).map(turn).collect()), false)
        }
        "heart" => {
            let place = |i: i32| {
                let t = i as f32 / 48.0 * TAU;
                let (x, y) = (
                    16.0 * t.sin().powi(3),
                    13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos(),
                );
                [x, -y]
            };
            (fill((0..48).map(place).collect()), true)
        }
        _ => return Err(format!("shape is one of {}, not {name:?}", NAMES.join(", "))),
    })
}

/// Stretches corners to fill their box.
fn fill(points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    let (low, high) = bounds(&points);
    points
        .into_iter()
        .map(|p| std::array::from_fn(|i| (p[i] - low[i]) / (high[i] - low[i]).max(1e-6)))
        .collect()
}

fn bounds(points: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    let edge = |i: usize, pick: fn(f32, f32) -> f32, from: f32| points.iter().map(|p| p[i]).fold(from, pick);
    (
        [edge(0, f32::min, f32::INFINITY), edge(1, f32::min, f32::INFINITY)],
        [
            edge(0, f32::max, f32::NEG_INFINITY),
            edge(1, f32::max, f32::NEG_INFINITY),
        ],
    )
}

/// A light's place, size and path.
pub struct Line {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub rotation: f32,
    pub path: Vec<[f32; 2]>,
}

/// The light whose LEDs run through these places on the stage. Two places
/// are a straight strip between them, turned; more are a bent one.
pub fn from_points(points: &[[f32; 2]]) -> Line {
    if let [from, to] = points {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        return Line {
            x: (from[0] + to[0]) / 2.0,
            y: (from[1] + to[1]) / 2.0,
            width: dx.hypot(dy),
            height: 0.0,
            rotation: dy.atan2(dx).to_degrees(),
            path: Vec::new(),
        };
    }
    let (low, high) = bounds(points);
    // A box has to have some width and height for places in it to mean
    // anything; a flat line runs through its middle.
    let size = [(high[0] - low[0]).max(0.01), (high[1] - low[1]).max(0.01)];
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    Line {
        x: middle[0],
        y: middle[1],
        width: size[0],
        height: size[1],
        rotation: 0.0,
        path: points
            .iter()
            .map(|p| std::array::from_fn(|i| (p[i] - middle[i]) / size[i] + 0.5))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use darkrgb_core::layout::MAX_PATH_POINTS;

    #[test]
    fn every_shape_fits_its_box_and_has_few_enough_corners() {
        for name in NAMES {
            let (points, _) = named(name).unwrap();
            assert!(points.len() <= MAX_PATH_POINTS, "{name}: {}", points.len());
            assert_eq!(points.is_empty(), name == "straight");
            assert!(
                points.iter().flatten().all(|v| (-1e-4..=1.0001).contains(v)),
                "{name}: {points:?}"
            );
        }
        assert!(named("Star").is_ok() && named("dog").unwrap_err().contains("star"));
    }

    #[test]
    fn places_on_the_stage_become_a_light_through_them() {
        let straight = from_points(&[[0.0, 0.0], [0.0, 2.0]]);
        assert_eq!((straight.width, straight.rotation), (2.0, 90.0));
        assert!(straight.path.is_empty());
        let bent = from_points(&[[1.0, 1.0], [3.0, 1.0], [3.0, 2.0]]);
        assert_eq!((bent.x, bent.y, bent.width, bent.height), (2.0, 1.5, 2.0, 1.0));
        assert_eq!(bent.path, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
        let flat = from_points(&[[0.0, 5.0], [1.0, 5.0], [2.0, 5.0]]);
        assert!(flat.path.iter().all(|p| p[1] == 0.5));
    }
}
