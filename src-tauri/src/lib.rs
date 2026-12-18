use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use rustify_audio_engine::{AudioEngine, AudioEngineError, DefaultAudioEngine, PlaybackState};

#[derive(Serialize)]
struct TrackResponse {
    duration_seconds: Option<f64>,
    sample_rate: u32,
    channels: u16,
}

#[derive(Serialize)]
struct PlaybackStatus {
    state: String,
    position_seconds: f64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct AppSettings {
    proxy_url: Option<String>,
}

#[derive(Deserialize)]
struct SpotifyHttpRequest {
    url: String,
    method: String,
    access_token: Option<String>,
    content_type: Option<String>,
    body: Option<String>,
}

#[derive(Serialize)]
struct SpotifyHttpResponse {
    status: u16,
    body: String,
}

fn engine_error(error: AudioEngineError) -> String {
    error.to_string()
}

fn app_config_file(app: &AppHandle, name: &str) -> Result<std::path::PathBuf, String> {
    let directory = app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.join(name))
}

fn parse_proxy_url(value: &str) -> Result<url::Url, String> {
    let proxy = url::Url::parse(value)
        .map_err(|_| "Proxy must be a URL such as http://127.0.0.1:8080".to_string())?;
    if proxy.scheme() != "http"
        || proxy.host_str().is_none()
        || proxy.username() != ""
        || proxy.password().is_some()
        || proxy.query().is_some()
        || proxy.fragment().is_some()
        || proxy.path() != "/"
    {
        return Err("Use an HTTP proxy URL without a username or password".to_string());
    }
    Ok(proxy)
}

#[tauri::command]
fn get_app_settings(
    app: AppHandle,
    settings: State<'_, Mutex<AppSettings>>,
) -> Result<AppSettings, String> {
    let path = app_config_file(&app, "settings.json")?;
    let stored = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<AppSettings>(&bytes)
            .map_err(|error| format!("Could not parse app settings: {error}"))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => AppSettings::default(),
        Err(error) => return Err(error.to_string()),
    };
    *settings.lock().map_err(|error| error.to_string())? = stored.clone();
    Ok(stored)
}

#[tauri::command]
fn save_proxy_settings(
    app: AppHandle,
    settings: State<'_, Mutex<AppSettings>>,
    proxy_url: Option<String>,
) -> Result<(), String> {
    let proxy_url = proxy_url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Some(value) = &proxy_url {
        parse_proxy_url(value)?;
    }

    let serialized = serde_json::to_vec(&AppSettings {
        proxy_url: proxy_url.clone(),
    })
    .map_err(|error| error.to_string())?;
    std::fs::write(app_config_file(&app, "settings.json")?, serialized)
        .map_err(|error| error.to_string())?;
    *settings.lock().map_err(|error| error.to_string())? = AppSettings { proxy_url };
    Ok(())
}

