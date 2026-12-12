use aes_gcm::aead::{Aead, OsRng, rand_core::RngCore};
use aes_gcm::{Aes256Gcm, KeyInit};
use base64::engine::general_purpose as b64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;
#[cfg(desktop)]
use tauri::{WebviewUrl, WebviewWindowBuilder};
#[cfg(target_os = "android")]
use jni::objects::JValue;
use url::Url;

/// Configuration of one OpenWrt device
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Repaired on import when missing or reused; see parse_imported
    #[serde(default)]
    pub id: String,
    /// Falls back to the address on import
    #[serde(default)]
    pub name: String,
    /// Checked by name on import, so a record without one gets a message that says so
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_scheme")]
    pub scheme: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// "luci" = fill in the LuCI login form automatically; "none" = sign in manually
    #[serde(default = "default_auth_mode")]
    pub auth_mode: String,
    /// When off: no probing, no LuCI; records without the field count as enabled
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_port() -> u16 {
    80
}

fn default_scheme() -> String {
    "http".to_string()
}

fn default_auth_mode() -> String {
    "luci".to_string()
}

fn default_enabled() -> bool {
    true
}

/// Pending auto-login payload for in-place navigation.
/// Mobile always navigates in place; the desktop does too when multi-window is off.
#[derive(Default)]
struct PendingLogin {
    /// Target host (host only, port ignored) used to match on_page_load events
    host: String,
    /// One-shot JS (auto-login / reveal page); cleared once it has been injected
    script: String,
    /// Toolbar script for desktop single-window mode. A LuCI login reloads the page and
    /// internal navigation also loads a full document, so it is re-injected after every load
    /// (the script itself dedupes on __xlh_nav) and must not be cleared with the one-shot script.
    #[cfg(desktop)]
    toolbar: String,
    /// Download interceptor. Same reasoning as the toolbar: every LuCI page load is a new document
    /// with a fresh window, so the script is re-injected each time and kept out of the one-shot field.
    download: String,
}

struct AppState {
    pending_login: Mutex<PendingLogin>,
    /// Toast text for LuCI downloads, pushed by the frontend whenever the language changes.
    download_labels: Mutex<DownloadLabels>,
    /// Display zoom in percent. Android WebViews follow the system font scale by default,
    /// so the app pins them to 100% and only moves this when the user asks for it.
    text_zoom: Mutex<i32>,
}

/// Whether this is the desktop build (the UI uses it to show the multi-window switch).
#[tauri::command]
fn is_desktop_app() -> bool {
    cfg!(desktop)
}

/// The UI slider offers 100%-150%; keep the backend defensive too.
fn clamp_text_zoom(zoom: i32) -> i32 {
    zoom.clamp(100, 150)
}

/// Applies text zoom to one webview. On Android this is WebSettings.setTextZoom: Tauri's
/// Webview::set_zoom is a no-op there, and WebView otherwise inherits the system font scale.
/// On desktop the native webview zoom is used so the slider has the same visible effect.
fn apply_text_zoom<R: tauri::Runtime>(webview: &tauri::Webview<R>, zoom: i32) {
    let zoom = clamp_text_zoom(zoom);
    #[cfg(mobile)]
    {
        let _ = webview.with_webview(move |platform| {
            #[cfg(target_os = "android")]
            platform.jni_handle().exec(move |env, _, webview| {
                let settings = env
                    .call_method(webview, "getSettings", "()Landroid/webkit/WebSettings;", &[])
                    .and_then(|value| value.l());
                if let Ok(settings) = settings {
                    let _ = env.call_method(settings, "setTextZoom", "(I)V", &[JValue::Int(zoom)]);
                }
            });
            #[cfg(not(target_os = "android"))]
            let _ = platform;
        });
    }
    #[cfg(desktop)]
    {
        let _ = webview.set_zoom(zoom as f64 / 100.0);
    }
}

fn apply_saved_text_zoom(app: &tauri::AppHandle, state: &AppState) {
    let zoom = state
        .text_zoom
        .lock()
        .map(|value| *value)
        .unwrap_or(100);
    for window in app.webview_windows().values() {
        apply_text_zoom(window.as_ref(), zoom);
    }
}

/// Called once by the frontend after loading its saved settings, and again on slider changes.
#[tauri::command]
fn set_text_zoom(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    zoom: i32,
) -> Result<(), String> {
    let zoom = clamp_text_zoom(zoom);
    if let Ok(mut saved) = state.text_zoom.lock() {
        *saved = zoom;
    }
    apply_saved_text_zoom(&app, &state);
    Ok(())
}

/// Where the device list is persisted: <app_data_dir>/devices.json
fn devices_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取应用数据目录: {}", e))?;
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建应用数据目录: {}", e))?;
    Ok(dir.join("devices.json"))
}

fn read_devices(app: &tauri::AppHandle) -> Result<Vec<Device>, String> {
    let path = devices_path(app)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(&path).map_err(|e| format!("读取设备列表失败: {}", e))?;
    if content.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&content).map_err(|e| format!("解析设备列表失败: {}", e))
}

fn write_devices(app: &tauri::AppHandle, devices: &[Device]) -> Result<(), String> {
    let path = devices_path(app)?;
    let content =
        serde_json::to_string_pretty(devices).map_err(|e| format!("序列化设备列表失败: {}", e))?;
    fs::write(&path, content).map_err(|e| format!("保存设备列表失败: {}", e))
}

#[tauri::command]
fn list_devices(app: tauri::AppHandle) -> Result<Vec<Device>, String> {
    read_devices(&app)
}

// ---------- Export / import ----------
//
// The list travels as one line of text: base64 over the JSON. When a passphrase is given, the
// JSON is sealed with AES-256-GCM first, so the stored passwords are not readable to anyone who
// happens to see the text. The key derivation is a short salted SHA-256 chain on purpose: it is
// a speed bump for a copy that fell into the wrong hands, not a password vault.

const LIST_PREFIX: &str = "xlucihub:devices:";
/// Base64 over plain JSON, the form used when no passphrase is given.
const PLAIN_TAG: &str = "v1:";
/// Base64 over salt | nonce | AES-GCM ciphertext.
const SEALED_TAG: &str = "v2:";
const SALT_LEN: usize = 8;
const NONCE_LEN: usize = 12;
/// Rounds of the key derivation. Kept low so export stays instant even on a phone.
const KDF_ROUNDS: usize = 10_000;

// Reasons the UI turns into localized messages. Anything starting with NO_HOST_PREFIX carries
// the position of the offending entry after the colon.
const ERR_EMPTY: &str = "empty";
const ERR_NEED_PASSWORD: &str = "need-password";
const ERR_WRONG_PASSWORD: &str = "wrong-password";
const ERR_BAD_FORMAT: &str = "bad-format";
const ERR_NO_DEVICES: &str = "no-devices";
const ERR_NO_HOST: &str = "no-host:";

/// Turns the current list into the text shown in the export box.
#[tauri::command]
fn encode_device_list(json: String, password: String) -> Result<String, String> {
    let body = if password.is_empty() {
        format!("{}{}{}", LIST_PREFIX, PLAIN_TAG, b64_encode(json.as_bytes()))
    } else {
        format!(
            "{}{}{}",
            LIST_PREFIX,
            SEALED_TAG,
            b64_encode(&seal(&json, &password)?)
        )
    };
    Ok(body)
}

