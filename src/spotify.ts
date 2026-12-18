import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface SpotifyTrack {
  id: string;
  uri: string;
  name: string;
  artists: Array<{ id?: string; name: string }>;
  album: { id?: string; name: string; images: Array<{ url: string }> };
  duration_ms: number;
  popularity?: number;
}

export interface SpotifyArtist {
  id: string;
  name: string;
  images: Array<{ url: string }>;
  followers: number;
  genres: string[];
}

export interface SpotifyAlbum {
  id: string;
  uri: string;
  name: string;
  artists: Array<{ id?: string; name: string }>;
  images: Array<{ url: string }>;
  albumType: string;
  releaseDate: string;
  totalTracks: number;
}

export interface SpotifySdkTrack {
  id?: string;
  uri: string;
  name: string;
  artists: Array<{ id?: string; name: string }>;
  album: { id?: string; name?: string; images: Array<{ url: string }> };
  duration_ms?: number;
}

export interface SpotifyPlaybackState {
  paused: boolean;
  position: number;
  duration: number;
  track_window: { current_track: SpotifySdkTrack };
}

export interface SpotifyPlaylist {
  id: string;
  uri: string;
  name: string;
  images: Array<{ url: string }>;
  ownerName: string;
  trackCount: number;
}

export interface SpotifyShow {
  id: string;
  name: string;
  description: string;
  images: Array<{ url: string }>;
  publisher: string;
  totalEpisodes: number;
}

export interface SpotifyEpisode {
  id: string;
  uri: string;
  name: string;
  description: string;
  images: Array<{ url: string }>;
  duration_ms: number;
  showName: string;
}

export interface SpotifySearchResults {
  tracks: SpotifyTrack[];
  artists: SpotifyArtist[];
  albums: SpotifyAlbum[];
  playlists: SpotifyPlaylist[];
  shows: SpotifyShow[];
  episodes: SpotifyEpisode[];
}

export interface SpotifyProfile {
  id: string;
  displayName: string;
  images: Array<{ url: string }>;
}

export interface SpotifyPage<T> {
  items: T[];
  total: number;
  hasMore: boolean;
}

export interface AppHttpResponse {
  status: number;
  body: string;
}

export interface AppSettings {
  proxy_url: string | null;
}

export async function appHttpRequest(
  url: string,
  method: string,
  options: {
    accessToken?: string;
    contentType?: string;
    body?: string;
  } = {},
): Promise<AppHttpResponse> {
  return invoke<AppHttpResponse>("spotify_http_request", {
    request: {
      url,
      method,
      access_token: options.accessToken ?? null,
      content_type: options.contentType ?? null,
      body: options.body ?? null,
    },
  });
}

export async function getAppSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("get_app_settings");
}

export async function saveProxySettings(proxyUrl: string | null): Promise<void> {
  await invoke("save_proxy_settings", { proxyUrl });
}

interface SpotifyPlayer {
  addListener(
    event: "ready",
    callback: (data: { device_id: string }) => void,
  ): boolean;
  addListener(
    event: "not_ready",
    callback: (data: { device_id: string }) => void,
  ): boolean;
  addListener(
    event: "player_state_changed",
    callback: (state: SpotifyPlaybackState | null) => void,
  ): boolean;
  addListener(
    event: "initialization_error" | "authentication_error" | "account_error" | "playback_error",
    callback: (data: { message: string }) => void,
  ): boolean;
  connect(): Promise<boolean>;
  disconnect(): void;
  pause(): Promise<void>;
  resume(): Promise<void>;
  nextTrack(): Promise<void>;
  previousTrack(): Promise<void>;
  seek(positionMs: number): Promise<void>;
  setVolume(volume: number): Promise<void>;
  getCurrentState(): Promise<SpotifyPlaybackState | null>;
}

interface SpotifySdk {
  Player: new (options: {
    name: string;
    volume: number;
    enableMediaSession: boolean;
    getOAuthToken: (callback: (token: string) => void) => void;
  }) => SpotifyPlayer;
}