#[tauri::command]
async fn spotify_http_request(
    settings: State<'_, Mutex<AppSettings>>,
    request: SpotifyHttpRequest,
) -> Result<SpotifyHttpResponse, String> {
    let url = url::Url::parse(&request.url).map_err(|error| error.to_string())?;
    if url.scheme() != "https" || url.query().is_some_and(|query| query.len() > 8192) {
        return Err("Only HTTPS API requests are allowed".to_string());
    }
    let allowed_path = match url.host_str() {
        Some("accounts.spotify.com") => url.path() == "/api/token",
        Some("api.spotify.com") => url.path().starts_with("/v1/"),
        Some("lrclib.net") => url.path().starts_with("/api/"),
        _ => false,
    };
    if !allowed_path || url.fragment().is_some() {
        return Err("This host or API path is not allowed".to_string());
    }
    if request
        .body
        .as_ref()
        .is_some_and(|body| body.len() > 32_768)
    {
        return Err("API request body is too large".to_string());
    }

    let method = match request.method.as_str() {
        "GET" | "POST" | "PUT" | "DELETE" => request.method.clone(),
        _ => return Err("HTTP method is not allowed".to_string()),
    };

    let proxy_url = settings
        .lock()
        .map_err(|error| error.to_string())?
        .proxy_url
        .clone();
    if let Some(token) = request.access_token.as_ref() {
        if token.len() > 8192 || token.chars().any(char::is_control) {
            return Err("Invalid access token".to_string());
        }
    }
    if let Some(content_type) = request.content_type.as_ref() {
        if !matches!(
            content_type.as_str(),
            "application/json" | "application/x-www-form-urlencoded"
        ) {
            return Err("Content type is not allowed".to_string());
        }
    }

    tauri::async_runtime::spawn_blocking(move || {
        windows_http_request(
            url,
            method,
            request.access_token,
            request.content_type,
            request.body,
            proxy_url,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(windows)]
struct WinHttpHandle(*mut std::ffi::c_void);

#[cfg(windows)]
impl WinHttpHandle {
    fn new(handle: *mut std::ffi::c_void, description: &str) -> Result<Self, String> {
        if handle.is_null() {
            Err(format!(
                "{description}: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(Self(handle))
        }
    }
}

#[cfg(windows)]
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn windows_http_request(
    url: url::Url,
    method: String,
    access_token: Option<String>,
    content_type: Option<String>,
    body: Option<String>,
    proxy_url: Option<String>,
) -> Result<SpotifyHttpResponse, String> {
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
        WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    let proxy_name = proxy_url
        .as_deref()
        .map(parse_proxy_url)
        .transpose()?
        .map(|proxy| {
            let host = proxy.host_str().unwrap_or_default();
            let port = proxy.port_or_known_default().unwrap_or(80);
            wide_null(&format!("{host}:{port}"))
        });
    let (access_type, proxy_pointer) = match proxy_name.as_ref() {
        Some(proxy) => (WINHTTP_ACCESS_TYPE_NAMED_PROXY, proxy.as_ptr()),
        None => (WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null()),
    };

    let agent = wide_null("Rustify/0.1.0");
    let session = WinHttpHandle::new(
        unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                access_type,
                proxy_pointer,
                std::ptr::null(),
                0,
            )
        },
        "Could not initialize Windows HTTP",
    )?;
    if unsafe { WinHttpSetTimeouts(session.0, 30_000, 30_000, 30_000, 30_000) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }

    let host = url
        .host_str()
        .ok_or_else(|| "API request URL has no host".to_string())?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| "API request URL has no port".to_string())?;
    let host_wide = wide_null(host);
    let connection = WinHttpHandle::new(
        unsafe { WinHttpConnect(session.0, host_wide.as_ptr(), port, 0) },
        "Could not connect to API host",
    )?;

    let mut resource = url.path().to_string();
    if let Some(query) = url.query() {
        resource.push('?');
        resource.push_str(query);
    }
    let method_wide = wide_null(&method);
    let resource_wide = wide_null(&resource);
    let request = WinHttpHandle::new(
        unsafe {
            WinHttpOpenRequest(
                connection.0,
                method_wide.as_ptr(),
                resource_wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        },
        "Could not create API request",
    )?;

    let mut headers = String::new();
    if let Some(token) = access_token {
        headers.push_str("Authorization: Bearer ");
        headers.push_str(&token);
        headers.push_str("\r\n");
    }
    if let Some(content_type) = content_type {
        headers.push_str("Content-Type: ");
        headers.push_str(&content_type);
        headers.push_str("\r\n");
    }
    let headers_wide = wide_null(&headers);
    let body_bytes = body.unwrap_or_default().into_bytes();
    let body_pointer = if body_bytes.is_empty() {
        std::ptr::null()
    } else {
        body_bytes.as_ptr().cast()
    };
    if unsafe {
        WinHttpSendRequest(
            request.0,
            if headers.is_empty() {
                std::ptr::null()
            } else {
                headers_wide.as_ptr()
            },
            if headers.is_empty() {
                0
            } else {
                (headers_wide.len() - 1) as u32
            },
            body_pointer,
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        )
    } == 0
    {
        return Err(format!(
            "Could not send API request: {}",
            std::io::Error::last_os_error()
        ));
    }
    if unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) } == 0 {
        return Err(format!(
            "Could not receive API response: {}",
            std::io::Error::last_os_error()
        ));
    }

    let mut status = 0u32;
    let mut status_size = std::mem::size_of::<u32>() as u32;
    if unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_size,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(format!(
            "Could not read API response status: {}",
            std::io::Error::last_os_error()
        ));
    }

    let mut response_body = Vec::new();
    loop {
        let mut available = 0u32;
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut available) } == 0 {
            return Err(format!(
                "Could not read API response size: {}",
                std::io::Error::last_os_error()
            ));
        }
        if available == 0 {
            break;
        }
        if response_body.len().saturating_add(available as usize) > 5_000_000 {
            return Err("API response is too large".to_string());
        }

        let start = response_body.len();
        response_body.resize(start + available as usize, 0);
        let mut bytes_read = 0u32;
        if unsafe {
            WinHttpReadData(
                request.0,
                response_body[start..].as_mut_ptr().cast(),
                available,
                &mut bytes_read,
            )
        } == 0
        {
            return Err(format!(
                "Could not read API response: {}",
                std::io::Error::last_os_error()
            ));
        }
        response_body.truncate(start + bytes_read as usize);
        if bytes_read == 0 {
            break;
        }
    }

    let body = String::from_utf8(response_body).map_err(|error| error.to_string())?;
    Ok(SpotifyHttpResponse {
        status: status as u16,
        body,
    })
}