/// Reads exported text back into a list, undoing the seal when the text carries one.
///
/// Accepts the prefixed text, a bare base64 blob whose prefix got cut off on the way, and a
/// plain JSON array, so a hand-edited devices.json can be pasted as well.
#[tauri::command]
fn decode_device_list(text: String, password: String) -> Result<Vec<Device>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ERR_EMPTY.to_string());
    }

    let json = match text.strip_prefix(LIST_PREFIX) {
        Some(rest) if rest.starts_with(SEALED_TAG) => {
            if password.is_empty() {
                return Err(ERR_NEED_PASSWORD.to_string());
            }
            let blob = b64_decode(&rest[SEALED_TAG.len()..])?;
            let plain = open(&blob, &password)?;
            String::from_utf8(plain).map_err(|_| ERR_BAD_FORMAT.to_string())?
        }
        Some(rest) => {
            let body = rest.strip_prefix(PLAIN_TAG).unwrap_or(rest);
            String::from_utf8(b64_decode(body)?).map_err(|_| ERR_BAD_FORMAT.to_string())?
        }
        None if text.starts_with('[') => text.to_string(),
        None => String::from_utf8(b64_decode(text)?).map_err(|_| ERR_BAD_FORMAT.to_string())?,
    };

    parse_imported(&json)
}

/// Replaces the whole stored list with the one just decoded and returns what was saved.
///
/// Import is the counterpart of export, so it replaces rather than merges; the UI asks for
/// confirmation first, because that decision has already been made by the time we get here.
#[tauri::command]
fn import_devices(app: tauri::AppHandle, devices: Vec<Device>) -> Result<Vec<Device>, String> {
    if devices.is_empty() {
        return Err(ERR_NO_DEVICES.to_string());
    }
    write_devices(&app, &devices)?;
    Ok(devices)
}

fn seal(json: &str, password: &str) -> Result<Vec<u8>, String> {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| ERR_BAD_FORMAT.to_string())?;

    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let sealed = cipher
        .encrypt(aes_gcm::Nonce::from_slice(&nonce), json.as_bytes())
        .map_err(|_| ERR_BAD_FORMAT.to_string())?;

    let mut blob = Vec::with_capacity(SALT_LEN + NONCE_LEN + sealed.len());
    blob.extend_from_slice(&salt);
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&sealed);
    Ok(blob)
}

fn open(blob: &[u8], password: &str) -> Result<Vec<u8>, String> {
    // Anything shorter than the header cannot be one of ours, and slicing below would panic.
    if blob.len() <= SALT_LEN + NONCE_LEN {
        return Err(ERR_BAD_FORMAT.to_string());
    }
    let (salt, rest) = blob.split_at(SALT_LEN);
    let (nonce, body) = rest.split_at(NONCE_LEN);
    let key = derive_key(password, salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| ERR_BAD_FORMAT.to_string())?;
    cipher
        .decrypt(aes_gcm::Nonce::from_slice(nonce), body)
        .map_err(|_| ERR_WRONG_PASSWORD.to_string())
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(password.as_bytes());
    let mut digest: [u8; 32] = hasher.finalize().into();
    for _ in 1..KDF_ROUNDS {
        digest = Sha256::digest(digest).into();
    }
    digest
}

fn b64_encode(bytes: &[u8]) -> String {
    b64::STANDARD.encode(bytes)
}

fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    // Pasted text picks up spaces and line breaks; drop them before decoding.
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    b64::STANDARD
        .decode(cleaned)
        .map_err(|_| ERR_BAD_FORMAT.to_string())
}

fn parse_imported(json: &str) -> Result<Vec<Device>, String> {
    let mut devices: Vec<Device> =
        serde_json::from_str(json).map_err(|_| ERR_BAD_FORMAT.to_string())?;
    if devices.is_empty() {
        return Err(ERR_NO_DEVICES.to_string());
    }

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let stamp = unique_stamp();
    for (index, device) in devices.iter_mut().enumerate() {
        device.host = device.host.trim().to_string();
        device.name = device.name.trim().to_string();
        if device.host.is_empty() {
            return Err(format!("{}{}", ERR_NO_HOST, index + 1));
        }
        // The name is what the card and the LuCI window title show; the address is the only
        // sensible fallback when the export carried none.
        if device.name.is_empty() {
            device.name = device.host.clone();
        }
        if device.scheme != "https" {
            device.scheme = "http".to_string();
        }
        if device.auth_mode != "none" {
            device.auth_mode = "luci".to_string();
        }
        if device.port == 0 {
            device.port = if device.scheme == "https" { 443 } else { 80 };
        }
        let id = device.id.trim().to_string();
        if id.is_empty() || !seen.insert(id.clone()) {
            let fresh = format!("imported-{}-{}", stamp, index);
            device.id = fresh.clone();
            seen.insert(fresh);
        } else {
            device.id = id;
        }
    }
    Ok(devices)
}

/// Nanoseconds since the epoch, used only to keep repaired ids unique within one import.
fn unique_stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

// ---------- Downloads from a LuCI page ----------

/// Refuse anything a configuration backup has no business being: a whole flash dump is a few
/// megabytes, and the bytes travel through the IPC as base64.
const MAX_DOWNLOAD_BYTES: usize = 48 * 1024 * 1024;

/// Writes a file a LuCI page downloaded into the download folder and returns the full path.
///
/// LuCI's "Download backup" (and "Save mtdblock") build a form and call `form.submit()`, which a
/// webview treats as a navigation to an attachment. Android drops those outright without a
/// download listener, and the desktop leaves the file wherever the webview decides, with nothing on
/// screen either way. The page fetches the same bytes itself and hands them here, so both platforms
/// end up with a file on disk and a message saying where it went.
#[tauri::command]
fn save_download(app: tauri::AppHandle, name: String, data: String) -> Result<String, String> {
    // Base64 is 4/3 of the payload; check before decoding so a bad caller cannot allocate freely.
    if data.len() > MAX_DOWNLOAD_BYTES / 3 * 4 + 8 {
        return Err("too-large".to_string());
    }
    let bytes = b64_decode(&data).map_err(|_| "bad-payload".to_string())?;
    let dir = download_dir(&app)?;
    let path = unique_path(&dir, &sanitize_file_name(&name));
    fs::write(&path, &bytes).map_err(|e| format!("write-failed: {}", e))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Where downloads land: the user's download folder, or `<app_data_dir>/downloads` when the
/// platform has none. Android resolves it to the app's external files dir, which needs no
/// permission and is reachable over USB.
fn download_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if let Ok(dir) = app.path().download_dir() {
        if fs::create_dir_all(&dir).is_ok() {
            return Ok(dir);
        }
    }
    let fallback = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("no-dir: {}", e))?
        .join("downloads");
    fs::create_dir_all(&fallback).map_err(|e| format!("no-dir: {}", e))?;
    Ok(fallback)
}

/// Keeps the name a server suggested but makes it a plain file name: no directory separators, no
/// characters Windows rejects, no leading or trailing dots and spaces, and a bounded length.
fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        return "download".to_string();
    }
    // Long enough for any real name, short enough for every filesystem.
    if cleaned.chars().count() <= 120 {
        return cleaned.to_string();
    }
    let truncated: String = cleaned.chars().take(120).collect();
    truncated.trim_end_matches(['.', ' ']).to_string()
}

/// `name.ext`, then `name (1).ext`, `name (2).ext` … so a second backup never overwrites the first.
fn unique_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for index in 1..1000 {
        let next = dir.join(format!("{} ({}){}", stem, index, ext));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{}-{}{}", stem, unique_stamp(), ext))
}

// ---------- Device status and system info ----------

/// Probe result for one device. `online` only means the port is reachable; other fields are None when unavailable.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    pub id: String,
    pub online: bool,
    pub model: Option<String>,
    pub release: Option<String>,
    pub uptime_secs: Option<u64>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
    /// Why an online device gave no system info, to make diagnosis easier
    pub detail: Option<String>,
}

