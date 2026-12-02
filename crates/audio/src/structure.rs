//! The parts of a song: where it changes, and what each part is.
//!
//! Songs change at phrase lines: every four or eight bars. Each bar is
//! described by its sound (the power in eight bands from low to high) and
//! how busy it is (how strongly hits come), and at each phrase line the
//! four bars before are compared with the four after. Where they differ
//! most, a new part starts. Each part is then named by how big it is and
//! where it sits: an intro and an outro at the ends, verses in the middle,
//! drops where it is biggest, breakdowns where it falls quiet, and a build
//! where it rises into a drop. Parts that sound alike share a group, so a
//! chorus that comes back is known as the same one.
//!
//! This is a method of darkRGB's own, from the general approach of music
//! structure analysis (novelty at boundaries, then grouping); it has not
//! been measured against annotated songs.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

/// What a part of a song is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Phase {
    #[default]
    Unknown = 0,
    Intro = 1,
    Verse = 2,
    Build = 3,
    Drop = 4,
    Breakdown = 5,
    Outro = 6,
}

/// One part of a song.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Part {
    pub start: f32,
    pub end: f32,
    pub phase: Phase,
    /// How big it is, 0..1 over the song.
    pub energy: f32,
    /// Parts that sound alike share a number: 0 for the first kind, 1 for
    /// the next new kind, and so on.
    pub group: u8,
    /// How much bigger than the part before (negative: smaller).
    pub lift: f32,
}

/// Bands the sound of a bar is described by, from 40 Hz to 16 kHz.
const BANDS: usize = 8;
/// Bars compared either side of a phrase line.
const SIDE: usize = 4;
/// Bars in a phrase.
const PHRASE: usize = 4;
/// Energy above which a part is a drop, and below which a breakdown.
const BIG: f32 = 0.68;
const QUIET: f32 = 0.38;
/// How far below the song's biggest part a drop may be.
const NEAR_BIGGEST: f32 = 0.15;
/// The fewest seconds a part lasts on average: a long song is not cut
/// into dozens of parts.
const SECONDS_A_PART: f32 = 12.0;

