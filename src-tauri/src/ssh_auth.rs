use crate::storage::{self, AuthMethod, HostTarget, SshCredentials};
use data_studio_agent::net::russh;
use russh::{
    client::{Handle, Handler, KeyboardInteractiveAuthResponse},
    keys::{
        agent::{client::AgentClient, AgentIdentity},
        decode_secret_key, Algorithm, Error as KeyError, HashAlg, PrivateKey,
        PrivateKeyWithHashAlg, PublicKey,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    future::Future,
    io::Read,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{ipc::Channel, AppHandle, Manager};

use tokio::sync::oneshot;
use uuid::Uuid;
use zeroize::Zeroizing;

const NO_AUTH: &str = "AUTH_FAILED";
const CANCELLED: &str = "SSH_AUTH_CANCELLED";
const EXPIRED: &str = "SSH_AUTH_EXPIRED";
const AGENT_UNAVAILABLE: &str = "SSH_AGENT_UNAVAILABLE";
const KEY_INVALID: &str = "SSH_KEY_INVALID";
const PROMPT_DEADLINE: Duration = Duration::from_secs(120);
const NETWORK_DEADLINE: Duration = Duration::from_secs(15);
const MAX_ROUNDS: usize = 20;
const MAX_KEY_BYTES: u64 = 256 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Pending(Arc<Mutex<HashMap<Uuid, oneshot::Sender<Option<Answer>>>>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Answer {
    values: Vec<Zeroizing<String>>,
    otp_index: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Challenge {
    id: Uuid,
    target: String,
    #[serde(flatten)]
    kind: ChallengeKind,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ChallengeKind {
    #[cfg(mobile)]
    HostKey {
        fingerprint: String,
    },
    Password,
    Passphrase {
        retry: bool,
    },
    KeyboardInteractive {
        name: String,
        instructions: String,
        prompts: Vec<Question>,
        otp_available: bool,
    },
}

#[derive(Serialize)]
struct Question {
    label: String,
    echo: bool,
}

struct Ticket<'a> {
    pending: &'a Pending,
    id: Uuid,
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.pending.0.lock() {
            entries.remove(&self.id);
        }
    }
}

struct Prompts<'a> {
    target: &'a str,
    pending: &'a Pending,
    send: &'a (dyn Fn(Challenge) -> Result<(), String> + Sync),
}

impl Prompts<'_> {
    async fn ask(&self, kind: ChallengeKind) -> Result<Answer, String> {
        let id = Uuid::new_v4();
        let (send, receive) = oneshot::channel();
        self.pending
            .0
            .lock()
            .map_err(|_| CANCELLED)?
            .insert(id, send);
        let _ticket = Ticket {
            pending: self.pending,
            id,
        };
        (self.send)(Challenge {
            id,
            target: self.target.to_owned(),
            kind,
        })?;
        tokio::time::timeout(PROMPT_DEADLINE, receive)
            .await
            .map_err(|_| EXPIRED)?
            .map_err(|_| CANCELLED)?
            .ok_or_else(|| CANCELLED.into())
    }
}

impl Pending {
    fn respond(&self, id: Uuid, answer: Option<Answer>) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| EXPIRED)?
            .remove(&id)
            .ok_or(EXPIRED)?
            .send(answer)
            .map_err(|_| EXPIRED.into())
    }
}

#[tauri::command]
pub(crate) fn ssh_auth_answer(
    pending: tauri::State<'_, Pending>,
    id: Uuid,
    answer: Option<Answer>,
) -> Result<(), String> {
    pending.respond(id, answer)
}

#[cfg(mobile)]
pub(crate) async fn confirm_host(
    app: &AppHandle,
    target: String,
    fingerprint: String,
    channel: &Channel<Challenge>,
) -> Result<(), String> {
    let pending = app.state::<Pending>();
    let send = |challenge| channel.send(challenge).map_err(|_| CANCELLED.into());
    let prompts = Prompts {
        pending: &pending,
        target: &target,
        send: &send,
    };
    let answer = prompts
        .ask(ChallengeKind::HostKey {
            fingerprint: fingerprint.clone(),
        })
        .await?;
    if answer.values.len() != 1 || answer.values[0].as_str() != fingerprint {
        return Err(CANCELLED.into());
    }
    Ok(())
}

