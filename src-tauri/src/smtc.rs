use std::sync::{mpsc, Mutex};
use std::time::Duration;

use base64::Engine;
use serde::Serialize;
use tauri::Emitter;
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use crate::aimp;
use crate::spotify;
use crate::Msg;

#[derive(Serialize, Clone, Default)]
pub struct SessionInfo {
    pub aumid: String,
    pub name: String,
    pub status: String,
}

#[derive(Serialize, Clone, Default)]
struct TrackPayload {
    has_track: bool,
    title: String,
    artist: String,
    album: String,
    source_name: String,
    aumid: String,
    status: String,
    thumbnail: Option<String>,
}

fn friendly_name(aumid: &str) -> String {
    if aumid == aimp::AIMP_AUMID {
        return "AIMP".to_string();
    }
    if aumid == spotify::SPOTIFY_AUMID {
        return "Spotify".to_string();
    }
    let a = aumid.to_lowercase();
    let known: &[(&[&str], &str)] = &[
        (&["spotify"], "Spotify"),
        (&["aimp"], "AIMP"),
        (&["yandex", "music"], "Яндекс Музыка"),
        (&["zunemusic"], "Media Player"),
        (&["applemusic"], "Apple Music"),
        (&["itunes"], "iTunes"),
        (&["foobar"], "foobar2000"),
        (&["vlc"], "VLC"),
        (&["winamp"], "Winamp"),
        (&["deezer"], "Deezer"),
        (&["tidal"], "TIDAL"),
        (&["telegram"], "Telegram"),
        (&["msedge"], "Microsoft Edge"),
        (&["operagx"], "Opera GX"),
        (&["opera"], "Opera"),
        (&["chrome"], "Google Chrome"),
        (&["firefox"], "Firefox"),
        (&["mozilla"], "Firefox"),
        (&["yandexbrowser"], "Яндекс Браузер"),
        (&["yandex"], "Яндекс Браузер"),
        (&["vivaldi"], "Vivaldi"),
        (&["brave"], "Brave"),
    ];
    for (needles, name) in known {
        if needles.iter().all(|n| a.contains(n)) {
            return (*name).to_string();
        }
    }
    // Fallback: strip path and .exe if present
    let tail = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid);
    tail.trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_string()
}

fn status_str(s: PlaybackStatus) -> &'static str {
    match s {
        PlaybackStatus::Playing => "playing",
        PlaybackStatus::Paused => "paused",
        PlaybackStatus::Stopped => "stopped",
        PlaybackStatus::Changing => "changing",
        PlaybackStatus::Opened => "opened",
        _ => "closed",
    }
}

fn session_status(session: &Session) -> String {
    session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .map(status_str)
        .unwrap_or("closed")
        .to_string()
}

fn is_playing(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .map(|st| st == PlaybackStatus::Playing)
        .unwrap_or(false)
}

fn get_thumbnail(session: &Session) -> Option<String> {
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 4_000_000 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.get().ok()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf).ok()?;
    let mime = stream
        .ContentType()
        .map(|c| c.to_string())
        .ok()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "image/jpeg".to_string());
    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
    Some(format!("data:{mime};base64,{b64}"))
}

fn collect_sessions(manager: &Manager) -> Vec<(String, Session)> {
    let mut out = Vec::new();
    if let Ok(sessions) = manager.GetSessions() {
        for s in sessions.into_iter() {
            let aumid = s
                .SourceAppUserModelId()
                .map(|h| h.to_string())
                .unwrap_or_default();
            out.push((aumid, s));
        }
    }
    out
}

fn session_infos(manager: &Manager) -> Vec<SessionInfo> {
    let mut infos: Vec<SessionInfo> = collect_sessions(manager)
        .into_iter()
        .map(|(aumid, s)| SessionInfo {
            name: friendly_name(&aumid),
            status: session_status(&s),
            aumid,
        })
        .collect();

    if aimp::is_running() {
        let status = aimp::get_track()
            .map(|t| t.status_str().to_string())
            .unwrap_or_else(|| "stopped".to_string());
        infos.push(SessionInfo {
            aumid: aimp::AIMP_AUMID.to_string(),
            name: "AIMP".to_string(),
            status,
        });
    }

    // Spotify fallback — only when SMTC has no Spotify session of its own.
    let has_smtc_spotify = infos
        .iter()
        .any(|i| i.aumid.to_lowercase().contains("spotify"));
    if !has_smtc_spotify {
        match spotify::probe() {
            spotify::Spotify::Playing { .. } => infos.push(SessionInfo {
                aumid: spotify::SPOTIFY_AUMID.to_string(),
                name: "Spotify".to_string(),
                status: "playing".to_string(),
            }),
            spotify::Spotify::Idle => infos.push(SessionInfo {
                aumid: spotify::SPOTIFY_AUMID.to_string(),
                name: "Spotify".to_string(),
                status: "paused".to_string(),
            }),
            spotify::Spotify::NotRunning => {}
        }
    }
    infos
}

