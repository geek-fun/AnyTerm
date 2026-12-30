use crate::tasks::{Phase, Target, Tasks, Ticket};
use crate::{
    agent, ai_permissions, hosts, monitoring, port_forwarding, sftp, terminal_context, SshSessions,
};
use axum::{
    extract::{Request, State as HttpState},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response as HttpResponse},
    routing::post,
    Json, Router,
};
use data_studio_agent::mcp_bridge_auth::{
    self, constant_time_eq, generate_token, is_valid_loopback_host,
};
#[cfg(any(test, not(target_env = "ohos")))]
use data_studio_agent::mcp_bridge_auth::{clear_discovery_file, write_discovery_file};
use data_studio_agent::storage::db::AgentDb;
use data_studio_agent::traits::AuditLogEntry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
#[cfg(any(test, not(target_env = "ohos")))]
use std::path::Path;
use std::{
    collections::{BTreeMap, BTreeSet},
    net::Ipv4Addr,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::StoreExt;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};
#[cfg(test)]
use uuid::Uuid;

#[cfg(any(test, target_env = "ohos"))]
mod http;

#[cfg(target_env = "ohos")]
#[tauri::command]
pub(crate) async fn copy_mcp_token(
    app: AppHandle,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    crate::storage::blocking(app, |s| s.require_unlocked()).await?;
    if !crate::ohos::foreground() {
        return Err("MCP_INACTIVE".into());
    }
    let token = {
        let inner = runtime.inner.lock().map_err(|_| "MCP_INACTIVE")?;
        inner
            .server
            .as_ref()
            .filter(|_| inner.access.enabled)
            .ok_or("MCP_INACTIVE")?
            .token
            .clone()
    };
    crate::ohos::copy_token(token).await
}

const PORT: u16 = 9122;
const ACCESS_STORE: &str = ".mcp.st";
const REVIEW_TIMEOUT: Duration = Duration::from_secs(22);
const CHANGE_EVENT: &str = "mcp-state-changed";
const LIST: &str = "anyterm__list_connections";
const OPEN: &str = "anyterm__open_session";
const READ: &str = "anyterm__read_terminal_output";
const RUN: &str = "anyterm__run_command";
const SFTP_LIST: &str = "anyterm__sftp_list";
const SFTP_READ: &str = "anyterm__sftp_read";
const SFTP_WRITE: &str = "anyterm__sftp_write";
const HOST_RESOURCES: &str = "anyterm__host_resources";
const LIST_FORWARDING: &str = "anyterm__list_forwarding_rules";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Grant {
    pub read_output: bool,
    pub open_session: bool,
    pub run_command: bool,
    #[serde(flatten)]
    pub tools: terminal_context::McpTools,
}

impl Grant {
    pub(crate) fn from_policy(p: &terminal_context::AiPermissionPolicy) -> Self {
        if p.access_level == terminal_context::AiAccessLevel::NoAccess {
            return Self::default();
        }
        let allowed = |name| match p.capability_override(name) {
            _ if p.access_level == terminal_context::AiAccessLevel::ReadOnly
                && matches!(name, RUN | OPEN | SFTP_WRITE) =>
            {
                false
            }
            Some("deny") => false,
            Some("ask") => matches!(name, RUN | OPEN | SFTP_WRITE | HOST_RESOURCES),
            _ => true,
        };
        Self {
            read_output: p.mcp_read_output && allowed(READ),
            open_session: p.mcp_open_session && allowed(OPEN),
            run_command: p.mcp_run_command && allowed(RUN),
            tools: terminal_context::McpTools {
                sftp_list: p.mcp_tools.sftp_list && allowed(SFTP_LIST),
                sftp_read: p.mcp_tools.sftp_read && allowed(SFTP_READ),
                sftp_write: p.mcp_tools.sftp_write && allowed(SFTP_WRITE),
                host_resources: p.mcp_tools.host_resources && allowed(HOST_RESOURCES),
                list_forwarding_rules: p.mcp_tools.list_forwarding_rules
                    && allowed(LIST_FORWARDING),
            },
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Access {
    enabled: bool,
    hosts: BTreeMap<String, Grant>,
}

impl Access {
    fn shareable(&self, host_id: &str) -> bool {
        [READ, SFTP_LIST, SFTP_READ, SFTP_WRITE, HOST_RESOURCES]
            .iter()
            .any(|name| self.allows(name, host_id))
    }

    fn allows(&self, name: &str, id: &str) -> bool {
        if !self.enabled {
            return false;
        }
        self.hosts.get(id).is_some_and(|grant| match name {
            READ => grant.read_output,
            SFTP_LIST => grant.tools.sftp_list,
            SFTP_READ => grant.tools.sftp_read,
            SFTP_WRITE => grant.tools.sftp_write,
            HOST_RESOURCES => grant.tools.host_resources,
            LIST_FORWARDING => grant.tools.list_forwarding_rules,
            OPEN => grant.open_session,
            RUN => grant.run_command,
            LIST => *grant != Grant::default(),
            _ => false,
        })
    }
}

struct Server {
    port: u16,
    token: String,
    task: JoinHandle<()>,
}

#[derive(Default)]
pub(crate) struct Runtime {
    update: tokio::sync::Mutex<()>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    access: Access,
    server: Option<Server>,
    shared: BTreeMap<String, String>,
    pending: BTreeMap<String, Pending>,
    revision: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RequestView {
    target: Target,
    expires_at: u64,
    id: String,
    name: String,
    client: String,
    connection_id: String,
    host_label: String,
    session_id: Option<String>,
    command: Option<String>,
    background: bool,
    file_write: Option<Value>,
}

impl Inner {
    fn session_allowed(&self, tool: &str, host_id: &str, session: Option<&str>) -> bool {
        !matches!(
            tool,
            READ | SFTP_LIST | SFTP_READ | SFTP_WRITE | HOST_RESOURCES
        ) || session.is_some_and(|id| self.shared.get(id).is_some_and(|host| host == host_id))
    }

    fn update_grants(&mut self, app: &AppHandle, access: Access) {
        let tasks = app.state::<Tasks>();
        if !access.enabled {
            tasks.revoke_mcp(None, None);
        } else {
            for (host, grant) in &self.access.hosts {
                if access.hosts.get(host) != Some(grant) {
                    tasks.revoke_mcp(Some(host), None);
                }
            }
        }
        self.replace_access(access);
        self.pending.retain(|_, p| p.ticket.active());
    }
    fn replace_access(&mut self, access: Access) {
        self.shared.retain(|_, host| {
            access.shareable(host) && access.hosts.get(host) == self.access.hosts.get(host)
        });
        self.pending.retain(|_, pending| {
            let view = &pending.view;
            access.allows(&view.name, &view.connection_id)
                && (view.name != SFTP_WRITE
                    || view
                        .session_id
                        .as_ref()
                        .is_some_and(|id| self.shared.get(id) == Some(&view.connection_id)))
        });
        self.access = access;
    }
}

struct Pending {
    ticket: Ticket,
    view: RequestView,
    decision: oneshot::Sender<Option<String>>,
    audit: AuditEntry,
}

struct PendingGuard {
    app: AppHandle,
    id: String,
    audit: AuditEntry,
    unresolved: ReviewDecision,
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let state = self.app.state::<Runtime>();
        let removed = state.inner.lock().unwrap().pending.remove(&self.id);
        if let Err(error) = self.audit.end_review(self.unresolved) {
            log::error!("Could not close the AnyTerm MCP review: {error}");
        }
        if removed.is_some() {
            changed(&self.app);
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Status {
    revision: u64,
    access: Access,
    port: Option<u16>,
    shared: BTreeSet<String>,
    requests: Vec<RequestView>,
}

#[derive(Deserialize)]
struct Invocation {
    name: String,
    connection_id: Option<String>,
    #[serde(default)]
    args: Value,
}

#[derive(Serialize)]
struct Response {
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

impl Response {
    fn ok(data: Value) -> Self {
        Self {
            status: 200,
            data: Some(data),
            message: None,
        }
    }

    fn error(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            data: None,
            message: Some(message.into()),
        }
    }
}

fn changed(app: &AppHandle) {
    app.state::<Runtime>().inner.lock().unwrap().revision += 1;
    let _ = app.emit(CHANGE_EVENT, ());
}

fn has_valid_loopback_host(headers: &HeaderMap, port: u16) -> bool {
    let hosts: Option<Vec<&str>> = headers
        .get_all(header::HOST)
        .iter()
        .map(|value| value.to_str().ok())
        .collect();
    hosts
        .as_deref()
        .is_some_and(|list| is_valid_loopback_host(list, port))
}

async fn guard_local_request(
    HttpState(port): HttpState<u16>,
    req: Request,
    next: Next,
) -> HttpResponse {
    if req.headers().contains_key(header::ORIGIN) || !has_valid_loopback_host(req.headers(), port) {
        let mut response = StatusCode::FORBIDDEN.into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return response;
    }
    let mut response = next.run(req).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn is_authenticated(inner: &Inner, headers: &HeaderMap) -> bool {
    let token = mcp_bridge_auth::extract_bearer_token(
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
    );
    inner.access.enabled
        && !headers.contains_key(header::ORIGIN)
        && inner.server.as_ref().is_some_and(|server| {
            has_valid_loopback_host(headers, server.port)
                && token.is_some_and(|candidate| constant_time_eq(&server.token, candidate))
        })
}

fn grants_request(
    inner: &Inner,
    headers: &HeaderMap,
    tool: &str,
    host_id: &str,
    session: Option<&str>,
) -> bool {
    is_authenticated(inner, headers)
        && inner.access.allows(tool, host_id)
        && inner.session_allowed(tool, host_id, session)
}

pub(crate) fn catalog() -> Vec<Value> {
    vec![
        json!({
            "name": LIST,
            "description": "List approved saved SSH hosts and their opaque connection IDs.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {}, "required": [], "additionalProperties": false}
        }),
        json!({
            "name": OPEN,
            "description": "Open a terminal for an approved host. Waits for approval in AnyTerm.",
            "metadata": {"riskLevel": "elevated"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}}, "required": ["connection_id"], "additionalProperties": false}
        }),
        json!({
            "name": READ,
            "description": "Read recent redacted output from a terminal explicitly shared in AnyTerm.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}}, "required": ["connection_id", "session_id"], "additionalProperties": false}
        }),
        json!({
            "name": RUN,
            "description": "Request execution of one command in an active SSH connection. An operator must approve the exact command in AnyTerm.",
            "metadata": {"riskLevel": "destructive"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}, "command": {"type": "string"}, "background":{"type":"boolean","description":"Return a job_id after approval. Runs until SSH disconnect or 24 hours."}}, "required": ["connection_id", "session_id", "command"], "additionalProperties": false}
        }),
        json!({
            "name": crate::jobs::JOB,
            "description": "Read recent redacted output or cancel a job started by this client in this SSH session.",
            "metadata": {"riskLevel":"elevated"},
            "inputSchema": {"type":"object","properties":{"connection_id":{"type":"string"},"session_id":{"type":"string"},"job_id":{"type":"string"},"action":{"type":"string","enum":["status","cancel"]}},"required":["connection_id","session_id","job_id","action"],"additionalProperties":false}
        }),
        json!({
            "name": SFTP_LIST,
            "description": "List files and directories over SFTP for an explicitly shared SSH session.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}, "path": {"type": "string"}}, "required": ["connection_id", "session_id"], "additionalProperties": false}
        }),
        json!({
            "name": SFTP_READ,
            "description": "Read a bounded redacted UTF-8 text file over SFTP for an explicitly shared SSH session.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}, "path": {"type": "string"}}, "required": ["connection_id", "session_id", "path"], "additionalProperties": false}
        }),
        json!({
            "name": SFTP_WRITE,
            "description": "Create a UTF-8 file or replace it with the exact revision returned by sftp_read (64 KiB maximum). Requires a shared tab and operator approval.",
            "metadata": {"riskLevel": "elevated"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}, "path": {"type": "string"}, "content": {"type": "string"}, "revision": {"type": "string"}}, "required": ["connection_id", "session_id", "path", "content"], "additionalProperties": false}
        }),
        json!({
            "name": HOST_RESOURCES,
            "description": "Sample CPU, memory, disk, uptime, latency, and network telemetry on an explicitly shared SSH session.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}, "session_id": {"type": "string"}}, "required": ["connection_id", "session_id"], "additionalProperties": false}
        }),
        json!({
            "name": LIST_FORWARDING,
            "description": "List saved and active port-forwarding rules for an approved host.",
            "metadata": {"riskLevel": "safe"},
            "inputSchema": {"type": "object", "properties": {"connection_id": {"type": "string"}}, "required": ["connection_id"], "additionalProperties": false}
        }),
    ]
}

#[cfg(not(target_env = "ohos"))]
async fn tools(
    HttpState(app): HttpState<AppHandle>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let state = app.state::<Runtime>();
    if !is_authenticated(&state.inner.lock().unwrap(), &headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Json(json!({"tools": catalog(), "connections": []})))
}

#[cfg(any(test, not(target_env = "ohos")))]
async fn health() -> Json<Value> {
    Json(json!({"status":"ok", "app":"anyterm"}))
}

fn header_value(headers: &HeaderMap, key: &str, max: usize) -> String {
    headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max)
        .collect()
}

