//! The music player: songs kept on this computer, played by the window,
//! and listened to straight from the file.
//!
//! The window plays the sound, because that is where the speakers are,
//! and says four times a second where the song has got to. The engine
//! keeps the same file. Before a song plays it is decoded and read whole
//! (`darkrgb_audio::song`), which gives its tempo, every beat and where
//! its sections change. While it plays, the lights hear the file itself
//! at the place the window is playing, instead of what the computer's
//! sound output gives back: nothing else mixed in, no capture to set up,
//! and the beat taken from the grid found over the whole song.

use std::path::Path;
use std::sync::Arc;

use darkrgb_audio::decode::decode;
use darkrgb_audio::{Analyzer, SongAnalysis};
use darkrgb_core::AudioFeatures;
use serde::{Deserialize, Serialize};

/// The most songs kept in the player's list.
pub const MAX_TRACKS: usize = 500;

/// One song in the player's list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// The file the song is kept as, in the songs folder.
    pub file: String,
    pub name: String,
    /// Known once the song has been read; 0 until then.
    #[serde(default)]
    pub seconds: f32,
    /// The tempo the song was read at.
    #[serde(default)]
    pub bpm: f32,
    /// From the file's tags, once it has been read.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    /// The tempo written in the file's tags; 0 if none.
    #[serde(default)]
    pub tag_bpm: f32,
    /// The tempo found by looking the song up; 0 if none.
    #[serde(default)]
    pub found_bpm: f32,
    /// The page the found tempo came from.
    #[serde(default)]
    pub found_at: Option<String>,
    /// The tempo the user set; 0 if none.
    #[serde(default)]
    pub your_bpm: f32,
}

impl Track {
    /// The tempo the song is known to have, and where it is known from:
    /// what the user set, what was looked up, what the file says.
    pub fn known_bpm(&self) -> Option<(f32, &'static str)> {
        [
            (self.your_bpm, "you"),
            (self.found_bpm, "lookup"),
            (self.tag_bpm, "tag"),
        ]
        .into_iter()
        .find(|(b, _)| *b > 0.0)
    }
}

/// What happens at the end of a song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// The next song, and round to the first after the last.
    #[default]
    All,
    /// The same song again.
    One,
    /// The next song, and stop after the last.
    Off,
}

/// What clients are told about the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PlayerStatus {
    pub current: Option<String>,
    pub playing: bool,
    /// Seconds into the song, as of when this was sent.
    pub position: f64,
    pub repeat: Repeat,
    pub shuffle: bool,
    /// The lights listen to the song itself while it plays.
    pub listen: bool,
    /// They are doing so now.
    pub direct: bool,
    /// A song being read before it can be listened to directly.
    pub reading: Option<String>,
    /// What reading the playing song found, once it has been read.
    pub map: Option<SongMap>,
    /// The song whose tempo is being looked up.
    pub looking_up: Option<String>,
    pub lookup_note: Option<LookupNote>,
}

/// How looking a song's tempo up went.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LookupNote {
    pub file: String,
    pub ok: bool,
    pub message: String,
}

/// The playing song as read: its tempo, which finder read it, and its parts.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SongMap {
    pub file: String,
    pub method: String,
    pub bpm: f32,
    pub bars: usize,
    pub parts: Vec<darkrgb_audio::structure::Part>,
}

/// Which song plays and where it is.
#[derive(Clone, Debug)]
pub struct Player {
    pub current: Option<String>,
    pub playing: bool,
    position: f64,
    /// The engine time `position` was true at.
    anchor: f64,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub listen: bool,
    /// Songs played, newest last, for going back while shuffling.
    played: Vec<String>,
    /// A number that changes each time a song is picked by chance.
    seed: u64,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            current: None,
            playing: false,
            position: 0.0,
            anchor: 0.0,
            repeat: Repeat::All,
            shuffle: false,
            listen: true,
            played: Vec::new(),
            seed: 0x9e37_79b9_7f4a_7c15,
        }
    }
}

impl Player {
    pub fn position(&self, now: f64) -> f64 {
        if self.playing {
            (self.position + (now - self.anchor)).max(0.0)
        } else {
            self.position
        }
    }

    pub fn play(&mut self, now: f64, file: &str, from: f64) {
        if self.current.as_deref() != Some(file) {
            if let Some(old) = self.current.take() {
                self.played.push(old);
                if self.played.len() > 100 {
                    self.played.remove(0);
                }
            }
            self.current = Some(file.to_string());
        }
        self.playing = true;
        self.position = from.max(0.0);
        self.anchor = now;
    }

