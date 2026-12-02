//! Turns a song file into samples: MP3, AAC and M4A, FLAC, Ogg Vorbis and
//! WAV, through the pure-Rust `symphonia` decoders.

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::Hint;

/// The longest song read: half an hour.
pub const MAX_SECONDS: f32 = 1800.0;

/// A decoded song, mixed down to one channel.
pub struct Decoded {
    pub rate: u32,
    pub samples: Vec<f32>,
    pub tags: Tags,
}

/// What the file says about itself, where it says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// The tempo written in the file (ID3 `TBPM`, Vorbis `BPM`), if it is a
    /// believable one.
    pub bpm: Option<f32>,
}

impl Tags {
    fn take(&mut self, revision: &MetadataRevision) {
        for tag in revision.tags() {
            let text = tag.value.to_string();
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) if self.title.is_none() => self.title = Some(text.to_string()),
                Some(StandardTagKey::Artist) if self.artist.is_none() => self.artist = Some(text.to_string()),
                Some(StandardTagKey::Bpm) if self.bpm.is_none() => self.bpm = tempo_of(text),
                _ => {}
            }
        }
    }
}

/// A written tempo, if it is one darkRGB could follow: "128", "127.9",
/// "128 BPM". Zero and nonsense are taken as no tempo.
pub fn tempo_of(text: &str) -> Option<f32> {
    let number: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let bpm: f32 = number.parse().ok()?;
    (40.0..=250.0).contains(&bpm).then_some(bpm)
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
    let mut tags = Tags::default();
    let mut probed = probed;
    if let Some(revision) = probed.metadata.get().as_ref().and_then(|m| m.current()) {
        tags.take(revision);
    }
    let mut format = probed.format;
    if let Some(revision) = format.metadata().current() {
        tags.take(revision);
    }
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
    Ok(Decoded { rate, samples, tags })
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
        assert_eq!(d.tags, Tags::default());
    }

    #[test]
    fn a_written_tempo_is_taken_only_when_it_is_believable() {
        assert_eq!(tempo_of("128"), Some(128.0));
        assert_eq!(tempo_of(" 127,9 BPM"), Some(127.9));
        assert_eq!(tempo_of("0"), None);
        assert_eq!(tempo_of("fast"), None);
        assert_eq!(tempo_of("1280"), None);
    }

    /// An MP3 with an ID3 tag in front: the tag is read even though the
    /// sound after it is not a real song.
    #[test]
    fn the_tempo_title_and_artist_are_read_from_an_id3_tag() {
        fn frame(id: &[u8], text: &str) -> Vec<u8> {
            let mut body = vec![3u8]; // UTF-8
            body.extend_from_slice(text.as_bytes());
            let mut out = id.to_vec();
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend(body);
            out
        }
        let mut frames = frame(b"TIT2", "Night Drive");
        frames.extend(frame(b"TPE1", "The Testers"));
        frames.extend(frame(b"TBPM", "124"));
        let size = frames.len() as u32;
        let mut file = b"ID3\x04\x00\x00".to_vec();
        file.extend(
            [
                (size >> 21) & 0x7f,
                (size >> 14) & 0x7f,
                (size >> 7) & 0x7f,
                size & 0x7f,
            ]
            .map(|b| b as u8),
        );
        file.extend(frames);
        file.extend(wav(22_050, 0.5));
        let d = decode(file, "wav").unwrap();
        assert_eq!(d.tags.title.as_deref(), Some("Night Drive"));
        assert_eq!(d.tags.artist.as_deref(), Some("The Testers"));
        assert_eq!(d.tags.bpm, Some(124.0));
    }
}
