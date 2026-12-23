use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

#[tauri::command]
pub async fn read_terminal_clipboard(app: AppHandle) -> Result<String, String> {
    app.clipboard()
        .read_text()
        .map_err(|_| "CLIPBOARD_UNAVAILABLE".into())
}

#[tauri::command]
pub async fn write_terminal_clipboard(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard()
        .write_text(text)
        .map_err(|_| "CLIPBOARD_UNAVAILABLE".into())
}