fn aimp_payload(track: aimp::AimpTrack) -> TrackPayload {
    TrackPayload {
        has_track: !track.title.is_empty() || !track.artist.is_empty(),
        status: track.status_str().to_string(),
        title: track.title,
        artist: track.artist,
        album: track.album,
        source_name: "AIMP".to_string(),
        aumid: aimp::AIMP_AUMID.to_string(),
        thumbnail: None,
    }
}

fn spotify_payload(sp: spotify::Spotify) -> TrackPayload {
    match sp {
        spotify::Spotify::Playing { artist, title } => TrackPayload {
            has_track: true,
            status: "playing".to_string(),
            title,
            artist,
            album: String::new(),
            source_name: "Spotify".to_string(),
            aumid: spotify::SPOTIFY_AUMID.to_string(),
            thumbnail: None,
        },
        spotify::Spotify::Idle => TrackPayload {
            has_track: false,
            status: "paused".to_string(),
            source_name: "Spotify".to_string(),
            aumid: spotify::SPOTIFY_AUMID.to_string(),
            ..Default::default()
        },
        spotify::Spotify::NotRunning => TrackPayload::default(),
    }
}

fn smtc_payload(session: &Session) -> TrackPayload {
    let aumid = session
        .SourceAppUserModelId()
        .map(|h| h.to_string())
        .unwrap_or_default();
    let (title, artist, album) = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok())
        .map(|p| {
            (
                p.Title().map(|h| h.to_string()).unwrap_or_default(),
                p.Artist().map(|h| h.to_string()).unwrap_or_default(),
                p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
            )
        })
        .unwrap_or_default();

    TrackPayload {
        has_track: !title.is_empty() || !artist.is_empty(),
        thumbnail: get_thumbnail(session),
        source_name: friendly_name(&aumid),
        status: session_status(session),
        aumid,
        title,
        artist,
        album,
    }
}

fn auto_payload(manager: &Manager) -> TrackPayload {
    // Priority: playing SMTC current > any playing SMTC > playing AIMP >
    // playing Spotify (fallback) > SMTC current > any SMTC > AIMP > Spotify.
    let sessions = collect_sessions(manager);
    let current = manager.GetCurrentSession().ok();

    if let Some(c) = current.as_ref() {
        if is_playing(c) {
            return smtc_payload(c);
        }
    }
    if let Some((_, s)) = sessions.iter().find(|(_, s)| is_playing(s)) {
        return smtc_payload(s);
    }
    let aimp_track = aimp::get_track();
    if let Some(t) = aimp_track.as_ref() {
        if t.state == 2 {
            return aimp_payload(t.clone());
        }
    }
    let sp = spotify::probe();
    if matches!(sp, spotify::Spotify::Playing { .. }) {
        return spotify_payload(sp);
    }
    if let Some(c) = current.as_ref() {
        return smtc_payload(c);
    }
    if let Some((_, s)) = sessions.first() {
        return smtc_payload(s);
    }
    if let Some(t) = aimp_track {
        return aimp_payload(t);
    }
    if !matches!(sp, spotify::Spotify::NotRunning) {
        return spotify_payload(sp);
    }
    TrackPayload::default()
}

fn build_payload(manager: &Manager, pinned: &Option<String>) -> TrackPayload {
    if let Some(pin) = pinned {
        if pin == aimp::AIMP_AUMID {
            if let Some(t) = aimp::get_track() {
                return aimp_payload(t);
            }
        } else if pin == spotify::SPOTIFY_AUMID {
            let sp = spotify::probe();
            if !matches!(sp, spotify::Spotify::NotRunning) {
                return spotify_payload(sp);
            }
        } else if let Some((_, s)) = collect_sessions(manager).iter().find(|(a, _)| a == pin) {
            return smtc_payload(s);
        }
        // Pinned source vanished — fall back to auto (worker clears the pin).
    }
    auto_payload(manager)
}

fn track_file_line(p: &TrackPayload) -> String {
    if p.has_track {
        if p.artist.is_empty() {
            p.title.clone()
        } else {
            format!("{} — {}", p.artist, p.title)
        }
    } else {
        "Unable to get currently playing track".to_string()
    }
}

