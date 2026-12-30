use crate::{
    mcp_bridge, storage,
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

/// A shell can run arbitrary code even when the command resembles a diagnostic.
pub(crate) fn shell_risk(command: &str) -> RiskLevel {
    match terminal_context::classify_command_risk(command) {
        RiskLevel::Safe => RiskLevel::Elevated,
        risk => risk,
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
    let risk = if tool_name == crate::agent::RUN_COMMAND {
        shell_risk(command)
    } else {
        terminal_context::classify_command_risk(command)
    };
    if tool_name == crate::agent::RUN_COMMAND && !policy.allows_risk(risk) {
        return (
            risk,
            ConfirmationOutcome::PolicyDenied {
                reason: "Shell execution requires command access.".into(),
                source: "host_policy",
            },
        );
    }
    let session_rule =
        session_rule.filter(|r| tool_name != crate::agent::RUN_COMMAND || *r != "allow_always");
    let outcome = evaluate_confirmation(mode, risk, tool_name, session_rule, policy);
    (risk, outcome)
}

/// Missing hosts and malformed policies must not inherit broader defaults.
pub(crate) fn effective_policy_for_target(
    app: &AppHandle,
    connection_id: &str,
) -> Result<(Option<String>, Option<String>, AiPermissionPolicy), String> {
    storage::with(app, |store| {
        let defaults = store.get_assistant_config()?.permission_defaults;
        if connection_id == LOCAL_CONNECTION_ID {
            return Ok((Some("Local terminal".into()), None, defaults));
        }
        let host = store.host(connection_id)?;
        let policy = parse_policy(host.details.ai_permissions.as_deref())?.unwrap_or(defaults);
        Ok((Some(host.name), host.details.ai_prompt, policy))
    })
    .map_err(str::to_owned)
}

fn parse_policy(raw: Option<&str>) -> storage::Result<Option<AiPermissionPolicy>> {
    raw.map(|s| {
        serde_json::from_str::<AiPermissionPolicy>(s)
            .map(AiPermissionPolicy::normalized)
            .map_err(|_| "ASSISTANT_HOST_ACCESS_DENIED")
    })
    .transpose()
}

fn policy_from_legacy_mcp_grant(
    grant: mcp_bridge::Grant,
    default_policy: &AiPermissionPolicy,
) -> AiPermissionPolicy {
    let mut policy = default_policy.clone().normalized();
    if policy.access_level == AiAccessLevel::NoAccess {
        return policy;
    }
    // A stored all-false grant is an explicit revocation, including after normalization.
    policy.access_level = AiAccessLevel::Custom;
    policy.mcp_read_output = grant.read_output;
    policy.mcp_open_session = grant.open_session;
    policy.mcp_run_command = grant.run_command;
    policy.mcp_tools = grant.tools;
    policy
}

/// Project only explicitly granted capabilities. A built-in Assistant preset on
/// its own must never enable MCP for every saved host on upgrade.
fn inherited_grant(defaults: &AiPermissionPolicy) -> mcp_bridge::Grant {
    if defaults.access_level == AiAccessLevel::Custom {
        mcp_bridge::Grant::from_policy(defaults)
    } else {
        mcp_bridge::Grant::default()
    }
}

pub(crate) fn load_mcp_grants(
    app: &AppHandle,
    legacy: &BTreeMap<String, mcp_bridge::Grant>,
) -> storage::Result<BTreeMap<String, mcp_bridge::Grant>> {
    storage::with(app, |store| resolve_mcp_grants(store, legacy))
}

pub(crate) fn resolve_mcp_grants(
    store: &storage::Storage,
    legacy: &BTreeMap<String, mcp_bridge::Grant>,
) -> storage::Result<BTreeMap<String, mcp_bridge::Grant>> {
    let defaults = store.get_assistant_config()?.permission_defaults;
    let mut resolved = BTreeMap::new();
    for host in store.hosts()? {
        if host.details.repair_issue.is_some() {
            continue;
        }
        let policy = parse_policy(host.details.ai_permissions.as_deref())?;
        let grant = if let Some(policy) = policy {
            mcp_bridge::Grant::from_policy(&policy)
        } else if let Some(&old) = legacy.get(&host.id) {
            let migrated = policy_from_legacy_mcp_grant(old, &defaults);
            let raw = serde_json::to_string(&migrated).map_err(|_| "MCP_SAVE_FAILED")?;
            store.update_host_ai_permissions(&host.id, Some(&raw))?;
            mcp_bridge::Grant::from_policy(&migrated)
        } else {
            inherited_grant(&defaults)
        };
        if grant != mcp_bridge::Grant::default() {
            resolved.insert(host.id, grant);
        }
    }
    Ok(resolved)
}

/// Write only grants the user changed, so toggling the bridge never freezes
/// inherited defaults or rewrites unrelated hosts.
pub(crate) fn sync_mcp_grants_to_hosts(
    app: &AppHandle,
    before: &BTreeMap<String, mcp_bridge::Grant>,
    after: &BTreeMap<String, mcp_bridge::Grant>,
) -> storage::Result<()> {
    storage::with(app, |store| {
        let defaults = store.get_assistant_config()?.permission_defaults;
        let mut updates = Vec::new();
        for host in store.hosts()? {
            let grant = after.get(&host.id).copied().unwrap_or_default();
            if host.details.repair_issue.is_some() {
                if grant != mcp_bridge::Grant::default() {
                    return Err("MCP_ACCESS_DENIED");
                }
                continue;
            }
            if before.get(&host.id).copied().unwrap_or_default() == grant {
                continue;
            }
            let policy = parse_policy(host.details.ai_permissions.as_deref())?
                .unwrap_or_else(|| defaults.clone());
            let updated = policy_from_legacy_mcp_grant(grant, &policy);
            if mcp_bridge::Grant::from_policy(&updated) != grant {
                return Err("MCP_ACCESS_DENIED");
            }
            updates.push((
                host.id,
                serde_json::to_string(&updated).map_err(|_| "MCP_SAVE_FAILED")?,
            ));
        }
        let tx = store.db.transaction().map_err(|_| "MCP_SAVE_FAILED")?;
        for (id, raw) in updates {
            tx.execute(
                "UPDATE connections SET ai_permissions=?1, revision=revision+1, updated_at=unixepoch() WHERE id=?2 AND protocol='ssh'",
                [&raw, &id],
            )
            .map_err(|_| "MCP_SAVE_FAILED")?;
        }
        tx.commit().map_err(|_| "MCP_SAVE_FAILED")
    })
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
    run_channel(
        sessions,
        is_target,
        &|| std::future::ready(is_allowed()),
        session_id,
        command,
        cancel,
        timeout_secs.clamp(5, 120),
        redact_secrets,
        None,
    )
    .await
}

pub(crate) const DISCONNECTED: &str = "The terminal is no longer connected.";
pub(crate) const REVOKED: &str = "Host access was revoked.";

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_channel<F: std::future::Future<Output = bool> + Send>(
    sessions: &SshSessions,
    is_target: &(impl Fn(&crate::SshSession) -> bool + Sync),
    is_allowed: &(impl Fn() -> F + Sync),
    session_id: &str,
    command: &str,
    cancel: &watch::Receiver<bool>,
    timeout_secs: u64,
    redact_secrets: bool,
    progress: Option<&crate::jobs::Progress>,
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
            .ok_or(DISCONNECTED)?
    };
    let check_access =
        || async {
            let allowed = is_allowed().await;
            let connected =
                !handle.is_closed()
                    && sessions.0.lock().await.get(session_id).is_some_and(|s| {
                        std::sync::Arc::ptr_eq(&s.handle, &handle) && is_target(s)
                    });
            if !connected {
                Err(DISCONNECTED.to_owned())
            } else if !allowed {
                Err(REVOKED.to_owned())
            } else {
                Ok(())
            }
        };
    let mut cancel_rx = cancel.clone();
    let mut channel = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|stopped| *stopped) => return Err("cancelled".into()),
        opened = tokio::time::timeout(Duration::from_secs(5), handle.channel_open_session()) => {
            opened.map_err(|_| "Opening an SSH execution channel timed out.")?
                .map_err(|_| if handle.is_closed() { DISCONNECTED } else { "Could not open an SSH execution channel." })?
        }
    };
    let access = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|stopped| *stopped) => Err("cancelled".into()),
        result = check_access() => result,
    };
    if let Err(reason) = access {
        let _ = tokio::time::timeout(Duration::from_millis(150), channel.close()).await;
        return Err(reason);
    }
    let exec_timeout = Duration::from_secs(timeout_secs);
    let result: Result<(String, Option<u32>), String> = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|stopped| *stopped) => Err("cancelled".into()),
        reason = async {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                if let Err(reason) = check_access().await { break reason; }
            }
        } => Err(reason),
        res = tokio::time::timeout(exec_timeout, async {
            channel
                .exec(true, command)
                .await
                .map_err(|_| "SSH rejected the approved command.".to_owned())?;
            channel
                .eof()
                .await
                .map_err(|_| "SSH execution channel closed.".to_owned())?;
            let output = progress.map(|p| p.output.clone()).unwrap_or_default();
            let mut status = None;
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                        output.append(&data);
                        if let Some(p) = progress {p.add(data.len());}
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
    let should_signal = matches!(&result, Err(e) if e == "cancelled" || e.contains("timed out") || e == REVOKED || e == DISCONNECTED);
    let _ = tokio::time::timeout(Duration::from_millis(150), async {
        if should_signal {
            let _ = channel.signal(Sig::TERM).await;
        }
        channel.close().await
    })
    .await;
    if progress.is_some() && handle.is_closed() && !matches!(result, Ok((_, Some(_)))) {
        return Err(DISCONNECTED.into());
    }
    let (output_text, exit_status) = result?;
    // A final message may arrive between periodic checks.
    check_access().await?;
    if *cancel.borrow() {
        return Err("cancelled".into());
    }
    let duration_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    Ok(json!({
        "output": output_text,
        "exit_status": exit_status,
        "duration_ms": duration_ms,
    }))
}

/// Record an immutable audit entry in `data-studio-agent`'s `agent_audit_log`.
pub(crate) async fn record_audit(db: &AgentDb, mut entry: AuditLogEntry) {
    // History records the capability and outcome. Free-form commands, paths
    // and transport errors belong only in the initiating interactive view.
    entry.command_or_summary = entry.tool_name.clone();
    if entry.error.is_some() {
        entry.error = Some("Operation did not complete".into())
    }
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
    fn direct_and_agent_commands_use_the_same_read_only_gate() {
        let policy = terminal_context::CommandPolicy::default();
        let read_only = AiPermissionPolicy::from_level(AiAccessLevel::ReadOnly);
        for cmd in [
            "pwd",
            "ls",
            "git branch release-test",
            "sort -o report.txt data.txt",
            "sort /O out data",
            "git tag v1",
            "date -s now",
        ] {
            for mode in [ApprovalMode::Ask, ApprovalMode::Auto] {
                let (_, outcome) = evaluate_command(
                    cmd,
                    &policy,
                    mode,
                    crate::agent::RUN_COMMAND,
                    Some("allow_always"),
                    &read_only,
                );
                assert!(
                    matches!(outcome, ConfirmationOutcome::PolicyDenied { .. }),
                    "{cmd}"
                );
            }
            let (_, outcome) = evaluate_command(
                cmd,
                &policy,
                ApprovalMode::Ask,
                crate::agent::RUN_COMMAND,
                None,
                &AiPermissionPolicy::default(),
            );
            assert!(
                matches!(outcome, ConfirmationOutcome::RequireConfirmation { .. }),
                "{cmd}"
            );
        }
    }

    #[test]
    fn legacy_mcp_grant_migrates_losslessly() {
        let default = AiPermissionPolicy::from_level(AiAccessLevel::ReadOnly);
        let migrated = policy_from_legacy_mcp_grant(
            mcp_bridge::Grant {
                read_output: true,
                open_session: true,
                run_command: true,
                ..Default::default()
            },
            &default,
        );
        assert!(migrated.mcp_read_output);
        assert!(migrated.mcp_open_session);
        assert!(migrated.mcp_run_command);
        assert!(migrated.assistant_enabled());
    }

    #[test]
    fn revoked_grants_survive_json_reload_and_do_not_enable_the_assistant() {
        let defaults = AiPermissionPolicy::default();
        let migrated = policy_from_legacy_mcp_grant(mcp_bridge::Grant::default(), &defaults);
        let raw = serde_json::to_string(&migrated).unwrap();
        let restored = parse_policy(Some(&raw)).unwrap().unwrap();
        assert_eq!(
            mcp_bridge::Grant::from_policy(&restored),
            mcp_bridge::Grant::default()
        );
        assert_eq!(inherited_grant(&defaults), mcp_bridge::Grant::default());
        let disabled = AiPermissionPolicy::from_level(AiAccessLevel::NoAccess);
        let old = mcp_bridge::Grant {
            run_command: true,
            ..Default::default()
        };
        assert_eq!(policy_from_legacy_mcp_grant(old, &disabled), disabled);
        assert_eq!(inherited_grant(&disabled), mcp_bridge::Grant::default());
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
