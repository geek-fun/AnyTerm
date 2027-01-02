#[cfg(test)]
use crate::agent_provider::Provider;
use crate::{
    agent_provider::{
        preset_defaults, validate_fields, LegacyKeychain, ProviderKind, ProviderSettings,
    },
    secrets::{self, Mode, SecretInput, SecretKind, SecretRef},
    storage::{Result, Storage, DB_ERROR},
    terminal_context::AiPermissionPolicy,
};
use data_studio_agent::reasoning::{resolve_reasoning_capability, ReasoningEffort};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub(crate) const SCHEMA: &str = "
CREATE TABLE assistant_providers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    api_compatibility TEXT NOT NULL DEFAULT 'openai-compatible',
    api_style TEXT NOT NULL DEFAULT 'completions',
    auth_style TEXT NOT NULL DEFAULT 'bearer',
    base_url TEXT NOT NULL,
    models_url TEXT,
    proxy_mode TEXT NOT NULL DEFAULT 'system' CHECK (proxy_mode IN ('none', 'system', 'manual')),
    proxy_url TEXT,
    proxy_username TEXT,
    skip_tls_verify INTEGER NOT NULL DEFAULT 0,
    context_window_override INTEGER,
    max_output_tokens INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1,
    is_default INTEGER NOT NULL DEFAULT 0,
    selected_model TEXT NOT NULL DEFAULT '',
    secret_id TEXT,
    secret_created_at INTEGER,
    proxy_secret_id TEXT,
    proxy_secret_created_at INTEGER,
    headers_secret_id TEXT,
    headers_secret_created_at INTEGER,
    header_names TEXT NOT NULL DEFAULT '[]',
    models_refreshed_at INTEGER,
    legacy_cleanup_pending INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK ((secret_id IS NULL) = (secret_created_at IS NULL)),
    CHECK ((proxy_secret_id IS NULL) = (proxy_secret_created_at IS NULL)),
    CHECK ((headers_secret_id IS NULL) = (headers_secret_created_at IS NULL))
);
CREATE TABLE assistant_models (
    provider_id TEXT NOT NULL REFERENCES assistant_providers(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    display_name TEXT,
    enabled INTEGER NOT NULL DEFAULT 1,
    manual INTEGER NOT NULL DEFAULT 0,
    supports_reasoning INTEGER,
    reasoning_effort TEXT NOT NULL DEFAULT 'auto'
        CHECK (reasoning_effort IN ('auto', 'off', 'low', 'medium', 'high', 'max')),
    context_window_override INTEGER,
    max_output_tokens INTEGER,
    last_probe_status TEXT,
    last_probe_latency_ms INTEGER,
    last_probe_error TEXT,
    last_probed_at INTEGER,
    PRIMARY KEY (provider_id, name)
);
CREATE TABLE assistant_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    auto_compact INTEGER NOT NULL DEFAULT 1,
    max_iterations INTEGER NOT NULL DEFAULT 8,
    wall_clock_budget_min INTEGER NOT NULL DEFAULT 5,
    token_budget INTEGER NOT NULL DEFAULT 120000,
    context_lines INTEGER NOT NULL DEFAULT 60,
    redact_secrets INTEGER NOT NULL DEFAULT 1,
    archive_retention_days INTEGER NOT NULL DEFAULT 30,
    permission_defaults_json TEXT NOT NULL DEFAULT '{}',
    system_prompt TEXT NOT NULL DEFAULT ''
);";

pub(crate) fn migrate_v8(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    let has_col = |col: &str| -> Result<bool> {
        tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('hosts') WHERE name = ?1)",
            [col],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)
    };
    if !has_col("ai_prompt")? {
        tx.execute("ALTER TABLE hosts ADD COLUMN ai_prompt TEXT", [])
            .map_err(|_| DB_ERROR)?;
    }
    if !has_col("ai_permissions")? {
        tx.execute("ALTER TABLE hosts ADD COLUMN ai_permissions TEXT", [])
            .map_err(|_| DB_ERROR)?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS assistant_providers (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL,
            api_compatibility TEXT NOT NULL DEFAULT 'openai-compatible',
            api_style TEXT NOT NULL DEFAULT 'completions',
            auth_style TEXT NOT NULL DEFAULT 'bearer',
            base_url TEXT NOT NULL,
            models_url TEXT,
            proxy_mode TEXT NOT NULL DEFAULT 'system' CHECK (proxy_mode IN ('none', 'system', 'manual')),
            proxy_url TEXT,
            proxy_username TEXT,
            skip_tls_verify INTEGER NOT NULL DEFAULT 0,
            context_window_override INTEGER,
            max_output_tokens INTEGER,
            enabled INTEGER NOT NULL DEFAULT 1,
            is_default INTEGER NOT NULL DEFAULT 0,
            selected_model TEXT NOT NULL DEFAULT '',
            secret_id TEXT,
            secret_created_at INTEGER,
            proxy_secret_id TEXT,
            proxy_secret_created_at INTEGER,
            headers_secret_id TEXT,
            headers_secret_created_at INTEGER,
            header_names TEXT NOT NULL DEFAULT '[]',
            models_refreshed_at INTEGER,
            legacy_cleanup_pending INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL DEFAULT (unixepoch()),
            updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
            CHECK ((secret_id IS NULL) = (secret_created_at IS NULL)),
            CHECK ((proxy_secret_id IS NULL) = (proxy_secret_created_at IS NULL)),
            CHECK ((headers_secret_id IS NULL) = (headers_secret_created_at IS NULL))
        );
        CREATE TABLE IF NOT EXISTS assistant_models (
            provider_id TEXT NOT NULL REFERENCES assistant_providers(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            display_name TEXT,
            enabled INTEGER NOT NULL DEFAULT 1,
            manual INTEGER NOT NULL DEFAULT 0,
            supports_reasoning INTEGER,
            reasoning_effort TEXT NOT NULL DEFAULT 'auto'
                CHECK (reasoning_effort IN ('auto', 'off', 'low', 'medium', 'high', 'max')),
            context_window_override INTEGER,
            max_output_tokens INTEGER,
            last_probe_status TEXT,
            last_probe_latency_ms INTEGER,
            last_probe_error TEXT,
            last_probed_at INTEGER,
            PRIMARY KEY (provider_id, name)
        );
        CREATE TABLE IF NOT EXISTS assistant_settings (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            auto_compact INTEGER NOT NULL DEFAULT 1,
            max_iterations INTEGER NOT NULL DEFAULT 8,
            wall_clock_budget_min INTEGER NOT NULL DEFAULT 5,
            token_budget INTEGER NOT NULL DEFAULT 120000,
            context_lines INTEGER NOT NULL DEFAULT 60,
            redact_secrets INTEGER NOT NULL DEFAULT 1,
            archive_retention_days INTEGER NOT NULL DEFAULT 30,
            permission_defaults_json TEXT NOT NULL DEFAULT '{}',
            system_prompt TEXT NOT NULL DEFAULT ''
        );",
    )
    .map_err(|_| DB_ERROR)?;

    let has_legacy: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'assistant_provider')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    if has_legacy {
        tx.execute_batch(
            "INSERT OR IGNORE INTO assistant_providers (
                id, name, kind, api_compatibility, api_style, auth_style, base_url,
                proxy_mode, enabled, is_default, selected_model,
                secret_id, secret_created_at, legacy_cleanup_pending
            )
            SELECT
                'default',
                CASE kind
                    WHEN 'openai' THEN 'OpenAI'
                    WHEN 'anthropic' THEN 'Anthropic'
                    WHEN 'deepseek' THEN 'DeepSeek'
                    WHEN 'ollama' THEN 'Ollama'
                    ELSE kind
                END,
                kind,
                CASE kind
                    WHEN 'anthropic' THEN 'anthropic'
                    WHEN 'ollama' THEN 'local'
                    ELSE 'openai-compatible'
                END,
                CASE kind
                    WHEN 'anthropic' THEN 'anthropic-messages'
                    ELSE 'completions'
                END,
                CASE kind
                    WHEN 'anthropic' THEN 'api-key'
                    WHEN 'ollama' THEN 'none'
                    ELSE 'bearer'
                END,
                CASE kind
                    WHEN 'openai' THEN 'https://api.openai.com/v1'
                    WHEN 'anthropic' THEN 'https://api.anthropic.com/v1'
                    WHEN 'deepseek' THEN 'https://api.deepseek.com/v1'
                    WHEN 'ollama' THEN 'http://127.0.0.1:11434/v1'
                    ELSE 'https://api.openai.com/v1'
                END,
                'system',
                1,
                1,
                model,
                secret_id,
                secret_created_at,
                legacy_cleanup_pending
            FROM assistant_provider;
            INSERT OR IGNORE INTO assistant_models (provider_id, name, enabled, manual, reasoning_effort)
            SELECT 'default', model, 1, 1, 'auto' FROM assistant_provider WHERE trim(model) != '';
            DROP TABLE assistant_provider;",
        )
        .map_err(|_| DB_ERROR)?;
    }
    Ok(())
}