async fn invoke(
    HttpState(app): HttpState<AppHandle>,
    headers: HeaderMap,
    Json(input): Json<Invocation>,
) -> Json<Response> {
    let state = app.state::<Runtime>();
    if !is_authenticated(&state.inner.lock().unwrap(), &headers) {
        return Json(Response::error(
            403,
            "AnyTerm client access is disabled or unauthorized.",
        ));
    }
    let client = header_value(&headers, "x-data-studio-client", 100);
    let client_id = header_value(&headers, "x-data-studio-session", 100);
    if !matches!(
        input.name.as_str(),
        LIST | OPEN
            | RUN
            | READ
            | SFTP_LIST
            | SFTP_READ
            | SFTP_WRITE
            | HOST_RESOURCES
            | LIST_FORWARDING
            | crate::jobs::JOB
    ) {
        return Json(Response::error(400, "Unsupported operation."));
    }
    if client.trim().is_empty()
        || client_id.trim().is_empty()
        || ["x-data-studio-client", "x-data-studio-session"]
            .iter()
            .any(|k| {
                headers.get_all(*k).iter().count() != 1
                    || headers.get(*k).is_none_or(|h| {
                        h.as_bytes().len() > 100 || h.as_bytes().iter().any(u8::is_ascii_control)
                    })
            })
    {
        return Json(Response::error(
            403,
            "An identified client session is required.",
        ));
    }
    let Ok(audit) = begin_audit(&app, &input, &client, &client_id).await else {
        return Json(Response::error(
            503,
            "The AnyTerm request history is unavailable.",
        ));
    };
    let still_authorized = is_authenticated(&state.inner.lock().unwrap(), &headers);
    let response = if still_authorized {
        tracked_dispatch(&app, &state, &headers, &input, &client, &client_id, &audit).await
    } else {
        Response::error(403, "AnyTerm client access changed during the request.")
    };
    if audit.finish(response.status).is_err() {
        log::error!("Could not record the AnyTerm MCP request outcome");
    }
    // Mirror every MCP invocation into the unified immutable `agent_audit_log`.
    let risk_level = match input.name.as_str() {
        RUN => input
            .args
            .get("command")
            .and_then(Value::as_str)
            .map(|c| terminal_context::risk_level_str(ai_permissions::shell_risk(c)))
            .unwrap_or("destructive"),
        OPEN | SFTP_WRITE | crate::jobs::JOB => "elevated",
        _ => "safe",
    };
    let summary = input
        .args
        .get("command")
        .or_else(|| input.args.get("path"))
        .and_then(Value::as_str)
        .map(terminal_context::redact)
        .unwrap_or_else(|| input.name.clone());
    let target_label = input
        .connection_id
        .as_deref()
        .and_then(|id| hosts::review_identity(&app, id).ok())
        .map(|id| id.label());
    let decision = if response.status == 200 {
        "approved"
    } else if response.status == 403 {
        "denied"
    } else {
        "failed"
    };
    let exit_status = response
        .data
        .as_ref()
        .and_then(|d| d.get("exit_status"))
        .and_then(Value::as_i64);
    let duration_ms = response
        .data
        .as_ref()
        .and_then(|d| d.get("duration_ms"))
        .and_then(Value::as_i64);
    ai_permissions::record_audit(
        &audit.db,
        AuditLogEntry {
            id: String::new(),
            timestamp_ms: 0,
            actor_kind: "mcp".into(),
            actor_name: if client.is_empty() {
                "External MCP Client".into()
            } else {
                terminal_context::redact(&client)
            },
            target_id: input.connection_id.clone(),
            target_label,
            session_id: input
                .args
                .get("session_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            tool_name: input.name.clone(),
            command_or_summary: summary,
            risk_level: risk_level.into(),
            decision: decision.into(),
            exit_status,
            duration_ms,
            error: response.message.clone(),
        },
    )
    .await;
    Json(response)
}

fn job_request(
    headers: &HeaderMap,
    name: &str,
    args: &Value,
) -> Result<Option<crate::jobs::Owner>, &'static str> {
    if name == crate::jobs::JOB {
        crate::jobs::validate_action(args)?;
    } else if name != RUN || !crate::jobs::background(args, false)? {
        return Ok(None);
    }
    let identity = |key: &str| {
        headers
            .get(key)
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.trim().is_empty() && v.len() <= 100 && !v.chars().any(char::is_control))
            .map(str::to_owned)
            .ok_or("Background jobs require client and session headers.")
    };
    Ok(Some(crate::jobs::Owner::Mcp(
        identity("x-data-studio-client")?,
        identity("x-data-studio-session")?,
    )))
}