declare global {
  interface Window {
    Spotify?: SpotifySdk;
    onSpotifyWebPlaybackSDKReady?: () => void;
  }
}

const clientId = import.meta.env.VITE_SPOTIFY_CLIENT_ID;
const scopes = [
  "streaming",
  "user-read-email",
  "user-read-private",
  "user-read-playback-state",
  "user-modify-playback-state",
  "user-library-read",
  "user-library-modify",
  "playlist-read-private",
  "playlist-read-collaborative",
  "playlist-modify-public",
  "playlist-modify-private",
  "user-top-read",
].join(" ");

let sdkPromise: Promise<void> | undefined;
const spotifySdkIntegrity =
  "sha384-5a90kfdWLK0fz3f7/ocDdtWlvzN0oWezuYeS9jgpVcV9fUCu7sXi6svQmQ6s4h0b";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function stringValue(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function parseImages(value: unknown): Array<{ url: string }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((image) =>
    isRecord(image) && typeof image.url === "string"
      ? [{ url: image.url }]
      : [],
  );
}

function parseTrack(value: unknown): SpotifyTrack | null {
  if (!isRecord(value) || !isRecord(value.album)) return null;
  if (
    typeof value.id !== "string" ||
    typeof value.uri !== "string" ||
    typeof value.name !== "string" ||
    typeof value.duration_ms !== "number"
  ) {
    return null;
  }

  const artists = Array.isArray(value.artists)
    ? value.artists.flatMap((artist) =>
        isRecord(artist) && typeof artist.name === "string"
          ? [{
              ...(typeof artist.id === "string" ? { id: artist.id } : {}),
              name: artist.name,
            }]
          : [],
      )
    : [];

  return {
    id: value.id,
    uri: value.uri,
    name: value.name,
    artists,
    album: {
      ...(typeof value.album.id === "string" ? { id: value.album.id } : {}),
      name: stringValue(value.album.name),
      images: parseImages(value.album.images),
    },
    duration_ms: value.duration_ms,
    ...(typeof value.popularity === "number"
      ? { popularity: value.popularity }
      : {}),
  };
}

function parseArtist(value: unknown): SpotifyArtist | null {
  if (
    !isRecord(value) ||
    typeof value.id !== "string" ||
    typeof value.name !== "string"
  ) {
    return null;
  }
  const followers = isRecord(value.followers) ? value.followers.total : 0;
  return {
    id: value.id,
    name: value.name,
    images: parseImages(value.images),
    followers: typeof followers === "number" ? followers : 0,
    genres: Array.isArray(value.genres)
      ? value.genres.filter((genre): genre is string => typeof genre === "string")
      : [],
  };
}

function parseAlbum(value: unknown): SpotifyAlbum | null {
  if (
    !isRecord(value) ||
    typeof value.id !== "string" ||
    typeof value.uri !== "string" ||
    typeof value.name !== "string"
  ) {
    return null;
  }
  const artists = Array.isArray(value.artists)
    ? value.artists.flatMap((artist) =>
        isRecord(artist) && typeof artist.name === "string"
          ? [{
              ...(typeof artist.id === "string" ? { id: artist.id } : {}),
              name: artist.name,
            }]
          : [],
      )
    : [];
  return {
    id: value.id,
    uri: value.uri,
    name: value.name,
    artists,
    images: parseImages(value.images),
    albumType: stringValue(value.album_type),
    releaseDate: stringValue(value.release_date),
    totalTracks: typeof value.total_tracks === "number" ? value.total_tracks : 0,
  };
}

function parseAlbumPage(payload: unknown): SpotifyPage<SpotifyAlbum> {
  if (!isRecord(payload) || !Array.isArray(payload.items)) {
    throw new Error("Spotify returned an unexpected album list");
  }
  const items = payload.items
    .map(parseAlbum)
    .filter((album): album is SpotifyAlbum => album !== null);
  return {
    items,
    total: typeof payload.total === "number" ? payload.total : items.length,
    hasMore: typeof payload.next === "string",
  };
}