/// LAN devices: keep the connect timeout short so the list never hangs
const PROBE_CONNECT_TIMEOUT_MS: u64 = 1600;
const PROBE_TIMEOUT_SECS: u64 = 6;

/// Calls ubus once (JSON-RPC). `session` is the sysauth value from the login cookie.
async fn ubus_call(
    client: &reqwest::Client,
    origin: &str,
    session: &str,
    object: &str,
    method: &str,
) -> Option<serde_json::Value> {
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "call",
        "params": [session, object, method, {}],
    });
    let value: serde_json::Value = client
        .post(format!("{}/ubus", origin))
        .json(&payload)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    // A successful reply looks like {"result":[0,{...}]}; a non-zero first element means failure
    let result = value.get("result")?.as_array()?;
    if result.first()?.as_i64()? != 0 {
        return None;
    }
    result.get(1).cloned()
}

/// Exchanges LuCI credentials for a session id: success is 302 + Set-Cookie: sysauth=…
/// Redirects are not followed (following loses the Set-Cookie); the name may be sysauth or sysauth_http.
async fn luci_login(client: &reqwest::Client, ui: &str, device: &Device) -> Option<String> {
    let resp = client
        .post(ui)
        .form(&[
            ("luci_username", device.username.as_str()),
            ("luci_password", device.password.as_str()),
        ])
        .send()
        .await
        .ok()?;
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|line| {
            // e.g. "sysauth=xxxx; path=/cgi-bin/luci/; HttpOnly"
            let pair = line.split(';').next()?;
            let (name, value) = pair.split_once('=')?;
            match name.trim() {
                "sysauth" | "sysauth_http" => Some(value.trim().to_string()),
                _ => None,
            }
        })
}

/// Probes one device: check the port, then try to log in and read system info over ubus.
async fn probe_status(device: Device) -> DeviceStatus {
    let mut status = DeviceStatus {
        id: device.id.clone(),
        ..Default::default()
    };

    // device_url already points at the LuCI entry (…/cgi-bin/luci/); do not append the path again
    let luci_url = match device_url(&device) {
        Ok(url) => url,
        Err(err) => {
            status.detail = Some(err);
            return status;
        }
    };
    let ui = luci_url.to_string();
    // ubus lives at /ubus under the site root
    let origin = luci_url.origin().ascii_serialization();

    let client = match reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_millis(PROBE_CONNECT_TIMEOUT_MS))
        .timeout(std::time::Duration::from_secs(PROBE_TIMEOUT_SECS))
        // LAN devices must never go through a system proxy, which would block the request
        .no_proxy()
        // No redirect following: the session cookie only arrives in the login 302
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            status.detail = Some(format!("网络组件初始化失败: {}", err));
            return status;
        }
    };

    // 1) Liveness: request the LuCI entry; a refused or timed-out connection means offline
    match client.get(&ui).send().await {
        Ok(_) => status.online = true,
        Err(err) => {
            status.detail = Some(if err.is_timeout() {
                "连接超时".to_string()
            } else {
                "无法连接".to_string()
            });
            return status;
        }
    }

    // 2) System info: only for http devices with auto-login configured
    if device.scheme != "http" {
        status.detail = Some("https 设备暂不读取系统信息".to_string());
        return status;
    }
    if device.auth_mode != "luci" || device.username.is_empty() {
        status.detail = Some("未配置登录凭据".to_string());
        return status;
    }

    // After a successful login LuCI answers 302 and sets the session id in Set-Cookie.
    let Some(session) = luci_login(&client, &ui, &device).await else {
        status.detail = Some("登录失败：未取得会话".to_string());
        return status;
    };

    if let Some(board) = ubus_call(&client, &origin, &session, "system", "board").await {
        status.model = board
            .get("model")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        status.release = board
            .get("release")
            .and_then(|r| r.get("description").or_else(|| r.get("version")))
            .and_then(|v| v.as_str())
            .map(str::to_string);
    }
    if let Some(info) = ubus_call(&client, &origin, &session, "system", "info").await {
        status.uptime_secs = info.get("uptime").and_then(|v| v.as_u64());
        if let Some(memory) = info.get("memory") {
            let total = memory.get("total").and_then(|v| v.as_u64());
            let available = memory.get("available").and_then(|v| v.as_u64());
            status.mem_total = total;
            if let (Some(total), Some(available)) = (total, available) {
                status.mem_used = Some(total.saturating_sub(available));
            }
        }
    }

    status
}

/// Probes every device concurrently; results keep the order of the device list.
#[tauri::command]
async fn probe_devices(app: tauri::AppHandle) -> Result<Vec<DeviceStatus>, String> {
    let devices = read_devices(&app)?;
    let devices: Vec<Device> = devices.into_iter().filter(|item| item.enabled).collect();
    Ok(futures::future::join_all(devices.into_iter().map(probe_status)).await)
}

#[tauri::command]
fn save_device(app: tauri::AppHandle, device: Device) -> Result<Vec<Device>, String> {
    let mut devices = read_devices(&app)?;
    if let Some(index) = devices.iter().position(|item| item.id == device.id) {
        devices[index] = device;
    } else {
        devices.push(device);
    }
    write_devices(&app, &devices)?;
    Ok(devices)
}

#[tauri::command]
fn delete_device(app: tauri::AppHandle, id: String) -> Result<Vec<Device>, String> {
    let mut devices = read_devices(&app)?;
    devices.retain(|item| item.id != id);
    write_devices(&app, &devices)?;
    Ok(devices)
}

/// Reboots a device remotely: logs into LuCI, then calls ubus `system.reboot`.
/// The device drops its network as soon as it acts, so the response is often cut short; "command sent" counts as success.
#[tauri::command]
async fn reboot_device(device: Device) -> Result<(), String> {
    if !device.enabled {
        return Err("设备未启用".to_string());
    }
    if device.scheme != "http" {
        return Err("https 设备暂不支持远程重启".to_string());
    }
    if device.auth_mode != "luci" || device.username.is_empty() {
        return Err("未配置 LuCI 登录凭据，无法远程重启".to_string());
    }

    let luci_url = device_url(&device)?;
    let ui = luci_url.to_string();
    let origin = luci_url.origin().ascii_serialization();

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_millis(PROBE_CONNECT_TIMEOUT_MS))
        .timeout(std::time::Duration::from_secs(PROBE_TIMEOUT_SECS))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("网络组件初始化失败: {}", e))?;

    let session = luci_login(&client, &ui, &device)
        .await
        .ok_or_else(|| "登录失败：未取得会话，请检查用户名和密码".to_string())?;

    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "call",
        "params": [session, "system", "reboot", {}],
    });

    match client
        .post(format!("{}/ubus", origin))
        .json(&payload)
        .send()
        .await
    {
        Ok(resp) => {
            // A normal reply is {"result":[0]}; a truncated body during the reboot also counts as success
            match resp.json::<serde_json::Value>().await {
                Ok(value) => match value
                    .get("result")
                    .and_then(|r| r.as_array())
                    .and_then(|r| r.first())
                    .and_then(|v| v.as_i64())
                {
                    Some(0) | None => Ok(()),
                    Some(code) => Err(format!("设备拒绝重启请求（ubus 错误码 {}）", code)),
                },
                Err(_) => Ok(()),
            }
        }
        // The device resets the connection as it reboots, which is expected; only a refused connection is a failure
        Err(err) if err.is_connect() => Err(format!("无法连接设备：{}", err)),
        Err(_) => Ok(()),
    }
}

