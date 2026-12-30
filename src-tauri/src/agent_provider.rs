use crate::{
    secrets,
    storage::{
        self,
        assistant_data::{
            AssistantConfig, AssistantProviderProfile, ResolvedProviderRuntime,
            SaveAssistantProviderInput, UpdateAssistantModelInput,
        },
    },
};
use data_studio_agent::{
    harness::{
        list_llm_models_from_settings, probe_llm_model, validate_llm_settings,
        ConnectionTestResult, ModelProbeResult,
    },
    reasoning::{resolve_reasoning_capability, ReasoningCapability},
};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use zeroize::Zeroizing;

#[cfg(not(target_env = "ohos"))]
const LEGACY_ACCOUNT: &str = "terminal-assistant-provider";

pub(crate) struct PresetDefaults {
    pub display_name: &'static str,
    pub api_compatibility: &'static str,
    pub api_style: &'static str,
    pub auth_style: &'static str,
    pub default_base_url: &'static str,
    pub requires_api_key: bool,
}

pub(crate) fn preset_defaults(kind: &str) -> PresetDefaults {
    match kind.trim().to_ascii_lowercase().as_str() {
        "openai" => PresetDefaults {
            display_name: "OpenAI",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.openai.com/v1",
            requires_api_key: true,
        },
        "anthropic" => PresetDefaults {
            display_name: "Anthropic",
            api_compatibility: "anthropic",
            api_style: "anthropic-messages",
            auth_style: "api-key",
            default_base_url: "https://api.anthropic.com/v1",
            requires_api_key: true,
        },
        "gemini" => PresetDefaults {
            display_name: "Google Gemini",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
            requires_api_key: true,
        },
        "deepseek" => PresetDefaults {
            display_name: "DeepSeek",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.deepseek.com/v1",
            requires_api_key: true,
        },
        "kimi" => PresetDefaults {
            display_name: "Kimi",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.moonshot.cn/v1",
            requires_api_key: true,
        },
        "qwen" => PresetDefaults {
            display_name: "Qwen",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
            requires_api_key: true,
        },
        "zhipu" => PresetDefaults {
            display_name: "Zhipu",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://open.bigmodel.cn/api/paas/v4",
            requires_api_key: true,
        },
        "minimax" => PresetDefaults {
            display_name: "MiniMax",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.minimax.chat/v1",
            requires_api_key: true,
        },
        "openrouter" => PresetDefaults {
            display_name: "OpenRouter",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://openrouter.ai/api/v1",
            requires_api_key: true,
        },
        "grok" => PresetDefaults {
            display_name: "Grok",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.x.ai/v1",
            requires_api_key: true,
        },
        "mistral" => PresetDefaults {
            display_name: "Mistral",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "https://api.mistral.ai/v1",
            requires_api_key: true,
        },
        "azure-openai" => PresetDefaults {
            display_name: "Azure OpenAI",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "api-key",
            default_base_url: "",
            requires_api_key: true,
        },
        "ollama" => PresetDefaults {
            display_name: "Ollama",
            api_compatibility: "local",
            api_style: "completions",
            auth_style: "none",
            default_base_url: "http://127.0.0.1:11434/v1",
            requires_api_key: false,
        },
        "lm-studio" => PresetDefaults {
            display_name: "LM Studio",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "none",
            default_base_url: "http://127.0.0.1:1234/v1",
            requires_api_key: false,
        },
        "custom-anthropic" => PresetDefaults {
            display_name: "Custom Anthropic-Compatible",
            api_compatibility: "anthropic",
            api_style: "anthropic-messages",
            auth_style: "api-key",
            default_base_url: "",
            requires_api_key: false,
        },
        _ => PresetDefaults {
            display_name: "Custom OpenAI-Compatible",
            api_compatibility: "openai-compatible",
            api_style: "completions",
            auth_style: "bearer",
            default_base_url: "",
            requires_api_key: false,
        },
    }
}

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

    #[cfg(test)]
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

pub(crate) struct OsLegacyKeychain(#[cfg(not(target_env = "ohos"))] String);

impl OsLegacyKeychain {
    pub(crate) fn for_app(app: &AppHandle) -> Self {
        #[cfg(target_env = "ohos")]
        let _ = app;
        Self(
            #[cfg(not(target_env = "ohos"))]
            app.config().identifier.clone(),
        )
    }

    #[cfg(not(target_env = "ohos"))]
    fn entry(&self) -> Result<keyring::Entry, &'static str> {
        keyring::Entry::new(&self.0, LEGACY_ACCOUNT).map_err(|_| "ASSISTANT_KEYCHAIN_UNAVAILABLE")
    }
}

// HarmonyOS has no pre-vault AnyTerm installation to migrate.
#[cfg(target_env = "ohos")]
impl LegacyKeychain for OsLegacyKeychain {
    fn get(&self) -> Result<Option<Provider>, &'static str> {
        Ok(None)
    }
    fn remove(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

#[cfg(not(target_env = "ohos"))]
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

pub(crate) async fn load_runtime(
    app: &AppHandle,
    provider_id: Option<String>,
    model_override: Option<String>,
    reasoning_override: Option<String>,
) -> Result<Option<ResolvedProviderRuntime>, String> {
    let legacy = OsLegacyKeychain::for_app(app);
    let ((runtime, needs_vault), status) =
        storage::blocking_with_status(app.clone(), move |storage| {
            let needs_vault = storage.active_provider_requires_vault()?;
            let runtime = storage.resolve_assistant_runtime(
                provider_id.as_deref(),
                model_override.as_deref(),
                reasoning_override.as_deref(),
                &legacy,
            )?;
            Ok((runtime, needs_vault))
        })
        .await?;
    if status.locked && runtime.is_some() && needs_vault {
        return Err(secrets::LOCKED.into());
    }
    Ok(runtime)
}

pub(crate) async fn load_runtime_metadata(
    app: &AppHandle,
    provider_id: Option<String>,
    model_override: Option<String>,
) -> Result<Option<ResolvedProviderRuntime>, String> {
    let legacy = OsLegacyKeychain::for_app(app);
    storage::blocking(app.clone(), move |storage| {
        storage.resolve_assistant_runtime_metadata(
            provider_id.as_deref(),
            model_override.as_deref(),
            &legacy,
        )
    })
    .await
}

pub(crate) async fn load_config(app: &AppHandle) -> Result<AssistantConfig, String> {
    storage::blocking(app.clone(), |storage| storage.get_assistant_config()).await
}

// ---------------------------------------------------------------------------
// Legacy v1 Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub(crate) async fn get_assistant_provider(
    app: AppHandle,
) -> Result<Option<ProviderSettings>, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.assistant_provider_settings(&legacy)
    })
    .await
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

