//! Saved rules are device-local. A running rule belongs to one authenticated terminal tab.
use crate::{
    ssh::forwarding::{self, Mode, RemoteRoutes, Rule, RunningTunnel},
    storage, ForwardingHandler, SshSessions,
};
use russh::client::Handle;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager, State};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedRule {
    pub id: String,
    pub kind: Mode,
    pub bind_address: String,
    pub bind_port: u16,
    pub destination_address: Option<String>,
    pub destination_port: Option<u16>,
    pub auto_start: bool,
    pub allow_non_loopback: bool,
}

impl SavedRule {
    pub fn kind_name(&self) -> &str {
        match self.kind {
            Mode::Local => "local",
            Mode::Remote => "remote",
            Mode::Socks5 => "socks5",
            Mode::HttpConnect => "httpConnect",
        }
    }

    pub fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            kind: match row.get_ref(1)?.as_str()? {
                "local" => Mode::Local,
                "remote" => Mode::Remote,
                "socks5" => Mode::Socks5,
                "httpConnect" => Mode::HttpConnect,
                _ => return Err(rusqlite::Error::InvalidQuery),
            },
            bind_address: row.get(2)?,
            bind_port: row.get(3)?,
            destination_address: row.get(4)?,
            destination_port: row.get(5)?,
            auto_start: row.get(6)?,
            allow_non_loopback: row.get(7)?,
        })
    }

    fn spec(&self) -> Result<Rule, &'static str> {
        let ip: IpAddr = self
            .bind_address
            .trim()
            .parse()
            .map_err(|_| "FORWARD_BIND_IP")?;
        if !ip.is_loopback() && !self.allow_non_loopback {
            return Err("FORWARD_BIND_CONFIRM");
        }
        let target = match self.kind {
            Mode::Local | Mode::Remote => {
                let host = self.destination_address.as_deref().unwrap_or("").trim();
                let host = host
                    .strip_prefix('[')
                    .and_then(|h| h.strip_suffix(']'))
                    .unwrap_or(host);
                let port = self
                    .destination_port
                    .filter(|&port| port != 0)
                    .ok_or("FORWARD_INVALID")?;
                if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    return Err("FORWARD_INVALID");
                }
                Some((host.to_string(), port))
            }
            _ => None,
        };
        Ok(Rule {
            mode: self.kind,
            listen: SocketAddr::new(ip, self.bind_port),
            target,
        })
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveStatus {
    listening_port: Option<u16>,
    bytes: u64,
    error: Option<String>,
}

#[derive(Default)]
struct Entry {
    tunnel: Option<RunningTunnel>,
    error: Option<String>,
}

impl Entry {
    fn status(&self) -> LiveStatus {
        let Some(tunnel) = &self.tunnel else {
            return LiveStatus {
                error: self.error.clone(),
                ..Default::default()
            };
        };
        let traffic = tunnel.traffic();
        LiveStatus {
            listening_port: tunnel.is_running().then_some(tunnel.listen.port()),
            bytes: traffic.bytes,
            error: self.error.clone().or(traffic.error),
        }
    }
}

#[derive(Default)]
struct TabEntries {
    closed: bool,
    entries: HashMap<String, Entry>,
}

#[derive(Default)]
pub(crate) struct SessionTunnels {
    pub routes: RemoteRoutes,
    state: Mutex<TabEntries>,
}

impl SessionTunnels {
    pub fn shutdown(&self) {
        let mut state = self.state.lock().unwrap();
        state.closed = true;
        state.entries.clear();
    }

    fn status(&self, id: &str) -> LiveStatus {
        self.state
            .lock()
            .unwrap()
            .entries
            .get(id)
            .map(Entry::status)
            .unwrap_or_default()
    }

    async fn start(
        &self,
        ssh: Arc<Handle<ForwardingHandler>>,
        rule: SavedRule,
    ) -> Result<(), String> {
        if self.status(&rule.id).listening_port.is_some() {
            return Ok(());
        }
        if ssh.is_closed() || self.state.lock().unwrap().closed {
            return Err("SSH_SESSION_NOT_FOUND".into());
        }
        let result = match rule.spec() {
            Ok(spec) => forwarding::start(ssh.clone(), self.routes.clone(), spec).await,
            Err(error) => Err(error.into()),
        };
        let error = result.as_ref().err().cloned();
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return Err("SSH_SESSION_NOT_FOUND".into());
        }
        state.entries.insert(
            rule.id,
            Entry {
                tunnel: result.ok(),
                error: error.clone(),
            },
        );
        error.map_or(Ok(()), Err)
    }

    async fn stop(&self, ssh: &Handle<ForwardingHandler>, rule_id: String) -> Result<(), String> {
        let entry = self.state.lock().unwrap().entries.remove(&rule_id);
        let Some(mut tunnel) = entry.and_then(|entry| entry.tunnel) else {
            return Ok(());
        };
        let Err(error) = tunnel.stop(ssh).await else {
            return Ok(());
        };
        let mut state = self.state.lock().unwrap();
        if !state.closed {
            state.entries.insert(
                rule_id,
                Entry {
                    tunnel: Some(tunnel),
                    error: Some(error.clone()),
                },
            );
        }
        Err(error)
    }
}