function parseTrackPage(payload: unknown): SpotifyPage<SpotifyTrack> {
  if (!isRecord(payload) || !Array.isArray(payload.items)) {
    throw new Error("Spotify returned an unexpected track list");
  }

  const items = payload.items.flatMap((item) => {
    if (!isRecord(item)) return [];
    return [parseTrack(item.track ?? item.item ?? item)].filter(
      (track): track is SpotifyTrack => track !== null,
    );
  });

  return {
    items,
    total: typeof payload.total === "number" ? payload.total : items.length,
    hasMore: typeof payload.next === "string",
  };
}

function parsePlaylistPage(payload: unknown): SpotifyPage<SpotifyPlaylist> {
  if (!isRecord(payload) || !Array.isArray(payload.items)) {
    throw new Error("Spotify returned an unexpected playlist list");
  }

  const items = payload.items.flatMap((item): SpotifyPlaylist[] => {
    if (
      !isRecord(item) ||
      typeof item.id !== "string" ||
      typeof item.name !== "string" ||
      typeof item.uri !== "string"
    ) {
      return [];
    }

    const owner = isRecord(item.owner) ? item.owner : {};
    const tracks = isRecord(item.tracks) ? item.tracks : {};
    return [{
      id: item.id,
      uri: item.uri,
      name: item.name,
      images: parseImages(item.images),
      ownerName: stringValue(owner.display_name),
      trackCount: typeof tracks.total === "number" ? tracks.total : 0,
    }];
  });

  return {
    items,
    total: typeof payload.total === "number" ? payload.total : items.length,
    hasMore: typeof payload.next === "string",
  };
}

function parseShow(value: unknown): SpotifyShow | null {
  if (
    !isRecord(value) ||
    typeof value.id !== "string" ||
    typeof value.name !== "string"
  ) {
    return null;
  }
  return {
    id: value.id,
    name: value.name,
    description: stringValue(value.description),
    images: parseImages(value.images),
    publisher: stringValue(value.publisher),
    totalEpisodes: typeof value.total_episodes === "number"
      ? value.total_episodes
      : 0,
  };
}

function parseEpisode(value: unknown): SpotifyEpisode | null {
  if (
    !isRecord(value) ||
    typeof value.id !== "string" ||
    typeof value.uri !== "string" ||
    typeof value.name !== "string"
  ) {
    return null;
  }
  const show = isRecord(value.show) ? value.show : {};
  return {
    id: value.id,
    uri: value.uri,
    name: value.name,
    description: stringValue(value.description),
    images: parseImages(value.images),
    duration_ms: typeof value.duration_ms === "number" ? value.duration_ms : 0,
    showName: stringValue(show.name),
  };
}

function parseSearchItems<T>(
  value: unknown,
  parse: (item: unknown) => T | null,
): T[] {
  if (!isRecord(value) || !Array.isArray(value.items)) return [];
  return value.items
    .map(parse)
    .filter((item): item is T => item !== null);
}

async function loadSdk(): Promise<void> {
  if (window.Spotify) return;
  if (sdkPromise) return sdkPromise;

  const pendingSdk = new Promise<void>((resolve, reject) => {
    const timeout = window.setTimeout(() => {
      reject(new Error("Spotify Web Playback SDK did not load"));
    }, 20_000);

    window.onSpotifyWebPlaybackSDKReady = () => {
      window.clearTimeout(timeout);
      resolve();
    };

    const script = document.createElement("script");
    script.src = "https://sdk.scdn.co/spotify-player.js";
    script.integrity = spotifySdkIntegrity;
    script.crossOrigin = "anonymous";
    script.async = true;
    script.onerror = () => {
      window.clearTimeout(timeout);
      reject(
        new Error(
          "Could not load Spotify Web Playback SDK. Check network access to sdk.scdn.co; the SDK may have changed and need an app update.",
        ),
      );
    };
    document.head.appendChild(script);
  });

  sdkPromise = pendingSdk;
  try {
    await pendingSdk;
  } catch (error) {
    sdkPromise = undefined;
    throw error;
  }
}