/// Reorders the device list to the drag order from the UI and persists it.
/// Only the given ids are reordered; devices not named (not expected) keep their order at the end so nothing is lost.
#[tauri::command]
fn reorder_devices(app: tauri::AppHandle, ids: Vec<String>) -> Result<Vec<Device>, String> {
    let devices = read_devices(&app)?;
    let mut ordered: Vec<Device> = Vec::with_capacity(devices.len());
    // Take devices in the given order, skipping duplicate ids
    for id in &ids {
        if let Some(item) = devices.iter().find(|item| &item.id == id) {
            if !ordered.iter().any(|kept| kept.id == item.id) {
                ordered.push(item.clone());
            }
        }
    }
    // Append devices missing from ids so a bad payload cannot lose data
    for item in devices {
        if !ordered.iter().any(|kept| kept.id == item.id) {
            ordered.push(item);
        }
    }
    write_devices(&app, &ordered)?;
    Ok(ordered)
}

/// Escapes a string for safe embedding in a JavaScript string literal
fn js_escape(value: &str) -> String {
    let mut result = String::new();
    for ch in value.chars() {
        match ch {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            '\'' => result.push_str("\\'"),
            _ => result.push(ch),
        }
    }
    result
}

/// LuCI login overlay: hide the page at document-start and cover it with a white spinner, so the LuCI login form never flashes.
/// The window can therefore show at once: the user sees a spinner, not the login form.
/// Page state removes it (no password field, document ready and settled); a failed login removes it so the user can step in.
/// Only injected for auto-login devices; manual-login devices need to show their login page.
fn login_overlay_script() -> String {
    r#"(function () {
  try {
    if (window.top !== window.self) return;
    var host = location.hostname || '';
    if (!host || host === 'localhost' || host === 'tauri.localhost') return;
    var path = (location.pathname || '').replace(/\/+$/, '/');
    if (path !== '/cgi-bin/luci/' && path !== '/cgi-bin/luci') return;

    // First line of defence: at document-start the DOM may still be empty, so hide the page (white screen),
    // guaranteeing the login page never flashes before the overlay exists. Poll briefly until documentElement appears.
    function hideRoot() {
      var r = document.documentElement;
      if (!r) return false;
      r.style.visibility = 'hidden';
      return true;
    }
    function showRoot() {
      try { if (document.documentElement) document.documentElement.style.visibility = 'visible'; } catch (e) {}
    }
    if (!hideRoot()) {
      var ht = setInterval(function () { if (hideRoot()) clearInterval(ht); }, 5);
      setTimeout(function () { clearInterval(ht); }, 2000);
    }

    var hostEl = null;
    function hideOverlay() {
      try { if (hostEl && hostEl.parentNode) hostEl.parentNode.removeChild(hostEl); } catch (e) {}
      hostEl = null;
      showRoot();
    }

    // Second line: as soon as body exists, attach the full-screen spinner overlay and then reveal the page under it.
    function mount() {
      if (!document.body) { setTimeout(mount, 8); return; }
      if (document.getElementById('__xlh_overlay')) { showRoot(); return; }
      var el = document.createElement('div');
      el.id = '__xlh_overlay';
      el.setAttribute('style', 'all:initial;position:fixed;inset:0;width:100%;height:100%;z-index:2147483647;');
      var sr = el.attachShadow ? el.attachShadow({ mode: 'open' }) : null;
      if (!sr) { showRoot(); return; }
      var st = document.createElement('style');
      st.textContent =
        '.ov{position:fixed;inset:0;background:#fff;display:flex;flex-direction:column;' +
        'align-items:center;justify-content:center;gap:16px;font-family:system-ui,-apple-system,sans-serif}' +
        '.sp{width:36px;height:36px;box-sizing:border-box;border:3px solid #e2e8f0;' +
        'border-top-color:#2563eb;border-radius:50%;animation:xlhspin .8s linear infinite}' +
        '@keyframes xlhspin{to{transform:rotate(360deg)}}' +
        '.tx{font-size:13px;color:#94a3b8}';
      var ov = document.createElement('div');
      ov.className = 'ov';
      ov.innerHTML = '<div class="sp"></div><div class="tx">正在登录…</div>';
      sr.appendChild(st);
      sr.appendChild(ov);
      hostEl = el;
      document.body.appendChild(el);
      // Register the dismiss hook only after really inserting the overlay, so the mobile Kotlin hook is not replaced.
      // __xlhShow points at the same function: the auto-login script calls it on "already signed in" or "login failed",
      // so a device that is already signed in (cookie still valid) does not wait out the settle timer; the spinner barely shows.
      window.__xlhHideOverlay = hideOverlay;
      window.__xlhShow = hideOverlay;
      showRoot();

      // Removed by page state: kept while a password field exists, dropped once the page is ready and settled without one.
      // The password field is detected by existence: the LuCI home page has none, and hidden templates still count as a login page.
      var stable = 0;
      var timer = setInterval(function () {
        try {
          if (window.__xlhLoginFailed) { clearInterval(timer); hideOverlay(); return; }
          if (document.readyState === 'loading') { stable = 0; return; }
          if (document.querySelector('input[name="luci_password"]')) { stable = 0; return; }
          stable += 250;
          if (stable >= 1000) { clearInterval(timer); hideOverlay(); }
        } catch (e) {}
      }, 250);
      // Fallback: force removal after 12 s so an error never leaves a blank screen
      setTimeout(function () { hideOverlay(); }, 12000);
    }
    mount();
  } catch (e) {}
})();"#
        .to_string()
}

/// Builds the LuCI auto-login script.
///
/// LuCI logs in with POST /cgi-bin/luci/ and the fields luci_username / luci_password;
/// success is 302 + Set-Cookie: sysauth=... . Posting directly is far more reliable than driving the DOM:
/// newer LuCI renders the form in JS, and values written into the hidden template are reset.
///
/// Sent only while a password field is present, so an already signed-in page never gets a second POST;
/// a failed login does not reload, so it cannot loop.
fn autologin_script(username: &str, password: &str) -> String {
    let user = js_escape(username);
    let pass = js_escape(password);
    format!(
        r#"(function () {{
  var inFlight = false;
  var done = false;
  // Tell the overlay that auto-login is in charge: keep it until the post-login reload, never dismiss early
  try {{ window.__xlhAutoActive = true; }} catch (e) {{}}

  function show(failed) {{
    // The desktop overlay is driven by page state and is not dismissed here (that would reveal the form too early);
    // a failed login sets a flag so the overlay goes away and the user can type the password.
    if (failed) {{ try {{ window.__xlhLoginFailed = true; }} catch (e) {{}} }}
    // The mobile Kotlin script defines its own __xlhShow and keeps its protocol; on the desktop it is a no-op.
    try {{ if (window.__xlhShow) window.__xlhShow(); }} catch (e) {{}}
  }}

  function needsLogin() {{
    // A password field means a login page (the LuCI home page has none; reliable in practice).
    return !!document.querySelector('input[name="luci_password"]');
  }}

  function attempt() {{
    if (done || inFlight) return;
    if (!needsLogin()) {{
      // Already signed in (or not a login page): show the page
      done = true;
      show();
      return;
    }}
    inFlight = true;
    try {{
      var body = 'luci_username=' + encodeURIComponent("{user}") +
                 '&luci_password=' + encodeURIComponent("{pass}");
      var req = new XMLHttpRequest();
      req.open('POST', '/cgi-bin/luci/', true);
      req.setRequestHeader('Content-Type', 'application/x-www-form-urlencoded');
      req.onload = function () {{
        inFlight = false;
        if (req.status >= 200 && req.status < 400) {{
          done = true;
          // Mark "login submitted": the mobile Kotlin overlay skips on it, while the desktop is state driven,
          // so the flag stays unused (the overlay removes itself once the password field is gone).
          try {{ sessionStorage.setItem('__xlh_after_login', '1'); }} catch (e) {{}}
          location.reload();
        }} else {{
          // Login failed (wrong password etc.): drop the overlay and let the user take over
          done = true;
          show(true);
        }}
      }};
      req.onerror = function () {{ inFlight = false; done = true; show(true); }};
      req.send(body);
    }} catch (e) {{
      inFlight = false;
      done = true;
      show(true);
    }}
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', attempt);
  }} else {{
    attempt();
  }}
  setTimeout(attempt, 700);
  setTimeout(attempt, 1800);
}})();"#,
        user = user,
        pass = pass
    )
}