fn policy_allows_command(policy: &terminal_context::AiPermissionPolicy, cmd: &str) -> bool {
    Grant::from_policy(policy).run_command && policy.allows_risk(ai_permissions::shell_risk(cmd))
}

fn command_allowed(app: &AppHandle, id: &str, cmd: &str) -> bool {
    ai_permissions::effective_policy_for_target(app, id)
        .is_ok_and(|(_, _, policy)| policy_allows_command(&policy, cmd))
}

async fn tracked_dispatch(
    app: &AppHandle,
    state: &Runtime,
    headers: &HeaderMap,
    input: &Invocation,
    client: &str,
    client_id: &str,
    audit: &AuditEntry,
) -> Response {
    let name = input.name.as_str();
    let id = if name == LIST {
        ""
    } else {
        input.connection_id.as_deref().unwrap_or_default()
    };
    let session = input.args.get("session_id").and_then(Value::as_str);
    if name == HOST_RESOURCES
        && (!input.args.as_object().is_some_and(|obj| obj.len() == 1)
            || session.is_none_or(|s| s.trim().is_empty()))
    {
        return Response::error(400, "Resource checks accept only a session ID.");
    }
    if name != LIST
        && !grants_request(
            &state.inner.lock().unwrap(),
            headers,
            if name == crate::jobs::JOB { RUN } else { name },
            id,
            session,
        )
    {
        return Response::error(403, "Client access denied.");
    }
    let label = if name == LIST {
        String::new()
    } else {
        let Ok(host) = hosts::review_identity(app, id) else {
            return Response::error(403, "Target unavailable.");
        };
        host.label()
    };
    let Ok(target) = Target::capture(app, id, session, &label) else {
        return Response::error(403, "Target unavailable.");
    };
    let owner = crate::jobs::Owner::Mcp(client.to_owned(), client_id.to_owned());
    let Ok(ticket) = app.state::<Tasks>().start(owner, target, name, &input.args) else {
        return Response::error(403, "Client access revoked.");
    };
    let _guard = ticket.guard();
    if !matches!(name, RUN | OPEN | SFTP_WRITE | HOST_RESOURCES) && ticket.dispatch().is_err() {
        return Response::error(403, "Access revoked.");
    }
    let result = dispatch(app, state, headers, input, client, audit, &ticket).await;
    if result.status == 200 {
        let auth = {
            let inner = state.inner.lock().unwrap();
            if name == LIST {
                is_authenticated(&inner, headers)
            } else {
                grants_request(
                    &inner,
                    headers,
                    if name == crate::jobs::JOB { RUN } else { name },
                    id,
                    session,
                )
            }
        };
        if !auth || !ticket.releasable(app, name == RUN && input.args["background"] == true) {
            ticket.interrupted("revoked");
            return Response::error(403, "Access changed. Verify the outcome before retrying.");
        }
        if name != RUN || input.args["background"] != true {
            ticket.running(None);
            ticket.output();
            if name == RUN {
                let exit = result.data.as_ref().and_then(|d| d["exit_status"].as_i64());
                ticket.complete(exit);
                if exit.is_none() {
                    return Response::error(
                        409,
                        "Outcome unknown. Inspect the target before retrying.",
                    );
                }
            } else {
                ticket.finish(Phase::Succeeded, "response")
            }
        }
    } else if result.status == 403 {
        ticket.interrupted("denied")
    } else if matches!(name, RUN | SFTP_WRITE | OPEN) {
        ticket.interrupted("unconfirmed")
    } else {
        ticket.finish(Phase::Failed, "error")
    }
    result
}