// ---------------------------------------------------------------------------
// v2 Commercial & Enterprise Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub(crate) async fn list_assistant_providers(
    app: AppHandle,
) -> Result<Vec<AssistantProviderProfile>, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.list_assistant_providers(&legacy)
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_assistant_provider_profile(
    app: AppHandle,
    input: SaveAssistantProviderInput,
) -> Result<AssistantProviderProfile, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.save_assistant_provider_profile(input, &legacy)
    })
    .await
}

#[tauri::command]
pub(crate) async fn delete_assistant_provider_profile(
    app: AppHandle,
    id: String,
) -> Result<(), String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    storage::blocking(app, move |storage| {
        storage.delete_assistant_provider_profile(&id, &legacy)
    })
    .await
}

#[tauri::command]
pub(crate) async fn set_active_assistant_provider(
    app: AppHandle,
    provider_id: String,
    model: Option<String>,
) -> Result<AssistantProviderProfile, String> {
    storage::blocking(app, move |storage| {
        storage.set_active_assistant_provider(&provider_id, model)
    })
    .await
}

#[tauri::command]
pub(crate) async fn toggle_assistant_provider_enabled(
    app: AppHandle,
    provider_id: String,
    enabled: bool,
) -> Result<AssistantProviderProfile, String> {
    storage::blocking(app, move |storage| {
        storage.toggle_assistant_provider_enabled(&provider_id, enabled)
    })
    .await
}

#[tauri::command]
pub(crate) async fn test_assistant_provider(
    app: AppHandle,
    input: SaveAssistantProviderInput,
) -> Result<ConnectionTestResult, String> {
    let settings = storage::blocking(app, move |storage| {
        storage.build_test_settings_from_draft(input)
    })
    .await?;
    Ok(validate_llm_settings(&settings).await)
}

#[tauri::command]
pub(crate) async fn sync_assistant_provider_models(
    app: AppHandle,
    provider_id: String,
) -> Result<AssistantProviderProfile, String> {
    let runtime = load_runtime(&app, Some(provider_id.clone()), None, None)
        .await?
        .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
    let settings = runtime.to_agent_settings_json();
    let models = list_llm_models_from_settings(&settings).await?;
    storage::blocking(app, move |storage| {
        storage.replace_synced_models(&provider_id, models)
    })
    .await
}

#[tauri::command]
pub(crate) async fn add_assistant_model(
    app: AppHandle,
    provider_id: String,
    name: String,
    display_name: Option<String>,
) -> Result<AssistantProviderProfile, String> {
    storage::blocking(app, move |storage| {
        storage.add_assistant_model(&provider_id, name, display_name)
    })
    .await
}

#[tauri::command]
pub(crate) async fn delete_assistant_model(
    app: AppHandle,
    provider_id: String,
    name: String,
) -> Result<AssistantProviderProfile, String> {
    storage::blocking(app, move |storage| {
        storage.delete_assistant_model(&provider_id, &name)
    })
    .await
}

#[tauri::command]
pub(crate) async fn update_assistant_model(
    app: AppHandle,
    input: UpdateAssistantModelInput,
) -> Result<AssistantProviderProfile, String> {
    storage::blocking(app, move |storage| storage.update_assistant_model(input)).await
}

#[tauri::command]
pub(crate) async fn probe_assistant_model(
    app: AppHandle,
    provider_id: String,
    model: String,
    timeout_ms: Option<u64>,
) -> Result<ModelProbeResult, String> {
    let runtime = load_runtime(&app, Some(provider_id.clone()), Some(model.clone()), None)
        .await?
        .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
    let settings = runtime.to_agent_settings_json();
    let probe = probe_llm_model(&settings, &model, timeout_ms.unwrap_or(10_000)).await;
    let status = probe.status.clone();
    let latency = probe.latency_ms;
    let err = probe.error.clone();
    let pid = provider_id.clone();
    let m = model.clone();
    let _ = storage::blocking(app, move |storage| {
        storage.save_model_probe_result(&pid, &m, &status, latency, err.as_deref())
    })
    .await;
    Ok(probe)
}

#[tauri::command]
pub(crate) async fn get_assistant_config(app: AppHandle) -> Result<AssistantConfig, String> {
    load_config(&app).await
}

#[tauri::command]
pub(crate) async fn save_assistant_config(
    app: AppHandle,
    config: AssistantConfig,
) -> Result<AssistantConfig, String> {
    let saved = storage::blocking(app.clone(), move |storage| {
        storage.save_assistant_config(config)
    })
    .await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(saved)
}

#[tauri::command]
pub(crate) fn resolve_model_reasoning_capability(
    provider: String,
    model: String,
    supports_reasoning: Option<bool>,
) -> ReasoningCapability {
    resolve_reasoning_capability(&provider, &model, supports_reasoning)
}
