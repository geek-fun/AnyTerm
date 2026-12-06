use crate::{secrets, storage};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use zeroize::Zeroizing;

const LEGACY_ACCOUNT: &str = "terminal-assistant-provider";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProviderKind {
    Openai,
    Anthropic,
    Deepseek,
    Ollama,
}

impl ProviderKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Deepseek => "deepseek",
            Self::Ollama => "ollama",
        }
    }

    pub(crate) fn from_str(raw: &str) -> Option<Self> {
        match raw {
            "openai" => Some(Self::Openai),
            "anthropic" => Some(Self::Anthropic),
            "deepseek" => Some(Self::Deepseek),
            "ollama" => Some(Self::Ollama),
            _ => None,
        }
    }

    pub(crate) fn endpoint(self) -> &'static str {
        match self {
            Self::Openai => "https://api.openai.com",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Deepseek => "https://api.deepseek.com",
            Self::Ollama => "http://127.0.0.1:11434",
        }
    }

    pub(crate) fn compatibility(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            _ => "openai-compatible",
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Provider {
    pub kind: ProviderKind,
    pub model: String,
    pub api_key: Zeroizing<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderSettings {
    pub kind: ProviderKind,
    pub model: String,
    pub endpoint: &'static str,
    pub has_key: bool,
    pub legacy_keychain_cleanup_pending: bool,
}

pub(crate) fn validate_fields(
    model: &str,
    api_key: &str,
) -> Result<(String, Zeroizing<String>), &'static str> {
    let model = model.trim().to_owned();
    let trimmed_key = api_key.trim();
    if model.is_empty()
        || model.len() > 200
        || model.chars().any(char::is_control)
        || api_key.len() > 1500
        || trimmed_key.chars().any(char::is_control)
    {
        return Err("ASSISTANT_PROVIDER_INVALID");
    }
    Ok((model, Zeroizing::new(trimmed_key.to_owned())))
}

/// Legacy OS keychain access is injectable so migration tests never touch the user's keychain.
pub(crate) trait LegacyKeychain: Send + Sync {
    fn get(&self) -> Result<Option<Provider>, &'static str>;
    fn remove(&self) -> Result<(), &'static str>;
}

pub(crate) struct OsLegacyKeychain(String);

impl OsLegacyKeychain {
    pub(crate) fn for_app(app: &AppHandle) -> Self {
        Self(app.config().identifier.clone())
    }

    fn entry(&self) -> Result<keyring::Entry, &'static str> {
        keyring::Entry::new(&self.0, LEGACY_ACCOUNT).map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")
    }
}

impl LegacyKeychain for OsLegacyKeychain {
    fn get(&self) -> Result<Option<Provider>, &'static str> {
        match self.entry()?.get_password() {
            Ok(value) => {
                let value = Zeroizing::new(value);
                serde_json::from_str(&value)
                    .map(Some)
                    .map_err(|_| "ASSISTANT_PROVIDER_INVALID")
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("ASSISTANT_KEYCHAIN_UNAVAILABLE"),
        }
    }

    fn remove(&self) -> Result<(), &'static str> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("ASSISTANT_KEYCHAIN_UNAVAILABLE"),
        }
    }
}

pub(crate) async fn load(app: &AppHandle) -> Result<Option<Provider>, String> {
    let legacy = OsLegacyKeychain::for_app(app);
    let (provider, status) = storage::blocking_with_status(app.clone(), move |storage| {
        storage.load_assistant_provider(&legacy)
    })
    .await?;
    if status.locked
        && provider
            .as_ref()
            .is_some_and(|item| item.kind != ProviderKind::Ollama)
    {
        return Err(secrets::LOCKED.into());
    }
    Ok(provider)
}

pub(crate) async fn load_metadata(app: &AppHandle) -> Result<Option<ProviderSettings>, String> {
    let legacy = OsLegacyKeychain::for_app(app);
    storage::blocking(app.clone(), move |storage| {
        storage.assistant_provider_settings(&legacy)
    })
    .await
}

#[tauri::command]
pub(crate) async fn get_assistant_provider(
    app: AppHandle,
) -> Result<Option<ProviderSettings>, String> {
    load_metadata(&app).await
}

#[tauri::command]
pub(crate) async fn save_assistant_provider(
    app: AppHandle,
    kind: ProviderKind,
    model: String,
    api_key: Zeroizing<String>,
) -> Result<ProviderSettings, String> {
    let (model, api_key) = validate_fields(&model, &api_key).map_err(str::to_owned)?;
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.save_assistant_provider(kind, model, api_key, &legacy)
    })
    .await
}

#[tauri::command]
pub(crate) async fn clear_assistant_provider(app: AppHandle) -> Result<(), String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.clear_assistant_provider(&legacy)
    })
    .await
}
