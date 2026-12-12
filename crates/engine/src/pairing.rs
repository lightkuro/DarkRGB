//! The code another device must give before it may control the lights,
//! and the devices that have given it.
//!
//! When other devices are let in (Settings, "Other devices"), a phone or
//! another computer on the same network can open darkRGB. So can anyone
//! else on that network, unless something is asked of them. What is asked
//! is six digits shown on the computer itself. A device that gives them is
//! handed a long random token of its own in a cookie, and is remembered
//! until it is forgotten in Settings. Only a SHA-256 of each token is kept,
//! in `devices.json` beside the shows, so the file alone lets no one in.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

/// The cookie a paired device carries.
pub const COOKIE: &str = "darkrgb_pair";
/// Wrong codes one device may give before it has to wait.
const TRIES: u32 = 5;
/// Wrong codes all devices together may give before everyone has to
/// wait. Guessing from many addresses at once is then no quicker.
const TRIES_BY_ALL: u32 = 30;
/// How long the wait is, and the span tries are counted over.
const WAIT: Duration = Duration::from_secs(60);
/// Devices remembered for counting tries.
const MAX_PEERS: usize = 256;
/// Paired devices remembered. Pairing one more forgets the one least
/// recently seen.
pub const MAX_DEVICES: usize = 50;

/// Wrong tries since `since`.
#[derive(Clone, Copy)]
struct Count {
    failed: u32,
    since: Instant,
}

impl Count {
    fn new(now: Instant) -> Self {
        Self { failed: 0, since: now }
    }

    /// Seconds left to wait, if `limit` has been reached.
    fn wait(&self, limit: u32, now: Instant) -> Option<u64> {
        let until = self.since + WAIT;
        (self.failed >= limit && now < until).then(|| (until - now).as_secs().max(1))
    }

    fn miss(&mut self, now: Instant) {
        if now >= self.since + WAIT {
            *self = Self::new(now);
        }
        self.failed += 1;
    }
}

struct Tries {
    by_peer: HashMap<IpAddr, Count>,
    all: Count,
}

/// Why a code was not accepted.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not the code. `left` more tries before a wait.
    Wrong { left: u32 },
    /// Too many wrong codes. Try again in this many seconds.
    Wait { seconds: u64 },
}

/// A device that has given the code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Paired {
    id: u32,
    /// What it is, from its browser: "Android · Chrome".
    name: String,
    /// Where it was last seen from.
    #[serde(default)]
    address: String,
    /// Seconds since 1970.
    paired: u64,
    last_seen: u64,
    /// SHA-256 of its token, as hexadecimal.
    token_sha256: String,
}

/// A paired device, as the computer's Settings lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceInfo {
    pub id: u32,
    pub name: String,
    pub address: String,
    pub paired: u64,
    pub last_seen: u64,
    /// It has darkRGB open now.
    pub connected: bool,
}

#[derive(Default)]
struct Book {
    devices: Vec<Paired>,
    /// Open connections by device.
    connected: HashMap<u32, usize>,
}

pub struct Pairing {
    code: String,
    tries: Mutex<Tries>,
    book: Mutex<Book>,
    /// Where the paired devices are kept; `None` keeps them in memory.
    store: Option<PathBuf>,
    /// Bumped when a device is forgotten, so its connections can close.
    forgotten: watch::Sender<u64>,
}

impl std::fmt::Debug for Pairing {
    // Neither secret belongs in a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pairing")
    }
}

/// Compares without stopping at the first difference, so the time taken
/// says nothing about how much of a guess was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| format!("the system gave no random numbers: {e}"))?;
    Ok(bytes)
}

