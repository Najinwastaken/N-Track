//! Spotify window-title fallback provider.
//!
//! Some Spotify installs never register an SMTC session, but the desktop app
//! always mirrors the current track in its main window title: "Artist - Track"
//! while playing, and just "Spotify" / "Spotify Free" / "Spotify Premium"
//! when idle or paused. This provider is used only when no Spotify SMTC
//! session exists.

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, TRUE};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
};

pub const SPOTIFY_AUMID: &str = "spotify::window";

#[derive(Clone, PartialEq)]
pub enum Spotify {
    NotRunning,
    /// Running, but nothing playing (paused or idle).
    Idle,
    Playing {
        artist: String,
        title: String,
    },
}

struct EnumCtx {
    titles: Vec<String>,
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);

    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return TRUE;
    }
    let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return TRUE;
    };
    let mut path_buf = [0u16; 512];
    let mut len = path_buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        hproc,
        PROCESS_NAME_WIN32,
        PWSTR(path_buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(hproc);
    if !ok {
        return TRUE;
    }
    let path = String::from_utf16_lossy(&path_buf[..len as usize]).to_lowercase();
    if !path.ends_with("\\spotify.exe") {
        return TRUE;
    }

    let mut title_buf = [0u16; 512];
    let n = GetWindowTextW(hwnd, &mut title_buf);
    if n > 0 {
        let title = String::from_utf16_lossy(&title_buf[..n as usize]);
        // Skip system helper windows living in the same process.
        if !title.starts_with("GDI+")
            && !title.contains("MSCTFIME")
            && !title.contains("Default IME")
            && !title.contains("DDE Server")
        {
            ctx.titles.push(title);
        }
    }
    TRUE
}

pub fn probe() -> Spotify {
    let mut ctx = EnumCtx { titles: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut EnumCtx as isize));
    }
    if ctx.titles.is_empty() {
        return Spotify::NotRunning;
    }
    // Prefer a title that looks like a track over an idle app title.
    for t in &ctx.titles {
        let idle =
            t == "Spotify" || t.starts_with("Spotify Free") || t.starts_with("Spotify Premium");
        if !idle {
            if let Some((artist, title)) = t.split_once(" - ") {
                return Spotify::Playing {
                    artist: artist.trim().to_string(),
                    title: title.trim().to_string(),
                };
            }
        }
    }
    Spotify::Idle
}

pub fn is_running() -> bool {
    !matches!(probe(), Spotify::NotRunning)
}

/// Cheap change signature for the polling tick.
pub fn signature() -> String {
    match probe() {
        Spotify::NotRunning => "-".to_string(),
        Spotify::Idle => "idle".to_string(),
        Spotify::Playing { artist, title } => format!("p:{artist}\u{1}{title}"),
    }
}
