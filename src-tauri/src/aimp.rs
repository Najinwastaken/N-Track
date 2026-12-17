//! AIMP 2/3 Remote API provider.
//!
//! Old AIMP versions (pre-4.60) do not register in Windows SMTC, but they
//! expose the current track through a shared memory-mapped file named
//! `AIMP2_RemoteInfo` and answer state queries via window messages sent to
//! the window of the same class.

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageW};

pub const AIMP_AUMID: &str = "aimp3::remote";

const MAP_SIZE: usize = 2048;
const HEADER_SIZE: usize = 88;
const WM_AIMP_PROPERTY: u32 = 0x400 + 0x77; // WM_USER + 0x77
const PROP_PLAYER_STATE_GET: usize = 0x40; // AIMP_RA_PROPERTY_PLAYER_STATE | GET

#[derive(Clone, Default, PartialEq)]
pub struct AimpTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 0 = stopped, 1 = paused, 2 = playing
    pub state: isize,
}

impl AimpTrack {
    pub fn status_str(&self) -> &'static str {
        match self.state {
            2 => "playing",
            1 => "paused",
            _ => "stopped",
        }
    }
}

fn find_window() -> Option<HWND> {
    unsafe { FindWindowW(w!("AIMP2_RemoteInfo"), None).ok() }
}

pub fn is_running() -> bool {
    find_window().is_some()
}

fn u32_at(b: &[u8], off: usize) -> usize {
    u32::from_le_bytes(b[off..off + 4].try_into().unwrap()) as usize
}

fn wide_str(b: &[u8], off: usize, chars: usize) -> Option<String> {
    let end = off + chars * 2;
    if end > b.len() {
        return None;
    }
    let utf16: Vec<u16> = b[off..end]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(String::from_utf16_lossy(&utf16))
}

fn read_map() -> Option<Vec<u8>> {
    unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ.0, false, w!("AIMP2_RemoteInfo")).ok()?;
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, MAP_SIZE);
        if view.Value.is_null() {
            let _ = CloseHandle(handle);
            return None;
        }
        let bytes = std::slice::from_raw_parts(view.Value as *const u8, MAP_SIZE).to_vec();
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
        Some(bytes)
    }
}

/// Current AIMP track, or None when AIMP is not running / nothing is loaded.
pub fn get_track() -> Option<AimpTrack> {
    let hwnd = find_window()?;
    let b = read_map()?;

    // TAIMPRemoteFileInfo (packed): lengths are in WideChars, strings follow
    // the header in order: Album, Artist, Date, FileName, Genre, Title.
    let album_len = u32_at(&b, 40);
    let artist_len = u32_at(&b, 44);
    let date_len = u32_at(&b, 48);
    let file_len = u32_at(&b, 52);
    let genre_len = u32_at(&b, 56);
    let title_len = u32_at(&b, 60);

    let mut off = HEADER_SIZE;
    let album = wide_str(&b, off, album_len)?;
    off += album_len * 2;
    let artist = wide_str(&b, off, artist_len)?;
    off += artist_len * 2;
    off += date_len * 2; // date — skip
    let file_name = wide_str(&b, off, file_len)?;
    off += file_len * 2;
    off += genre_len * 2; // genre — skip
    let mut title = wide_str(&b, off, title_len)?;

    // Radio streams / untagged files may have no title — fall back to filename.
    if title.trim().is_empty() {
        title = file_name
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .rsplit_once('.')
            .map(|(stem, _)| stem.to_string())
            .unwrap_or(file_name.clone());
    }
    if title.trim().is_empty() && artist.trim().is_empty() {
        return None;
    }

    let state = unsafe {
        SendMessageW(
            hwnd,
            WM_AIMP_PROPERTY,
            WPARAM(PROP_PLAYER_STATE_GET),
            LPARAM(0),
        )
        .0
    };

    Some(AimpTrack {
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: album.trim().to_string(),
        state,
    })
}