/// A short name for a device from its browser's `User-Agent`: what it runs
/// on and which browser. Only ever shown, never trusted.
pub fn device_name(user_agent: Option<&str>) -> String {
    let ua = user_agent.unwrap_or_default();
    let system = if ua.contains("iPhone") {
        Some("iPhone")
    } else if ua.contains("iPad") {
        Some("iPad")
    } else if ua.contains("Android") {
        Some("Android")
    } else if ua.contains("CrOS") {
        Some("ChromeOS")
    } else if ua.contains("Windows") {
        Some("Windows")
    } else if ua.contains("Macintosh") || ua.contains("Mac OS X") {
        Some("Mac")
    } else if ua.contains("Linux") {
        Some("Linux")
    } else {
        None
    };
    let browser = if ua.contains("Edg/") || ua.contains("EdgA/") || ua.contains("EdgiOS/") {
        Some("Edge")
    } else if ua.contains("OPR/") {
        Some("Opera")
    } else if ua.contains("SamsungBrowser/") {
        Some("Samsung Internet")
    } else if ua.contains("Firefox/") || ua.contains("FxiOS/") {
        Some("Firefox")
    } else if ua.contains("Chrome/") || ua.contains("CriOS/") {
        Some("Chrome")
    } else if ua.contains("Safari/") {
        Some("Safari")
    } else {
        None
    };
    match (system, browser) {
        (Some(s), Some(b)) => format!("{s} · {b}"),
        (Some(s), None) => s.to_string(),
        (None, Some(b)) => b.to_string(),
        (None, None) => "A device".to_string(),
    }
}

impl Pairing {
    /// A new code from the operating system's random numbers, and the
    /// devices paired before, from `store` if given.
    pub fn new(store: Option<PathBuf>) -> Result<Self, String> {
        let bytes: [u8; 4] = random_bytes()?;
        let number = u32::from_be_bytes(bytes) % 1_000_000;
        Ok(Self::with(&format!("{number:06}"), store))
    }

