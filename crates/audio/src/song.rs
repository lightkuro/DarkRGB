//! A whole song, read before it is played: its tempo, where every beat
//! and bar falls, its parts (intro, verse, build, drop, breakdown, outro)
//! and how big each moment of it is.
//!
//! Listening live, the analysis only knows what it has heard so far, so
//! it has to guess the beat from the last few seconds and is late to
//! notice a new part. With the whole song in hand neither is needed.
//!
//! Beats come from one of two finders. darkRGB's own measures the tempo
//! over the whole song and places the beats by the method of Ellis ("Beat
//! tracking by dynamic programming", 2007, the one librosa uses). Beat
//! This! (a neural network, downloaded on request; see `beat_this.rs` in
//! the engine) also finds where bars start. The rest is the same for both:
//! bars, the song's energy bar by bar, and its parts, found where the
//! sound changes at a phrase line (`structure.rs`).

use crate::analysis::Analyzer;
use crate::structure::{Part, Phase, parts_of};

/// Bumped when what is read from a song changes, so kept readings are
/// read again.
pub const ANALYSIS_VERSION: u32 = 2;

/// What is known about a song from reading all of it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SongAnalysis {
    /// [`ANALYSIS_VERSION`] when it was read.
    #[serde(default)]
    pub version: u32,
    /// Which beat finder placed the beats: "darkrgb" or "beat_this".
    #[serde(default)]
    pub method: String,
    /// Seconds.
    pub duration: f32,
    /// Beats a minute over the whole song; 0 if no steady beat was found.
    pub bpm: f32,
    /// When each beat falls, in seconds from the start.
    pub beats: Vec<f32>,
    /// When each bar starts.
    #[serde(default)]
    pub bars: Vec<f32>,
    /// How big each bar is, 0..1 over this song: its loudness between the
    /// song's quiet and loud ends.
    #[serde(default)]
    pub energy: Vec<f32>,
    /// The song's parts, in order, covering all of it.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The tempo the song was known to have when it was read (from its tag,
    /// a lookup or the user), or 0. A reading made without it, or with
    /// another, is read again.
    #[serde(default)]
    pub known_bpm: f32,
}

/// Lowest and highest tempo looked for.
const MIN_BPM: f32 = 60.0;
const MAX_BPM: f32 = 200.0;
/// Where the tempo is most likely to be, and how widely (in octaves) it
/// strays from there. As the live tracker uses.
const PRIOR_CENTRE: f32 = 125.0;
const PRIOR_OCTAVES: f32 = 0.6;
/// How hard the beats are held to the tempo: the weight of a beat gap's
/// squared log-distance from one beat length (librosa's default).
/// 30, 300 and 800 were tried on the fifteen songs: none did better.
const TIGHTNESS: f32 = 100.0;
/// Seconds to move every beat by, so that a beat falls where the hit is
/// heard rather than where the analysis noticed it. Measured against
/// reference beats for fifteen songs.
const BEAT_SHIFT_S: f32 = 0.018;
/// A local tempo this close to the song's own is shown as the song's own.
const SAME_TEMPO: f32 = 0.03;

impl SongAnalysis {
    /// The tempo at `t`: the song's own, unless the beats around `t` keep
    /// a clearly different one (a song that speeds up or slows down).
    /// Single beats a little early or late do not move it.
    pub fn tempo_at(&self, t: f32) -> f32 {
        let beats = &self.beats;
        if beats.len() < 3 {
            return self.bpm;
        }
        let i = beats.partition_point(|b| *b <= t).min(beats.len() - 1);
        let from = i.saturating_sub(8);
        let to = (i + 8).min(beats.len() - 1);
        let mut gaps: Vec<f32> = beats[from..=to].windows(2).map(|w| w[1] - w[0]).collect();
        if gaps.is_empty() {
            return self.bpm;
        }
        gaps.sort_by(f32::total_cmp);
        let local = 60.0 / gaps[gaps.len() / 2].max(1e-3);
        if self.bpm > 0.0 && (local / self.bpm - 1.0).abs() < SAME_TEMPO {
            self.bpm
        } else {
            local
        }
    }

