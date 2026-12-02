use reqwest::redirect::Policy;
use std::time::Duration;
use tauri::{ipc::Channel, AppHandle, Manager, Resource, ResourceId, Url, Webview};
use tauri_plugin_log::{Target, TargetKind};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

const FEED: &str = "https://github.com/geek-fun/AnyTerm/releases/latest/download/latest.json";
const LOG_TARGET: &str = "anyterm::updates";

pub fn diagnostic_logger() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_log::Builder::new()
        .targets([Target::new(TargetKind::LogDir {
            file_name: Some("updates".into()),
        })])
        .filter(|metadata| metadata.target() == LOG_TARGET)
        .build()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    rid: ResourceId,
    version: String,
    notes: Option<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum UpdateProgress {
    Downloading { percent: Option<u8> },
    Installing,
}

struct PendingUpdate {
    update: Update,
    installing: Mutex<()>,
}

impl Resource for PendingUpdate {}

fn is_release_url(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }

    match url.host_str() {
        Some("github.com") => url.path().starts_with("/geek-fun/AnyTerm/releases/"),
        Some("release-assets.githubusercontent.com") => {
            url.path().starts_with("/github-production-release-asset/")
        }
        Some("objects.githubusercontent.com") => url
            .path()
            .starts_with("/github-production-release-asset-2e65be/"),
        _ => false,
    }
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    webview: Webview,
    diagnostics: bool,
) -> Result<Option<UpdateInfo>, String> {
    let has_verification_key = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|config| config.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| !key.trim().is_empty());
    if !has_verification_key {
        return Err("UPDATER_KEY_REQUIRED".into());
    }

    let endpoint = Url::parse(FEED).map_err(|error| error.to_string())?;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|error| error.to_string())?
        .timeout(Duration::from_secs(15))
        .configure_client(|client| {
            client
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(30))
                .redirect(Policy::custom(|attempt| {
                    if attempt.previous().len() < 5 && is_release_url(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.error("Update redirect is outside GitHub Releases")
                    }
                }))
        })
        .build()
        .map_err(|error| error.to_string())?;

    if diagnostics {
        log::info!(target: LOG_TARGET, "GET {FEED}");
    }

    let Some(update) = updater.check().await.map_err(|error| error.to_string())? else {
        return Ok(None);
    };
    // A release manifest must point to an asset in the AnyTerm repository.
    if update.download_url.host_str() != Some("github.com")
        || !is_release_url(&update.download_url)
        || !update
            .download_url
            .path()
            .starts_with("/geek-fun/AnyTerm/releases/download/")
    {
        return Err("Update asset is outside the AnyTerm releases".into());
    }

    let version = update.version.clone();
    let notes = update.body.clone();
    let rid = webview.resources_table().add(PendingUpdate {
        update,
        installing: Mutex::new(()),
    });
    Ok(Some(UpdateInfo {
        rid,
        version,
        notes,
    }))
}

#[tauri::command]
pub async fn install_app_update(
    webview: Webview,
    rid: ResourceId,
    on_event: Channel<UpdateProgress>,
) -> Result<(), String> {
    let pending = webview
        .resources_table()
        .get::<PendingUpdate>(rid)
        .map_err(|error| error.to_string())?;
    let _install = pending
        .installing
        .try_lock()
        .map_err(|_| "This update is already being installed")?;
    let mut downloaded = 0usize;
    let mut last_percent = None;
    pending
        .update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk;
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| ((downloaded as u64).saturating_mul(100) / total).min(100) as u8);
                if percent != last_percent {
                    last_percent = percent;
                    let _ = on_event.send(UpdateProgress::Downloading { percent });
                }
            },
            || {
                let _ = on_event.send(UpdateProgress::Installing);
            },
        )
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirects_stay_on_github_release_hosts() {
        for url in [
            FEED,
            "https://github.com/geek-fun/AnyTerm/releases/download/v1.0.0/AnyTerm.app.tar.gz",
            "https://release-assets.githubusercontent.com/github-production-release-asset/123",
        ] {
            assert!(is_release_url(&Url::parse(url).unwrap()), "{url}");
        }

        for url in [
            "http://github.com/geek-fun/AnyTerm/releases/latest/download/latest.json",
            "https://github.com:444/geek-fun/AnyTerm/releases/latest/download/latest.json",
            "https://github.com/geek-fun/Other/releases/latest/download/latest.json",
            "https://github.com.example.net/geek-fun/AnyTerm/releases/download/file",
            "https://release-assets.githubusercontent.com/other-content",
        ] {
            assert!(!is_release_url(&Url::parse(url).unwrap()), "{url}");
        }
    }
}
