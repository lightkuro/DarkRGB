//! Updating darkRGB to a newer version, when the user presses the button.
//!
//! The newest published release is asked of GitHub. Its files are fetched
//! with the system's own `curl` (on every Windows since 10 and nearly every
//! Linux desktop), which follows the system's proxy and certificates and
//! keeps a TLS library out of this program. The file that suits how this
//! copy was installed is checked against the release's SHA-256 list, then
//! put in place:
//!
//! - Windows: the setup program is started and darkRGB closes, so the
//!   setup can replace it.
//! - Linux, AppImage: the new AppImage takes the old one's place, and
//!   darkRGB starts again.
//! - Linux, .deb: installed with `pkexec`, which asks for the computer's
//!   password; then darkRGB starts again.
//! - Anything else (the plain programs): the release page is opened.
//!
//! Nothing is downloaded or installed without the button being pressed.
//! A check for a newer version is made at start, once a day, unless that
//! is switched off; it tells GitHub only that someone asked.

use std::path::{Path, PathBuf};
use std::process::Command as Process;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Where the newest published release is described.
pub const LATEST: &str = "https://api.github.com/repos/lightkuro/DarkRGB/releases/latest";
/// The biggest file fetched: well above the AppImage's size.
const MAX_BYTES: u64 = 400 * 1024 * 1024;

/// A version as three numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// "v0.13.0" or "0.13.0"; anything after a dash is ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches('v');
        let core = text.split(['-', '+']).next()?;
        let mut parts = core.split('.').map(|p| p.parse::<u32>().ok());
        Some(Self(
            parts.next()??,
            parts.next()??,
            parts.next().flatten().unwrap_or(0),
        ))
    }

    pub fn this() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// How this copy of darkRGB was installed, which says how it is updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Install {
    /// The Windows setup program.
    WindowsSetup,
    AppImage,
    Deb,
    /// The plain programs, or anything else: the page is opened.
    Manual,
}

impl Install {
    /// Works out how this copy runs.
    pub fn detect() -> Self {
        let exe = std::env::current_exe().unwrap_or_default();
        let name = exe
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // Only the app has an installer; the terminal program is updated by hand.
        if name.ends_with("-cli") {
            return Self::Manual;
        }
        if cfg!(windows) {
            Self::WindowsSetup
        } else if std::env::var_os("APPIMAGE").is_some() {
            Self::AppImage
        } else if exe.starts_with("/usr/") {
            Self::Deb
        } else {
            Self::Manual
        }
    }

    /// Whether `name` is the release file for this way of installing.
    fn wants(self, name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        match self {
            Self::WindowsSetup => name.ends_with("-setup.exe"),
            Self::AppImage => name.ends_with(".appimage"),
            Self::Deb => name.ends_with(".deb") && (name.contains("amd64") || name.contains("x86_64")),
            Self::Manual => false,
        }
    }
}

/// A release as GitHub describes it, as much as is used.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Where updating has got to, as clients are told.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct UpdateStatus {
    /// "idle", "checking", "latest", "available", "downloading",
    /// "installing", "restart" or "failed".
    pub state: &'static str,
    pub current: String,
    /// The newest version found, if it is newer.
    pub latest: Option<String>,
    /// What is new in it, from the release notes.
    pub notes: String,
    pub page: String,
    pub install: Option<Install>,
    /// Bytes fetched so far, and of how many.
    pub got: u64,
    pub total: u64,
    pub error: Option<String>,
    /// Whether a check is made at start and once a day.
    pub automatic: bool,
}

/// The `curl` to fetch with: the system's own.
pub(crate) fn curl() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

/// Only GitHub over HTTPS, or this computer (for tests and stand-ins).
fn allowed(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

/// Fetches `url`, into `to` if given (and returns nothing), or into memory.
pub fn fetch(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    if !allowed(url) {
        return Err(format!("{url} is not a place updates come from"));
    }
    let mut process = Process::new(curl());
    process.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--max-redirs",
        "5",
        "--max-filesize",
        &MAX_BYTES.to_string(),
        "--connect-timeout",
        "15",
        "--user-agent",
        concat!("darkRGB/", env!("CARGO_PKG_VERSION")),
        "--header",
        "Accept: application/vnd.github+json, application/octet-stream;q=0.9",
    ]);
    if let Some(path) = to {
        process.arg("--output").arg(path);
    }
    process.arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No terminal window flashing up.
        process.creation_flags(0x0800_0000);
    }
    let out = process.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "this computer has no curl to fetch the update with".to_string()
        } else {
            format!("could not fetch the update: {e}")
        }
    })?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if why.contains("404") {
            "no release of darkRGB has been published yet".into()
        } else if why.is_empty() {
            "could not reach GitHub".into()
        } else {
            format!("could not reach GitHub ({why})")
        });
    }
    Ok(out.stdout)
}