export class SpotifyPlaybackClient {
  private accessToken = "";
  private refreshToken = "";
  private expiresAt = 0;
  private deviceId = "";
  private player: SpotifyPlayer | null = null;
  private playerConnectionTimeout = 0;

  async connect(
    volume: number,
    onReady: (deviceId: string) => void,
    onState: (state: SpotifyPlaybackState | null) => void,
    onError: (message: string) => void,
    savedRefreshToken?: string,
  ): Promise<void> {
    if (!clientId) throw new Error("VITE_SPOTIFY_CLIENT_ID is not configured");

    if (savedRefreshToken) {
      this.refreshToken = savedRefreshToken;
      await this.refreshAccessToken();
    } else {
      const verifier = this.randomBase64Url(64);
      const state = this.randomBase64Url(32);
      const digest = await crypto.subtle.digest(
        "SHA-256",
        new TextEncoder().encode(verifier),
      );
      const challenge = this.base64Url(new Uint8Array(digest));
      const redirectUri = await invoke<string>("start_spotify_callback");

      let resolveCallback!: (query: string) => void;
      let rejectCallback!: (error: Error) => void;
      const callback = new Promise<string>((resolve, reject) => {
        resolveCallback = resolve;
        rejectCallback = reject;
      });
      const unlisten = await listen<string>("spotify-auth-callback", (event) => {
        resolveCallback(event.payload);
      });
      const timeout = window.setTimeout(
        () => rejectCallback(new Error("Spotify sign-in timed out")),
        300_000,
      );

      try {
      const authorizeUrl = new URL("https://accounts.spotify.com/authorize");
      authorizeUrl.search = new URLSearchParams({
        client_id: clientId,
        response_type: "code",
        redirect_uri: redirectUri,
        state,
        scope: scopes,
        code_challenge_method: "S256",
        code_challenge: challenge,
      }).toString();

      await invoke("open_spotify_auth", { url: authorizeUrl.toString() });
      const params = new URLSearchParams(await callback);
      if (params.get("state") !== state) {
        throw new Error("Spotify sign-in state did not match");
      }
      if (params.has("error")) {
        throw new Error(`Spotify authorization failed: ${params.get("error")}`);
      }

      const code = params.get("code");
      if (!code) throw new Error("Spotify did not return an authorization code");

      const tokenResponse = await appHttpRequest(
        "https://accounts.spotify.com/api/token",
        "POST",
        {
          contentType: "application/x-www-form-urlencoded",
          body: new URLSearchParams({
          grant_type: "authorization_code",
          code,
          redirect_uri: redirectUri,
          client_id: clientId,
          code_verifier: verifier,
          }).toString(),
        },
      );
      const tokenPayload: unknown = this.parseJson(tokenResponse.body);
      if (tokenResponse.status < 200 || tokenResponse.status >= 300 || !isRecord(tokenPayload)) {
        throw new Error(`Spotify token exchange failed (${tokenResponse.status})`);
      }

        await this.applyTokenResponse(tokenPayload);
      } finally {
        window.clearTimeout(timeout);
        unlisten();
      }
    }

    void this.initializePlayback(volume, onReady, onState, onError).catch(
      (error: unknown) =>
        onError(`Could not initialize Spotify playback: ${String(error)}`),
    );
  }

  async reconnectPlayback(
    volume: number,
    onReady: (deviceId: string) => void,
    onState: (state: SpotifyPlaybackState | null) => void,
    onError: (message: string) => void,
  ): Promise<void> {
    if (!this.refreshToken) {
      throw new Error("Spotify session is unavailable; reconnect Spotify first");
    }
    await this.initializePlayback(volume, onReady, onState, onError);
  }