const RESERVED_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "proxy-authorization",
    "te",
    "trailer",
    "upgrade",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantModelEntry {
    pub provider_id: String,
    pub name: String,
    pub display_name: Option<String>,
    pub enabled: bool,
    pub manual: bool,
    pub supports_reasoning: Option<bool>,
    pub reasoning_effort: String,
    pub reasoning_stops: Vec<String>,
    pub context_window_override: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub last_probe_status: Option<String>,
    pub last_probe_latency_ms: Option<u64>,
    pub last_probe_error: Option<String>,
    pub last_probed_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantProviderProfile {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub api_compatibility: String,
    pub api_style: String,
    pub auth_style: String,
    pub base_url: String,
    pub models_url: Option<String>,
    pub proxy_mode: String,
    pub proxy_url: Option<String>,
    pub proxy_username: Option<String>,
    pub has_proxy_password: bool,
    pub skip_tls_verify: bool,
    pub context_window_override: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub enabled: bool,
    pub is_default: bool,
    pub selected_model: String,
    pub has_key: bool,
    pub header_names: Vec<String>,
    pub models_refreshed_at: Option<i64>,
    pub legacy_keychain_cleanup_pending: bool,
    pub models: Vec<AssistantModelEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SaveAssistantProviderInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub api_compatibility: Option<String>,
    pub api_style: Option<String>,
    pub auth_style: Option<String>,
    pub base_url: Option<String>,
    pub models_url: Option<String>,
    pub proxy_mode: Option<String>,
    pub proxy_url: Option<String>,
    pub proxy_username: Option<String>,
    pub proxy_password: Option<Zeroizing<String>>,
    #[serde(default)]
    pub clear_proxy_password: bool,
    #[serde(default)]
    pub skip_tls_verify: bool,
    pub context_window_override: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub enabled: Option<bool>,
    pub is_default: Option<bool>,
    pub selected_model: Option<String>,
    pub api_key: Option<Zeroizing<String>>,
    #[serde(default)]
    pub clear_api_key: bool,
    /// When `Some`, replaces stored custom headers (empty map clears them).
    /// When `None` on edit, preserves existing vaulted custom headers.
    pub custom_headers: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateAssistantModelInput {
    pub provider_id: String,
    pub name: String,
    pub display_name: Option<String>,
    pub enabled: Option<bool>,
    /// Outer `Option` controls whether to update; inner `Option` is `None` (auto-detect) or `Some(bool)`.
    #[serde(default)]
    pub supports_reasoning: Option<Option<bool>>,
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub context_window_override: Option<Option<u32>>,
    #[serde(default)]
    pub max_output_tokens: Option<Option<u32>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantConfig {
    pub auto_compact: bool,
    pub max_iterations: u32,
    pub wall_clock_budget_min: u32,
    pub token_budget: u32,
    pub context_lines: u32,
    pub redact_secrets: bool,
    pub archive_retention_days: u32,
    pub permission_defaults: AiPermissionPolicy,
    pub system_prompt: String,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self {
            auto_compact: true,
            max_iterations: 8,
            wall_clock_budget_min: 5,
            token_budget: 120_000,
            context_lines: 60,
            redact_secrets: true,
            archive_retention_days: 30,
            permission_defaults: AiPermissionPolicy::default(),
            system_prompt: String::new(),
        }
    }
}

pub(crate) struct ResolvedProviderRuntime {
    pub profile: AssistantProviderProfile,
    pub model: String,
    pub reasoning_effort: String,
    pub supports_reasoning: Option<bool>,
    pub context_window_override: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub api_key: Zeroizing<String>,
    pub proxy_password: Option<Zeroizing<String>>,
    pub custom_headers: BTreeMap<String, String>,
}

impl ResolvedProviderRuntime {
    pub(crate) fn validate_chat_model(&self) -> Result<()> {
        if !self.profile.enabled {
            return Err("ASSISTANT_PROVIDER_REQUIRED");
        }
        let enabled = self
            .profile
            .models
            .iter()
            .any(|entry| entry.name == self.model && entry.enabled);
        // Older profiles can have a selected model before their first model sync.
        let legacy = self.profile.models.is_empty() && self.profile.selected_model == self.model;
        if self.model.trim().is_empty() || (!enabled && !legacy) {
            return Err("ASSISTANT_MODEL_REQUIRED");
        }
        Ok(())
    }

    pub(crate) fn to_agent_settings_json(&self) -> Value {
        let mut settings = json!({
            "provider": self.profile.kind,
            "apiCompatibility": self.profile.api_compatibility,
            "apiStyle": self.profile.api_style,
            "authStyle": self.profile.auth_style,
            "apiKey": self.api_key.as_str(),
            "baseUrl": self.profile.base_url,
            "model": self.model,
            "proxyMode": self.profile.proxy_mode,
            "skipTlsVerify": self.profile.skip_tls_verify,
            "reasoningEffort": self.reasoning_effort,
            "followProviderRedirects": false,
        });
        if let Some(ref url) = self.profile.models_url {
            settings["modelsUrl"] = Value::String(url.clone());
        }
        if let Some(ref proxy_url) = self.profile.proxy_url {
            settings["httpProxy"] = Value::String(proxy_url.clone());
        }
        if let Some(ref user) = self.profile.proxy_username {
            settings["proxyUsername"] = Value::String(user.clone());
        }
        if let Some(ref pass) = self.proxy_password {
            settings["proxyPassword"] = Value::String(pass.as_str().to_owned());
        }
        if let Some(ctx) = self.context_window_override {
            settings["contextWindowOverride"] = json!(ctx);
        }
        if let Some(max_out) = self.max_output_tokens {
            settings["maxOutputTokens"] = json!(max_out);
        }
        if let Some(sr) = self.supports_reasoning {
            settings["supportsReasoning"] = json!(sr);
        }
        if !self.custom_headers.is_empty() {
            settings["customHeaders"] = json!(self.custom_headers);
        }
        settings
    }
}

pub(super) struct StoredProviderRow {
    id: String,
    name: String,
    kind: String,
    api_compatibility: String,
    api_style: String,
    auth_style: String,
    base_url: String,
    models_url: Option<String>,
    proxy_mode: String,
    proxy_url: Option<String>,
    proxy_username: Option<String>,
    skip_tls_verify: bool,
    context_window_override: Option<u32>,
    max_output_tokens: Option<u32>,
    enabled: bool,
    is_default: bool,
    selected_model: String,
    pub(super) secret_ref: Option<SecretRef>,
    proxy_secret_ref: Option<SecretRef>,
    headers_secret_ref: Option<SecretRef>,
    header_names: Vec<String>,
    models_refreshed_at: Option<i64>,
    legacy_cleanup_pending: bool,
}

impl StoredProviderRow {
    fn requires_vault_for_runtime(&self) -> bool {
        self.secret_ref.is_some()
            || self.proxy_secret_ref.is_some()
            || self.headers_secret_ref.is_some()
            || preset_defaults(&self.kind).requires_api_key
    }

    fn into_profile(self, models: Vec<AssistantModelEntry>) -> AssistantProviderProfile {
        AssistantProviderProfile {
            id: self.id,
            name: self.name,
            kind: self.kind,
            api_compatibility: self.api_compatibility,
            api_style: self.api_style,
            auth_style: self.auth_style,
            base_url: self.base_url,
            models_url: self.models_url,
            proxy_mode: self.proxy_mode,
            proxy_url: self.proxy_url,
            proxy_username: self.proxy_username,
            has_proxy_password: self.proxy_secret_ref.is_some(),
            skip_tls_verify: self.skip_tls_verify,
            context_window_override: self.context_window_override,
            max_output_tokens: self.max_output_tokens,
            enabled: self.enabled,
            is_default: self.is_default,
            selected_model: self.selected_model,
            has_key: self.secret_ref.is_some(),
            header_names: self.header_names,
            models_refreshed_at: self.models_refreshed_at,
            legacy_keychain_cleanup_pending: self.legacy_cleanup_pending,
            models,
        }
    }

    fn into_legacy_settings(self) -> Option<ProviderSettings> {
        let kind = ProviderKind::from_str(&self.kind)?;
        Some(ProviderSettings {
            kind,
            model: self.selected_model,
            endpoint: kind.endpoint(),
            has_key: self.secret_ref.is_some(),
            legacy_keychain_cleanup_pending: self.legacy_cleanup_pending,
        })
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn parse_secret_ref(
    id: Option<String>,
    created_at: Option<i64>,
    kind: SecretKind,
) -> rusqlite::Result<Option<SecretRef>> {
    match (id, created_at) {
        (Some(raw), Some(ts)) => Ok(Some(SecretRef {
            id: Uuid::parse_str(&raw).map_err(|_| rusqlite::Error::InvalidQuery)?,
            kind,
            created_at: ts,
        })),
        (None, None) => Ok(None),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

fn read_provider_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredProviderRow> {
    let header_names_raw: String = row.get(23)?;
    let header_names: Vec<String> = serde_json::from_str(&header_names_raw).unwrap_or_default();
    Ok(StoredProviderRow {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: row.get(2)?,
        api_compatibility: row.get(3)?,
        api_style: row.get(4)?,
        auth_style: row.get(5)?,
        base_url: row.get(6)?,
        models_url: row.get(7)?,
        proxy_mode: row.get(8)?,
        proxy_url: row.get(9)?,
        proxy_username: row.get(10)?,
        skip_tls_verify: row.get(11)?,
        context_window_override: row.get(12)?,
        max_output_tokens: row.get(13)?,
        enabled: row.get(14)?,
        is_default: row.get(15)?,
        selected_model: row.get(16)?,
        secret_ref: parse_secret_ref(row.get(17)?, row.get(18)?, SecretKind::ApiKey)?,
        proxy_secret_ref: parse_secret_ref(row.get(19)?, row.get(20)?, SecretKind::ProxyPassword)?,
        headers_secret_ref: parse_secret_ref(
            row.get(21)?,
            row.get(22)?,
            SecretKind::CustomHeaders,
        )?,
        header_names,
        models_refreshed_at: row.get(24)?,
        legacy_cleanup_pending: row.get(25)?,
    })
}

const PROVIDER_COLUMNS: &str = "id, name, kind, api_compatibility, api_style, auth_style, base_url,
    models_url, proxy_mode, proxy_url, proxy_username, skip_tls_verify, context_window_override,
    max_output_tokens, enabled, is_default, selected_model, secret_id, secret_created_at,
    proxy_secret_id, proxy_secret_created_at, headers_secret_id, headers_secret_created_at,
    header_names, models_refreshed_at, legacy_cleanup_pending";

fn validate_effort(raw: &str) -> Result<String> {
    let effort = ReasoningEffort::from_str_lossy(raw);
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" | "off" | "low" | "medium" | "high" | "max" => Ok(effort.as_str().to_owned()),
        _ => Err("ASSISTANT_PROVIDER_INVALID"),
    }
}

fn validate_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2000 || trimmed.chars().any(char::is_control) {
        return Err("ASSISTANT_PROVIDER_INVALID");
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "ASSISTANT_PROVIDER_INVALID")?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.has_host() {
        return Err("ASSISTANT_PROVIDER_INVALID");
    }
    Ok(trimmed.to_owned())
}

/// Strip embedded credentials from a proxy URL so passwords never touch SQLite.
fn sanitize_proxy_input(
    proxy_mode: &str,
    raw_proxy_url: Option<&str>,
    raw_username: Option<&str>,
    raw_password: Option<Zeroizing<String>>,
) -> Result<(Option<String>, Option<String>, Option<Zeroizing<String>>)> {
    let trimmed_url = raw_proxy_url.map(str::trim).filter(|s| !s.is_empty());
    let mut username = raw_username
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let mut password = raw_password.filter(|p| !p.is_empty());

    let Some(raw) = trimmed_url else {
        if proxy_mode == "manual" {
            return Err("ASSISTANT_PROXY_INVALID");
        }
        return Ok((None, username, password));
    };

    if raw.len() > 2000 || raw.chars().any(char::is_control) {
        return Err("ASSISTANT_PROXY_INVALID");
    }
    let mut parsed = url::Url::parse(raw).map_err(|_| "ASSISTANT_PROXY_INVALID")?;
    if !matches!(
        parsed.scheme(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) || !parsed.has_host()
    {
        return Err("ASSISTANT_PROXY_INVALID");
    }

    if username.is_none() && !parsed.username().is_empty() {
        username = Some(parsed.username().to_owned());
    }
    if password.is_none() {
        if let Some(embedded) = parsed.password() {
            if !embedded.is_empty() {
                password = Some(Zeroizing::new(embedded.to_owned()));
            }
        }
    }
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    Ok((Some(parsed.to_string()), username, password))
}

fn validate_custom_headers(
    headers: BTreeMap<String, String>,
) -> Result<(BTreeMap<String, String>, Vec<String>)> {
    if headers.len() > 32 {
        return Err("ASSISTANT_PROVIDER_INVALID");
    }
    let mut clean = BTreeMap::new();
    for (raw_name, raw_val) in headers {
        let name = raw_name.trim().to_owned();
        if name.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if RESERVED_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if name.len() > 128
            || raw_val.len() > 4096
            || name
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == ':')
            || raw_val.chars().any(char::is_control)
        {
            return Err("ASSISTANT_PROVIDER_INVALID");
        }
        clean.insert(name, raw_val);
    }
    let names = clean.keys().cloned().collect();
    Ok((clean, names))
}

fn validate_model_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 200 || trimmed.chars().any(char::is_control) {
        return Err("ASSISTANT_MODEL_INVALID");
    }
    Ok(trimmed.to_owned())
}

#[cfg_attr(not(test), allow(dead_code))]
enum LegacyMigration {
    Migrated(StoredProviderRow, Zeroizing<String>),
    Deferred(ProviderSettings),
}

impl Storage {
    fn read_provider_rows(&self) -> Result<Vec<StoredProviderRow>> {
        let mut stmt = self
            .db
            .prepare(&format!(
                "SELECT {PROVIDER_COLUMNS} FROM assistant_providers
                 ORDER BY is_default DESC, created_at ASC, name ASC"
            ))
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], read_provider_row)
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    fn read_provider_by_id(&self, id: &str) -> Result<Option<StoredProviderRow>> {
        self.db
            .query_row(
                &format!("SELECT {PROVIDER_COLUMNS} FROM assistant_providers WHERE id = ?1"),
                [id],
                read_provider_row,
            )
            .optional()
            .map_err(|_| DB_ERROR)
    }

    pub(super) fn read_default_provider_row(&self) -> Result<Option<StoredProviderRow>> {
        self.db
            .query_row(
                &format!(
                    "SELECT {PROVIDER_COLUMNS} FROM assistant_providers
                     ORDER BY is_default DESC, enabled DESC, created_at ASC LIMIT 1"
                ),
                [],
                read_provider_row,
            )
            .optional()
            .map_err(|_| DB_ERROR)
    }

    // Match the chat picker without retargeting legacy configuration and deletion operations.
    fn runtime_default_provider(&self) -> Result<Option<StoredProviderRow>> {
        let rows = self.read_provider_rows()?;
        if rows.is_empty() {
            return Ok(None);
        }
        rows.into_iter()
            .find(|row| row.enabled)
            .map(Some)
            .ok_or("ASSISTANT_PROVIDER_REQUIRED")
    }

    fn read_models_for_provider(
        &self,
        provider_id: &str,
        provider_kind: &str,
    ) -> Result<Vec<AssistantModelEntry>> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT provider_id, name, display_name, enabled, manual, supports_reasoning,
                        reasoning_effort, context_window_override, max_output_tokens,
                        last_probe_status, last_probe_latency_ms, last_probe_error, last_probed_at
                 FROM assistant_models
                 WHERE provider_id = ?1
                 ORDER BY enabled DESC, manual DESC, name ASC",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([provider_id], |row| {
                let name: String = row.get(1)?;
                let supports_reasoning: Option<bool> = row.get(5)?;
                let cap = resolve_reasoning_capability(provider_kind, &name, supports_reasoning);
                let reasoning_stops = cap
                    .stops
                    .into_iter()
                    .map(|s| s.as_str().to_owned())
                    .collect();
                Ok(AssistantModelEntry {
                    provider_id: row.get(0)?,
                    name,
                    display_name: row.get(2)?,
                    enabled: row.get(3)?,
                    manual: row.get(4)?,
                    supports_reasoning,
                    reasoning_effort: row.get(6)?,
                    reasoning_stops,
                    context_window_override: row.get(7)?,
                    max_output_tokens: row.get(8)?,
                    last_probe_status: row.get(9)?,
                    last_probe_latency_ms: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
                    last_probe_error: row.get(11)?,
                    last_probed_at: row.get(12)?,
                })
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    fn hydrate_profile(&self, row: StoredProviderRow) -> Result<AssistantProviderProfile> {
        let models = self.read_models_for_provider(&row.id, &row.kind)?;
        Ok(row.into_profile(models))
    }

    fn upsert_provider_row(&self, row: &StoredProviderRow) -> Result<()> {
        let header_names = serde_json::to_string(&row.header_names).map_err(|_| DB_ERROR)?;
        let now = now_unix();
        self.db
            .execute(
                "INSERT INTO assistant_providers (
                    id, name, kind, api_compatibility, api_style, auth_style, base_url, models_url,
                    proxy_mode, proxy_url, proxy_username, skip_tls_verify,
                    context_window_override, max_output_tokens, enabled, is_default, selected_model,
                    secret_id, secret_created_at, proxy_secret_id, proxy_secret_created_at,
                    headers_secret_id, headers_secret_created_at, header_names,
                    models_refreshed_at, legacy_cleanup_pending, created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17,
                    ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24,
                    ?25, ?26, ?27, ?27
                 )
                 ON CONFLICT (id) DO UPDATE SET
                    name = excluded.name,
                    kind = excluded.kind,
                    api_compatibility = excluded.api_compatibility,
                    api_style = excluded.api_style,
                    auth_style = excluded.auth_style,
                    base_url = excluded.base_url,
                    models_url = excluded.models_url,
                    proxy_mode = excluded.proxy_mode,
                    proxy_url = excluded.proxy_url,
                    proxy_username = excluded.proxy_username,
                    skip_tls_verify = excluded.skip_tls_verify,
                    context_window_override = excluded.context_window_override,
                    max_output_tokens = excluded.max_output_tokens,
                    enabled = excluded.enabled,
                    is_default = excluded.is_default,
                    selected_model = excluded.selected_model,
                    secret_id = excluded.secret_id,
                    secret_created_at = excluded.secret_created_at,
                    proxy_secret_id = excluded.proxy_secret_id,
                    proxy_secret_created_at = excluded.proxy_secret_created_at,
                    headers_secret_id = excluded.headers_secret_id,
                    headers_secret_created_at = excluded.headers_secret_created_at,
                    header_names = excluded.header_names,
                    models_refreshed_at = COALESCE(excluded.models_refreshed_at, assistant_providers.models_refreshed_at),
                    legacy_cleanup_pending = excluded.legacy_cleanup_pending,
                    updated_at = excluded.updated_at",
                params![
                    row.id,
                    row.name,
                    row.kind,
                    row.api_compatibility,
                    row.api_style,
                    row.auth_style,
                    row.base_url,
                    row.models_url,
                    row.proxy_mode,
                    row.proxy_url,
                    row.proxy_username,
                    row.skip_tls_verify,
                    row.context_window_override,
                    row.max_output_tokens,
                    row.enabled,
                    row.is_default,
                    row.selected_model,
                    row.secret_ref.as_ref().map(|r| r.id.to_string()),
                    row.secret_ref.as_ref().map(|r| r.created_at),
                    row.proxy_secret_ref.as_ref().map(|r| r.id.to_string()),
                    row.proxy_secret_ref.as_ref().map(|r| r.created_at),
                    row.headers_secret_ref.as_ref().map(|r| r.id.to_string()),
                    row.headers_secret_ref.as_ref().map(|r| r.created_at),
                    header_names,
                    row.models_refreshed_at,
                    row.legacy_cleanup_pending,
                    now,
                ],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(())
    }

    fn finish_legacy_cleanup(&mut self, legacy: &dyn LegacyKeychain) -> bool {
        if legacy.remove().is_err() {
            return true;
        }
        let updated = self
            .db
            .execute(
                "UPDATE assistant_providers SET legacy_cleanup_pending = 0 WHERE legacy_cleanup_pending != 0",
                [],
            )
            .is_ok();
        if updated {
            self.legacy_provider_absent = true;
        }
        !updated
    }

    pub(crate) fn retry_legacy_provider_cleanup(
        &mut self,
        legacy: &dyn LegacyKeychain,
    ) -> Result<()> {
        let pending: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM assistant_providers WHERE legacy_cleanup_pending != 0)",
                [],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if pending {
            legacy.remove()?;
            self.db
                .execute(
                    "UPDATE assistant_providers SET legacy_cleanup_pending = 0 WHERE legacy_cleanup_pending != 0",
                    [],
                )
                .map_err(|_| DB_ERROR)?;
            self.legacy_provider_absent = true;
        }
        Ok(())
    }

    fn try_migrate_legacy_provider(
        &mut self,
        legacy: &dyn LegacyKeychain,
        require_secret: bool,
    ) -> Result<Option<LegacyMigration>> {
        if self.legacy_provider_absent {
            return Ok(None);
        }
        let legacy_provider = match legacy.get() {
            Ok(Some(provider)) => provider,
            Ok(None) => {
                self.legacy_provider_absent = true;
                return Ok(None);
            }
            Err(_) if self.broker.status().mode == Mode::Hardened => return Ok(None),
            Err(error) => return Err(error),
        };
        let (model, api_key) = validate_fields(&legacy_provider.model, &legacy_provider.api_key)?;
        let preset = preset_defaults(legacy_provider.kind.as_str());
        if legacy_provider.kind == ProviderKind::Ollama {
            let mut row = StoredProviderRow {
                id: "default".into(),
                name: preset.display_name.into(),
                kind: legacy_provider.kind.as_str().into(),
                api_compatibility: preset.api_compatibility.into(),
                api_style: preset.api_style.into(),
                auth_style: preset.auth_style.into(),
                base_url: preset.default_base_url.into(),
                models_url: None,
                proxy_mode: "system".into(),
                proxy_url: None,
                proxy_username: None,
                skip_tls_verify: false,
                context_window_override: None,
                max_output_tokens: None,
                enabled: true,
                is_default: true,
                selected_model: model.clone(),
                secret_ref: None,
                proxy_secret_ref: None,
                headers_secret_ref: None,
                header_names: Vec::new(),
                models_refreshed_at: None,
                legacy_cleanup_pending: true,
            };
            self.upsert_provider_row(&row)?;
            self.ensure_model_entry(&row.id, &model, true)?;
            row.legacy_cleanup_pending = self.finish_legacy_cleanup(legacy);
            return Ok(Some(LegacyMigration::Migrated(
                row,
                Zeroizing::new(String::new()),
            )));
        }
        if api_key.is_empty() {
            return Err("ASSISTANT_PROVIDER_INVALID");
        }
        match self.broker.require_unlocked() {
            Ok(()) => {}
            Err(secrets::LOCKED) if !require_secret => {
                return Ok(Some(LegacyMigration::Deferred(ProviderSettings {
                    kind: legacy_provider.kind,
                    model,
                    endpoint: legacy_provider.kind.endpoint(),
                    has_key: true,
                    legacy_keychain_cleanup_pending: false,
                })));
            }
            Err(error) => return Err(error),
        }
        let reference = self.broker.insert(SecretInput::ApiKey {
            api_key: api_key.clone(),
        })?;
        let mut row = StoredProviderRow {
            id: "default".into(),
            name: preset.display_name.into(),
            kind: legacy_provider.kind.as_str().into(),
            api_compatibility: preset.api_compatibility.into(),
            api_style: preset.api_style.into(),
            auth_style: preset.auth_style.into(),
            base_url: preset.default_base_url.into(),
            models_url: None,
            proxy_mode: "system".into(),
            proxy_url: None,
            proxy_username: None,
            skip_tls_verify: false,
            context_window_override: None,
            max_output_tokens: None,
            enabled: true,
            is_default: true,
            selected_model: model.clone(),
            secret_ref: Some(reference),
            proxy_secret_ref: None,
            headers_secret_ref: None,
            header_names: Vec::new(),
            models_refreshed_at: None,
            legacy_cleanup_pending: true,
        };
        self.upsert_provider_row(&row)?;
        self.ensure_model_entry(&row.id, &model, true)?;
        row.legacy_cleanup_pending = self.finish_legacy_cleanup(legacy);
        Ok(Some(LegacyMigration::Migrated(row, api_key)))
    }

    pub(crate) fn migrate_legacy_assistant_provider(
        &mut self,
        legacy: &dyn LegacyKeychain,
    ) -> Result<()> {
        if let Some(row) = self.read_default_provider_row()? {
            if row.legacy_cleanup_pending {
                let _ = self.finish_legacy_cleanup(legacy);
            }
            return Ok(());
        }
        let _ = self.try_migrate_legacy_provider(legacy, false)?;
        Ok(())
    }

    fn ensure_model_entry(&self, provider_id: &str, model: &str, manual: bool) -> Result<()> {
        let trimmed = model.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        self.db
            .execute(
                "INSERT OR IGNORE INTO assistant_models (provider_id, name, enabled, manual, reasoning_effort)
                 VALUES (?1, ?2, 1, ?3, 'auto')",
                params![provider_id, trimmed, manual],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // v2 Commercial & Enterprise Multi-Provider APIs
    // -----------------------------------------------------------------------

    pub(crate) fn list_assistant_providers(
        &mut self,
        legacy: &dyn LegacyKeychain,
    ) -> Result<Vec<AssistantProviderProfile>> {
        let mut rows = self.read_provider_rows()?;
        if rows.is_empty() {
            if let Some(LegacyMigration::Migrated(_, _)) =
                self.try_migrate_legacy_provider(legacy, false)?
            {
                rows = self.read_provider_rows()?;
            }
        } else {
            for row in &mut rows {
                if row.legacy_cleanup_pending {
                    row.legacy_cleanup_pending = self.finish_legacy_cleanup(legacy);
                }
            }
        }
        rows.into_iter()
            .map(|row| self.hydrate_profile(row))
            .collect()
    }

    pub(crate) fn save_assistant_provider_profile(
        &mut self,
        input: SaveAssistantProviderInput,
        legacy: &dyn LegacyKeychain,
    ) -> Result<AssistantProviderProfile> {
        let kind = input.kind.trim().to_ascii_lowercase();
        if kind.is_empty() || kind.len() > 64 || kind.chars().any(char::is_control) {
            return Err("ASSISTANT_PROVIDER_INVALID");
        }
        let preset = preset_defaults(&kind);
        let name = {
            let trimmed = input.name.trim();
            if trimmed.is_empty() {
                preset.display_name.to_owned()
            } else if trimmed.len() > 120 || trimmed.chars().any(char::is_control) {
                return Err("ASSISTANT_PROVIDER_INVALID");
            } else {
                trimmed.to_owned()
            }
        };

        let existing = match input.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => self.read_provider_by_id(id)?,
            None => None,
        };
        let id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let api_compatibility = input
            .api_compatibility
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "openai-compatible" | "anthropic" | "local"))
            .unwrap_or(preset.api_compatibility)
            .to_owned();
        let api_style = input
            .api_style
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "completions" | "responses" | "anthropic-messages"))
            .unwrap_or(preset.api_style)
            .to_owned();
        let auth_style = input
            .auth_style
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "bearer" | "api-key" | "none"))
            .unwrap_or(preset.auth_style)
            .to_owned();

        let base_url = match input
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => validate_url(explicit)?,
            None => {
                if preset.default_base_url.is_empty() {
                    return Err("ASSISTANT_BASE_URL_REQUIRED");
                }
                preset.default_base_url.to_owned()
            }
        };

        let models_url = match input
            .models_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => Some(validate_url(explicit)?),
            None => None,
        };

        let proxy_mode = match input
            .proxy_mode
            .as_deref()
            .map(str::trim)
            .unwrap_or("system")
        {
            m @ ("none" | "system" | "manual") => m.to_owned(),
            _ => return Err("ASSISTANT_PROXY_INVALID"),
        };

        let (proxy_url, proxy_username, incoming_proxy_password) = sanitize_proxy_input(
            &proxy_mode,
            input.proxy_url.as_deref(),
            input.proxy_username.as_deref(),
            input.proxy_password,
        )?;

        if let Some(ctx) = input.context_window_override {
            if ctx < 1_024 || ctx > 10_000_000 {
                return Err("ASSISTANT_PROVIDER_INVALID");
            }
        }
        if let Some(max_out) = input.max_output_tokens {
            if max_out < 64 || max_out > 1_000_000 {
                return Err("ASSISTANT_PROVIDER_INVALID");
            }
        }

        let selected_model = match input.selected_model {
            Some(ref m) if !m.trim().is_empty() => validate_model_name(m)?,
            Some(_) => String::new(),
            None => existing
                .as_ref()
                .map(|r| r.selected_model.clone())
                .unwrap_or_default(),
        };

        let incoming_api_key = input.api_key.map(|k| {
            let trimmed = k.trim().to_owned();
            Zeroizing::new(trimmed)
        });
        if let Some(ref k) = incoming_api_key {
            if k.len() > 1500 || k.chars().any(char::is_control) {
                return Err("ASSISTANT_PROVIDER_INVALID");
            }
        }
        let validated_headers = match input.custom_headers {
            Some(map) => Some(validate_custom_headers(map)?),
            None => None,
        };

        // Determine whether any Stronghold vault mutation or verification is needed.
        let replacing_api_key = incoming_api_key.as_ref().is_some_and(|k| !k.is_empty());
        let clearing_api_key =
            input.clear_api_key && existing.as_ref().is_some_and(|r| r.secret_ref.is_some());
        let replacing_proxy_pw = incoming_proxy_password.is_some();
        let clearing_proxy_pw = (input.clear_proxy_password || proxy_mode != "manual")
            && existing
                .as_ref()
                .is_some_and(|r| r.proxy_secret_ref.is_some());
        let changing_headers = validated_headers.is_some();
        let needs_vault = replacing_api_key
            || clearing_api_key
            || replacing_proxy_pw
            || clearing_proxy_pw
            || changing_headers
            || (preset.requires_api_key && auth_style != "none");

        if needs_vault {
            self.broker.require_unlocked()?;
        }

        // Resolve API key secret ref.
        let mut secrets_changed = false;
        let secret_ref = if input.clear_api_key
            || auth_style == "none" && !replacing_api_key && !preset.requires_api_key
        {
            if existing.as_ref().is_some_and(|r| r.secret_ref.is_some()) {
                secrets_changed = true;
            }
            None
        } else if let Some(api_key) = incoming_api_key.filter(|k| !k.is_empty()) {
            secrets_changed = true;
            Some(self.broker.insert(SecretInput::ApiKey { api_key })?)
        } else if let Some(ref prev) = existing.as_ref().and_then(|r| r.secret_ref.clone()) {
            Some(prev.clone())
        } else if preset.requires_api_key && auth_style != "none" {
            return Err("ASSISTANT_KEY_REQUIRED");
        } else {
            None
        };

        // Resolve proxy password secret ref.
        let proxy_secret_ref = if input.clear_proxy_password || proxy_mode != "manual" {
            if existing
                .as_ref()
                .is_some_and(|r| r.proxy_secret_ref.is_some())
            {
                secrets_changed = true;
            }
            None
        } else if let Some(password) = incoming_proxy_password {
            secrets_changed = true;
            Some(
                self.broker
                    .insert(SecretInput::ProxyPassword { password })?,
            )
        } else {
            existing.as_ref().and_then(|r| r.proxy_secret_ref.clone())
        };

        // Resolve custom headers secret ref.
        let (headers_secret_ref, header_names) = match validated_headers {
            Some((clean, _names)) if clean.is_empty() => {
                if existing
                    .as_ref()
                    .is_some_and(|r| r.headers_secret_ref.is_some())
                {
                    secrets_changed = true;
                }
                (None, Vec::new())
            }
            Some((clean, names)) => {
                secrets_changed = true;
                let encoded = Zeroizing::new(serde_json::to_string(&clean).map_err(|_| DB_ERROR)?);
                let reference = self.broker.insert(SecretInput::CustomHeaders {
                    headers_json: encoded,
                })?;
                (Some(reference), names)
            }
            None => (
                existing.as_ref().and_then(|r| r.headers_secret_ref.clone()),
                existing
                    .as_ref()
                    .map(|r| r.header_names.clone())
                    .unwrap_or_default(),
            ),
        };

        let existing_count: i64 = self
            .db
            .query_row("SELECT count(*) FROM assistant_providers", [], |r| r.get(0))
            .map_err(|_| DB_ERROR)?;
        let is_default = input.is_default.unwrap_or_else(|| {
            existing
                .as_ref()
                .map(|r| r.is_default)
                .unwrap_or(existing_count == 0)
        });
        let enabled = input
            .enabled
            .unwrap_or_else(|| existing.as_ref().map(|r| r.enabled).unwrap_or(true));

        if is_default {
            self.db
                .execute(
                    "UPDATE assistant_providers SET is_default = 0 WHERE id != ?1",
                    [&id],
                )
                .map_err(|_| DB_ERROR)?;
        }

        let legacy_cleanup_pending = existing.as_ref().is_some_and(|r| r.legacy_cleanup_pending);
        let row = StoredProviderRow {
            id: id.clone(),
            name,
            kind,
            api_compatibility,
            api_style,
            auth_style,
            base_url,
            models_url,
            proxy_mode,
            proxy_url,
            proxy_username,
            skip_tls_verify: input.skip_tls_verify,
            context_window_override: input.context_window_override,
            max_output_tokens: input.max_output_tokens,
            enabled,
            is_default,
            selected_model: selected_model.clone(),
            secret_ref,
            proxy_secret_ref,
            headers_secret_ref,
            header_names,
            models_refreshed_at: existing.as_ref().and_then(|r| r.models_refreshed_at),
            legacy_cleanup_pending,
        };
        self.upsert_provider_row(&row)?;
        if !selected_model.is_empty() {
            self.ensure_model_entry(&id, &selected_model, true)?;
        }
        if secrets_changed {
            let _ = self.prune();
        }
        if legacy_cleanup_pending {
            let _ = self.finish_legacy_cleanup(legacy);
        }
        let saved = self.read_provider_by_id(&id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(saved)
    }

    pub(crate) fn delete_assistant_provider_profile(
        &mut self,
        id: &str,
        legacy: &dyn LegacyKeychain,
    ) -> Result<()> {
        let Some(existing) = self.read_provider_by_id(id)? else {
            return Ok(());
        };
        let had_secrets = existing.secret_ref.is_some()
            || existing.proxy_secret_ref.is_some()
            || existing.headers_secret_ref.is_some();
        if had_secrets {
            self.broker.require_unlocked()?;
        }
        if existing.legacy_cleanup_pending {
            legacy.remove()?;
            self.legacy_provider_absent = true;
        }
        self.db
            .execute("DELETE FROM assistant_providers WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        if existing.is_default {
            let _ = self.db.execute(
                "UPDATE assistant_providers SET is_default = 1
                 WHERE id = (SELECT id FROM assistant_providers ORDER BY enabled DESC, created_at ASC LIMIT 1)",
                [],
            );
        }
        if had_secrets {
            let _ = self.prune();
        }
        Ok(())
    }

    pub(crate) fn set_active_assistant_provider(
        &mut self,
        provider_id: &str,
        model: Option<String>,
    ) -> Result<AssistantProviderProfile> {
        let existing = self
            .read_provider_by_id(provider_id)?
            .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
        let next_model = match model {
            Some(ref m) if !m.trim().is_empty() => validate_model_name(m)?,
            _ => existing.selected_model.clone(),
        };
        if self
            .read_models_for_provider(provider_id, &existing.kind)?
            .iter()
            .any(|entry| entry.name == next_model && !entry.enabled)
        {
            return Err("ASSISTANT_MODEL_REQUIRED");
        }
        self.db
            .execute("UPDATE assistant_providers SET is_default = 0", [])
            .map_err(|_| DB_ERROR)?;
        self.db
            .execute(
                "UPDATE assistant_providers
                 SET is_default = 1, enabled = 1, selected_model = ?2, updated_at = ?3
                 WHERE id = ?1",
                params![provider_id, next_model, now_unix()],
            )
            .map_err(|_| DB_ERROR)?;
        if !next_model.is_empty() {
            self.ensure_model_entry(provider_id, &next_model, false)?;
        }
        let updated = self.read_provider_by_id(provider_id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn toggle_assistant_provider_enabled(
        &mut self,
        provider_id: &str,
        enabled: bool,
    ) -> Result<AssistantProviderProfile> {
        let count = self
            .db
            .execute(
                "UPDATE assistant_providers SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                params![provider_id, enabled, now_unix()],
            )
            .map_err(|_| DB_ERROR)?;
        if count == 0 {
            return Err("ASSISTANT_PROVIDER_NOT_FOUND");
        }
        let updated = self.read_provider_by_id(provider_id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn replace_synced_models(
        &mut self,
        provider_id: &str,
        discovered: Vec<String>,
    ) -> Result<AssistantProviderProfile> {
        let existing = self
            .read_provider_by_id(provider_id)?
            .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
        let mut unique: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for raw in discovered {
            let trimmed = raw.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= 200
                && !trimmed.chars().any(char::is_control)
                && seen.insert(trimmed.to_owned())
            {
                unique.push(trimmed.to_owned());
            }
        }

        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        for name in &unique {
            tx.execute(
                "INSERT INTO assistant_models (provider_id, name, enabled, manual, reasoning_effort)
                 VALUES (?1, ?2, 1, 0, 'auto')
                 ON CONFLICT (provider_id, name) DO NOTHING",
                params![provider_id, name],
            )
            .map_err(|_| DB_ERROR)?;
        }
        // Remove stale synced (non-manual) models no longer listed by the provider.
        if !unique.is_empty() {
            let mut stmt = tx
                .prepare("SELECT name FROM assistant_models WHERE provider_id = ?1 AND manual = 0")
                .map_err(|_| DB_ERROR)?;
            let current: Vec<String> = stmt
                .query_map([provider_id], |r| r.get(0))
                .map_err(|_| DB_ERROR)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| DB_ERROR)?;
            drop(stmt);
            for stale in current {
                if !seen.contains(&stale) && stale != existing.selected_model {
                    tx.execute(
                        "DELETE FROM assistant_models WHERE provider_id = ?1 AND name = ?2 AND manual = 0",
                        params![provider_id, stale],
                    )
                    .map_err(|_| DB_ERROR)?;
                }
            }
        }
        let next_selected = if existing.selected_model.trim().is_empty() {
            unique.first().cloned().unwrap_or_default()
        } else {
            existing.selected_model.clone()
        };
        let now = now_unix();
        tx.execute(
            "UPDATE assistant_providers
             SET selected_model = ?2, models_refreshed_at = ?3, updated_at = ?3
             WHERE id = ?1",
            params![provider_id, next_selected, now],
        )
        .map_err(|_| DB_ERROR)?;
        tx.commit().map_err(|_| DB_ERROR)?;

        let updated = self.read_provider_by_id(provider_id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn add_assistant_model(
        &mut self,
        provider_id: &str,
        name: String,
        display_name: Option<String>,
    ) -> Result<AssistantProviderProfile> {
        let existing = self
            .read_provider_by_id(provider_id)?
            .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
        let name = validate_model_name(&name)?;
        let display_name = display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        self.db
            .execute(
                "INSERT INTO assistant_models (provider_id, name, display_name, enabled, manual, reasoning_effort)
                 VALUES (?1, ?2, ?3, 1, 1, 'auto')
                 ON CONFLICT (provider_id, name) DO UPDATE SET
                    display_name = COALESCE(excluded.display_name, assistant_models.display_name),
                    enabled = 1,
                    manual = 1",
                params![provider_id, name, display_name],
            )
            .map_err(|_| DB_ERROR)?;
        if existing.selected_model.trim().is_empty() {
            self.db
                .execute(
                    "UPDATE assistant_providers SET selected_model = ?2, updated_at = ?3 WHERE id = ?1",
                    params![provider_id, name, now_unix()],
                )
                .map_err(|_| DB_ERROR)?;
        }
        let updated = self.read_provider_by_id(provider_id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn delete_assistant_model(
        &mut self,
        provider_id: &str,
        name: &str,
    ) -> Result<AssistantProviderProfile> {
        let existing = self
            .read_provider_by_id(provider_id)?
            .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
        self.db
            .execute(
                "DELETE FROM assistant_models WHERE provider_id = ?1 AND name = ?2",
                params![provider_id, name],
            )
            .map_err(|_| DB_ERROR)?;
        if existing.selected_model == name {
            let fallback: String = self
                .db
                .query_row(
                    "SELECT name FROM assistant_models WHERE provider_id = ?1 AND enabled = 1 ORDER BY name ASC LIMIT 1",
                    [provider_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| DB_ERROR)?
                .unwrap_or_default();
            self.db
                .execute(
                    "UPDATE assistant_providers SET selected_model = ?2, updated_at = ?3 WHERE id = ?1",
                    params![provider_id, fallback, now_unix()],
                )
                .map_err(|_| DB_ERROR)?;
        }
        let updated = self.read_provider_by_id(provider_id)?.ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn update_assistant_model(
        &mut self,
        input: UpdateAssistantModelInput,
    ) -> Result<AssistantProviderProfile> {
        self.read_provider_by_id(&input.provider_id)?
            .ok_or("ASSISTANT_PROVIDER_NOT_FOUND")?;
        let name = validate_model_name(&input.name)?;
        self.ensure_model_entry(&input.provider_id, &name, false)?;

        if let Some(enabled) = input.enabled {
            self.db
                .execute(
                    "UPDATE assistant_models SET enabled = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, enabled],
                )
                .map_err(|_| DB_ERROR)?;
        }
        if let Some(ref effort_raw) = input.reasoning_effort {
            let effort = validate_effort(effort_raw)?;
            self.db
                .execute(
                    "UPDATE assistant_models SET reasoning_effort = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, effort],
                )
                .map_err(|_| DB_ERROR)?;
        }
        if let Some(supports_reasoning) = input.supports_reasoning {
            self.db
                .execute(
                    "UPDATE assistant_models SET supports_reasoning = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, supports_reasoning],
                )
                .map_err(|_| DB_ERROR)?;
        }
        if let Some(display_name) = input.display_name {
            let clean = {
                let t = display_name.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_owned())
                }
            };
            self.db
                .execute(
                    "UPDATE assistant_models SET display_name = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, clean],
                )
                .map_err(|_| DB_ERROR)?;
        }
        if let Some(ctx) = input.context_window_override {
            self.db
                .execute(
                    "UPDATE assistant_models SET context_window_override = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, ctx],
                )
                .map_err(|_| DB_ERROR)?;
        }
        if let Some(max_out) = input.max_output_tokens {
            self.db
                .execute(
                    "UPDATE assistant_models SET max_output_tokens = ?3 WHERE provider_id = ?1 AND name = ?2",
                    params![input.provider_id, name, max_out],
                )
                .map_err(|_| DB_ERROR)?;
        }
        let updated = self
            .read_provider_by_id(&input.provider_id)?
            .ok_or(DB_ERROR)?;
        self.hydrate_profile(updated)
    }

    pub(crate) fn save_model_probe_result(
        &mut self,
        provider_id: &str,
        model: &str,
        status: &str,
        latency_ms: u64,
        error: Option<&str>,
    ) -> Result<()> {
        self.ensure_model_entry(provider_id, model, false)?;
        self.db
            .execute(
                "UPDATE assistant_models
                 SET last_probe_status = ?3, last_probe_latency_ms = ?4, last_probe_error = ?5, last_probed_at = ?6
                 WHERE provider_id = ?1 AND name = ?2",
                params![provider_id, model, status, latency_ms as i64, error, now_unix()],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(())
    }

    /// Decrypt secrets for an existing provider (or active default) for runtime execution,
    /// model sync, or live connection testing.
    pub(crate) fn resolve_assistant_runtime(
        &mut self,
        provider_id: Option<&str>,
        model_override: Option<&str>,
        reasoning_override: Option<&str>,
        legacy: &dyn LegacyKeychain,
    ) -> Result<Option<ResolvedProviderRuntime>> {
        let row = match provider_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => self.read_provider_by_id(id)?,
            None => match self.runtime_default_provider()? {
                Some(r) => Some(r),
                None => match self.try_migrate_legacy_provider(legacy, true)? {
                    Some(LegacyMigration::Migrated(r, _)) => Some(r),
                    Some(LegacyMigration::Deferred(_)) => return Err(secrets::LOCKED),
                    None => None,
                },
            },
        };
        let Some(row) = row else {
            return Ok(None);
        };
        if row.legacy_cleanup_pending {
            let _ = self.finish_legacy_cleanup(legacy);
        }

        let api_key = match &row.secret_ref {
            Some(reference) => self.broker.read_text(reference)?,
            None => {
                if preset_defaults(&row.kind).requires_api_key && row.auth_style != "none" {
                    return Err(secrets::MISSING);
                }
                Zeroizing::new(String::new())
            }
        };
        let proxy_password = match &row.proxy_secret_ref {
            Some(reference) => Some(self.broker.read_text(reference)?),
            None => None,
        };
        let custom_headers = match &row.headers_secret_ref {
            Some(reference) => {
                let raw = self.broker.read_text(reference)?;
                serde_json::from_str::<BTreeMap<String, String>>(&raw).unwrap_or_default()
            }
            None => BTreeMap::new(),
        };

        let profile = self.hydrate_profile(row)?;
        let model = model_override
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| profile.selected_model.clone());
        let model_entry = profile.models.iter().find(|m| m.name == model);

        let reasoning_effort = match reasoning_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => validate_effort(raw)?,
            None => model_entry
                .map(|m| m.reasoning_effort.clone())
                .unwrap_or_else(|| "auto".into()),
        };
        let supports_reasoning = model_entry.and_then(|m| m.supports_reasoning);
        let context_window_override = model_entry
            .and_then(|m| m.context_window_override)
            .or(profile.context_window_override);
        let max_output_tokens = model_entry
            .and_then(|m| m.max_output_tokens)
            .or(profile.max_output_tokens);

        Ok(Some(ResolvedProviderRuntime {
            profile,
            model,
            reasoning_effort,
            supports_reasoning,
            context_window_override,
            max_output_tokens,
            api_key,
            proxy_password,
            custom_headers,
        }))
    }

    pub(crate) fn resolve_assistant_runtime_metadata(
        &mut self,
        provider_id: Option<&str>,
        model_override: Option<&str>,
        legacy: &dyn LegacyKeychain,
    ) -> Result<Option<ResolvedProviderRuntime>> {
        let row = match provider_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => self.read_provider_by_id(id)?,
            None => match self.runtime_default_provider()? {
                Some(r) => Some(r),
                None => match self.try_migrate_legacy_provider(legacy, false)? {
                    Some(LegacyMigration::Migrated(r, _)) => Some(r),
                    Some(LegacyMigration::Deferred(settings)) => {
                        let preset = preset_defaults(settings.kind.as_str());
                        let profile = AssistantProviderProfile {
                            id: "default".into(),
                            name: preset.display_name.into(),
                            kind: settings.kind.as_str().into(),
                            api_compatibility: preset.api_compatibility.into(),
                            api_style: preset.api_style.into(),
                            auth_style: preset.auth_style.into(),
                            base_url: preset.default_base_url.into(),
                            models_url: None,
                            proxy_mode: "system".into(),
                            proxy_url: None,
                            proxy_username: None,
                            has_proxy_password: false,
                            skip_tls_verify: false,
                            context_window_override: None,
                            max_output_tokens: None,
                            enabled: true,
                            is_default: true,
                            selected_model: settings.model.clone(),
                            has_key: settings.has_key,
                            header_names: Vec::new(),
                            models_refreshed_at: None,
                            legacy_keychain_cleanup_pending: false,
                            models: Vec::new(),
                        };
                        return Ok(Some(ResolvedProviderRuntime {
                            profile,
                            model: settings.model,
                            reasoning_effort: "auto".into(),
                            supports_reasoning: None,
                            context_window_override: None,
                            max_output_tokens: None,
                            api_key: Zeroizing::new(String::new()),
                            proxy_password: None,
                            custom_headers: BTreeMap::new(),
                        }));
                    }
                    None => None,
                },
            },
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let profile = self.hydrate_profile(row)?;
        let model = model_override
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| profile.selected_model.clone());
        let model_entry = profile.models.iter().find(|m| m.name == model);
        let reasoning_effort = model_entry
            .map(|m| m.reasoning_effort.clone())
            .unwrap_or_else(|| "auto".into());
        let supports_reasoning = model_entry.and_then(|m| m.supports_reasoning);
        let context_window_override = model_entry
            .and_then(|m| m.context_window_override)
            .or(profile.context_window_override);
        let max_output_tokens = model_entry
            .and_then(|m| m.max_output_tokens)
            .or(profile.max_output_tokens);
        Ok(Some(ResolvedProviderRuntime {
            profile,
            model,
            reasoning_effort,
            supports_reasoning,
            context_window_override,
            max_output_tokens,
            api_key: Zeroizing::new(String::new()),
            proxy_password: None,
            custom_headers: BTreeMap::new(),
        }))
    }

    /// Build a live settings JSON for testing an unsaved provider draft,
    /// reusing existing vaulted secrets when `id` is supplied and fields are unchanged.
    pub(crate) fn build_test_settings_from_draft(
        &mut self,
        input: SaveAssistantProviderInput,
    ) -> Result<Value> {
        let kind = input.kind.trim().to_ascii_lowercase();
        let preset = preset_defaults(&kind);
        let existing = match input.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => self.read_provider_by_id(id)?,
            None => None,
        };
        let api_compatibility = input
            .api_compatibility
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "openai-compatible" | "anthropic" | "local"))
            .unwrap_or(preset.api_compatibility)
            .to_owned();
        let api_style = input
            .api_style
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "completions" | "responses" | "anthropic-messages"))
            .unwrap_or(preset.api_style)
            .to_owned();
        let auth_style = input
            .auth_style
            .as_deref()
            .map(str::trim)
            .filter(|s| matches!(*s, "bearer" | "api-key" | "none"))
            .unwrap_or(preset.auth_style)
            .to_owned();
        let base_url = match input
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => validate_url(explicit)?,
            None => {
                if preset.default_base_url.is_empty() {
                    return Err("ASSISTANT_BASE_URL_REQUIRED");
                }
                preset.default_base_url.to_owned()
            }
        };
        let models_url = match input
            .models_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => Some(validate_url(explicit)?),
            None => None,
        };
        let proxy_mode = match input
            .proxy_mode
            .as_deref()
            .map(str::trim)
            .unwrap_or("system")
        {
            m @ ("none" | "system" | "manual") => m.to_owned(),
            _ => return Err("ASSISTANT_PROXY_INVALID"),
        };
        let (proxy_url, proxy_username, incoming_proxy_pw) = sanitize_proxy_input(
            &proxy_mode,
            input.proxy_url.as_deref(),
            input.proxy_username.as_deref(),
            input.proxy_password,
        )?;

        let api_key = if let Some(k) = input.api_key.filter(|v| !v.trim().is_empty()) {
            Zeroizing::new(k.trim().to_owned())
        } else if !input.clear_api_key {
            match existing.as_ref().and_then(|r| r.secret_ref.as_ref()) {
                Some(reference) => self.broker.read_text(reference)?,
                None => Zeroizing::new(String::new()),
            }
        } else {
            Zeroizing::new(String::new())
        };

        let proxy_password = if proxy_mode != "manual" || input.clear_proxy_password {
            None
        } else if let Some(pw) = incoming_proxy_pw {
            Some(pw)
        } else {
            match existing.as_ref().and_then(|r| r.proxy_secret_ref.as_ref()) {
                Some(reference) => Some(self.broker.read_text(reference)?),
                None => None,
            }
        };

        let custom_headers = match input.custom_headers {
            Some(map) => validate_custom_headers(map)?.0,
            None => match existing
                .as_ref()
                .and_then(|r| r.headers_secret_ref.as_ref())
            {
                Some(reference) => {
                    let raw = self.broker.read_text(reference)?;
                    serde_json::from_str::<BTreeMap<String, String>>(&raw).unwrap_or_default()
                }
                None => BTreeMap::new(),
            },
        };

        let mut settings = json!({
            "provider": kind,
            "apiCompatibility": api_compatibility,
            "apiStyle": api_style,
            "authStyle": auth_style,
            "apiKey": api_key.as_str(),
            "baseUrl": base_url,
            "proxyMode": proxy_mode,
            "skipTlsVerify": input.skip_tls_verify,
            "followProviderRedirects": false,
        });
        if let Some(m) = input
            .selected_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            settings["model"] = Value::String(m.to_owned());
        }
        if let Some(url) = models_url {
            settings["modelsUrl"] = Value::String(url);
        }
        if let Some(url) = proxy_url {
            settings["httpProxy"] = Value::String(url);
        }
        if let Some(user) = proxy_username {
            settings["proxyUsername"] = Value::String(user);
        }
        if let Some(pass) = proxy_password {
            settings["proxyPassword"] = Value::String(pass.as_str().to_owned());
        }
        if !custom_headers.is_empty() {
            settings["customHeaders"] = json!(custom_headers);
        }
        Ok(settings)
    }

    // -----------------------------------------------------------------------
    // Global Assistant Config (Behavior & Default Permissions)
    // -----------------------------------------------------------------------

    pub(crate) fn get_assistant_config(&self) -> Result<AssistantConfig> {
        let row = self
            .db
            .query_row(
                "SELECT auto_compact, max_iterations, wall_clock_budget_min, token_budget,
                        context_lines, redact_secrets, archive_retention_days,
                        permission_defaults_json, system_prompt
                 FROM assistant_settings WHERE id = 1",
                [],
                |row| {
                    let perm_json: String = row.get(7)?;
                    let permission_defaults =
                        serde_json::from_str::<AiPermissionPolicy>(&perm_json)
                            .map(AiPermissionPolicy::normalized)
                            .map_err(|e| {
                                rusqlite::Error::FromSqlConversionFailure(
                                    7,
                                    rusqlite::types::Type::Text,
                                    Box::new(e),
                                )
                            })?;
                    Ok(AssistantConfig {
                        auto_compact: row.get(0)?,
                        max_iterations: row.get(1)?,
                        wall_clock_budget_min: row.get(2)?,
                        token_budget: row.get(3)?,
                        context_lines: row.get(4)?,
                        redact_secrets: row.get(5)?,
                        archive_retention_days: row.get(6)?,
                        permission_defaults,
                        system_prompt: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(|_| DB_ERROR)?;
        Ok(row.unwrap_or_default())
    }

    pub(crate) fn save_assistant_config(&self, config: AssistantConfig) -> Result<AssistantConfig> {
        if !(1..=50).contains(&config.max_iterations)
            || !(1..=30).contains(&config.wall_clock_budget_min)
            || !(10_000..=2_000_000).contains(&config.token_budget)
            || !matches!(config.context_lines, 0 | 60 | 120)
            || !matches!(config.archive_retention_days, 0 | 7 | 30 | 90)
            || config.system_prompt.chars().count() > 4_000
        {
            return Err("ASSISTANT_CONFIG_INVALID");
        }
        let normalized_policy = config.permission_defaults.normalized();
        let perm_json = serde_json::to_string(&normalized_policy).map_err(|_| DB_ERROR)?;
        let saved = AssistantConfig {
            permission_defaults: normalized_policy,
            ..config
        };
        self.db
            .execute(
                "INSERT INTO assistant_settings (
                    id, auto_compact, max_iterations, wall_clock_budget_min, token_budget,
                    context_lines, redact_secrets, archive_retention_days,
                    permission_defaults_json, system_prompt
                 ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET
                    auto_compact = excluded.auto_compact,
                    max_iterations = excluded.max_iterations,
                    wall_clock_budget_min = excluded.wall_clock_budget_min,
                    token_budget = excluded.token_budget,
                    context_lines = excluded.context_lines,
                    redact_secrets = excluded.redact_secrets,
                    archive_retention_days = excluded.archive_retention_days,
                    permission_defaults_json = excluded.permission_defaults_json,
                    system_prompt = excluded.system_prompt",
                params![
                    saved.auto_compact,
                    saved.max_iterations,
                    saved.wall_clock_budget_min,
                    saved.token_budget,
                    saved.context_lines,
                    saved.redact_secrets,
                    saved.archive_retention_days,
                    perm_json,
                    saved.system_prompt,
                ],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(saved)
    }

    // -----------------------------------------------------------------------
    // Legacy v1 Compatibility Adapters (preserves existing tests & callers)
    // -----------------------------------------------------------------------

    pub(crate) fn assistant_provider_settings(
        &mut self,
        legacy: &dyn LegacyKeychain,
    ) -> Result<Option<ProviderSettings>> {
        if let Some(mut row) = self.read_default_provider_row()? {
            if row.legacy_cleanup_pending {
                row.legacy_cleanup_pending = self.finish_legacy_cleanup(legacy);
            }
            return Ok(row.into_legacy_settings());
        }
        Ok(match self.try_migrate_legacy_provider(legacy, false)? {
            Some(LegacyMigration::Migrated(row, _)) => row.into_legacy_settings(),
            Some(LegacyMigration::Deferred(settings)) => Some(settings),
            None => None,
        })
    }

    #[cfg(test)]
    pub(crate) fn load_assistant_provider(
        &mut self,
        legacy: &dyn LegacyKeychain,
    ) -> Result<Option<Provider>> {
        if let Some(row) = self.read_default_provider_row()? {
            if row.legacy_cleanup_pending {
                let _ = self.finish_legacy_cleanup(legacy);
            }
            let Some(kind) = ProviderKind::from_str(&row.kind) else {
                return Ok(None);
            };
            let api_key = match kind {
                ProviderKind::Ollama => Zeroizing::new(String::new()),
                _ => {
                    let reference = row.secret_ref.ok_or(secrets::MISSING)?;
                    self.broker.read_text(&reference)?
                }
            };
            return Ok(Some(Provider {
                kind,
                model: row.selected_model,
                api_key,
            }));
        }
        Ok(match self.try_migrate_legacy_provider(legacy, true)? {
            Some(LegacyMigration::Migrated(row, api_key)) => {
                ProviderKind::from_str(&row.kind).map(|kind| Provider {
                    kind,
                    model: row.selected_model,
                    api_key,
                })
            }
            Some(LegacyMigration::Deferred(_)) => return Err(secrets::LOCKED),
            None => None,
        })
    }

    pub(crate) fn save_assistant_provider(
        &mut self,
        kind: ProviderKind,
        model: String,
        api_key: Zeroizing<String>,
        legacy: &dyn LegacyKeychain,
    ) -> Result<ProviderSettings> {
        let (model, api_key) = validate_fields(&model, &api_key)?;
        let mut existing = self.read_default_provider_row()?;
        let mut legacy_present = existing
            .as_ref()
            .is_some_and(|row| row.legacy_cleanup_pending);
        if existing.is_none() && !self.legacy_provider_absent {
            if kind != ProviderKind::Ollama && api_key.is_empty() {
                let _ = self.try_migrate_legacy_provider(legacy, true)?;
                existing = self.read_default_provider_row()?;
                legacy_present = existing
                    .as_ref()
                    .is_some_and(|row| row.legacy_cleanup_pending);
            } else {
                match legacy.get() {
                    Ok(Some(_)) => legacy_present = true,
                    Ok(None) => self.legacy_provider_absent = true,
                    Err(_) => {}
                }
            }
        }
        let had_secret = existing
            .as_ref()
            .is_some_and(|row| row.secret_ref.is_some());
        let needs_vault = kind != ProviderKind::Ollama || had_secret;
        if needs_vault {
            self.broker.require_unlocked()?;
        }
        let secret_ref = if kind == ProviderKind::Ollama {
            None
        } else if api_key.is_empty() {
            let reference = existing
                .as_ref()
                .filter(|row| row.kind == kind.as_str())
                .and_then(|row| row.secret_ref.clone())
                .ok_or("ASSISTANT_KEY_REQUIRED")?;
            let _ = self.broker.read_text(&reference)?;
            Some(reference)
        } else {
            Some(self.broker.insert(SecretInput::ApiKey { api_key })?)
        };
        let replaced_or_removed = had_secret
            && existing
                .as_ref()
                .and_then(|row| row.secret_ref.as_ref().map(|r| r.id))
                != secret_ref.as_ref().map(|r| r.id);

        let preset = preset_defaults(kind.as_str());
        let target_id = existing
            .as_ref()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| "default".to_owned());
        let row = StoredProviderRow {
            id: target_id.clone(),
            name: preset.display_name.into(),
            kind: kind.as_str().into(),
            api_compatibility: preset.api_compatibility.into(),
            api_style: preset.api_style.into(),
            auth_style: preset.auth_style.into(),
            base_url: preset.default_base_url.into(),
            models_url: None,
            proxy_mode: "system".into(),
            proxy_url: None,
            proxy_username: None,
            skip_tls_verify: false,
            context_window_override: None,
            max_output_tokens: None,
            enabled: true,
            is_default: true,
            selected_model: model.clone(),
            secret_ref: secret_ref.clone(),
            proxy_secret_ref: None,
            headers_secret_ref: None,
            header_names: Vec::new(),
            models_refreshed_at: None,
            legacy_cleanup_pending: legacy_present,
        };
        self.upsert_provider_row(&row)?;
        self.ensure_model_entry(&target_id, &model, true)?;
        if replaced_or_removed {
            let _ = self.prune();
        }
        let legacy_keychain_cleanup_pending = if legacy_present {
            self.finish_legacy_cleanup(legacy)
        } else {
            false
        };
        Ok(ProviderSettings {
            kind,
            model,
            endpoint: kind.endpoint(),
            has_key: secret_ref.is_some(),
            legacy_keychain_cleanup_pending,
        })
    }

    pub(crate) fn clear_assistant_provider(&mut self, legacy: &dyn LegacyKeychain) -> Result<()> {
        let existing = self.read_default_provider_row()?;
        let had_secret = existing.as_ref().is_some_and(|row| {
            row.secret_ref.is_some()
                || row.proxy_secret_ref.is_some()
                || row.headers_secret_ref.is_some()
        });
        if had_secret {
            self.broker.require_unlocked()?;
        }
        if existing
            .as_ref()
            .is_some_and(|row| row.legacy_cleanup_pending)
        {
            legacy.remove()?;
            self.legacy_provider_absent = true;
        } else if existing.is_none() && !self.legacy_provider_absent {
            match legacy.remove() {
                Ok(()) => self.legacy_provider_absent = true,
                Err(error) if self.broker.status().mode == Mode::Standard => return Err(error),
                Err(_) => {}
            }
        }
        if let Some(row) = existing {
            self.db
                .execute("DELETE FROM assistant_providers WHERE id = ?1", [&row.id])
                .map_err(|_| DB_ERROR)?;
            if had_secret {
                let _ = self.prune();
            }
        }
        Ok(())
    }

    pub(crate) fn active_provider_requires_vault(&self) -> Result<bool> {
        Ok(self
            .read_default_provider_row()?
            .is_some_and(|r| r.requires_vault_for_runtime()))
    }
}