/// Manual-login mode: the only job is revealing a page that was hidden.
fn show_only_script() -> String {
    "(function(){try{if(window.__xlhShow)window.__xlhShow();}catch(e){}})();".to_string()
}

/// Toolbar at the top of a device page (back on the left, device name, refresh on the right).
///
/// Hosted in a Shadow DOM so LuCI themes cannot restyle it;
/// the page also gets equal padding, and sticky/fixed headers are pushed down so nothing is covered.
#[allow(dead_code)]
fn luci_toolbar_script(name: &str, home_origin: &str, inplace: bool) -> String {
    const TEMPLATE: &str = r#"(function () {
  if (window.top !== window.self) return;
  // Never inject the toolbar on the app's own list page: it would cover the app header
  if (location.origin === "__HOME__" || location.protocol === 'tauri:') return;
  var NAME = "__NAME__";
  var BAR = 48;
  var TOP = 0;
  var total = BAR + TOP;

  function install() {
    try {
      var root = document.documentElement;
      if (!root) return;
      if (document.getElementById('__xlh_nav')) return;

      var host = document.createElement('div');
      host.id = '__xlh_nav';
      host.setAttribute('style', 'all:initial;position:fixed;top:0;left:0;width:0;height:0;z-index:2147483647;');
      var sr = host.attachShadow ? host.attachShadow({ mode: 'open' }) : null;
      if (!sr) return;

      var style = document.createElement('style');
      style.textContent =
        '.bar{position:fixed;top:0;left:0;right:0;box-sizing:border-box;height:' + total + 'px;' +
        'padding:' + TOP + 'px 8px 0;display:flex;align-items:center;justify-content:space-between;' +
        'background:#fff;border-bottom:1px solid #e5e8f0;box-shadow:0 1px 2px rgba(15,23,42,.05);' +
        "font-family:system-ui,-apple-system,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif}" +
        '.grp{display:flex;align-items:center;gap:4px;flex:0 0 auto;z-index:1}' +
        '.btn{flex:0 0 36px;width:36px;height:36px;display:grid;place-items:center;border:0;' +
        'background:transparent;color:#334155;border-radius:10px;padding:0;cursor:pointer;' +
        '-webkit-tap-highlight-color:transparent}' +
        '.btn:hover{background:#f1f5f9}' +
        '.btn:active{background:#e2e8f0}' +
        '.btn svg{width:20px;height:20px;display:block}' +
        '.ttl{position:absolute;left:0;right:0;top:' + TOP + 'px;height:' + BAR + 'px;' +
        'display:flex;flex-direction:column;justify-content:center;align-items:center;gap:2px;' +
        'box-sizing:border-box;padding:0 92px;pointer-events:none;z-index:0}' +
        '.nm{max-width:100%;font-size:14.5px;font-weight:700;line-height:1.15;letter-spacing:-0.01em;' +
        'color:#1f2937;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}' +
        '.url{max-width:100%;font-size:11px;line-height:1.2;color:#94a3b8;' +
        'font-family:ui-monospace,SFMono-Regular,Consolas,monospace;white-space:nowrap;overflow:hidden;' +
        'text-overflow:ellipsis;user-select:text;-webkit-user-select:text;cursor:text;pointer-events:auto}';

      var bar = document.createElement('div');
      bar.className = 'bar';
      bar.innerHTML =
        '<div class="grp">' +
          '<button class="btn" id="bk" aria-label="返回">' +
            '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
            'stroke-linecap="round" stroke-linejoin="round"><path d="M15 18l-6-6 6-6"/></svg>' +
          '</button>' +
          '<button class="btn" id="hm" aria-label="回到设备列表">' +
            '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
            'stroke-linecap="round" stroke-linejoin="round">' +
            '<path d="M3 10.2 12 3l9 7.2"/><path d="M5.5 9v11.2h13V9"/></svg>' +
          '</button>' +
        '</div>' +
        '<div class="ttl" id="ttl"><div class="nm" id="nm"></div><div class="url" id="url"></div></div>' +
        '<div class="grp">' +
          '<button class="btn" id="rf" aria-label="刷新">' +
            '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
            'stroke-linecap="round" stroke-linejoin="round">' +
            '<path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/>' +
            '</svg>' +
          '</button>' +
        '</div>';

      sr.appendChild(style);
      sr.appendChild(bar);
      (document.body || root).appendChild(host);

      var nm = sr.getElementById('nm');
      var urlEl = sr.getElementById('url');
      if (nm) nm.textContent = NAME;
      window.__xlhSetTitle = function (n) {
        if (nm) nm.textContent = n || '';
        NAME = n || '';
      };

      // The second line shows the current URL, selectable and copyable, and follows LuCI navigation (hash routing too)
      function syncUrl() {
        if (!urlEl) return;
        var current = location.href;
        if (urlEl.textContent !== current) {
          urlEl.textContent = current;
          urlEl.title = current;
        }
      }
      syncUrl();
      window.addEventListener('hashchange', syncUrl);
      window.addEventListener('popstate', syncUrl);
      setInterval(syncUrl, 1200);

      var bk = sr.getElementById('bk');
      if (bk) bk.addEventListener('click', function (e) {
        e.preventDefault();
        try { history.back(); } catch (err) {}
      });
      // Home: multi-window mode uses a private scheme to raise the main window; in-place mode goes back in history
      var hm = sr.getElementById('hm');
      if (hm) hm.addEventListener('click', function (e) {
        e.preventDefault();
        __HOME_ACTION__
      });
      var rf = sr.getElementById('rf');
      if (rf) rf.addEventListener('click', function (e) {
        e.preventDefault();
        try { location.reload(); } catch (err) {}
      });

      var push = document.createElement('style');
      push.id = '__xlh_push';
      push.textContent =
        'html{padding-top:' + total + 'px !important;box-sizing:border-box !important}' +
        'body{padding-bottom:0 !important}' +
        'header,nav,.navbar,.mainmenu,#mainmenu{top:' + total + 'px !important}' +
        // LuCI positions #modal_overlay at top:0 with a small margin, so its dialogs
        // (including the file-upload dialog) sit behind our fixed toolbar. Shift only
        // the overlay's content down; its dark backdrop still covers the whole page.
        '#modal_overlay{padding-top:' + total + 'px !important;box-sizing:border-box !important}';
      (document.head || root).appendChild(push);
    } catch (e) {}
  }

  install();
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', install, { once: true });
  }
  setTimeout(install, 400);
})();"#;
    let home_action = if inplace {
        // In-place: the main window itself is on a LuCI page, so going back one entry returns to the list.
        // If history is too short (opened directly), fall back to the recorded app home URL.
        "var steps = 0; try { steps = history.length - 1; } catch (err) {}\
if (steps > 0) { try { history.go(-steps); } catch (err) {} }\
setTimeout(function () {\
  try {\
    var cur = location.hostname || '';\
    var home = sessionStorage.getItem('__xlh_home') || '';\
    if (home && cur && cur !== 'localhost' && cur !== 'tauri.localhost') { location.href = home; }\
  } catch (err) {}\
}, 400);"
    } else {
        "try { location.href = 'xlucihub://home'; } catch (err) {}"
    };
    TEMPLATE.replace("__NAME__", &js_escape(name))
        .replace("__HOME__", &js_escape(home_origin))
        .replace("__HOME_ACTION__", home_action)
}

