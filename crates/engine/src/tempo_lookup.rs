//! Looking a song's tempo up online, only when the user asks, through
//! GetSongBPM's API (getsongbpm.com) with a key of the user's own.
//!
//! darkRGB has no key of its own to give out: each person asks GetSongBPM
//! for a free one and types it in, and it stays on their computer. What is
//! sent is the key, the song's title and its artist; nothing else. A tempo
//! found this way only settles which tempo darkRGB reads the song at
//! (`darkrgb_audio::song::analyse_with`); the beats are still placed from
//! the sound. GetSongBPM asks for a link back to it wherever its data is
//! shown, so the found tempo carries the link to the song's page there.

use std::io::Write;
use std::process::{Command as Process, Stdio};

use serde_json::Value;

/// Where the API answers.
pub const API: &str = "https://api.getsong.co";
/// Where people get a key, and where the link back goes.
pub const SITE: &str = "https://getsongbpm.com";

/// Fetches a URL and gives back the answer's text.
pub type Getter = std::sync::Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// What a lookup found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub bpm: f32,
    pub title: String,
    pub artist: String,
    /// The song's page at GetSongBPM.
    pub page: Option<String>,
}

/// The title and artist to look a song up by: its tags where it has them,
/// otherwise its name in the list, read as "Artist - Title" if it is written
/// so.
pub fn query_for(name: &str, title: Option<&str>, artist: Option<&str>) -> (String, Option<String>) {
    match (title, artist) {
        (Some(t), Some(a)) => (t.to_string(), Some(a.to_string())),
        (Some(t), None) => (t.to_string(), None),
        _ => match name.split_once(" - ") {
            Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => {
                (t.trim().to_string(), Some(artist.unwrap_or(a.trim()).to_string()))
            }
            _ => (name.trim().to_string(), artist.map(str::to_string)),
        },
    }
}

/// Looks a song up. `get` fetches a URL and gives back the answer's text.
pub fn look_up(
    key: &str,
    title: &str,
    artist: Option<&str>,
    get: impl Fn(&str) -> Result<String, String>,
) -> Result<Found, String> {
    if key.trim().is_empty() {
        return Err("no GetSongBPM key has been given".into());
    }
    if title.trim().is_empty() {
        return Err("the song has no title to look up".into());
    }
    let (lookup, kind) = match artist {
        Some(a) if !a.trim().is_empty() => (format!("song:{} artist:{}", title.trim(), a.trim()), "both"),
        _ => (title.trim().to_string(), "song"),
    };
    let url = format!(
        "{API}/search/?api_key={}&type={kind}&lookup={}",
        encode(key.trim()),
        encode(&lookup)
    );
    let answer: Value =
        serde_json::from_str(&get(&url)?).map_err(|_| "GetSongBPM gave an answer that could not be read")?;
    check(&answer)?;
    let results: Vec<&Value> = match answer.get("search") {
        Some(Value::Array(items)) => items.iter().collect(),
        _ => Vec::new(),
    };
    let best = best_match(&results, title, artist).ok_or("GetSongBPM does not know this song")?;
    let mut found = found_in(best);
    if found.bpm == 0.0
        && let Some(id) = best.get("id").and_then(Value::as_str)
    {
        // Search results do not always carry the tempo; the song's own
        // entry does.
        let url = format!("{API}/song/?api_key={}&id={}", encode(key.trim()), encode(id));
        let answer: Value =
            serde_json::from_str(&get(&url)?).map_err(|_| "GetSongBPM gave an answer that could not be read")?;
        check(&answer)?;
        if let Some(song) = answer.get("song") {
            let more = found_in(song);
            found.bpm = more.bpm;
            found.page = found.page.or(more.page);
        }
    }
    if found.bpm == 0.0 {
        return Err("GetSongBPM knows this song but not its tempo".into());
    }
    Ok(found)
}

/// Fetches a URL with the system's curl, as the updater does. The URL goes
/// to curl on its input rather than on its command line, so the key does
/// not show in the list of running programs.
pub fn get(url: &str) -> Result<String, String> {
    if !url.starts_with(API) {
        return Err("only GetSongBPM is asked for tempos".into());
    }
    let mut process = Process::new(crate::update::curl());
    process
        .args([
            "--silent",
            "--show-error",
            "--max-filesize",
            "1000000",
            "--connect-timeout",
            "10",
            "--max-time",
            "20",
            "--user-agent",
            concat!("darkRGB/", env!("CARGO_PKG_VERSION")),
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x0800_0000);
    }
    let mut child = process.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "this computer has no curl to look the tempo up with".to_string()
        } else {
            format!("could not look the tempo up: {e}")
        }
    })?;
    if let Some(mut input) = child.stdin.take() {
        // Quotes and backslashes cannot occur: the URL is percent-encoded.
        let _ = writeln!(input, "url = \"{url}\"");
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("could not look the tempo up: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if why.is_empty() {
            "could not reach GetSongBPM".into()
        } else {
            format!("could not reach GetSongBPM ({why})")
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// An answer that is an error, as GetSongBPM writes them.
fn check(answer: &Value) -> Result<(), String> {
    let error = answer
        .get("error")
        .or_else(|| answer.get("search").and_then(|s| s.get("error")));
    match error.and_then(Value::as_str) {
        None => Ok(()),
        Some(e) if e.to_lowercase().contains("no result") => Err("GetSongBPM does not know this song".into()),
        Some(e) if e.to_lowercase().contains("api key") => {
            Err("GetSongBPM did not take the key; check it, or forget it and give it again".into())
        }
        Some(e) => Err(format!("GetSongBPM said: {e}")),
    }
}

/// The result whose artist and title are most like the song's.
fn best_match<'a>(results: &[&'a Value], title: &str, artist: Option<&str>) -> Option<&'a Value> {
    let score = |item: &Value| -> u32 {
        let found = found_in(item);
        let mut s = 0;
        if same(&found.title, title) {
            s += 2;
        }
        if let Some(a) = artist
            && same(&found.artist, a)
        {
            s += 3;
        }
        if found.bpm > 0.0 {
            s += 1;
        }
        s
    };
    // The first of the best, since GetSongBPM lists the likeliest first.
    let best = results.iter().map(|r| score(r)).max()?;
    // The title must match, and the artist too where one is known.
    let wanted = if artist.is_some() { 5 } else { 2 };
    if best < wanted {
        return None;
    }
    results.iter().find(|r| score(r) == best).copied()
}

