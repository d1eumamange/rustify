<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { isTauri } from "@tauri-apps/api/core";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import {
    appHttpRequest,
    getAppSettings,
    saveProxySettings,
    SpotifyPlaybackClient,
    type SpotifyAlbum,
    type SpotifyArtist,
    type SpotifyPage,
    type SpotifyPlaybackState,
    type SpotifyPlaylist,
    type SpotifyProfile,
    type SpotifySdkTrack,
    type SpotifySearchResults,
    type SpotifyShow,
    type SpotifyEpisode,
    type SpotifyTrack,
  } from "./spotify";

  type RepeatMode = "off" | "track" | "queue";
  type AppView = "discover" | "liked" | "playlist" | "artist" | "album";
  type SearchCategory = "tracks" | "artists" | "albums" | "playlists" | "podcasts";
  type LyricsStatus = "idle" | "loading" | "synced" | "plain" | "missing" | "error";
  interface LyricLine {
    timeMs: number;
    text: string;
  }
  interface CachedLyrics {
    status: LyricsStatus;
    plainText: string;
    lines: LyricLine[];
  }

  const spotify = new SpotifyPlaybackClient();
  const appWindow = isTauri() ? getCurrentWindow() : null;
  const lyricsCache = new Map<string, CachedLyrics>();
  let lyricsRequestQueue: Promise<void> = Promise.resolve();
  let lastLyricsRequestAt = 0;
  let detailRequestId = 0;

  let connected = $state(false);
  let deviceReady = $state(false);
  let playbackConnecting = $state(false);
  let connecting = $state(false);
  let searching = $state(false);
  let loadingLibrary = $state(false);
  let loadingTracks = $state(false);
  let loadingMorePlaylists = $state(false);
  let query = $state("");
  let view = $state<AppView>("discover");
  let detailOrigin = $state<"discover" | "liked" | "playlist">("discover");
  let profile = $state<SpotifyProfile | null>(null);
  let playlists = $state<SpotifyPlaylist[]>([]);
  let playlistsHaveMore = $state(false);
  let selectedPlaylist = $state<SpotifyPlaylist | null>(null);
  let selectedArtist = $state<SpotifyArtist | null>(null);
  let artistAlbums = $state<SpotifyAlbum[]>([]);
  let artistTracks = $state<SpotifyTrack[]>([]);
  let artistTracksHaveMore = $state(false);
  let artistTracksOffset = $state(0);
  let artistAlbumsHaveMore = $state(false);
  let selectedAlbum = $state<SpotifyAlbum | null>(null);
  let albumParentArtist = $state<SpotifyArtist | null>(null);
  let albumTracks = $state<SpotifyTrack[]>([]);
  let loadingDetail = $state(false);
  let loadingMoreAlbums = $state(false);
  let loadingMoreArtistTracks = $state(false);
  let results = $state<SpotifyTrack[]>([]);
  let searchArtists = $state<SpotifyArtist[]>([]);
  let searchAlbums = $state<SpotifyAlbum[]>([]);
  let searchPlaylists = $state<SpotifyPlaylist[]>([]);
  let searchShows = $state<SpotifyShow[]>([]);
  let searchEpisodes = $state<SpotifyEpisode[]>([]);
  let searchCategory = $state<SearchCategory>("tracks");
  let personalTopArtists = $state<SpotifyArtist[]>([]);
  let personalTopTracks = $state<SpotifyTrack[]>([]);
  let discoverSuggestions = $state<SpotifySearchResults | null>(null);
  let loadingDiscover = $state(false);
  let discoverError = $state("");
  let savedTracks = $state<SpotifyTrack[]>([]);
  let playlistTracks = $state<SpotifyTrack[]>([]);
  let collectionHasMore = $state(false);
  let collectionTotal = $state(0);
  let currentTrack = $state<SpotifyTrack | null>(null);
  let playing = $state(false);
  let position = $state(0);
  let duration = $state(0);
  let volume = $state(0.7);
  let repeatMode = $state<RepeatMode>("off");
  let shuffleEnabled = $state(false);
  let currentTrackLiked = $state(false);
  let savingLike = $state(false);
  let addingToPlaylist = $state(false);
  let likedTrackIds = $state<string[]>([]);
  let lyricsLines = $state<LyricLine[]>([]);
  let plainLyrics = $state("");
  let lyricsStatus = $state<LyricsStatus>("idle");
  let lyricsVisible = $state(false);
  let artworkVisible = $state(false);
  let playerPanelOpen = $derived(lyricsVisible || artworkVisible);
  let playerPanelWidth = $state(400);
  let resizingPlayerPanel = $state(false);
  let playlistMenuOpen = $state(false);
  let playlistMenuTrack = $state<SpotifyTrack | null>(null);
  let settingsOpen = $state(false);
  let loadingSettings = $state(false);
  let savingSettings = $state(false);
  let testingProxy = $state(false);
  let proxyDraft = $state("");
  let contextTrack = $state<SpotifyTrack | null>(null);
  let contextMenuX = $state(0);
  let contextMenuY = $state(0);
  let errorMessage = $state("");
  let noticeMessage = $state("");
  let updateAvailable = $state(false);
  let checkingForUpdates = $state(false);
  let installingUpdate = $state(false);
  let updateProgress = $state("");
  let updateCheckError = $state("");
  let pendingUpdate = $state<Update | null>(null);
  let playbackCspError = "";
  let lyricsContainer: HTMLDivElement | undefined = $state();
  let activeTracks = $derived(
    view === "liked"
      ? savedTracks
      : view === "playlist"
        ? playlistTracks
        : view === "artist"
          ? artistTracks
          : view === "album"
            ? albumTracks
            : results,
  );
  let hasSearchResults = $derived(
    results.length > 0 ||
      searchArtists.length > 0 ||
      searchAlbums.length > 0 ||
      searchPlaylists.length > 0 ||
      searchShows.length > 0 ||
      searchEpisodes.length > 0,
  );
  let collectionHeading = $derived(
    view === "liked"
      ? "Liked songs"
      : view === "playlist"
        ? selectedPlaylist?.name ?? "Playlist"
        : view === "artist"
          ? selectedArtist?.name ?? "Popular tracks"
          : view === "album"
            ? selectedAlbum?.name ?? "Album"
            : "Search results",
  );
  let activeLyricIndex = $derived.by(() => {
    const timeMs = position * 1000;
    let active = -1;
    for (let index = 0; index < lyricsLines.length; index += 1) {
      if (timeMs < lyricsLines[index].timeMs) break;
      active = index;
    }
    return active;
  });

  function formatTime(seconds: number): string {
    if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
    const minutes = Math.floor(seconds / 60);
    const remainingSeconds = Math.floor(seconds % 60);
    return `${minutes}:${String(remainingSeconds).padStart(2, "0")}`;
  }

  function uniqueById<T extends { id: string }>(items: T[]): T[] {
    const seen = new Set<string>();
    return items.filter((item) => {
      if (seen.has(item.id)) return false;
      seen.add(item.id);
      return true;
    });
  }

  function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null;
  }

  function lyricsFromLrc(value: string): LyricLine[] {
    const lines: LyricLine[] = [];
    let offsetMs = 0;
    const timestampPattern = /\[(\d{1,2}):(\d{2})(?:[.:](\d{1,3}))?\]/g;

    for (const rawLine of value.split(/\r?\n/)) {
      const offset = rawLine.match(/^\[offset:([+-]?\d+)\]/i);
      if (offset) {
        offsetMs = Number(offset[1]);
        continue;
      }

      const timestamps: number[] = [];
      for (const match of rawLine.matchAll(timestampPattern)) {
        const fraction = (match[3] ?? "").padEnd(3, "0").slice(0, 3);
        timestamps.push(
          Number(match[1]) * 60_000 +
            Number(match[2]) * 1_000 +
            Number(fraction || "0") +
            offsetMs,
        );
      }
      if (timestamps.length === 0) continue;

      const text = rawLine.replace(timestampPattern, "").trim();
      if (!text) continue;
      for (const timeMs of timestamps) {
        lines.push({ timeMs: Math.max(0, timeMs), text });
      }
    }

    return lines.sort((first, second) => first.timeMs - second.timeMs);
  }

  function displayLyrics(cached: CachedLyrics): void {
    lyricsStatus = cached.status;
    plainLyrics = cached.plainText;
    lyricsLines = cached.lines;
  }

  async function loadLyrics(track: SpotifyTrack): Promise<void> {
    if (!lyricsVisible) {
      lyricsStatus = "idle";
      return;
    }

    const cacheKey = track.uri;
    const cached = lyricsCache.get(cacheKey);
    if (cached) {
      displayLyrics(cached);
      return;
    }

    lyricsStatus = "loading";
    plainLyrics = "";
    lyricsLines = [];
    const params = new URLSearchParams({
      track_name: track.name,
      artist_name: track.artists.map((artist) => artist.name).join(", "),
      album_name: track.album.name,
    });
    if (track.duration_ms > 0) {
      params.set("duration", String(Math.round(track.duration_ms / 1000)));
    }

    const request = lyricsRequestQueue.then(async () => {
      if (currentTrack?.uri !== track.uri) return;
      const delay = Math.max(0, 600 - (Date.now() - lastLyricsRequestAt));
      if (delay > 0) {
        await new Promise((resolve) => window.setTimeout(resolve, delay));
      }
      if (currentTrack?.uri !== track.uri) return;
      lastLyricsRequestAt = Date.now();
      const response = await appHttpRequest(
        `https://lrclib.net/api/get?${params}`,
        "GET",
      );
      if (response.status === 404) {
        const missing: CachedLyrics = {
          status: "missing",
          plainText: "",
          lines: [],
        };
        lyricsCache.set(cacheKey, missing);
        if (currentTrack?.uri === track.uri) displayLyrics(missing);
        return;
      }
      if (response.status < 200 || response.status >= 300) {
        throw new Error(`Lyrics service returned ${response.status}`);
      }

      const payload: unknown = JSON.parse(response.body) as unknown;
      if (!isRecord(payload)) {
        throw new Error("Lyrics service returned an invalid response");
      }
      const syncedText = typeof payload.syncedLyrics === "string"
        ? payload.syncedLyrics
        : "";
      const plainText = typeof payload.plainLyrics === "string"
        ? payload.plainLyrics
        : "";
      const lines = lyricsFromLrc(syncedText);
      const loaded: CachedLyrics = {
        status: lines.length > 0 ? "synced" : plainText ? "plain" : "missing",
        plainText,
        lines,
      };
      lyricsCache.set(cacheKey, loaded);
      if (currentTrack?.uri === track.uri) displayLyrics(loaded);
    });
    lyricsRequestQueue = request.then(
      () => undefined,
      () => undefined,
    );

    try {
      await request;
    } catch (error) {
      const failed: CachedLyrics = {
        status: "error",
        plainText: "",
        lines: [],
      };
      if (currentTrack?.uri === track.uri) {
        displayLyrics(failed);
        errorMessage = `Could not load lyrics: ${String(error)}`;
      }
    }
  }

  function normalizeSdkTrack(
    sdkTrack: SpotifySdkTrack,
    durationMs: number,
  ): SpotifyTrack {
    const knownTrack = [
      ...results,
      ...artistTracks,
      ...personalTopTracks,
      ...savedTracks,
      ...playlistTracks,
    ].find((track) => track.uri === sdkTrack.uri);
    if (knownTrack) return knownTrack;

    return {
      id: sdkTrack.id ?? sdkTrack.uri.split(":").pop() ?? sdkTrack.uri,
      uri: sdkTrack.uri,
      name: sdkTrack.name,
      artists: sdkTrack.artists,
      album: {
        ...(sdkTrack.album.id ? { id: sdkTrack.album.id } : {}),
        name: sdkTrack.album.name ?? "",
        images: sdkTrack.album.images,
      },
      duration_ms: sdkTrack.duration_ms ?? durationMs,
    };
  }

  function selectCurrentTrack(track: SpotifyTrack): void {
    if (currentTrack?.uri === track.uri) {
      currentTrack = track;
      return;
    }
    currentTrack = track;
    currentTrackLiked = false;
    lyricsStatus = "loading";
    void loadLyrics(track);
    if (connected) void refreshLikedStatus(track);
  }

  function applyPlaybackState(state: SpotifyPlaybackState | null): void {
    if (!state) {
      playing = false;
      position = 0;
      duration = 0;
      currentTrack = null;
      return;
    }

    playing = !state.paused;
    position = state.position / 1000;
    duration = state.duration / 1000;
    selectCurrentTrack(
      normalizeSdkTrack(state.track_window.current_track, state.duration),
    );
  }

  async function loadAccountData(): Promise<void> {
    loadingLibrary = true;
    const [profileResult, playlistResult] = await Promise.allSettled([
      spotify.getProfile(),
      spotify.getPlaylists(),
    ]);

    if (profileResult.status === "fulfilled") {
      profile = profileResult.value;
    } else {
      errorMessage = `Could not load Spotify profile: ${String(profileResult.reason)}`;
    }

    if (playlistResult.status === "fulfilled") {
      playlists = playlistResult.value.items;
      playlistsHaveMore = playlistResult.value.hasMore;
    } else {
      errorMessage = `Could not load playlists: ${String(playlistResult.reason)}`;
    }
    loadingLibrary = false;
    if (currentTrack) void refreshLikedStatus(currentTrack);
    void loadPersonalDiscover();
  }

  async function loadPersonalDiscover(): Promise<void> {
    loadingDiscover = true;
    discoverError = "";
    discoverSuggestions = null;
    try {
      const [artists, tracks] = await Promise.all([
        spotify.getTopArtists(),
        spotify.getTopTracks(),
      ]);
      personalTopArtists = artists;
      personalTopTracks = tracks;
      const catalogs = await Promise.allSettled(
        artists.slice(0, 3).map((artist) => spotify.searchCatalog(artist.name)),
      );
      const availableCatalogs = catalogs.flatMap((result) =>
        result.status === "fulfilled" ? [result.value] : [],
      );
      const failedCatalog = catalogs.find(
        (result): result is PromiseRejectedResult => result.status === "rejected",
      );
      if (failedCatalog) {
        discoverError = `Some Spotify suggestions could not be loaded: ${String(failedCatalog.reason)}`;
      }

      const knownTrackIds = new Set(tracks.map((track) => track.id));
      discoverSuggestions = {
        tracks: uniqueById(
          availableCatalogs.flatMap((catalog) => catalog.tracks),
        )
          .filter((track) => !knownTrackIds.has(track.id))
          .sort((left, right) => (right.popularity ?? 0) - (left.popularity ?? 0))
          .slice(0, 12),
        artists: uniqueById(artists),
        albums: uniqueById(
          availableCatalogs.flatMap((catalog) => catalog.albums),
        ).slice(0, 12),
        playlists: uniqueById(
          availableCatalogs.flatMap((catalog) => catalog.playlists),
        ).slice(0, 12),
        shows: [],
        episodes: [],
      };
    } catch (error) {
      personalTopArtists = [];
      personalTopTracks = [];
      discoverError = `Could not load personalized Discover picks: ${String(error)}. Reconnect Spotify to approve the new listening-history permission.`;
    } finally {
      loadingDiscover = false;
    }
  }

  async function connectSpotify(savedRefreshToken?: string): Promise<void> {
    connecting = true;
    playbackConnecting = true;
    playbackCspError = "";
    errorMessage = "";
    try {
      await spotify.connect(
        volume,
        () => {
          deviceReady = true;
          playbackConnecting = false;
        },
        applyPlaybackState,
        reportPlaybackError,
        savedRefreshToken,
      );
      connected = true;
      await loadAccountData();
    } catch (error) {
      spotify.disconnect();
      connected = false;
      deviceReady = false;
      playbackConnecting = false;
      if (savedRefreshToken) {
        try {
          await invoke("clear_spotify_refresh_token");
        } catch (clearError) {
          errorMessage = `Spotify connection failed: ${String(error)}. Could not clear the saved session: ${String(clearError)}`;
          return;
        }
      }
      errorMessage = `Spotify connection failed: ${String(error)}`;
    } finally {
      connecting = false;
    }
  }

  async function retryPlaybackConnection(): Promise<void> {
    if (!connected || playbackConnecting) return;
    playbackConnecting = true;
    deviceReady = false;
    playbackCspError = "";
    errorMessage = "";
    try {
      await spotify.reconnectPlayback(
        volume,
        () => {
          deviceReady = true;
          playbackConnecting = false;
        },
        applyPlaybackState,
        reportPlaybackError,
      );
    } catch (error) {
      playbackConnecting = false;
      errorMessage = `Could not reconnect Spotify playback: ${String(error)}`;
    }
  }

  async function restoreSpotifySession(): Promise<void> {
      if (!isTauri()) return;
      loadingSettings = true;
      try {
        const settings = await getAppSettings();
        proxyDraft = settings.proxy_url ?? "";
        const refreshToken = await invoke<string | null>(
          "load_spotify_refresh_token",
        );
        if (refreshToken) await connectSpotify(refreshToken);
      } catch (error) {
        errorMessage = `Could not restore Spotify session: ${String(error)}`;
      } finally {
        loadingSettings = false;
      }
    }

  async function checkForAppUpdates(showCurrentVersion = false): Promise<void> {
    if (!isTauri() || checkingForUpdates) return;
    checkingForUpdates = true;
    updateCheckError = "";
    try {
      const update = await check({ timeout: 15_000 });
      if (update) {
        pendingUpdate = update;
        updateAvailable = true;
      } else if (showCurrentVersion) {
        noticeMessage = "Rustify is latest version";
        window.setTimeout(() => (noticeMessage = ""), 2600);
      }
    } catch (error) {
      updateCheckError = `Could not check for Rustify updates: ${String(error)}`;
    } finally {
      checkingForUpdates = false;
    }
  }

  async function installAppUpdate(): Promise<void> {
    if (!pendingUpdate || installingUpdate) return;
    installingUpdate = true;
    updateCheckError = "";
    updateProgress = "Preparing update…";
    let downloadedBytes = 0;
    let contentLength = 0;
    try {
      await pendingUpdate.downloadAndInstall(
        (event) => {
          if (event.event === "Started") {
            contentLength = event.data.contentLength ?? 0;
            updateProgress = "Downloading update…";
          } else if (event.event === "Progress") {
            downloadedBytes += event.data.chunkLength;
            updateProgress = contentLength
              ? `Downloading update… ${Math.floor((downloadedBytes / contentLength) * 100)}%`
              : "Downloading update…";
          } else {
            updateProgress = "Installing update…";
          }
        },
        { timeout: 120_000, restartAfterInstall: true },
      );
      await relaunch();
    } catch (error) {
      updateCheckError = `Could not install Rustify update: ${String(error)}`;
      installingUpdate = false;
    }
  }

  async function saveProxy(): Promise<void> {
      savingSettings = true;
      errorMessage = "";
      try {
        await saveProxySettings(proxyDraft.trim() || null);
        proxyDraft = proxyDraft.trim();
        noticeMessage = proxyDraft ? "Proxy settings saved" : "Proxy disabled";
        window.setTimeout(() => (noticeMessage = ""), 2600);
      } catch (error) {
        errorMessage = `Could not save proxy settings: ${String(error)}`;
      } finally {
        savingSettings = false;
      }
    }

  async function testProxy(): Promise<void> {
      testingProxy = true;
      errorMessage = "";
      try {
        await saveProxySettings(proxyDraft.trim() || null);
        const result = await appHttpRequest("https://api.spotify.com/v1/me", "GET");
        if (result.status === 401 || (result.status >= 200 && result.status < 300)) {
          noticeMessage = proxyDraft.trim()
            ? "Proxy connection succeeded"
            : "Direct connection succeeded";
        } else {
          throw new Error(`Spotify endpoint returned ${result.status}`);
        }
        window.setTimeout(() => (noticeMessage = ""), 2600);
      } catch (error) {
        errorMessage = `Proxy test failed: ${String(error)}`;
      } finally {
        testingProxy = false;
      }
    }

  async function signOutSpotify(): Promise<void> {
      try {
        await invoke("clear_spotify_refresh_token");
        spotify.disconnect();
        connected = false;
        deviceReady = false;
        playbackConnecting = false;
        profile = null;
        playlists = [];
        playlistsHaveMore = false;
        currentTrack = null;
        currentTrackLiked = false;
        playing = false;
        position = 0;
        duration = 0;
        results = [];
        searchArtists = [];
        searchAlbums = [];
        searchPlaylists = [];
        searchShows = [];
        searchEpisodes = [];
        artistTracks = [];
        artistTracksHaveMore = false;
        artistTracksOffset = 0;
        personalTopArtists = [];
        personalTopTracks = [];
        discoverSuggestions = null;
        discoverError = "";
        savedTracks = [];
        playlistTracks = [];
        lyricsVisible = false;
        artworkVisible = false;
        view = "discover";
        settingsOpen = false;
        noticeMessage = "Spotify disconnected";
        window.setTimeout(() => (noticeMessage = ""), 2600);
      } catch (error) {
        errorMessage = `Could not disconnect Spotify: ${String(error)}`;
      }
    }

  async function reauthorizeSpotify(): Promise<void> {
    if (connected) {
      await signOutSpotify();
      if (connected) return;
    }
    await connectSpotify();
  }

  async function openSpotifyWebsite(url: string): Promise<void> {
    try {
      await invoke("open_spotify_web_url", { url });
    } catch (error) {
      errorMessage = `Could not open Spotify in your browser: ${String(error)}`;
    }
  }

  function openSpotifyProfile(): void {
    if (!profile?.id) {
      errorMessage = "Spotify did not provide a profile link for this account.";
      return;
    }
    void openSpotifyWebsite(
      `https://open.spotify.com/user/${encodeURIComponent(profile.id)}`,
    );
  }

  function toggleLyricsPanel(): void {
    const opening = !lyricsVisible;
    lyricsVisible = opening;
    if (opening && !artworkVisible) setPlayerPanelWidth(400);
    if (lyricsVisible && currentTrack && lyricsStatus === "idle") {
      void loadLyrics(currentTrack);
    }
  }

  function toggleArtworkPanel(): void {
    const opening = !artworkVisible;
    artworkVisible = opening;
    if (opening && !lyricsVisible) setPlayerPanelWidth(400);
  }

  function setPlayerPanelWidth(width: number): void {
    const { min, max } = getPlayerPanelWidthLimits();
    playerPanelWidth = Math.max(min, Math.min(max, width));
  }

  function getPlayerPanelWidthLimits(): { min: number; max: number } {
    const max = Math.min(
      520,
      Math.max(250, window.innerWidth - 232 - 320),
    );
    return { min: Math.min(300, max), max };
  }

  function startPlayerPanelResize(event: PointerEvent): void {
    if (event.button !== 0) return;
    event.preventDefault();
    resizingPlayerPanel = true;
  }

  function handlePlayerPanelPointerMove(event: PointerEvent): void {
    if (!resizingPlayerPanel) return;
    setPlayerPanelWidth(window.innerWidth - event.clientX);
  }

  function handlePlayerPanelPointerUp(): void {
    resizingPlayerPanel = false;
  }

  function handlePlayerPanelResizeKeydown(event: KeyboardEvent): void {
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      setPlayerPanelWidth(playerPanelWidth + 20);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      setPlayerPanelWidth(playerPanelWidth - 20);
    }
  }

  function closePlayerPanel(): void {
    lyricsVisible = false;
    artworkVisible = false;
    resizingPlayerPanel = false;
  }

  function handleWindowResize(): void {
    if (playerPanelOpen) setPlayerPanelWidth(playerPanelWidth);
  }

  function openTrackContextMenu(event: MouseEvent, track: SpotifyTrack): void {
      event.preventDefault();
      const menuWidth = 210;
      const menuHeight = 170;
      contextTrack = track;
      contextMenuX = Math.min(event.clientX, window.innerWidth - menuWidth - 8);
      contextMenuY = Math.min(event.clientY, window.innerHeight - menuHeight - 8);
    }

  async function openArtist(artistId: string): Promise<void> {
    const requestId = ++detailRequestId;
    if (view !== "artist" && view !== "album") {
      detailOrigin = view;
    }
    view = "artist";
    selectedAlbum = null;
    albumParentArtist = null;
    albumTracks = [];
    selectedArtist = null;
    artistAlbums = [];
    artistTracks = [];
    artistTracksHaveMore = false;
    artistTracksOffset = 0;
    artistAlbumsHaveMore = false;
    loadingDetail = true;
    errorMessage = "";
    contextTrack = null;
    playlistMenuOpen = false;
    try {
      const [artist, albums] = await Promise.all([
        spotify.getArtist(artistId),
        spotify.getArtistAlbums(artistId),
      ]);
      if (requestId !== detailRequestId) return;
      selectedArtist = artist;
      artistAlbums = albums.items;
      artistAlbumsHaveMore = albums.hasMore;
      try {
        const trackPage = await spotify.getArtistTopTracks(
          artistId,
          artist.name,
        );
        if (requestId !== detailRequestId) return;
        artistTracks = trackPage.items;
        artistTracksHaveMore = trackPage.hasMore;
        artistTracksOffset = 10;
      } catch (error) {
        if (requestId !== detailRequestId) return;
        errorMessage = `Could not load artist tracks: ${String(error)}`;
      }
    } catch (error) {
      if (requestId !== detailRequestId) return;
      errorMessage = `Could not open artist: ${String(error)}`;
    } finally {
      if (requestId === detailRequestId) loadingDetail = false;
    }
  }

  async function openAlbum(
    albumId: string,
    parentArtist: SpotifyArtist | null = null,
  ): Promise<void> {
    const requestId = ++detailRequestId;
    if (view !== "artist" && view !== "album") {
      detailOrigin = view;
    }
    albumParentArtist = view === "artist"
      ? selectedArtist
      : view === "album"
        ? albumParentArtist
        : parentArtist;
    view = "album";
    selectedAlbum = null;
    albumTracks = [];
    loadingDetail = true;
    errorMessage = "";
    contextTrack = null;
    try {
      const album = await spotify.getAlbum(albumId);
      if (requestId !== detailRequestId) return;
      selectedAlbum = album;
      const tracks = await spotify.getAlbumTracks(album);
      if (requestId !== detailRequestId) return;
      albumTracks = tracks;
    } catch (error) {
      if (requestId !== detailRequestId) return;
      errorMessage = `Could not open album: ${String(error)}`;
    } finally {
      if (requestId === detailRequestId) loadingDetail = false;
    }
  }

  async function openContextArtist(): Promise<void> {
    const artistId = contextTrack?.artists[0]?.id;
    contextTrack = null;
    if (!artistId) {
      errorMessage = "Spotify did not provide an artist ID for this track.";
      return;
    }
    await openArtist(artistId);
  }

  async function openContextAlbum(): Promise<void> {
    const albumId = contextTrack?.album.id;
    contextTrack = null;
    if (!albumId) {
      errorMessage = "Spotify did not provide an album ID for this track.";
      return;
    }
    await openAlbum(albumId);
  }

  function backFromDetail(): void {
    detailRequestId += 1;
    loadingDetail = false;
    if (view === "album" && albumParentArtist) {
      view = "artist";
      selectedAlbum = null;
      albumTracks = [];
      return;
    }
    view = detailOrigin;
    selectedArtist = null;
    artistAlbums = [];
    artistTracks = [];
    selectedAlbum = null;
    albumParentArtist = null;
    albumTracks = [];
  }

  async function loadMoreArtistAlbums(): Promise<void> {
    if (!selectedArtist || loadingMoreAlbums || !artistAlbumsHaveMore) return;
    const artistId = selectedArtist.id;
    loadingMoreAlbums = true;
    try {
      const page = await spotify.getArtistAlbums(artistId, artistAlbums.length);
      if (view !== "artist" || selectedArtist?.id !== artistId) return;
      artistAlbums = [...artistAlbums, ...page.items];
      artistAlbumsHaveMore = page.hasMore;
    } catch (error) {
      if (view !== "artist" || selectedArtist?.id !== artistId) return;
      errorMessage = `Could not load more albums: ${String(error)}`;
    } finally {
      loadingMoreAlbums = false;
    }
  }

  async function loadMoreArtistTracks(): Promise<void> {
    if (!selectedArtist || loadingMoreArtistTracks || !artistTracksHaveMore) return;
    const artistId = selectedArtist.id;
    loadingMoreArtistTracks = true;
    try {
      const page = await spotify.getArtistTopTracks(
        artistId,
        selectedArtist.name,
        artistTracksOffset,
      );
      if (view !== "artist" || selectedArtist?.id !== artistId) return;
      artistTracks = uniqueById([...artistTracks, ...page.items]).sort(
        (left, right) => (right.popularity ?? 0) - (left.popularity ?? 0),
      );
      artistTracksOffset += 10;
      artistTracksHaveMore = page.hasMore;
    } catch (error) {
      if (view !== "artist" || selectedArtist?.id !== artistId) return;
      errorMessage = `Could not load more artist tracks: ${String(error)}`;
    } finally {
      loadingMoreArtistTracks = false;
    }
  }

  function handleWindowPointerDown(event: PointerEvent): void {
      if (
        contextTrack &&
        event.target instanceof Element &&
        !event.target.closest(".track-context-menu")
      ) {
        contextTrack = null;
    }
  }

  async function loadMorePlaylists(): Promise<void> {
    if (loadingMorePlaylists || !playlistsHaveMore) return;
    loadingMorePlaylists = true;
    try {
      const page = await spotify.getPlaylists(playlists.length);
      playlists = [...playlists, ...page.items];
      playlistsHaveMore = page.hasMore;
    } catch (error) {
      errorMessage = `Could not load more playlists: ${String(error)}`;
    } finally {
      loadingMorePlaylists = false;
    }
  }

  async function searchSpotify(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const searchTerm = query.trim();
    if (!searchTerm || !connected) return;

    searching = true;
    errorMessage = "";
    view = "discover";
    selectedPlaylist = null;
    results = [];
    searchArtists = [];
    searchAlbums = [];
    searchPlaylists = [];
    searchShows = [];
    searchEpisodes = [];
    try {
      const [catalogResult, podcastResult] = await Promise.allSettled([
        spotify.searchCatalog(searchTerm),
        spotify.searchPodcasts(searchTerm),
      ]);
      if (catalogResult.status === "rejected") throw catalogResult.reason;
      const catalog = catalogResult.value;
      results = catalog.tracks;
      searchArtists = catalog.artists;
      searchAlbums = catalog.albums;
      const matchedUserPlaylists = playlists.filter((playlist) =>
        playlist.name.toLocaleLowerCase().includes(searchTerm.toLocaleLowerCase()),
      );
      searchPlaylists = uniqueById([
        ...catalog.playlists,
        ...matchedUserPlaylists,
      ]);
      searchCategory = "tracks";
      if (podcastResult.status === "fulfilled") {
        searchShows = podcastResult.value.shows;
        searchEpisodes = podcastResult.value.episodes;
      } else {
        searchShows = [];
        searchEpisodes = [];
        errorMessage = `Podcast search failed: ${String(podcastResult.reason)}`;
      }
      searchCategory =
        results.length > 0 ? "tracks"
        : searchArtists.length > 0 ? "artists"
        : searchAlbums.length > 0 ? "albums"
        : searchPlaylists.length > 0 ? "playlists"
        : "podcasts";
    } catch (error) {
      errorMessage = `Spotify search failed: ${String(error)}`;
    } finally {
      searching = false;
    }
  }

  async function selectPlaylist(playlist: SpotifyPlaylist): Promise<void> {
    loadingTracks = true;
    errorMessage = "";
    try {
      const page = await spotify.getPlaylistTracks(playlist.id);
      selectedPlaylist = playlist;
      playlistTracks = page.items;
      collectionHasMore = page.hasMore;
      collectionTotal = page.total;
      view = "playlist";
    } catch (error) {
      errorMessage = `Could not open playlist: ${String(error)}`;
    } finally {
      loadingTracks = false;
    }
  }

  async function loadLikedTracks(): Promise<void> {
    loadingTracks = true;
    errorMessage = "";
    try {
      const page = await spotify.getSavedTracks();
      savedTracks = page.items;
      likedTrackIds = page.items.map((track) => track.id);
      collectionHasMore = page.hasMore;
      collectionTotal = page.total;
      selectedPlaylist = null;
      view = "liked";
    } catch (error) {
      errorMessage = `Could not load liked songs: ${String(error)}`;
    } finally {
      loadingTracks = false;
    }
  }

  async function loadMoreTracks(): Promise<void> {
    if (loadingTracks || !collectionHasMore) return;
    loadingTracks = true;
    try {
      const page: SpotifyPage<SpotifyTrack> =
        view === "liked"
          ? await spotify.getSavedTracks(savedTracks.length)
          : selectedPlaylist
            ? await spotify.getPlaylistTracks(
                selectedPlaylist.id,
                playlistTracks.length,
              )
            : { items: [], total: 0, hasMore: false };

      if (view === "liked") {
        savedTracks = [...savedTracks, ...page.items];
        likedTrackIds = [...likedTrackIds, ...page.items.map((track) => track.id)];
      } else {
        playlistTracks = [...playlistTracks, ...page.items];
      }
      collectionHasMore = page.hasMore;
    } catch (error) {
      errorMessage = `Could not load more tracks: ${String(error)}`;
    } finally {
      loadingTracks = false;
    }
  }

  function showDiscover(): void {
    view = "discover";
    selectedPlaylist = null;
  }

  async function playTrack(
    track: SpotifyTrack,
    index: number,
    tracks = activeTracks,
  ): Promise<void> {
    errorMessage = "";
    try {
      await spotify.playTracks(tracks, index);
      duration = track.duration_ms / 1000;
      position = 0;
      playing = true;
      selectCurrentTrack(track);
    } catch (error) {
      errorMessage = `Could not start playback: ${String(error)}`;
    }
  }

  async function togglePlayback(): Promise<void> {
    errorMessage = "";
    try {
      if (playing) {
        await spotify.pause();
        playing = false;
      } else {
        await spotify.resume();
        playing = true;
      }
    } catch (error) {
      errorMessage = `Playback command failed: ${String(error)}`;
    }
  }

  async function skipTrack(direction: "previous" | "next"): Promise<void> {
    errorMessage = "";
    try {
      if (direction === "previous") await spotify.previous();
      else await spotify.next();
    } catch (error) {
      errorMessage = `Could not change track: ${String(error)}`;
    }
  }

  async function toggleRepeat(): Promise<void> {
    const nextMode: RepeatMode =
      repeatMode === "off" ? "track" : repeatMode === "track" ? "queue" : "off";
    errorMessage = "";
    try {
      await spotify.setRepeat(nextMode);
      repeatMode = nextMode;
    } catch (error) {
      errorMessage = `Could not change repeat mode: ${String(error)}`;
    }
  }

  async function toggleShuffle(): Promise<void> {
    errorMessage = "";
    try {
      await spotify.setShuffle(!shuffleEnabled);
      shuffleEnabled = !shuffleEnabled;
    } catch (error) {
      errorMessage = `Could not change shuffle: ${String(error)}`;
    }
  }

  async function refreshLikedStatus(track: SpotifyTrack): Promise<void> {
    try {
      const saved = await spotify.isTrackSaved(track.id);
      if (currentTrack?.uri !== track.uri) return;
      currentTrackLiked = saved;
      likedTrackIds = currentTrackLiked
        ? [...new Set([...likedTrackIds, track.id])]
        : likedTrackIds.filter((id) => id !== track.id);
    } catch (error) {
      if (currentTrack?.uri === track.uri) {
        errorMessage = `Could not check liked status: ${String(error)}`;
      }
    }
  }

  async function toggleLike(track: SpotifyTrack | null): Promise<void> {
    if (!track || savingLike) return;
    errorMessage = "";
    savingLike = true;
    try {
      const isSaved = currentTrack?.uri === track.uri
        ? currentTrackLiked
        : await spotify.isTrackSaved(track.id);
      const nextValue = !isSaved;
      await spotify.setTrackSaved(track.id, nextValue);
      if (currentTrack?.uri === track.uri) currentTrackLiked = nextValue;
      likedTrackIds = nextValue
        ? [...new Set([...likedTrackIds, track.id])]
        : likedTrackIds.filter((id) => id !== track.id);
      if (view === "liked" && !nextValue) {
        savedTracks = savedTracks.filter((item) => item.id !== track.id);
        collectionTotal = Math.max(0, collectionTotal - 1);
      }
      noticeMessage = nextValue ? "Added to Liked Songs" : "Removed from Liked Songs";
      window.setTimeout(() => (noticeMessage = ""), 2600);
    } catch (error) {
      errorMessage = `Could not update liked songs: ${String(error)}`;
    } finally {
      savingLike = false;
    }
  }

  async function addToPlaylist(playlist: SpotifyPlaylist): Promise<void> {
    const track = playlistMenuTrack ?? currentTrack;
    if (!track || addingToPlaylist) return;
    errorMessage = "";
    addingToPlaylist = true;
    try {
      await spotify.addTrackToPlaylist(playlist.id, track.uri);
      playlistMenuOpen = false;
      playlistMenuTrack = null;
      noticeMessage = `Added to ${playlist.name}`;
      window.setTimeout(() => (noticeMessage = ""), 2600);
    } catch (error) {
      errorMessage = `Could not add track to playlist: ${String(error)}`;
    } finally {
      addingToPlaylist = false;
    }
  }

  async function changeVolume(event: Event): Promise<void> {
    if (!(event.currentTarget instanceof HTMLInputElement)) return;
    volume = Number(event.currentTarget.value);
    if (!connected) return;
    try {
      await spotify.setVolume(volume);
    } catch (error) {
      errorMessage = `Could not change volume: ${String(error)}`;
    }
  }

  async function seek(event: Event): Promise<void> {
    if (!(event.currentTarget instanceof HTMLInputElement)) return;
    await seekToPosition(Number(event.currentTarget.value));
  }

  async function seekToPosition(nextPosition: number): Promise<void> {
    if (!deviceReady || duration <= 0 || !Number.isFinite(nextPosition)) return;
    const seekPositionMs = Math.min(
      Math.max(0, nextPosition * 1000),
      Math.max(0, duration * 1000 - 1),
    );
    try {
      await spotify.seek(seekPositionMs);
      position = seekPositionMs / 1000;
    } catch (error) {
      errorMessage = `Could not seek: ${String(error)}`;
    }
  }

  async function seekToLyric(line: LyricLine): Promise<void> {
    await seekToPosition(line.timeMs / 1000);
  }

  async function refreshPlaybackState(): Promise<void> {
    try {
      applyPlaybackState(await spotify.currentState());
    } catch (error) {
      errorMessage = `Could not read playback state: ${String(error)}`;
    }
  }

  function reportPlaybackError(message: string): void {
    deviceReady = false;
    playbackConnecting = false;
    errorMessage = playbackCspError
      ? `${message} (${playbackCspError})`
      : message;
  }

  function handleSecurityPolicyViolation(
    event: SecurityPolicyViolationEvent,
  ): void {
    if (!/spotify|scdn\.co/i.test(event.blockedURI)) return;
    playbackCspError =
      `${event.effectiveDirective} blocked ${event.blockedURI}`;
    errorMessage = `Spotify resource blocked by app security policy: ${playbackCspError}`;
  }

  async function runWindowAction(
    action: "minimize" | "toggleMaximize" | "close",
  ): Promise<void> {
    if (!appWindow) return;
    try {
      if (action === "minimize") await appWindow.minimize();
      else if (action === "toggleMaximize") await appWindow.toggleMaximize();
      else await appWindow.close();
    } catch (error) {
      errorMessage = `Window control failed: ${String(error)}`;
    }
  }

  function coverFor(track: SpotifyTrack | null): string {
    return track?.album.images[0]?.url ?? "";
  }

  function closeOverlays(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      closePlayerPanel();
      playlistMenuOpen = false;
      playlistMenuTrack = null;
      settingsOpen = false;
      contextTrack = null;
    }
  }

  $effect(() => {
    const index = activeLyricIndex;
    if (index < 0 || !lyricsContainer) return;
    requestAnimationFrame(() => {
      const line = lyricsContainer.querySelector<HTMLElement>(
        `[data-lyric-index="${index}"]`,
      );
      if (!line || !lyricsContainer) return;
      lyricsContainer.scrollTo({
        top:
          line.offsetTop -
          lyricsContainer.clientHeight / 2 +
          line.clientHeight / 2,
        behavior: "smooth",
      });
    });
  });

  onMount(() => {
    window.addEventListener(
      "securitypolicyviolation",
      handleSecurityPolicyViolation,
    );
    void checkForAppUpdates();
    void restoreSpotifySession();
    const timer = window.setInterval(() => {
      if (connected && deviceReady) void refreshPlaybackState();
    }, 250);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener(
        "securitypolicyviolation",
        handleSecurityPolicyViolation,
      );
    };
  });
