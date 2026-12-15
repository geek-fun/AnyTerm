use crate::{
    agent_provider, mcp_bridge, storage,
    terminal_context::{self, AiAccessLevel, AiPermissionPolicy},
    SshSession, SshSessions,
};
use async_trait::async_trait;
use data_studio_agent::{
    capabilities::types::RiskLevel,
    net::russh::{ChannelMsg, Sig},
    storage::{db::AgentDb, session_store::SqliteSessionStore},
    traits::{AuditLogEntry, SessionStore},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use tauri::AppHandle;
use tokio::sync::watch;

pub(crate) const LOCAL_CONNECTION_ID: &str = "local";

/// Extensible session approval mode shared across Assistant and future callers.
/// Deserialization of unknown strings fails closed to [`ApprovalMode::Ask`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ApprovalMode {
    #[default]
    Ask,
    Auto,
}

impl ApprovalMode {
    pub(crate) fn parse_fail_closed(raw: &str) -> Self {
        match raw.trim() {
            "Auto" | "auto" => Self::Auto,
            _ => Self::Ask,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Auto => "Auto",
        }
    }
}

/// Central policy outcome produced by [`evaluate_confirmation`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConfirmationOutcome {
    AutoApprove,
    RequireConfirmation {
        allow_always_eligible: bool,
    },
    PolicyDenied {
        reason: String,
        source: &'static str,
    },
    HardDenied {
        reason: String,
    },
}

/// Caller metadata propagated into the shared Gate and immutable `agent_audit_log`.
#[derive(Clone, Debug)]
pub(crate) struct CallerContext {
    pub actor_kind: String,
    pub actor_name: String,
    pub session_id: Option<String>,
    pub approval_mode: ApprovalMode,
    pub target_id: Option<String>,
    pub target_label: Option<String>,
}