/// Finds each bar's energy and the song's parts. `bars` are bar starts in
/// seconds (an empty list when no beat was found: blocks of two seconds
/// stand in for bars); `busy(t0, t1)` says how strongly hits come between
/// two times.
pub fn parts_of(
    samples: &[f32],
    rate: u32,
    bars: &[f32],
    duration: f32,
    busy: impl Fn(f32, f32) -> f32,
) -> (Vec<f32>, Vec<Part>) {
    // The blocks the song is measured in: bars, or two seconds each.
    let mut starts: Vec<f32> = if bars.len() >= 8 {
        bars.to_vec()
    } else {
        (0..(duration / 2.0).ceil() as usize).map(|i| i as f32 * 2.0).collect()
    };
    if starts.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let first_start = starts[0];
    let blocks: Vec<(f32, f32)> = (0..starts.len())
        .map(|i| (starts[i], starts.get(i + 1).copied().unwrap_or(duration).min(duration)))
        .filter(|(a, b)| b > a)
        .collect();
    starts.truncate(blocks.len());
    let n = blocks.len();
    if n < 2 {
        return (Vec::new(), Vec::new());
    }

    // Each block's loudness, sound and busyness.
    let fft = FftPlanner::<f32>::new().plan_fft_forward(FRAME);
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos())
        .collect();
    let edges = band_edges(rate);
    let mut loud = Vec::with_capacity(n);
    let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(n);
    let mut busyness = Vec::with_capacity(n);
    let mut buf = vec![Complex::new(0.0f32, 0.0); FRAME];
    for &(t0, t1) in &blocks {
        let a = ((t0 * rate as f32) as usize).min(samples.len());
        let b = ((t1 * rate as f32) as usize).clamp(a, samples.len());
        let piece = &samples[a..b];
        let rms = (piece.iter().map(|s| s * s).sum::<f32>() / piece.len().max(1) as f32).sqrt();
        loud.push(20.0 * (rms + 1e-6).log10());
        let mut power = [0.0f32; BANDS];
        let mut frames = 0;
        let mut at = 0;
        loop {
            let frame = &piece[at.min(piece.len())..(at + FRAME).min(piece.len())];
            if frame.is_empty() && frames > 0 {
                break;
            }
            for (i, c) in buf.iter_mut().enumerate() {
                *c = Complex::new(frame.get(i).copied().unwrap_or(0.0) * window[i], 0.0);
            }
            fft.process(&mut buf);
            for (k, p) in power.iter_mut().enumerate() {
                let (lo, hi) = edges[k];
                *p += buf[lo..hi].iter().map(|c| c.norm_sqr()).sum::<f32>() / (hi - lo).max(1) as f32;
            }
            frames += 1;
            at += FRAME;
            if at >= piece.len() {
                break;
            }
        }
        let mut v: Vec<f32> = power
            .iter()
            .map(|p| 10.0 * (p / frames as f32 + 1e-12).log10())
            .collect();
        let busy_here = busy(t0, t1);
        busyness.push(busy_here);
        v.push(busy_here);
        vectors.push(v);
    }

    // Energy, 0..1 over the song: loudness mostly, busyness a little.
    let loud_n = spread(&loud, 0.10, 0.95);
    let busy_n = spread(&busyness, 0.10, 0.95);
    let raw: Vec<f32> = loud_n
        .iter()
        .zip(&busy_n)
        .map(|(l, b)| (0.8 * l + 0.2 * b).clamp(0.0, 1.0))
        .collect();
    // A single loud bar (a crash at the top of a phrase) is not a bigger
    // moment: the middle of each three bars, then a gentle average.
    let median: Vec<f32> = (0..raw.len())
        .map(|i| {
            let mut w = [raw[i.saturating_sub(1)], raw[i], raw[(i + 1).min(raw.len() - 1)]];
            w.sort_by(f32::total_cmp);
            w[1]
        })
        .collect();
    let energy: Vec<f32> = (0..median.len())
        .map(|i| (median[i.saturating_sub(1)] + 2.0 * median[i] + median[(i + 1).min(median.len() - 1)]) / 4.0)
        .collect();

    // Each measure in units of its own spread over the song.
    let dims = vectors[0].len();
    for d in 0..dims {
        let column: Vec<f32> = vectors.iter().map(|v| v[d]).collect();
        let mean = column.iter().sum::<f32>() / n as f32;
        let sd = (column.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n as f32)
            .sqrt()
            .max(1e-6);
        for v in &mut vectors {
            v[d] = (v[d] - mean) / sd;
        }
    }

    // How different the bars after each line are from those before it.
    let mean_of = |from: usize, to: usize| -> Vec<f32> {
        let mut m = vec![0.0f32; dims];
        for v in &vectors[from..to] {
            for (a, b) in m.iter_mut().zip(v) {
                *a += b;
            }
        }
        m.iter_mut().for_each(|a| *a /= (to - from).max(1) as f32);
        m
    };
    let distance = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt();
    let novelty: Vec<f32> = (0..n)
        .map(|j| {
            if j < 2 || j + 2 > n {
                return 0.0;
            }
            let before = mean_of(j.saturating_sub(SIDE), j);
            let after = mean_of(j, (j + SIDE).min(n));
            distance(&before, &after)
        })
        .collect();
    // Which bar of each phrase the lines fall on: where the changes are.
    let offset = (0..PHRASE)
        .max_by(|a, b| {
            // Squared, so that a clear change counts for more than the
            // blur around it, which spills onto the lines either side.
            let sum = |p: usize| novelty.iter().skip(p).step_by(PHRASE).map(|v| v * v).sum::<f32>();
            sum(*a).total_cmp(&sum(*b))
        })
        .unwrap_or(0);
    let lines: Vec<usize> = (offset..n).step_by(PHRASE).filter(|j| *j >= 2 && j + 2 <= n).collect();
    let values: Vec<f32> = lines.iter().map(|j| novelty[*j]).collect();
    // The usual change at a line, leaving out the biggest tenth: the
    // silence at the end of a song, or one huge drop, would otherwise
    // hide every ordinary change between verse and chorus.
    let mut sorted = values.clone();
    sorted.sort_by(f32::total_cmp);
    sorted.truncate((sorted.len() * 9).div_ceil(10).max(1));
    let usual = sorted.iter().sum::<f32>() / sorted.len().max(1) as f32;
    let mut cuts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(k, j)| {
            let here = novelty[**j];
            let before = k.checked_sub(1).map_or(0.0, |p| novelty[lines[p]]);
            let after = lines.get(k + 1).map_or(0.0, |q| novelty[*q]);
            // Above the average change at a phrase line: a big change
            // elsewhere in the song does not hide a smaller real one.
            here >= before && here >= after && here > usual * 1.1
        })
        .map(|(_, j)| *j)
        .collect();
    // Not too many: the strongest, at most one for every so many seconds.
    let most = ((duration / SECONDS_A_PART) as usize).max(1);
    if cuts.len() > most {
        cuts.sort_by(|a, b| novelty[*b].total_cmp(&novelty[*a]));
        cuts.truncate(most);
        cuts.sort_unstable();
    }

    // The parts between the cuts.
    let mut bounds = vec![0usize];
    bounds.extend(cuts);
    bounds.push(n);
    let mut parts: Vec<Part> = Vec::new();
    let mut means: Vec<Vec<f32>> = Vec::new();
    for w in bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let e = energy[a..b].iter().sum::<f32>() / (b - a) as f32;
        parts.push(Part {
            start: if a == 0 { 0.0f32.min(first_start) } else { blocks[a].0 },
            end: if b == n { duration } else { blocks[b].0 },
            phase: Phase::Unknown,
            energy: e,
            group: 0,
            lift: parts.last().map_or(0.0, |p: &Part| e - p.energy),
        });
        means.push(mean_of(a, b));
    }

    // Names, by size and place.
    // A drop is among the biggest parts of this song, not merely loud.
    let biggest = parts.iter().map(|p| p.energy).fold(0.0f32, f32::max);
    for part in &mut parts {
        let e = part.energy;
        part.phase = if e >= BIG && e >= biggest - NEAR_BIGGEST {
            Phase::Drop
        } else if e <= QUIET {
            Phase::Breakdown
        } else {
            Phase::Verse
        };
    }
    // Builds: the bars leading into a drop that rise into it. A part
    // that rises all through is a build; one that rises only at its end
    // has that end cut off at the phrase line where the rise starts.
    let rises = |a: usize, b: usize| -> bool {
        let half = ((b - a) / 2).max(1);
        let avg = |v: &[f32], x: usize, y: usize| v[x..y].iter().sum::<f32>() / (y - x).max(1) as f32;
        avg(&energy, b - half, b) - avg(&energy, a, a + half) > 0.06
            || avg(&busy_n, b - half, b) - avg(&busy_n, a, a + half) > 0.1
    };
    let mut k = 0;
    while k < parts.len() {
        let next_big = parts.get(k + 1).is_some_and(|p| p.phase == Phase::Drop);
        if parts[k].phase == Phase::Drop || !next_big {
            k += 1;
            continue;
        }
        let (a, b) = (bounds[k], bounds[k + 1]);
        if rises(a, b) && (b - a) <= 2 * PHRASE * 2 {
            parts[k].phase = Phase::Build;
            k += 1;
            continue;
        }
        // The earliest phrase line, at least a phrase into the part, from
        // which the rest rises.
        let split = (a + PHRASE..b.saturating_sub(PHRASE - 1))
            .filter(|j| *j % PHRASE == offset)
            .find(|j| rises(*j, b) && energy[*j..b].iter().sum::<f32>() / (b - j) as f32 > parts[k].energy);
        match split {
            Some(j) => {
                let e_before = energy[a..j].iter().sum::<f32>() / (j - a) as f32;
                let e_after = energy[j..b].iter().sum::<f32>() / (b - j) as f32;
                let mut build = parts[k];
                parts[k].end = blocks[j].0;
                parts[k].energy = e_before;
                build.start = blocks[j].0;
                build.energy = e_after;
                build.lift = e_after - e_before;
                build.phase = Phase::Build;
                parts.insert(k + 1, build);
                bounds.insert(k + 1, j);
                means[k] = mean_of(a, j);
                means.insert(k + 1, mean_of(j, b));
                k += 2;
            }
            None => {
                if rises(a, b) {
                    parts[k].phase = Phase::Build;
                }
                k += 1;
            }
        }
    }
    let count = parts.len();
    if count > 1 {
        if parts[0].phase != Phase::Drop {
            parts[0].phase = Phase::Intro;
        }
        let last = count - 1;
        if parts[last].phase != Phase::Drop || parts[last].lift < -0.1 {
            parts[last].phase = Phase::Outro;
        }
    }

    // Groups: parts that sound alike.
    let mut pair_distances: Vec<f32> = Vec::new();
    for i in 0..count {
        for j in i + 1..count {
            pair_distances.push(distance(&means[i], &means[j]));
        }
    }
    pair_distances.sort_by(f32::total_cmp);
    let close = pair_distances.get(pair_distances.len() / 2).copied().unwrap_or(0.0) * 0.6;
    let mut next_group = 0u8;
    for i in 0..count {
        let alike = (0..i).find(|j| distance(&means[i], &means[*j]) < close);
        parts[i].group = match alike {
            Some(j) => parts[j].group,
            None => {
                next_group = next_group.saturating_add(1);
                next_group - 1
            }
        };
    }
    (energy, parts)
}