/// The newest published release, from `url`.
pub fn latest(url: &str) -> Result<Release, String> {
    let body = fetch(url, None)?;
    serde_json::from_slice(&body).map_err(|e| format!("GitHub answered with something unexpected ({e})"))
}

/// The SHA-256 of a file, as lowercase hexadecimal.
pub fn sha256_of(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| format!("could not read the download: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("could not read the download: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The sum a SHA256SUMS list gives for `name`.
pub fn listed_sum(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (sum, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
    })
}

/// Downloads the file of `release` that suits `install` into `dir`, and
/// checks it against the release's SHA-256 list. `progress` is told the
/// bytes so far and the total as it goes.
pub fn download(
    release: &Release,
    install: Install,
    dir: &Path,
    progress: impl Fn(u64, u64),
) -> Result<PathBuf, String> {
    // The file must carry the release's own version, so a stray file from
    // another version attached to the release is never taken.
    let version = Version::parse(&release.tag_name)
        .map(|v| v.to_string())
        .ok_or("the release has no version number")?;
    let asset = release
        .assets
        .iter()
        .find(|a| install.wants(&a.name) && a.name.contains(&version))
        .ok_or("this release has no file for this kind of install")?;
    let sums = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .ok_or("this release has no list of checksums, so its files cannot be checked")?;
    if asset.name.contains(['/', '\\']) || asset.name.starts_with('.') {
        return Err("the release's file has a strange name".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make a folder for the download: {e}"))?;
    let list = String::from_utf8_lossy(&fetch(&sums.browser_download_url, None)?).to_string();
    let wanted = listed_sum(&list, &asset.name).ok_or("the checksums do not list the file")?;
    let path = dir.join(&asset.name);
    let _ = std::fs::remove_file(&path);
    // curl writes the file; its size is watched for the progress bar.
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let (url, to) = (asset.browser_download_url.clone(), path.clone());
    std::thread::spawn(move || {
        let _ = done_tx.send(fetch(&url, Some(&to)));
    });
    let outcome = loop {
        match done_rx.recv_timeout(std::time::Duration::from_millis(300)) {
            Ok(outcome) => break outcome,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let got = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                progress(got, asset.size);
            }
            Err(_) => break Err("the download stopped".into()),
        }
    };
    outcome?;
    progress(asset.size, asset.size);
    let got = sha256_of(&path)?;
    if got != wanted {
        let _ = std::fs::remove_file(&path);
        return Err("the download does not match its checksum, so it was thrown away".into());
    }
    Ok(path)
}

/// Starts a program in the background, on its own.
fn spawn(program: &Path, args: &[&str]) -> Result<(), String> {
    Process::new(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start {}: {e}", program.display()))
}

/// Starts darkRGB again a moment after this copy has closed, so the new
/// copy is not turned away as a second one.
fn start_again(program: &Path) -> Result<(), String> {
    if cfg!(windows) {
        return spawn(program, &[]);
    }
    Process::new("sh")
        .arg("-c")
        .arg("sleep 2; exec \"$0\"")
        .arg(program)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start darkRGB again: {e}"))
}

/// What happens after installing: whether darkRGB must close now.
pub enum Installed {
    /// darkRGB closes; something else (the setup, or a new copy) takes over.
    Closing,
}

/// Puts the downloaded file in place.
pub fn install(install: Install, file: &Path) -> Result<Installed, String> {
    match install {
        Install::WindowsSetup => {
            spawn(file, &[])?;
            Ok(Installed::Closing)
        }
        Install::AppImage => {
            let target = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("this is not running as an AppImage")?);
            replace_appimage(file, &target)?;
            start_again(&target)?;
            Ok(Installed::Closing)
        }
        Install::Deb => {
            let status = Process::new("pkexec")
                .args(["dpkg", "-i"])
                .arg(file)
                .status()
                .map_err(|e| {
                    format!(
                        "could not ask for the password to install ({e}). Install {} by hand.",
                        file.display()
                    )
                })?;
            if !status.success() {
                return Err("the install was cancelled or failed".into());
            }
            start_again(Path::new("/usr/bin/darkrgb"))?;
            Ok(Installed::Closing)
        }
        Install::Manual => Err("this copy is updated by hand, from the release page".into()),
    }
}

/// Swaps an AppImage for a new one, in one step, so a failure leaves the
/// old one as it was.
pub fn replace_appimage(new: &Path, target: &Path) -> Result<(), String> {
    let beside = target.with_extension("AppImage.new");
    std::fs::copy(new, &beside).map_err(|e| format!("could not write beside {}: {e}", target.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("could not make the new AppImage runnable: {e}"))?;
    }
    std::fs::rename(&beside, target).map_err(|e| {
        let _ = std::fs::remove_file(&beside);
        format!("could not put the new AppImage in place: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(Version::parse("v0.13.0"), Some(Version(0, 13, 0)));
        assert_eq!(Version::parse("1.2"), Some(Version(1, 2, 0)));
        assert_eq!(Version::parse("0.13.1-rc1"), Some(Version(0, 13, 1)));
        assert!(Version::parse("v0.10.0") > Version::parse("v0.9.9"));
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::this().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn each_kind_of_install_takes_its_own_file() {
        let names = [
            "darkRGB_0.13.0_x64-setup.exe",
            "darkRGB_0.13.0_amd64.AppImage",
            "darkRGB_0.13.0_amd64.deb",
            "darkRGB-0.13.0-windows-x64-portable.zip",
            "SHA256SUMS.txt",
        ];
        let pick = |i: Install| names.iter().filter(|n| i.wants(n)).copied().collect::<Vec<_>>();
        assert_eq!(pick(Install::WindowsSetup), ["darkRGB_0.13.0_x64-setup.exe"]);
        assert_eq!(pick(Install::AppImage), ["darkRGB_0.13.0_amd64.AppImage"]);
        assert_eq!(pick(Install::Deb), ["darkRGB_0.13.0_amd64.deb"]);
        assert!(pick(Install::Manual).is_empty());
        let list = "abc123  darkRGB_0.13.0_amd64.deb\nDEF456 *darkRGB_0.13.0_amd64.AppImage\n";
        assert_eq!(
            listed_sum(list, "darkRGB_0.13.0_amd64.AppImage").as_deref(),
            Some("def456")
        );
        assert_eq!(listed_sum(list, "other"), None);
        assert!(!allowed("http://example.com/x") && !allowed("file:///etc/passwd"));
    }

    /// A stand-in for GitHub on this computer: serves `files` by path.
    fn stand_in(files: Vec<(String, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 2 {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                let mut stream = stream;
                match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(body);
                    }
                    None => {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                    }
                }
            }
        });
        base
    }

    #[test]
    fn a_release_is_found_downloaded_checked_and_an_appimage_swapped_in() {
        if Process::new(curl()).arg("--version").output().is_err() {
            eprintln!("no curl here: skipped");
            return;
        }
        let new_build = b"#!/bin/sh\necho new\n".to_vec();
        let mut hasher = Sha256::new();
        hasher.update(&new_build);
        let sum: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        // The release names its files, so they are served first.
        let files_for = |base: &str| {
            serde_json::json!({
                "tag_name": "v99.0.0",
                "body": "Everything is better.",
                "html_url": format!("{base}/page"),
                "assets": [
                    { "name": "darkRGB_98.0.0_amd64.AppImage", "browser_download_url": format!("{base}/stale"), "size": 3 },
                    { "name": "darkRGB_99.0.0_amd64.AppImage", "browser_download_url": format!("{base}/app"), "size": new_build.len() },
                    { "name": "SHA256SUMS.txt", "browser_download_url": format!("{base}/sums"), "size": 10 }
                ]
            })
        };
        let file_base = stand_in(vec![
            ("/app".into(), new_build.clone()),
            (
                "/sums".into(),
                format!("{sum}  darkRGB_99.0.0_amd64.AppImage\n").into_bytes(),
            ),
        ]);
        let release_base = stand_in(vec![("/latest".into(), files_for(&file_base).to_string().into_bytes())]);
        let release = latest(&format!("{release_base}/latest")).unwrap();
        assert_eq!(Version::parse(&release.tag_name), Some(Version(99, 0, 0)));
        assert_eq!(release.body, "Everything is better.");

        let dir = std::env::temp_dir().join(format!("darkrgb-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let seen = std::sync::Mutex::new(Vec::new());
        let file = download(&release, Install::AppImage, &dir, |got, total| {
            seen.lock().unwrap().push((got, total))
        })
        .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), new_build);
        assert_eq!(
            seen.lock().unwrap().last(),
            Some(&(new_build.len() as u64, new_build.len() as u64))
        );
        // No file for a Windows setup in this release.
        assert!(download(&release, Install::WindowsSetup, &dir, |_, _| {}).is_err());

        // The old AppImage is replaced in one step and can be run.
        let target = dir.join("darkRGB.AppImage");
        std::fs::write(&target, b"old").unwrap();
        replace_appimage(&file, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), new_build);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o111, 0o111);
        }

        // A file that does not match its checksum is thrown away.
        let bad_base = stand_in(vec![
            ("/app".into(), b"tampered".to_vec()),
            (
                "/sums".into(),
                format!("{sum}  darkRGB_99.0.0_amd64.AppImage\n").into_bytes(),
            ),
        ]);
        let mut bad = release.clone();
        bad.assets[1].browser_download_url = format!("{bad_base}/app");
        bad.assets[2].browser_download_url = format!("{bad_base}/sums");
        let err = download(&bad, Install::AppImage, &dir.join("bad"), |_, _| {}).unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        assert!(!dir.join("bad").join("darkRGB_99.0.0_amd64.AppImage").exists());
        // No release yet is said plainly.
        let none = stand_in(Vec::new());
        assert!(latest(&format!("{none}/latest")).unwrap_err().contains("no release"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Updating, as the engine keeps it.
#[derive(Default)]
pub struct Updater {
    pub status: UpdateStatus,
    release: Option<Release>,
}

use crate::app::Shared;
use std::sync::Arc;

impl Shared {
    pub fn update_status(&self) -> UpdateStatus {
        let mut status = self.update.lock().unwrap().status.clone();
        status.current = Version::this().to_string();
        status.automatic = self.saved.lock().unwrap().check_updates;
        if status.state.is_empty() {
            status.state = "idle";
        }
        status
    }

    /// Looks for a newer version on a thread of its own.
    pub fn check_for_update(self: &Arc<Self>) {
        {
            let mut u = self.update.lock().unwrap();
            if matches!(u.status.state, "checking" | "downloading" | "installing") {
                return;
            }
            u.status.state = "checking";
            u.status.error = None;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let url = std::env::var("DARKRGB_UPDATE_URL").unwrap_or_else(|_| LATEST.to_string());
            let found = latest(&url);
            let mut u = me.update.lock().unwrap();
            match found {
                Ok(release) => {
                    let newer = Version::parse(&release.tag_name).filter(|v| *v > Version::this());
                    u.status.page = release.html_url.clone();
                    match newer {
                        Some(v) => {
                            u.status.state = "available";
                            u.status.latest = Some(v.to_string());
                            u.status.notes = release.body.chars().take(4000).collect();
                            u.status.install = Some(Install::detect());
                            u.release = Some(release);
                        }
                        None => {
                            u.status.state = "latest";
                            u.status.latest = None;
                        }
                    }
                }
                Err(e) => {
                    log::info!("looking for an update: {e}");
                    u.status.state = "failed";
                    u.status.error = Some(e);
                }
            }
        });
    }

    /// Downloads and installs the version found, on a thread of its own.
    /// darkRGB closes once the new version is on its way.
    pub fn install_update(self: &Arc<Self>) -> Result<Option<String>, String> {
        let (release, install) = {
            let mut u = self.update.lock().unwrap();
            let release = u.release.clone().ok_or("look for an update first")?;
            let install = Install::detect();
            if install == Install::Manual {
                let page = release.html_url.clone();
                drop(u);
                open::that(&page).map_err(|e| format!("could not open {page}: {e}"))?;
                return Ok(Some(
                    "This copy is updated by hand: the release page is open in your browser.".into(),
                ));
            }
            if matches!(u.status.state, "downloading" | "installing") {
                return Ok(None);
            }
            u.status.state = "downloading";
            u.status.got = 0;
            u.status.total = 0;
            u.status.error = None;
            (release, install)
        };
        let me = self.clone();
        std::thread::spawn(move || {
            let dir = dirs::cache_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join(crate::APP_NAME)
                .join("update");
            let progress = |got, total| {
                let mut u = me.update.lock().unwrap();
                u.status.got = got;
                u.status.total = total;
            };
            let outcome = download(&release, install, &dir, progress).and_then(|file| {
                me.update.lock().unwrap().status.state = "installing";
                // The show is saved before anything is replaced.
                crate::save_now(&me);
                install_file(install, &file)
            });
            match outcome {
                Ok(Installed::Closing) => {
                    me.update.lock().unwrap().status.state = "restart";
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    me.request_quit();
                }
                Err(e) => {
                    log::warn!("updating: {e}");
                    let mut u = me.update.lock().unwrap();
                    u.status.state = "failed";
                    u.status.error = Some(e);
                }
            }
        });
        Ok(None)
    }
}

use self::install as install_file;