impl CallerContext {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn audit_entry(
        &self,
        tool_name: impl Into<String>,
        command_or_summary: impl Into<String>,
        risk_level: impl Into<String>,
        decision: impl Into<String>,
        exit_status: Option<i64>,
        duration_ms: Option<i64>,
        error: Option<String>,
    ) -> AuditLogEntry {
        AuditLogEntry {
            id: String::new(),
            timestamp_ms: 0,
            actor_kind: self.actor_kind.clone(),
            actor_name: self.actor_name.clone(),
            target_id: self.target_id.clone(),
            target_label: self.target_label.clone(),
            session_id: self.session_id.clone(),
            tool_name: tool_name.into(),
            command_or_summary: command_or_summary.into(),
            risk_level: risk_level.into(),
            decision: decision.into(),
            exit_status,
            duration_ms,
            error,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct ApprovalRequest {
    pub tool_call_id: String,
    pub tool_name: String,
    pub risk_level: RiskLevel,
    pub allow_always_eligible: bool,
    pub target_label: String,
    pub summary: String,
    pub arguments: Value,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ApprovalResolution {
    AllowOnce,
    AllowAlways,
    InsertInstead,
    Deny,
    DenyAlways,
    Cancel,
}

/// Pluggable approval channel decoupled from any specific UI transport.
/// Today implemented by docked in-chat confirmation (Assistant) and pending review queue (MCP);
/// cleanly extensible to future policy-driven or headless approvers.
#[allow(dead_code)]
#[async_trait]
pub(crate) trait Approver: Send + Sync {
    async fn request_approval(&self, request: ApprovalRequest) -> ApprovalResolution;
}

/// Central fail-closed confirmation policy evaluator.
///
/// Order of checks:
/// 1. Hard host access disable (`NoAccess`) -> `PolicyDenied`
/// 2. Explicit `capabilityOverrides` (`"deny"` / `"ask"` / `"allow"`)
/// 3. Host / global risk tier (`policy.allows_risk(risk)`)
/// 4. Per-session `confirmation_rules` (`"deny_always"` / `"allow_always"` — never bypasses `Destructive`)
/// 5. Session `ApprovalMode` (`Ask` vs `Auto`, extensible for future autonomous modes)
pub(crate) fn evaluate_confirmation(
    mode: ApprovalMode,
    risk: RiskLevel,
    tool_name: &str,
    session_rule: Option<&str>,
    policy: &AiPermissionPolicy,
) -> ConfirmationOutcome {
    if policy.access_level == AiAccessLevel::NoAccess {
        return ConfirmationOutcome::PolicyDenied {
            reason: "AI access is disabled for this host.".into(),
            source: "host_policy",
        };
    }

    let cap_override = policy.capability_override(tool_name);
    if cap_override == Some("deny") {
        return ConfirmationOutcome::PolicyDenied {
            reason: format!(
                "Capability '{tool_name}' is blocked by this host's AI permission overrides."
            ),
            source: "capability_override",
        };
    }

    let explicitly_allowed = cap_override == Some("allow");
    if !explicitly_allowed && !policy.allows_risk(risk) {
        return ConfirmationOutcome::PolicyDenied {
            reason: format!(
                "Operations with risk level '{}' are not permitted by this host's AI permission policy.",
                terminal_context::risk_level_str(risk)
            ),
            source: "host_policy",
        };
    }

    if session_rule == Some("deny_always") {
        return ConfirmationOutcome::PolicyDenied {
            reason: format!("Tool '{tool_name}' was denied for this session."),
            source: "session_rule",
        };
    }

    if cap_override == Some("ask") {
        return ConfirmationOutcome::RequireConfirmation {
            allow_always_eligible: risk == RiskLevel::Elevated,
        };
    }

    match risk {
        RiskLevel::Safe => ConfirmationOutcome::AutoApprove,
        RiskLevel::Elevated => {
            if mode == ApprovalMode::Auto || session_rule == Some("allow_always") {
                ConfirmationOutcome::AutoApprove
            } else {
                ConfirmationOutcome::RequireConfirmation {
                    allow_always_eligible: true,
                }
            }
        }
        RiskLevel::Destructive => {
            // Under Ask and Auto, Destructive operations always require explicit
            // per-command confirmation (`Allow once`) and cannot be bypassed by `allow_always`.
            match mode {
                ApprovalMode::Ask | ApprovalMode::Auto => {
                    ConfirmationOutcome::RequireConfirmation {
                        allow_always_eligible: false,
                    }
                }
            }
        }
    }
}

/// Evaluate hard command safety (built-in catastrophic patterns + operator regex rules)
/// before running [`evaluate_confirmation`]. Independent of ApprovalMode.
pub(crate) fn evaluate_command(
    command: &str,
    command_policy: &terminal_context::CommandPolicy,
    mode: ApprovalMode,
    tool_name: &str,
    session_rule: Option<&str>,
    policy: &AiPermissionPolicy,
) -> (RiskLevel, ConfirmationOutcome) {
    if let Err(err) = command_policy.validate(command) {
        let reason = if err == "ASSISTANT_COMMAND_INVALID" {
            "Command contains invalid or control characters.".to_owned()
        } else {
            "Command is blocked by built-in catastrophic guards or custom command rules.".to_owned()
        };
        return (
            RiskLevel::Destructive,
            ConfirmationOutcome::HardDenied { reason },
        );
    }
    let risk = terminal_context::classify_command_risk(command);
    let outcome = evaluate_confirmation(mode, risk, tool_name, session_rule, policy);
    (risk, outcome)
}

/// Resolve the effective `AiPermissionPolicy` for a target (`"local"` or a saved SSH host ID).
pub(crate) async fn effective_policy_for_target(
    app: &AppHandle,
    connection_id: &str,
) -> (Option<String>, Option<String>, AiPermissionPolicy) {
    let config = agent_provider::load_config(app).await.unwrap_or_default();
    if connection_id == LOCAL_CONNECTION_ID {
        return (
            Some("Local terminal".into()),
            None,
            config.permission_defaults.normalized(),
        );
    }
    let id = connection_id.to_owned();
    let host = storage::blocking(app.clone(), move |storage| match storage.host(&id) {
        Ok(h) => Ok(Some(h)),
        Err(_) => Ok(None),
    })
    .await
    .ok()
    .flatten();
    match host {
        Some(h) => {
            let policy = h
                .details
                .ai_permissions
                .as_deref()
                .and_then(|raw| serde_json::from_str::<AiPermissionPolicy>(raw).ok())
                .map(AiPermissionPolicy::normalized)
                .unwrap_or_else(|| config.permission_defaults.normalized());
            (Some(h.name), h.details.ai_prompt, policy)
        }
        None => (None, None, config.permission_defaults.normalized()),
    }
}

/// Convert a legacy `.mcp.st` per-host `Grant` into an `AiPermissionPolicy` without losing grants.
pub(crate) fn policy_from_legacy_mcp_grant(
    grant: mcp_bridge::Grant,
    default_policy: &AiPermissionPolicy,
) -> AiPermissionPolicy {
    let mut policy = default_policy.clone().normalized();
    policy.mcp_read_output = grant.read_output;
    policy.mcp_open_session = grant.open_session;
    policy.mcp_run_command = grant.run_command;
    if grant.run_command || grant.open_session || grant.read_output {
        if policy.access_level == AiAccessLevel::NoAccess {
            policy.access_level = AiAccessLevel::Custom;
            policy.allow_safe = true;
            policy.allow_elevated = grant.open_session || grant.run_command;
            policy.allow_destructive = false;
        } else {
            policy.access_level = AiAccessLevel::Custom;
        }
    }
    policy
}

/// Losslessly migrate any `.mcp.st` per-host grants into `hosts.ai_permissions` for hosts
/// that do not yet carry an explicit `ai_permissions` record, and return the merged MCP host
/// map derived from `hosts.ai_permissions`.
pub(crate) fn migrate_and_load_mcp_grants(
    app: &AppHandle,
    legacy_grants: &BTreeMap<String, mcp_bridge::Grant>,
    default_policy: &AiPermissionPolicy,
) -> BTreeMap<String, mcp_bridge::Grant> {
    let mut resolved = legacy_grants.clone();
    let _ = storage::with(app, |store| {
        let hosts = store.hosts()?;
        for host in hosts {
            if let Some(raw) = host.details.ai_permissions.as_deref() {
                if let Ok(policy) = serde_json::from_str::<AiPermissionPolicy>(raw) {
                    let norm = policy.normalized();
                    resolved.insert(
                        host.id,
                        mcp_bridge::Grant {
                            read_output: norm.mcp_read_output && norm.assistant_enabled(),
                            open_session: norm.mcp_open_session && norm.assistant_enabled(),
                            run_command: norm.mcp_run_command && norm.assistant_enabled(),
                        },
                    );
                }
            } else if let Some(&grant) = legacy_grants.get(&host.id) {
                let migrated = policy_from_legacy_mcp_grant(grant, default_policy);
                if let Ok(raw) = serde_json::to_string(&migrated) {
                    let _ = store.update_host_ai_permissions(&host.id, Some(&raw));
                }
            }
        }
        Ok(())
    });
    resolved
}

/// Persist MCP grant edits from `Agents -> Client access` back into `hosts.ai_permissions`
/// so `hosts.ai_permissions` remains the single source of truth.
pub(crate) fn sync_mcp_grants_to_hosts(
    app: &AppHandle,
    grants: &BTreeMap<String, mcp_bridge::Grant>,
    default_policy: &AiPermissionPolicy,
) {
    let _ = storage::with(app, |store| {
        let Ok(hosts) = store.hosts() else {
            return Ok(());
        };
        for host in hosts {
            let Some(&grant) = grants.get(&host.id) else {
                continue;
            };
            let mut policy = host
                .details
                .ai_permissions
                .as_deref()
                .and_then(|raw| serde_json::from_str::<AiPermissionPolicy>(raw).ok())
                .map(AiPermissionPolicy::normalized)
                .unwrap_or_else(|| default_policy.clone().normalized());
            let changed = policy.mcp_read_output != grant.read_output
                || policy.mcp_open_session != grant.open_session
                || policy.mcp_run_command != grant.run_command;
            if changed {
                policy.access_level = AiAccessLevel::Custom;
                policy.mcp_read_output = grant.read_output;
                policy.mcp_open_session = grant.open_session;
                policy.mcp_run_command = grant.run_command;
                if let Ok(raw) = serde_json::to_string(&policy) {
                    let _ = store.update_host_ai_permissions(&host.id, Some(&raw));
                }
            }
        }
        Ok(())
    });
}

/// Shared isolated SSH `exec` channel runner used by both Terminal Assistant and Local MCP.
/// Leaves the interactive PTY, full-screen apps, and shell history completely untouched.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn exec_ssh_command(
    sessions: &SshSessions,
    is_target: &(impl Fn(&SshSession) -> bool + Sync),
    is_allowed: &(impl Fn() -> bool + Sync),
    session_id: &str,
    command: &str,
    cancel: &watch::Receiver<bool>,
    timeout_secs: u64,
    redact_secrets: bool,
) -> Result<Value, String> {
    if *cancel.borrow() {
        return Err("cancelled".into());
    }
    let started = Instant::now();
    let handle = {
        let map = sessions.0.lock().await;
        map.get(session_id)
            .filter(|s| is_target(s))
            .map(|s| s.handle.clone())
            .ok_or("The terminal is no longer connected.")?
    };
    let mut channel = tokio::time::timeout(Duration::from_secs(5), handle.channel_open_session())
        .await
        .map_err(|_| "Opening an SSH execution channel timed out.")?
        .map_err(|_| "Could not open an SSH execution channel.")?;
    if !is_allowed() {
        let _ = tokio::time::timeout(Duration::from_millis(150), channel.close()).await;
        return Err("Host access was revoked.".into());
    }
    let mut cancel_rx = cancel.clone();
    let exec_timeout = Duration::from_secs(timeout_secs.clamp(5, 120));
    let result: Result<(String, Option<u32>), String> = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|stopped| *stopped) => Err("cancelled".into()),
        res = tokio::time::timeout(exec_timeout, async {
            channel
                .exec(true, command)
                .await
                .map_err(|_| "SSH rejected the approved command.".to_owned())?;
            channel
                .eof()
                .await
                .map_err(|_| "SSH execution channel closed.".to_owned())?;
            let output = terminal_context::Output::default();
            let mut status = None;
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                        output.append(&data)
                    }
                    ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                    ChannelMsg::Failure => return Err("The host declined the command.".into()),
                    ChannelMsg::Close => break,
                    _ => {}
                }
            }
            Ok((output.excerpt_with_options(None, redact_secrets), status))
        }) => match res {
            Ok(inner) => inner,
            Err(_) => Err(format!("The SSH execution channel timed out after {}s.", exec_timeout.as_secs())),
        }
    };
    let should_signal = matches!(&result, Err(e) if e == "cancelled" || e.contains("timed out"));
    let _ = tokio::time::timeout(Duration::from_millis(150), async {
        if should_signal {
            let _ = channel.signal(Sig::TERM).await;
        }
        channel.close().await
    })
    .await;
    let (output_text, exit_status) = result?;
    let duration_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    Ok(json!({
        "output": output_text,
        "exit_status": exit_status,
        "duration_ms": duration_ms,
    }))
}

