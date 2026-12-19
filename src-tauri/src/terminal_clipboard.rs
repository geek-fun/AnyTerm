use arboard::{Clipboard, Error};
use std::sync::Mutex;
use tauri::State;

#[derive(Default)]
pub struct TerminalClipboard(Mutex<Option<Clipboard>>);

impl TerminalClipboard {
    pub(crate) fn with_clipboard<T>(
        &self,
        operation: impl FnOnce(&mut Clipboard) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut clipboard = self.0.lock().map_err(|_| Error::Unknown {
            description: "The clipboard is unavailable".into(),
        })?;
        let clipboard = match &mut *clipboard {
            Some(clipboard) => clipboard,
            slot @ None => slot.insert(Clipboard::new()?),
        };
        operation(clipboard)
    }

    pub fn shutdown(&self) {
        // Keep X11 selection ownership between commands and release it cleanly on exit.
        if let Ok(mut clipboard) = self.0.lock() {
            clipboard.take();
        }
    }
}

#[tauri::command]
pub async fn read_terminal_clipboard(
    state: State<'_, TerminalClipboard>,
) -> Result<String, String> {
    match state.with_clipboard(Clipboard::get_text) {
        Ok(text) => Ok(text),
        Err(Error::ContentNotAvailable) => Ok(String::new()),
        Err(error) => Err(error.to_string()),
    }
}

#[tauri::command]
pub async fn write_terminal_clipboard(
    state: State<'_, TerminalClipboard>,
    text: String,
) -> Result<(), String> {
    state
        .with_clipboard(|clipboard| clipboard.set_text(text))
        .map_err(|error| error.to_string())
}