/// Samples in each FFT frame a bar is measured with.
const FRAME: usize = 4096;

/// The FFT bins each band covers.
fn band_edges(rate: u32) -> [(usize, usize); BANDS] {
    let top = 16_000.0f32.min(rate as f32 * 0.45);
    let hz_per_bin = rate as f32 / FRAME as f32;
    let mut out = [(1usize, 2usize); BANDS];
    for (k, e) in out.iter_mut().enumerate() {
        let lo = 40.0 * (top / 40.0).powf(k as f32 / BANDS as f32);
        let hi = 40.0 * (top / 40.0).powf((k + 1) as f32 / BANDS as f32);
        let a = ((lo / hz_per_bin) as usize).clamp(1, FRAME / 2 - 1);
        let b = ((hi / hz_per_bin) as usize).clamp(a + 1, FRAME / 2);
        *e = (a, b);
    }
    out
}

/// Places each value between the song's low and high ends (the given
/// quantiles), 0..1.
fn spread(values: &[f32], low: f32, high: f32) -> Vec<f32> {
    if values.is_empty() {
        return Vec::new();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let q = |p: f32| sorted[((sorted.len() - 1) as f32 * p).round() as usize];
    let (lo, hi) = (q(low), q(high));
    values
        .iter()
        .map(|v| ((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up song at 120: 16 bars of quiet keys, 16 of drums and bass,
    /// 8 rising, 16 loud, 8 quiet. Returns the samples and bar starts.
    fn song(rate: u32) -> (Vec<f32>, Vec<f32>) {
        let bar = 2.0f32;
        let plan: [(usize, f32, bool, bool); 5] = [
            (16, 0.08, false, false),
            (16, 0.3, true, false),
            (8, 0.3, true, true),
            (16, 0.9, true, false),
            (8, 0.06, false, false),
        ];
        let mut samples = Vec::new();
        let mut bars = Vec::new();
        let mut t0 = 0.0f32;
        for (count, level, drums, rising) in plan {
            for b in 0..count {
                bars.push(t0);
                let level = if rising {
                    level + 0.15 * b as f32 / count as f32
                } else {
                    level
                };
                for i in 0..(bar * rate as f32) as usize {
                    let t = i as f32 / rate as f32;
                    let keys = (std::f32::consts::TAU * 440.0 * t).sin() * 0.4;
                    let kick = if drums {
                        (-(t % 0.5) * 25.0).exp() * (std::f32::consts::TAU * 55.0 * t).sin()
                    } else {
                        0.0
                    };
                    let hat = if drums {
                        ((i * 7919 % 2003) as f32 / 1001.0 - 1.0) * (-((t + 0.25) % 0.5) * 80.0).exp() * 0.3
                    } else {
                        0.0
                    };
                    samples.push(level * (keys + kick + hat));
                }
                t0 += bar;
            }
        }
        (samples, bars)
    }

    #[test]
    fn a_song_is_cut_where_it_changes_and_its_parts_named() {
        let rate = 22_050;
        let (samples, bars) = song(rate);
        let duration = samples.len() as f32 / rate as f32;
        let busy = |t0: f32, t1: f32| {
            // Busy where the drums are: bars 16 to 55.
            let mid = (t0 + t1) / 2.0;
            if (32.0..112.0).contains(&mid) { 1.0 } else { 0.1 }
        };
        let (energy, parts) = parts_of(&samples, rate, &bars, duration, busy);
        assert_eq!(energy.len(), bars.len());
        let starts: Vec<f32> = parts.iter().map(|p| p.start).collect();
        let phases: Vec<Phase> = parts.iter().map(|p| p.phase).collect();
        // Cuts at the changes: 32 s (drums in), 80 s (the loud part), 112 s
        // (quiet again). The rise from 64 s may or may not be cut apart.
        for change in [32.0, 80.0, 112.0] {
            assert!(
                starts.iter().any(|s| (s - change).abs() < 0.01),
                "no cut at {change}: {starts:?} {phases:?}"
            );
        }
        assert_eq!(phases.first(), Some(&Phase::Intro), "{phases:?}");
        assert_eq!(phases.last(), Some(&Phase::Outro), "{phases:?}");
        let loud = parts.iter().find(|p| (p.start - 80.0).abs() < 0.01).unwrap();
        assert_eq!(loud.phase, Phase::Drop, "{phases:?}");
        assert!(loud.lift > 0.2);
        // The part before the drop rises into it.
        let before = parts.iter().rev().find(|p| p.start < 80.0).unwrap();
        assert_eq!(before.phase, Phase::Build, "{phases:?}");
        // The quiet start and end sound alike.
        assert_eq!(parts.first().unwrap().group, parts.last().unwrap().group, "{parts:?}");
        // Bars are cut into no more parts than the length allows.
        assert!(parts.len() <= (duration / SECONDS_A_PART) as usize + 1);
    }

    #[test]
    fn without_bars_the_song_is_measured_in_blocks() {
        let rate = 16_000;
        let samples: Vec<f32> = (0..rate * 40)
            .map(|i| if i < rate * 20 { 0.05 } else { 0.8 } * ((i as f32) * 0.07).sin())
            .collect();
        let (energy, parts) = parts_of(&samples, rate, &[], 40.0, |_, _| 0.5);
        assert_eq!(energy.len(), 20);
        assert!(parts.iter().any(|p| (p.start - 20.0).abs() < 0.01), "{parts:?}");
    }
}