    pub fn pause(&mut self, now: f64) {
        self.position = self.position(now);
        self.anchor = now;
        self.playing = false;
    }

    pub fn resume(&mut self, now: f64) {
        if self.current.is_some() {
            self.anchor = now;
            self.playing = true;
        }
    }

    pub fn seek(&mut self, now: f64, position: f64) {
        self.position = position.max(0.0);
        self.anchor = now;
    }

    /// Where the window says the song is. Returns whether that differs
    /// enough from the engine's own reckoning for clients to be told.
    pub fn sync(&mut self, now: f64, position: f64) -> bool {
        let moved = (self.position(now) - position).abs() > 0.5;
        self.position = position.max(0.0);
        self.anchor = now;
        moved
    }

    /// The song after the current one in `tracks`, by the repeat and
    /// shuffle settings. `ended` is true when the song ran out by itself,
    /// false when Next was pressed (which always moves on).
    pub fn next(&mut self, tracks: &[Track], ended: bool) -> Option<String> {
        if tracks.is_empty() {
            return None;
        }
        let here = self
            .current
            .as_ref()
            .and_then(|c| tracks.iter().position(|t| &t.file == c));
        if ended && self.repeat == Repeat::One {
            return self.current.clone();
        }
        if self.shuffle && tracks.len() > 1 {
            // A different song, by chance.
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            let mut pick = (self.seed % tracks.len() as u64) as usize;
            if Some(pick) == here {
                pick = (pick + 1) % tracks.len();
            }
            return Some(tracks[pick].file.clone());
        }
        match here {
            Some(i) if i + 1 < tracks.len() => Some(tracks[i + 1].file.clone()),
            Some(_) if ended && self.repeat == Repeat::Off => None,
            _ => Some(tracks[0].file.clone()),
        }
    }

    /// The song before: the one played last while shuffling, otherwise
    /// the one above in the list.
    pub fn previous(&mut self, tracks: &[Track]) -> Option<String> {
        if self.shuffle {
            while let Some(file) = self.played.pop() {
                if tracks.iter().any(|t| t.file == file) {
                    // Going back is not itself remembered as a song played.
                    self.current = None;
                    return Some(file);
                }
            }
        }
        let here = self
            .current
            .as_ref()
            .and_then(|c| tracks.iter().position(|t| &t.file == c))?;
        Some(tracks[here.checked_sub(1).unwrap_or(tracks.len() - 1)].file.clone())
    }

    pub fn status(&self, now: f64, direct: bool, reading: Option<String>, map: Option<SongMap>) -> PlayerStatus {
        PlayerStatus {
            current: self.current.clone(),
            playing: self.playing,
            position: self.position(now),
            repeat: self.repeat,
            shuffle: self.shuffle,
            listen: self.listen,
            direct,
            reading,
            map,
            ..PlayerStatus::default()
        }
    }
}

/// A song read and ready to be listened to straight from the file.
pub struct Feed {
    pub file: String,
    rate: u32,
    samples: Arc<Vec<i16>>,
    pub analysis: Arc<SongAnalysis>,
    analyzer: Analyzer,
    /// Samples given to `analyzer` so far.
    fed: usize,
    sensitivity: f32,
}

/// Seconds of song the analysis hears before a place it jumps to, so its
/// levels have settled by the time the lights see them.
const WARM_UP_S: f32 = 4.0;
/// How long a beat's pulse takes to fade, as the live beat clock fades it.
const PULSE_FADE_S: f64 = 0.12;
/// How long a drop's flag takes to fade.
const DROP_FADE_S: f32 = 0.5;

impl Feed {
    pub fn new(file: &str, loaded: Loaded) -> Self {
        Self {
            file: file.to_string(),
            rate: loaded.rate,
            samples: loaded.samples,
            analysis: loaded.analysis,
            analyzer: Analyzer::new(loaded.rate),
            fed: 0,
            sensitivity: 1.0,
        }
    }