  private async initializePlayback(
    volume: number,
    onReady: (deviceId: string) => void,
    onState: (state: SpotifyPlaybackState | null) => void,
    onError: (message: string) => void,
  ): Promise<void> {
    await loadSdk();
    const sdk = window.Spotify;
    if (!sdk) throw new Error("Spotify Web Playback SDK is unavailable");

    this.player?.disconnect();
    window.clearTimeout(this.playerConnectionTimeout);
    this.deviceId = "";
    const player = new sdk.Player({
      name: "Rustify",
      volume,
      enableMediaSession: true,
      getOAuthToken: (callback) => {
        void this.getAccessToken()
          .then(callback)
          .catch((error: unknown) => onError(String(error)));
      },
    });
    this.player = player;
    let deviceIsReady = false;
    player.addListener("ready", ({ device_id }) => {
      if (this.player !== player) return;
      deviceIsReady = true;
      window.clearTimeout(this.playerConnectionTimeout);
      this.playerConnectionTimeout = 0;
      this.deviceId = device_id;
      onReady(device_id);
    });
    player.addListener("not_ready", () => {
      if (this.player !== player) return;
      deviceIsReady = false;
      this.deviceId = "";
      onError("Spotify playback device is not available");
    });
    player.addListener("player_state_changed", onState);

    const failConnection = (error: unknown): void => {
      if (this.player !== player || deviceIsReady) return;
      window.clearTimeout(this.playerConnectionTimeout);
      this.playerConnectionTimeout = 0;
      player.disconnect();
      this.player = null;
      this.deviceId = "";
      onError(`Spotify playback connection failed: ${String(error)}`);
    };
    player.addListener("initialization_error", ({ message }) => {
      failConnection(new Error(message));
    });
    player.addListener("authentication_error", ({ message }) => {
      failConnection(new Error(message));
    });
    player.addListener("account_error", ({ message }) => {
      failConnection(new Error(message));
    });
    player.addListener("playback_error", ({ message }) => onError(message));

    this.playerConnectionTimeout = window.setTimeout(
      () =>
        failConnection(
          new Error(
            "The Spotify playback device did not become ready. Check your account and connection, then retry playback.",
          ),
        ),
      30_000,
    );
    void player
      .connect()
      .then((connected) => {
        if (!connected) throw new Error("Spotify player could not connect");
      })
      .catch(failConnection);
  }

  async searchCatalog(query: string): Promise<SpotifySearchResults> {
    const params = new URLSearchParams({
      q: query,
      type: "track,artist,album,playlist",
      limit: "10",
    });
    const payload = await this.apiGet(`/search?${params}`);
    if (!isRecord(payload) || !isRecord(payload.tracks)) {
      throw new Error("Spotify returned an unexpected search response");
    }
    const tracks = parseSearchItems(payload.tracks, parseTrack);
    const playlists = parseSearchItems(payload.playlists, (item) =>
      parsePlaylistPage({ items: [item] }).items[0] ?? null,
    );
    return {
      tracks,
      artists: parseSearchItems(payload.artists, parseArtist),
      albums: parseSearchItems(payload.albums, parseAlbum),
      playlists,
      shows: parseSearchItems(payload.shows, parseShow),
      episodes: parseSearchItems(payload.episodes, parseEpisode),
    };
  }

  async searchPodcasts(
    query: string,
  ): Promise<Pick<SpotifySearchResults, "shows" | "episodes">> {
    const params = new URLSearchParams({
      q: query,
      type: "show,episode",
      limit: "10",
    });
    const payload = await this.apiGet(`/search?${params}`);
    if (!isRecord(payload)) {
      throw new Error("Spotify returned an unexpected podcast search response");
    }
    return {
      shows: parseSearchItems(payload.shows, parseShow),
      episodes: parseSearchItems(payload.episodes, parseEpisode),
    };
  }