async fn dispatch(
    app: &AppHandle,
    state: &Runtime,
    headers: &HeaderMap,
    input: &Invocation,
    client: &str,
    audit: &AuditEntry,
    ticket: &Ticket,
) -> Response {
    let name = input.name.as_str();
    if name == LIST {
        return match hosts::summaries(app) {
            Ok(hosts) => {
                let state = state.inner.lock().unwrap();
                if !is_authenticated(&state, headers) {
                    return Response::error(
                        403,
                        "AnyTerm client access changed during the request.",
                    );
                }
                let allowed: Vec<_> = hosts
                    .into_iter()
                    .filter(|host| state.access.allows(LIST, &host.id))
                    .collect();
                Response::ok(json!(allowed))
            }
            Err(_) => Response::error(500, "Could not load the saved hosts."),
        };
    }
    if !matches!(
        name,
        OPEN | READ
            | RUN
            | crate::jobs::JOB
            | SFTP_LIST
            | SFTP_READ
            | SFTP_WRITE
            | HOST_RESOURCES
            | LIST_FORWARDING
    ) {
        return Response::error(404, "Unknown AnyTerm capability.");
    }
    let Some(connection_id) = input.connection_id.as_deref() else {
        return Response::error(400, "connection_id is required.");
    };
    let owner = match job_request(headers, name, &input.args) {
        Ok(owner) => owner,
        Err(e) => return Response::error(400, e),
    };
    let session_id = input.args.get("session_id").and_then(Value::as_str);
    let is_granted = || {
        if !ticket.valid(app) {
            return false;
        }
        let inner = state.inner.lock().unwrap();
        grants_request(
            &inner,
            headers,
            if name == crate::jobs::JOB { RUN } else { name },
            connection_id,
            session_id,
        )
    };
    if !is_granted() {
        return Response::error(
            403,
            "This host or capability has not been granted access in AnyTerm.",
        );
    }
    let Ok(target) = hosts::review_identity(app, connection_id) else {
        return Response::error(404, "The approved host is no longer available.");
    };
    let sessions = app.state::<SshSessions>();
    let is_target = |session: &crate::SshSession| {
        session.connection_id == connection_id && session.host_identity == target
    };
    let still_same_host =
        || hosts::review_identity(app, connection_id).ok().as_ref() == Some(&target);

    if name == crate::jobs::JOB {
        let Some(owner) = owner else {
            return Response::error(400, "Missing job owner.");
        };
        if !ai_permissions::effective_policy_for_target(app, connection_id).is_ok_and(
            |(_, _, p)| {
                !matches!(
                    p.capability_override(crate::jobs::JOB),
                    Some("deny" | "ask")
                )
            },
        ) {
            return Response::error(403, "Job access revoked.");
        }
        let Some(id) = session_id else {
            return Response::error(400, "session_id is required.");
        };
        if !sessions.0.lock().await.get(id).is_some_and(is_target)
            || !is_granted()
            || !still_same_host()
        {
            return Response::error(403, "Job access revoked.");
        }
        return match app
            .state::<crate::jobs::Jobs>()
            .access(&owner, id, &input.args)
        {
            Ok(value) => Response::ok(value),
            Err(e) => Response::error(404, e),
        };
    }
    if name == LIST_FORWARDING {
        let changes = app.state::<port_forwarding::RuleChanges>();
        return match port_forwarding::list_rules_for_host(app, &changes, connection_id).await {
            Ok(rules) if is_granted() && still_same_host() => {
                Response::ok(json!({ "rules": rules }))
            }
            Ok(_) => Response::error(403, "Host access was revoked."),
            Err(error) => Response::error(500, error),
        };
    }

    if name != OPEN {
        let Some(session_id) = session_id else {
            return Response::error(400, "session_id is required.");
        };
        let output = sessions
            .0
            .lock()
            .await
            .get(session_id)
            .filter(|session| is_target(session))
            .map(|session| session.output.clone());
        let Some(output) = output else {
            return Response::error(404, "No active SSH session matches these identifiers.");
        };
        if name == READ {
            let excerpt = output.excerpt();
            if !is_granted() || !still_same_host() {
                return Response::error(403, "Terminal access was revoked.");
            }
            return Response::ok(json!({"output": excerpt}));
        }
        if name == SFTP_LIST {
            let path = input
                .args
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_owned);
            return match sftp::list_for_session(&sessions, connection_id, &target, session_id, path)
                .await
            {
                Ok(dir) if is_granted() && still_same_host() => Response::ok(json!(dir)),
                Ok(_) => Response::error(403, "Host access was revoked."),
                Err(error) => Response::error(409, error),
            };
        }
        if name == SFTP_READ {
            let Some(path) = input.args.get("path").and_then(Value::as_str) else {
                return Response::error(400, "path is required.");
            };
            return match sftp::read_text_for_session(
                &sessions,
                connection_id,
                &target,
                session_id,
                path,
            )
            .await
            {
                Ok(doc) if is_granted() && still_same_host() => {
                    ticket.remember_read(path, &doc);
                    Response::ok(json!({
                        "path": path,
                        "text": terminal_context::redact(&doc.text),
                        "revision": doc.revision,
                    }))
                }
                Ok(_) => Response::error(403, "Host access was revoked."),
                Err(error) => Response::error(409, error),
            };
        }
        if name == HOST_RESOURCES {
            let leased = ticket.diagnostic();
            if !leased {
                let view = RequestView {
                    id: ticket.request.clone(),
                    target: ticket.target.clone(),
                    expires_at: 0,
                    name: name.into(),
                    client: client.into(),
                    connection_id: connection_id.into(),
                    host_label: target.label(),
                    session_id: Some(session_id.into()),
                    command: None,
                    background: false,
                    file_write: None,
                };
                if let Err(e) = request_review(app, state, headers, view, audit, ticket).await {
                    return e;
                }
            }
            if !is_granted()
                || !still_same_host()
                || (leased && !ticket.diagnostic())
                || ticket.dispatch().is_err()
            {
                return Response::error(403, "Access changed.");
            }
            let (_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
            return match monitoring::sample_for_session(
                &sessions,
                connection_id,
                &target,
                session_id,
                &mut cancel_rx,
            )
            .await
            {
                Ok(sample)
                    if is_granted() && still_same_host() && (!leased || ticket.diagnostic()) =>
                {
                    Response::ok(json!(sample))
                }
                Ok(_) => Response::error(403, "Host access was revoked."),
                Err(error) => Response::error(409, error),
            };
        }
    }

    let command = input.args.get("command").and_then(Value::as_str);
    let command_policy = app.state::<terminal_context::CommandPolicy>();
    if name == RUN {
        let Some(cmd) = command else {
            return Response::error(400, "The command is invalid or blocked by AnyTerm.");
        };
        if command_policy.validate(cmd).is_err() {
            return Response::error(400, "The command is invalid or blocked by AnyTerm.");
        }
        // Enforce the host's AI permission risk tiers and capability overrides even if UI is bypassed.
        let permitted = command_allowed(app, connection_id, cmd);
        if !permitted {
            return Response::error(
                403,
                "This host's permission policy denies commands at this risk level.",
            );
        }
    }
    let file_write = if name == SFTP_WRITE {
        match sftp::FileWrite::parse(&input.args) {
            Ok(write) => Some(write),
            Err(error) => return Response::error(400, error),
        }
    } else {
        None
    };
    // Request review presents the actual endpoint. A saved host can be edited
    // while a confirmation is open, so its identity is checked again afterward.
    let background = owner.is_some();
    let request = RequestView {
        background,
        target: ticket.target.clone(),
        expires_at: 0,
        id: ticket.request.clone(),
        name: name.into(),
        client: client.into(),
        connection_id: connection_id.into(),
        host_label: target.label(),
        session_id: session_id.map(str::to_owned),
        command: command.filter(|_| name == RUN).map(str::to_owned),
        file_write: file_write.as_ref().map(|w| ticket.preview(&json!(w))),
    };
    let approved_id = match request_review(app, state, headers, request, audit, ticket).await {
        Ok(approved_id) => approved_id,
        Err(response) => return response,
    };
    if !is_granted()
        || !still_same_host()
        || (name == RUN && !command.is_some_and(|cmd| command_allowed(app, connection_id, cmd)))
    {
        return Response::error(403, "Host access changed during review.");
    }
    if ticket.dispatch().is_err() {
        return Response::error(403, "Approval is no longer valid.");
    }
    if name == OPEN {
        if ticket.await_terminal(&approved_id).is_err() {
            return Response::error(403, "Approval expired.");
        }
        let connected = tokio::time::timeout(Duration::from_secs(16), async {
            loop {
                if !is_granted() {
                    return false;
                }
                if sessions
                    .0
                    .lock()
                    .await
                    .get(&approved_id)
                    .is_some_and(&is_target)
                {
                    return is_granted() && still_same_host();
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .unwrap_or(false);
        return if connected {
            ticket.running(None);
            Response::ok(json!({"connection_id":connection_id, "session_id":approved_id}))
        } else {
            Response::error(409, "The approved terminal did not connect.")
        };
    }
    if session_id != Some(approved_id.as_str()) {
        return Response::error(400, "The approved terminal does not match the request.");
    }
    if let Some(write) = file_write {
        let path = write.path.clone();
        let sftp_runtime = app.state::<sftp::Runtime>();
        return match sftp::write_text_for_session(
            &sftp_runtime,
            &sessions,
            connection_id,
            &target,
            &approved_id,
            write,
            &|| is_granted() && still_same_host(),
        )
        .await
        {
            Ok(doc) => Response::ok(json!({ "path": path, "revision": doc.revision })),
            Err(error) => Response::error(409, error),
        };
    }
    let Some(command) = command else {
        return Response::error(400, "A command is required.");
    };
    let is_allowed = || {
        is_granted()
            && still_same_host()
            && command_policy.validate(command).is_ok()
            && command_allowed(app, connection_id, command)
    };
    if let Some(owner) = owner {
        let auth = headers.clone();
        let host = connection_id.to_owned();
        let id = approved_id.clone();
        let reviewed_command = command.to_owned();
        return match crate::jobs::start(
            app,
            owner,
            connection_id,
            &approved_id,
            target.clone(),
            command,
            ticket.clone(),
            move |app| {
                let state = app.state::<Runtime>();
                let granted =
                    grants_request(&state.inner.lock().unwrap(), &auth, RUN, &host, Some(&id));
                granted && command_allowed(app, &host, &reviewed_command)
            },
        )
        .await
        {
            Ok(value) => Response::ok(value),
            Err(e) => Response::error(409, e),
        };
    }
    ticket.running(None);
    match exec_approved(&sessions, &is_target, &is_allowed, &approved_id, command).await {
        Ok(data) => Response::ok(data),
        Err(error) => Response::error(409, error),
    }
}

async fn request_review(
    app: &AppHandle,
    state: &Runtime,
    headers: &HeaderMap,
    mut view: RequestView,
    audit: &AuditEntry,
    ticket: &Ticket,
) -> Result<String, Response> {
    ticket
        .waiting(REVIEW_TIMEOUT)
        .map_err(|_| Response::error(403, "Request expired."))?;
    view.expires_at = ticket
        .expires_at()
        .ok_or_else(|| Response::error(403, "Request expired."))?;
    let (decision, response) = oneshot::channel();
    let id = view.id.clone();
    {
        let mut inner = state.inner.lock().unwrap();
        if !ticket.active()
            || inner.pending.len() >= 16
            || !grants_request(
                &inner,
                headers,
                &view.name,
                &view.connection_id,
                view.session_id.as_deref(),
            )
        {
            return Err(Response::error(
                403,
                "This request cannot be reviewed in AnyTerm.",
            ));
        }
        audit
            .start_review()
            .map_err(|_| Response::error(503, "The AnyTerm request history is unavailable."))?;
        inner.pending.insert(
            id.clone(),
            Pending {
                ticket: ticket.clone(),
                view,
                decision,
                audit: audit.clone(),
            },
        );
    }
    let mut guard = PendingGuard {
        app: app.clone(),
        id,
        audit: audit.clone(),
        unresolved: ReviewDecision::Canceled,
    };
    changed(app);
    match tokio::time::timeout(REVIEW_TIMEOUT, response).await {
        Ok(Ok(Some(session_id))) => Ok(session_id),
        Ok(Ok(None)) => Err(Response::error(403, "The request was denied in AnyTerm.")),
        Ok(Err(_)) => Err(Response::error(403, "The request was canceled in AnyTerm.")),
        Err(_) => {
            ticket.finish(Phase::Expired, "timeout");
            guard.unresolved = ReviewDecision::TimedOut;
            Err(Response::error(403, "The request expired in AnyTerm."))
        }
    }
}

async fn exec_approved(
    sessions: &SshSessions,
    is_target: &(impl Fn(&crate::SshSession) -> bool + Sync),
    is_allowed: &(impl Fn() -> bool + Sync),
    session_id: &str,
    command: &str,
) -> Result<Value, String> {
    let (_tx, cancel_rx) = tokio::sync::watch::channel(false);
    ai_permissions::exec_ssh_command(
        sessions, is_target, is_allowed, session_id, command, &cancel_rx, 10, true,
    )
    .await
}

async fn start(app: &AppHandle) -> Result<Server, String> {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)).await {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| "MCP_START_FAILED")?,
    };
    let port = listener
        .local_addr()
        .map_err(|_| "MCP_START_FAILED")?
        .port();
    let token = generate_token();
    // Only the desktop stdio client needs a discovery file. HarmonyOS clients
    // receive the token explicitly and the local shell shares the app sandbox.
    #[cfg(not(target_env = "ohos"))]
    {
        let dir = app.path().app_data_dir().map_err(|_| "MCP_START_FAILED")?;
        write_discovery(&dir, port, &token)?;
    }
    #[cfg(target_env = "ohos")]
    let router = http::routes();
    #[cfg(not(target_env = "ohos"))]
    let router = Router::new()
        .route("/tools", post(tools))
        .route("/invoke", post(invoke))
        .route("/health", axum::routing::get(health));
    let router = router
        .layer(middleware::from_fn_with_state(port, guard_local_request))
        .with_state(app.clone());
    let task = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            log::error!("AnyTerm MCP bridge stopped: {error}");
        }
    });
    Ok(Server { port, token, task })
}