    /// The sound at `position` seconds into the song, as the lights should
    /// hear it: loudness and the rest from the samples there, the beat and
    /// the sections from the reading of the whole song.
    pub fn features(&mut self, position: f64, sensitivity: f32) -> AudioFeatures {
        let rate = self.rate as usize;
        let target = ((position.max(0.0) * rate as f64) as usize).min(self.samples.len());
        if (sensitivity - self.sensitivity).abs() > f32::EPSILON {
            self.sensitivity = sensitivity;
            self.analyzer.set_sensitivity(sensitivity);
        }
        // A jump, back or far ahead: start listening afresh a little
        // before the place, as if the song had been heard up to it.
        if target < self.fed || target > self.fed + rate * 2 {
            self.analyzer = Analyzer::new(self.rate);
            self.analyzer.set_sensitivity(self.sensitivity);
            self.fed = target.saturating_sub((WARM_UP_S * rate as f32) as usize);
        }
        let mut block = Vec::with_capacity(1024);
        while self.fed < target {
            let end = (self.fed + 1024).min(target);
            block.clear();
            block.extend(self.samples[self.fed..end].iter().map(|s| *s as f32 / 32768.0));
            self.analyzer.push(&block);
            self.fed = end;
        }
        let mut f = self.analyzer.features();
        let t = position as f32;
        if let Some((at, bpm)) = self.analysis.beat_at(t) {
            f.bpm = bpm;
            f.beat_count = at.floor() as u32;
            f.beat_phase = at.fract() as f32;
            f.beat = (-(at.fract()) * 60.0 / bpm.max(1.0) as f64 / PULSE_FADE_S).exp() as f32;
            f.coasting = false;
        }
        // The song's parts and energy, from reading all of it: a new part
        // starts on its bar line, not when it has been heard for a while,
        // and how big a moment is is judged against the whole song.
        if let Some((i, part)) = self.analysis.part_at(t) {
            f.section = i as u32;
            f.phase = part.phase as u8;
            f.next_part_in = (part.end - t).max(0.0);
            f.drop = if part.phase == darkrgb_audio::structure::Phase::Drop && part.lift > 0.15 {
                (-(t - part.start) / DROP_FADE_S).exp()
            } else {
                0.0
            };
        }
        if let Some(e) = self.analysis.energy_at(t) {
            f.intensity = e;
        }
        if target >= self.samples.len() {
            // Past the end: silence.
            f.active = false;
        }
        f
    }
}

/// A song decoded and read.
pub struct Loaded {
    pub rate: u32,
    pub samples: Arc<Vec<i16>>,
    pub analysis: Arc<SongAnalysis>,
    pub tags: darkrgb_audio::decode::Tags,
}

/// Where the reading of a song is kept beside it, so it is done once.
pub fn analysis_path(song: &Path, method: &str) -> std::path::PathBuf {
    let mut name = song.file_name().unwrap_or_default().to_os_string();
    name.push(if method == "beat_this" {
        ".beat_this.json"
    } else {
        ".beats.json"
    });
    song.with_file_name(name)
}

