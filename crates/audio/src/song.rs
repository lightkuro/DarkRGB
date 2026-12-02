//! A whole song, read before it is played: its tempo, where every beat
//! and bar falls, and where its sections change.
//!
//! Listening live, the analysis only knows what it has heard so far, so
//! it has to guess the beat from the last few seconds and is late to
//! notice a new section. With the whole song in hand neither is needed.
//! The tempo is measured over all of it, and the beats are placed by the
//! method of Ellis ("Beat tracking by dynamic programming", 2007, the one
//! librosa uses): the chain of beats that best lines up with the hits
//! while keeping close to that tempo, chosen over the whole song at once.

use crate::analysis::Analyzer;

/// What is known about a song from reading all of it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SongAnalysis {
    /// Seconds.
    pub duration: f32,
    /// Beats a minute over the whole song; 0 if no steady beat was found.
    pub bpm: f32,
    /// When each beat falls, in seconds from the start.
    pub beats: Vec<f32>,
    /// Which beat of the first four starts a bar (0 to 3).
    pub downbeat: u8,
    /// When the song moves to a new part, in seconds, and whether that
    /// part is bigger (a drop) than the one before.
    pub sections: Vec<(f32, bool)>,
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

impl SongAnalysis {
    /// Where the beat is at `t` seconds: beats counted so far plus how
    /// far into the current one (as `beat_count + beat_phase`), and the
    /// tempo just there. None before the first beat or with no beats.
    pub fn beat_at(&self, t: f32) -> Option<(f64, f32)> {
        let beats = &self.beats;
        if beats.len() < 2 || t < beats[0] {
            return None;
        }
        let i = beats.partition_point(|b| *b <= t).saturating_sub(1);
        let (start, next) = if i + 1 < beats.len() {
            (beats[i], beats[i + 1])
        } else {
            // After the last beat the song's tempo carries on.
            let gap = 60.0 / self.bpm.max(1.0);
            let extra = ((t - beats[i]) / gap).floor();
            let start = beats[i] + extra * gap;
            return Some(((i as f64 + extra as f64) + ((t - start) / gap) as f64, self.bpm));
        };
        let gap = (next - start).max(1e-3);
        Some((i as f64 + ((t - start) / gap).clamp(0.0, 0.999) as f64, 60.0 / gap))
    }

    /// How many sections have begun by `t`, and whether the last was a drop.
    pub fn section_at(&self, t: f32) -> (u32, bool) {
        let n = self.sections.partition_point(|(at, _)| *at <= t);
        (n as u32, n > 0 && self.sections[n - 1].1)
    }
}

/// Reads a song: mono samples at `rate`.
pub fn analyse(samples: &[f32], rate: u32) -> SongAnalysis {
    let mut analyzer = Analyzer::new(rate);
    let step = analyzer.step_seconds();
    // The time each step's newest samples end at, less half a step.
    let first = {
        let n = ((rate.max(8_000) as f32 * 0.04) as usize).next_power_of_two().max(512);
        (n as f32 - n as f32 / 8.0) / rate as f32
    };
    let mut strength = Vec::new();
    let mut bass = Vec::new();
    let mut section_steps: Vec<(usize, bool)> = Vec::new();
    let mut last_section = 0u32;
    // Blocks of half a step, so that no block runs two steps: only the
    // last step's results can be read.
    let block = ((step * rate as f32) as usize / 2).max(32);
    for chunk in samples.chunks(block) {
        if analyzer.push(chunk) > 0 {
            let f = analyzer.features();
            strength.push(analyzer.onset_strength());
            bass.push(f.onsets[0]);
            if f.section != last_section {
                section_steps.push((strength.len() - 1, f.drop > 0.5));
                last_section = f.section;
            }
        }
    }
    let duration = samples.len() as f32 / rate as f32;
    let time = |k: usize| first + k as f32 * step;

    let Some(period) = song_tempo(&strength, 1.0 / step) else {
        return SongAnalysis {
            duration,
            ..SongAnalysis::default()
        };
    };
    // Weighting the bass more when placing beats was tried, and found
    // fewer of the reference beats (71% fell to 61% with three times the
    // weight), so all hits count alike.
    let beat_steps = track_beats(&strength, period);
    let beats: Vec<f32> = beat_steps.iter().map(|k| time(*k) + BEAT_SHIFT_S).collect();
    let bpm = if beats.len() >= 2 {
        // The median gap, so a few odd ones at the ends do not move it.
        let mut gaps: Vec<f32> = beats.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort_by(f32::total_cmp);
        60.0 / gaps[gaps.len() / 2]
    } else {
        0.0
    };
    // A bar starts where the bass hits most, of four places in turn.
    let downbeat = (0..4u8)
        .max_by(|a, b| {
            let sum = |d: u8| -> f32 {
                beat_steps
                    .iter()
                    .skip(d as usize)
                    .step_by(4)
                    .map(|k| bass.get(*k).copied().unwrap_or(0.0))
                    .sum()
            };
            sum(*a).total_cmp(&sum(*b))
        })
        .unwrap_or(0);
    // A section is noticed a little after it starts. Move each back to
    // the start of the bar it began in, within the last four seconds.
    let sections = section_steps
        .iter()
        .map(|(k, drop)| {
            let noticed = time(*k);
            let bar_line = beats
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i as i64 - downbeat as i64).rem_euclid(4) == 0)
                .map(|(_, b)| *b)
                .filter(|b| *b <= noticed && noticed - *b <= 4.0)
                .min_by(|a, b| {
                    let rise = |t: f32| {
                        strength
                            .get(((t - first) / step).round().max(0.0) as usize)
                            .copied()
                            .unwrap_or(0.0)
                    };
                    rise(*b).total_cmp(&rise(*a))
                });
            (bar_line.unwrap_or(noticed), *drop)
        })
        .collect();
    SongAnalysis {
        duration,
        bpm,
        beats,
        downbeat,
        sections,
    }
}

/// The beat length in steps for the whole song, from how its onset
/// strength repeats, favouring tempos near 125 as the live tracker does.
fn song_tempo(strength: &[f32], step_rate: f32) -> Option<f32> {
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
    let lag_min = (step_rate * 60.0 / MAX_BPM).floor().max(2.0) as usize;
    let lag_max = ((step_rate * 60.0 / MIN_BPM).ceil() as usize).min(len / 4);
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
            let octaves = (bpm / PRIOR_CENTRE).log2();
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
        return None;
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
    fn the_beat_is_read_from_the_grid_at_any_moment() {
        let song = SongAnalysis {
            duration: 10.0,
            bpm: 120.0,
            beats: vec![1.0, 1.5, 2.0, 2.5],
            downbeat: 0,
            sections: vec![(2.0, true), (5.0, false)],
        };
        assert_eq!(song.beat_at(0.5), None);
        let (at, bpm) = song.beat_at(1.25).unwrap();
        assert!((at - 0.5).abs() < 1e-6 && (bpm - 120.0).abs() < 1e-3);
        // Past the last beat the tempo carries on.
        let (at, _) = song.beat_at(3.25).unwrap();
        assert!((at - 4.5).abs() < 1e-4, "{at}");
        assert_eq!(song.section_at(1.0), (0, false));
        assert_eq!(song.section_at(2.5), (1, true));
        assert_eq!(song.section_at(6.0), (2, false));
    }
}
