//! Audio capture and analysis.

pub mod analysis;
#[cfg(not(target_os = "linux"))]
mod backend_cpal;
#[cfg(target_os = "linux")]
mod backend_pulse;
pub mod capture;
pub mod decode;
pub mod song;
pub mod structure;

pub use analysis::Analyzer;
pub use capture::{AudioCapture, AudioState, AudioStatus, InputDevice, SYSTEM_SOURCE, list_inputs};
pub use song::{SongAnalysis, analyse};
