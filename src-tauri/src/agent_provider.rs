use serde::{Deserialize, Serialize};

const SERVICE: &str = "club.geekfun.anyterm";
const ACCOUNT: &str = "terminal-assistant-provider";

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProviderKind {
    Openai,
    Anthropic,
    Deepseek,
    Ollama,
}

impl ProviderKind {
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
    pub api_key: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderSettings {
    kind: ProviderKind,
    model: String,
    endpoint: &'static str,
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, ACCOUNT).map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE".into())
}

fn read(entry: &keyring::Entry) -> Result<Option<Provider>, String> {
    match entry.get_password() {
        Ok(value) => serde_json::from_str(&value)
            .map(Some)
            .map_err(|_| "ASSISTANT_PROVIDER_INVALID".into()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("ASSISTANT_KEYCHAIN_UNAVAILABLE".into()),
    }
}

pub(crate) async fn load() -> Result<Option<Provider>, String> {
    tokio::task::spawn_blocking(|| read(&entry()?))
        .await
        .map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")?
}

#[tauri::command]
pub(crate) async fn get_assistant_provider() -> Result<Option<ProviderSettings>, String> {
    Ok(load().await?.map(|provider| ProviderSettings {
        kind: provider.kind,
        model: provider.model,
        endpoint: provider.kind.endpoint(),
    }))
}

#[tauri::command]
pub(crate) async fn save_assistant_provider(
    kind: ProviderKind,
    model: String,
    api_key: String,
) -> Result<ProviderSettings, String> {
    let model = model.trim().to_owned();
    if model.is_empty()
        || model.len() > 200
        || model.chars().any(char::is_control)
        || api_key.len() > 1500
    {
        return Err("ASSISTANT_PROVIDER_INVALID".into());
    }
    tokio::task::spawn_blocking(move || {
        let entry = entry()?;
        let api_key = if kind == ProviderKind::Ollama {
            String::new()
        } else if api_key.trim().is_empty() {
            read(&entry)?
                .filter(|provider| provider.kind == kind)
                .map(|provider| provider.api_key)
                .ok_or("ASSISTANT_KEY_REQUIRED")?
        } else {
            api_key.trim().to_owned()
        };

        let config = Provider {
            kind,
            model,
            api_key,
        };
        let encoded = serde_json::to_string(&config).map_err(|_| "ASSISTANT_PROVIDER_INVALID")?;
        entry
            .set_password(&encoded)
            .map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")?;
        Ok(ProviderSettings {
            kind,
            model: config.model,
            endpoint: kind.endpoint(),
        })
    })
    .await
    .map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")?
}

#[tauri::command]
pub(crate) async fn clear_assistant_provider() -> Result<(), String> {
    tokio::task::spawn_blocking(|| match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("ASSISTANT_KEYCHAIN_UNAVAILABLE".into()),
    })
    .await
    .map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")?
}