/// The three messages the download toast shows, supplied by the frontend so the text follows the
/// interface language instead of being duplicated here.
#[derive(Clone, Deserialize)]
struct DownloadLabels {
    /// Shown while the bytes are being fetched
    working: String,
    /// Shown afterwards, `{path}` replaced by the file that was written
    saved: String,
    /// Shown when the fetch or the write fails, `{msg}` replaced by the reason
    failed: String,
}

impl Default for DownloadLabels {
    fn default() -> Self {
        Self {
            working: "正在下载，请稍候…".to_string(),
            saved: "已保存到 {path}".to_string(),
            failed: "下载失败：{msg}".to_string(),
        }
    }
}

/// Updates the toast text before a device is opened, so each LuCI page carries the current
/// interface language. The frontend calls this once at startup and on every language change.
#[tauri::command]
fn set_download_labels(state: tauri::State<'_, AppState>, labels: DownloadLabels) {
    if let Ok(mut current) = state.download_labels.lock() {
        *current = labels;
    }
}

fn current_download_script(state: &AppState) -> String {
    let labels = state
        .download_labels
        .lock()
        .map(|labels| labels.clone())
        .unwrap_or_default();
    download_script(&labels)
}

/// Injected into LuCI pages so their download buttons produce a file and a message.
///
/// LuCI 21.02 and later call `form.submit()` on a form built for the purpose, and `submit()` fires
/// no submit event, so the prototype is patched as well; older pages post the form normally, which
/// the capture-phase listener catches. Both are in the document from document-start, before LuCI's
/// own modules run.
fn download_script(labels: &DownloadLabels) -> String {
    let labels = serde_json::json!({
        "working": labels.working,
        "saved": labels.saved,
        "failed": labels.failed,
    })
    .to_string();

    TEMPLATE_DOWNLOAD.replace("__LABELS__", &labels)
}

const TEMPLATE_DOWNLOAD: &str = r#"(function () {
  if (window.__xlhDl) return;
  // The app itself is served from tauri:// or *.localhost; only router pages need this.
  var host = location.hostname || '';
  if (location.protocol === 'tauri:' || /(^|\.)localhost$/.test(host)) return;
  window.__xlhDl = true;

  var L = __LABELS__;
  var RE = /\/(?:cgi-backup|cgi-download|mtdblock)(?:[\/?#]|$)|\/backup\/download(?:[\/?#]|$)/i;
  var box = null;
  var hideTimer = 0;

  function style() {
    if (document.getElementById('__xlh-dl-style')) return;
    var s = document.createElement('style');
    s.id = '__xlh-dl-style';
    s.textContent = '@keyframes __xlhSpin{to{transform:rotate(360deg)}}';
    (document.head || document.documentElement).appendChild(s);
  }

  // One toast at the bottom: spinner while fetching, then the outcome for a few seconds.
  function show(text, spinning, ttl) {
    if (!document.body) return;
    style();
    if (!box || !box.parentNode) {
      box = document.createElement('div');
      box.style.cssText = 'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);' +
        'z-index:2147483647;display:flex;align-items:center;gap:9px;' +
        'max-width:min(560px,calc(100vw - 32px));padding:10px 14px;border-radius:10px;' +
        'background:rgba(17,24,39,.94);color:#f8fafc;box-shadow:0 8px 24px rgba(0,0,0,.3);' +
        'font:13px/1.45 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;' +
        'word-break:break-all;';
      document.body.appendChild(box);
    }
    box.textContent = '';
    if (spinning) {
      var dot = document.createElement('span');
      dot.style.cssText = 'flex:0 0 auto;width:14px;height:14px;border-radius:50%;' +
        'border:2px solid rgba(248,250,252,.3);border-top-color:#f8fafc;' +
        'animation:__xlhSpin .8s linear infinite;';
      box.appendChild(dot);
    }
    box.appendChild(document.createTextNode(text));
    clearTimeout(hideTimer);
    if (ttl) {
      hideTimer = setTimeout(function () { if (box) { box.remove(); box = null; } }, ttl);
    }
  }

  function toBase64(bytes) {
    var chunk = 0x8000, out = '';
    for (var i = 0; i < bytes.length; i += chunk) {
      out += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
    }
    return btoa(out);
  }

  function fileName(res, url) {
    var cd = '';
    try { cd = res.headers.get('Content-Disposition') || ''; } catch (e) {}
    var m = /filename\*?=(?:UTF-8'')?"?([^";]+)"?/i.exec(cd);
    if (m) { try { return decodeURIComponent(m[1]); } catch (e) { return m[1]; } }
    try {
      var last = new URL(url, location.href).pathname.split('/').pop();
      if (last) return last;
    } catch (e) {}
    return 'download';
  }

  // Fetch the same request the browser was about to make, then hand the bytes to the app.
  function grab(url, method, body) {
    var bridge = window.__TAURI_INTERNALS__;
    if (!bridge || typeof bridge.invoke !== 'function') {
      show(L.failed.replace('{msg}', 'no-bridge'), false, 9000);
      return;
    }
    show(L.working, true, 0);
    var init = { method: method, credentials: 'same-origin' };
    if (body) init.body = body;
    fetch(url, init).then(function (res) {
      if (!res.ok) throw new Error('HTTP ' + res.status);
      var name = fileName(res, url);
      return res.arrayBuffer().then(function (buf) {
        var bytes = new Uint8Array(buf);
        if (!bytes.length) throw new Error('empty');
        return bridge.invoke('save_download', { name: name, data: toBase64(bytes) });
      });
    }).then(function (path) {
      show(L.saved.replace('{path}', String(path)), false, 8000);
    }).catch(function (err) {
      var msg = err && err.message ? err.message : String(err);
      show(L.failed.replace('{msg}', msg), false, 10000);
    });
  }

  function fields(form) {
    var out = new URLSearchParams();
    var els = form.elements || [];
    for (var i = 0; i < els.length; i++) {
      var el = els[i];
      if (!el || !el.name || el.disabled) continue;
      if ((el.type === 'checkbox' || el.type === 'radio') && !el.checked) continue;
      out.append(el.name, el.value == null ? '' : el.value);
    }
    return out;
  }

  function isDownload(url) { return !!url && RE.test(url); }

  // LuCI's backup button calls submit() directly, which fires no submit event.
  if (typeof HTMLFormElement !== 'undefined') {
    var nativeSubmit = HTMLFormElement.prototype.submit;
    HTMLFormElement.prototype.submit = function () {
      if (isDownload(this.action)) { grab(this.action, 'POST', fields(this)); return; }
      return nativeSubmit.apply(this, arguments);
    };
  }

  document.addEventListener('submit', function (ev) {
    var form = ev.target;
    if (!form || !isDownload(form.action)) return;
    ev.preventDefault();
    ev.stopPropagation();
    grab(form.action, (form.method || 'post').toUpperCase(), fields(form));
  }, true);

  document.addEventListener('click', function (ev) {
    var node = ev.target;
    var a = node && node.closest ? node.closest('a[href]') : null;
    if (!a || !(isDownload(a.href) || a.hasAttribute('download'))) return;
    ev.preventDefault();
    ev.stopPropagation();
    grab(a.href, 'GET', null);
  }, true);
})();"#;