/// Record an immutable audit entry in `data-studio-agent`'s `agent_audit_log`.
pub(crate) async fn record_audit(db: &AgentDb, entry: AuditLogEntry) {
    let store = SqliteSessionStore::new(db.clone());
    if let Err(err) = store.record_audit_entry(entry).await {
        log::error!("Failed to record immutable AI audit entry: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_mode_fails_closed_on_unknown_values() {
        assert_eq!(ApprovalMode::parse_fail_closed("Ask"), ApprovalMode::Ask);
        assert_eq!(ApprovalMode::parse_fail_closed("Auto"), ApprovalMode::Auto);
        assert_eq!(
            ApprovalMode::parse_fail_closed("FullAuto"),
            ApprovalMode::Ask
        );
        assert_eq!(
            ApprovalMode::parse_fail_closed("unexpected"),
            ApprovalMode::Ask
        );
    }

    #[test]
    fn policy_evaluator_enforces_three_tier_chain_and_destructive_guard() {
        let read_modify = AiPermissionPolicy::from_level(AiAccessLevel::ReadModify);
        let full = AiPermissionPolicy::from_level(AiAccessLevel::FullAccess);
        let read_only = AiPermissionPolicy::from_level(AiAccessLevel::ReadOnly);
        let no_access = AiPermissionPolicy::from_level(AiAccessLevel::NoAccess);

        // NoAccess denies everything.
        assert!(matches!(
            evaluate_confirmation(
                ApprovalMode::Auto,
                RiskLevel::Safe,
                "anyterm__run_command",
                None,
                &no_access
            ),
            ConfirmationOutcome::PolicyDenied {
                source: "host_policy",
                ..
            }
        ));

        // Safe auto-approves when permitted in both Ask and Auto.
        assert_eq!(
            evaluate_confirmation(
                ApprovalMode::Ask,
                RiskLevel::Safe,
                "anyterm__run_command",
                None,
                &read_only
            ),
            ConfirmationOutcome::AutoApprove
        );

        // Elevated blocked on ReadOnly, requires confirmation in Ask, auto-approves in Auto or allow_always.
        assert!(matches!(
            evaluate_confirmation(
                ApprovalMode::Ask,
                RiskLevel::Elevated,
                "anyterm__run_command",
                None,
                &read_only
            ),
            ConfirmationOutcome::PolicyDenied { .. }
        ));
        assert_eq!(
            evaluate_confirmation(
                ApprovalMode::Ask,
                RiskLevel::Elevated,
                "anyterm__run_command",
                None,
                &read_modify
            ),
            ConfirmationOutcome::RequireConfirmation {
                allow_always_eligible: true
            }
        );
        assert_eq!(
            evaluate_confirmation(
                ApprovalMode::Auto,
                RiskLevel::Elevated,
                "anyterm__run_command",
                None,
                &read_modify
            ),
            ConfirmationOutcome::AutoApprove
        );
        assert_eq!(
            evaluate_confirmation(
                ApprovalMode::Ask,
                RiskLevel::Elevated,
                "anyterm__run_command",
                Some("allow_always"),
                &read_modify
            ),
            ConfirmationOutcome::AutoApprove
        );

        // Destructive NEVER auto-approves under Ask or Auto, even with allow_always!
        assert_eq!(
            evaluate_confirmation(
                ApprovalMode::Auto,
                RiskLevel::Destructive,
                "anyterm__run_command",
                Some("allow_always"),
                &full
            ),
            ConfirmationOutcome::RequireConfirmation {
                allow_always_eligible: false
            }
        );

        // Session deny_always blocks even Safe tools.
        assert!(matches!(
            evaluate_confirmation(
                ApprovalMode::Auto,
                RiskLevel::Safe,
                "anyterm__sftp_read",
                Some("deny_always"),
                &full
            ),
            ConfirmationOutcome::PolicyDenied {
                source: "session_rule",
                ..
            }
        ));

        // Additive capability_overrides take effect cleanly.
        let mut with_override = full.clone();
        with_override
            .capability_overrides
            .insert("sftp".into(), "deny".into());
        assert!(matches!(
            evaluate_confirmation(
                ApprovalMode::Auto,
                RiskLevel::Safe,
                "anyterm__sftp_list",
                None,
                &with_override
            ),
            ConfirmationOutcome::PolicyDenied {
                source: "capability_override",
                ..
            }
        ));
    }

    #[test]
    fn hard_command_policy_blocks_catastrophic_commands_regardless_of_mode() {
        let full = AiPermissionPolicy::from_level(AiAccessLevel::FullAccess);
        let cmd_policy = terminal_context::CommandPolicy::default();
        let (risk, outcome) = evaluate_command(
            "rm -rf /",
            &cmd_policy,
            ApprovalMode::Auto,
            "anyterm__run_command",
            Some("allow_always"),
            &full,
        );
        assert_eq!(risk, RiskLevel::Destructive);
        assert!(matches!(outcome, ConfirmationOutcome::HardDenied { .. }));
    }

    #[test]
    fn legacy_mcp_grant_migrates_losslessly() {
        let default = AiPermissionPolicy::from_level(AiAccessLevel::ReadOnly);
        let migrated = policy_from_legacy_mcp_grant(
            mcp_bridge::Grant {
                read_output: true,
                open_session: true,
                run_command: true,
            },
            &default,
        );
        assert!(migrated.mcp_read_output);
        assert!(migrated.mcp_open_session);
        assert!(migrated.mcp_run_command);
        assert!(migrated.assistant_enabled());
    }

    #[tokio::test]
    async fn pluggable_approver_and_caller_context_contract() {
        struct PolicyApprover;
        #[async_trait]
        impl Approver for PolicyApprover {
            async fn request_approval(&self, request: ApprovalRequest) -> ApprovalResolution {
                if request.risk_level == RiskLevel::Destructive {
                    ApprovalResolution::Deny
                } else {
                    ApprovalResolution::AllowOnce
                }
            }
        }
        let ctx = CallerContext {
            actor_kind: "assistant".into(),
            actor_name: "Terminal Assistant".into(),
            session_id: Some("thread-1".into()),
            approval_mode: ApprovalMode::Ask,
            target_id: Some("host-1".into()),
            target_label: Some("ops@host-1:22".into()),
        };
        let entry = ctx.audit_entry(
            "anyterm__run_command",
            "df -h",
            "safe",
            "auto_approved",
            Some(0),
            Some(12),
            None,
        );
        assert_eq!(entry.actor_kind, "assistant");
        assert_eq!(ctx.approval_mode, ApprovalMode::Ask);
        let approver = PolicyApprover;
        let decision = approver
            .request_approval(ApprovalRequest {
                tool_call_id: "tc-1".into(),
                tool_name: "anyterm__run_command".into(),
                risk_level: RiskLevel::Destructive,
                allow_always_eligible: false,
                target_label: "ops@host-1:22".into(),
                summary: "rm /tmp/a".into(),
                arguments: json!({"command": "rm /tmp/a"}),
            })
            .await;
        assert_eq!(decision, ApprovalResolution::Deny);
    }
}
