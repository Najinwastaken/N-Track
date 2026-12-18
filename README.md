# N-Track

English | [Русский](README.ru.md)

N-Track is a compact now-playing widget for Windows, built with Rust and Tauri. It displays the current track, media source, playback status, and available cover art, and can export the track information for streaming tools such as OBS.

## Features

- Shows the current track title, artist, and album cover when provided by the media source.
- Detects applications that support Windows System Media Transport Controls (SMTC), including compatible music players and browsers.
- Supports older AIMP versions through the AIMP Remote API.
- Provides a window-title fallback for Spotify installations without an SMTC session.
- Automatically selects an active source or lets you pin a specific one.
- Copies the current track as `Artist — Title`.
- Writes the current track to `current_track.txt` next to the executable.
- Runs as a small, frameless desktop widget without a frontend build step.
- Provides English, Russian, and Ukrainian interface languages with a title-bar language selector.

N-Track only reads media information. It does not control playback, store listening history, or require music-service accounts.

## Requirements

### Running the application

- Windows 10 or Windows 11.
- Microsoft Edge WebView2 Runtime, which is included with most modern Windows installations.
- A media source supported by Windows SMTC, AIMP, or the Spotify desktop fallback.

### Building from source

- A stable Rust toolchain with Cargo.
- Microsoft C++ Build Tools with the Windows SDK.
- Microsoft Edge WebView2 Runtime.

Node.js, npm, and the Tauri CLI are not required for this project.

## Run from source

Clone the repository and start the application with Cargo:

```bash
git clone https://github.com/Najinwastaken/N-Track.git
cd N-Track
cargo run --manifest-path src-tauri/Cargo.toml
```

The interface consists of static HTML, CSS, and JavaScript, so no separate frontend installation or compilation is needed.

## Build a release executable

```bash
cargo build --release --manifest-path src-tauri/Cargo.toml
```

The executable is created at:

```text
src-tauri/target/release/n-track.exe
```

You can copy it to any convenient folder and run it there. The application writes `current_track.txt` beside the executable, so the folder must be writable.

## Controls

- **Language selector** — switches between English, Russian, and Ukrainian. The selected language is remembered between launches.
- **Source picker** — displays available media sessions and lets you pin a source. If the selected source disappears, N-Track returns to automatic selection.
- **STOP / START** — pauses or resumes monitoring and text-file updates. It does not pause the media player.
- **COPY** — copies the current track to the clipboard.

The interface is available in English, Russian, and Ukrainian.

## Using with OBS

1. Build and run N-Track.
2. Locate `current_track.txt` in the same folder as the executable.
3. In OBS, add a **Text (GDI+)** source.
4. Enable **Read from file** and select `current_track.txt`.

When a track is available, the file contains:

```text
Artist — Title
```

If no track is available or monitoring is stopped, it contains:

```text
Unable to get currently playing track
```

## Media source notes

- **SMTC sources** provide the most complete metadata and may include cover art.
- **AIMP 2/3 and older AIMP versions** are read through the `AIMP2_RemoteInfo` shared-memory interface. Newer AIMP versions can be detected through SMTC.
- **Spotify fallback** parses the desktop window title only when no Spotify SMTC session is available. It does not provide cover art and may be less precise than SMTC.

## Project structure

```text
N-Track/
├── src-tauri/
│   ├── capabilities/
│   │   └── default.json       # Window permissions
│   ├── icons/
│   │   └── icon.ico           # Application icon
│   ├── src/
│   │   ├── aimp.rs            # AIMP Remote API provider
│   │   ├── main.rs            # Tauri commands and application startup
│   │   ├── smtc.rs            # Media sessions, events, and text-file output
│   │   └── spotify.rs         # Spotify window-title fallback
│   ├── build.rs
│   ├── Cargo.lock
│   ├── Cargo.toml
│   └── tauri.conf.json
├── ui/
│   ├── app.js                 # Interface state and Tauri events
│   ├── index.html             # Application layout
│   └── styles.css             # Widget styles
├── README.md
└── README.ru.md
```

## Development checks

```bash
cargo fmt --check --manifest-path src-tauri/Cargo.toml
cargo clippy --release --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo build --release --manifest-path src-tauri/Cargo.toml
node --check ui/app.js
```

## Privacy

N-Track reads media metadata locally through Windows APIs. It does not require account credentials, API keys, or analytics services.