/// Decodes and reads a song kept at `path`. Slow: a second or so for a
/// song of a few minutes. The reading is kept beside the song.
///
/// With `beat_this`, the folder of the Beat This! model, the beats and bars
/// come from it; if it cannot read the song, darkRGB's own finder does.
///
/// `known_bpm` is the song's tempo as the user set it or a lookup found it;
/// without one, the tempo written in the file's tags is taken. Either only
/// settles the level the beats are read at.
pub fn load(path: &Path, beat_this: Option<&Path>, known_bpm: Option<f32>) -> Result<Loaded, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("could not read the song: {e}"))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let decoded = decode(bytes, ext)?;
    let known_bpm = known_bpm.filter(|b| *b > 0.0).or(decoded.tags.bpm);
    let method = if beat_this.is_some() { "beat_this" } else { "darkrgb" };
    let cache = analysis_path(path, method);
    let analysis = std::fs::read_to_string(&cache)
        .ok()
        .and_then(|t| serde_json::from_str::<SongAnalysis>(&t).ok())
        .filter(|a| a.version == darkrgb_audio::song::ANALYSIS_VERSION && a.method == method)
        .filter(|a| a.known_bpm == known_bpm.unwrap_or(0.0))
        .filter(|a| (a.duration - decoded.samples.len() as f32 / decoded.rate as f32).abs() < 0.5)
        .unwrap_or_else(|| {
            let grid = beat_this.and_then(|dir| {
                crate::beat_this::grid(dir, &decoded.samples, decoded.rate)
                    .inspect_err(|e| log::warn!("Beat This! on {}: {e}; darkRGB's own finder is used", path.display()))
                    .ok()
            });
            let method = if grid.is_some() { "beat_this" } else { "darkrgb" };
            let a = darkrgb_audio::song::analyse_with(&decoded.samples, decoded.rate, grid, method, known_bpm);
            if let Ok(text) = serde_json::to_string(&a)
                && let Err(e) = std::fs::write(&cache, text)
            {
                log::warn!("could not keep the reading of {}: {e}", path.display());
            }
            a
        });
    let samples = decoded
        .samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
        .collect();
    Ok(Loaded {
        rate: decoded.rate,
        samples: Arc::new(samples),
        analysis: Arc::new(analysis),
        tags: decoded.tags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                file: format!("{i}.mp3"),
                name: format!("Song {i}"),
                ..Track::default()
            })
            .collect()
    }

    #[test]
    fn the_player_keeps_its_place_and_moves_through_the_list() {
        let list = tracks(3);
        let mut p = Player::default();
        p.play(10.0, "0.mp3", 0.0);
        assert!((p.position(12.5) - 2.5).abs() < 1e-9);
        p.pause(13.0);
        assert!((p.position(20.0) - 3.0).abs() < 1e-9, "paused, it stays");
        p.resume(20.0);
        assert!((p.position(21.0) - 4.0).abs() < 1e-9);
        // The window says where it really is; a small drift is not news.
        assert!(!p.sync(21.0, 4.2));
        assert!(p.sync(22.0, 9.0));
        // Repeat all: on to the next and round to the first.
        assert_eq!(p.next(&list, true).as_deref(), Some("1.mp3"));
        p.play(0.0, "2.mp3", 0.0);
        assert_eq!(p.next(&list, true).as_deref(), Some("0.mp3"));
        // Repeat off: the end of the list is the end.
        p.repeat = Repeat::Off;
        assert_eq!(p.next(&list, true), None);
        assert_eq!(p.next(&list, false).as_deref(), Some("0.mp3"), "Next still goes round");
        // Repeat one: the same again, unless Next is pressed.
        p.repeat = Repeat::One;
        assert_eq!(p.next(&list, true).as_deref(), Some("2.mp3"));
        assert_eq!(p.next(&list, false).as_deref(), Some("0.mp3"));
        assert_eq!(p.previous(&list).as_deref(), Some("1.mp3"));
        // Shuffle never picks the song playing, and Previous goes back.
        p.shuffle = true;
        for _ in 0..20 {
            let next = p.next(&list, false).unwrap();
            assert_ne!(Some(&next), p.current.as_ref());
            p.play(0.0, &next, 0.0);
        }
        let before = p.played.last().cloned();
        assert_eq!(p.previous(&list), before);
        assert_eq!(Player::default().next(&[], true), None);
    }

    #[test]
    fn a_song_is_heard_from_the_file_with_its_beat_from_the_grid() {
        // Twenty seconds of a kick at 120.
        let rate = 22_050;
        let samples: Vec<f32> = (0..rate * 20)
            .map(|i| {
                let t = i as f32 / rate as f32;
                (-(t % 0.5) * 30.0).exp() * (std::f32::consts::TAU * 60.0 * t).sin() * 0.8
            })
            .collect();
        let analysis = darkrgb_audio::analyse(&samples, rate as u32);
        assert!((analysis.bpm - 120.0).abs() < 2.0, "{}", analysis.bpm);
        let mut feed = Feed::new(
            "song.wav",
            Loaded {
                rate: rate as u32,
                samples: Arc::new(samples.iter().map(|s| (s * 32767.0) as i16).collect()),
                analysis: Arc::new(analysis.clone()),
                tags: Default::default(),
            },
        );
        // Ten seconds in, straight away: the song is heard and the beat counted.
        let f = feed.features(10.0, 1.0);
        assert!(f.active, "{f:?}");
        // Over the next beat, the kick is heard.
        let loudest = (1..=10)
            .map(|i| feed.features(10.0 + i as f64 * 0.05, 1.0).level)
            .fold(0.0f32, f32::max);
        assert!(loudest > 0.3, "{loudest}");
        assert!((f.bpm - 120.0).abs() < 3.0);
        let first = analysis.beats[0] as f64;
        assert!((f64::from(f.beat_count) + f64::from(f.beat_phase) - (10.0 - first) * 2.0).abs() < 0.2);
        // The tempo stays the song's own from one moment to the next.
        let tempos: Vec<f32> = (0..40).map(|i| feed.features(10.0 + i as f64 * 0.1, 1.0).bpm).collect();
        assert!(tempos.iter().all(|t| *t == analysis.bpm), "{tempos:?}");
        // Playing on, the beat counts up by two a second.
        let later = feed.features(11.0, 1.0);
        let f = feed.features(10.0, 1.0);
        assert_eq!(later.beat_count, f.beat_count + 2);
        // Back to the start and on past the end.
        assert!(feed.features(0.5, 1.0).beat_count < 2);
        assert!(!feed.features(25.0, 1.0).active);
    }
}