</script>

<svelte:head>
  <title>Rustify - Spotify Player</title>
  <meta name="description" content="A Spotify player for Windows." />
</svelte:head>
<svelte:window
  onkeydown={closeOverlays}
  onpointerdown={handleWindowPointerDown}
  onpointermove={handlePlayerPanelPointerMove}
  onpointerup={handlePlayerPanelPointerUp}
  onresize={handleWindowResize}
/>

<div
  class:with-player-panel={playerPanelOpen}
  class="app-shell"
  style={`--player-panel-width:${playerPanelOpen ? playerPanelWidth : 0}px`}
  inert={updateAvailable}
>
  <aside class="sidebar">
    <div class="brand">
      <span class="brand-mark">R</span>
      <span>rustify</span>
    </div>

    <nav class="main-nav" aria-label="Main navigation">
      <button
        class:active={view === "discover"}
        class="nav-item"
        type="button"
        onclick={showDiscover}
      >
        <span class="nav-icon">⌕</span> Discover
      </button>
      <button
        class:active={view === "liked"}
        class="nav-item"
        type="button"
        disabled={!connected}
        onclick={loadLikedTracks}
      >
        <span class="nav-icon">♥</span> Liked songs
      </button>
    </nav>

    <div class="sidebar-library-heading">
      <span>Your playlists</span>
      {#if loadingLibrary || loadingMorePlaylists}
        <span class="subtle-spinner" aria-label="Loading playlists"></span>
      {/if}
    </div>
    <div class="playlist-sidebar-list">
      {#if !connected}
        <p class="sidebar-hint">Connect Spotify to see your playlists.</p>
      {:else if playlists.length === 0 && !loadingLibrary}
        <p class="sidebar-hint">No playlists found.</p>
      {/if}
      {#each playlists as playlist (playlist.id)}
        <button
          class:active={selectedPlaylist?.id === playlist.id}
          class="playlist-nav-item"
          type="button"
          onclick={() => selectPlaylist(playlist)}
        >
          {#if playlist.images[0]?.url}
            <img src={playlist.images[0].url} alt="" />
          {:else}
            <span class="playlist-nav-placeholder">♫</span>
          {/if}
          <span>{playlist.name}</span>
        </button>
      {/each}
      {#if playlistsHaveMore}
        <button
          class="load-more-link"
          type="button"
          disabled={loadingMorePlaylists}
          onclick={loadMorePlaylists}
        >
          {loadingMorePlaylists ? "Loading…" : "Show more"}
        </button>
      {/if}
    </div>

    <div class="sidebar-note">
      <span class="eyebrow">YOUR ACCOUNT</span>
      <p>{connected ? "Spotify connected" : "Not connected"}</p>
      <span class="muted">
        {deviceReady
          ? "Playback ready"
          : playbackConnecting
            ? "Connecting playback…"
            : connected
              ? "Playback unavailable"
              : "Premium required to play"}
      </span>
    </div>
    <div class="sidebar-footer">Windows desktop</div>
  </aside>

  <main class="main-content">
    <header class="topbar">
      <div class="window-context" data-tauri-drag-region>
        rustify <span>/</span> Spotify
      </div>
      <div class="account-area">
        {#if connected && profile}
          <button
            class="profile-chip"
            type="button"
            title="Open your Spotify profile in the browser"
            disabled={!profile.id}
            onclick={openSpotifyProfile}
          >
            {#if profile.images[0]?.url}
              <img src={profile.images[0].url} alt="" />
            {:else}
              <span class="profile-fallback">
                {profile.displayName.slice(0, 1).toUpperCase()}
              </span>
            {/if}
            <span class="profile-name">{profile.displayName}</span>
          </button>
        {:else if !connected}
          <button
            class="connect-small"
            type="button"
            disabled={connecting}
            onclick={() => connectSpotify()}
          >
            {connecting ? "Connecting…" : "Connect Spotify"}
          </button>
        {/if}
        <button
          class="settings-button"
          type="button"
          aria-label="Application settings"
          title="Settings"
          onclick={() => (settingsOpen = true)}
        >⚙</button>
      </div>
    </header>

    <section class="workspace-heading">
      <div>
        <p class="eyebrow">
          {view === "playlist" || view === "liked"
            ? "YOUR LIBRARY"
            : view === "artist"
              ? "ARTIST"
              : view === "album"
                ? "ALBUM"
                : "NOW PLAYING"}
        </p>
        <h1>
          {view === "playlist" && selectedPlaylist
            ? selectedPlaylist.name
            : view === "artist"
              ? selectedArtist?.name ?? "Artist"
              : view === "album"
                ? selectedAlbum?.name ?? "Album"
                : view === "liked"
                  ? "Liked songs"
                  : "Music, in focus."}
        </h1>
      </div>
      {#if connected}
        <form class="spotify-search" onsubmit={searchSpotify}>
          <span aria-hidden="true">⌕</span>
          <input
            aria-label="Search Spotify"
            bind:value={query}
            placeholder="Search songs, artists, albums, playlists, podcasts"
            disabled={searching}
          />
          <button type="submit" disabled={searching || !query.trim()}>
            {searching ? "…" : "Search"}
          </button>
        </form>
      {/if}
    </section>

    {#if errorMessage}
      <p class="error-message" role="alert">{errorMessage}</p>
    {/if}
    {#if updateCheckError}
      <p class="error-message" role="alert">{updateCheckError}</p>
    {/if}

    {#if view !== "artist" && view !== "album"}
    <section class="player-stage" aria-label="Now playing">
      <div class="track-hero">
        {#if coverFor(currentTrack)}
          <div
            class="album-art-button"
            aria-hidden="true"
          >
            <img src={coverFor(currentTrack)} alt="Album artwork" />
          </div>
        {:else}
          <div class="album-art-empty">♫</div>
        {/if}
        <div class="hero-track-details">
          <p class="eyebrow">CURRENT TRACK</p>
          <h2>{currentTrack?.name ?? "Choose a track to begin"}</h2>
          <p class="hero-artist">
            {currentTrack?.artists.map((artist) => artist.name).join(", ") ??
              "Your Spotify library is ready"}
          </p>
          {#if currentTrack?.album.name}
            <p class="hero-album">{currentTrack.album.name}</p>
          {/if}
        </div>

        <div class="hero-actions">
          <button
            class:liked={currentTrackLiked}
            class="icon-action like-action"
            type="button"
            aria-label={currentTrackLiked ? "Unlike track" : "Like track"}
            title={currentTrackLiked ? "Remove from Liked Songs" : "Add to Liked Songs"}
            disabled={!currentTrack || savingLike}
            onclick={() => toggleLike(currentTrack)}
          >{currentTrackLiked ? "♥" : "♡"}</button>
          <div class="playlist-action">
            <button
              class="add-playlist-button"
              type="button"
              disabled={!currentTrack || playlists.length === 0 || addingToPlaylist}
              aria-expanded={playlistMenuOpen}
              onclick={() => {
                playlistMenuTrack = currentTrack;
                playlistMenuOpen = !playlistMenuOpen;
              }}
            >
              <span aria-hidden="true">＋</span> Add to playlist
            </button>
            {#if playlistMenuOpen}
              <div class="playlist-menu" role="menu" aria-label="Choose a playlist">
                {#each playlists as playlist (playlist.id)}
                  <button
                    type="button"
                    role="menuitem"
                    disabled={addingToPlaylist}
                    onclick={() => addToPlaylist(playlist)}
                  >
                    {playlist.name}
                  </button>
                {/each}
                {#if playlistsHaveMore}
                  <button type="button" role="menuitem" onclick={loadMorePlaylists}>
                    Load more playlists…
                  </button>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      </div>
    </section>
    {/if}

    {#if view === "artist"}
      <section class="entity-page" aria-label="Artist details">
        <button class="detail-back-button" type="button" onclick={backFromDetail}>
          <span aria-hidden="true">←</span> Back to music
        </button>
        {#if loadingDetail && !selectedArtist}
          <div class="entity-loading">Loading artist…</div>
        {:else if selectedArtist}
          <div class="artist-hero">
            {#if selectedArtist.images[0]?.url}
              <img class="artist-portrait" src={selectedArtist.images[0].url} alt="" />
            {:else}
              <div class="artist-portrait artist-portrait-empty">♫</div>
            {/if}
            <div class="artist-copy">
              <p class="eyebrow">SPOTIFY ARTIST</p>
              <h2>{selectedArtist.name}</h2>
              {#if selectedArtist.followers > 0}
                <p>{selectedArtist.followers.toLocaleString()} monthly listeners</p>
              {/if}
              {#if selectedArtist.genres.length > 0}
                <div class="artist-genres">
                  {#each selectedArtist.genres.slice(0, 5) as genre (genre)}
                    <span>{genre}</span>
                  {/each}
                </div>
              {/if}
            </div>
          </div>

          <div class="entity-section-heading artist-track-heading">
            <div>
              <p class="eyebrow">POPULARITY</p>
              <h2>Popular tracks</h2>
            </div>
            <span>{artistTracks.length} tracks · Spotify popularity</span>
          </div>
          {#if artistTracks.length > 0}
            <div class="track-list album-track-list artist-track-list">
              {#each artistTracks as track, index (track.uri)}
                <button
                  class:current={currentTrack?.uri === track.uri}
                  class="track-row"
                  type="button"
                  disabled={!deviceReady}
                  onclick={() => playTrack(track, index)}
                  oncontextmenu={(event) => openTrackContextMenu(event, track)}
                >
                  <span class="album-track-number">{index + 1}</span>
                  <span class="row-track-name">
                    <strong>{track.name}</strong>
                    <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                  </span>
                  <span class="row-popularity">
                    {track.popularity === undefined ? "—" : `${track.popularity}/100`}
                  </span>
                  <span class="row-play" aria-hidden="true">▶</span>
                </button>
              {/each}
            </div>
          {:else if !loadingDetail}
            <div class="entity-empty">No artist tracks were returned by Spotify.</div>
          {/if}
          {#if artistTracksHaveMore}
            <button
              class="load-more-tracks"
              type="button"
              disabled={loadingMoreArtistTracks}
              onclick={loadMoreArtistTracks}
            >
              {loadingMoreArtistTracks ? "Loading…" : "Load more tracks"}
            </button>
          {/if}

          <div class="entity-section-heading">
            <div>
              <p class="eyebrow">DISCOVER</p>
              <h2>Albums & singles</h2>
            </div>
            <span>{artistAlbums.length} releases</span>
          </div>
          {#if artistAlbums.length > 0}
            <div class="album-grid">
              {#each artistAlbums as album (album.id)}
                <button
                  class="album-card"
                  type="button"
                  onclick={() => openAlbum(album.id, selectedArtist)}
                >
                  {#if album.images[0]?.url}
                    <img src={album.images[0].url} alt="" />
                  {:else}
                    <span class="album-card-placeholder">♫</span>
                  {/if}
                  <strong>{album.name}</strong>
                  <span>{album.releaseDate.slice(0, 4)} · {album.albumType}</span>
                </button>
              {/each}
            </div>
          {:else if !loadingDetail}
            <div class="entity-empty">No releases found for this artist.</div>
          {/if}
          {#if artistAlbumsHaveMore}
            <button
              class="load-more-tracks"
              type="button"
              disabled={loadingMoreAlbums}
              onclick={loadMoreArtistAlbums}
            >
              {loadingMoreAlbums ? "Loading…" : "Load more albums"}
            </button>
          {/if}
        {/if}
      </section>
    {:else if view === "album"}
      <section class="entity-page" aria-label="Album details">
        <button class="detail-back-button" type="button" onclick={backFromDetail}>
          <span aria-hidden="true">←</span>
          {albumParentArtist ? `Back to ${albumParentArtist.name}` : "Back to music"}
        </button>
        {#if loadingDetail && !selectedAlbum}
          <div class="entity-loading">Loading album…</div>
        {:else if selectedAlbum}
          <div class="album-hero">
            {#if selectedAlbum.images[0]?.url}
              <img src={selectedAlbum.images[0].url} alt="" />
            {:else}
              <span class="album-hero-placeholder">♫</span>
            {/if}
            <div class="album-copy">
              <p class="eyebrow">{selectedAlbum.albumType || "ALBUM"}</p>
              <h2>{selectedAlbum.name}</h2>
              <div class="album-artists">
                {#each selectedAlbum.artists as artist, index (artist.id ?? artist.name)}
                  {#if artist.id}
                    <button
                      type="button"
                      onclick={() => {
                        if (artist.id) void openArtist(artist.id);
                      }}
                    >
                      {artist.name}
                    </button>
                  {:else}
                    <span>{artist.name}</span>
                  {/if}
                  {#if index < selectedAlbum.artists.length - 1}<span>·</span>{/if}
                {/each}
              </div>
              <p>
                {selectedAlbum.releaseDate}
                {selectedAlbum.totalTracks > 0
                  ? ` · ${selectedAlbum.totalTracks} tracks`
                  : ""}
              </p>
            </div>
          </div>

          <div class="entity-section-heading album-track-heading">
            <div>
              <p class="eyebrow">TRACKLIST</p>
              <h2>On this release</h2>
            </div>
            <span>{albumTracks.length} tracks</span>
          </div>
          {#if loadingDetail && albumTracks.length === 0}
            <div class="entity-loading">Loading tracks…</div>
          {:else if albumTracks.length > 0}
            <div class="track-list album-track-list">
              {#each albumTracks as track, index (track.uri)}
                <button
                  class:current={currentTrack?.uri === track.uri}
                  class="track-row"
                  type="button"
                  disabled={!deviceReady}
                  onclick={() => playTrack(track, index)}
                  oncontextmenu={(event) => openTrackContextMenu(event, track)}
                >
                  <span class="album-track-number">{index + 1}</span>
                  <span class="row-track-name">
                    <strong>{track.name}</strong>
                    <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                  </span>
                  <span class="row-duration">{formatTime(track.duration_ms / 1000)}</span>
                  <span class="row-play" aria-hidden="true">▶</span>
                </button>
              {/each}
            </div>
          {:else}
            <div class="entity-empty">No tracks are available for this album.</div>
          {/if}
        {/if}
      </section>
    {:else if view === "discover" && (hasSearchResults || searching)}
      <section class="collection-section" aria-label="Spotify search results">
        <div class="collection-heading">
          <div>
            <p class="eyebrow">SPOTIFY</p>
            <h2>Search results</h2>
          </div>
        </div>

        {#if searching}
          <div class="collection-empty">Searching Spotify…</div>
        {:else}
          <div class="search-tabs" role="tablist" aria-label="Search result types">
            <button
              class:active={searchCategory === "tracks"}
              type="button"
              role="tab"
              aria-selected={searchCategory === "tracks"}
              disabled={results.length === 0}
              onclick={() => (searchCategory = "tracks")}
            >Tracks <span>{results.length}</span></button>
            <button
              class:active={searchCategory === "artists"}
              type="button"
              role="tab"
              aria-selected={searchCategory === "artists"}
              disabled={searchArtists.length === 0}
              onclick={() => (searchCategory = "artists")}
            >Artists <span>{searchArtists.length}</span></button>
            <button
              class:active={searchCategory === "albums"}
              type="button"
              role="tab"
              aria-selected={searchCategory === "albums"}
              disabled={searchAlbums.length === 0}
              onclick={() => (searchCategory = "albums")}
            >Albums <span>{searchAlbums.length}</span></button>
            <button
              class:active={searchCategory === "playlists"}
              type="button"
              role="tab"
              aria-selected={searchCategory === "playlists"}
              disabled={searchPlaylists.length === 0}
              onclick={() => (searchCategory = "playlists")}
            >Playlists <span>{searchPlaylists.length}</span></button>
            <button
              class:active={searchCategory === "podcasts"}
              type="button"
              role="tab"
              aria-selected={searchCategory === "podcasts"}
              disabled={searchShows.length + searchEpisodes.length === 0}
              onclick={() => (searchCategory = "podcasts")}
            >Podcasts <span>{searchShows.length + searchEpisodes.length}</span></button>
          </div>

          {#if searchCategory === "tracks"}
            {#if results.length > 0}
              <div class="track-list">
                {#each results as track, index (track.uri)}
                  <button
                    class:current={currentTrack?.uri === track.uri}
                    class="track-row"
                    type="button"
                    disabled={!deviceReady}
                    onclick={() => playTrack(track, index)}
                    oncontextmenu={(event) => openTrackContextMenu(event, track)}
                  >
                    {#if track.album.images[0]?.url}
                      <img class="row-art" src={track.album.images[0].url} alt="" />
                    {:else}
                      <span class="row-art row-art-placeholder">♫</span>
                    {/if}
                    <span class="row-track-name">
                      <strong>{track.name}</strong>
                      <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                    </span>
                    <span class="row-album">{track.album.name}</span>
                    <span class="row-duration">{formatTime(track.duration_ms / 1000)}</span>
                    <span class="row-like" aria-label="Liked">
                      {likedTrackIds.includes(track.id) ? "♥" : ""}
                    </span>
                    <span class="row-play" aria-hidden="true">▶</span>
                  </button>
                {/each}
              </div>
            {:else}
              <div class="collection-empty">No tracks matched this search.</div>
            {/if}
          {:else if searchCategory === "artists"}
            {#if searchArtists.length > 0}
              <div class="catalog-grid">
                {#each searchArtists as artist (artist.id)}
                  <button
                    class="catalog-card"
                    type="button"
                    onclick={() => openArtist(artist.id)}
                  >
                    {#if artist.images[0]?.url}
                      <img class="catalog-artist-image" src={artist.images[0].url} alt="" />
                    {:else}
                      <span class="catalog-placeholder">♫</span>
                    {/if}
                    <strong>{artist.name}</strong>
                    <span>Artist</span>
                  </button>
                {/each}
              </div>
            {:else}
              <div class="collection-empty">No artists matched this search.</div>
            {/if}
          {:else if searchCategory === "albums"}
            {#if searchAlbums.length > 0}
              <div class="catalog-grid">
                {#each searchAlbums as album (album.id)}
                  <button
                    class="catalog-card"
                    type="button"
                    onclick={() => openAlbum(album.id)}
                  >
                    {#if album.images[0]?.url}
                      <img src={album.images[0].url} alt="" />
                    {:else}
                      <span class="catalog-placeholder">♫</span>
                    {/if}
                    <strong>{album.name}</strong>
                    <span>{album.artists.map((artist) => artist.name).join(", ")}</span>
                  </button>
                {/each}
              </div>
            {:else}
              <div class="collection-empty">No albums matched this search.</div>
            {/if}
          {:else if searchCategory === "playlists"}
            {#if searchPlaylists.length > 0}
              <div class="catalog-grid">
                {#each searchPlaylists as playlist (playlist.id)}
                  <button
                    class="catalog-card"
                    type="button"
                    onclick={() => selectPlaylist(playlist)}
                  >
                    {#if playlist.images[0]?.url}
                      <img src={playlist.images[0].url} alt="" />
                    {:else}
                      <span class="catalog-placeholder">♫</span>
                    {/if}
                    <strong>{playlist.name}</strong>
                    <span>{playlist.trackCount} tracks · {playlist.ownerName}</span>
                  </button>
                {/each}
              </div>
            {:else}
              <div class="collection-empty">No playlists matched this search.</div>
            {/if}
          {:else}
            {#if searchShows.length > 0}
              <div class="catalog-grid">
                {#each searchShows as show (show.id)}
                  <button
                    class="catalog-card"
                    type="button"
                    onclick={() => openSpotifyWebsite(`https://open.spotify.com/show/${show.id}`)}
                  >
                    {#if show.images[0]?.url}
                      <img src={show.images[0].url} alt="" />
                    {:else}
                      <span class="catalog-placeholder">♫</span>
                    {/if}
                    <strong>{show.name}</strong>
                    <span>{show.publisher || "Podcast"} · {show.totalEpisodes} episodes</span>
                  </button>
                {/each}
              </div>
            {/if}
            {#if searchEpisodes.length > 0}
              <div class="catalog-grid episode-grid">
                {#each searchEpisodes as episode (episode.id)}
                  <button
                    class="catalog-card"
                    type="button"
                    onclick={() => openSpotifyWebsite(`https://open.spotify.com/episode/${episode.id}`)}
                  >
                    {#if episode.images[0]?.url}
                      <img src={episode.images[0].url} alt="" />
                    {:else}
                      <span class="catalog-placeholder">♫</span>
                    {/if}
                    <strong>{episode.name}</strong>
                    <span>{episode.showName} · {formatTime(episode.duration_ms / 1000)}</span>
                  </button>
                {/each}
              </div>
            {/if}
            {#if searchShows.length === 0 && searchEpisodes.length === 0}
              <div class="collection-empty">No podcasts matched this search.</div>
            {/if}
          {/if}
        {/if}
      </section>
    {:else if view !== "discover"}
      <section class="collection-section" aria-label={collectionHeading}>
        <div class="collection-heading">
          <div>
            <p class="eyebrow">
              {view === "discover" ? "SPOTIFY" : "YOUR LIBRARY"}
            </p>
            <h2>{collectionHeading}</h2>
          </div>
          {#if view !== "discover"}
            <span>{collectionTotal} tracks</span>
          {/if}
        </div>

        {#if loadingTracks && activeTracks.length === 0}
          <div class="collection-empty">Loading your music…</div>
        {:else if activeTracks.length === 0}
          <div class="collection-empty">
            {view === "discover"
              ? "Search Spotify to find something to play."
              : "Nothing here yet."}
          </div>
        {:else}
          <div class="track-list">
            {#each activeTracks as track, index (track.uri)}
              <button
                class:current={currentTrack?.uri === track.uri}
                class="track-row"
                type="button"
                disabled={!deviceReady}
                onclick={() => playTrack(track, index)}
                oncontextmenu={(event) => openTrackContextMenu(event, track)}
              >
                {#if track.album.images[0]?.url}
                  <img class="row-art" src={track.album.images[0].url} alt="" />
                {:else}
                  <span class="row-art row-art-placeholder">♫</span>
                {/if}
                <span class="row-track-name">
                  <strong>{track.name}</strong>
                  <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                </span>
                <span class="row-album">{track.album.name}</span>
                <span class="row-duration">{formatTime(track.duration_ms / 1000)}</span>
                <span class="row-like" aria-label="Liked">
                  {likedTrackIds.includes(track.id) ? "♥" : ""}
                </span>
                <span class="row-play" aria-hidden="true">▶</span>
              </button>
            {/each}
          </div>
          {#if collectionHasMore}
            <button
              class="load-more-tracks"
              type="button"
              disabled={loadingTracks}
              onclick={loadMoreTracks}
            >
              {loadingTracks ? "Loading…" : "Load more tracks"}
            </button>
          {/if}
        {/if}
      </section>
    {:else}
      <section class="discover-section" aria-label="Personalized Discover">
        <div class="collection-heading">
          <div>
            <p class="eyebrow">BASED ON YOUR LISTENING</p>
            <h2>Made for you</h2>
          </div>
        </div>
        {#if !connected}
          <div class="collection-empty">Connect Spotify to get personalized picks.</div>
        {:else if loadingDiscover}
          <div class="collection-empty">Finding music based on your Spotify listening…</div>
        {:else if discoverError}
          <p class="error-message" role="alert">{discoverError}</p>
        {/if}

        {#if personalTopArtists.length > 0}
          <div class="entity-section-heading">
            <div>
              <p class="eyebrow">YOUR LISTENING PROFILE</p>
              <h2>Top artists</h2>
            </div>
            <span>Last 6 months</span>
          </div>
          <div class="catalog-grid">
            {#each personalTopArtists.slice(0, 6) as artist (artist.id)}
              <button
                class="catalog-card"
                type="button"
                onclick={() => openArtist(artist.id)}
              >
                {#if artist.images[0]?.url}
                  <img class="catalog-artist-image" src={artist.images[0].url} alt="" />
                {:else}
                  <span class="catalog-placeholder">♫</span>
                {/if}
                <strong>{artist.name}</strong>
                <span>From your listening</span>
              </button>
            {/each}
          </div>
        {/if}

        {#if personalTopTracks.length > 0}
          <div class="entity-section-heading">
            <div>
              <p class="eyebrow">YOUR LISTENING PROFILE</p>
              <h2>Top tracks</h2>
            </div>
            <span>Last 6 months</span>
          </div>
          <div class="track-list">
            {#each personalTopTracks as track, index (track.uri)}
              <button
                class:current={currentTrack?.uri === track.uri}
                class="track-row"
                type="button"
                disabled={!deviceReady}
                onclick={() => playTrack(track, index, personalTopTracks)}
                oncontextmenu={(event) => openTrackContextMenu(event, track)}
              >
                {#if track.album.images[0]?.url}
                  <img class="row-art" src={track.album.images[0].url} alt="" />
                {:else}
                  <span class="row-art row-art-placeholder">♫</span>
                {/if}
                <span class="row-track-name">
                  <strong>{track.name}</strong>
                  <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                </span>
                <span class="row-album">{track.album.name}</span>
                <span class="row-duration">{formatTime(track.duration_ms / 1000)}</span>
                <span class="row-like" aria-label="Liked">
                  {likedTrackIds.includes(track.id) ? "♥" : ""}
                </span>
                <span class="row-play" aria-hidden="true">▶</span>
              </button>
            {/each}
          </div>
        {/if}

        {#if discoverSuggestions}
          {#if discoverSuggestions.tracks.length > 0}
            <div class="entity-section-heading">
              <div>
                <p class="eyebrow">FROM YOUR TOP ARTISTS</p>
                <h2>Tracks to explore</h2>
              </div>
              <span>Popular on Spotify</span>
            </div>
            <div class="track-list">
              {#each discoverSuggestions.tracks as track, index (track.uri)}
                <button
                  class:current={currentTrack?.uri === track.uri}
                  class="track-row"
                  type="button"
                  disabled={!deviceReady}
                  onclick={() => playTrack(track, index, discoverSuggestions?.tracks ?? [])}
                  oncontextmenu={(event) => openTrackContextMenu(event, track)}
                >
                  {#if track.album.images[0]?.url}
                    <img class="row-art" src={track.album.images[0].url} alt="" />
                  {:else}
                    <span class="row-art row-art-placeholder">♫</span>
                  {/if}
                  <span class="row-track-name">
                    <strong>{track.name}</strong>
                    <small>{track.artists.map((artist) => artist.name).join(", ")}</small>
                  </span>
                  <span class="row-album">{track.album.name}</span>
                  <span class="row-duration">{formatTime(track.duration_ms / 1000)}</span>
                  <span class="row-like" aria-label="Liked">
                    {likedTrackIds.includes(track.id) ? "♥" : ""}
                  </span>
                  <span class="row-play" aria-hidden="true">▶</span>
                </button>
              {/each}
            </div>
          {/if}

          {#if discoverSuggestions.albums.length > 0}
            <div class="entity-section-heading">
              <div>
                <p class="eyebrow">FROM ARTISTS YOU LISTEN TO</p>
                <h2>Albums</h2>
              </div>
            </div>
            <div class="catalog-grid">
              {#each discoverSuggestions.albums as album (album.id)}
                <button
                  class="catalog-card"
                  type="button"
                  onclick={() => openAlbum(album.id)}
                >
                  {#if album.images[0]?.url}
                    <img src={album.images[0].url} alt="" />
                  {:else}
                    <span class="catalog-placeholder">♫</span>
                  {/if}
                  <strong>{album.name}</strong>
                  <span>{album.artists.map((artist) => artist.name).join(", ")}</span>
                </button>
              {/each}
            </div>
          {/if}

          {#if discoverSuggestions.playlists.length > 0}
            <div class="entity-section-heading">
              <div>
                <p class="eyebrow">PUBLIC PLAYLISTS</p>
                <h2>Playlists to explore</h2>
              </div>
            </div>
            <div class="catalog-grid">
              {#each discoverSuggestions.playlists as playlist (playlist.id)}
                <button
                  class="catalog-card"
                  type="button"
                  onclick={() => selectPlaylist(playlist)}
                >
                  {#if playlist.images[0]?.url}
                    <img src={playlist.images[0].url} alt="" />
                  {:else}
                    <span class="catalog-placeholder">♫</span>
                  {/if}
                  <strong>{playlist.name}</strong>
                  <span>{playlist.trackCount} tracks · {playlist.ownerName}</span>
                </button>
              {/each}
            </div>
          {/if}
        {/if}

        {#if !loadingDiscover && !discoverError && personalTopArtists.length === 0 && personalTopTracks.length === 0}
          <div class="collection-empty">
            Spotify has no listening history to personalize Discover yet.
          </div>
        {/if}
      </section>
    {/if}
    <footer class="main-footer">
      <span>RUSTIFY</span>
      <span>Spotify playback · lyrics via LRCLIB</span>
    </footer>
  </main>

  <div class="window-controls">
    <button
      type="button"
      aria-label="Minimize window"
      title="Minimize"
      onclick={() => runWindowAction("minimize")}
    >−</button>
    <button
      type="button"
      aria-label="Maximize window"
      title="Maximize"
      onclick={() => runWindowAction("toggleMaximize")}
    >□</button>
    <button
      class="close-window"
      type="button"
      aria-label="Close window"
      title="Close"
      onclick={() => runWindowAction("close")}
    >×</button>
  </div>

  {#if playerPanelOpen}
    <aside
      class="player-side-panel"
      aria-label="Lyrics and album artwork panel"
      style={`--player-panel-width:${playerPanelWidth}px`}
      transition:fade={{ duration: 180 }}
    >
      <div
        class="player-panel-resize-handle"
        role="slider"
        aria-label="Player panel width"
        aria-orientation="horizontal"
        aria-valuemin={getPlayerPanelWidthLimits().min}
        aria-valuemax={getPlayerPanelWidthLimits().max}
        aria-valuenow={playerPanelWidth}
        tabindex="0"
        onpointerdown={startPlayerPanelResize}
        onkeydown={handlePlayerPanelResizeKeydown}
      ></div>
      <header class="player-side-panel-header">
        <div>
          <h2>{lyricsVisible && artworkVisible ? "Now playing" : lyricsVisible ? "Lyrics" : currentTrack?.album.name ?? "No artwork"}</h2>
        </div>
        <button
          class="settings-close"
          type="button"
          aria-label="Close player panel"
          onclick={closePlayerPanel}
        >×</button>
      </header>

      <div class:two-panel-features={lyricsVisible && artworkVisible} class="player-panel-content">
      {#if lyricsVisible}
        <section class="lyrics-panel side-lyrics-panel" aria-label="Lyrics">
          <div class="lyrics-scroll" bind:this={lyricsContainer}>
            {#if !currentTrack}
              <div class="lyrics-empty">
                <span>♫</span>
                <p>Lyrics will appear here</p>
                <small>Play a track to follow along</small>
              </div>
            {:else if lyricsStatus === "loading"}
              <div class="lyrics-empty">
                <span class="subtle-spinner"></span>
                <p>Finding lyrics</p>
                <small>Matching title, artist and album</small>
              </div>
            {:else if lyricsStatus === "synced"}
              <div class="lyrics-content synced-lyrics">
                {#each lyricsLines as line, index (index)}
                  <button
                    class:active={index === activeLyricIndex}
                    class:passed={index < activeLyricIndex}
                    class="lyric-line"
                    data-lyric-index={index}
                    type="button"
                    title={`Seek to ${formatTime(line.timeMs / 1000)}`}
                    aria-label={`Seek to ${formatTime(line.timeMs / 1000)}: ${line.text}`}
                    disabled={!deviceReady}
                    onclick={() => seekToLyric(line)}
                  >{line.text}</button>
                {/each}
              </div>
            {:else if lyricsStatus === "plain"}
              <div class="lyrics-content plain-lyrics">
                {#each plainLyrics.split(/\r?\n/) as line, index (index)}
                  <p class="lyric-line">{line || "\u00a0"}</p>
                {/each}
              </div>
            {:else if lyricsStatus === "missing"}
              <div class="lyrics-empty">
                <span>♪</span>
                <p>Lyrics are not available</p>
                <small>There is no matching entry for this track yet.</small>
              </div>
            {:else if lyricsStatus === "error"}
              <div class="lyrics-empty">
                <span>!</span>
                <p>Could not load lyrics</p>
                <small>Check your connection and try another track.</small>
              </div>
            {:else}
              <div class="lyrics-empty">
                <span>♪</span>
                <p>Lyrics will appear here</p>
                <small>Play a track to follow along</small>
              </div>
            {/if}
          </div>
          <div class="lyrics-footer">Lyrics provided by LRCLIB</div>
        </section>
      {/if}
      {#if artworkVisible}
        <div class="artwork-panel">
          {#if coverFor(currentTrack)}
            <img src={coverFor(currentTrack)} alt={`${currentTrack?.name ?? "Track"} album artwork`} />
            <strong>{currentTrack?.name}</strong>
            <div class="artwork-artist-list">
              {#each currentTrack?.artists ?? [] as artist, index (artist.id)}
                {#if index > 0}<span>, </span>{/if}
                <button
                  type="button"
                  disabled={!artist.id}
                  onclick={() => openArtist(artist.id)}
                >{artist.name}</button>
              {/each}
            </div>
          {:else}
            <div class="collection-empty">Artwork will appear when a track is playing.</div>
          {/if}
        </div>
      {/if}
      </div>
    </aside>
  {/if}

  <section class="now-playing" aria-label="Spotify playback controls">
    <div class="mini-track">
      {#if coverFor(currentTrack)}
        <div class="mini-cover-button" aria-hidden="true">
          <img src={coverFor(currentTrack)} alt="" />
        </div>
      {:else}
        <div class="mini-cover-placeholder">♫</div>
      {/if}
      <div class="mini-track-details">
        <strong>{currentTrack?.name ?? "Nothing playing"}</strong>
        <span>
          {currentTrack?.artists.map((artist) => artist.name).join(", ") ??
            "Connect Spotify to begin"}
        </span>
      </div>
      <div class="playlist-action mini-playlist-action">
        <button
          class="mini-add-playlist"
          type="button"
          aria-label="Add current track to a playlist"
          title="Add to playlist"
          disabled={!currentTrack || playlists.length === 0 || addingToPlaylist}
          aria-expanded={playlistMenuOpen}
          onclick={() => {
            playlistMenuTrack = currentTrack;
            playlistMenuOpen = !playlistMenuOpen;
          }}
        >＋</button>
        {#if playlistMenuOpen}
          <div class="playlist-menu" role="menu" aria-label="Choose a playlist">
            {#each playlists as playlist (playlist.id)}
              <button
                type="button"
                role="menuitem"
                disabled={addingToPlaylist}
                onclick={() => addToPlaylist(playlist)}
              >{playlist.name}</button>
            {/each}
            {#if playlistsHaveMore}
              <button type="button" role="menuitem" onclick={loadMorePlaylists}>
                Load more playlists…
              </button>
            {/if}
          </div>
        {/if}
      </div>
      <button
        class:liked={currentTrackLiked}
        class="mini-like"
        type="button"
        aria-label={currentTrackLiked ? "Unlike track" : "Like track"}
        disabled={!currentTrack || savingLike}
        onclick={() => toggleLike(currentTrack)}
      >{currentTrackLiked ? "♥" : "♡"}</button>
    </div>

    <div class="transport">
      <button
        type="button"
        aria-label="Shuffle"
        title="Shuffle"
        class:active-control={shuffleEnabled}
        disabled={!deviceReady}
        onclick={toggleShuffle}
      >⤨</button>
      <button
        type="button"
        aria-label="Previous track"
        title="Previous track"
        disabled={!deviceReady}
        onclick={() => skipTrack("previous")}
      >|◀</button>
      <button
        class="play-button"
        type="button"
        aria-label={playing ? "Pause" : "Play"}
        title={playing ? "Pause" : "Play"}
        disabled={!deviceReady}
        onclick={togglePlayback}
      >{playing ? "Ⅱ" : "▶"}</button>
      <button
        type="button"
        aria-label="Next track"
        title="Next track"
        disabled={!deviceReady}
        onclick={() => skipTrack("next")}
      >▶|</button>
      <button
        type="button"
        aria-label={`Repeat ${repeatMode}`}
        title={`Repeat ${repeatMode}`}
        class:active-control={repeatMode !== "off"}
        disabled={!deviceReady}
        onclick={toggleRepeat}
      >{repeatMode === "track" ? "↻¹" : "↻"}</button>
      <div class="progress-area">
        <span>{formatTime(position)}</span>
        <input
          class="progress-track"
          aria-label="Playback position"
          type="range"
          min="0"
          max={duration || 0}
          step="1"
          value={Math.min(position, duration)}
          style={`--progress:${duration ? (position / duration) * 100 : 0}%`}
          disabled={!deviceReady || duration === 0}
          onchange={seek}
        />
        <span>{formatTime(duration)}</span>
      </div>
    </div>

    <div class="player-tools">
      <button
        class:active-panel-tool={lyricsVisible}
        class="player-panel-toggle lyrics-text-icon"
        type="button"
        aria-label="Show lyrics"
        title="Lyrics"
        aria-pressed={lyricsVisible}
        onclick={toggleLyricsPanel}
      >Тт</button>
      <button
        class:active-panel-tool={artworkVisible}
        class="player-panel-toggle"
        type="button"
        aria-label="Show album artwork"
        title="Album artwork"
        aria-pressed={artworkVisible}
        disabled={!currentTrack}
        onclick={toggleArtworkPanel}
      >▧</button>
      <label class="volume-control">
        <span aria-hidden="true">◖</span>
        <input
          aria-label="Volume"
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={volume}
          oninput={changeVolume}
        />
      </label>
    </div>
  </section>
</div>

{#if contextTrack}
  <div
    class="track-context-menu"
    role="menu"
    aria-label={`Actions for ${contextTrack.name}`}
    style={`left:${contextMenuX}px;top:${contextMenuY}px`}
  >
    <div class="context-menu-title">{contextTrack.name}</div>
    <button
      type="button"
      role="menuitem"
      onclick={openContextArtist}
    >Go to artist</button>
    <button
      type="button"
      role="menuitem"
      onclick={openContextAlbum}
    >Go to album</button>
    <button
      type="button"
      role="menuitem"
      onclick={() => {
        void toggleLike(contextTrack);
        contextTrack = null;
      }}
    >{currentTrack?.id === contextTrack.id && currentTrackLiked
      ? "Remove from Liked Songs"
      : "Add to Liked Songs"}</button>
    <button
      type="button"
      role="menuitem"
      onclick={() => {
        playlistMenuTrack = contextTrack;
        playlistMenuOpen = true;
        contextTrack = null;
      }}
    >Add to playlist…</button>
  </div>
{/if}

{#if updateAvailable && pendingUpdate}
  <div class="update-overlay">
    <dialog
      open
      class="update-dialog"
      aria-modal="true"
      aria-labelledby="update-title"
    >
      <p class="eyebrow">RUSTIFY UPDATE</p>
      <h2 id="update-title">Update required</h2>
      <p class="settings-description">
        Version {pendingUpdate.version} is available. Install it to keep Rustify
        working correctly.
      </p>
      {#if pendingUpdate.body}
        <p class="update-notes">{pendingUpdate.body}</p>
      {/if}
      {#if updateProgress}
        <p class="update-progress" role="status">{updateProgress}</p>
      {/if}
      {#if updateCheckError}
        <p class="settings-error" role="alert">{updateCheckError}</p>
      {/if}
      <button
        class="primary-button update-install"
        type="button"
        disabled={installingUpdate}
        onclick={installAppUpdate}
      >{installingUpdate ? "Updating…" : "Update and restart"}</button>
    </dialog>
  </div>
{/if}

{#if settingsOpen}
  <div class="settings-overlay">
    <dialog
      open
      class="settings-dialog"
      aria-modal="true"
      aria-labelledby="settings-title"
    >
      <header class="settings-dialog-header">
        <div>
          <p class="eyebrow">RUSTIFY</p>
          <h2 id="settings-title">Settings</h2>
        </div>
        <button
          class="settings-close"
          type="button"
          aria-label="Close settings"
          onclick={() => (settingsOpen = false)}
        >×</button>
      </header>
      <section class="settings-section">
        <p class="eyebrow">APPLICATION</p>
        <h3>Software updates</h3>
        <p class="settings-description">
          Rustify checks for signed updates when it starts. Required updates must
          be installed before continuing.
        </p>
        <button
          class="secondary-button"
          type="button"
          disabled={checkingForUpdates}
          onclick={() => checkForAppUpdates(true)}
        >{checkingForUpdates ? "Checking…" : "Check for updates"}</button>
      </section>
      <section class="settings-section">
        <p class="eyebrow">NETWORK</p>
        <h3>HTTP proxy</h3>
        <p class="settings-description">
          Route Spotify API and lyrics requests through an HTTP proxy.
          Playback streaming and browser sign-in use the system connection.
        </p>
        <label class="proxy-field">
          <span>Proxy address</span>
          <input
            bind:value={proxyDraft}
            placeholder="http://127.0.0.1:8080"
            spellcheck="false"
            autocomplete="off"
            disabled={loadingSettings}
          />
        </label>
        <small class="settings-hint">
          Use a plain proxy URL without a username or password. SOCKS5 is not supported.
        </small>
        <div class="settings-actions">
          <button
            class="secondary-button"
            type="button"
            disabled={savingSettings || testingProxy}
            onclick={testProxy}
          >{testingProxy ? "Testing…" : "Test connection"}</button>
          <button
            class="primary-button"
            type="button"
            disabled={savingSettings || testingProxy}
            onclick={saveProxy}
          >{savingSettings ? "Saving…" : "Save"}</button>
        </div>
      </section>
      <section class="settings-section account-settings">
        <p class="eyebrow">SPOTIFY</p>
        <h3>{connected ? "Account connected" : "Account not connected"}</h3>
        <p class="settings-description">
          Your sign-in is saved securely for this Windows user. Sign out to remove
          the stored session, or reconnect to approve access for personalized Discover.
        </p>
        {#if connected}
          {#if !deviceReady}
            <button
              class="secondary-button signout-button"
              type="button"
              disabled={playbackConnecting}
              onclick={retryPlaybackConnection}
            >{playbackConnecting ? "Connecting playback…" : "Retry playback connection"}</button>
          {/if}
          <button
            class="secondary-button signout-button"
            type="button"
            disabled={connecting}
            onclick={reauthorizeSpotify}
          >{connecting ? "Connecting…" : "Reconnect and authorize"}</button>
          <button class="secondary-button signout-button" type="button" onclick={signOutSpotify}>
            Disconnect Spotify
          </button>
        {:else}
          <button
            class="secondary-button signout-button"
            type="button"
            disabled={connecting}
            onclick={reauthorizeSpotify}
          >{connecting ? "Connecting…" : "Reconnect and authorize"}</button>
        {/if}
      </section>
      <p class="settings-error" role="alert">{errorMessage}</p>
    </dialog>
  </div>
{/if}

{#if noticeMessage}
  <div class="toast-message" role="status">{noticeMessage}</div>
{/if}
