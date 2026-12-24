//! The local server: one WebSocket for control and preview, plus the UI.
//!
//! Messages from the server:
//!
//! - text `hello`: app version, the effect list and palettes, sent once.
//! - text `state`: the whole show, sent on connect and after every change.
//! - text `audio`: the current audio features, 30 times a second.
//! - text `status`: frame rate, audio status, discovered devices, once a second.
//! - text `live`: held keys, a waiting scene and the tapped tempo, on change.
//! - text `library`: the shows on this computer and which is open, on change.
//! - text `result`: the outcome of a command that carried a number, `req`.
//! - binary: byte 0 says what it is (1 preview colours, 2 pixel positions),
//!   bytes 4..8 are the layout serial, the payload starts at byte 8.
//!
//! Messages from the client are commands (see `commands.rs`), as JSON text.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::connect_info::IntoMakeServiceWithConnectInfo;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State};
use axum::http::header::{self, HeaderMap, HeaderValue};
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use darkrgb_core::audio::{BAND_MAX_HZ, BASS, MID, TREBLE, band_edge_hz, group_bands};
use darkrgb_core::looks::LOOKS;
use darkrgb_core::show::FRAME_RATES;
use darkrgb_core::{BANDS, Kind, color, effects};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio::time::MissedTickBehavior;

use crate::app::{APP_NAME, BUILD, Discovered, Shared, VERSION};
use crate::commands::Command;
use crate::pairing::{Pairing, Refused};

#[derive(rust_embed::RustEmbed)]
#[folder = "$OUT_DIR/ui"]
struct Assets;

/// Who may connect.
#[derive(Clone, Debug)]
pub struct Access {
    /// Whether other devices on the network are let in now: connections
    /// addressed to any host name are then accepted, and paired devices
    /// may control the lights. Follows the switch in Settings; off by
    /// default.
    pub lan: watch::Receiver<bool>,
    /// One extra origin allowed to connect, for the UI's development server.
    pub dev_origin: Option<String>,
    /// What a device other than this computer must show before it may
    /// control anything. Without it no other device is ever let in.
    pub pairing: Option<Arc<Pairing>>,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            lan: watch::channel(false).1,
            dev_origin: None,
            pairing: None,
        }
    }
}

impl Access {
    /// Other devices let in for good, as for tests.
    pub fn open_to(pairing: Arc<Pairing>) -> Self {
        Self {
            lan: watch::channel(true).1,
            pairing: Some(pairing),
            ..Self::default()
        }
    }

    fn lan_on(&self) -> bool {
        *self.lan.borrow()
    }
}

#[derive(Clone)]
struct AppState {
    shared: Arc<Shared>,
    access: Access,
}

/// The most an AI assistant can send in one call: far more than a set of
/// scenes takes.
const MAX_CALL_BYTES: usize = 512 * 1024;

/// Largest show file that can be imported. Far more than any real show.
const MAX_IMPORT_BYTES: usize = 8 * 1024 * 1024;
/// Largest song that can be kept for a timeline: about twenty minutes of
/// uncompressed sound.
const MAX_SONG_BYTES: usize = 250 * 1024 * 1024;

/// The server, ready to be given a listener. It is told each caller's
/// address, which is how this computer is told from another device.
pub fn service(shared: Arc<Shared>, access: Access) -> IntoMakeServiceWithConnectInfo<Router, SocketAddr> {
    router(shared, access).into_make_service_with_connect_info::<SocketAddr>()
}

fn router(shared: Arc<Shared>, access: Access) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .route(
            "/api/song",
            post(song_upload).layer(DefaultBodyLimit::max(MAX_SONG_BYTES)),
        )
        .route("/api/song/{file}", get(song_download))
        .route(
            "/api/music",
            post(music_upload).layer(DefaultBodyLimit::max(MAX_SONG_BYTES)),
        )
        .route(
            "/api/movie",
            post(movie_upload).layer(DefaultBodyLimit::max(crate::media::MAX_UPLOAD_BYTES)),
        )
        .route("/api/movie/{id}", get(movie_download))
        .route("/api/preview/{effect}", get(effect_preview))
        .route(
            "/api/assistant",
            post(assistant_handler).layer(DefaultBodyLimit::max(MAX_CALL_BYTES)),
        )
        .route("/api/access", get(access_handler))
        .route("/api/serial-ports", get(serial_ports_handler))
        .route("/api/pair", post(pair_handler).layer(DefaultBodyLimit::max(1024)))
        .route("/api/remote-qr.svg", get(remote_qr_handler))
        .route(
            "/api/import",
            post(import_handler).layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES)),
        )
        .fallback(static_handler)
        .with_state(AppState { shared, access })
}

/// Takes a show file the user picked in the UI. A whole show does not
/// fit in a WebSocket message, so it comes as the body of a POST. The
/// same checks on who is asking apply; a page on another site cannot
/// send this without the browser first asking, and being refused.
async fn import_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> Response {
    let asked_here = allowed(&headers, &state.access) && headers.get(header::ORIGIN).is_some();
    if !asked_here || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let outcome = state.shared.import_show(&body);
    let (status, body) = match outcome {
        Ok(note) => (StatusCode::OK, json!({ "ok": true, "note": note })),
        Err(error) => (StatusCode::BAD_REQUEST, json!({ "ok": false, "error": error })),
    };
    (status, [(header::CONTENT_TYPE, "application/json")], body.to_string()).into_response()
}