#[cfg(any(test, not(target_env = "ohos")))]
fn write_discovery(dir: &Path, port: u16, token: &str) -> Result<(), String> {
    write_discovery_file(dir, port, token).map_err(|_| "MCP_START_FAILED".into())
}

#[cfg(any(test, not(target_env = "ohos")))]
fn clear_discovery_in_dir(dir: &Path, port: u16, token: &str) {
    let _ = clear_discovery_file(dir, port, token);
}

#[cfg(not(target_env = "ohos"))]
fn clear_discovery(app: &AppHandle, port: u16, token: &str) {
    if let Ok(dir) = app.path().app_data_dir() {
        clear_discovery_in_dir(&dir, port, token);
    }
}

fn discard_server(_app: &AppHandle, server: Server) {
    server.task.abort();
    #[cfg(not(target_env = "ohos"))]
    clear_discovery(_app, server.port, &server.token);
}

fn status(runtime: &Runtime) -> Status {
    let inner = runtime.inner.lock().unwrap();
    Status {
        revision: inner.revision,
        access: inner.access.clone(),
        port: inner.server.as_ref().map(|s| s.port),
        shared: inner.shared.keys().cloned().collect(),
        requests: inner
            .pending
            .values()
            .map(|item| item.view.clone())
            .collect(),
    }
}

pub(crate) fn restore(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Runtime>();
        let _update = state.update.lock().await;
        if state.inner.lock().unwrap().server.is_some() {
            return;
        }
        let mut access: Access = app
            .store_builder(ACCESS_STORE)
            .disable_auto_save()
            .build()
            .ok()
            .and_then(|store| store.get("access"))
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        let Ok(grants) = ai_permissions::load_mcp_grants(&app, &access.hosts) else {
            log::error!("MCP permissions unavailable");
            return;
        };
        if !access.hosts.is_empty() && save_enabled(&app, access.enabled).is_err() {
            log::error!("Could not retire legacy MCP permissions");
            return;
        }
        access.hosts = grants;
        let server = if access.enabled {
            start(&app).await.ok()
        } else {
            None
        };
        let mut inner = state.inner.lock().unwrap();
        inner.access = Access {
            enabled: server.is_some(),
            ..access
        };
        inner.server = server;
        drop(inner);
        changed(&app);
    });
}

pub(crate) fn stop(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let mut inner = runtime.inner.lock().unwrap();
    inner.access.enabled = false;
    inner.pending.clear();
    inner.shared.clear();
    if let Some(server) = inner.server.take() {
        discard_server(app, server);
    }
    drop(inner);
    changed(app);
}

#[tauri::command]
pub(crate) fn get_mcp_state(runtime: State<'_, Runtime>) -> Status {
    status(&runtime)
}

#[tauri::command]
pub(crate) async fn save_mcp_access(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    access: Access,
) -> Result<Status, String> {
    let _update = runtime.update.lock().await;
    if access.hosts.len() > 1000 {
        return Err("MCP_ACCESS_INVALID".into());
    }
    let is_running = runtime.inner.lock().unwrap().server.is_some();
    let started = if access.enabled && !is_running {
        Some(start(&app).await?)
    } else {
        None
    };
    let previous = runtime.inner.lock().unwrap().access.clone();
    let save = (|| {
        if previous.enabled != access.enabled {
            save_enabled(&app, access.enabled)?;
        }
        if previous.hosts != access.hosts {
            ai_permissions::sync_mcp_grants_to_hosts(&app, &previous.hosts, &access.hosts)?;
        }
        ai_permissions::load_mcp_grants(&app, &BTreeMap::new())
    })();
    let hosts = match save {
        Ok(hosts) => hosts,
        Err(err) => {
            if let Some(server) = started {
                discard_server(&app, server);
            }
            return Err(err.to_owned());
        }
    };
    {
        let mut inner = runtime.inner.lock().unwrap();
        if let Some(server) = started {
            inner.server = Some(server);
        }
        if !access.enabled {
            if let Some(server) = inner.server.take() {
                discard_server(&app, server);
            }
        }
        inner.update_grants(
            &app,
            Access {
                enabled: access.enabled,
                hosts,
            },
        );
    }
    changed(&app);
    Ok(status(&runtime))
}

// The bridge store retains only the switch after the one-time grant migration.
fn save_enabled(app: &AppHandle, enabled: bool) -> crate::storage::Result<()> {
    let store = app
        .store_builder(ACCESS_STORE)
        .disable_auto_save()
        .build()
        .map_err(|_| "MCP_SAVE_FAILED")?;
    let previous = store.get("access");
    store.set("access", json!({"enabled": enabled, "hosts": {}}));
    if store.save().is_err() {
        if let Some(previous) = previous {
            store.set("access", previous);
        } else {
            store.delete("access");
        }
        return Err("MCP_SAVE_FAILED");
    }
    Ok(())
}

pub(crate) async fn refresh_grants(app: &AppHandle) {
    let state = app.state::<Runtime>();
    let _update = state.update.lock().await;
    let hosts = ai_permissions::load_mcp_grants(app, &BTreeMap::new()).unwrap_or_default();
    let mut inner = state.inner.lock().unwrap();
    let enabled = inner.access.enabled;
    inner.update_grants(app, Access { enabled, hosts });
    drop(inner);

    // Risk tiers are separate from the public grant switches. Never read storage under the bridge lock.
    let reviews = state
        .inner
        .lock()
        .unwrap()
        .pending
        .iter()
        .filter_map(|(id, p)| {
            Some((
                id.clone(),
                p.view.connection_id.clone(),
                p.view.command.clone()?,
            ))
        })
        .collect::<Vec<_>>();
    for (id, host, cmd) in reviews {
        if !command_allowed(app, &host, &cmd) {
            state.inner.lock().unwrap().pending.remove(&id);
        }
    }
    changed(app);
}

#[tauri::command]
pub(crate) async fn share_mcp_terminal(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    connection_id: String,
    session_id: String,
    shared: bool,
) -> Result<Status, String> {
    if shared {
        let identity = hosts::review_identity(&app, &connection_id)?;
        sessions
            .output(&connection_id, &identity, &session_id)
            .await?;
    }
    {
        let mut inner = runtime.inner.lock().unwrap();
        if shared {
            if !inner.access.shareable(&connection_id) {
                return Err("MCP_ACCESS_DENIED".into());
            }
            inner.shared.insert(session_id, connection_id);
        } else {
            inner.shared.remove(&session_id);
            app.state::<Tasks>().revoke_mcp(None, Some(&session_id));
            inner.pending.retain(|_, pending| pending.ticket.active());
        }
    }
    changed(&app);
    Ok(status(&runtime))
}