    /// Where the beat is at `t` seconds: beats counted so far plus how
    /// far into the current one (as `beat_count + beat_phase`), and the
    /// tempo there. None before the first beat or with no beats.
    pub fn beat_at(&self, t: f32) -> Option<(f64, f32)> {
        let beats = &self.beats;
        if beats.len() < 2 || t < beats[0] {
            return None;
        }
        let i = beats.partition_point(|b| *b <= t).saturating_sub(1);
        if i + 1 >= beats.len() {
            // After the last beat the song's tempo carries on.
            let gap = 60.0 / self.bpm.max(1.0);
            let extra = ((t - beats[i]) / gap).floor();
            let start = beats[i] + extra * gap;
            return Some(((i as f64 + extra as f64) + ((t - start) / gap) as f64, self.bpm));
        }
        let gap = (beats[i + 1] - beats[i]).max(1e-3);
        Some((
            i as f64 + ((t - beats[i]) / gap).clamp(0.0, 0.999) as f64,
            self.tempo_at(t),
        ))
    }

    /// The index of the beat that starts the first bar, for counting bars.
    pub fn first_bar_beat(&self) -> usize {
        let Some(first) = self.bars.first() else { return 0 };
        self.beats.iter().position(|b| (b - first).abs() < 0.08).unwrap_or(0)
    }

    /// The part playing at `t`, with its place in the list.
    pub fn part_at(&self, t: f32) -> Option<(usize, &Part)> {
        let i = self.parts.partition_point(|p| p.start <= t).checked_sub(1)?;
        Some((i, &self.parts[i]))
    }

    /// How big the song is at `t`, 0..1, eased between bars.
    pub fn energy_at(&self, t: f32) -> Option<f32> {
        if self.energy.is_empty() || self.bars.len() < 2 {
            return None;
        }
        let i = self
            .bars
            .partition_point(|b| *b <= t)
            .saturating_sub(1)
            .min(self.energy.len() - 1);
        let here = self.energy[i];
        let next = self.energy.get(i + 1).copied().unwrap_or(here);
        let start = self.bars[i];
        let end = self.bars.get(i + 1).copied().unwrap_or(start + 2.0);
        let k = ((t - start) / (end - start).max(1e-3)).clamp(0.0, 1.0);
        // Most of a bar keeps its own level; the last quarter leans on.
        let lean = ((k - 0.75) / 0.25).clamp(0.0, 1.0);
        Some(here + (next - here) * lean * 0.5)
    }
}

/// Where the beats are, as a beat finder gives them.
pub struct Grid {
    pub beats: Vec<f32>,
    /// Bar starts, if the finder knows them.
    pub bars: Option<Vec<f32>>,
}

/// Reads a song with darkRGB's own beat finder: mono samples at `rate`.
pub fn analyse(samples: &[f32], rate: u32) -> SongAnalysis {
    analyse_with(samples, rate, None, "darkrgb", None)
}

/// How far a beat finder's tempo may be from a known one and still be
/// taken as agreeing with it.
const KNOWN_AGREES: f32 = 0.04;