  async getArtistTopTracks(
    artistId: string,
    artistName: string,
    offset = 0,
  ): Promise<SpotifyPage<SpotifyTrack>> {
    const escapedName = artistName.replace(/[\\"]/g, "\\$&");
    const params = new URLSearchParams({
      q: `artist:"${escapedName}"`,
      type: "track",
      limit: "10",
      offset: String(offset),
    });
    const payload = await this.apiGet(`/search?${params}`);
    if (!isRecord(payload) || !isRecord(payload.tracks)) {
      throw new Error("Spotify returned an unexpected artist track list");
    }

    const page = parseTrackPage(payload.tracks);
    return {
      ...page,
      items: page.items
        .filter((track) =>
          track.artists.some(
            (artist) =>
              artist.id === artistId ||
              artist.name.toLocaleLowerCase() === artistName.toLocaleLowerCase(),
          ),
        )
        .sort((left, right) => (right.popularity ?? 0) - (left.popularity ?? 0)),
    };
  }

  async getTopTracks(): Promise<SpotifyTrack[]> {
    return parseTrackPage(
      await this.apiGet("/me/top/tracks?limit=10&time_range=medium_term"),
    ).items;
  }

  async getTopArtists(): Promise<SpotifyArtist[]> {
    const payload = await this.apiGet(
      "/me/top/artists?limit=10&time_range=medium_term",
    );
    if (!isRecord(payload) || !Array.isArray(payload.items)) {
      throw new Error("Spotify returned an unexpected top artist list");
    }
    return payload.items
      .map(parseArtist)
      .filter((artist): artist is SpotifyArtist => artist !== null);
  }

  async getArtist(artistId: string): Promise<SpotifyArtist> {
    const artist = parseArtist(
      await this.apiGet(`/artists/${encodeURIComponent(artistId)}`),
    );
    if (!artist) throw new Error("Spotify returned an invalid artist");
    return artist;
  }

  async getArtistAlbums(
    artistId: string,
    offset = 0,
  ): Promise<SpotifyPage<SpotifyAlbum>> {
    const params = new URLSearchParams({
      include_groups: "album,single,compilation",
      limit: "10",
      offset: String(offset),
    });
    return parseAlbumPage(
      await this.apiGet(
        `/artists/${encodeURIComponent(artistId)}/albums?${params}`,
      ),
    );
  }

  async getAlbum(albumId: string): Promise<SpotifyAlbum> {
    const album = parseAlbum(
      await this.apiGet(`/albums/${encodeURIComponent(albumId)}`),
    );
    if (!album) throw new Error("Spotify returned an invalid album");
    return album;
  }

  async getAlbumTracks(album: SpotifyAlbum): Promise<SpotifyTrack[]> {
    const payload = await this.apiGet(
      `/albums/${encodeURIComponent(album.id)}/tracks?limit=50`,
    );
    if (!isRecord(payload) || !Array.isArray(payload.items)) {
      throw new Error("Spotify returned an unexpected album track list");
    }
    return payload.items.flatMap((item): SpotifyTrack[] => {
      if (
        !isRecord(item) ||
        typeof item.id !== "string" ||
        typeof item.uri !== "string" ||
        typeof item.name !== "string"
      ) {
        return [];
      }
      const artists = Array.isArray(item.artists)
        ? item.artists.flatMap((artist) =>
            isRecord(artist) && typeof artist.name === "string"
              ? [{
                  ...(typeof artist.id === "string" ? { id: artist.id } : {}),
                  name: artist.name,
                }]
              : [],
          )
        : [];
      return [{
        id: item.id,
        uri: item.uri,
        name: item.name,
        artists,
        album: {
          id: album.id,
          name: album.name,
          images: album.images,
        },
        duration_ms: typeof item.duration_ms === "number" ? item.duration_ms : 0,
      }];
    });
  }

  async getProfile(): Promise<SpotifyProfile> {
    const payload = await this.apiGet("/me");
    if (!isRecord(payload)) throw new Error("Spotify returned an invalid profile");
    return {
      id: stringValue(payload.id),
      displayName: stringValue(payload.display_name) || "Spotify user",
      images: parseImages(payload.images),
    };
  }

  async getPlaylists(offset = 0): Promise<SpotifyPage<SpotifyPlaylist>> {
    const payload = await this.apiGet(`/me/playlists?limit=50&offset=${offset}`);
    return parsePlaylistPage(payload);
  }

  async getSavedTracks(offset = 0): Promise<SpotifyPage<SpotifyTrack>> {
    const payload = await this.apiGet(`/me/tracks?limit=50&offset=${offset}`);
    return parseTrackPage(payload);
  }

  async getPlaylistTracks(
    playlistId: string,
    offset = 0,
  ): Promise<SpotifyPage<SpotifyTrack>> {
    const payload = await this.apiGet(
      `/playlists/${encodeURIComponent(playlistId)}/items?limit=50&offset=${offset}`,
    );
    return parseTrackPage(payload);
  }

  async isTrackSaved(trackId: string): Promise<boolean> {
    const payload = await this.apiGet(
      `/me/library/contains?uris=${encodeURIComponent(`spotify:track:${trackId}`)}`,
    );
    if (!Array.isArray(payload) || typeof payload[0] !== "boolean") {
      throw new Error("Spotify returned an invalid saved-track status");
    }
    return payload[0];
  }

  async setTrackSaved(trackId: string, saved: boolean): Promise<void> {
    const uri = encodeURIComponent(`spotify:track:${trackId}`);
    await this.apiWrite(saved ? "PUT" : "DELETE", `/me/library?uris=${uri}`);
  }

  async addTrackToPlaylist(playlistId: string, trackUri: string): Promise<void> {
    await this.apiWrite(
      "POST",
      `/playlists/${encodeURIComponent(playlistId)}/items`,
      { uris: [trackUri] },
    );
  }

  async playTracks(tracks: SpotifyTrack[], index: number): Promise<void> {
    if (!this.deviceId) throw new Error("Spotify playback device is not ready");
    const deviceId = this.deviceId;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      if (this.deviceId !== deviceId) {
        throw new Error("Spotify playback device disconnected; reconnect and retry");
      }
      try {
        await this.apiWrite("PUT", "/me/player", {
          device_ids: [deviceId],
          play: false,
        });
        await this.apiWrite(
          "PUT",
          `/me/player/play?device_id=${encodeURIComponent(deviceId)}`,
          { uris: tracks.map((track) => track.uri), offset: { position: index } },
        );
        return;
      } catch (error) {
        const deviceNotFound =
          error instanceof Error &&
          error.message.includes("Spotify API request failed (404)") &&
          error.message.includes("/me/player");
        if (!deviceNotFound) throw error;
        if (attempt === 2) {
          throw new Error(
            `Spotify could not activate the playback device after retrying. Check that the account has Premium and try reconnecting playback. (${String(error)})`,
          );
        }
        await new Promise((resolve) =>
          window.setTimeout(resolve, 500 * (attempt + 1)),
        );
      }
    }
  }

  async setRepeat(mode: "off" | "track" | "queue"): Promise<void> {
    if (!this.deviceId) throw new Error("Spotify playback device is not ready");
    const state = mode === "queue" ? "context" : mode;
    await this.apiWrite(
      "PUT",
      `/me/player/repeat?state=${state}&device_id=${encodeURIComponent(this.deviceId)}`,
    );
  }

  async setShuffle(enabled: boolean): Promise<void> {
    if (!this.deviceId) throw new Error("Spotify playback device is not ready");
    await this.apiWrite(
      "PUT",
      `/me/player/shuffle?state=${enabled}&device_id=${encodeURIComponent(this.deviceId)}`,
    );
  }

  async currentState(): Promise<SpotifyPlaybackState | null> {
    return this.player?.getCurrentState() ?? null;
  }

  async resume(): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.resume();
  }