pub(crate) fn is_session_shared(app: &AppHandle, session_id: &str) -> bool {
    app.state::<Runtime>()
        .inner
        .lock()
        .unwrap()
        .shared
        .contains_key(session_id)
}

pub(crate) fn prune_requests(app: &AppHandle, unshare: bool) {
    let Some(state) = app.try_state::<Runtime>() else {
        return;
    };
    let mut inner = state.inner.lock().unwrap();
    inner.pending.retain(|_, pending| pending.ticket.active());
    if unshare {
        inner.shared.clear()
    }
    drop(inner);
    changed(app);
}
pub(crate) fn remove_session(app: &AppHandle, session_id: &str) {
    app.state::<Tasks>()
        .interrupt(Some(session_id), "disconnected");
    let runtime = app.state::<Runtime>();
    let mut inner = runtime.inner.lock().unwrap();
    let was_shared = inner.shared.remove(session_id).is_some();
    let before = inner.pending.len();
    inner
        .pending
        .retain(|_, request| request.view.session_id.as_deref() != Some(session_id));
    let updated = was_shared || inner.pending.len() != before;
    drop(inner);
    if updated {
        changed(app);
    }
}

#[tauri::command]
pub(crate) async fn resolve_mcp_request(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    id: String,
    approved_session_id: Option<String>,
    allow_diagnostics: Option<bool>,
) -> Result<(), String> {
    let ticket = runtime
        .inner
        .lock()
        .unwrap()
        .pending
        .get(&id)
        .map(|p| p.ticket.clone())
        .ok_or("MCP_REQUEST_EXPIRED")?;
    if !ticket.valid(&app) {
        ticket.interrupted("changed");
        prune_requests(&app, false);
        return Err("MCP_REQUEST_EXPIRED".into());
    }
    let pending = {
        let mut inner = runtime.inner.lock().unwrap();
        let pending = inner.pending.get(&id).ok_or("MCP_REQUEST_EXPIRED")?;
        if pending.decision.is_closed() {
            return Err("MCP_REQUEST_EXPIRED".into());
        }
        if approved_session_id.is_some() {
            let view = &pending.view;
            if !inner.access.allows(&view.name, &view.connection_id)
                || !inner.session_allowed(
                    &view.name,
                    &view.connection_id,
                    view.session_id.as_deref(),
                )
                || (matches!(view.name.as_str(), RUN | SFTP_WRITE | HOST_RESOURCES)
                    && view.session_id != approved_session_id)
            {
                return Err("MCP_REQUEST_EXPIRED".into());
            }
        }
        let decision = if approved_session_id.is_some() {
            ReviewDecision::Approved
        } else {
            ReviewDecision::Denied
        };
        if allow_diagnostics == Some(true)
            && (pending.view.name != HOST_RESOURCES || approved_session_id.is_none())
        {
            return Err("MCP_REQUEST_EXPIRED".into());
        }
        ticket.decide(&id, approved_session_id.is_some())?;
        // Record the operator's decision before the caller can open a terminal or execute.
        if !pending.audit.end_review(decision)? {
            return Err("MCP_REQUEST_EXPIRED".into());
        }
        if allow_diagnostics == Some(true) {
            ticket.allow_diagnostic()?
        }
        inner.pending.remove(&id).ok_or("MCP_REQUEST_EXPIRED")?
    };
    let result = pending
        .decision
        .send(approved_session_id)
        .map_err(|_| "MCP_REQUEST_EXPIRED".into());
    changed(&app);
    result
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditRow {
    time: i64,
    client: String,
    operation: String,
    connection_id: Option<String>,
    decision: String,
    status: u16,
}

#[derive(Clone, Copy)]
enum ReviewDecision {
    Approved,
    Denied,
    TimedOut,
    Canceled,
}

#[derive(Clone)]
struct AuditEntry {
    db: AgentDb,
    id: i64,
}

impl AuditEntry {
    fn start_review(&self) -> Result<(), String> {
        let connection = self.db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        let changed = connection
            .execute(
                "UPDATE mcp_audit_log SET decision = 'pending' WHERE id = ?1 AND decision = 'not_required'",
                [self.id],
            )
            .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        if changed == 0 {
            return Err("MCP_AUDIT_UNAVAILABLE".into());
        }
        Ok(())
    }

    fn end_review(&self, decision: ReviewDecision) -> Result<bool, String> {
        let decision = match decision {
            ReviewDecision::Approved => "approved",
            ReviewDecision::Denied => "denied",
            ReviewDecision::TimedOut => "timed_out",
            ReviewDecision::Canceled => "canceled",
        };
        let connection = self.db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        let changed = connection
            .execute(
                "UPDATE mcp_audit_log SET decision = ?1 WHERE id = ?2 AND decision = 'pending'",
                (decision, self.id),
            )
            .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        Ok(changed != 0)
    }

    fn finish(&self, status: u16) -> Result<(), String> {
        let connection = self.db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        connection
            .execute(
                "UPDATE mcp_audit_log SET status = ?1 WHERE id = ?2",
                (status, self.id),
            )
            .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
        Ok(())
    }
}

const AUDIT_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS mcp_audit_log (
    id INTEGER PRIMARY KEY, timestamp INTEGER NOT NULL, client TEXT NOT NULL, client_session TEXT NOT NULL,
    operation TEXT NOT NULL, connection_id TEXT, args_digest TEXT NOT NULL,
    status INTEGER NOT NULL, decision TEXT NOT NULL DEFAULT 'unrecorded'
)";

fn migrate_audit(db: &AgentDb) -> Result<(), String> {
    let connection = db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    connection
        .execute_batch(AUDIT_SCHEMA)
        .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    let has_decision: bool = connection
        .query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('mcp_audit_log') WHERE name = 'decision')", [], |row| row.get(0))
        .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    if !has_decision {
        connection
            .execute_batch(
                "ALTER TABLE mcp_audit_log ADD COLUMN decision TEXT NOT NULL DEFAULT 'unrecorded'",
            )
            .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    }
    Ok(())
}

async fn begin_audit(
    app: &AppHandle,
    input: &Invocation,
    client: &str,
    client_id: &str,
) -> Result<AuditEntry, String> {
    let runtime = app.state::<agent::Runtime>();
    let db = runtime.database(app).await?;
    insert_audit(db, input, client, client_id)
}

fn insert_audit(
    db: &AgentDb,
    input: &Invocation,
    client: &str,
    client_id: &str,
) -> Result<AuditEntry, String> {
    migrate_audit(db)?;
    let digest = format!("{:x}", Sha256::digest(input.args.to_string()));
    let client_id = format!("{:x}", Sha256::digest(client_id));
    let client = terminal_context::redact(client);
    let name: String = input.name.chars().take(128).collect();
    let target = input.connection_id.as_deref().filter(|id| id.len() <= 128);
    let connection = db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    connection.execute("INSERT INTO mcp_audit_log (timestamp, client, client_session, operation, connection_id, args_digest, status, decision)
      VALUES (unixepoch() * 1000, ?1, ?2, ?3, NULLIF(?4, ''), ?5, 0, 'not_required')",
      [&client, &client_id, &name, target.unwrap_or_default(), &digest]
    ).map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    Ok(AuditEntry {
        db: db.clone(),
        id: connection.last_insert_rowid(),
    })
}

#[tauri::command]
pub(crate) async fn get_mcp_audit(app: AppHandle) -> Result<Vec<AuditRow>, String> {
    let runtime = app.state::<agent::Runtime>();
    let db = runtime.database(&app).await?;
    read_audit(db)
}

