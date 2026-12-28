//! Native multi-window controls (Mini window, independent window, separate display windows)
//! and offscreen monitor recovery for live desktop sessions.

use super::{Sessions, CLOSED};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WindowMode {
    Window,
    Mini,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopWindowEventPayload {
    pub window_label: String,
    pub session_id: String,
    pub display_id: Option<u32>,
}

pub(super) fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub(crate) fn sanitize_label_part(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
        .take(40)
        .collect()
}

pub(crate) fn window_label_for(session_id: &str, display_id: Option<u32>) -> String {
    let base = sanitize_label_part(session_id);
    match display_id {
        Some(display) => format!("desktop-{base}-d{display}"),
        None => format!("desktop-{base}"),
    }
}

pub(super) fn window_path(
    session_id: &str,
    mode: WindowMode,
    protocol: super::Protocol,
    security: &str,
    display_id: Option<u32>,
) -> String {
    let mode = match mode {
        WindowMode::Mini => "mini",
        WindowMode::Window => "window",
    };
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("session", session_id)
        .append_pair("mode", mode)
        .append_pair("protocol", protocol.name())
        .append_pair("security", security);
    if let Some(display) = display_id {
        query.append_pair("display", &display.to_string());
    }
    format!("index.html?{}#/desktop-window", query.finish())
}

pub(crate) fn clamp_bounds_to_monitors(
    bounds: WindowBounds,
    monitors: &[(i32, i32, u32, u32, f64)],
    min_w: u32,
    min_h: u32,
) -> (WindowBounds, bool) {
    if monitors.is_empty() {
        return (bounds, false);
    }
    let visible = monitors.iter().any(|&(mx, my, mw, mh, scale)| {
        let overlap = |a: i32, aw: u32, b: i32, bw: u32| {
            (i64::from(a) + i64::from(aw)).min(i64::from(b) + i64::from(bw)) - i64::from(a.max(b))
        };
        overlap(bounds.x, bounds.width, mx, mw) as f64 >= 64.0 * scale
            && overlap(bounds.y, bounds.height, my, mh) as f64 >= 48.0 * scale
    });
    if visible {
        return (bounds, false);
    }
    let (mx, my, mw, mh, scale) = monitors[0];
    let (min_w, min_h) = (
        (f64::from(min_w) * scale).round() as u32,
        (f64::from(min_h) * scale).round() as u32,
    );
    let width = bounds.width.max(min_w).min(mw);
    let height = bounds.height.max(min_h).min(mh);
    let x = mx + ((mw.saturating_sub(width)) / 2) as i32;
    let y = my + ((mh.saturating_sub(height)) / 2) as i32;
    (
        WindowBounds {
            x,
            y,
            width,
            height,
        },
        true,
    )
}

fn recover_window_if_offscreen(window: &WebviewWindow) -> bool {
    let Ok(mut monitors) = window.available_monitors() else {
        return false;
    };
    if let Ok(Some(primary)) = window.primary_monitor() {
        monitors.sort_by_key(|m| m.position() != primary.position());
    }
    let rects: Vec<_> = monitors
        .into_iter()
        .map(|m| {
            let p = m.position();
            let s = m.size();
            (p.x, p.y, s.width, s.height, m.scale_factor())
        })
        .collect();
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return false;
    };
    let (next, moved) = clamp_bounds_to_monitors(
        WindowBounds {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
        },
        &rects,
        320,
        220,
    );
    if moved {
        let _ = window.set_size(PhysicalSize::new(next.width, next.height));
        let _ = window.set_position(PhysicalPosition::new(next.x, next.y));
    }
    moved
}

fn window_dimensions(mode: WindowMode) -> (f64, f64, f64, f64) {
    match mode {
        WindowMode::Mini => (440.0, 290.0, 320.0, 220.0),
        WindowMode::Window => (1120.0, 720.0, 640.0, 420.0),
    }
}

