//! Turns a song file into samples: MP3, AAC and M4A, FLAC, Ogg Vorbis and
//! WAV, through the pure-Rust `symphonia` decoders.

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// The longest song read: half an hour.
pub const MAX_SECONDS: f32 = 1800.0;

/// A decoded song, mixed down to one channel.
pub struct Decoded {
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Decodes a whole song. `extension` ("mp3", "flac") helps find its kind.
pub fn decode(bytes: Vec<u8>, extension: &str) -> Result<Decoded, String> {
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if !extension.is_empty() {
        hint.with_extension(extension);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("this kind of sound file cannot be read here ({e})"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("the file has no sound in it")?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("the sound in the file cannot be read here ({e})"))?;
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut samples = Vec::new();
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("the file is damaged ({e})")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A bad frame here and there is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("the file is damaged ({e})")),
        };
        let spec = *decoded.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let buf = buffer.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() * channels {
            *buf = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks(channels) {
            samples.push(frame.iter().sum::<f32>() / channels as f32);
        }
        if rate > 0 && samples.len() as f32 / rate as f32 > MAX_SECONDS {
            return Err(format!("songs longer than {} minutes are not read", MAX_SECONDS / 60.0));
        }
    }
    if rate == 0 || samples.is_empty() {
        return Err("the file has no sound in it".into());
    }
    Ok(Decoded { rate, samples })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit stereo WAV file of a tone, left and right opposite.
    fn wav(rate: u32, seconds: f32) -> Vec<u8> {
        let frames = (rate as f32 * seconds) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + frames * 4).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(frames * 4).to_le_bytes());
        for i in 0..frames {
            let v = ((i as f32 * 0.05).sin() * 16000.0) as i16;
            out.extend_from_slice(&v.to_le_bytes());
            out.extend_from_slice(&(v / 2).to_le_bytes());
        }
        out
    }

    #[test]
    fn a_wav_file_is_read_and_mixed_to_one_channel() {
        let d = decode(wav(22_050, 1.0), "wav").unwrap();
        assert_eq!(d.rate, 22_050);
        assert_eq!(d.samples.len(), 22_050);
        // Left at full and right at half: their mean, three quarters.
        let peak = d.samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.75 * 16000.0 / 32768.0).abs() < 0.01, "{peak}");
        assert!(decode(b"not a song at all".to_vec(), "mp3").is_err());
        assert!(decode(Vec::new(), "").is_err());
    }
}