/// The player, and the song being listened to from its file.
#[derive(Default)]
pub struct Music {
    pub player: Player,
    pub feed: Option<Feed>,
    /// The song being read now, on a thread of its own.
    pub reading: Option<String>,
    /// The song whose tempo is being looked up.
    pub looking_up: Option<String>,
    /// How the last lookup went.
    pub lookup_note: Option<LookupNote>,
    /// Songs that could not be read, so they are not tried every frame.
    pub unreadable: Vec<String>,
}

use crate::app::Shared;
use crate::commands::Command;

impl Shared {
    /// The sound as heard before the beat clock and the hand-fired beats:
    /// from the song itself while darkRGB plays one it has read, otherwise
    /// from the computer's sound output (or the chosen input).
    pub fn heard(&self) -> AudioFeatures {
        let now = self.now();
        let timeline = {
            let live = self.live.lock().unwrap();
            live.transport.playing.then(|| live.transport.position(now))
        };
        let (timeline_song, sensitivity) = {
            let show = self.show.lock().unwrap();
            (
                timeline.and_then(|p| show.timeline.song.as_ref().map(|s| (s.file.clone(), p))),
                show.audio.sensitivity,
            )
        };
        let mut music = self.music.lock().unwrap();
        let wanted = if music.player.playing {
            music.player.current.clone().map(|f| (f, music.player.position(now)))
        } else {
            timeline_song
        };
        if let Some((file, position)) = wanted
            && music.player.listen
        {
            if let Some(feed) = music.feed.as_mut().filter(|f| f.file == file) {
                return feed.features(position, sensitivity);
            }
            if music.reading.is_none() && !music.unreadable.contains(&file) {
                music.reading = Some(file.clone());
                drop(music);
                if let Some(me) = self.me.upgrade() {
                    me.read_song(file, true);
                }
            }
        }
        self.audio.features()
    }

    /// What clients are told about the player.
    pub fn player_status(&self) -> PlayerStatus {
        let now = self.now();
        let music = self.music.lock().unwrap();
        let direct = music.player.listen
            && music.player.playing
            && music.feed.as_ref().map(|f| &f.file) == music.player.current.as_ref();
        let map = music
            .feed
            .as_ref()
            .filter(|f| Some(&f.file) == music.player.current.as_ref())
            .map(|f| SongMap {
                file: f.file.clone(),
                method: f.analysis.method.clone(),
                bpm: f.analysis.bpm,
                bars: f.analysis.bars.len(),
                parts: f.analysis.parts.clone(),
            });
        let mut status = music.player.status(now, direct, music.reading.clone(), map);
        status.looking_up = music.looking_up.clone();
        status.lookup_note = music.lookup_note.clone();
        status
    }

    /// The songs in the player's list.
    pub fn tracks(&self) -> Vec<Track> {
        self.saved.lock().unwrap().music.clone()
    }

    /// Decodes and reads a song on a thread of its own. With `listen`, the
    /// lights then hear it from the file, if it is still the one wanted.
    fn read_song(self: &Arc<Self>, file: String, listen: bool) {
        let me = self.clone();
        let path = self.song_path(&file);
        let finder = self.beat_finder_dir();
        let known = self
            .tracks()
            .iter()
            .find(|t| t.file == file)
            .and_then(|t| t.known_bpm())
            .map(|(bpm, _)| bpm);
        std::thread::spawn(move || {
            let result = path
                .ok_or_else(|| "the song's file is not there".to_string())
                .and_then(|p| load(&p, finder.as_deref(), known));
            match result {
                Ok(loaded) => {
                    let analysis = loaded.analysis.clone();
                    let tags = loaded.tags.clone();
                    let _ = me.change_music(|tracks| {
                        if let Some(t) = tracks.iter_mut().find(|t| t.file == file) {
                            t.seconds = analysis.duration;
                            t.bpm = analysis.bpm;
                            t.title = tags.title.clone();
                            t.artist = tags.artist.clone();
                            t.tag_bpm = tags.bpm.unwrap_or(0.0);
                        }
                        Ok(())
                    });
                    let mut music = me.music.lock().unwrap();
                    if listen && music.reading.as_deref() == Some(file.as_str()) {
                        music.feed = Some(Feed::new(&file, loaded));
                        drop(music);
                        // The bar starts where the song's bars do.
                        me.live.lock().unwrap().set_bar_origin(analysis.first_bar_beat() as i64);
                        music = me.music.lock().unwrap();
                    }
                    if music.reading.as_deref() == Some(file.as_str()) {
                        music.reading = None;
                    }
                }
                Err(e) => {
                    log::warn!("could not read the song {file}: {e}");
                    let mut music = me.music.lock().unwrap();
                    music.unreadable.push(file.clone());
                    if music.reading.as_deref() == Some(file.as_str()) {
                        music.reading = None;
                    }
                }
            }
            me.bump_live();
        });
    }

