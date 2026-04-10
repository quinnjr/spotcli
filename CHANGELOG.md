# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-04-10

Initial release.

### Added

- **Playlist playback** — `spotcli play <url>` scrapes a public Spotify playlist, resolves tracks on YouTube via yt-dlp, and plays audio through mpv.
- **Daemon architecture** — The player runs as a background process controlled via Unix socket (Linux/macOS) or named pipe (Windows).
- **Control commands** — `pause`, `next`, `prev`, `stop` to control the running player from any terminal.
- **Status and queue** — `spotcli status` and `spotcli queue` display current playback info. Both support `--json` for machine-readable output.
- **Shuffle** — `--shuffle` randomizes the track order using Fisher-Yates.
- **Random start track** — `--start-track random` begins at a random position in the playlist, or `--start-track N` for a specific track.
- **Random start time** — `--start-time` seeks to a random position within each track (at least 30 seconds from the end).
- **Dependency installer** — `spotcli setup` downloads yt-dlp as a standalone binary from GitHub releases and installs mpv via the system package manager (pacman, apt, dnf, brew, or winget).
- **Lazy YouTube resolution** — Tracks are resolved on demand with one-track-ahead prefetching to keep startup fast for large playlists.
- **Spotify scraping** — Extracts track metadata from Spotify's embedded `__NEXT_DATA__` JSON without API credentials. Supports both the standard `{name, artists, album}` format and the embed `{title, subtitle}` format.
- **Stale socket detection** — Refuses to start a second player if one is already running; removes orphaned socket files.
- **Signal handling** — Cleans up mpv and socket files on SIGINT and SIGTERM.
- **Cross-platform IPC** — Unix domain sockets on Linux/macOS, named pipes on Windows, via `#[cfg]`-gated implementations.
