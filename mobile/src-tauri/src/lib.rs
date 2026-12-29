//! Handy Mobile's core: remembers the paired desktops, keeps a link up to the
//! one the user chose, and passes audio one way and transcripts the other.
//!
//! Only the chosen desktop, never another that happens to be on: what is said
//! here is typed at that desktop's cursor.
//!
//! The link lives here, not in the WebView, because the desktop's
//! certificate is self-signed and pinned by fingerprint, which a WebView's
//! own WebSocket can't do.
//!
//! On Android the app is also a keyboard, which runs without the WebView and
//! keeps a link of its own: see `keyboard.rs`.

use handy_link::client::{self, Desktop, Link, LinkError, LinkSender};
use handy_link::desktops::{self, Desktops};
use handy_link::pairing::PairingPayload;
use handy_link::protocol::{ClientMessage, ErrorCode, OutputMode, ServerMessage, SessionState};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Notify;

#[cfg(target_os = "android")]
mod keyboard;

/// Holds every paired desktop; the name is from when there was one.
const DESKTOP_FILE: &str = "desktop.json";
/// Waits between reconnect attempts; the last one repeats.
const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];
/// How long each address gets when the list of computers is looked over.
const PROBE_WAIT: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum LinkState {
    /// No desktop is paired.
    Unpaired,
    Connecting,
    Connected,
    /// The desktop can't be reached; trying again on its own.
    Offline,
    /// The desktop no longer knows this phone. Pairing again fixes it.
    Rejected,
    /// One of the two apps is too old for the other.
    Incompatible,
}

/// A paired desktop, as the UI lists it.
#[derive(Clone, Debug, Serialize)]
struct Computer {
    id: String,
    name: String,
}

/// Everything the UI shows about the link, sent whole on every change.
#[derive(Clone, Debug, Serialize)]
struct Snapshot {
    /// Every paired desktop, in the order they were paired.
    computers: Vec<Computer>,
    /// The chosen one's id. The rest of this is about it.
    selected: Option<String>,
    link: LinkState,
    desktop_name: Option<String>,
    desktop_version: Option<String>,
    /// Where the desktop sends text unless this phone asks otherwise.
    default_output: Option<OutputMode>,
    session: SessionState,
    /// Whether the desktop lets this phone paste into it. `None` until the
    /// desktop has said, and from one too old to say.
    can_type: Option<bool>,
    /// Why the last connection attempt failed, for the curious.
    detail: Option<String>,
}

fn list(desktops: &Desktops) -> Vec<Computer> {
    desktops
        .iter()
        .map(|d| Computer {
            id: d.desktop_id.clone(),
            name: d.desktop_name.clone(),
        })
        .collect()
}