#[cfg(mobile)]
pub(crate) async fn import_key(app: AppHandle) -> Result<Zeroizing<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = crate::host_transfer::file_dialog(&app)
            .blocking_pick_file()
            .ok_or(CANCELLED)?;
        let (file, _access) =
            crate::mobile_files::open(&app, &path, false).map_err(|_| "SSH_KEY_FILE_INVALID")?;
        let mut text = Zeroizing::new(String::new());
        let result = file.take(MAX_KEY_BYTES + 1).read_to_string(&mut text);
        result.map_err(|_| KEY_INVALID)?;
        if text.len() as u64 > MAX_KEY_BYTES
            || !text.trim_start().starts_with("-----BEGIN ")
            || !text.contains("PRIVATE KEY-----")
        {
            return Err(KEY_INVALID);
        }
        Ok(text)
    })
    .await
    .map_err(|_| KEY_INVALID)?
    .map_err(str::to_owned)
}

#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn ssh_pick_key_file(app: AppHandle) -> Result<Option<String>, String> {
    let (send, receive) = oneshot::channel();
    crate::host_transfer::file_dialog(&app).pick_file(move |path| {
        let _ = send.send(path);
    });
    receive
        .await
        .map_err(|_| "SSH_KEY_FILE_INVALID")?
        .map(|path| {
            path.into_path()
                .ok()
                .and_then(|path| path.into_os_string().into_string().ok())
                .ok_or_else(|| "SSH_KEY_FILE_INVALID".into())
        })
        .transpose()
}

#[derive(Serialize)]
pub(crate) struct AgentKey {
    fingerprint: String,
    comment: String,
}

type SystemAgent = AgentClient<Box<dyn russh::keys::agent::client::AgentStream + Send + Unpin>>;

#[cfg(target_env = "ohos")]
pub(crate) mod ohos_agent;
#[cfg(target_env = "ohos")]
use ohos_agent::open_agent;