// Building a WebView2 window from a synchronous IPC handler can block its own event loop.
#[tauri::command]
pub(crate) async fn desktop_open_window(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    session_id: String,
    mode: WindowMode,
    title: String,
    display_id: Option<u32>,
    bounds: Option<WindowBounds>,
) -> Result<String, String> {
    let (protocol, security) = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&session_id).ok_or(CLOSED)?;
        (session.protocol, session.security)
    };
    let label = window_label_for(&session_id, display_id);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.set_title(&title);
        let _ = existing.unminimize();
        desktop_update_window_mode(app, label.clone(), mode)?;
        return Ok(label);
    }

    let path = window_path(&session_id, mode, protocol, security, display_id);
    let url = WebviewUrl::App(path.into());
    let (default_w, default_h, min_w, min_h) = window_dimensions(mode);
    let mut builder = WebviewWindowBuilder::new(&app, &label, url)
        .title(&title)
        .inner_size(default_w, default_h)
        .min_inner_size(min_w, min_h)
        .always_on_top(mode == WindowMode::Mini)
        .resizable(true)
        .visible(true);
    if let Some(b) = bounds {
        builder = builder.position(f64::from(b.x), f64::from(b.y));
    } else {
        builder = builder.center();
    }
    let window = builder.build().map_err(|_| "DESKTOP_WINDOW_FAILED")?;
    recover_window_if_offscreen(&window);

    let emit_app = app.clone();
    let emit_label = label.clone();
    let emit_session = session_id;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let _ = emit_app.emit(
                "desktop-window-closed",
                DesktopWindowEventPayload {
                    window_label: emit_label.clone(),
                    session_id: emit_session.clone(),
                    display_id,
                },
            );
        }
    });
    Ok(label)
}

#[tauri::command]
pub(crate) fn desktop_update_window_mode(
    app: AppHandle,
    window_label: String,
    mode: WindowMode,
) -> Result<(), String> {
    if !window_label.starts_with("desktop-") {
        return Err("DESKTOP_WINDOW_INVALID".into());
    }
    let window = app
        .get_webview_window(&window_label)
        .ok_or("DESKTOP_WINDOW_NOT_FOUND")?;
    window
        .set_always_on_top(mode == WindowMode::Mini)
        .map_err(|_| "DESKTOP_WINDOW_FAILED")?;
    let (w, h, min_w, min_h) = window_dimensions(mode);
    window
        .set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)))
        .map_err(|_| "DESKTOP_WINDOW_FAILED")?;
    window
        .set_size(tauri::LogicalSize::new(w, h))
        .map_err(|_| "DESKTOP_WINDOW_FAILED")?;
    recover_window_if_offscreen(&window);
    let _ = window.set_focus();
    let _ = window.emit_to(window.label(), "desktop-window-mode", mode);
    Ok(())
}

pub(super) fn belongs_to_session(label: &str, session_id: &str) -> bool {
    if !valid_session_id(session_id) {
        return false;
    }
    let base = window_label_for(session_id, None);
    label == base
        || label
            .strip_prefix(&format!("{base}-d"))
            .is_some_and(|suffix| suffix.parse::<u32>().is_ok())
}

#[tauri::command]
pub(crate) fn desktop_return_to_workspace(
    app: AppHandle,
    window_label: String,
    session_id: String,
) -> Result<(), String> {
    if !belongs_to_session(&window_label, &session_id) {
        return Err("DESKTOP_WINDOW_INVALID".into());
    }
    let display_id = window_label
        .strip_prefix(&format!("desktop-{session_id}-d"))
        .and_then(|suffix| suffix.parse::<u32>().ok());
    if let Some(window) = app.get_webview_window(&window_label) {
        window.close().map_err(|_| "DESKTOP_WINDOW_FAILED")?;
    }
    let _ = app.emit(
        "desktop-window-returned",
        DesktopWindowEventPayload {
            window_label,
            session_id,
            display_id,
        },
    );
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn desktop_recover_windows(app: AppHandle) -> Result<usize, String> {
    let mut recovered = 0usize;
    for (label, window) in app.webview_windows() {
        if label.starts_with("desktop-") && recover_window_if_offscreen(&window) {
            recovered += 1;
        }
    }
    Ok(recovered)
}