/// Reads a song, taking the beats from `grid` when one is given (another
/// beat finder's), or finding them with darkRGB's own.
///
/// `known_bpm`, when given, is the song's tempo as written down somewhere
/// (its tag, a lookup, the user). It only settles which tempo the beats run
/// at, which is what a finder most often gets wrong (half, double, two
/// thirds); where they fall is still found in the sound. A grid that runs
/// at another tempo is set aside and the beats are found again at the
/// known one.
pub fn analyse_with(
    samples: &[f32],
    rate: u32,
    grid: Option<Grid>,
    method: &str,
    known_bpm: Option<f32>,
) -> SongAnalysis {
    let known_bpm = known_bpm.filter(|b| (MIN_BPM / 2.0..=MAX_BPM * 1.5).contains(b));
    let mut analyzer = Analyzer::new(rate);
    let step = analyzer.step_seconds();
    // The time each step's newest samples end at, less half a step.
    let first = {
        let n = ((rate.max(8_000) as f32 * 0.04) as usize).next_power_of_two().max(512);
        (n as f32 - n as f32 / 8.0) / rate as f32
    };
    let mut strength = Vec::new();
    let mut bass = Vec::new();
    // Blocks of half a step, so that no block runs two steps: only the
    // last step's results can be read.
    let block = ((step * rate as f32) as usize / 2).max(32);
    for chunk in samples.chunks(block) {
        if analyzer.push(chunk) > 0 {
            let f = analyzer.features();
            strength.push(analyzer.onset_strength());
            bass.push(f.onsets[0]);
        }
    }
    let duration = samples.len() as f32 / rate as f32;
    let time = |k: usize| first + k as f32 * step;
    let step_of = |t: f32| (((t - first) / step).round().max(0.0) as usize).min(strength.len().saturating_sub(1));

    let grid = grid.filter(|g| match known_bpm {
        Some(known) => median_bpm(&g.beats).is_some_and(|b| (b / known - 1.0).abs() <= KNOWN_AGREES),
        None => true,
    });
    let (beats, bars) = match grid {
        Some(g) => (g.beats, g.bars),
        None => match song_tempo(&strength, 1.0 / step, known_bpm) {
            // Weighting the bass more when placing beats was tried, and
            // found fewer of the reference beats (71% fell to 61% with
            // three times the weight), so all hits count alike.
            Some(period) => (
                track_beats(&strength, period)
                    .iter()
                    .map(|k| time(*k) + BEAT_SHIFT_S)
                    .collect(),
                None,
            ),
            None => (Vec::new(), None),
        },
    };
    let bpm = match (median_bpm(&beats), known_bpm) {
        // The written tempo where the beats bear it out: it is exact where
        // the beats are measured to a few milliseconds.
        (Some(b), Some(known)) if (b / known - 1.0).abs() <= KNOWN_AGREES => known,
        (Some(b), _) => b,
        (None, _) => 0.0,
    };
    // Bars: as the finder says, or four beats each, starting where the
    // bass hits most of the four places.
    let bars = bars.unwrap_or_else(|| {
        if beats.len() < 8 {
            return Vec::new();
        }
        let downbeat = (0..4usize)
            .max_by(|a, b| {
                let sum = |d: usize| -> f32 {
                    beats
                        .iter()
                        .skip(d)
                        .step_by(4)
                        .map(|t| bass.get(step_of(*t)).copied().unwrap_or(0.0))
                        .sum()
                };
                sum(*a).total_cmp(&sum(*b))
            })
            .unwrap_or(0);
        beats.iter().skip(downbeat).step_by(4).copied().collect()
    });
    let mut out = SongAnalysis {
        version: ANALYSIS_VERSION,
        method: method.to_string(),
        duration,
        bpm,
        beats,
        bars,
        energy: Vec::new(),
        parts: Vec::new(),
        known_bpm: known_bpm.unwrap_or(0.0),
    };
    let busy: Vec<f32> = strength.clone();
    let (energy, parts) = parts_of(samples, rate, &out.bars, duration, |t0, t1| {
        let (a, b) = (step_of(t0), step_of(t1).max(step_of(t0) + 1));
        busy[a..b.min(busy.len())].iter().sum::<f32>() / (b - a) as f32
    });
    out.energy = energy;
    out.parts = parts;
    out
}

/// A phase as the number the sound features carry it as.
pub fn phase_number(phase: Phase) -> u8 {
    phase as u8
}

/// Beats a minute from the median gap between beats, so a few odd ones at
/// the ends do not move it.
fn median_bpm(beats: &[f32]) -> Option<f32> {
    if beats.len() < 2 {
        return None;
    }
    let mut gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f32::total_cmp);
    let gap = gaps[gaps.len() / 2];
    (gap > 0.0).then(|| 60.0 / gap)
}