#[cfg(not(target_env = "ohos"))]
async fn open_agent(socket: Option<&str>) -> Result<SystemAgent, String> {
    #[cfg(unix)]
    let agent = match socket.filter(|s| !s.is_empty()) {
        Some(path) => AgentClient::connect_uds(path).await,
        None => {
            let agent = AgentClient::connect_env().await;
            #[cfg(target_os = "macos")]
            let agent = if agent.is_err() {
                let output = tokio::process::Command::new("/bin/launchctl")
                    .args(["getenv", "SSH_AUTH_SOCK"])
                    .kill_on_drop(true)
                    .output()
                    .await
                    .map_err(|_| AGENT_UNAVAILABLE)?;
                let path = std::str::from_utf8(&output.stdout)
                    .map_err(|_| AGENT_UNAVAILABLE)?
                    .trim();
                if output.status.success() && !path.is_empty() {
                    AgentClient::connect_uds(path).await
                } else {
                    agent
                }
            } else {
                agent
            };
            agent
        }
    };
    #[cfg(windows)]
    let agent = {
        let configured = std::env::var("SSH_AUTH_SOCK").ok();
        let pipe = socket
            .filter(|s| !s.is_empty())
            .or(configured.as_deref())
            .unwrap_or(r"\\.\pipe\openssh-ssh-agent");
        let local_pipe = pipe.to_ascii_lowercase();
        if !(local_pipe.starts_with(r"\\.\pipe\") || local_pipe.starts_with(r"\\?\pipe\")) {
            return Err(AGENT_UNAVAILABLE.into());
        }
        AgentClient::connect_named_pipe(pipe).await
    };
    agent
        .map(AgentClient::dynamic)
        .map_err(|_| AGENT_UNAVAILABLE.into())
}

fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

async fn identities(agent: &mut SystemAgent) -> Result<Vec<(PublicKey, String)>, String> {
    Ok(agent
        .request_identities()
        .await
        .map_err(|_| AGENT_UNAVAILABLE)?
        .into_iter()
        .filter_map(|identity| match identity {
            AgentIdentity::PublicKey { key, comment }
                if !matches!(
                    key.algorithm(),
                    Algorithm::SkEd25519 | Algorithm::SkEcdsaSha2NistP256
                ) =>
            {
                Some((key, comment))
            }
            _ => None,
        })
        .collect())
}

#[tauri::command]
pub(crate) async fn ssh_agent_identities(socket: Option<String>) -> Result<Vec<AgentKey>, String> {
    tokio::time::timeout(NETWORK_DEADLINE, async {
        let mut agent = open_agent(socket.as_deref()).await?;
        Ok(identities(&mut agent)
            .await?
            .into_iter()
            .map(|(key, comment)| AgentKey {
                fingerprint: fingerprint(&key),
                comment: display_text(&comment, 256),
            })
            .collect())
    })
    .await
    .map_err(|_| AGENT_UNAVAILABLE)?
}

async fn rsa_hash<H: Handler>(
    handle: &Handle<H>,
    algorithm: Algorithm,
) -> Result<Option<HashAlg>, String> {
    if !matches!(algorithm, Algorithm::Rsa { .. }) {
        return Ok(None);
    }
    Ok(handle
        .best_supported_rsa_hash()
        .await
        .map_err(|_| NO_AUTH)?
        .unwrap_or(Some(HashAlg::Sha512)))
}

async fn agent_auth<H: Handler>(
    handle: &mut Handle<H>,
    user: &str,
    socket: Option<&str>,
    identity: Option<&str>,
) -> Result<(), String> {
    let mut agent = open_agent(socket).await?;
    if let Some(binding) = handle.agent_session_binding() {
        // Older and third-party agents can ignore this OpenSSH extension.
        let _ = agent.bind_session(binding, false).await;
    }
    let keys = identities(&mut agent).await?;
    if keys.is_empty() {
        return Err("SSH_AGENT_EMPTY".into());
    }
    let mut found = false;
    let mut signing_failed = false;
    for (key, _) in keys {
        if identity.is_some_and(|selected| selected != fingerprint(&key)) {
            continue;
        }
        found = true;
        let hash = rsa_hash(handle, key.algorithm()).await?;
        match handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
        {
            Ok(result) if result.success() => return Ok(()),
            Ok(_) => (),
            Err(_) => signing_failed = true,
        }
    }
    Err(if !found {
        "SSH_AGENT_IDENTITY_MISSING"
    } else if signing_failed {
        "SSH_AGENT_SIGN_FAILED"
    } else {
        NO_AUTH
    }
    .into())
}

pub(crate) async fn password<H: Handler>(
    handle: &mut Handle<H>,
    user: &str,
    password: Zeroizing<String>,
) -> Result<(), String> {
    let result = handle
        .authenticate_password(user, password.to_string())
        .await
        .map_err(|_| "SSH_CONNECT_FAILED: password authentication did not complete")?;
    result.success().then_some(()).ok_or_else(|| NO_AUTH.into())
}

#[cfg(not(target_env = "ohos"))]
async fn read_key_file(path: std::path::PathBuf) -> Result<Zeroizing<String>, String> {
    tokio::task::spawn_blocking(move || {
        if !path
            .metadata()
            .map_err(|_| "SSH_KEY_FILE_INVALID")?
            .is_file()
        {
            return Err("SSH_KEY_FILE_INVALID");
        }
        let file = std::fs::File::open(path).map_err(|_| "SSH_KEY_FILE_INVALID")?;
        let mut text = Zeroizing::new(String::new());
        file.take(MAX_KEY_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|_| KEY_INVALID)?;
        if text.len() as u64 > MAX_KEY_BYTES {
            return Err(KEY_INVALID);
        }
        Ok(text)
    })
    .await
    .map_err(|_| KEY_INVALID)?
    .map_err(str::to_owned)
}

enum KeyDecode {
    Loaded(PrivateKey),
    Encrypted,
    Invalid,
}

async fn decode_key(
    text: Arc<Zeroizing<String>>,
    passphrase: Option<Zeroizing<String>>,
) -> Result<KeyDecode, String> {
    tokio::task::spawn_blocking(move || {
        if text.trim_start().starts_with("PuTTY-User-Key-File-") {
            return KeyDecode::Invalid;
        }
        match decode_secret_key(text.trim(), passphrase.as_ref().map(|p| p.as_str())) {
            Ok(key)
                if !matches!(
                    key.algorithm(),
                    Algorithm::SkEd25519 | Algorithm::SkEcdsaSha2NistP256
                ) =>
            {
                KeyDecode::Loaded(key)
            }
            Ok(_) => KeyDecode::Invalid,
            Err(KeyError::KeyIsEncrypted) => KeyDecode::Encrypted,
            Err(_)
                if text
                    .trim_start()
                    .starts_with("-----BEGIN ENCRYPTED PRIVATE KEY-----") =>
            {
                KeyDecode::Encrypted
            }
            Err(_) => KeyDecode::Invalid,
        }
    })
    .await
    .map_err(|_| KEY_INVALID.into())
}

async fn unlock_key(
    text: Zeroizing<String>,
    saved_passphrase: Option<Zeroizing<String>>,
    prompts: &Prompts<'_>,
) -> Result<PrivateKey, String> {
    let text = Arc::new(text);
    match decode_key(text.clone(), None).await? {
        KeyDecode::Loaded(key) => return Ok(key),
        KeyDecode::Encrypted => (),
        KeyDecode::Invalid => return Err(KEY_INVALID.into()),
    }
    let mut retry = saved_passphrase.is_some();
    if let Some(passphrase) = saved_passphrase {
        if let KeyDecode::Loaded(key) = decode_key(text.clone(), Some(passphrase)).await? {
            return Ok(key);
        }
    }
    loop {
        let mut answer = prompts.ask(ChallengeKind::Passphrase { retry }).await?;
        let passphrase = answer
            .values
            .pop()
            .filter(|_| answer.values.is_empty() && answer.otp_index.is_none())
            .ok_or(CANCELLED)?;
        if let KeyDecode::Loaded(key) = decode_key(text.clone(), Some(passphrase)).await? {
            return Ok(key);
        }
        retry = true;
    }
}

async fn public_key_auth<H: Handler>(
    handle: &mut Handle<H>,
    user: &str,
    key: PrivateKey,
) -> Result<(), String> {
    let hash = rsa_hash(handle, key.algorithm()).await?;
    let result = handle
        .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
        .await
        .map_err(|_| NO_AUTH)?;
    result.success().then_some(()).ok_or_else(|| NO_AUTH.into())
}

fn display_text(text: &str, maximum: usize) -> String {
    text.chars()
        .filter(|&c| c == '\n' || !c.is_control())
        .take(maximum)
        .collect()
}

async fn network<T, E>(
    target: &str,
    operation: impl Future<Output = Result<T, E>>,
) -> Result<Result<T, E>, String> {
    tokio::time::timeout(NETWORK_DEADLINE, operation)
        .await
        .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {target}"))
}

async fn keyboard_interactive<
    H: Handler,
    F: Future<Output = Result<Option<Zeroizing<String>>, String>>,
>(
    handle: &mut Handle<H>,
    user: &str,
    prompts: &Prompts<'_>,
    otp_available: bool,
    mut prepare_response: impl FnMut(bool) -> F,
) -> Result<(), String> {
    let mut reply = network(
        prompts.target,
        handle.authenticate_keyboard_interactive_start(user, None::<String>),
    )
    .await?
    .map_err(|_| NO_AUTH)?;
    let mut rounds = 0;
    loop {
        let answers = match reply {
            KeyboardInteractiveAuthResponse::Success => return Ok(()),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Err(NO_AUTH.into()),
            KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts: questions,
            } => {
                if rounds == MAX_ROUNDS {
                    return Err(NO_AUTH.into());
                }
                rounds += 1;
                let count = questions.len();
                if count == 0 && name.is_empty() && instructions.is_empty() {
                    Vec::new()
                } else {
                    let otp_allowed =
                        otp_available && questions.iter().any(|question| !question.echo);
                    let questions: Vec<_> = questions
                        .into_iter()
                        .map(|question| Question {
                            label: display_text(&question.prompt, 2048),
                            echo: question.echo,
                        })
                        .collect();
                    let echo: Vec<_> = questions.iter().map(|question| question.echo).collect();
                    let mut answer = prompts
                        .ask(ChallengeKind::KeyboardInteractive {
                            name: display_text(&name, 256),
                            instructions: display_text(&instructions, 4096),
                            prompts: questions,
                            otp_available: otp_allowed,
                        })
                        .await?;
                    if answer.values.len() != count {
                        return Err(CANCELLED.into());
                    }
                    if answer
                        .otp_index
                        .is_some_and(|index| !otp_allowed || echo.get(index) != Some(&false))
                    {
                        return Err(CANCELLED.into());
                    }
                    let code = prepare_response(answer.otp_index.is_some()).await?;
                    if let Some(index) = answer.otp_index {
                        answer.values[index] = code.ok_or(CANCELLED)?;
                    }
                    answer
                        .values
                        .into_iter()
                        .map(|mut value| std::mem::take(&mut *value))
                        .collect()
                }
            }
        };
        reply = network(
            prompts.target,
            handle.authenticate_keyboard_interactive_respond(answers),
        )
        .await?
        .map_err(|_| NO_AUTH)?;
    }
}