    /// Changes the player's list, keeps it and tells the clients.
    pub(crate) fn change_music(
        &self,
        change: impl FnOnce(&mut Vec<Track>) -> Result<(), String>,
    ) -> Result<Option<String>, String> {
        if self.library.is_some() {
            return self.change_saved(|saved| change(&mut saved.music));
        }
        change(&mut self.saved.lock().unwrap().music)?;
        self.library_rev.send_modify(|r| *r += 1);
        Ok(None)
    }

    /// Keeps a song for the player and puts it at the end of the list.
    /// Returns the file it is kept as.
    pub fn add_track(self: &Arc<Self>, name: &str, bytes: &[u8]) -> Result<String, String> {
        let (file, name) = self.keep_song(name, bytes)?;
        let known = self.tracks().iter().any(|t| t.file == file);
        if !known {
            self.change_music(|tracks| {
                if tracks.len() >= MAX_TRACKS {
                    return Err(format!("the player holds at most {MAX_TRACKS} songs"));
                }
                // Shown without ".mp3" and the like.
                let name = match name.rsplit_once('.') {
                    Some((stem, ext)) if !stem.trim().is_empty() && ext.len() <= 4 => stem.trim().to_string(),
                    _ => name,
                };
                tracks.push(Track {
                    file: file.clone(),
                    name,
                    ..Track::default()
                });
                Ok(())
            })?;
            // Read now, so its length and tempo are shown and it is ready.
            self.read_song(file.clone(), false);
        }
        Ok(file)
    }

    /// The player's commands.
    pub(crate) fn player_command(self: &Arc<Self>, command: &Command) -> Result<Option<String>, String> {
        let now = self.now();
        let tracks = self.tracks();
        let known = |file: &str| tracks.iter().any(|t| t.file == file);
        let finite = |v: f64, what: &str| {
            if v.is_finite() {
                Ok(v.max(0.0))
            } else {
                Err(format!("{what} must be a number"))
            }
        };
        let mut start = None;
        {
            let mut music = self.music.lock().unwrap();
            let player = &mut music.player;
            match command {
                Command::PlayTrack { file, from } => {
                    if !known(file) {
                        return Err("that song is not in the player".into());
                    }
                    let from = from
                        .map(|f| finite(f, "Where to play from"))
                        .transpose()?
                        .unwrap_or(0.0);
                    start = Some((file.clone(), from));
                }
                Command::PlayerPause => player.pause(now),
                Command::PlayerResume => {
                    if player.current.is_none() {
                        if let Some(first) = tracks.first() {
                            start = Some((first.file.clone(), 0.0));
                        }
                    } else {
                        player.resume(now);
                    }
                }
                Command::PlayerSeek { position } => player.seek(now, finite(*position, "The place")?),
                Command::PlayerSync { position } => {
                    let moved = player.sync(now, finite(*position, "The place")?);
                    drop(music);
                    if moved {
                        self.bump_live();
                    }
                    return Ok(None);
                }
                Command::PlayerEnded | Command::PlayerNext => {
                    match player.next(&tracks, matches!(command, Command::PlayerEnded)) {
                        Some(file) => start = Some((file, 0.0)),
                        None => {
                            player.pause(now);
                            player.seek(now, 0.0);
                        }
                    }
                }
                Command::PlayerPrevious => {
                    // A few seconds in, Previous goes back to the start.
                    if player.position(now) > 3.0 && !player.shuffle {
                        player.seek(now, 0.0);
                    } else if let Some(file) = player.previous(&tracks) {
                        start = Some((file, 0.0));
                    }
                }
                Command::SetPlayer {
                    repeat,
                    shuffle,
                    listen,
                } => {
                    if let Some(r) = repeat {
                        player.repeat = *r;
                    }
                    if let Some(s) = shuffle {
                        player.shuffle = *s;
                    }
                    if let Some(l) = listen {
                        player.listen = *l;
                    }
                }
                Command::RemoveTrack { file } => {
                    if !known(file) {
                        return Err("that song is not in the player".into());
                    }
                    if player.current.as_deref() == Some(file.as_str()) {
                        player.pause(now);
                        player.current = None;
                    }
                    if music.feed.as_ref().is_some_and(|f| &f.file == file) {
                        music.feed = None;
                    }
                    drop(music);
                    self.change_music(|list| {
                        list.retain(|t| &t.file != file);
                        Ok(())
                    })?;
                    self.bump_live();
                    return Ok(None);
                }
                Command::MoveTrack { file, to } => {
                    drop(music);
                    return self.change_music(|list| {
                        let from = list
                            .iter()
                            .position(|t| &t.file == file)
                            .ok_or("that song is not in the player")?;
                        let track = list.remove(from);
                        list.insert((*to).min(list.len()), track);
                        Ok(())
                    });
                }
                _ => return Err("not a command for the player".into()),
            }
        }
        if let Some((file, from)) = start {
            // One thing plays at a time: the timeline stops for a song.
            {
                let mut live = self.live.lock().unwrap();
                if live.transport.playing {
                    live.transport.stop(now);
                }
            }
            let mut music = self.music.lock().unwrap();
            music.player.play(now, &file, from);
            // A song that is not the one read is read afresh, starting now.
            if music.feed.as_ref().is_some_and(|f| f.file != file) {
                music.feed = None;
            }
            if music.player.listen
                && music.feed.is_none()
                && music.reading.is_none()
                && !music.unreadable.contains(&file)
            {
                music.reading = Some(file.clone());
                drop(music);
                self.read_song(file, true);
            }
        }
        self.bump_live();
        Ok(None)
    }
}