/// The beat length in steps for the whole song, from how its onset
/// strength repeats, favouring tempos near 125 as the live tracker does.
/// With a known tempo, only beat lengths within a few percent of it are
/// looked at, and the song's sound picks the exact one.
fn song_tempo(strength: &[f32], step_rate: f32, known_bpm: Option<f32>) -> Option<f32> {
    let len = strength.len();
    if len < (step_rate * 4.0) as usize {
        return None;
    }
    let mean = strength.iter().sum::<f32>() / len as f32;
    let x: Vec<f32> = strength.iter().map(|v| (v - mean).max(0.0)).collect();
    let autocorr = |lag: usize| -> f32 {
        if lag >= len {
            return 0.0;
        }
        x[lag..].iter().zip(&x[..len - lag]).map(|(a, b)| a * b).sum::<f32>() / (len - lag) as f32
    };
    let (lag_min, lag_max) = match known_bpm {
        Some(known) => (
            (step_rate * 60.0 / (known * (1.0 + KNOWN_AGREES))).floor().max(2.0) as usize,
            ((step_rate * 60.0 / (known * (1.0 - KNOWN_AGREES))).ceil() as usize).min(len / 4),
        ),
        None => (
            (step_rate * 60.0 / MAX_BPM).floor().max(2.0) as usize,
            ((step_rate * 60.0 / MIN_BPM).ceil() as usize).min(len / 4),
        ),
    };
    if lag_max <= lag_min {
        return None;
    }
    let peak_near = |at: f32| -> f32 {
        let c = at.round() as isize;
        (c - 1..=c + 1)
            .filter(|l| *l > 0)
            .map(|l| autocorr(l as usize))
            .fold(f32::MIN, f32::max)
    };
    let scores: Vec<f32> = (lag_min..=lag_max)
        .map(|lag| {
            let bpm = 60.0 * step_rate / lag as f32;
            let octaves = (bpm / known_bpm.unwrap_or(PRIOR_CENTRE)).log2();
            let prior = (-0.5 * (octaves / PRIOR_OCTAVES).powi(2)).exp();
            let comb: f32 = (1..=4)
                .map(|k| if k == 1 { autocorr(lag) } else { peak_near(lag as f32 * k as f32) } / k as f32)
                .sum();
            comb * prior
        })
        .collect();
    let (best_i, best) = scores
        .iter()
        .copied()
        .enumerate()
        .fold((0, f32::MIN), |acc, (i, s)| if s > acc.1 { (i, s) } else { acc });
    if best <= 0.0 {
        // No beat in the sound near the known tempo: run at it as written.
        return known_bpm.map(|known| step_rate * 60.0 / known);
    }
    let mut lag = (lag_min + best_i) as f32;
    if best_i > 0 && best_i + 1 < scores.len() {
        let (a, b, c) = (scores[best_i - 1], best, scores[best_i + 1]);
        let denom = a - 2.0 * b + c;
        if denom.abs() > 1e-12 {
            lag += (0.5 * (a - c) / denom).clamp(-0.5, 0.5);
        }
    }
    Some(lag)
}

