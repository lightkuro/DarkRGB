//! Listening on this computer's local-network addresses while other
//! devices are let in (Settings, "Other devices").
//!
//! The window always talks to darkRGB on 127.0.0.1, which only this
//! computer can reach, and that listener is never touched. While the
//! switch is on, one more listener is opened on each of this computer's
//! local-network addresses (private and link-local ranges only) and its
//! Tailscale address, if it is on Tailscale, on the same port, serving the
//! same thing. Addresses that come and go, as when
//! the WiFi changes, are followed. Switched off, those listeners close and
//! other devices' open connections end (see `server::client`).
//!
//! Each address is bound by itself rather than 0.0.0.0, because 0.0.0.0
//! cannot share a port with 127.0.0.1, and it keeps darkRGB off any
//! address that faces the internet.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;

use crate::app::Shared;
use crate::server::{self, Access};

/// How often the computer's addresses are looked at again while on.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

/// Runs for as long as the engine does. `fixed`, if given, replaces this
/// computer's own addresses: for tests.
pub(crate) async fn run(shared: Arc<Shared>, access: Access, port: u16, fixed: Option<Vec<Ipv4Addr>>) {
    let mut lan = shared.lan.subscribe();
    // Tailscale being switched on or off (Settings, Extensions) is acted on at once.
    let mut extensions = shared.extensions.subscribe();
    let mut open: BTreeMap<Ipv4Addr, oneshot::Sender<()>> = BTreeMap::new();
    // The last failure for each address, so the log says it once.
    let mut reported: HashMap<Ipv4Addr, String> = HashMap::new();
    loop {
        let on = *lan.borrow_and_update();
        let wanted: BTreeSet<Ipv4Addr> = if !on {
            BTreeSet::new()
        } else if let Some(fixed) = &fixed {
            fixed.iter().copied().collect()
        } else {
            let tailscale = shared.extension_on(crate::extensions::Extension::Tailscale);
            tokio::task::spawn_blocking(move || darkrgb_output::scan::local_addresses(tailscale))
                .await
                .unwrap_or_default()
                .into_iter()
                .collect()
        };

        let gone: Vec<Ipv4Addr> = open.keys().filter(|ip| !wanted.contains(ip)).copied().collect();
        for ip in gone {
            if let Some(stop) = open.remove(&ip) {
                let _ = stop.send(());
                log::info!("other devices can no longer open darkRGB at {ip}:{port}");
            }
        }

        let mut errors = Vec::new();
        let new: Vec<Ipv4Addr> = wanted.iter().filter(|ip| !open.contains_key(ip)).copied().collect();
        for ip in &new {
            match tokio::net::TcpListener::bind((*ip, port)).await {
                Ok(listener) => {
                    let (stop, stopped) = oneshot::channel::<()>();
                    let service = server::service(shared.clone(), access.clone());
                    tokio::spawn(async move {
                        let served = axum::serve(listener, service)
                            .with_graceful_shutdown(async move {
                                let _ = stopped.await;
                            })
                            .await;
                        if let Err(e) = served {
                            log::warn!("the server for other devices stopped: {e}");
                        }
                    });
                    open.insert(*ip, stop);
                    reported.remove(ip);
                    log::info!("other devices can open darkRGB at http://{ip}:{port}");
                }
                Err(e) => {
                    let message = format!("could not listen on {ip}:{port} ({e})");
                    if reported.get(ip) != Some(&message) {
                        log::warn!("{message}");
                        reported.insert(*ip, message.clone());
                    }
                    errors.push(message);
                }
            }
        }
        if !on {
            reported.clear();
        }

        {
            let mut remote = shared.remote.lock().unwrap();
            remote.addresses = open.keys().map(Ipv4Addr::to_string).collect();
            remote.error = if !on {
                None
            } else if !errors.is_empty() {
                Some(errors.join("; "))
            } else if open.is_empty() {
                Some("this computer is not on a local network".into())
            } else {
                None
            };
        }

        let wait = if on { LOOK_AGAIN } else { Duration::from_secs(3600) };
        tokio::select! {
            changed = lan.changed() => if changed.is_err() { break },
            changed = extensions.changed() => if changed.is_err() { break },
            _ = tokio::time::sleep(wait) => {}
        }
    }
    for (_, stop) in open {
        let _ = stop.send(());
    }
}