/// Builds the LuCI entry URL for a device.
/// It points at /cgi-bin/luci/ rather than the site root: the root answers with a meta-refresh page
/// that then jumps to the login page, costing two loads and confusing the auto-login timing.
fn device_url(device: &Device) -> Result<Url, String> {
    let needs_port = !((device.scheme == "http" && device.port == 80)
        || (device.scheme == "https" && device.port == 443));
    let host = if needs_port {
        format!("{}:{}", device.host, device.port)
    } else {
        device.host.clone()
    };
    let raw = format!("{}://{}/cgi-bin/luci/", device.scheme, host);
    Url::parse(&raw).map_err(|e| format!("设备地址无效: {}", e))
}

/// Raises the main list window (un-minimises, brings it forward) without touching this window.
/// If the main window is gone, a new one is created with the same spec as tauri.conf.json, so Home always does something.
#[cfg(desktop)]
fn focus_or_create_main(app: &tauri::AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
        return;
    }

    let created = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("OpenWrt 管理中心")
        .inner_size(1100.0, 760.0)
        .min_inner_size(720.0, 520.0)
        .center()
        .build();
    if let Ok(window) = created {
        apply_text_zoom(window.as_ref(), saved_zoom(app));
        let _ = window.set_focus();
    }
}

#[cfg(desktop)]
fn saved_zoom(app: &tauri::AppHandle) -> i32 {
    app.try_state::<AppState>()
        .and_then(|state| state.text_zoom.lock().ok().map(|value| *value))
        .unwrap_or(100)
}

/// Desktop: every device gets its own WebView window.
/// With multi_window=false it degrades to the mobile-style in-place navigation.
#[cfg(desktop)]
#[tauri::command]
async fn open_device(
    app: tauri::AppHandle,
    device: Device,
    state: tauri::State<'_, AppState>,
    multi_window: bool,
) -> Result<(), String> {
    if !device.enabled {
        return Err("设备未启用".to_string());
    }
    let url = device_url(&device)?;

    if !multi_window {
        return open_device_inplace(&app, &state, &device, url, false);
    }

    let label = format!("luci-{}", device.id);

    // The toolbar script uses it to tell whether a page belongs to the app; cheap to read from the main window's origin
    let home_origin = app
        .get_webview_window("main")
        .and_then(|w| w.url().ok())
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_else(|| "tauri://localhost".to_string());

    // That device's window already exists: bring it forward without reloading (the user keeps their LuCI page)
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.show();
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }

    let auto_login = device.auth_mode == "luci" && !device.username.is_empty();

    let mut builder =
        WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(url)).title(&device.name);

    builder = builder
        .inner_size(1180.0, 820.0)
        .min_inner_size(640.0, 480.0)
        .resizable(true)
        .center();

    if auto_login {
        // The overlay hides the page at document-start and covers it with a spinner, so the window may appear at once:
        // the user sees the spinner rather than the LuCI login form, and page state removes it after login.
        builder = builder.initialization_script(login_overlay_script());
        builder = builder
            .initialization_script(autologin_script(&device.username, &device.password));
    }
    // Top toolbar (back / home / device name / refresh)
    builder = builder.initialization_script(luci_toolbar_script(&device.name, &home_origin, false));
    // Downloads are intercepted from document-start, before LuCI installs its own click handlers.
    builder = builder.initialization_script(current_download_script(&state));

    // The toolbar's Home button navigates to xlucihub://home: intercept it, raise the main window,
    // and leave this window untouched; create the main window if it is gone. Returning false cancels the navigation.
    let nav_app = app.clone();
    builder = builder.on_navigation(move |url| {
        if url.scheme() == "xlucihub" {
            let app = nav_app.clone();
            // Touching windows inside the navigation callback hits the WebView's stack; do it in an async task
            tauri::async_runtime::spawn(async move {
                focus_or_create_main(&app);
            });
            return false;
        }
        true
    });

    let window = builder
        .build()
        .map_err(|e| format!("打开 LuCI 窗口失败: {}", e))?;
    apply_text_zoom(window.as_ref(), saved_zoom(&app));
    Ok(())
}

/// Shared in-place navigation (always used on mobile; on desktop when multi-window is off).
/// Navigates the main WebView to LuCI and injects auto-login plus the toolbar once the page loads.
/// mobile_toolbar=true leaves room for the status bar above the toolbar (mobile cutouts); false on desktop.
fn open_device_inplace(
    app: &tauri::AppHandle,
    state: &tauri::State<'_, AppState>,
    device: &Device,
    url: Url,
    _mobile_toolbar: bool,
) -> Result<(), String> {
    let host = url.host_str().unwrap_or("").to_string();

    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "找不到主窗口".to_string())?;

    // Read the current (list page) URL first; the toolbar's Home button uses it as a fallback.
    let home_url = main
        .url()
        .map(|u| u.to_string())
        .unwrap_or_else(|_| "http://tauri.localhost/".to_string());
    #[cfg(desktop)]
    let home_origin = main
        .url()
        .ok()
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_else(|| "tauri://localhost".to_string());

    // Login overlay: cover the LuCI login page with a spinner instead of showing its own form.
    // Only for auto-login devices; manual-login devices must show the login page.
    // Mobile gets the overlay earlier from the Kotlin document-start script (see MainActivity); this is a guarded fallback.
    let mut script = String::new();
    if device.auth_mode == "luci" && !device.username.is_empty() {
        script.push_str(&login_overlay_script());
    }

    // The overlay is in place from document-start; this script controls when it goes away:
    // the login script handles auto-login devices, show_only_script handles manual ones.
    // The toolbar's Home button goes back in history here (no scheme: in-place navigation has no on_navigation hook).
    script.push_str(&format!(
        "(function(){{var n=\"{}\";var h=\"{}\";\
try{{sessionStorage.setItem('__xlh_dev',n);sessionStorage.setItem('__xlh_home',h);}}catch(e){{}}\
try{{if(window.__xlhSetTitle)window.__xlhSetTitle(n);}}catch(e){{}}}})();",
        js_escape(&device.name),
        js_escape(&home_url)
    ));
    if device.auth_mode == "luci" && !device.username.is_empty() {
        script.push_str(&autologin_script(&device.username, &device.password));
    } else {
        script.push_str(&show_only_script());
    }
    // Desktop in-place navigation has no Kotlin document-start toolbar, so inject it here:
    // a LuCI login reloads and internal navigation loads a full page, so the toolbar is re-installed after every load,
    // which is why it lives in its own field and is not cleared with the one-shot script.
    #[cfg(desktop)]
    let toolbar = luci_toolbar_script(&device.name, &home_origin, true);

    {
        let mut pending = state
            .pending_login
            .lock()
            .map_err(|e| format!("内部状态错误: {}", e))?;
        *pending = PendingLogin {
            host,
            script,
            #[cfg(desktop)]
            toolbar,
            download: current_download_script(state),
        };
    }

    main.navigate(url)
        .map_err(|e| format!("打开 LuCI 失败: {}", e))?;
    Ok(())
}