/// Serialize rule edits with listener changes, including restore from a second tab.
#[derive(Default)]
pub(crate) struct RuleChanges(pub tokio::sync::Mutex<()>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuleRow {
    #[serde(flatten)]
    rule: SavedRule,
    status: LiveStatus,
}

#[tauri::command]
pub(crate) async fn list_forwarding_rules(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    connection_id: String,
    session_id: Option<String>,
) -> Result<Vec<RuleRow>, String> {
    let tab = match session_id {
        Some(id) => sessions
            .0
            .lock()
            .await
            .get(&id)
            .filter(|session| session.connection_id == connection_id)
            .map(|session| session.forwarding.clone()),
        None => None,
    };
    let rules = storage::blocking(app, move |store| store.forwarding_rules(&connection_id)).await?;
    Ok(rules
        .into_iter()
        .map(|rule| {
            let status = tab
                .as_ref()
                .map(|tab| tab.status(&rule.id))
                .unwrap_or_default();
            RuleRow { rule, status }
        })
        .collect())
}

pub(crate) async fn ensure_stopped(
    sessions: &SshSessions,
    connection_id: &str,
    rule_id: Option<&str>,
) -> Result<(), String> {
    let sessions = sessions.0.lock().await;
    if sessions.values().any(|session| {
        if session.connection_id != connection_id {
            return false;
        }
        let state = session.forwarding.state.lock().unwrap();
        state.entries.iter().any(|(id, entry)| {
            rule_id.is_none_or(|rule| rule == id)
                && entry.tunnel.as_ref().is_some_and(RunningTunnel::is_running)
        })
    }) {
        return Err("FORWARD_RULE_RUNNING".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn save_forwarding_rule(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    changes: State<'_, RuleChanges>,
    connection_id: String,
    mut rule: SavedRule,
) -> Result<(), String> {
    if rule.id.is_empty() {
        return Err("FORWARD_INVALID".into());
    }
    let spec = rule.spec()?;
    rule.bind_address = spec.listen.ip().to_string();
    (rule.destination_address, rule.destination_port) = spec
        .target
        .map(|(host, port)| (Some(host), Some(port)))
        .unwrap_or_default();
    let _lock = changes.0.lock().await;
    ensure_stopped(&sessions, &connection_id, Some(&rule.id)).await?;
    storage::blocking(app, move |store| {
        store.save_forwarding_rule(&connection_id, rule)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_forwarding_rule(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    changes: State<'_, RuleChanges>,
    connection_id: String,
    rule_id: String,
) -> Result<(), String> {
    let _lock = changes.0.lock().await;
    ensure_stopped(&sessions, &connection_id, Some(&rule_id)).await?;
    storage::blocking(app, move |store| {
        store.remove_forwarding_rule(&connection_id, &rule_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn set_forwarding_running(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    changes: State<'_, RuleChanges>,
    session_id: String,
    rule_id: String,
    running: bool,
) -> Result<(), String> {
    if running {
        crate::account::require(&app).await?;
    }
    let _lock = changes.0.lock().await;
    let (connection_id, tab, ssh) = sessions
        .0
        .lock()
        .await
        .get(&session_id)
        .map(|session| {
            (
                session.connection_id.clone(),
                session.forwarding.clone(),
                session.handle.clone(),
            )
        })
        .ok_or("SSH_SESSION_NOT_FOUND")?;
    if !running {
        return tab.stop(&ssh, rule_id).await;
    }
    let rule = storage::blocking(app, move |store| {
        store
            .forwarding_rules(&connection_id)?
            .into_iter()
            .find(|rule| rule.id == rule_id)
            .ok_or("FORWARD_RULE_NOT_FOUND")
    })
    .await?;
    tab.start(ssh, rule).await
}

pub(crate) fn restore(
    app: AppHandle,
    connection_id: String,
    session_id: String,
    ssh: Arc<Handle<ForwardingHandler>>,
    tab: Arc<SessionTunnels>,
) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<RuleChanges>();
        let _lock = state.0.lock().await;
        let Ok(rules) = storage::blocking(app.clone(), move |store| {
            store.forwarding_rules(&connection_id)
        })
        .await
        else {
            log::warn!("Could not read forwarding rules for terminal session {session_id}");
            return;
        };
        let mut automatic = rules.into_iter().filter(|rule| rule.auto_start).peekable();
        if automatic.peek().is_none() {
            return;
        }
        if let Err(error) = crate::account::require(&app).await {
            let mut state = tab.state.lock().unwrap();
            if !state.closed {
                for rule in automatic {
                    state.entries.insert(
                        rule.id,
                        Entry {
                            tunnel: None,
                            error: Some(error.into()),
                        },
                    );
                }
            }
            return;
        }
        for rule in automatic {
            if tab.state.lock().unwrap().closed || ssh.is_closed() {
                break;
            }
            let _ = tab.start(ssh.clone(), rule).await;
        }
    });
}
