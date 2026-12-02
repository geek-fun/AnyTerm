use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

const HOSTS_STORE: &str = ".connections.st";
const CREDENTIALS_STORE: &str = ".secrets.st";

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostTarget {
    host: String,
    port: u16,
    username: String,
    secret_id: String,
}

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

#[derive(Deserialize)]
struct StoredCredential {
    #[serde(rename = "type")]
    kind: String,
    username: Option<String>,
    password: Option<String>,
}

fn target(app: &AppHandle, id: &str) -> Result<HostTarget, String> {
    let value = app
        .store(HOSTS_STORE)
        .map_err(|_| "SSH_HOST_STORE_UNAVAILABLE")?
        .get(id)
        .ok_or("SSH_HOST_NOT_FOUND")?;
    serde_json::from_value(value).map_err(|_| "SSH_HOST_INVALID".into())
}

fn bind_target(saved: HostTarget, auth: &super::AuthArgs) -> HostIdentity {
    HostIdentity {
        saved,
        username: auth.username.clone(),
    }
}

pub(crate) fn saved_session(
    app: &AppHandle,
    id: &str,
) -> Result<(HostIdentity, super::AuthArgs), String> {
    let saved = target(app, id)?;
    let auth = authentication(app, saved.clone())?;
    Ok((bind_target(saved, &auth), auth))
}

pub(crate) fn review_identity(app: &AppHandle, id: &str) -> Result<HostIdentity, String> {
    saved_session(app, id).map(|(identity, _)| identity)
}

#[cfg(test)]
pub(crate) fn test_identity(port: u16, auth: &super::AuthArgs) -> HostIdentity {
    bind_target(
        HostTarget {
            host: "127.0.0.1".into(),
            port,
            username: String::new(),
            secret_id: "fixture".into(),
        },
        auth,
    )
}

pub(crate) fn summaries(app: &AppHandle) -> Result<Vec<HostSummary>, String> {
    let mut hosts: Vec<_> = app
        .store(HOSTS_STORE)
        .map_err(|_| "SSH_HOST_STORE_UNAVAILABLE")?
        .entries()
        .into_iter()
        .filter_map(|(id, value)| {
            let name = value.get("name")?.as_str()?.to_owned();
            Some(HostSummary { id, name })
        })
        .collect();
    hosts.sort_unstable_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(hosts)
}

pub(crate) fn authentication(
    app: &AppHandle,
    target: HostTarget,
) -> Result<super::AuthArgs, String> {
    let credential = app
        .store(CREDENTIALS_STORE)
        .map_err(|_| "SSH_CREDENTIAL_STORE_UNAVAILABLE")?
        .get(&target.secret_id)
        .ok_or("SSH_CREDENTIAL_MISSING")
        .and_then(|value| serde_json::from_value(value).map_err(|_| "SSH_CREDENTIAL_MISSING"))?;
    with_credential(target, credential)
}

fn with_credential(
    target: HostTarget,
    credential: StoredCredential,
) -> Result<super::AuthArgs, String> {
    if credential.kind == "SSH_KEY" {
        return Err("SSH_KEY_UNSUPPORTED".into());
    }
    let username = credential
        .username
        .filter(|username| !username.is_empty())
        .unwrap_or(target.username);
    let password = credential
        .password
        .filter(|_| !username.is_empty())
        .ok_or("SSH_CREDENTIAL_MISSING")?;
    Ok(super::AuthArgs {
        host: target.host,
        port: target.port,
        username,
        password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_the_existing_store_format_and_prefers_the_keychain_username() {
        let target = serde_json::from_value(json!({
            "name": "Example", "id": "host-1", "host": "example.test", "port": 22,
            "secretId": "keychain-1", "username": "fallback"
        }))
        .unwrap();
        let credential = serde_json::from_value(json!({
            "name": "Example keychain", "id": "keychain-1", "type": "PASSWORD",
            "username": "keychain-user", "password": "fixture"
        }))
        .unwrap();
        let authentication = with_credential(target, credential).unwrap();
        assert_eq!(authentication.username, "keychain-user");
        assert_eq!(authentication.password, "fixture");
    }

    #[test]
    fn saved_host_binding_distinguishes_keychain_and_ssh_principal_changes() {
        let saved: HostTarget = serde_json::from_value(json!({
            "host": "host.example", "port": 22, "username": "", "secretId": "key-1"
        }))
        .unwrap();
        let mut authentication = super::super::AuthArgs {
            host: saved.host.clone(),
            port: saved.port,
            username: "operator".into(),
            password: "fixture".into(),
        };
        let initial = bind_target(saved.clone(), &authentication);
        assert_eq!(initial.label(), "operator@host.example:22");
        authentication.password = "rotated fixture".into();
        assert!(initial == bind_target(saved.clone(), &authentication));
        authentication.username = "other operator".into();
        assert!(initial != bind_target(saved.clone(), &authentication));
        authentication.username = "operator".into();
        assert!(
            initial
                != bind_target(
                    HostTarget {
                        secret_id: "key-2".into(),
                        ..saved
                    },
                    &authentication
                )
        );
    }
}