/// Ellis's dynamic programme: each step's best score is its own onset
/// strength plus the best score of a step one beat or so before it, less
/// a cost for how far that gap is from one beat. The beats are then read
/// back from the best place near the end.
fn track_beats(strength: &[f32], period: f32) -> Vec<usize> {
    let len = strength.len();
    // Onset strength in units of its own spread, smoothed a little.
    let mean = strength.iter().sum::<f32>() / len as f32;
    let spread = (strength.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / len as f32)
        .sqrt()
        .max(1e-9);
    let local: Vec<f32> = (0..len)
        .map(|k| {
            let from = k.saturating_sub(1);
            let to = (k + 2).min(len);
            strength[from..to].iter().sum::<f32>() / (to - from) as f32 / spread
        })
        .collect();
    let lo = (period / 2.0).round().max(1.0) as usize;
    let hi = (period * 2.0).round() as usize;
    let mut score = vec![0.0f32; len];
    let mut back = vec![usize::MAX; len];
    for k in 0..len {
        let mut best = 0.0f32;
        let mut from = usize::MAX;
        for gap in lo..=hi.min(k) {
            let j = k - gap;
            let cost = (gap as f32 / period).ln();
            let s = score[j] - TIGHTNESS * cost * cost;
            if from == usize::MAX || s > best {
                best = s;
                from = j;
            }
        }
        score[k] = local[k] + best.max(0.0);
        back[k] = if best > 0.0 { from } else { usize::MAX };
    }
    // The last beat: the best score in the final beat or so, among
    // places where the sound is still going.
    let tail = (period.ceil() as usize + 1).min(len);
    let Some(mut k) = (len - tail..len).max_by(|a, b| score[*a].total_cmp(&score[*b])) else {
        return Vec::new();
    };
    let mut beats = vec![k];
    while back[k] != usize::MAX {
        k = back[k];
        beats.push(k);
    }
    beats.reverse();
    // Beats in silence at either end are not beats.
    let quiet = mean * 0.1;
    let loud = |k: &usize| {
        strength[k.saturating_sub(2)..(*k + 3).min(len)]
            .iter()
            .any(|v| *v > quiet)
    };
    let first = beats.iter().position(loud).unwrap_or(0);
    let last = beats.iter().rposition(loud).map_or(beats.len(), |i| i + 1);
    beats[first..last.max(first)].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kick every beat, with a quieter hi-hat between, at `bpm` for `seconds`.
    fn drums(bpm: f32, seconds: f32, rate: u32) -> Vec<f32> {
        let beat = 60.0 / bpm;
        (0..(seconds * rate as f32) as usize)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let since = t % beat;
                let half = (t + beat / 2.0) % beat;
                let kick = (-since * 30.0).exp() * (std::f32::consts::TAU * 60.0 * t).sin();
                let hat = 0.3 * (-half * 200.0).exp() * ((i * 7919 % 2003) as f32 / 1001.0 - 1.0);
                0.8 * kick + hat
            })
            .collect()
    }

    #[test]
    fn a_steady_drum_loop_gets_its_tempo_and_every_beat_on_the_kick() {
        for bpm in [96.0, 128.0, 174.0] {
            let rate = 44_100;
            let song = analyse(&drums(bpm, 30.0, rate), rate);
            assert!((song.bpm / bpm - 1.0).abs() < 0.02, "{bpm}: read as {}", song.bpm);
            let beat = 60.0 / bpm;
            // Nearly every beat sits within 40 ms of a kick.
            let off: Vec<f32> = song
                .beats
                .iter()
                .map(|b| {
                    let d = b % beat;
                    d.min(beat - d)
                })
                .collect();
            let near = off.iter().filter(|d| **d < 0.04).count();
            assert!(
                near as f32 >= off.len() as f32 * 0.9,
                "{bpm}: {near} of {} on the kick",
                off.len()
            );
            assert!(
                song.beats.len() as f32 >= 30.0 / beat * 0.85,
                "{bpm}: {} beats",
                song.beats.len()
            );
        }
    }

    #[test]
    fn the_beat_is_read_from_the_grid_and_the_tempo_holds_steady() {
        // Beats at 120 with a little wobble, as real beats have.
        let beats: Vec<f32> = (0..40)
            .map(|i| 1.0 + i as f32 * 0.5 + if i % 2 == 0 { 0.004 } else { -0.004 })
            .collect();
        let song = SongAnalysis {
            bpm: 120.0,
            beats,
            ..SongAnalysis::default()
        };
        assert_eq!(song.beat_at(0.5), None);
        let (at, bpm) = song.beat_at(1.25).unwrap();
        assert!((at - 0.5).abs() < 0.02);
        // Every moment reads the song's own tempo, not each gap's.
        for t in [2.1, 5.3, 9.9, 15.0] {
            assert_eq!(song.beat_at(t).unwrap().1, 120.0);
        }
        assert_eq!(bpm, 120.0);
        // Past the last beat the tempo carries on.
        let (at, _) = song.beat_at(21.25).unwrap();
        assert!((at - 40.5).abs() < 0.05, "{at}");
        // A song that slows to 100 for a while reads 100 there.
        let mut slowing: Vec<f32> = (0..20).map(|i| i as f32 * 0.5).collect();
        let last = *slowing.last().unwrap();
        slowing.extend((1..30).map(|i| last + i as f32 * 0.6));
        let song = SongAnalysis {
            bpm: 120.0,
            beats: slowing,
            ..SongAnalysis::default()
        };
        assert!((song.tempo_at(22.0) - 100.0).abs() < 1.0, "{}", song.tempo_at(22.0));
    }

    #[test]
    fn a_known_tempo_settles_the_level_and_sets_aside_a_grid_at_another() {
        let rate = 22_050;
        // Kicks on every beat at 140, with a softer hat between: read
        // alone, a finder may take it at 70 or at 140.
        let bpm = 140.0;
        let song = drums(bpm, 30.0, rate);
        for known in [140.0f32, 70.0] {
            let read = analyse_with(&song, rate, None, "darkrgb", Some(known));
            assert!((read.bpm / known - 1.0).abs() < 0.02, "{known}: read as {}", read.bpm);
            assert_eq!(read.known_bpm, known);
        }
        // A grid at half the known tempo is not used.
        let half = Grid {
            beats: (0..30).map(|i| i as f32 * 60.0 / 70.0).collect(),
            bars: None,
        };
        let read = analyse_with(&song, rate, Some(half), "beat_this", Some(140.0));
        assert!((read.bpm - 140.0).abs() < 1.0, "{}", read.bpm);
        // A grid that agrees is kept as it is, with the written tempo.
        let agrees = Grid {
            beats: (0..60).map(|i| 0.01 + i as f32 * 60.0 / 139.0).collect(),
            bars: None,
        };
        let read = analyse_with(&song, rate, Some(agrees), "beat_this", Some(140.0));
        assert_eq!(read.beats[0], 0.01);
        assert_eq!(read.bpm, 140.0);
        // No known tempo: the reading is as before.
        assert_eq!(analyse(&song, rate).known_bpm, 0.0);
    }
}