impl Shared {
    /// The Beat This! model's folder, when it is chosen, on this computer,
    /// and not switched off (Settings, Extensions). Otherwise darkRGB's
    /// own finder reads the songs.
    pub fn beat_finder_dir(&self) -> Option<std::path::PathBuf> {
        if !self.extension_on(crate::extensions::Extension::BeatThis) {
            return None;
        }
        let chosen = self.saved.lock().unwrap().beat_finder == "beat_this";
        let dir = crate::beat_this::models_dir();
        (chosen && crate::beat_this::installed_in(&dir)).then_some(dir)
    }

    pub fn beat_finder_status(&self) -> crate::beat_this::FinderStatus {
        let mut status = self.finder.lock().unwrap().clone();
        status.chosen = self.saved.lock().unwrap().beat_finder.clone();
        status.installed = crate::beat_this::installed_in(&crate::beat_this::models_dir());
        status
    }

    /// Chooses the beat finder. The playing song is read again with it.
    pub(crate) fn set_beat_finder(&self, finder: &str) -> Result<Option<String>, String> {
        if !["darkrgb", "beat_this"].contains(&finder) {
            return Err("the beat finder is darkRGB's own or Beat This!".into());
        }
        if finder == "beat_this" {
            self.require(crate::extensions::Extension::BeatThis)?;
            if !crate::beat_this::installed_in(&crate::beat_this::models_dir()) {
                return Err("fetch Beat This! first".into());
            }
        }
        let set = |saved: &mut crate::library::Saved| saved.beat_finder = finder.to_string();
        if self.library.is_some() {
            self.change_saved(|saved| {
                set(saved);
                Ok(())
            })?;
        } else {
            set(&mut self.saved.lock().unwrap());
        }
        let mut music = self.music.lock().unwrap();
        music.feed = None;
        music.unreadable.clear();
        drop(music);
        self.bump_live();
        Ok(None)
    }

    /// Fetches the Beat This! model on a thread of its own, then chooses it.
    pub(crate) fn install_beat_finder(&self) -> Result<Option<String>, String> {
        self.require(crate::extensions::Extension::BeatThis)?;
        {
            let mut f = self.finder.lock().unwrap();
            if f.downloading {
                return Ok(None);
            }
            f.downloading = true;
            f.error = None;
            f.got = 0;
        }
        let Some(me) = self.me.upgrade() else { return Ok(None) };
        std::thread::spawn(move || {
            let outcome = crate::beat_this::download(&crate::beat_this::models_dir(), |got, total| {
                let mut f = me.finder.lock().unwrap();
                f.got = got;
                f.total = total;
            });
            let chosen = outcome.and_then(|()| me.set_beat_finder("beat_this").map(|_| ()));
            let mut f = me.finder.lock().unwrap();
            f.downloading = false;
            f.error = chosen.err();
        });
        Ok(None)
    }
}