/// Takes the song a timeline is to play, as the body of a POST with the
/// file's own name in the query. Kept on the engine's computer, so the
/// show finds it again next time. Who may send one is checked as for a
/// show file.
async fn song_upload(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    let asked_here = allowed(&headers, &state.access) && headers.get(header::ORIGIN).is_some();
    if !asked_here || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = query.get("name").cloned().unwrap_or_default();
    let shared = state.shared.clone();
    // Writing a large file is kept off the tasks that serve the preview.
    let outcome = tokio::task::spawn_blocking(move || shared.store_song(&name, &body))
        .await
        .unwrap_or_else(|_| Err("the song could not be kept".into()));
    match outcome {
        Ok(note) => json_response(StatusCode::OK, json!({ "ok": true, "note": note })),
        Err(error) => json_response(StatusCode::BAD_REQUEST, json!({ "ok": false, "error": error })),
    }
}

/// Takes a song for the music player. Checked as a timeline song is.
async fn music_upload(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    let asked_here = allowed(&headers, &state.access) && headers.get(header::ORIGIN).is_some();
    if !asked_here || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = query.get("name").cloned().unwrap_or_default();
    let shared = state.shared.clone();
    let outcome = tokio::task::spawn_blocking(move || shared.add_track(&name, &body))
        .await
        .unwrap_or_else(|_| Err("the song could not be kept".into()));
    match outcome {
        Ok(file) => json_response(StatusCode::OK, json!({ "ok": true, "file": file })),
        Err(error) => json_response(StatusCode::BAD_REQUEST, json!({ "ok": false, "error": error })),
    }
}

/// Takes a moving picture: a GIF as it is (`kind=gif`), or frames the
/// page made from a video (`kind=frames`). Who may send one is checked
/// as for a show file.
async fn movie_upload(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> Response {
    let asked_here = allowed(&headers, &state.access) && headers.get(header::ORIGIN).is_some();
    if !asked_here || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = query.get("name").cloned().unwrap_or_default();
    let kind = query.get("kind").cloned().unwrap_or_default();
    let shared = state.shared.clone();
    // Decoding a GIF takes a moment: kept off the tasks that serve the preview.
    let outcome = tokio::task::spawn_blocking(move || shared.store_movie(&name, &kind, &body))
        .await
        .unwrap_or_else(|_| Err("the moving picture could not be kept".into()));
    match outcome {
        Ok(movie) => json_response(StatusCode::OK, json!({ "ok": true, "movie": movie })),
        Err(error) => json_response(StatusCode::BAD_REQUEST, json!({ "ok": false, "error": error })),
    }
}

/// Hands a kept moving picture to the page, which shows a small copy of
/// it where one is chosen.
async fn movie_download(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if !allowed(&headers, &state.access) || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match state.shared.movie_bytes(&id) {
        Some(movie) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CACHE_CONTROL, "private, max-age=86400"),
            ],
            movie.write(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Hands a kept song back to the page that plays it.
/// Runs a tool for an AI assistant: see `assistant`. Only for a program
/// on this computer. A web page cannot get here: what a browser sends
/// says where it comes from, and JSON is not sent elsewhere unasked.
async fn assistant_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|t| t.to_str().ok())
        .is_some_and(|t| t.starts_with("application/json"));
    if !allowed(&headers, &state.access) || !is_local(&headers, peer) || headers.contains_key(header::ORIGIN) || !json {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(mut asked) = serde_json::from_slice::<Value>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let tool = asked["tool"].as_str().unwrap_or_default().to_string();
    let given = asked["arguments"].take();
    let shared = state.shared.clone();
    // Trying a scene takes a moment, and must not hold the server up.
    match tokio::task::spawn_blocking(move || shared.assistant_call(&tool, given)).await {
        Ok(result) => json_response(StatusCode::OK, result),
        Err(_) => json_response(
            StatusCode::OK,
            crate::assistant::protocol::failed("darkRGB could not do that: something went wrong inside it."),
        ),
    }
}

/// A short moving picture of one effect, for the list effects are chosen
/// from: see `darkrgb_core::preview`. Made the first time it is asked for.
async fn effect_preview(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(effect): Path<String>,
) -> Response {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static MADE: OnceLock<Mutex<HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    if !allowed(&headers, &state.access) || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let made = MADE.get_or_init(Default::default);
    let ready = made.lock().unwrap_or_else(|e| e.into_inner()).get(&effect).cloned();
    let bytes = match ready {
        Some(bytes) => bytes,
        None => {
            let id = effect.clone();
            let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || darkrgb_core::preview::effect(&id)).await else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let bytes = Arc::new(bytes);
            made.lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(effect, bytes.clone());
            bytes
        }
    };
    let mut response = bytes.as_ref().clone().into_response();
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    // The same for as long as this version runs; a new version may draw it differently.
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

async fn song_download(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(file): Path<String>,
) -> Response {
    if !allowed(&headers, &state.access) || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Only names the engine itself gives songs, so nothing else can be read.
    let Some(path) = state.shared.song_path(&file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(bytes)) => {
            let mut response = bytes.into_response();
            let h = response.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")),
            );
            // Named after its contents, so it never changes.
            h.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=31536000, immutable"),
            );
            h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            response
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The host part of a `Host` header or origin, without port or brackets.
fn host_name(host_port: &str) -> &str {
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.rsplit_once(':').map_or(host_port, |(h, port)| {
            if port.chars().all(|c| c.is_ascii_digit()) {
                h
            } else {
                host_port
            }
        })
    };
    host.trim_end_matches('.')
}

fn is_loopback_name(host: &str) -> bool {
    matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "::1")
}