pub(crate) async fn authenticate<H: Handler>(
    app: AppHandle,
    handle: &mut Handle<H>,
    target: &HostTarget,
    label: &str,
    credentials: SshCredentials,
    channel: Channel<Challenge>,
) -> Result<(), String> {
    let pending = app.state::<Pending>();
    let send = |challenge| channel.send(challenge).map_err(|_| CANCELLED.into());
    let prompts = Prompts {
        pending: &pending,
        target: label,
        send: &send,
    };
    let user = &credentials.username;
    match target.auth_method {
        AuthMethod::Password => {
            let value = match credentials.primary {
                Some(reference) => storage::read_secret(app.clone(), reference).await?,
                None => {
                    let mut answer = prompts.ask(ChallengeKind::Password).await?;
                    if answer.values.len() != 1 {
                        return Err(CANCELLED.into());
                    }
                    answer.values.pop().ok_or(CANCELLED)?
                }
            };
            storage::blocking(app, |storage| storage.require_unlocked()).await?;
            network(label, password(handle, user, value)).await?
        }
        AuthMethod::SavedKey | AuthMethod::KeyFile => {
            let text = if target.auth_method == AuthMethod::KeyFile {
                // HarmonyOS grants access to a user-selected document for this connection.
                // Never interpret a path from an imported host as a sandbox file.
                #[cfg(target_env = "ohos")]
                {
                    import_key(app.clone()).await?
                }
                #[cfg(not(target_env = "ohos"))]
                {
                    let path = target
                        .identity_file
                        .as_ref()
                        .ok_or("SSH_KEY_FILE_INVALID")?;
                    network(
                        label,
                        read_key_file(data_studio_agent::net::ssh_config::expand_home(path)),
                    )
                    .await??
                }
            } else {
                let reference = credentials.primary.ok_or("SSH_CREDENTIAL_MISSING")?;
                storage::private_key(app.clone(), reference).await?
            };
            let saved_passphrase = match credentials.passphrase {
                Some(reference) => Some(storage::read_secret(app.clone(), reference).await?),
                None => None,
            };
            let key = unlock_key(text, saved_passphrase, &prompts).await?;
            storage::blocking(app, |storage| storage.require_unlocked()).await?;
            network(label, public_key_auth(handle, user, key)).await?
        }
        AuthMethod::Agent => {
            network(
                label,
                agent_auth(
                    handle,
                    user,
                    target.agent_socket.as_deref(),
                    target.agent_identity.as_deref(),
                ),
            )
            .await?
        }
        AuthMethod::KeyboardInteractive => {
            let otp = credentials.otp;
            keyboard_interactive(handle, user, &prompts, otp.is_some(), |use_otp| {
                let app = app.clone();
                let otp = otp.clone();
                async move {
                    if use_otp {
                        let reference = otp.ok_or("SSH_CREDENTIAL_MISSING")?;
                        storage::otp_code(app, reference).await.map(Some)
                    } else {
                        storage::blocking(app, |storage| storage.require_unlocked()).await?;
                        Ok(None)
                    }
                }
            })
            .await
        }
    }
}

#[cfg(test)]
mod tests;