    /// With a code chosen by the caller: for tests, and for nothing else.
    pub fn with(code: &str, store: Option<PathBuf>) -> Self {
        let devices = store
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| {
                serde_json::from_str::<Vec<Paired>>(&text)
                    .inspect_err(|e| log::warn!("the list of paired devices could not be read ({e}); devices will be asked for the code again"))
                    .ok()
            })
            .unwrap_or_default();
        Self {
            code: code.into(),
            tries: Mutex::new(Tries {
                by_peer: HashMap::new(),
                all: Count::new(Instant::now()),
            }),
            book: Mutex::new(Book {
                devices,
                connected: HashMap::new(),
            }),
            store,
            forgotten: watch::channel(0).0,
        }
    }

    /// The six digits to show on the computer.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Checks a code typed on the device at `peer`, called `name`. On
    /// success the device is remembered, and the token to hand it is
    /// returned. Spaces and dashes in what was typed do not matter.
    pub fn try_code(&self, typed: &str, peer: IpAddr, now: Instant, name: &str) -> Result<String, Refused> {
        let typed: String = typed.chars().filter(char::is_ascii_digit).collect();
        let mut tries = self.tries.lock().unwrap();
        let own = tries.by_peer.get(&peer).copied().unwrap_or(Count::new(now));
        if let Some(seconds) = own.wait(TRIES, now).or(tries.all.wait(TRIES_BY_ALL, now)) {
            return Err(Refused::Wait { seconds });
        }
        if same(&typed, &self.code) {
            tries.by_peer.remove(&peer);
            drop(tries);
            // Without random numbers there is no token to give; the device
            // is asked to try again rather than given a guessable one.
            let Ok(bytes) = random_bytes::<16>() else {
                return Err(Refused::Wrong { left: TRIES });
            };
            let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            self.remember(&token, name, peer);
            return Ok(token);
        }
        tries.all.miss(now);
        if tries.by_peer.len() >= MAX_PEERS {
            tries.by_peer.retain(|_, count| now < count.since + WAIT);
        }
        // With the list still full, this device is counted with everyone.
        let mut own = own;
        own.miss(now);
        if tries.by_peer.len() < MAX_PEERS || tries.by_peer.contains_key(&peer) {
            tries.by_peer.insert(peer, own);
        }
        match own.wait(TRIES, now).or(tries.all.wait(TRIES_BY_ALL, now)) {
            Some(seconds) => Err(Refused::Wait { seconds }),
            None => Err(Refused::Wrong {
                left: TRIES - own.failed,
            }),
        }
    }

    fn remember(&self, token: &str, name: &str, peer: IpAddr) {
        let mut book = self.book.lock().unwrap();
        while book.devices.len() >= MAX_DEVICES {
            let Some(oldest) = book
                .devices
                .iter()
                .enumerate()
                .min_by_key(|(_, d)| d.last_seen)
                .map(|(i, _)| i)
            else {
                break;
            };
            book.devices.remove(oldest);
        }
        let id = book.devices.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let now = unix_now();
        book.devices.push(Paired {
            id,
            name: name.chars().take(60).collect(),
            address: peer.to_string(),
            paired: now,
            last_seen: now,
            token_sha256: sha256_hex(token),
        });
        self.keep(&book);
    }

    /// Writes the paired devices out, if they are kept anywhere.
    fn keep(&self, book: &Book) {
        let Some(path) = &self.store else { return };
        let text = match serde_json::to_string_pretty(&book.devices) {
            Ok(text) => text,
            Err(e) => return log::warn!("could not write the list of paired devices: {e}"),
        };
        let part = path.with_extension("json.part");
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&part, text))
            .and_then(|()| std::fs::rename(&part, path));
        if let Err(e) = written {
            log::warn!("could not keep the list of paired devices in {}: {e}", path.display());
        }
    }

    /// The paired device a request's `Cookie` header speaks for, if any.
    pub fn device_of(&self, cookies: Option<&str>) -> Option<u32> {
        let cookies = cookies?;
        let book = self.book.lock().unwrap();
        cookies
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .filter(|(name, value)| *name == COOKIE && !value.is_empty())
            .find_map(|(_, value)| {
                let hash = sha256_hex(value);
                // Every entry is compared, so the time taken does not say which.
                book.devices.iter().fold(None, |found, d| {
                    if same(&hash, &d.token_sha256) {
                        Some(d.id)
                    } else {
                        found
                    }
                })
            })
    }

    /// Whether a request's `Cookie` header carries a paired device's token.
    pub fn knows(&self, cookies: Option<&str>) -> bool {
        self.device_of(cookies).is_some()
    }

    /// Whether a device is still paired.
    pub fn is_paired(&self, id: u32) -> bool {
        self.book.lock().unwrap().devices.iter().any(|d| d.id == id)
    }

    /// Notes that a device has opened darkRGB now, from `peer`.
    pub fn seen(&self, id: u32, peer: IpAddr) {
        let mut book = self.book.lock().unwrap();
        if let Some(device) = book.devices.iter_mut().find(|d| d.id == id) {
            device.last_seen = unix_now();
            device.address = peer.to_string();
            self.keep(&book);
        }
    }

    /// Counts a device as connected until the returned guard is dropped.
    pub fn connect(self: &std::sync::Arc<Self>, id: u32) -> Connected {
        *self.book.lock().unwrap().connected.entry(id).or_default() += 1;
        Connected {
            pairing: self.clone(),
            id,
        }
    }

    /// The paired devices, most recently seen first.
    pub fn devices(&self) -> Vec<DeviceInfo> {
        let book = self.book.lock().unwrap();
        let mut list: Vec<DeviceInfo> = book
            .devices
            .iter()
            .map(|d| DeviceInfo {
                id: d.id,
                name: d.name.clone(),
                address: d.address.clone(),
                paired: d.paired,
                last_seen: d.last_seen,
                connected: book.connected.get(&d.id).is_some_and(|n| *n > 0),
            })
            .collect();
        list.sort_by(|a, b| b.last_seen.cmp(&a.last_seen).then(b.id.cmp(&a.id)));
        list
    }

    /// Forgets one device: it is asked for the code again, and its open
    /// connections close. False if there was no such device.
    pub fn forget(&self, id: u32) -> bool {
        let mut book = self.book.lock().unwrap();
        let before = book.devices.len();
        book.devices.retain(|d| d.id != id);
        let gone = book.devices.len() != before;
        if gone {
            self.keep(&book);
            drop(book);
            self.forgotten.send_modify(|n| *n += 1);
        }
        gone
    }

    /// Forgets every device. Returns how many there were.
    pub fn forget_all(&self) -> usize {
        let mut book = self.book.lock().unwrap();
        let count = book.devices.len();
        book.devices.clear();
        self.keep(&book);
        drop(book);
        self.forgotten.send_modify(|n| *n += 1);
        count
    }

    /// Changes each time a device is forgotten.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.forgotten.subscribe()
    }

    /// The `Set-Cookie` value that pairs a device. Not readable by
    /// scripts, and never sent along with a request from another site.
    pub fn cookie(token: &str) -> String {
        format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000")
    }
}

/// A device's open connection, counted while this lives.
pub struct Connected {
    pairing: std::sync::Arc<Pairing>,
    id: u32,
}

impl Drop for Connected {
    fn drop(&mut self) {
        let mut book = self.pairing.book.lock().unwrap();
        if let Some(n) = book.connected.get_mut(&self.id) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                book.connected.remove(&self.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(n: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, n])
    }

