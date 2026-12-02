//! Beat This!, an optional beat finder for songs darkRGB plays itself.
//!
//! Beat This! ("Accurate and Generalizable Beat Tracking", ISMIR 2024, by
//! the Institute of Computational Perception at JKU Linz) is a neural
//! network that finds beats and the starts of bars. It runs here through
//! the `beat-this` crate's pure-Rust port (MIT licence), on its small model.
//! The model files are not in darkRGB's download: they are fetched when
//! the user asks for them, from the port's repository, and kept only if
//! they match the checksums below.

use std::path::{Path, PathBuf};

use beat_this::{BeatThis, RtenRuntime};
use darkrgb_audio::song::Grid;
use serde::Serialize;

/// The two model files: the sound's front end, and the network itself.
pub const FILES: [ModelFile; 2] = [
    ModelFile {
        name: "mel_spectrogram.onnx",
        url: "https://raw.githubusercontent.com/danigb/beat-this-rs/main/models/mel_spectrogram.onnx",
        sha256: "fdd59e65c515331308e4c8841edf99972deca646bdf6197744c2a5b7755e3de9",
        size: 270_742,
    },
    ModelFile {
        name: "beat_this_small.onnx",
        url: "https://raw.githubusercontent.com/danigb/beat-this-rs/main/models/beat_this_small.onnx",
        sha256: "a5f8d39d989f31859454ba27afe61c5317ca95e4d9373e6853e5361b8937172f",
        size: 10_555_592,
    },
];

pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

/// Where the model files are kept: beside the shows, in `models`.
pub fn models_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(crate::APP_NAME)
        .join("models")
}

/// Whether both files are there, at their right sizes.
pub fn installed_in(dir: &Path) -> bool {
    FILES
        .iter()
        .all(|f| std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.size))
}

/// Fetches both files into `dir`, checking each against its checksum.
/// `progress` is told bytes so far and the total.
pub fn download(dir: &Path, progress: impl Fn(u64, u64)) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make a folder for the beat finder: {e}"))?;
    let total: u64 = FILES.iter().map(|f| f.size).sum();
    let mut done = 0;
    for file in &FILES {
        let target = dir.join(file.name);
        if std::fs::metadata(&target).is_ok_and(|m| m.len() == file.size)
            && crate::update::sha256_of(&target).is_ok_and(|s| s == file.sha256)
        {
            done += file.size;
            continue;
        }
        let part = dir.join(format!("{}.part", file.name));
        let _ = std::fs::remove_file(&part);
        let (tx, rx) = std::sync::mpsc::channel();
        let (url, to) = (file.url.to_string(), part.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::fetch(&url, Some(&to)));
        });
        let outcome = loop {
            match rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(outcome) => break outcome,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                    progress(done + got.min(file.size), total);
                }
                Err(_) => break Err("the download stopped".into()),
            }
        };
        outcome.map_err(|e| e.replace("the update", "the beat finder"))?;
        if crate::update::sha256_of(&part)? != file.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "{} did not match its checksum, so it was thrown away",
                file.name
            ));
        }
        std::fs::rename(&part, &target).map_err(|e| format!("could not keep {}: {e}", file.name))?;
        done += file.size;
        progress(done, total);
    }
    Ok(())
}

/// Finds the beats and bars of a song with the model in `dir`.
pub fn grid(dir: &Path, samples: &[f32], rate: u32) -> Result<Grid, String> {
    let mut tracker = BeatThis::new(&RtenRuntime, &dir.join(FILES[0].name), &dir.join(FILES[1].name))
        .map_err(|e| format!("the beat finder could not be loaded ({e})"))?;
    let found = tracker
        .analyze_audio(samples, rate)
        .map_err(|e| format!("the beat finder could not read the song ({e})"))?;
    if found.beats.len() < 2 {
        return Err("the beat finder found no beat in the song".into());
    }
    let bars = (found.downbeats.len() >= 4).then_some(found.downbeats);
    Ok(Grid {
        beats: found.beats,
        bars,
    })
}

/// Fetching the model, as clients are told.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FinderStatus {
    /// "darkrgb" or "beat_this".
    pub chosen: String,
    /// The Beat This! model is on this computer.
    pub installed: bool,
    pub downloading: bool,
    pub got: u64,
    pub total: u64,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_known_by_size_and_checksum() {
        let dir = std::env::temp_dir().join(format!("darkrgb-beat-this-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!installed_in(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        for f in &FILES {
            std::fs::write(dir.join(f.name), b"too short").unwrap();
            assert_eq!(f.sha256.len(), 64);
        }
        assert!(!installed_in(&dir), "the wrong sizes are not taken for the model");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Runs only where the model has been fetched: set
    /// `DARKRGB_BEAT_THIS_MODELS` to its folder.
    #[test]
    fn a_drum_loop_is_read_with_the_model_where_it_is_installed() {
        let Some(dir) = std::env::var_os("DARKRGB_BEAT_THIS_MODELS").map(PathBuf::from) else {
            return;
        };
        let rate = 22_050;
        let samples: Vec<f32> = (0..rate * 20)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (-(t % 0.5) * 30.0).exp() * (std::f32::consts::TAU * 60.0 * t).sin() * 0.8
            })
            .collect();
        let g = grid(&dir, &samples, rate as u32).unwrap();
        let gaps: Vec<f32> = g.beats.windows(2).map(|w| w[1] - w[0]).collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(f32::total_cmp);
        assert!((sorted[sorted.len() / 2] - 0.5).abs() < 0.02, "{gaps:?}");
    }
}