fn found_in(item: &Value) -> Found {
    let text = |v: Option<&Value>| match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    Found {
        bpm: darkrgb_audio::decode::tempo_of(&text(item.get("tempo"))).unwrap_or(0.0),
        title: text(item.get("title")),
        artist: text(item.get("artist").and_then(|a| a.get("name"))),
        page: item
            .get("uri")
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://"))
            .map(str::to_string),
    }
}

/// Two names alike once case, punctuation and "the" are set aside.
fn same(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String {
        let s: String = s
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        s.split_whitespace()
            .filter(|w| *w != "the")
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && (a == b || a.starts_with(&b) || b.starts_with(&a))
}

/// Percent-encoding for a URL's query.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_is_looked_up_by_its_tags_or_its_name() {
        assert_eq!(
            query_for("whatever", Some("Strobe"), Some("deadmau5")),
            ("Strobe".into(), Some("deadmau5".into()))
        );
        assert_eq!(
            query_for("Daft Punk - One More Time", None, None),
            ("One More Time".into(), Some("Daft Punk".into()))
        );
        assert_eq!(query_for("track 01", None, None), ("track 01".into(), None));
    }

    #[test]
    fn the_matching_song_s_tempo_is_found_and_the_key_is_encoded() {
        let asked = std::cell::RefCell::new(Vec::new());
        let get = |url: &str| -> Result<String, String> {
            asked.borrow_mut().push(url.to_string());
            Ok(r#"{"search":[
                {"id":"a1","title":"One More Time (Live)","uri":"https://getsongbpm.com/song/x/a1","tempo":"","artist":{"name":"Someone Else"}},
                {"id":"b2","title":"One More Time","uri":"https://getsongbpm.com/song/one-more-time/b2","tempo":"123","artist":{"name":"Daft Punk"}}
            ]}"#
            .into())
        };
        let found = look_up("k&y", "One More Time", Some("Daft Punk"), get).unwrap();
        assert_eq!(found.bpm, 123.0);
        assert_eq!(
            found.page.as_deref(),
            Some("https://getsongbpm.com/song/one-more-time/b2")
        );
        let url = &asked.borrow()[0];
        assert!(url.starts_with("https://api.getsong.co/search/?api_key=k%26y&type=both&lookup=song%3AOne%20More%20Time%20artist%3ADaft%20Punk"), "{url}");
    }

    #[test]
    fn a_result_without_a_tempo_is_asked_for_by_its_id() {
        let get = |url: &str| -> Result<String, String> {
            Ok(if url.contains("/search/") {
                r#"{"search":[{"id":"c3","title":"Levitating","artist":{"name":"Dua Lipa"}}]}"#.into()
            } else {
                assert!(url.contains("/song/?api_key=key&id=c3"), "{url}");
                r#"{"song":{"id":"c3","title":"Levitating","tempo":"103","uri":"https://getsongbpm.com/song/levitating/c3"}}"#.into()
            })
        };
        let found = look_up("key", "Levitating", Some("Dua Lipa"), get).unwrap();
        assert_eq!(found.bpm, 103.0);
        assert!(found.page.is_some());
    }

    #[test]
    fn errors_are_said_plainly_and_another_artist_is_not_taken() {
        let answer = |text: &'static str| move |_: &str| -> Result<String, String> { Ok(text.into()) };
        let e = look_up("bad", "X", None, answer(r#"{"error":"Invalid API Key, or inactive."}"#)).unwrap_err();
        assert!(e.contains("did not take the key"), "{e}");
        let e = look_up("k", "X", None, answer(r#"{"search":{"error":"no result"}}"#)).unwrap_err();
        assert!(e.contains("does not know"), "{e}");
        let other = r#"{"search":[{"id":"d","title":"Hello","tempo":"80","artist":{"name":"Adele"}}]}"#;
        assert!(look_up("k", "Hello", Some("Lionel Richie"), answer(other)).is_err());
        assert_eq!(look_up("k", "Hello", None, answer(other)).unwrap().bpm, 80.0);
        assert!(look_up("", "Hello", None, answer(other)).is_err());
        assert!(get("https://example.com/").is_err(), "nothing else is fetched");
    }
}