/// Mirror the current track into current_track.txt next to the executable
/// (e.g. for OBS text sources).
fn write_track_file(line: &str) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = std::fs::write(dir.join("current_track.txt"), line);
        }
    }
}

/// Re-register per-session change handlers so that track changes inside an
/// already-open player (same session) also trigger a refresh.
fn resubscribe_sessions(
    manager: &Manager,
    tx: &mpsc::Sender<Msg>,
    subs: &mut Vec<(Session, EventRegistrationToken, EventRegistrationToken)>,
) {
    for (session, t_props, t_play) in subs.drain(..) {
        let _ = session.RemoveMediaPropertiesChanged(t_props);
        let _ = session.RemovePlaybackInfoChanged(t_play);
    }
    for (_, session) in collect_sessions(manager) {
        let tx1 = Mutex::new(tx.clone());
        let tx2 = Mutex::new(tx.clone());
        let props_token = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx1.lock().unwrap().send(Msg::Refresh);
            Ok(())
        }));
        let play_token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = tx2.lock().unwrap().send(Msg::Refresh);
            Ok(())
        }));
        if let (Ok(tp), Ok(tl)) = (props_token, play_token) {
            subs.push((session, tp, tl));
        }
    }
}

/// Combined change signature for sources that have no push events
/// (old AIMP + the Spotify window-title fallback).
fn poll_signature() -> String {
    let aimp_part = match aimp::get_track() {
        Some(t) => format!("{}:{}\u{1}{}", t.state, t.artist, t.title),
        None => format!("run:{}", aimp::is_running()),
    };
    format!("{aimp_part}\u{2}{}", spotify::signature())
}

pub fn worker(app: tauri::AppHandle, rx: mpsc::Receiver<Msg>, tx: mpsc::Sender<Msg>) {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }

    let manager = match Manager::RequestAsync().and_then(|op| op.get()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("SMTC unavailable: {e}");
            return;
        }
    };

    // Manager-level events: sessions appear/disappear, active session switches.
    let tx_a = Mutex::new(tx.clone());
    let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx_a.lock().unwrap().send(Msg::Refresh);
        Ok(())
    }));
    let tx_b = Mutex::new(tx.clone());
    let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx_b.lock().unwrap().send(Msg::Refresh);
        Ok(())
    }));

    let mut pinned: Option<String> = None;
    let mut running = true;
    let mut subs: Vec<(Session, EventRegistrationToken, EventRegistrationToken)> = Vec::new();
    let mut last_poll = String::new();
    let mut last_txt = String::new();

    macro_rules! refresh {
        () => {{
            // Drop the pin if its source disappeared — auto-pick takes over.
            if let Some(pin) = pinned.clone() {
                let valid = if pin == aimp::AIMP_AUMID {
                    aimp::is_running()
                } else if pin == spotify::SPOTIFY_AUMID {
                    spotify::is_running()
                } else {
                    collect_sessions(&manager).iter().any(|(a, _)| *a == pin)
                };
                if !valid {
                    pinned = None;
                }
            }
            resubscribe_sessions(&manager, &tx, &mut subs);
            let payload = build_payload(&manager, &pinned);
            let line = if running {
                track_file_line(&payload)
            } else {
                "Unable to get currently playing track".to_string()
            };
            if line != last_txt {
                write_track_file(&line);
                last_txt = line;
            }
            let _ = app.emit("track-update", payload);
            let _ = app.emit("sessions-update", session_infos(&manager));
        }};
    }

    refresh!();

    loop {
        let mut needs_refresh = false;
        match rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(msg) => {
                let mut handle = |msg: Msg, needs_refresh: &mut bool| match msg {
                    Msg::Refresh => *needs_refresh = true,
                    Msg::SetSource(src) => {
                        pinned = src;
                        *needs_refresh = true;
                    }
                    Msg::SetRunning(r) => {
                        running = r;
                        *needs_refresh = true;
                    }
                    Msg::ListSessions(reply) => {
                        let _ = reply.send(session_infos(&manager));
                    }
                };
                handle(msg, &mut needs_refresh);
                // Debounce bursts of events (track change fires several at once).
                std::thread::sleep(Duration::from_millis(120));
                while let Ok(extra) = rx.try_recv() {
                    handle(extra, &mut needs_refresh);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // SMTC is fully event-driven; this once-a-second tick only
                // polls sources without push notifications (AIMP, Spotify
                // window-title fallback).
                let sig = poll_signature();
                if sig != last_poll {
                    last_poll = sig;
                    needs_refresh = true;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if needs_refresh {
            refresh!();
        }
    }
}