fn read_audit(db: &AgentDb) -> Result<Vec<AuditRow>, String> {
    migrate_audit(db)?;
    let connection = db.0.lock().map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    let mut statement = connection.prepare("SELECT timestamp, client, operation, connection_id, decision, status FROM mcp_audit_log ORDER BY id DESC LIMIT 100")
        .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    let rows = statement
        .query_map([], |row| {
            Ok(AuditRow {
                time: row.get(0)?,
                client: row.get(1)?,
                operation: row.get(2)?,
                connection_id: row.get(3)?,
                decision: row.get(4)?,
                status: row.get(5)?,
            })
        })
        .map_err(|_| "MCP_AUDIT_UNAVAILABLE")?;
    rows.collect::<Result<_, _>>()
        .map_err(|_| "MCP_AUDIT_UNAVAILABLE".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn revoking_the_risk_tier_invalidates_an_approved_command() {
        let mut policy = terminal_context::AiPermissionPolicy::from_level(
            terminal_context::AiAccessLevel::Custom,
        );
        policy.mcp_run_command = true;
        policy.allow_safe = true;
        policy.allow_elevated = false;
        assert!(!policy_allows_command(&policy, "pwd"));
        policy.allow_elevated = true;
        assert!(policy_allows_command(&policy, "pwd"));
        policy.allow_elevated = false;
        assert!(!policy_allows_command(&policy, "pwd"));
        assert!(Grant::from_policy(&policy).run_command);
    }

    use super::*;
    use data_studio_agent::net::russh::ChannelMsg;

    #[test]
    fn audit_migration_preserves_history_and_records_decisions_independently() {
        let db = data_studio_agent::storage::db::open(Path::new(":memory:")).unwrap();
        db.0.lock()
            .unwrap()
            .execute_batch(
                "CREATE TABLE mcp_audit_log (
                    id INTEGER PRIMARY KEY, timestamp INTEGER NOT NULL, client TEXT NOT NULL,
                    client_session TEXT NOT NULL, operation TEXT NOT NULL, connection_id TEXT,
                    args_digest TEXT NOT NULL, status INTEGER NOT NULL
                );
                INSERT INTO mcp_audit_log VALUES (1, 1000, 'Legacy client', '', 'list', NULL, 'digest', 200);",
            )
            .unwrap();
        let legacy = read_audit(&db).unwrap();
        assert_eq!(legacy[0].client, "Legacy client");
        assert_eq!(legacy[0].decision, "unrecorded");
        assert_eq!(legacy[0].status, 200);

        let invocation = Invocation {
            name: RUN.into(),
            connection_id: Some("host-id".into()),
            args: json!({"command": "fixture command"}),
        };
        for (decision, expected, status) in [
            (ReviewDecision::Approved, "approved", 409),
            (ReviewDecision::Denied, "denied", 403),
            (ReviewDecision::TimedOut, "timed_out", 403),
            (ReviewDecision::Canceled, "canceled", 403),
        ] {
            let audit = insert_audit(&db, &invocation, "Fixture client", "client-session").unwrap();
            audit.start_review().unwrap();
            let rows = read_audit(&db).unwrap();
            assert_eq!((rows[0].decision.as_str(), rows[0].status), ("pending", 0));
            assert!(audit.end_review(decision).unwrap());
            assert!(!audit.end_review(ReviewDecision::Canceled).unwrap());
            audit.finish(status).unwrap();
            let rows = read_audit(&db).unwrap();
            assert_eq!(
                (rows[0].decision.as_str(), rows[0].status),
                (expected, status)
            );
        }
        let (session, digest): (String, String) = db
            .0
            .lock()
            .unwrap()
            .query_row(
                "SELECT client_session, args_digest FROM mcp_audit_log ORDER BY id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(session, format!("{:x}", Sha256::digest("client-session")));
        assert_eq!(
            digest,
            format!("{:x}", Sha256::digest(invocation.args.to_string()))
        );
    }

    #[test]
    fn background_job_requests_require_valid_flags_actions_and_owner_headers() {
        let mut headers = HeaderMap::new();
        let run = json!({"background":true});
        let status = json!({"job_id":"ticket", "action":"status"});
        assert!(job_request(&headers, RUN, &json!({"background":false}))
            .unwrap()
            .is_none());
        assert!(job_request(&headers, RUN, &json!({"background":"yes"})).is_err());
        assert!(job_request(&headers, RUN, &run).is_err());
        headers.insert("x-data-studio-client", "client".parse().unwrap());
        assert!(job_request(&headers, crate::jobs::JOB, &status).is_err());
        headers.insert("x-data-studio-session", "session".parse().unwrap());
        assert!(job_request(&headers, RUN, &run).unwrap().is_some());
        assert!(
            job_request(&headers, RUN, &run).unwrap()
                == job_request(&headers, crate::jobs::JOB, &status).unwrap()
        );
        assert!(job_request(
            &headers,
            crate::jobs::JOB,
            &json!({"job_id":"ticket", "action":"restart"})
        )
        .is_err());
    }

    #[test]
    fn legacy_grants_do_not_include_files_or_telemetry() {
        let mut access: Access = serde_json::from_value(json!({"enabled": true, "hosts": {"a": {"readOutput":true,"openSession":true,"runCommand":true}}})).unwrap();
        for name in [
            SFTP_LIST,
            SFTP_READ,
            SFTP_WRITE,
            HOST_RESOURCES,
            LIST_FORWARDING,
        ] {
            assert!(!access.allows(name, "a"));
        }
        let mut p = terminal_context::AiPermissionPolicy::from_level(
            terminal_context::AiAccessLevel::Custom,
        );
        p.mcp_tools.sftp_read = true;
        access.hosts.insert("a".into(), Grant::from_policy(&p));
        assert!(access.allows(SFTP_READ, "a"));
        assert!(!access.allows(SFTP_WRITE, "a"));
        p.capability_overrides.insert("sftp".into(), "deny".into());
        access.hosts.insert("a".into(), Grant::from_policy(&p));
        assert!(!access.allows(SFTP_READ, "a"));
        let mut inner = Inner {
            access,
            ..Default::default()
        };
        inner.shared.insert("tab".into(), "a".into());
        for tool in [READ, SFTP_LIST, SFTP_READ, SFTP_WRITE, HOST_RESOURCES] {
            assert!(!inner.session_allowed(tool, "a", None));
            assert!(!inner.session_allowed(tool, "a", Some("unshared")));
            assert!(!inner.session_allowed(tool, "other", Some("tab")));
            assert!(inner.session_allowed(tool, "a", Some("tab")));
        }
        inner.replace_access(Access::default());
        assert!(inner.shared.is_empty());
    }

    #[tokio::test]
    async fn local_client_auth_requires_opt_in_and_does_not_grant_host_access() {
        let mut inner = Inner {
            server: Some(Server {
                port: 9122,
                token: "fixture".into(),
                task: tokio::spawn(std::future::pending()),
            }),
            ..Inner::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "127.0.0.1:9122".parse().unwrap());
        headers.insert(header::AUTHORIZATION, "Bearer fixture".parse().unwrap());
        assert!(!is_authenticated(&inner, &headers));
        inner.access.enabled = true;
        assert!(is_authenticated(&inner, &headers));
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        assert!(!inner.access.allows(OPEN, "host-a"));
        headers.remove(header::AUTHORIZATION);
        assert!(!is_authenticated(&inner, &headers));
        inner.server.take().unwrap().task.abort();
    }

    #[tokio::test]
    async fn old_session_token_cannot_use_reenabled_host_grants() {
        let server = Server {
            port: 9122,
            token: "old-fixture".into(),
            task: tokio::spawn(std::future::pending()),
        };
        let mut inner = Inner {
            access: Access {
                enabled: true,
                hosts: BTreeMap::from([(
                    "host-a".into(),
                    Grant {
                        read_output: true,
                        ..Grant::default()
                    },
                )]),
            },
            server: Some(server),
            ..Inner::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "127.0.0.1:9122".parse().unwrap());
        headers.insert(header::AUTHORIZATION, "Bearer old-fixture".parse().unwrap());
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        inner.shared.insert("tab".into(), "host-a".into());
        assert!(grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-b",
            Some("tab")
        ));
        inner.access.enabled = false;
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        inner.server.as_mut().unwrap().token = "new-fixture".into();
        inner.access.enabled = true;
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        headers.insert(header::AUTHORIZATION, "Bearer new-fixture".parse().unwrap());
        assert!(grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        headers.insert(header::HOST, "LOCALHOST:9122".parse().unwrap());
        assert!(grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        headers.insert(header::HOST, "a1.rebind.test:9122".parse().unwrap());
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        headers.insert(header::HOST, "127.0.0.1:9122".parse().unwrap());
        headers.insert(header::ORIGIN, "https://fixture.example".parse().unwrap());
        assert!(!grants_request(
            &inner,
            &headers,
            READ,
            "host-a",
            Some("tab")
        ));
        inner.server.unwrap().task.abort();
    }

    #[tokio::test]
    async fn health_middleware_rejects_rebound_host_and_origin() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let router = Router::new()
            .route("/health", axum::routing::get(health))
            .layer(middleware::from_fn_with_state(port, guard_local_request));
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("http://127.0.0.1:{port}/health");

        let ok = client.get(&url).send().await.unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");

        let bad_host = client
            .get(&url)
            .header(header::HOST, format!("a1.rebind.test:{port}"))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

        let with_origin = client
            .get(&url)
            .header(header::ORIGIN, "http://evil.test")
            .send()
            .await
            .unwrap();
        assert_eq!(with_origin.status(), StatusCode::FORBIDDEN);

        task.abort();
    }

    #[test]
    fn write_discovery_sets_private_unix_permissions_and_clears_safely() {
        use data_studio_agent::mcp_bridge_auth::{read_discovery_file, DISCOVERY_FILE_NAME};

        let dir = std::env::temp_dir().join(format!("anyterm-mcp-perms-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mcp-port"), "9122").unwrap();
        std::fs::write(dir.join("mcp-token"), "a".repeat(64)).unwrap();

        let token_one = "a".repeat(64);
        let token_two = "b".repeat(64);
        write_discovery(&dir, 9122, &token_one).unwrap();
        assert!(!dir.join("mcp-port").exists());
        assert!(!dir.join("mcp-token").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let record_mode = std::fs::metadata(dir.join(DISCOVERY_FILE_NAME))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(record_mode, 0o600);
        }

        let ready = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                ready.wait();
                clear_discovery_in_dir(&dir, 9122, &token_one);
            });
            ready.wait();
            write_discovery(&dir, 9122, &token_two).unwrap();
        });
        let saved = read_discovery_file(&dir).unwrap();
        assert_eq!(saved.port, 9122);
        assert_eq!(saved.token, token_two);

        clear_discovery_in_dir(&dir, 9122, &token_two);
        assert!(!dir.join(DISCOVERY_FILE_NAME).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[ignore = "requires a local Linux SSH fixture"]
    async fn approved_command_uses_the_existing_host_session_and_leaves_its_pty_usable() {
        use crate::{connect_authenticated, AuthArgs, SshSession};
        use std::sync::Arc;

        let port = std::env::var("ANYTERM_TEST_SSH_PORT")
            .unwrap()
            .parse()
            .unwrap();
        let password = std::env::var("ANYTERM_TEST_SSH_PASSWORD").unwrap();
        let known_hosts =
            std::env::temp_dir().join(format!("anyterm-command-test-{}", Uuid::new_v4()));
        let authentication = AuthArgs {
            host: "127.0.0.1".into(),
            port,
            username: "anytermtest".into(),
        };
        let host_identity = hosts::test_identity(port, &authentication);
        let handle = connect_authenticated(known_hosts.clone(), authentication, None, async move {
            Ok(password.into())
        })
        .await
        .unwrap();
        std::fs::remove_file(known_hosts).unwrap();

        let mut shell = handle.channel_open_session().await.unwrap();
        shell
            .request_pty(true, "xterm", 80, 24, 0, 0, &[])
            .await
            .unwrap();
        assert!(matches!(shell.wait().await, Some(ChannelMsg::Success)));
        shell.request_shell(true).await.unwrap();
        let (mut read, write) = shell.split();
        let write = Arc::new(write);
        let sessions = SshSessions::default();
        sessions.0.lock().await.insert(
            "active-tab".into(),
            SshSession {
                connection_id: "approved-host".into(),
                host_identity,
                proxy_enabled: false,
                output: terminal_context::Output::default(),
                recorder: Default::default(),
                handle: Arc::new(handle),
                write: write.clone(),
                files: None,
                transferring: Default::default(),
            },
        );
        let matches_host = |session: &SshSession| session.connection_id == "approved-host";
        // Check foreground access while the server is still producing output.
        let allowed = std::sync::atomic::AtomicBool::new(true);
        let retained = || allowed.load(std::sync::atomic::Ordering::SeqCst);
        let (revoked, ()) = tokio::join!(
            exec_approved(
                &sessions,
                &matches_host,
                &retained,
                "active-tab",
                "sleep 4; printf late"
            ),
            async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                allowed.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        );
        assert_eq!(revoked.unwrap_err(), ai_permissions::REVOKED);
        if std::env::var("ANYTERM_TEST_CODEX").as_deref() == Ok("1") {
            let book = Tasks::default();
            let request = || {
                book.start(
                    crate::jobs::Owner::Mcp("lab".into(), "isolated".into()),
                    Target::default(),
                    RUN,
                    &json!({}),
                )
                .unwrap()
            };
            let first = request();
            first.waiting(Duration::from_secs(30)).unwrap();
            first.decide(&first.request, false).unwrap();
            let second = request();
            second.waiting(Duration::from_secs(30)).unwrap();
            assert!(second.decide(&first.request, true).is_err());
            assert!(second.dispatch().is_err());
            second.decide(&second.request, true).unwrap();
            second.dispatch().unwrap();
            assert!(second.dispatch().is_err());
            let (_sender, cancel) = tokio::sync::watch::channel(false);
            let result=ai_permissions::exec_ssh_command(&sessions,&matches_host,&||second.active(),"active-tab",
                "codex exec --skip-git-repo-check --ephemeral --sandbox read-only 'Reply only READY67. No tools.' 2>/dev/null",
                &cancel,120,true).await.unwrap();
            second.complete(result["exit_status"].as_i64());
            assert_eq!(result["exit_status"], 0);
            assert!(result["output"]
                .as_str()
                .is_some_and(|text| text.trim() == "READY67"));
        }
        assert!(
            exec_approved(&sessions, &|_| false, &|| true, "active-tab", "pwd")
                .await
                .is_err()
        );
        assert!(
            exec_approved(&sessions, &matches_host, &|| false, "active-tab", "pwd")
                .await
                .is_err()
        );
        let response = exec_approved(
            &sessions,
            &matches_host,
            &|| true,
            "active-tab",
            "printf 'MCP_FIXTURE_OK\\nAPI_TOKEN=fixture-secret\\n'",
        )
        .await
        .unwrap();
        assert_eq!(response["exit_status"], 0);
        assert_eq!(response["output"], "MCP_FIXTURE_OK\nAPI_TOKEN=[redacted]");
        let progress = crate::jobs::Progress::default();
        let (cancel, rx) = tokio::sync::watch::channel(false);
        let cancel_on_output = async {
            tokio::time::timeout(Duration::from_secs(4), async {
                while !progress.output.excerpt().contains("working") {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                cancel.send_replace(true);
            })
            .await
            .unwrap();
        };
        let (stopped, ()) = tokio::join!(
            ai_permissions::run_channel(
                &sessions,
                &matches_host,
                &|| async { true },
                "active-tab",
                "printf 'working\\nAPI_TOKEN=example\\n'; sleep 15",
                &rx,
                60,
                true,
                Some(&progress)
            ),
            cancel_on_output
        );
        assert_eq!(stopped.unwrap_err(), "cancelled");
        assert!(progress.output.excerpt().contains("[redacted]"));

        write
            .data(&b"printf 'PTY_%s\\n' 'ACTIVE'\n"[..])
            .await
            .unwrap();
        let transcript = tokio::time::timeout(Duration::from_secs(5), async {
            let mut transcript = Vec::new();
            while let Some(message) = read.wait().await {
                if let ChannelMsg::Data { data } = message {
                    transcript.extend_from_slice(&data);
                    if transcript
                        .windows(b"PTY_ACTIVE".len())
                        .any(|part| part == b"PTY_ACTIVE")
                    {
                        break;
                    }
                }
            }
            String::from_utf8_lossy(&transcript).into_owned()
        })
        .await
        .unwrap();
        assert!(transcript.contains("PTY_ACTIVE"));
        assert!(!transcript.contains("MCP_FIXTURE_OK"));

        // Change the policy only once the command has produced output. Losing
        // the session during that check must take precedence over revocation.
        let (_tx, rx) = tokio::sync::watch::channel(false);
        for disconnect in [false, true] {
            let progress = crate::jobs::Progress::default();
            let check = || async {
                if progress.output.excerpt().is_empty() {
                    return true;
                }
                if disconnect {
                    sessions.0.lock().await.remove("active-tab");
                }
                false
            };
            let error = ai_permissions::run_channel(
                &sessions,
                &matches_host,
                &check,
                "active-tab",
                "echo working; sleep 10",
                &rx,
                5,
                true,
                Some(&progress),
            )
            .await
            .unwrap_err();
            let expected = if disconnect {
                ai_permissions::DISCONNECTED
            } else {
                ai_permissions::REVOKED
            };
            assert_eq!(error, expected);
        }
        let _ = write.close().await;
    }
}