    fn ok(r: Result<String, Refused>) -> bool {
        r.is_ok_and(|token| token.len() == 32)
    }

    #[test]
    fn a_new_code_is_six_digits_and_each_device_gets_its_own_long_token() {
        let a = Pairing::new(None).unwrap();
        assert_eq!(a.code().len(), 6);
        assert!(a.code().chars().all(|c| c.is_ascii_digit()));
        let code = a.code().to_string();
        let one = a.try_code(&code, peer(2), Instant::now(), "Android · Chrome").unwrap();
        let two = a.try_code(&code, peer(3), Instant::now(), "Windows · Firefox").unwrap();
        assert_eq!(one.len(), 32);
        assert_ne!(one, two);
        assert_eq!(format!("{a:?}"), "Pairing", "secrets stay out of logs");
        let devices = a.devices();
        assert_eq!(devices.len(), 2);
        assert!(
            devices
                .iter()
                .any(|d| d.name == "Android · Chrome" && d.address == "192.168.1.2")
        );
    }

    #[test]
    fn the_right_code_gives_the_token_however_it_is_typed() {
        let pairing = Pairing::with("048213", None);
        let now = Instant::now();
        assert!(ok(pairing.try_code("048213", peer(2), now, "")));
        assert!(ok(pairing.try_code(" 048 213 ", peer(2), now, "")));
        assert!(ok(pairing.try_code("048-213", peer(2), now, "")));
        assert_eq!(
            pairing.try_code("48213", peer(2), now, ""),
            Err(Refused::Wrong { left: 4 })
        );
        assert_eq!(pairing.try_code("", peer(2), now, ""), Err(Refused::Wrong { left: 3 }));
        // Getting it right clears the count.
        assert!(ok(pairing.try_code("048213", peer(2), now, "")));
        assert_eq!(pairing.try_code("1", peer(2), now, ""), Err(Refused::Wrong { left: 4 }));
    }

    #[test]
    fn five_wrong_codes_mean_a_minutes_wait_for_that_device_only() {
        let pairing = Pairing::with("048213", None);
        let now = Instant::now();
        for left in (1..=4).rev() {
            assert_eq!(
                pairing.try_code("000000", peer(2), now, ""),
                Err(Refused::Wrong { left })
            );
        }
        assert_eq!(
            pairing.try_code("000000", peer(2), now, ""),
            Err(Refused::Wait { seconds: 60 })
        );
        // Even the right code has to wait.
        let later = now + Duration::from_secs(20);
        assert_eq!(
            pairing.try_code("048213", peer(2), later, ""),
            Err(Refused::Wait { seconds: 40 })
        );
        // Another device is not held up.
        assert!(ok(pairing.try_code("048213", peer(3), later, "")));
        // And after the minute the first may try again.
        let after = now + Duration::from_secs(61);
        assert_eq!(
            pairing.try_code("000000", peer(2), after, ""),
            Err(Refused::Wrong { left: 4 })
        );
        assert!(ok(pairing.try_code("048213", peer(2), after, "")));
    }

    #[test]
    fn guessing_from_many_addresses_makes_everyone_wait() {
        let pairing = Pairing::with("048213", None);
        let now = Instant::now();
        let mut refused = 0;
        for n in 0..40u8 {
            if matches!(pairing.try_code("000000", peer(n), now, ""), Err(Refused::Wait { .. })) {
                refused += 1;
            }
        }
        assert_eq!(refused, 11, "the thirtieth wrong code and every one after it");
        assert!(matches!(
            pairing.try_code("048213", peer(200), now, ""),
            Err(Refused::Wait { .. })
        ));
        assert!(ok(pairing.try_code(
            "048213",
            peer(200),
            now + Duration::from_secs(61),
            ""
        )));
        // The list of devices does not grow without end.
        let pairing = Pairing::with("048213", None);
        for n in 0..2000u32 {
            let ip = IpAddr::from(n.to_be_bytes());
            let _ = pairing.try_code("0", ip, now + Duration::from_secs(n as u64), "");
        }
        assert!(pairing.tries.lock().unwrap().by_peer.len() <= MAX_PEERS);
    }

