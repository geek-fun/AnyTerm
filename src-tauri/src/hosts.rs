use crate::{secrets::SecretRef, storage};
use serde::Serialize;
use tauri::AppHandle;

pub(crate) use storage::HostTarget;

#[derive(PartialEq, Eq)]
pub(crate) struct HostIdentity {
    saved: HostTarget,
    username: String,
}

impl HostIdentity {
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
) -> Result<(HostIdentity, SecretRef), String> {
    storage::blocking(app.clone(), move |storage| {
        let saved = storage.host(&id)?.target;
        let (username, reference) = storage.ssh_principal(&saved)?;
        storage.require_unlocked()?;
        Ok((HostIdentity { saved, username }, reference))
    })
    .await
}

pub(crate) fn review_identity(app: &AppHandle, id: &str) -> Result<HostIdentity, String> {
    storage::with(app, |storage| {
        let saved = storage.host(id)?.target;
        let (username, _) = storage.ssh_principal(&saved)?;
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
            secret_id: "fixture".into(),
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
) -> Result<(super::AuthArgs, SecretRef), String> {
    storage::blocking(app.clone(), move |storage| {
        let (username, reference) = storage.ssh_principal(&target)?;
        storage.require_unlocked()?;
        Ok((
            super::AuthArgs {
                host: target.host,
                port: target.port,
                username,
            },
            reference,
        ))
    })
    .await
}

impl HostIdentity {
    pub(crate) fn authentication(&self) -> super::AuthArgs {
        super::AuthArgs {
            host: self.saved.host.clone(),
            port: self.saved.port,
            username: self.username.clone(),
        }
    }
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
            secret_id: "key-1".into(),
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
                        secret_id: "key-2".into(),
                        ..saved
                    },
                    "operator"
                )
        );
    }
}
