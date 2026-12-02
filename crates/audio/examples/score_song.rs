//! Reads whole songs as the music player does and says how well the beat
//! was found, against the same list and reference beats as `score`.
//!
//! Usage: `cargo run --release -p darkrgb-audio --example score_song -- LIST`
//! where LIST has lines `path<TAB>bpm<TAB>name`. A path ending in `.wav`
//! is read as the MP3 of the same name if there is one, so the decoder is
//! tried too. Reference beats are read from `<song>.beats` beside it.
//! With `DARKRGB_KNOWN=1` set, each song is read with its listed tempo as
//! the known one, as a tag or a lookup would give it.

use std::fs;
use std::time::Instant;

use darkrgb_audio::decode::decode;
use darkrgb_audio::song::analyse_with;

fn main() {
    let list = std::env::args().nth(1).expect("a list of songs");
    let text = fs::read_to_string(&list).expect("the list");
    let (mut sum_f, mut with_ref, mut right, mut right_any, mut count) = (0.0f32, 0u32, 0u32, 0u32, 0u32);
    let mut offsets = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let parts: Vec<&str> = line.split('\t').collect();
        let (path, known, name) = (
            parts[0],
            parts[1].parse::<f32>().unwrap(),
            parts.get(2).copied().unwrap_or(parts[0]),
        );
        let stem = path.trim_end_matches(".wav");
        let mp3 = format!("{stem}.mp3");
        let (file, ext) = if fs::metadata(&mp3).is_ok() {
            (mp3, "mp3")
        } else {
            (path.to_string(), "wav")
        };
        let started = Instant::now();
        let decoded = match decode(fs::read(&file).expect("the song"), ext) {
            Ok(d) => d,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        let decoding = started.elapsed().as_secs_f32();
        let given = std::env::var_os("DARKRGB_KNOWN").is_some().then_some(known);
        let song = analyse_with(&decoded.samples, decoded.rate, None, "darkrgb", given);
        let total = started.elapsed().as_secs_f32();
        count += 1;
        let ratio = song.bpm / known;
        let ok = (ratio - 1.0).abs() <= 0.04;
        let ok_any = [1.0, 0.5, 2.0, 1.0 / 3.0, 3.0, 2.0 / 3.0, 1.5]
            .iter()
            .any(|k| (ratio / k - 1.0).abs() <= 0.04);
        right += u32::from(ok);
        right_any += u32::from(ok_any);
        let reference: Vec<f32> = fs::read_to_string(format!("{stem}.beats"))
            .map(|t| t.lines().filter_map(|l| l.trim().parse().ok()).collect())
            .unwrap_or_default();
        let mut f_text = String::new();
        if !reference.is_empty() && !song.beats.is_empty() {
            let mut used = vec![false; reference.len()];
            let mut hits = 0u32;
            for t in &song.beats {
                if let Some((j, d)) = reference
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| !used[*j])
                    .map(|(j, r)| (j, t - r))
                    .filter(|(_, d)| d.abs() <= 0.07)
                    .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                {
                    used[j] = true;
                    hits += 1;
                    offsets.push(d);
                }
            }
            let p = hits as f32 / song.beats.len() as f32;
            let r = hits as f32 / reference.len() as f32;
            let f = if hits == 0 { 0.0 } else { 2.0 * p * r / (p + r) };
            sum_f += f;
            with_ref += 1;
            f_text = format!("F {:>3.0}%", f * 100.0);
        }
        println!(
            "{:<30} {:>5.0} read {:>6.1} {:<5} beats {:>4} bars {:>3} parts [{}]  {f_text}  ({decoding:.2} s to decode, {total:.2} s in all, {:.0} s of song)",
            name.chars().take(30).collect::<String>(),
            known,
            song.bpm,
            if ok {
                "right"
            } else if ok_any {
                "level"
            } else {
                "WRONG"
            },
            song.beats.len(),
            song.bars.len(),
            song.parts
                .iter()
                .map(|p| format!("{}{}", &format!("{:?}", p.phase)[..1], (b'a' + p.group.min(25)) as char))
                .collect::<Vec<_>>()
                .join(" "),
            song.duration,
        );
    }
    offsets.sort_by(f32::total_cmp);
    let median = offsets.get(offsets.len() / 2).copied().unwrap_or(0.0);
    println!(
        "\n{count} songs: tempo right {right}, right at some level {right_any}; beat F {:.0}% over {with_ref} with reference beats; median offset of matched beats {:+.0} ms (positive: ours late)",
        100.0 * sum_f / with_ref.max(1) as f32,
        median * 1000.0
    );
}