/// Decides whether a request may use the server.
///
/// A web page on any site can try to open a WebSocket to this machine, and
/// the browser will let it. Two checks stop that:
///
/// - `Host` must name this machine. That defeats DNS rebinding, where a
///   hostile site points its own name at 127.0.0.1.
/// - `Origin`, which browsers always send for WebSockets, must be the page
///   this server itself served. Programs that are not browsers send none.
fn allowed(headers: &HeaderMap, access: &Access) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    if !access.lan_on() && !is_loopback_name(host_name(host)) {
        return false;
    }
    match headers.get(header::ORIGIN).map(|o| o.to_str()) {
        None => true,
        Some(Err(_)) => false,
        Some(Ok(origin)) => {
            let same_origin = origin
                .strip_prefix("http://")
                .is_some_and(|rest| rest.eq_ignore_ascii_case(host));
            same_origin || access.dev_origin.as_deref() == Some(origin)
        }
    }
}

/// True for a request made on this computer to this computer. The host
/// name is checked as well as the address: a page on a hostile site can
/// have this computer's own browser connect to 127.0.0.1 under the
/// site's name, and that must not count as being here.
fn is_local(headers: &HeaderMap, peer: SocketAddr) -> bool {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    peer.ip().is_loopback() && host.is_some_and(|h| is_loopback_name(host_name(h)))
}

/// Whether the caller may see and change the show: it is this computer,
/// or other devices are let in and it has been paired.
fn may_control(headers: &HeaderMap, peer: SocketAddr, access: &Access) -> bool {
    is_local(headers, peer) || paired_device(headers, access).is_some()
}

/// The paired device a request comes from, while other devices are let in.
fn paired_device(headers: &HeaderMap, access: &Access) -> Option<u32> {
    if !access.lan_on() {
        return None;
    }
    let cookies = headers.get(header::COOKIE).and_then(|c| c.to_str().ok());
    access.pairing.as_ref()?.device_of(cookies)
}

fn json_response(status: StatusCode, body: Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body.to_string()).into_response()
}

/// Tells the page whether it has to ask for the pairing code first.
async fn access_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&headers, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let paired = may_control(&headers, peer, &state.access);
    json_response(StatusCode::OK, json!({ "paired": paired }))
}

/// The serial ports on this computer, for adding a strip on one.
async fn serial_ports_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&headers, &state.access) || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Switched off, the system's serial ports are not even listed.
    if !state.shared.extension_on(crate::extensions::Extension::Serial) {
        return json_response(StatusCode::OK, json!({ "ports": [], "usb": [], "off": true }));
    }
    let ports = tokio::task::spawn_blocking(darkrgb_output::serial::ports)
        .await
        .unwrap_or_default();
    let usb: Vec<&String> = ports.iter().filter(|(_, usb)| *usb).map(|(name, _)| name).collect();
    let names: Vec<&String> = ports.iter().map(|(name, _)| name).collect();
    json_response(StatusCode::OK, json!({ "ports": names, "usb": usb }))
}

/// Takes the pairing code typed on another device, and hands that device
/// the cookie that lets it in.
async fn pair_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> Response {
    if !allowed(&headers, &state.access) || headers.get(header::ORIGIN).is_none() {
        return StatusCode::FORBIDDEN.into_response();
    }
    // This computer needs no code.
    if is_local(&headers, peer) {
        return json_response(StatusCode::OK, json!({ "ok": true }));
    }
    let (Some(pairing), true) = (&state.access.pairing, state.access.lan_on()) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let typed = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.get("code").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let name = crate::pairing::device_name(headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()));
    match pairing.try_code(&typed, peer.ip(), Instant::now(), &name) {
        Ok(token) => {
            log::info!("paired a device at {} ({name})", peer.ip());
            let mut response = json_response(StatusCode::OK, json!({ "ok": true }));
            if let Ok(cookie) = HeaderValue::from_str(&Pairing::cookie(&token)) {
                response.headers_mut().insert(header::SET_COOKIE, cookie);
            }
            response
        }
        Err(Refused::Wrong { left }) => json_response(
            StatusCode::FORBIDDEN,
            json!({ "ok": false, "error": format!("That is not the code. {left} more {} before a wait.", if left == 1 { "try" } else { "tries" }) }),
        ),
        Err(Refused::Wait { seconds }) => {
            log::warn!("too many wrong pairing codes; {} must wait", peer.ip());
            json_response(
                StatusCode::TOO_MANY_REQUESTS,
                json!({ "ok": false, "wait": seconds, "error": format!("Too many wrong codes. Try again in {seconds} seconds.") }),
            )
        }
    }
}

async fn ws_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if !allowed(&headers, &state.access) || !may_control(&headers, peer, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Only this computer is shown the code and the paired devices, and
    // only it may decide whether other devices are let in.
    let local = is_local(&headers, peer);
    let device = if local {
        None
    } else {
        paired_device(&headers, &state.access)
    };
    let pairing = state.access.pairing.clone();
    if let (Some(id), Some(pairing)) = (device, &pairing) {
        pairing.seen(id, peer.ip());
    }
    let here = Here {
        local,
        code: pairing.as_ref().map(|p| p.code().to_string()),
        pairing,
        device,
        lan: state.access.lan.clone(),
    };
    ws.max_message_size(64 * 1024)
        .on_upgrade(move |socket| client(socket, state.shared, here))
}

/// What a connection is allowed to know and do beyond the show itself.
struct Here {
    /// The connection is from this computer.
    local: bool,
    /// The pairing code, shown on this computer only.
    code: Option<String>,
    pairing: Option<Arc<Pairing>>,
    /// The paired device it is, if it is not this computer.
    device: Option<u32>,
    /// Whether other devices are let in: another device's connection
    /// ends when they are shut out.
    lan: watch::Receiver<bool>,
}