#[cfg(not(windows))]
fn windows_http_request(
    _url: url::Url,
    _method: String,
    _access_token: Option<String>,
    _content_type: Option<String>,
    _body: Option<String>,
    _proxy_url: Option<String>,
) -> Result<SpotifyHttpResponse, String> {
    Err("Spotify API transport is currently supported on Windows".to_string())
}

#[tauri::command]
fn save_spotify_refresh_token(app: AppHandle, token: String) -> Result<(), String> {
    if token.is_empty() || token.len() > 4096 || token.chars().any(char::is_control) {
        return Err("Invalid Spotify refresh token".to_string());
    }
    let encrypted = protect_secret(token.as_bytes())?;
    std::fs::write(app_config_file(&app, "spotify-token.bin")?, encrypted)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn load_spotify_refresh_token(app: AppHandle) -> Result<Option<String>, String> {
    let path = app_config_file(&app, "spotify-token.bin")?;
    let encrypted = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if encrypted.len() > 16_384 {
        return Err("Stored Spotify token is invalid".to_string());
    }
    let token = unprotect_secret(&encrypted)?;
    String::from_utf8(token)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn clear_spotify_refresh_token(app: AppHandle) -> Result<(), String> {
    let path = app_config_file(&app, "spotify-token.bin")?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(windows)]
fn protect_secret(secret: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: secret.len() as u32,
        pbData: secret.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let success = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let protected =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(protected)
}

#[cfg(windows)]
fn unprotect_secret(encrypted: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let success = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if success == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let secret =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(secret)
}

#[cfg(not(windows))]
fn protect_secret(_secret: &[u8]) -> Result<Vec<u8>, String> {
    Err("Secure Spotify token storage is currently supported on Windows".to_string())
}

#[cfg(not(windows))]
fn unprotect_secret(_encrypted: &[u8]) -> Result<Vec<u8>, String> {
    Err("Secure Spotify token storage is currently supported on Windows".to_string())
}

#[tauri::command]
fn get_app_status() -> &'static str {
    "Rust backend connected · Foundation v0.1.0"
}

#[tauri::command]
fn start_spotify_callback(app: AppHandle) -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let redirect_uri = format!(
        "http://127.0.0.1:{}/callback",
        listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port()
    );
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;

    thread::Builder::new()
        .name("rustify-spotify-oauth".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(300);
            loop {
                if Instant::now() >= deadline {
                    eprintln!("Spotify authorization callback timed out");
                    break;
                }

                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if let Err(error) = handle_spotify_callback(&app, &mut stream) {
                            eprintln!("Spotify authorization callback failed: {error}");
                        }
                        break;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(error) => {
                        eprintln!("Spotify callback listener failed: {error}");
                        break;
                    }
                }
            }
        })
        .map_err(|error| format!("Failed to start Spotify callback listener: {error}"))?;

    Ok(redirect_uri)
}

fn handle_spotify_callback(app: &AppHandle, stream: &mut TcpStream) -> Result<(), String> {
    let mut buffer = [0; 8192];
    let bytes_read = stream
        .read(&mut buffer)
        .map_err(|error| error.to_string())?;
    let request = String::from_utf8_lossy(&buffer[..bytes_read]);
    let request_target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| "Invalid Spotify callback request".to_string())?;

    let response_body = if request_target.starts_with("/callback?") {
        let query = request_target
            .split_once('?')
            .map(|(_, query)| query)
            .unwrap_or_default();
        app.emit("spotify-auth-callback", query.to_string())
            .map_err(|error| error.to_string())?;
        "Spotify authorization complete. You can return to Rustify."
    } else {
        "Invalid Spotify callback."
    };

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        response_body.len(),
        response_body
    );
    stream
        .write_all(response.as_bytes())
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn open_spotify_auth(url: String) -> Result<(), String> {
    if !url.starts_with("https://accounts.spotify.com/authorize?") {
        return Err("Only Spotify authorization URLs may be opened".into());
    }

    open_external_url(&url)
}

