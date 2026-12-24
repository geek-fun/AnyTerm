//! Each saved host has at most one active instance of each forwarding rule.

use crate::{entitlement, storage};
use data_studio_agent::net::{
    forward::{DynamicProtocol, ForwardSpec, RunningTunnel},
    route::HostPort,
    ssh::SshChain,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    Local,
    Remote,
    Dynamic,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedRule {
    pub id: String,
    pub kind: Mode,
    pub protocol: Option<DynamicProtocol>,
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
            Mode::Dynamic => "dynamic",
        }
    }

    pub fn protocol_name(&self) -> Option<&str> {
        self.protocol.map(|protocol| match protocol {
            DynamicProtocol::Socks5 => "socks5",
            DynamicProtocol::HttpConnect => "http_connect",
            DynamicProtocol::Both => "both",
        })
    }

    pub fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            kind: match row.get_ref(1)?.as_str()? {
                "local" => Mode::Local,
                "remote" => Mode::Remote,
                "dynamic" => Mode::Dynamic,
                _ => return Err(rusqlite::Error::InvalidQuery),
            },
            protocol: match row.get::<_, Option<String>>(8)?.as_deref() {
                Some("socks5") => Some(DynamicProtocol::Socks5),
                Some("http_connect") => Some(DynamicProtocol::HttpConnect),
                Some("both") => Some(DynamicProtocol::Both),
                None => None,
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

    fn normalize(&mut self) -> Result<ForwardSpec, &'static str> {
        let ip: IpAddr = self
            .bind_address
            .trim()
            .parse()
            .map_err(|_| "FORWARD_BIND_IP")?;
        if !ip.is_loopback() && !self.allow_non_loopback {
            return Err("FORWARD_BIND_CONFIRM");
        }
        self.bind_address = ip.to_string();
        let listen = SocketAddr::new(ip, self.bind_port);
        if self.kind == Mode::Dynamic {
            self.destination_address = None;
            self.destination_port = None;
            let protocol = self.protocol.ok_or("FORWARD_INVALID")?;
            return Ok(ForwardSpec::Dynamic { listen, protocol });
        }
        self.protocol = None;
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
        let target = HostPort::new(host, port);
        self.destination_address = Some(target.host.clone());
        Ok(match self.kind {
            Mode::Local => ForwardSpec::Local { listen, target },
            Mode::Remote => ForwardSpec::Remote {
                remote_listen: HostPort::new(ip.to_string(), self.bind_port),
                local_target: target,
            },
            Mode::Dynamic => unreachable!(),
        })
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveStatus {
    listening_port: Option<u16>,
    owner_session_id: Option<String>,
    bytes: u64,
    error: Option<String>,
}

struct Entry {
    owner: String,
    tunnel: RunningTunnel,
    rule: SavedRule,
}

#[derive(Default)]
pub(crate) struct HostForwards {
    tabs: Vec<(String, Arc<SshChain>)>,
    entries: HashMap<String, Entry>,
    errors: HashMap<String, String>,
}

impl HostForwards {
    pub(crate) fn running_count_for_session(&self, session_id: &str) -> usize {
        self.entries
            .values()
            .filter(|entry| entry.owner == session_id && entry.tunnel.is_running())
            .count()
    }

    fn active(&self, rule_id: &str) -> Option<&Entry> {
        self.entries
            .get(rule_id)
            .filter(|entry| entry.tunnel.is_running())
    }

    fn status(&self, rule_id: &str) -> LiveStatus {
        if let Some(entry) = self.active(rule_id) {
            let traffic = entry.tunnel.traffic();
            return LiveStatus {
                listening_port: Some(entry.tunnel.listen.port()),
                owner_session_id: Some(entry.owner.clone()),
                bytes: traffic.bytes,
                error: traffic.error,
            };
        }
        LiveStatus {
            error: self.errors.get(rule_id).cloned(),
            ..Default::default()
        }
    }

    async fn start(
        &mut self,
        mut rule: SavedRule,
        session_id: String,
        transfer: bool,
    ) -> Result<(), String> {
        if let Some(entry) = self.active(&rule.id) {
            if entry.owner == session_id {
                return Ok(());
            }
            if !transfer {
                return Err(format!("FORWARD_RULE_RUNNING_ELSEWHERE: {}", entry.owner));
            }
            self.stop(&rule.id).await?;
        }
        let chain = self
            .tabs
            .iter()
            .find(|(id, _)| id == &session_id)
            .map(|(_, chain)| Arc::clone(chain))
            .ok_or("SSH_SESSION_NOT_FOUND")?;
        let spec = rule.normalize()?;
        match chain.forward(spec).await {
            Ok(tunnel) => {
                self.errors.remove(&rule.id);
                self.entries.insert(
                    rule.id.clone(),
                    Entry {
                        owner: session_id,
                        tunnel,
                        rule,
                    },
                );
                Ok(())
            }
            Err(error) => {
                let error = error.to_string();
                self.errors.insert(rule.id.clone(), error.clone());
                Err(error)
            }
        }
    }

    async fn stop(&mut self, rule_id: &str) -> Result<(), String> {
        if let Some(entry) = self.entries.get_mut(rule_id) {
            entry.tunnel.stop().await.map_err(|e| e.to_string())?;
            self.entries.remove(rule_id);
        }
        self.errors.remove(rule_id);
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct RuleChanges(pub Mutex<HashMap<String, HostForwards>>);

impl RuleChanges {
    pub(crate) fn ensure_stopped(
        hosts: &HashMap<String, HostForwards>,
        host_id: &str,
        rule_id: Option<&str>,
    ) -> Result<(), String> {
        if hosts.get(host_id).is_some_and(|host| {
            host.entries.iter().any(|(id, entry)| {
                rule_id.is_none_or(|rule| rule == id) && entry.tunnel.is_running()
            })
        }) {
            return Err("FORWARD_RULE_RUNNING".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuleRow {
    #[serde(flatten)]
    rule: SavedRule,
    status: LiveStatus,
}

pub(crate) async fn list_rules_for_host(
    app: &AppHandle,
    changes: &RuleChanges,
    connection_id: &str,
) -> Result<Vec<RuleRow>, String> {
    let rules = rules(app, connection_id).await?;
    let hosts = changes.0.lock().await;
    let host = hosts.get(connection_id);
    Ok(rules
        .into_iter()
        .map(|rule| {
            let status = host.map(|host| host.status(&rule.id)).unwrap_or_default();
            RuleRow { rule, status }
        })
        .collect())
}

#[tauri::command]
pub(crate) async fn list_forwarding_rules(
    app: AppHandle,
    changes: State<'_, RuleChanges>,
    connection_id: String,
) -> Result<Vec<RuleRow>, String> {
    list_rules_for_host(&app, &changes, &connection_id).await
}

#[tauri::command]
pub(crate) async fn save_forwarding_rule(
    app: AppHandle,
    changes: State<'_, RuleChanges>,
    connection_id: String,
    mut rule: SavedRule,
) -> Result<(), String> {
    if rule.id.is_empty() {
        return Err("FORWARD_INVALID".into());
    }
    rule.normalize()?;
    let hosts = changes.0.lock().await;
    RuleChanges::ensure_stopped(&hosts, &connection_id, Some(&rule.id))?;
    storage::blocking(app, move |store| {
        store.save_forwarding_rule(&connection_id, rule)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_forwarding_rule(
    app: AppHandle,
    changes: State<'_, RuleChanges>,
    connection_id: String,
    rule_id: String,
) -> Result<(), String> {
    let hosts = changes.0.lock().await;
    RuleChanges::ensure_stopped(&hosts, &connection_id, Some(&rule_id))?;
    storage::blocking(app, move |store| {
        store.remove_forwarding_rule(&connection_id, &rule_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn set_forwarding_running(
    app: AppHandle,
    sessions: State<'_, crate::SshSessions>,
    changes: State<'_, RuleChanges>,
    session_id: String,
    rule_id: String,
    running: bool,
    transfer: Option<bool>,
) -> Result<(), String> {
    if running && !entitlement::gate(&app).await.forwarding {
        return Err("ACCOUNT_ULTIMATE_REQUIRED".into());
    }
    let mut hosts = changes.0.lock().await;
    let connection_id = sessions
        .0
        .lock()
        .await
        .get(&session_id)
        .map(|session| session.connection_id.clone())
        .ok_or("SSH_SESSION_NOT_FOUND")?;
    let host = hosts
        .get_mut(&connection_id)
        .ok_or("SSH_SESSION_NOT_FOUND")?;
    if !running {
        return host.stop(&rule_id).await;
    }
    let rule = rules(&app, &connection_id)
        .await?
        .into_iter()
        .find(|rule| rule.id == rule_id)
        .ok_or("FORWARD_RULE_NOT_FOUND")?;
    host.start(rule, session_id, transfer.unwrap_or(false))
        .await
}

async fn rules(app: &AppHandle, connection_id: &str) -> Result<Vec<SavedRule>, String> {
    let connection_id = connection_id.to_owned();
    storage::blocking(app.clone(), move |store| {
        store.forwarding_rules(&connection_id)
    })
    .await
}

pub(crate) fn register(
    hosts: &mut HashMap<String, HostForwards>,
    host_id: &str,
    tab: String,
    chain: Arc<SshChain>,
) {
    hosts
        .entry(host_id.to_owned())
        .or_default()
        .tabs
        .push((tab, chain));
}

pub(crate) fn restore(app: AppHandle, host_id: String, tab: String) {
    tauri::async_runtime::spawn(async move {
        let allowed = entitlement::gate(&app).await.forwarding;
        let state = app.state::<RuleChanges>();
        let mut hosts = state.0.lock().await;
        let Some(host) = hosts.get_mut(&host_id) else {
            return;
        };
        let Ok(rules) = rules(&app, &host_id).await else {
            return;
        };
        for rule in rules.into_iter().filter(|rule| rule.auto_start) {
            if host.active(&rule.id).is_some() {
                continue;
            }
            if allowed {
                let _ = host.start(rule, tab.clone(), false).await;
            } else {
                host.errors
                    .insert(rule.id, "ACCOUNT_ULTIMATE_REQUIRED".into());
            }
        }
    });
}

pub(crate) async fn detach(
    app: &AppHandle,
    tab: &str,
    expected: Option<&Arc<data_studio_agent::net::russh::client::Handle<crate::ForwardingHandler>>>,
) {
    let state = app.state::<RuleChanges>();
    let allowed = entitlement::gate(app).await.forwarding;
    let mut hosts = state.0.lock().await;
    let sessions = app.state::<crate::SshSessions>();
    let session = {
        let mut live = sessions.0.lock().await;
        if expected.is_some_and(|handle| {
            live.get(tab)
                .is_none_or(|session| !Arc::ptr_eq(&session.handle, handle))
        }) {
            return;
        }
        let session = live.remove(tab);
        if session.is_some() {
            app.state::<crate::jobs::Jobs>().disconnect_session(tab);
        }
        session
    };
    let Some(session) = session else { return };
    let Some(host) = hosts.get_mut(&session.connection_id) else {
        return;
    };
    let Some(index) = host.tabs.iter().position(|(id, _)| id == tab) else {
        return;
    };
    host.tabs.remove(index);
    let owned: Vec<_> = host
        .entries
        .values()
        .filter(|entry| entry.owner == tab)
        .map(|entry| entry.rule.clone())
        .collect();
    for rule in &owned {
        if host.stop(&rule.id).await.is_err() {
            host.entries.remove(&rule.id);
        }
    }
    // File tabs and background transfers can continue on other channels of this transport.
    let _ = session.write.close().await;
    let next = host
        .tabs
        .iter()
        .find(|(_, chain)| !chain.session().is_closed())
        .map(|(id, _)| id.clone());
    if let Some(next) = next {
        for rule in owned.into_iter().filter(|rule| rule.auto_start) {
            if allowed {
                let _ = host.start(rule, next.clone(), false).await;
            } else {
                host.errors
                    .insert(rule.id, "ACCOUNT_ULTIMATE_REQUIRED".into());
            }
        }
    }
    if host.tabs.is_empty() {
        hosts.remove(&session.connection_id);
    }
}
