use crate::storage::{self, SshCredentials};
use serde::Serialize;
use tauri::AppHandle;

pub(crate) use storage::HostTarget;

#[derive(PartialEq, Eq)]
pub(crate) struct HostIdentity {
    saved: HostTarget,
    username: String,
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

pub(crate) async fn saved_session(
    app: &AppHandle,
    id: String,
) -> Result<(HostIdentity, SshCredentials), String> {
    storage::blocking(app.clone(), move |storage| {
        let saved = storage.host(&id)?.target;
        let credentials = storage.ssh_credentials(&saved)?;
        storage.require_unlocked()?;
        let username = credentials.username.clone();
        Ok((HostIdentity { saved, username }, credentials))
    })
    .await
}

pub(crate) fn review_identity(app: &AppHandle, id: &str) -> Result<HostIdentity, String> {
    storage::with(app, |storage| {
        let saved = storage.host(id)?.target;
        let username = storage.ssh_credentials(&saved)?.username;
        Ok(HostIdentity { saved, username })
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
        },
        username: auth.username.clone(),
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
    target: HostTarget,
) -> Result<(HostIdentity, SshCredentials), String> {
    storage::blocking(app.clone(), move |storage| {
        let credentials = storage.ssh_credentials(&target)?;
        storage.require_unlocked()?;
        let username = credentials.username.clone();
        Ok((
            HostIdentity {
                saved: target,
                username,
            },
            credentials,
        ))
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
        };
        let identity = |saved, username: &str| HostIdentity {
            saved,
            username: username.into(),
        };
        let initial = identity(saved.clone(), "operator");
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