/// A QR code of the address another device opens, with the code in the
/// part of the link that never leaves that device, so scanning it pairs
/// the device at once. This computer only, as it holds the code.
async fn remote_qr_handler(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Response {
    if !allowed(&headers, &state.access) || !is_local(&headers, peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(pairing) = &state.access.pairing else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let remote = state.shared.remote.lock().unwrap().clone();
    let address = query.get("address").cloned().unwrap_or_default();
    if !remote.on || !remote.addresses.contains(&address) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let link = format!("http://{address}:{}/#pair={}", remote.port, pairing.code());
    match qrcode::QrCode::new(link.as_bytes()) {
        Ok(code) => {
            let svg = code
                .render::<qrcode::render::svg::Color>()
                .min_dimensions(200, 200)
                .quiet_zone(true)
                .dark_color(qrcode::render::svg::Color("#000000"))
                .light_color(qrcode::render::svg::Color("#ffffff"))
                .build();
            (
                [
                    (header::CONTENT_TYPE, "image/svg+xml"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                svg,
            )
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn static_handler(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    if !allowed(&headers, &state.access) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = uri.path().trim_start_matches('/');
    let (path, file) = match Assets::get(path) {
        Some(file) if !path.is_empty() => (path, file),
        // Anything else gets the page itself.
        _ => match Assets::get("index.html") {
            Some(file) => ("index.html", file),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // Built assets have a hash in their name and never change; the page
    // must always be fetched fresh so an update is picked up.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = file.data.into_owned().into_response();
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            // `blob:` for sound only: the timeline's song is fetched from
            // this server and played from memory.
            "default-src 'self'; connect-src 'self' ws:; style-src 'self' 'unsafe-inline'; \
             img-src 'self' data:; media-src 'self' blob:; frame-ancestors 'none'",
        ),
    );
    response
}

fn hello() -> String {
    let effects: Vec<_> = effects::registry().iter().map(|d| &d.info).collect();
    json!({
        "type": "hello",
        "app": APP_NAME,
        "version": VERSION,
        "build": BUILD,
        "frame_rates": FRAME_RATES,
        // First band and one past the last band of bass, mids and treble.
        "band_groups": ([BASS, MID, TREBLE].map(group_bands)),
        // Edges of the frequency bands in Hz, so the UI can label ranges.
        "band_hz": (0..=BANDS).map(|i| band_edge_hz(i, BAND_MAX_HZ).round()).collect::<Vec<f32>>(),
        "effects": effects,
        "palettes": color::palettes(),
        // The starter scenes there are, and which of them each kind of
        // show gets, so the UI can tell which are missing.
        "looks": LOOKS.iter().map(|l| json!({
            "name": l.name,
            "description": l.description,
            "mood": l.mood,
            // The effect whose moving picture stands for the look: the lowest
            // one that shows strongly, which is its body.
            "effect": l.layers.iter().find(|layer| layer.opacity >= 0.5).or(l.layers.last()).map(|layer| layer.effect),
        })).collect::<Vec<_>>(),
        "bauds": darkrgb_core::layout::BAUDS,
        "packs": darkrgb_core::looks::PACKS.iter().map(|p| json!({
            "name": p.name,
            "description": p.description,
            "looks": p.looks,
        })).collect::<Vec<_>>(),
        "kinds": Kind::ALL.iter().map(|k| json!({
            "id": k,
            "name": k.name(),
            "description": k.description(),
            "looks": k.looks(),
        })).collect::<Vec<_>>(),
    })
    .to_string()
}

fn state_message(shared: &Shared, revision: u64) -> String {
    // While a scene is changed out of sight, the show holds that scene
    // and not what the lights play.
    let blind = shared.live.lock().unwrap().on_air.is_some();
    let show = shared.show.lock().unwrap();
    let (can_undo, can_redo) = shared.history.lock().unwrap().can();
    let current = show.current_scene();
    let base = {
        let mut base = shared.base_scene.lock().unwrap();
        if !blind && current.is_some() {
            *base = current;
        }
        base.filter(|id| show.scenes.iter().any(|s| s.id == *id))
    };
    json!({
        "type": "state",
        "revision": revision,
        "show": &*show,
        // The scene that is playing exactly as it was saved, if any.
        "current_scene": current,
        // The scene that what is playing was last the same as.
        "base_scene": base,
        "can_undo": can_undo,
        "can_redo": can_redo,
    })
    .to_string()
}

fn live_message(shared: &Shared) -> String {
    let mut value = serde_json::to_value(shared.live.lock().unwrap().status()).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut value {
        map.insert("type".into(), "live".into());
        map.insert(
            "player".into(),
            serde_json::to_value(shared.player_status()).unwrap_or(Value::Null),
        );
    }
    value.to_string()
}

fn library_message(shared: &Shared) -> String {
    let mut value = shared.library_status();
    if let Value::Object(map) = &mut value {
        map.insert("type".into(), "library".into());
    }
    value.to_string()
}

fn audio_message(shared: &Shared) -> String {
    let mut value = serde_json::to_value(shared.features()).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut value {
        map.insert("type".into(), "audio".into());
    }
    value.to_string()
}

/// Whether a device seen on the network is this one from the show.
/// Hardware addresses decide when both are known; several devices can
/// share one IP address (simulators do), so the IP is only a fallback.
fn already_added(found: &Discovered, device: &darkrgb_core::Device) -> bool {
    match (&found.mac, &device.mac) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => found.address.split(':').next() == Some(device.address.as_str()),
    }
}

/// Whether other devices may connect, and, for this computer only, the
/// code they need.
fn remote_status(shared: &Shared, here: &Here) -> Value {
    let remote = shared.remote.lock().unwrap().clone();
    let devices = here.local.then(|| shared.pairing.get().map(|p| p.devices())).flatten();
    json!({
        "on": remote.on,
        "wanted": remote.wanted,
        "port": remote.port,
        "addresses": remote.addresses,
        "error": remote.error,
        "local": here.local,
        "code": here.code.as_deref().filter(|_| here.local && *here.lan.borrow()),
        // It can be switched on at all.
        "available": shared.pairing.get().is_some(),
        // The choice is kept for the next start.
        "kept": shared.library.is_some(),
        "devices": devices,
    })
}

fn status_message(shared: &Shared, here: &Here) -> String {
    let discovered: Vec<Value> = {
        let show = shared.show.lock().unwrap();
        shared
            .discovered
            .lock()
            .unwrap()
            .iter()
            .map(|d| {
                let added = show.devices.iter().any(|dev| already_added(d, dev));
                let mut v = serde_json::to_value(d).unwrap_or(Value::Null);
                v["added"] = added.into();
                v
            })
            .collect()
    };
    json!({
        "type": "status",
        "render": &*shared.stats.lock().unwrap(),
        "audio": shared.audio.status(),
        "inputs": &*shared.inputs.lock().unwrap(),
        "networks": &*shared.networks.lock().unwrap(),
        "scan": &*shared.scan.lock().unwrap(),
        "discovered": discovered,
        "notice": &*shared.notice.lock().unwrap(),
        "midi": &*shared.midi.lock().unwrap(),
        "show_file": shared.save_path.lock().unwrap().as_ref().map(|p| p.display().to_string()),
        "remote": remote_status(shared, here),
        // This page can have darkRGB open a window, such as for a light's
        // own page: it is in the desktop app, on this computer.
        "windows": here.local
            && shared.windows.get().is_some()
            && shared.extension_on(crate::extensions::Extension::LightPages),
        // This page is in the desktop app's own window: a link it opens is
        // best opened by the engine, in this computer's browser.
        "desktop": here.local && shared.windows.get().is_some(),
        // Which optional parts of darkRGB are on (Settings, Extensions).
        "extensions": shared.extensions.borrow().to_json(),
        // How an AI assistant is set up, for whoever is at this computer.
        "assistant": (here.local && shared.extension_on(crate::extensions::Extension::Assistants))
            .then(|| shared.assistant_status(shared.remote.lock().unwrap().port)),
        "screen": darkrgb_core::screen::latest().is_some(),
        "update": shared.update_status(),
        "beat_finder": shared.beat_finder_status(),
        "tempo_lookup": shared.tempo_lookup_status(),
    })
    .to_string()
}

/// The answer to a command. `req` is the number the client gave the
/// request, so it can tell its answers apart. It has a name of its own
/// because many commands carry an `id` that means something else: the
/// device or the effect they change.
fn result_message(req: Option<&Value>, outcome: Result<Option<String>, String>) -> Option<String> {
    match (req, outcome) {
        // A command sent without a number only hears back if it failed.
        (None, Ok(None)) => None,
        (req, Ok(note)) => Some(json!({ "type": "result", "req": req, "ok": true, "note": note }).to_string()),
        (req, Err(error)) => Some(json!({ "type": "result", "req": req, "ok": false, "error": error }).to_string()),
    }
}

/// Waits for a change; for ever if there is nothing to watch, or if what
/// is watched can no longer change.
async fn changed<T>(watched: Option<&mut watch::Receiver<T>>) {
    if let Some(rx) = watched
        && rx.changed().await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

async fn client(socket: WebSocket, shared: Arc<Shared>, here: Here) {
    let (mut tx, mut rx) = socket.split();
    if tx.send(Message::Text(hello().into())).await.is_err() {
        return;
    }
    // Another device is counted as connected while this runs, and is cut
    // off when other devices are shut out or it is forgotten.
    let _connected = match (&here.pairing, here.device) {
        (Some(pairing), Some(id)) => Some(pairing.connect(id)),
        _ => None,
    };
    let mut shut_out = (!here.local).then(|| here.lan.clone());
    let mut forgotten = here
        .pairing
        .as_ref()
        .filter(|_| here.device.is_some())
        .map(|p| p.subscribe());

    let mut revision = shared.revision.subscribe();
    revision.mark_changed();
    let mut live = shared.live_rev.subscribe();
    live.mark_changed();
    let mut library = shared.library_rev.subscribe();
    library.mark_changed();
    // Keys this client is holding down, to let go of if it disappears.
    let mut holding: HashSet<u32> = HashSet::new();
    let mut layout = shared.layout.subscribe();
    layout.mark_changed();
    let mut preview = shared.preview.subscribe();

    let mut audio_tick = tokio::time::interval(Duration::from_millis(33));
    audio_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut status_tick = tokio::time::interval(Duration::from_secs(1));
    status_tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    // Results of commands that ran on another thread.
    let (result_tx, mut result_rx) = mpsc::channel::<String>(16);

    loop {
        let outgoing = tokio::select! {
            changed = revision.changed() => {
                if changed.is_err() { break; }
                let rev = *revision.borrow_and_update();
                Some(Message::Text(state_message(&shared, rev).into()))
            }
            changed = live.changed() => {
                if changed.is_err() { break; }
                live.mark_unchanged();
                Some(Message::Text(live_message(&shared).into()))
            }
            changed = library.changed() => {
                if changed.is_err() { break; }
                library.mark_unchanged();
                // Reading the folder touches the disk; keep it off this task.
                let shared = shared.clone();
                match tokio::task::spawn_blocking(move || library_message(&shared)).await {
                    Ok(text) => Some(Message::Text(text.into())),
                    Err(_) => None,
                }
            }
            changed = layout.changed() => {
                if changed.is_err() { break; }
                let bytes = layout.borrow_and_update().clone();
                (!bytes.is_empty()).then(|| Message::Binary(bytes))
            }
            changed = preview.changed() => {
                if changed.is_err() { break; }
                let bytes = preview.borrow_and_update().clone();
                (!bytes.is_empty()).then(|| Message::Binary(bytes))
            }
            _ = audio_tick.tick() => Some(Message::Text(audio_message(&shared).into())),
            _ = status_tick.tick() => Some(Message::Text(status_message(&shared, &here).into())),
            Some(text) = result_rx.recv() => Some(Message::Text(text.into())),
            () = changed(shut_out.as_mut()) => {
                let open = shut_out.as_mut().is_some_and(|lan| *lan.borrow_and_update());
                if !open {
                    let _ = tx.send(Message::Close(None)).await;
                    break;
                }
                None
            }
            () = changed(forgotten.as_mut()) => {
                let paired = here.device.zip(here.pairing.as_ref()).is_some_and(|(id, pairing)| pairing.is_paired(id));
                if !paired {
                    let _ = tx.send(Message::Close(None)).await;
                    break;
                }
                None
            }
            incoming = rx.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    handle(&shared, text.as_str(), &result_tx, &mut holding, here.local).map(|t| Message::Text(t.into()))
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => None,
            },
        };
        if let Some(message) = outgoing
            && tx.send(message).await.is_err()
        {
            break;
        }
    }
    // A key must not stay down because the window that held it closed.
    for binding in holding {
        shared.release(binding);
    }
}

/// Runs one message from a client. Returns a reply to send straight away,
/// if there is one.
fn handle(
    shared: &Arc<Shared>,
    text: &str,
    results: &mpsc::Sender<String>,
    holding: &mut HashSet<u32>,
    local: bool,
) -> Option<String> {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return result_message(None, Err("that message was not valid JSON".into())),
    };
    let id = value.get("req").cloned();
    if value.get("type").and_then(Value::as_str) == Some("dismiss_notice") {
        *shared.notice.lock().unwrap() = None;
        return result_message(id.as_ref(), Ok(None));
    }
    let command: Command = match serde_json::from_value(value) {
        Ok(command) => command,
        Err(e) => return result_message(id.as_ref(), Err(format!("unknown or malformed command: {e}"))),
    };
    if matches!(
        command,
        Command::SetRemote { .. } | Command::ForgetDevice { .. } | Command::ForgetAllDevices
    ) && !local
    {
        let refusal = "whether other devices may connect can only be changed on the computer itself";
        return result_message(id.as_ref(), Err(refusal.into()));
    }
    if matches!(
        command,
        Command::CheckUpdate | Command::InstallUpdate | Command::SetUpdateCheck { .. } | Command::InstallBeatFinder
    ) && !local
    {
        let refusal = "darkRGB can only be updated from the computer it runs on";
        return result_message(id.as_ref(), Err(refusal.into()));
    }
    if matches!(command, Command::LookUpTempo { .. } | Command::SetTempoKey { .. }) && !local {
        let refusal = "tempos can only be looked up from the computer darkRGB runs on";
        return result_message(id.as_ref(), Err(refusal.into()));
    }
    if matches!(command, Command::SetExtension { .. }) && !local {
        let refusal = "extensions can only be switched on the computer darkRGB runs on";
        return result_message(id.as_ref(), Err(refusal.into()));
    }
    if matches!(command, Command::OpenLightPage { .. }) && !local {
        let refusal = "a light's page opens in a window only on the computer darkRGB runs on";
        return result_message(id.as_ref(), Err(refusal.into()));
    }
    if let Command::Trigger { binding, down } = command {
        if down {
            holding.insert(binding);
        } else {
            holding.remove(&binding);
        }
    }
    if matches!(command, Command::AddDevice { .. } | Command::ReadFromDevice { .. }) {
        // Talks to the device over the network; keep it off this task so
        // the preview does not stall while it waits.
        let (shared, results) = (shared.clone(), results.clone());
        tokio::task::spawn_blocking(move || {
            if let Some(reply) = result_message(id.as_ref(), shared.execute(&command)) {
                let _ = results.blocking_send(reply);
            }
        });
        None
    } else {
        result_message(id.as_ref(), shared.execute(&command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(host: Option<&str>, origin: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Some(host) = host {
            h.insert(header::HOST, host.parse().unwrap());
        }
        if let Some(origin) = origin {
            h.insert(header::ORIGIN, origin.parse().unwrap());
        }
        h
    }

    #[test]
    fn host_names_are_extracted() {
        assert_eq!(host_name("127.0.0.1:7420"), "127.0.0.1");
        assert_eq!(host_name("localhost"), "localhost");
        assert_eq!(host_name("LocalHost.:80"), "LocalHost");
        assert_eq!(host_name("[::1]:7420"), "::1");
        assert_eq!(host_name("evil.example:7420"), "evil.example");
    }

    #[test]
    fn the_served_page_and_plain_programs_may_connect() {
        let local = Access::default();
        assert!(allowed(
            &headers(Some("127.0.0.1:7420"), Some("http://127.0.0.1:7420")),
            &local
        ));
        assert!(allowed(
            &headers(Some("localhost:7420"), Some("http://localhost:7420")),
            &local
        ));
        assert!(allowed(&headers(Some("[::1]:7420"), Some("http://[::1]:7420")), &local));
        assert!(allowed(&headers(Some("127.0.0.1:7420"), None), &local));
    }

    #[test]
    fn other_web_pages_may_not_connect() {
        let local = Access::default();
        // A page on another site opening a socket to this machine.
        assert!(!allowed(
            &headers(Some("127.0.0.1:7420"), Some("https://evil.example")),
            &local
        ));
        assert!(!allowed(
            &headers(Some("127.0.0.1:7420"), Some("http://localhost:7420")),
            &local
        ));
        assert!(!allowed(
            &headers(Some("127.0.0.1:7420"), Some("http://127.0.0.1:9999")),
            &local
        ));
        assert!(!allowed(&headers(Some("127.0.0.1:7420"), Some("null")), &local));
        // DNS rebinding: the hostile name resolves here, so the origin matches the host.
        assert!(!allowed(
            &headers(Some("evil.example:7420"), Some("http://evil.example:7420")),
            &local
        ));
        assert!(!allowed(&headers(None, None), &local));
    }

    #[test]
    fn lan_mode_accepts_other_host_names_but_still_checks_origin() {
        let lan = Access::open_to(Arc::new(Pairing::with("048213", None)));
        assert!(allowed(
            &headers(Some("192.168.1.20:7420"), Some("http://192.168.1.20:7420")),
            &lan
        ));
        assert!(!allowed(
            &headers(Some("192.168.1.20:7420"), Some("https://evil.example")),
            &lan
        ));
    }

    #[test]
    fn another_device_needs_the_pairing_cookie_and_this_computer_does_not() {
        let pairing = Arc::new(Pairing::with("048213", None));
        let token = pairing
            .try_code("048213", "192.168.1.77".parse().unwrap(), Instant::now(), "phone")
            .unwrap();
        let (switch, lan) = watch::channel(true);
        let access = Access {
            lan,
            pairing: Some(pairing.clone()),
            ..Access::default()
        };
        let here: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        let phone: SocketAddr = "192.168.1.77:50000".parse().unwrap();
        let with_cookie = |host: &str, cookie: &str| {
            let mut h = headers(Some(host), Some(&format!("http://{host}")));
            h.insert(header::COOKIE, cookie.parse().unwrap());
            h
        };
        let local = headers(Some("127.0.0.1:7420"), Some("http://127.0.0.1:7420"));
        assert!(may_control(&local, here, &access));
        assert!(is_local(&headers(Some("localhost:7420"), None), here));

        let lan_host = headers(Some("192.168.1.20:7420"), Some("http://192.168.1.20:7420"));
        assert!(!may_control(&lan_host, phone, &access), "a phone that has not paired");
        let paired = with_cookie("192.168.1.20:7420", &format!("darkrgb_pair={token}"));
        assert!(may_control(&paired, phone, &access));
        assert!(!may_control(
            &with_cookie("192.168.1.20:7420", "darkrgb_pair=048213"),
            phone,
            &access
        ));
        // A hostile page that points its own name at 127.0.0.1 arrives
        // from this computer's address, but not under this computer's name.
        let rebound = headers(Some("evil.example:7420"), Some("http://evil.example:7420"));
        assert!(
            allowed(&rebound, &access),
            "the host and origin checks alone would let it in"
        );
        assert!(!is_local(&rebound, here));
        assert!(!may_control(&rebound, here, &access));
        // With the network closed this computer is still let in, and a
        // paired device is not, whatever it carries.
        assert!(may_control(&local, here, &Access::default()));
        switch.send_replace(false);
        assert!(!may_control(&paired, phone, &access));
        assert!(may_control(&local, here, &access));
        switch.send_replace(true);
        assert!(may_control(&paired, phone, &access));
    }

    #[test]
    fn only_this_computer_is_told_the_code_or_may_open_the_network() {
        let shared = Shared::new(darkrgb_core::Show::default(), None, None);
        *shared.remote.lock().unwrap() = crate::app::Remote {
            on: true,
            wanted: true,
            port: 7420,
            addresses: vec!["192.168.1.5".into()],
            error: None,
        };
        let pairing = Arc::new(Pairing::with("048213", None));
        let _ = pairing.try_code(
            "048213",
            "192.168.1.77".parse().unwrap(),
            Instant::now(),
            "Android · Chrome",
        );
        let _ = shared.pairing.set(pairing.clone());
        let here = |local: bool| Here {
            local,
            code: Some("048213".to_string()),
            pairing: Some(pairing.clone()),
            device: None,
            lan: watch::channel(true).1,
        };
        let local = remote_status(&shared, &here(true));
        assert_eq!(
            (&local["code"], &local["on"], &local["port"], &local["addresses"][0]),
            (&json!("048213"), &json!(true), &json!(7420), &json!("192.168.1.5"))
        );
        assert_eq!(local["devices"][0]["name"], "Android · Chrome");
        let phone = remote_status(&shared, &here(false));
        assert_eq!(
            (&phone["code"], &phone["local"], &phone["devices"]),
            (&Value::Null, &json!(false), &Value::Null)
        );

        let shared = Arc::new(shared);
        let (results, _rx) = mpsc::channel(4);
        let mut holding = HashSet::new();
        let ask = r#"{"req":1,"type":"set_remote","enabled":true}"#;
        let reply = handle(&shared, ask, &results, &mut holding, false).unwrap();
        assert!(reply.contains("only be changed on the computer itself"), "{reply}");
        for other in [
            r#"{"req":2,"type":"forget_device","id":1}"#,
            r#"{"req":3,"type":"forget_all_devices"}"#,
        ] {
            let reply = handle(&shared, other, &results, &mut holding, false).unwrap();
            assert!(reply.contains("only be changed on the computer itself"), "{reply}");
        }
        assert_eq!(pairing.devices().len(), 1, "nothing was forgotten from a remote");
        // From this computer it applies at once, kept for this run only
        // when there is no library to keep it in.
        let reply = handle(&shared, ask, &results, &mut holding, true).unwrap();
        assert!(reply.contains(r#""ok":true"#), "{reply}");
        assert!(*shared.lan.borrow());
        let off = r#"{"req":4,"type":"set_remote","enabled":false}"#;
        handle(&shared, off, &results, &mut holding, true).unwrap();
        assert!(!*shared.lan.borrow() && !shared.remote.lock().unwrap().on);
    }

    #[test]
    fn the_development_origin_is_allowed_only_when_configured() {
        let dev = Access {
            dev_origin: Some("http://localhost:5173".into()),
            ..Access::default()
        };
        let h = headers(Some("127.0.0.1:7420"), Some("http://localhost:5173"));
        assert!(allowed(&h, &dev));
        assert!(!allowed(&h, &Access::default()));
    }

    #[test]
    fn found_devices_are_matched_by_hardware_address_first() {
        let found = |mac: Option<&str>, address: &str| Discovered {
            key: "k".into(),
            name: "n".into(),
            address: address.into(),
            leds: 1,
            matrix: None,
            version: "v".into(),
            mac: mac.map(str::to_string),
        };
        let device = |mac: Option<&str>, address: &str| darkrgb_core::Device {
            mac: mac.map(str::to_string),
            ..darkrgb_core::Device::wled("d", address, 4048, 1)
        };
        // Two simulators on one IP address are different devices.
        assert!(!already_added(
            &found(Some("aa"), "127.0.0.1:8082"),
            &device(Some("bb"), "127.0.0.1")
        ));
        assert!(
            already_added(&found(Some("AA"), "10.0.0.9"), &device(Some("aa"), "10.0.0.5")),
            "same device, new IP"
        );
        assert!(already_added(&found(None, "10.0.0.5"), &device(Some("aa"), "10.0.0.5")));
        assert!(!already_added(&found(None, "10.0.0.6"), &device(None, "10.0.0.5")));
    }

    #[test]
    fn results_are_only_sent_when_useful() {
        assert_eq!(result_message(None, Ok(None)), None);
        let id = json!(4);
        let ok: Value = serde_json::from_str(&result_message(Some(&id), Ok(None)).unwrap()).unwrap();
        assert_eq!(ok, json!({"type":"result","req":4,"ok":true,"note":null}));
        let err: Value = serde_json::from_str(&result_message(None, Err("no".into())).unwrap()).unwrap();
        assert_eq!(err, json!({"type":"result","req":null,"ok":false,"error":"no"}));
    }

    #[test]
    fn hello_lists_effects_with_their_settings() {
        let hello: Value = serde_json::from_str(&hello()).unwrap();
        assert_eq!(hello["app"], APP_NAME);
        let effects = hello["effects"].as_array().unwrap();
        assert!(effects.len() >= 10);
        let plasma = effects.iter().find(|e| e["id"] == "plasma").unwrap();
        let speed = plasma["params"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "speed")
            .unwrap();
        assert_eq!(speed["kind"], "float");
        assert_eq!(speed["min"], 0.0);
        assert!(
            hello["palettes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["id"] == "rainbow")
        );
    }

    #[test]
    fn only_this_computer_opens_a_lights_page_and_only_the_desktop_app_offers_to() {
        let shared = Shared::new(darkrgb_core::Show::default(), None, None);
        let here = |local: bool| Here {
            local,
            code: None,
            pairing: None,
            device: None,
            lan: watch::channel(false).1,
        };
        let windows =
            |local| serde_json::from_str::<Value>(&status_message(&shared, &here(local))).unwrap()["windows"].clone();
        assert_eq!((windows(true), windows(false)), (json!(false), json!(false)));
        let opener: crate::app::WindowOpener = Arc::new(|_| Ok(()));
        let _ = shared.windows.set(opener);
        assert_eq!((windows(true), windows(false)), (json!(true), json!(false)));

        let (results, _rx) = mpsc::channel(4);
        let mut holding = HashSet::new();
        let ask = r#"{"req":1,"type":"open_light_page","id":1}"#;
        let reply = handle(&shared, ask, &results, &mut holding, false).unwrap();
        assert!(reply.contains("only on the computer darkRGB runs on"), "{reply}");
        let reply = handle(&shared, ask, &results, &mut holding, true).unwrap();
        assert!(reply.contains("not in the show"), "{reply}");
    }

    #[test]
    fn only_this_computer_switches_extensions_and_every_page_is_told_which_are_on() {
        let shared = Shared::new(darkrgb_core::Show::default(), None, None);
        let here = |local: bool| Here {
            local,
            code: None,
            pairing: None,
            device: None,
            lan: watch::channel(false).1,
        };
        let told = |local| {
            serde_json::from_str::<Value>(&status_message(&shared, &here(local))).unwrap()["extensions"].clone()
        };
        assert_eq!(told(false)["midi"], json!(true));

        let (results, _rx) = mpsc::channel(4);
        let mut holding = HashSet::new();
        let ask = r#"{"req":1,"type":"set_extension","extension":"midi","on":false}"#;
        let reply = handle(&shared, ask, &results, &mut holding, false).unwrap();
        assert!(reply.contains("only be switched on the computer"), "{reply}");
        assert_eq!(told(true)["midi"], json!(true));
        let reply = handle(&shared, ask, &results, &mut holding, true).unwrap();
        assert!(reply.contains(r#""ok":true"#), "{reply}");
        assert_eq!(
            (told(true)["midi"].clone(), told(false)["midi"].clone()),
            (json!(false), json!(false))
        );
        // A name it does not know is refused.
        let unknown = r#"{"req":2,"type":"set_extension","extension":"holograms","on":false}"#;
        let reply = handle(&shared, unknown, &results, &mut holding, true).unwrap();
        assert!(reply.contains(r#""ok":false"#), "{reply}");
    }
}
