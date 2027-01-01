//! HarmonyOS host services. Only the typed commands below are exposed to ArkWeb.
use crate::ohos_bridge::{wait_for_host, Asset};
use napi_ohos::{
    bindgen_prelude::Promise,
    threadsafe_function::{ThreadsafeFunction, ThreadsafeFunctionCallMode},
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    ffi::{c_char, CStr},
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

type Callback = ThreadsafeFunction<String, Promise<String>, String, napi_ohos::Status, false>;
static SERVICE: Mutex<Option<Arc<Callback>>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();

static TITLE_BUTTONS: Mutex<Option<(u32, u32)>> = Mutex::new(None);

type ThemeCallback = ThreadsafeFunction<bool, (), bool, napi_ohos::Status, false>;

#[derive(Default)]
struct TitleTheme {
    dark: Option<bool>,
    callback: Option<ThemeCallback>,
}

impl TitleTheme {
    fn apply(&self) {
        if let (Some(callback), Some(dark)) = (&self.callback, self.dark) {
            callback.call(dark, ThreadsafeFunctionCallMode::NonBlocking);
        }
    }
}

// Vue hydration and the ArkUI window stage can finish in either order.
static TITLE_THEME: std::sync::LazyLock<Mutex<TitleTheme>> =
    std::sync::LazyLock::new(Mutex::default);

#[napi_derive_ohos::napi]
pub fn set_title_theme_callback(callback: Option<ThemeCallback>) {
    if let Ok(mut state) = TITLE_THEME.lock() {
        state.callback = callback;
        state.apply();
    }
}

#[tauri::command]
pub fn set_ohos_window_theme(dark: bool) {
    if let Ok(mut state) = TITLE_THEME.lock() {
        state.dark = Some(dark);
        state.apply();
    }
}

#[tauri::command]
pub fn ohos_title_button_area() -> Option<(u32, u32)> {
    *TITLE_BUTTONS.lock().ok()?
}

#[napi_derive_ohos::napi]
pub fn set_title_button_area(width: u32, height: u32) {
    if let Ok(mut area) = TITLE_BUTTONS.lock() {
        if *area == Some((width, height)) {
            return;
        }
        *area = Some((width, height));
    }
    if let Some(app) = APP.get() {
        let _ = app.emit("ohos-title-buttons", (width, height));
    }
}

#[link(name = "deviceinfo_ndk.z")]
extern "C" {
    fn OH_GetDeviceType() -> *const c_char;
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    // ArkWeb can advertise Linux. Supply the device family before Vue loads.
    let device = unsafe { OH_GetDeviceType() };
    let device = if device.is_null() {
        ""
    } else {
        // The SDK owns this null-terminated, read-only string.
        unsafe { CStr::from_ptr(device) }
            .to_str()
            .unwrap_or_default()
    };
    let family = match device {
        "phone" => "phone",
        "tablet" => "tablet",
        _ => "2in1",
    };
    tauri::plugin::Builder::new("ohos")
        .js_init_script(format!("window.__ANYTERM_OHOS__ = '{family}';"))
        .setup(|app, _| {
            let _ = APP.set(app.clone());
            Ok(())
        })
        .build()
}

#[napi_derive_ohos::napi]
pub fn set_service_callback(callback: Option<Callback>) {
    if let Ok(mut slot) = SERVICE.lock() {
        *slot = callback.map(Arc::new);
    }
}

static FOREGROUND: AtomicBool = AtomicBool::new(true);

struct FileDrop {
    ticket: String,
    created: std::time::Instant,
    paths: Vec<PathBuf>,
}

static FILE_DROP: Mutex<Option<FileDrop>> = Mutex::new(None);

// File paths come only from ArkUI. The webview can redeem a drop once,
// without ever receiving a filesystem path it could substitute or replay.
#[napi_derive_ohos::napi]
pub fn on_file_drag(x: f64, y: f64, action: String, paths: Vec<String>) {
    let Some(app) = APP.get().filter(|_| foreground()) else {
        return;
    };
    let mut ticket = None;
    if action == "drop" {
        let Ok(mut pending) = FILE_DROP.lock() else {
            return;
        };
        *pending = None;
        if !paths.is_empty() && paths.len() <= 128 {
            let id = uuid::Uuid::new_v4().to_string();
            *pending = Some(FileDrop {
                ticket: id.clone(),
                created: std::time::Instant::now(),
                paths: paths.into_iter().map(PathBuf::from).collect(),
            });
            ticket = Some(id);
        }
    }
    let _ = app.emit(
        "ohos-file-drag",
        json!({ "x": x, "y": y, "action": action, "ticket": ticket }),
    );
}

pub(crate) fn take_file_drop(tokens: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut pending = FILE_DROP.lock().map_err(|_| "SFTP_INVALID_PATH")?;
    let valid = pending.as_ref().is_some_and(|drop| {
        foreground()
            && drop.created.elapsed() < Duration::from_secs(30)
            && matches!(tokens, [id] if id.to_str() == Some(drop.ticket.as_str()))
    });
    if !valid {
        return Err("SFTP_INVALID_PATH".into());
    }
    pending
        .take()
        .map(|drop| drop.paths)
        .ok_or_else(|| "SFTP_INVALID_PATH".into())
}

pub(crate) fn foreground() -> bool {
    FOREGROUND.load(Ordering::Acquire)
}

pub(crate) async fn displays() -> std::io::Result<Vec<[i32; 4]>> {
    let result = service(json!({"action":"displays"}), 5)
        .await
        .map_err(|_| std::io::Error::other("RDP_LAYOUT"))?;
    serde_json::from_str(&result).map_err(|_| std::io::Error::other("RDP_LAYOUT"))
}

#[tauri::command]
pub async fn set_ohos_presentation(full: bool, span: bool) -> Result<(), String> {
    let mode = match (full, span) {
        (false, _) => "restore",
        (true, false) => "full",
        (true, true) => "span",
    };
    service(json!({"action": "presentation", "value": mode}), 8)
        .await
        .map(|_| ())
        .map_err(|_| "RDP_LAYOUT".into())
}

#[tauri::command]
pub async fn ohos_folders_available() -> bool {
    service(json!({"action":"foldersAvailable"}), 5)
        .await
        .as_deref()
        == Ok("true")
}

pub(crate) async fn microphone() -> std::io::Result<()> {
    service(json!({"action": "microphone"}), 90)
        .await
        .map(|_| ())
        .map_err(|_| std::io::Error::other("RDP_MIC_PERMISSION"))
}

#[napi_derive_ohos::napi]
pub fn on_background() {
    FOREGROUND.store(false, Ordering::Release);
    if let Ok(mut pending) = FILE_DROP.lock() {
        *pending = None;
    }
    crate::ssh_auth::ohos_agent::clear();
    if let Some(app) = APP.get() {
        app.state::<crate::desktop::Sessions>()
            .suspend_microphones();
        crate::storage::lock_on_screen_event(app);
        app.state::<crate::agent::Runtime>().cancel_all();
        let _ = app.emit("ohos-background", ());
    }
}

#[napi_derive_ohos::napi]
pub fn on_foreground() {
    FOREGROUND.store(true, Ordering::Release);
    if let Some(app) = APP.get() {
        let _ = app.emit("ohos-foreground", ());
    }
}

async fn service(request: serde_json::Value, seconds: u64) -> Result<String, ()> {
    let callback = SERVICE.lock().map_err(|_| ())?.clone().ok_or(())?;
    let call = async {
        let reply = callback
            .call_async(request.to_string())
            .await
            .map_err(|_| ())?;
        reply.await.map_err(|_| ())
    };
    tokio::time::timeout(Duration::from_secs(seconds), call)
        .await
        .map_err(|_| ())?
}

fn asset_request(name: &str, operation: Asset<'_>) -> serde_json::Value {
    json!({"action":"asset","name":name,"operation":operation})
}

pub(crate) fn asset(name: &str, operation: Asset<'_>) -> Result<String, ()> {
    wait_for_host(service(asset_request(name, operation), 10))
}

// ArkUI asks synchronously whether the workspace will consume Back.
static BACK_ENABLED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn set_ohos_back_enabled(enabled: bool) {
    BACK_ENABLED.store(enabled, Ordering::Release);
}

#[napi_derive_ohos::napi]
pub fn handle_back() -> bool {
    BACK_ENABLED.load(Ordering::Acquire)
        && APP
            .get()
            .is_some_and(|app| app.emit("ohos-back", ()).is_ok())
}

pub(crate) async fn copy_token(value: String) -> Result<(), String> {
    service(json!({"action":"copyToken","value":value}), 10)
        .await
        .map(|_| ())
        .map_err(|_| "CLIPBOARD_UNAVAILABLE".into())
}

#[tauri::command]
pub async fn write_terminal_clipboard(text: String) -> Result<(), String> {
    service(json!({"action":"copy","value":text}), 10)
        .await
        .map(|_| ())
        .map_err(|_| "CLIPBOARD_UNAVAILABLE".into())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    Repository,
    Terms,
    Privacy,
}

#[tauri::command]
pub async fn open_ohos_link(target: Link) -> Result<(), String> {
    let url = match target {
        Link::Repository => "https://github.com/geek-fun/AnyTerm",
        Link::Terms => "https://console.geekfun.club/legal/terms",
        Link::Privacy => "https://console.geekfun.club/legal/privacy",
    };
    open_url(url).await
}

pub(crate) async fn account_asset(name: &str, operation: Asset<'_>) -> Result<String, ()> {
    service(asset_request(name, operation), 10).await
}

// Only an active login can consume the one-time state. Never forward URLs to ArkWeb.
#[napi_derive_ohos::napi]
pub fn on_account_link(value: String) {
    if !crate::account::PLATFORM_ACCOUNT_ENABLED {
        return;
    }
    if let (Some(app), Ok(url)) = (APP.get(), reqwest::Url::parse(&value)) {
        tauri::async_runtime::spawn(crate::account::finish_sign_in(app.clone(), url));
    }
}

pub(crate) async fn open_url(url: &str) -> Result<(), String> {
    service(json!({"action":"link","value":url}), 10)
        .await
        .map(|_| ())
        .map_err(|_| "OPEN_FAILED".into())
}

#[tauri::command]
pub async fn request_terminal_notifications() -> Result<(), String> {
    service(json!({"action":"notifications"}), 60)
        .await
        .map(|_| ())
        .map_err(|_| "NOTIFICATION_DENIED".into())
}

#[tauri::command]
pub async fn notify_terminal_completion(title: String) -> Result<(), String> {
    service(
        json!({"action":"notify","value":title.chars().take(128).collect::<String>()}),
        10,
    )
    .await
    .map(|_| ())
    .map_err(|_| "NOTIFICATION_FAILED".into())
}

// Match the shared blocking picker contract. Only user-selected documents
// cross the bridge. The frontend cannot supply local filesystem paths.
#[derive(Default)]
pub(crate) struct FileDialog {
    name: Option<String>,
    suffixes: Vec<String>,
}

pub(crate) fn file_dialog(_: &AppHandle) -> FileDialog {
    FileDialog::default()
}

impl FileDialog {
    pub fn add_filter(mut self, _: &str, extensions: &[&str]) -> Self {
        self.suffixes
            .extend(extensions.iter().map(|suffix| format!(".{suffix}")));
        self
    }

    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        if crate::terminal_files::safe_name(&name) {
            self.name = Some(name);
        }
        self
    }

    fn pick(self, action: &str, multiple: bool) -> Option<Vec<PathBuf>> {
        let request =
            json!({"action":action,"name":self.name,"suffixes":self.suffixes,"multiple":multiple});
        let result = wait_for_host(service(request, 600)).ok()?;
        let paths: Vec<PathBuf> = serde_json::from_str(&result).ok()?;
        (!paths.is_empty() && paths.iter().all(|path| path.is_absolute())).then_some(paths)
    }

    pub fn blocking_pick_folder(self) -> Option<PathBuf> {
        self.pick("folder", false)?.pop()
    }

    pub fn blocking_pick_files(self) -> Option<Vec<PathBuf>> {
        self.pick("select", true)
    }

    pub fn blocking_pick_file(self) -> Option<PathBuf> {
        self.pick("select", false)?.pop()
    }

    pub fn blocking_save_file(self) -> Option<PathBuf> {
        self.pick("save", false)?.pop()
    }
}