impl Snapshot {
    /// Before the chosen desktop has said anything.
    fn new(desktops: &Desktops) -> Self {
        let selected = desktops.selected();
        Self {
            computers: list(desktops),
            selected: selected.map(|d| d.desktop_id.clone()),
            link: match selected {
                Some(_) => LinkState::Connecting,
                None => LinkState::Unpaired,
            },
            desktop_name: selected.map(|d| d.desktop_name.clone()),
            desktop_version: None,
            default_output: None,
            session: SessionState::Idle,
            can_type: None,
            detail: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct TranscriptEvent {
    text: String,
    pasted: bool,
}

#[derive(Clone, Debug, Serialize)]
struct ErrorEvent {
    code: ErrorCode,
    message: Option<String>,
    /// The transcript, when only the desktop's paste failed.
    text: Option<String>,
}

struct Inner {
    sender: Option<LinkSender>,
    snapshot: Snapshot,
    /// Counts connection tasks. One for a desktop no longer chosen finds
    /// this moved on, and has nothing more to say.
    generation: u64,
    connection: Option<JoinHandle<()>>,
}

struct Core {
    /// Where the paired desktops are stored. App-private: on Android no
    /// other app can read it. The keyboard and the bubble read the same file
    /// (`HandyKeyboardService.kt` builds this path too).
    path: PathBuf,
    inner: Mutex<Inner>,
    /// Wakes a waiting reconnect: the user asked, or the app came back.
    retry_now: Notify,
}

type Shared = Arc<Core>;

fn lock(core: &Core) -> MutexGuard<'_, Inner> {
    core.inner.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Follows a change of the chosen desktop: drops the link to the last one
/// and connects to the one chosen now.
fn restart(app: &AppHandle, core: &Shared) {
    let desktops = desktops::read(&core.path);
    let snapshot = {
        let mut inner = lock(core);
        inner.generation += 1;
        // Closes the link too, or an attempt at one.
        if let Some(connection) = inner.connection.take() {
            connection.abort();
        }
        inner.sender = None;
        inner.snapshot = Snapshot::new(&desktops);
        if desktops.selected().is_some() {
            let link = Connection {
                app: app.clone(),
                core: Arc::clone(core),
                generation: inner.generation,
            };
            inner.connection = Some(tauri::async_runtime::spawn(link.run()));
        }
        inner.snapshot.clone()
    };
    let _ = app.emit("link-snapshot", snapshot);
}

/// The task that keeps the link to the chosen desktop up.
struct Connection {
    app: AppHandle,
    core: Shared,
    generation: u64,
}

impl Connection {
    /// Changes what the UI sees. False, and nothing happens, once another
    /// desktop was chosen.
    fn publish(&self, change: impl FnOnce(&mut Inner)) -> bool {
        let snapshot = {
            let mut inner = lock(&self.core);
            if inner.generation != self.generation {
                return false;
            }
            change(&mut inner);
            inner.snapshot.clone()
        };
        let _ = self.app.emit("link-snapshot", snapshot);
        true
    }

    async fn run(self) {
        let mut attempt = 0usize;
        loop {
            // Read every time: the keyboard may have found it elsewhere.
            let Some(mut desktop) = desktops::read(&self.core.path).selected().cloned() else {
                return;
            };
            let ours = self.publish(|inner| {
                // Stays "offline" while retrying, so the screen doesn't
                // flicker between two words for the same thing.
                if inner.snapshot.link != LinkState::Offline {
                    inner.snapshot.link = LinkState::Connecting;
                }
            });
            if !ours {
                return;
            }

            match client::connect(&mut desktop, "app").await {
                Ok((info, link)) => {
                    attempt = 0;
                    // It may have been found at a new address, under a new name.
                    let stored = desktops::update(&self.core.path, |desktops| {
                        desktops.refresh(&desktop);
                        list(desktops)
                    });
                    if let Err(e) = &stored {
                        log::error!("Failed to store where the desktop was found: {e}");
                    }
                    let ours = self.publish(|inner| {
                        inner.sender = Some(link.sender());
                        let s = &mut inner.snapshot;
                        if let Ok(computers) = stored {
                            s.computers = computers;
                        }
                        s.link = LinkState::Connected;
                        s.desktop_name = Some(info.name);
                        s.desktop_version = Some(info.version);
                        s.default_output = Some(info.default_output);
                        s.session = SessionState::Idle;
                        s.can_type = info.can_type;
                        s.detail = None;
                    });
                    if !ours {
                        return;
                    }
                    self.pump(link).await;
                    self.publish(|inner| {
                        inner.sender = None;
                        inner.snapshot.link = LinkState::Offline;
                        inner.snapshot.session = SessionState::Idle;
                    });
                }
                Err(LinkError::Refused(ErrorCode::Unauthorized)) => {
                    self.publish(|inner| inner.snapshot.link = LinkState::Rejected);
                    return;
                }
                Err(LinkError::Refused(ErrorCode::UnsupportedProtocol)) => {
                    self.publish(|inner| inner.snapshot.link = LinkState::Incompatible);
                    return;
                }
                Err(e) => {
                    log::info!("Couldn't reach the desktop: {e}");
                    self.publish(|inner| {
                        inner.snapshot.link = LinkState::Offline;
                        inner.snapshot.detail = Some(e.to_string());
                    });
                }
            }

            let delay = RETRY_DELAYS[attempt.min(RETRY_DELAYS.len() - 1)];
            attempt += 1;
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = self.core.retry_now.notified() => attempt = 0,
            }
        }
    }

    /// Passes on what the desktop says until the link drops.
    async fn pump(&self, mut link: Link) {
        while let Some(message) = link.recv().await {
            match message {
                ServerMessage::State { state } => {
                    self.publish(|inner| inner.snapshot.session = state);
                }
                ServerMessage::Final { text, pasted, .. } => {
                    let _ = self
                        .app
                        .emit("transcript", TranscriptEvent { text, pasted });
                }
                ServerMessage::Error {
                    code,
                    message,
                    text,
                } => {
                    let _ = self.app.emit(
                        "link-error",
                        ErrorEvent {
                            code,
                            message,
                            text,
                        },
                    );
                }
                // Changed on the desktop while this phone was connected.
                ServerMessage::Permissions { can_type } => {
                    self.publish(|inner| inner.snapshot.can_type = Some(can_type));
                }
                ServerMessage::Paired { .. }
                | ServerMessage::Ready { .. }
                | ServerMessage::ModelChanged { .. }
                | ServerMessage::Pong => {}
            }
        }
    }
}

fn client_info() -> client::ClientInfo {
    client::ClientInfo {
        device_kind: Some(handy_link::protocol::device_kind::PHONE.to_string()),
        features: Vec::new(),
    }
}

/// Asks a desktop to take this phone off its list, if it can be reached.
fn say_unpaired(mut desktop: Desktop) {
    tauri::async_runtime::spawn(async move {
        match client::unpair(&mut desktop, &client_info()).await {
            Ok(()) => log::info!("Told the desktop this phone is unpaired"),
            Err(e) => log::info!("Couldn't tell the desktop this phone is unpaired: {e}"),
        }
    });
}

fn send(core: &Core, message: ClientMessage) -> Result<(), String> {
    let sender = lock(core).sender.clone().ok_or("not_connected")?;
    sender
        .send(message)
        .map_err(|_| "not_connected".to_string())
}

#[tauri::command]
fn get_snapshot(core: State<'_, Shared>) -> Snapshot {
    lock(&core).snapshot.clone()
}

/// Pairs with the desktop a scanned or pasted code describes, beside those
/// already paired, and chooses it. Errors are codes the UI has words for.
#[tauri::command]
async fn pair(
    app: AppHandle,
    core: State<'_, Shared>,
    code: String,
    device_name: String,
) -> Result<(), String> {
    let payload = PairingPayload::decode(&code).map_err(|e| {
        use handy_link::pairing::PairingPayloadError::*;
        match e {
            NotAPairingCode | Incomplete => "invalid_code",
            UnsupportedVersion => "incompatible",
        }
        .to_string()
    })?;
    let (desktop, _, link) = client::pair_with(&payload, &device_name, &client_info())
        .await
        .map_err(|e| {
            log::warn!("Pairing failed: {e}");
            match e {
                LinkError::Refused(ErrorCode::InvalidToken) => "expired_code",
                LinkError::Refused(ErrorCode::UnsupportedProtocol) => "incompatible",
                LinkError::Refused(ErrorCode::RateLimited) => "rate_limited",
                LinkError::Unreachable(_) => "unreachable",
                LinkError::Handshake(_) => "untrusted",
                LinkError::Refused(_) | LinkError::Closed => "failed",
            }
            .to_string()
        })?;
    // The pairing connection has done its job; the connection task makes
    // its own, the same way every later launch will.
    drop(link);

    let replaced = desktops::update(&core.path, |desktops| desktops.add(desktop)).map_err(|e| {
        log::error!("Failed to store the paired desktop: {e}");
        "failed".to_string()
    })?;
    // Or it would list this phone twice.
    if let Some(old) = replaced {
        say_unpaired(old);
    }
    restart(&app, &core);
    Ok(())
}

/// Forgets a desktop, and asks it to forget this phone. Nothing here can use
/// that pairing any more, whether or not the desktop heard: one that can't be
/// reached now keeps listing the phone until it's removed there.
#[tauri::command]
fn unpair(app: AppHandle, core: State<'_, Shared>, id: String) {
    let forgotten = match desktops::update(&core.path, |desktops| desktops.remove(&id)) {
        Ok(forgotten) => forgotten,
        Err(e) => {
            log::error!("Failed to store that a desktop was unpaired: {e}");
            return;
        }
    };
    let Some(desktop) = forgotten else { return };
    let snapshot = {
        let mut inner = lock(&core);
        inner.snapshot.computers.retain(|c| c.id != id);
        inner.snapshot.clone()
    };
    if snapshot.selected.as_deref() == Some(id.as_str()) {
        restart(&app, &core);
    } else {
        // The link in use is to another one, and stays up.
        let _ = app.emit("link-snapshot", snapshot);
    }
    say_unpaired(desktop);
}

/// Chooses which paired desktop to dictate to.
#[tauri::command]
fn select_computer(app: AppHandle, core: State<'_, Shared>, id: String) {
    if lock(&core).snapshot.selected.as_ref() == Some(&id) {
        return;
    }
    match desktops::update(&core.path, |desktops| desktops.select(&id)) {
        Ok(true) => restart(&app, &core),
        Ok(false) => {}
        Err(e) => log::error!("Failed to store the chosen desktop: {e}"),
    }
}

/// Which of the desktops not in use would answer, by id, so the list can say
/// so before one is chosen. The link says it for the one in use.
#[tauri::command]
async fn check_computers(core: State<'_, Shared>) -> Result<HashMap<String, bool>, String> {
    let desktops = desktops::read(&core.path);
    let chosen = desktops.selected();
    let checks: Vec<_> = desktops
        .iter()
        .filter(|d| Some(*d) != chosen)
        .cloned()
        .map(|desktop| {
            tauri::async_runtime::spawn(async move {
                let found = client::answers(&desktop, PROBE_WAIT).await;
                (desktop.desktop_id, found)
            })
        })
        .collect();
    let mut found = HashMap::new();
    for check in checks {
        if let Ok((id, answered)) = check.await {
            found.insert(id, answered);
        }
    }
    Ok(found)
}

/// Tries to reach the desktop now instead of at the next retry.
#[tauri::command]
fn reconnect(core: State<'_, Shared>) {
    core.retry_now.notify_waiters();
}

#[tauri::command]
fn start_recording(
    core: State<'_, Shared>,
    output: Option<OutputMode>,
    post_process: Option<bool>,
) -> Result<(), String> {
    send(
        &core,
        ClientMessage::Start {
            output,
            post_process,
            options: None,
        },
    )
}

#[tauri::command]
fn stop_recording(core: State<'_, Shared>) -> Result<(), String> {
    send(&core, ClientMessage::Stop)
}

#[tauri::command]
fn cancel_recording(core: State<'_, Shared>) -> Result<(), String> {
    send(&core, ClientMessage::Cancel)
}

/// One frame of 16 kHz mono 16-bit PCM, as the raw body of the call.
#[tauri::command]
fn send_audio(core: State<'_, Shared>, request: Request<'_>) -> Result<(), String> {
    let pcm = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        // Where the WebView can't send bytes, they arrive as a JSON array.
        InvokeBody::Json(value) => {
            serde_json::from_value::<Vec<u8>>(value.clone()).map_err(|_| "bad_audio".to_string())?
        }
    };
    let sender = lock(&core).sender.clone().ok_or("not_connected")?;
    sender
        .send_audio(pcm)
        .map_err(|_| "not_connected".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // The scanner only exists on phones; on a desktop (handy for working on
    // the UI) the code is typed in instead.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|app| {
            let core: Shared = Arc::new(Core {
                path: app.path().app_data_dir()?.join(DESKTOP_FILE),
                inner: Mutex::new(Inner {
                    sender: None,
                    snapshot: Snapshot::new(&Desktops::default()),
                    generation: 0,
                    connection: None,
                }),
                retry_now: Notify::new(),
            });
            app.manage(Arc::clone(&core));
            restart(app.handle(), &core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            pair,
            unpair,
            select_computer,
            check_computers,
            reconnect,
            start_recording,
            stop_recording,
            cancel_recording,
            send_audio,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Handy Mobile");
}