fn is_allowed_spotify_web_url(value: &str) -> bool {
    let parsed = match url::Url::parse(value) {
        Ok(parsed) => parsed,
        Err(_) => return false,
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("open.spotify.com")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }

    let mut segments = match parsed.path().strip_prefix('/') {
        Some(path) => path.split('/'),
        None => return false,
    };
    let section = segments.next().unwrap_or_default();
    let id = segments.next().unwrap_or_default();
    let has_extra_segment = segments.next().is_some();
    !has_extra_segment
        && matches!(section, "user" | "show" | "episode")
        && !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

#[tauri::command]
fn open_spotify_web_url(url: String) -> Result<(), String> {
    if !is_allowed_spotify_web_url(&url) {
        return Err("Only Spotify profile and podcast URLs may be opened".into());
    }
    open_external_url(&url)
}

#[cfg(windows)]
fn open_external_url(url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let operation = OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let target = OsStr::new(url)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if result as isize <= 32 {
        return Err(format!(
            "Windows could not open Spotify sign-in ({})",
            result as isize
        ));
    }

    Ok(())
}

#[cfg(not(windows))]
fn open_external_url(_url: &str) -> Result<(), String> {
    Err("Spotify sign-in is currently supported on Windows".into())
}

#[tauri::command]
fn load_track(
    path: String,
    engine: State<'_, Mutex<DefaultAudioEngine>>,
) -> Result<TrackResponse, String> {
    let mut engine = engine.lock().map_err(|error| error.to_string())?;

    let info = engine.load(Path::new(&path)).map_err(engine_error)?;

    Ok(TrackResponse {
        duration_seconds: info.duration.map(|duration| duration.as_secs_f64()),
        sample_rate: info.sample_rate,
        channels: info.channels,
    })
}

#[tauri::command]
fn play(engine: State<'_, Mutex<DefaultAudioEngine>>) -> Result<(), String> {
    let mut engine = engine.lock().map_err(|error| error.to_string())?;

    engine.play().map_err(engine_error)
}

#[tauri::command]
fn pause(engine: State<'_, Mutex<DefaultAudioEngine>>) -> Result<(), String> {
    let mut engine = engine.lock().map_err(|error| error.to_string())?;

    engine.pause().map_err(engine_error)
}

#[tauri::command]
fn stop(engine: State<'_, Mutex<DefaultAudioEngine>>) -> Result<(), String> {
    let mut engine = engine.lock().map_err(|error| error.to_string())?;

    engine.stop().map_err(engine_error)
}

#[tauri::command]
fn seek(position_seconds: f64, engine: State<'_, Mutex<DefaultAudioEngine>>) -> Result<(), String> {
    if !position_seconds.is_finite() || position_seconds < 0.0 {
        return Err("Invalid seek position".into());
    }
    engine
        .lock()
        .map_err(|error| error.to_string())?
        .seek(Duration::from_secs_f64(position_seconds))
        .map_err(engine_error)
}

#[tauri::command]
fn set_volume(volume: f32, engine: State<'_, Mutex<DefaultAudioEngine>>) -> Result<(), String> {
    engine
        .lock()
        .map_err(|error| error.to_string())?
        .set_volume(volume)
        .map_err(engine_error)
}

#[tauri::command]
fn get_playback_status(
    engine: State<'_, Mutex<DefaultAudioEngine>>,
) -> Result<PlaybackStatus, String> {
    let mut engine = engine.lock().map_err(|error| error.to_string())?;
    engine.refresh();

    let state = match engine.state() {
        PlaybackState::Stopped => "stopped",
        PlaybackState::Playing => "playing",
        PlaybackState::Paused => "paused",
    };

    Ok(PlaybackStatus {
        state: state.to_string(),
        position_seconds: engine.position().as_secs_f64(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(DefaultAudioEngine::new()))
        .manage(Mutex::new(AppSettings::default()))
        .invoke_handler(tauri::generate_handler![
            get_app_settings,
            save_proxy_settings,
            spotify_http_request,
            save_spotify_refresh_token,
            load_spotify_refresh_token,
            clear_spotify_refresh_token,
            get_app_status,
            start_spotify_callback,
            open_spotify_auth,
            load_track,
            play,
            pause,
            stop,
            seek,
            set_volume,
            get_playback_status,
            open_spotify_web_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running Rustify");
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_spotify_web_url, parse_proxy_url};

    #[test]
    fn accepts_plain_http_proxy_urls() {
        let proxy = parse_proxy_url("http://127.0.0.1:8080").unwrap();
        assert_eq!(proxy.host_str(), Some("127.0.0.1"));
        assert_eq!(proxy.port(), Some(8080));
    }

    #[test]
    fn rejects_proxy_urls_with_credentials_or_other_schemes() {
        assert!(parse_proxy_url("http://user:pass@127.0.0.1:8080").is_err());
        assert!(parse_proxy_url("socks5://127.0.0.1:1080").is_err());
        assert!(parse_proxy_url("https://127.0.0.1:8443").is_err());
    }

    #[test]
    fn allows_only_supported_spotify_web_pages() {
        assert!(is_allowed_spotify_web_url(
            "https://open.spotify.com/user/abc123"
        ));
        assert!(is_allowed_spotify_web_url(
            "https://open.spotify.com/show/abc123"
        ));
        assert!(is_allowed_spotify_web_url(
            "https://open.spotify.com/episode/abc123"
        ));
        assert!(!is_allowed_spotify_web_url(
            "https://evil.example/user/abc123"
        ));
        assert!(!is_allowed_spotify_web_url(
            "https://open.spotify.com/track/abc123"
        ));
        assert!(!is_allowed_spotify_web_url(
            "https://open.spotify.com/show/abc123?redirect=https://evil.example"
        ));
    }
}