/// Mobile: a single WebView, so navigate to LuCI in place inside the main window.
/// Returning to the list is left to Tauri's Android/iOS back handling (canGoBack -> goBack).
#[cfg(mobile)]
#[tauri::command]
async fn open_device(
    app: tauri::AppHandle,
    device: Device,
    state: tauri::State<'_, AppState>,
    _multi_window: bool,
) -> Result<(), String> {
    if !device.enabled {
        return Err("设备未启用".to_string());
    }
    let url = device_url(&device)?;
    // Mobile has one WebView and no multi-window switch; navigation is always in place.
    open_device_inplace(&app, &state, &device, url, true)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());

    // In-place navigation: after the page loads, inject auto-login if it is the target device.
    // Needed on mobile always and on desktop when multi-window is off, so registered on both.
    let builder = builder
        .manage(AppState {
            pending_login: Mutex::new(PendingLogin::default()),
            download_labels: Mutex::new(DownloadLabels::default()),
            text_zoom: Mutex::new(100),
        })
        .on_page_load(|webview, payload| {
            if payload.event() != tauri::webview::PageLoadEvent::Finished {
                return;
            }
            let Some(state) = webview.app_handle().try_state::<AppState>() else {
                return;
            };
            let target_host = payload.url().host_str().unwrap_or("").to_string();

            let (host, script) = {
                let pending = match state.pending_login.lock() {
                    Ok(p) => p,
                    Err(_) => return,
                };
                if pending.host.is_empty() || target_host != pending.host {
                    return;
                }
                (pending.host.clone(), pending.script.clone())
            };

            if !script.is_empty() {
                let _ = webview.eval(script);
            }

            // Desktop single window: re-inject the toolbar after every LuCI page load.
            // a login reload or internal navigation rebuilds the DOM and drops the old toolbar,
            // so it must not be cleared with the one-shot script; the script dedupes on __xlh_nav.
            #[cfg(desktop)]
            {
                let toolbar = state
                    .pending_login
                    .lock()
                    .map(|p| p.toolbar.clone())
                    .unwrap_or_default();
                if !toolbar.is_empty() {
                    let _ = webview.eval(toolbar);
                }
            }

            // In-place navigation has no document-start hook, so re-install the download
            // interceptor after each load. It dedupes on __xlhDl and is kept like the toolbar.
            let download = state
                .pending_login
                .lock()
                .map(|p| p.download.clone())
                .unwrap_or_default();
            if !download.is_empty() {
                let _ = webview.eval(download);
            }

            // Clear the one-shot script (session write / auto-login) after injecting, so a reload does not log in twice
            if let Ok(mut pending) = state.pending_login.lock() {
                if pending.host == host {
                    pending.script.clear();
                }
            }
        });

    builder
        .invoke_handler(tauri::generate_handler![
            list_devices,
            save_device,
            delete_device,
            reorder_devices,
            reboot_device,
            probe_devices,
            open_device,
            is_desktop_app,
            encode_device_list,
            decode_device_list,
            import_devices,
            save_download,
            set_download_labels,
            set_text_zoom
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_zoom_stays_within_the_slider_range() {
        assert_eq!(clamp_text_zoom(50), 100);
        assert_eq!(clamp_text_zoom(125), 125);
        assert_eq!(clamp_text_zoom(200), 150);
    }

    fn sample(id: &str) -> String {
        format!(
            r#"{{"id":"{}","name":"RTG","host":"192.168.1.1","port":80,"scheme":"http",
                "username":"root","password":"secret","authMode":"luci","enabled":true}}"#,
            id
        )
    }

    #[test]
    fn round_trips_without_a_passphrase() {
        let json = format!("[{}]", sample("a"));
        let text = encode_device_list(json, String::new()).expect("should encode");
        assert!(text.starts_with(&format!("{}{}", LIST_PREFIX, PLAIN_TAG)));

        let devices = decode_device_list(text, String::new()).expect("should decode");
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "a");
        assert_eq!(devices[0].password, "secret", "export must keep the password");
    }

    #[test]
    fn round_trips_with_a_passphrase_and_hides_the_contents() {
        let json = format!("[{}]", sample("a"));
        let text = encode_device_list(json, "hunter2".to_string()).expect("should encode");
        assert!(text.starts_with(&format!("{}{}", LIST_PREFIX, SEALED_TAG)));
        assert!(
            !text.contains("secret") && !text.contains("192.168.1.1"),
            "a sealed export must not carry the password or the address in the clear"
        );

        let devices = decode_device_list(text.clone(), "hunter2".to_string()).expect("should decode");
        assert_eq!(devices[0].password, "secret");

        assert_eq!(
            decode_device_list(text.clone(), "wrong".to_string()).unwrap_err(),
            ERR_WRONG_PASSWORD
        );
        assert_eq!(
            decode_device_list(text, String::new()).unwrap_err(),
            ERR_NEED_PASSWORD,
            "a sealed export cannot be read without the passphrase"
        );
    }

    #[test]
    fn seals_the_same_list_differently_each_time() {
        let json = format!("[{}]", sample("a"));
        let first = encode_device_list(json.clone(), "pw".to_string()).expect("should encode");
        let second = encode_device_list(json, "pw".to_string()).expect("should encode");
        assert_ne!(first, second, "salt and nonce are random, so the text must differ");
    }

    #[test]
    fn accepts_plain_json_and_a_bare_base64_blob() {
        let json = format!("[{}]", sample("a"));
        let devices = decode_device_list(json.clone(), String::new()).expect("plain json should work");
        assert_eq!(devices.len(), 1);

        let bare = b64_encode(json.as_bytes());
        let devices = decode_device_list(bare, String::new()).expect("bare base64 should work");
        assert_eq!(devices.len(), 1);
    }

    #[test]
    fn ignores_whitespace_from_a_paste() {
        let json = format!("[{}]", sample("a"));
        let text = encode_device_list(json, String::new()).expect("should encode");
        let wrapped = format!("{}\n  {}", text, "");
        assert!(decode_device_list(wrapped, String::new()).is_ok());
    }

    #[test]
    fn fills_defaults_for_fields_an_old_export_lacks() {
        let json = r#"[{"id":"a","host":"10.0.0.1","username":"root","password":"p"}]"#;
        let devices = parse_imported(json).expect("should parse");
        let device = &devices[0];
        assert_eq!(device.port, 80);
        assert_eq!(device.scheme, "http");
        assert_eq!(device.auth_mode, "luci");
        assert!(device.enabled, "records without the field count as enabled");
        assert_eq!(device.name, "10.0.0.1", "name falls back to the address");
    }

    #[test]
    fn repairs_duplicate_and_missing_ids() {
        let json = format!("[{0},{0}]", sample("dup"));
        let devices = parse_imported(&json).expect("should parse");
        assert_eq!(devices[0].id, "dup");
        assert_ne!(devices[1].id, "dup", "a reused id has to be replaced");
        assert!(devices[1].id.starts_with("imported-"));
    }

    #[test]
    fn download_names_cannot_escape_the_download_folder() {
        let name = sanitize_file_name("  ../../etc/passwd?.tar.gz  ");
        assert!(!name.contains('/') && !name.contains('\\'), "no path separators");
        assert!(!name.contains('?') && !name.starts_with('.'), "no unsafe leading characters");
        assert_eq!(sanitize_file_name(" ... "), "download");
    }

    #[test]
    fn reports_bad_input_with_the_reasons_the_ui_translates() {
        assert_eq!(decode_device_list("  ".to_string(), String::new()).unwrap_err(), ERR_EMPTY);
        assert_eq!(decode_device_list("not text".to_string(), String::new()).unwrap_err(), ERR_BAD_FORMAT);
        assert_eq!(decode_device_list("[]".to_string(), String::new()).unwrap_err(), ERR_NO_DEVICES);

        let json = r#"[{"id":"a","name":"x","host":"  ","username":"","password":""}]"#;
        assert_eq!(
            decode_device_list(json.to_string(), String::new()).unwrap_err(),
            format!("{}1", ERR_NO_HOST)
        );
    }
}