  async pause(): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.pause();
  }

  async next(): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.nextTrack();
  }

  async previous(): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.previousTrack();
  }

  async seek(positionMs: number): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.seek(positionMs);
  }

  async setVolume(volume: number): Promise<void> {
    if (!this.player) throw new Error("Spotify is not connected");
    await this.player.setVolume(volume);
  }

  disconnect(): void {
    window.clearTimeout(this.playerConnectionTimeout);
    this.playerConnectionTimeout = 0;
    this.player?.disconnect();
    this.player = null;
    this.deviceId = "";
    this.accessToken = "";
    this.refreshToken = "";
    this.expiresAt = 0;
  }

  private base64Url(bytes: Uint8Array): string {
    return btoa(String.fromCharCode(...bytes))
      .replace(/\+/g, "-")
      .replace(/\//g, "_")
      .replace(/=+$/g, "");
  }

  private randomBase64Url(byteCount: number): string {
    return this.base64Url(crypto.getRandomValues(new Uint8Array(byteCount)));
  }

  private async getAccessToken(): Promise<string> {
    if (Date.now() < this.expiresAt - 30_000) return this.accessToken;
    if (!this.refreshToken) throw new Error("Spotify session expired; reconnect");

    await this.refreshAccessToken();
    return this.accessToken;
  }

  private async refreshAccessToken(): Promise<void> {
    const response = await appHttpRequest(
      "https://accounts.spotify.com/api/token",
      "POST",
      {
        contentType: "application/x-www-form-urlencoded",
        body: new URLSearchParams({
        grant_type: "refresh_token",
        refresh_token: this.refreshToken,
        client_id: clientId,
        }).toString(),
      },
    );
    const payload: unknown = this.parseJson(response.body);
    if (response.status < 200 || response.status >= 300 || !isRecord(payload)) {
      throw this.tokenRequestError("token refresh", response.status, response.body);
    }
    await this.applyTokenResponse(payload);
  }

  private tokenRequestError(operation: string, status: number, body: string): Error {
    const payload = this.parseJson(body);
    const details = isRecord(payload)
      ? [stringValue(payload.error), stringValue(payload.error_description)]
          .filter(Boolean)
          .join(": ")
      : "";
    return new Error(
      `Spotify ${operation} failed (${status})${details ? `: ${details}` : ""}`,
    );
  }

  private async applyTokenResponse(payload: Record<string, unknown>): Promise<void> {
    if (
      typeof payload.access_token !== "string" ||
      typeof payload.expires_in !== "number"
    ) {
      throw new Error("Spotify returned an invalid token response");
    }
    this.accessToken = payload.access_token;
    this.expiresAt = Date.now() + payload.expires_in * 1000;
    if (typeof payload.refresh_token === "string") {
      this.refreshToken = payload.refresh_token;
    }
    if (this.refreshToken && isTauri()) {
      await invoke("save_spotify_refresh_token", { token: this.refreshToken });
    }
  }

  private parseJson(value: string): unknown {
    try {
      return JSON.parse(value) as unknown;
    } catch {
      return null;
    }
  }

  private async apiGet(path: string): Promise<unknown> {
    const token = await this.getAccessToken();
    const response = await appHttpRequest(
      `https://api.spotify.com/v1${path}`,
      "GET",
      { accessToken: token },
    );
    if (response.status < 200 || response.status >= 300) {
      throw this.apiError(response.status, response.body, path);
    }
    return this.parseJson(response.body);
  }

  private async apiWrite(
    method: "PUT" | "POST" | "DELETE",
    path: string,
    body?: Record<string, unknown>,
  ): Promise<void> {
    const response = await appHttpRequest(
      `https://api.spotify.com/v1${path}`,
      method,
      {
        accessToken: await this.getAccessToken(),
        ...(body ? { contentType: "application/json", body: JSON.stringify(body) } : {}),
      },
    );
    if (response.status < 200 || response.status >= 300) {
      throw this.apiError(response.status, response.body, path);
    }
  }

  private apiError(status: number, body: string, path: string): Error {
    let detail = "";
    try {
      const payload: unknown = JSON.parse(body) as unknown;
      if (isRecord(payload) && isRecord(payload.error)) {
        detail = stringValue(payload.error.message);
      }
    } catch {
      detail = "";
    }
    const reason = status === 403
      ? " Check that this Spotify account is added to the app's allowed users and that the required permissions were approved; reconnect Spotify after changing permissions."
      : "";
    return new Error(
      `Spotify API request failed (${status})${detail ? `: ${detail}` : ""} [${path}].${reason}`,
    );
  }
}