/// A song's tempo: set by hand, looked up, and the key to look up with.
impl Shared {
    /// Reads a song again because what is known about its tempo changed:
    /// at once if it is playing, so the lights follow the new reading.
    fn read_again(self: &Arc<Self>, file: &str) {
        let mut music = self.music.lock().unwrap();
        if music.feed.as_ref().is_some_and(|f| f.file == file) {
            music.feed = None;
        }
        music.unreadable.retain(|f| f != file);
        let current = music.player.current.as_deref() == Some(file);
        let listen = current && music.reading.is_none();
        if listen {
            music.reading = Some(file.to_string());
        }
        drop(music);
        self.read_song(file.to_string(), listen);
    }

    /// Sets the tempo of a song by hand, or with `None` forgets it.
    pub(crate) fn set_track_tempo(self: &Arc<Self>, file: &str, bpm: Option<f32>) -> Result<Option<String>, String> {
        if let Some(b) = bpm
            && !(b.is_finite() && (40.0..=250.0).contains(&b))
        {
            return Err("a tempo is between 40 and 250 beats a minute".into());
        }
        self.change_music(|tracks| {
            let track = tracks
                .iter_mut()
                .find(|t| t.file == file)
                .ok_or("that song is not in the player")?;
            track.your_bpm = bpm.map(|b| (b * 100.0).round() / 100.0).unwrap_or(0.0);
            Ok(())
        })?;
        self.read_again(file);
        self.bump_live();
        Ok(None)
    }

    /// Gives the key for GetSongBPM, or with an empty one forgets it. It is
    /// kept on this computer only and never sent to the clients.
    pub(crate) fn set_tempo_key(&self, key: &str) -> Result<Option<String>, String> {
        let key = key.trim().to_string();
        if key.len() > 200 || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("that does not look like a GetSongBPM key".into());
        }
        let set = |saved: &mut crate::library::Saved| saved.tempo_key = key.clone();
        if self.library.is_some() {
            self.change_saved(|saved| {
                set(saved);
                Ok(())
            })?;
        } else {
            set(&mut self.saved.lock().unwrap());
            self.library_rev.send_modify(|r| *r += 1);
        }
        Ok(None)
    }

    /// Whether a GetSongBPM key has been given.
    pub fn tempo_lookup_status(&self) -> serde_json::Value {
        serde_json::json!({
            "has_key": !self.saved.lock().unwrap().tempo_key.is_empty(),
            "site": crate::tempo_lookup::SITE,
        })
    }

    /// Looks a song's tempo up at GetSongBPM, on a thread of its own. Only
    /// ever when the user asks; the song is read again at the tempo found.
    pub(crate) fn look_up_tempo(self: &Arc<Self>, file: &str) -> Result<Option<String>, String> {
        self.require(crate::extensions::Extension::TempoLookup)?;
        let key = self.saved.lock().unwrap().tempo_key.clone();
        if key.is_empty() {
            return Err("give a GetSongBPM key first (in a song's Tempo… panel)".into());
        }
        let track = self
            .tracks()
            .into_iter()
            .find(|t| t.file == file)
            .ok_or("that song is not in the player")?;
        {
            let mut music = self.music.lock().unwrap();
            if music.looking_up.is_some() {
                return Err("a tempo is already being looked up".into());
            }
            music.looking_up = Some(file.to_string());
            music.lookup_note = None;
        }
        self.bump_live();
        let me = self.clone();
        let get = self.tempo_getter.lock().unwrap().clone();
        std::thread::spawn(move || {
            let (title, artist) =
                crate::tempo_lookup::query_for(&track.name, track.title.as_deref(), track.artist.as_deref());
            let outcome = crate::tempo_lookup::look_up(&key, &title, artist.as_deref(), |url| get(url));
            let note = match outcome {
                Ok(found) => {
                    let kept = me.change_music(|tracks| {
                        if let Some(t) = tracks.iter_mut().find(|t| t.file == track.file) {
                            t.found_bpm = found.bpm;
                            t.found_at = found.page.clone();
                        }
                        Ok(())
                    });
                    match kept {
                        Ok(_) => {
                            me.read_again(&track.file);
                            LookupNote {
                                file: track.file.clone(),
                                ok: true,
                                message: format!(
                                    "{} beats a minute for \"{}\" by {}",
                                    found.bpm, found.title, found.artist
                                ),
                            }
                        }
                        Err(e) => LookupNote {
                            file: track.file.clone(),
                            ok: false,
                            message: e,
                        },
                    }
                }
                Err(e) => LookupNote {
                    file: track.file.clone(),
                    ok: false,
                    message: e,
                },
            };
            let mut music = me.music.lock().unwrap();
            music.looking_up = None;
            music.lookup_note = Some(note);
            drop(music);
            me.bump_live();
        });
        Ok(None)
    }
}
