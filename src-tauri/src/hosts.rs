use crate::storage::{self, SshCredentials};
use serde::Serialize;
use tauri::AppHandle;

pub(crate) use storage::HostTarget;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HostIdentity {
    saved: HostTarget,
    username: String,
    jump_chain: Vec<(HostTarget, String)>,
}

impl HostIdentity {
    pub(crate) fn target(&self) -> &HostTarget {
        &self.saved
    }

    pub(crate) fn label(&self) -> String {
        let host = &self.saved.host;
        let port = self.saved.port;
        if host.contains(':') {
            format!("{}@[{host}]:{port}", self.username)
        } else {
            format!("{}@{host}:{port}", self.username)
        }
    }
}

#[derive(Serialize)]
pub(crate) struct HostSummary {
    pub id: String,
    pub name: String,
}

pub(crate) type HostCredentials = (HostIdentity, SshCredentials);

// A saved login is resolved exclusively in Rust. Reject edits between the
// UI snapshot and authentication without sending credential metadata over IPC.
pub(crate) fn verify_revisions(
    storage: &storage::Storage,
    id: &str,
    hops: &[String],
    revisions: &[i64],
) -> Result<(), &'static str> {
    if revisions.len() != hops.len() + 1 {
        return Err("SSH_TARGET_CHANGED");
    }
    for (connection_id, revision) in hops.iter().map(String::as_str).chain([id]).zip(revisions) {
        if storage.connection_record(connection_id)?.revision != *revision {
            return Err("SSH_TARGET_CHANGED");
        }
    }
    Ok(())
}

pub(crate) async fn saved_session(
    app: &AppHandle,
    id: String,
    expected_revisions: Option<Vec<i64>>,
) -> Result<Vec<HostCredentials>, String> {
    storage::blocking(app.clone(), move |storage| {
        let host = storage.host(&id)?;
        if host.details.repair_issue.is_some() {
            return Err("CONNECTION_NEEDS_REPAIR");
        }
        if let Some(revisions) = expected_revisions {
            verify_revisions(storage, &id, &host.target.route_hops, &revisions)?;
        }
        resolve_chain(storage, Some(&id), host.target)
    })
    .await
}

fn resolve_chain(
    storage: &mut storage::Storage,
    id: Option<&str>,
    target: HostTarget,
) -> Result<Vec<HostCredentials>, &'static str> {
    storage.require_unlocked()?;
    let mut chain = storage.jump_targets(id, &target.route_hops)?;
    chain.push(target);
    let mut hops: Vec<HostCredentials> = chain
        .into_iter()
        .map(|saved| {
            #[cfg(all(mobile, not(target_env = "ohos")))]
            if matches!(
                saved.auth_method,
                storage::AuthMethod::Agent | storage::AuthMethod::KeyFile
            ) {
                return Err("SSH_DESKTOP_AUTH");
            }
            let credentials = storage.ssh_credentials(&saved)?;
            let username = credentials.username.clone();
            Ok((
                HostIdentity {
                    saved,
                    username,
                    jump_chain: vec![],
                },
                credentials,
            ))
        })
        .collect::<Result<_, &'static str>>()?;
    let jump_chain = hops[..hops.len() - 1]
        .iter()
        .map(|(hop, _)| (hop.saved.clone(), hop.username.clone()))
        .collect();
    hops.last_mut().unwrap().0.jump_chain = jump_chain;
    Ok(hops)
}

pub(crate) fn review_identity(app: &AppHandle, id: &str) -> Result<HostIdentity, String> {
    storage::with(app, |storage| {
        let host = storage.host(id)?;
        if host.details.repair_issue.is_some() {
            return Err("CONNECTION_NEEDS_REPAIR");
        }
        let saved = host.target;
        let username = storage.ssh_credentials(&saved)?.username;
        let jump_chain = storage
            .jump_targets(Some(id), &saved.route_hops)?
            .into_iter()
            .map(|hop| {
                let username = storage.ssh_credentials(&hop)?.username;
                Ok((hop, username))
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(HostIdentity {
            saved,
            username,
            jump_chain,
        })
    })
    .map_err(str::to_owned)
}

#[cfg(test)]
pub(crate) fn test_identity(port: u16, auth: &super::AuthArgs) -> HostIdentity {
    HostIdentity {
        saved: HostTarget {
            host: "127.0.0.1".into(),
            port,
            username: String::new(),
            secret_id: Some("fixture".into()),
            auth_method: storage::AuthMethod::Password,
            identity_file: None,
            agent_socket: None,
            agent_identity: None,
            route_hops: Vec::new(),
            use_system_proxy: false,
            keepalive_seconds: None,
        },
        username: auth.username.clone(),
        jump_chain: vec![],
    }
}

pub(crate) fn summaries(app: &AppHandle) -> Result<Vec<HostSummary>, String> {
    storage::with(app, |storage| {
        Ok(storage
            .hosts()?
            .into_iter()
            .map(|host| HostSummary {
                id: host.id,
                name: host.name,
            })
            .collect())
    })
    .map_err(str::to_owned)
}

pub(crate) async fn authentication(
    app: &AppHandle,
    id: Option<String>,
    target: HostTarget,
) -> Result<Vec<HostCredentials>, String> {
    storage::blocking(app.clone(), move |storage| {
        if let Some(id) = id.as_deref() {
            match storage.connection_record(id) {
                Ok(c) if c.repair_issue.is_some() => return Err("CONNECTION_NEEDS_REPAIR"),
                Err(e) if e != "SSH_HOST_NOT_FOUND" => return Err(e),
                _ => {}
            }
        }
        resolve_chain(storage, id.as_deref(), target)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_host_binding_distinguishes_keychain_and_ssh_principal_changes() {
        let saved = HostTarget {
            host: "host.example".into(),
            port: 22,
            username: String::new(),
            secret_id: Some("key-1".into()),
            auth_method: storage::AuthMethod::Password,
            identity_file: None,
            agent_socket: None,
            agent_identity: None,
            route_hops: Vec::new(),
            use_system_proxy: false,
            keepalive_seconds: None,
        };
        let identity = |saved, username: &str| HostIdentity {
            saved,
            username: username.into(),
            jump_chain: vec![],
        };
        let initial = identity(saved.clone(), "operator");
        let mut rerouted = initial.clone();
        rerouted.jump_chain.push((saved.clone(), "jump".into()));
        assert!(initial != rerouted);
        assert_eq!(initial.label(), "operator@host.example:22");
        assert!(initial != identity(saved.clone(), "other operator"));
        assert!(
            initial
                != identity(
                    HostTarget {
                        secret_id: Some("key-2".into()),
                        ..saved
                    },
                    "operator"
                )
        );
    }
}