    #[test]
    fn the_cookie_is_found_among_others_and_nothing_else_passes() {
        let pairing = Pairing::with("048213", None);
        let token = pairing.try_code("048213", peer(2), Instant::now(), "").unwrap();
        assert!(pairing.knows(Some(&format!("darkrgb_pair={token}"))));
        assert!(pairing.knows(Some(&format!("theme=dark; darkrgb_pair={token}; x=y"))));
        assert!(!pairing.knows(None));
        assert!(!pairing.knows(Some("")));
        assert!(!pairing.knows(Some("darkrgb_pair=")));
        assert!(!pairing.knows(Some(&format!("darkrgb_pair={}", &token[1..]))));
        assert!(!pairing.knows(Some(&format!("darkrgb_pair={token}0"))));
        assert!(!pairing.knows(Some(&format!("other={token}"))));
        assert!(!pairing.knows(Some("darkrgb_pair=048213")), "the code is not the token");
        let cookie = Pairing::cookie(&token);
        assert!(cookie.starts_with(&format!("darkrgb_pair={token};")));
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    }

    #[test]
    fn paired_devices_are_kept_as_hashes_and_known_after_a_restart_until_forgotten() {
        let dir = std::env::temp_dir().join(format!("darkrgb-pairing-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = dir.join("devices.json");
        let pairing = Pairing::with("048213", Some(store.clone()));
        let now = Instant::now();
        let phone = pairing.try_code("048213", peer(2), now, "iPhone · Safari").unwrap();
        let laptop = pairing.try_code("048213", peer(3), now, "Windows · Edge").unwrap();
        let text = std::fs::read_to_string(&store).unwrap();
        assert!(
            !text.contains(&phone) && !text.contains(&laptop),
            "no token is written down"
        );
        assert!(text.contains(&sha256_hex(&phone)));

        // darkRGB starts again with a new code; both are still let in.
        let again = Pairing::with("777777", Some(store.clone()));
        let phone_cookie = format!("darkrgb_pair={phone}");
        let laptop_cookie = format!("darkrgb_pair={laptop}");
        let phone_id = again.device_of(Some(&phone_cookie)).unwrap();
        assert!(again.knows(Some(&laptop_cookie)));
        assert!(
            again.try_code("048213", peer(4), now, "").is_err(),
            "the old code is gone"
        );

        // Forgetting one leaves the other, and lasts.
        let mut forgotten = again.subscribe();
        assert!(again.forget(phone_id));
        assert!(forgotten.has_changed().unwrap());
        forgotten.mark_unchanged();
        assert!(!again.forget(phone_id));
        assert!(!again.knows(Some(&phone_cookie)));
        assert!(again.knows(Some(&laptop_cookie)));
        let third = Pairing::with("1", Some(store.clone()));
        assert!(!third.knows(Some(&phone_cookie)) && third.knows(Some(&laptop_cookie)));
        assert_eq!(third.forget_all(), 1);
        assert!(!Pairing::with("1", Some(store.clone())).knows(Some(&laptop_cookie)));

        // A damaged file starts the list afresh rather than failing.
        std::fs::write(&store, "not json").unwrap();
        assert!(Pairing::with("1", Some(store)).devices().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn at_most_fifty_devices_are_kept_and_connections_are_counted() {
        let pairing = std::sync::Arc::new(Pairing::with("048213", None));
        let now = Instant::now();
        let first = pairing.try_code("048213", peer(1), now, "first").unwrap();
        let first_id = pairing.device_of(Some(&format!("darkrgb_pair={first}"))).unwrap();
        {
            let _open = pairing.connect(first_id);
            assert!(pairing.devices()[0].connected);
            let _again = pairing.connect(first_id);
        }
        assert!(!pairing.devices()[0].connected, "closed again");
        // Every later device is seen after the first, so the first goes.
        std::thread::sleep(Duration::from_millis(1100));
        for n in 0..MAX_DEVICES as u8 {
            let _ = pairing.try_code("048213", peer(10 + n), now, "more").unwrap();
        }
        assert_eq!(pairing.devices().len(), MAX_DEVICES);
        assert!(!pairing.is_paired(first_id));
    }

    #[test]
    fn devices_are_named_from_their_browsers() {
        let name = |ua: &str| device_name(Some(ua));
        assert_eq!(
            name(
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Mobile Safari/537.36"
            ),
            "Android · Chrome"
        );
        assert_eq!(
            name(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1"
            ),
            "iPhone · Safari"
        );
        assert_eq!(
            name(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36 Edg/131.0"
            ),
            "Windows · Edge"
        );
        assert_eq!(
            name("Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"),
            "Linux · Firefox"
        );
        assert_eq!(device_name(None), "A device");
    }
}
