# Rustify

Lightweight Spotify music player for Windows 11.

## Spotify player (v0.1.0)

- Tauri 2 desktop shell
- Svelte + TypeScript frontend
- Spotify search and Web Playback SDK
- Spotify playlists, saved tracks, and profile
- Artist and album pages with release artwork and album track lists
- Optional synchronized lyrics from the public LRCLIB API; clicking a timed line seeks playback
- Optional HTTP proxy for Spotify API and lyrics requests
- Persistent Spotify sign-in with Windows DPAPI-protected refresh tokens
- OAuth Authorization Code with PKCE

## Prerequisites

Install:

1. Rust stable: https://www.rust-lang.org/tools/install
2. Node.js LTS: https://nodejs.org/
3. Microsoft C++ Build Tools with the "Desktop development with C++" workload
4. WebView2 Runtime (normally present on Windows 11)

For Tauri's Windows prerequisites, see:
https://v2.tauri.app/start/prerequisites/

## Run in development

From this directory:

```powershell
npm install
npm run tauri dev
```

## Spotify setup

1. Create an app in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).
2. Register `http://127.0.0.1:43124/callback` as a redirect URI. Rustify uses a temporary loopback port with the same `/callback` path for PKCE.
3. Copy `.env.example` to `.env.local` and set `VITE_SPOTIFY_CLIENT_ID` to the app's public Client ID. Do not add a Client Secret; the desktop app uses PKCE.
4. Use a Spotify Premium account for Web Playback SDK playback.
5. On first sign-in, approve the requested library and playlist permissions to view playlists, like tracks, and add tracks to playlists. Spotify's lyrics catalog is not part of its API; Rustify looks up available synchronized or plain lyrics through LRCLIB.
6. Configure an optional HTTP proxy in Settings using a URL such as `http://127.0.0.1:8080`. It routes API, token-refresh, and lyrics requests; Web Playback streaming and browser-based sign-in use the system connection. Proxy credentials and SOCKS5 URLs are not supported.

## Build release

```powershell
npm run tauri build
```

The Windows installer and app executable are placed under `target/release/bundle/nsis/` and `target/release/` respectively.

## Signed application updates

The desktop app checks for signed updates from the GitHub Releases page configured in `src-tauri/tauri.conf.json`. A newer release blocks the app until it is installed.

The updater signing private key is stored outside the repository. Add its contents as the GitHub Actions secret `TAURI_SIGNING_PRIVATE_KEY`; never commit or share the private key. The public key is embedded in the Tauri config. Push a `v*` tag after incrementing the app version to build and publish a signed Windows release with `latest.json`.

The first updater-enabled installer must be installed manually by existing users. Releases older than that bootstrap installer cannot self-update.

## Workspace checks

```powershell
cargo check --workspace
cargo test --workspace
```

## Architecture rules

- UI communicates with Rust through explicit Tauri commands/events.
- Spotify integration uses supported official interfaces; this app does not extract or bypass protected Spotify audio streams.
- The Spotify Web Playback SDK is loaded from Spotify's CDN with a pinned SRI hash. Review the SDK payload and update the hash in `src/spotify.ts` when Spotify changes it.
