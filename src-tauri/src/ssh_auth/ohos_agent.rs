//! An app-scoped SSH agent. Only the authentication code can obtain an
//! endpoint. Imported socket paths never become capabilities on HarmonyOS.
use super::*;
use russh::keys::agent::{server, Constraint};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::{io::DuplexStream, sync::mpsc};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[derive(Clone)]
struct Access(Arc<AtomicBool>);

impl server::Agent for Access {
    async fn confirm_request(&self, _: server::MessageType) -> bool {
        self.0.load(Ordering::Acquire) && crate::ohos::foreground()
    }
}

struct Session {
    connections: mpsc::UnboundedSender<std::io::Result<DuplexStream>>,
    access: Access,
}

impl Session {
    fn start() -> Self {
        let (connections, mut requests) = mpsc::unbounded_channel();
        let listener = futures_util::stream::poll_fn(move |cx| requests.poll_recv(cx));
        let access = Access(Arc::new(AtomicBool::new(true)));
        tokio::spawn(server::serve(listener, access.clone()));
        Self {
            connections,
            access,
        }
    }
}

pub(crate) fn clear() {
    if let Some(session) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take() {
        session.access.0.store(false, Ordering::Release);
    }
}

pub(super) async fn open_agent(_: Option<&str>) -> Result<SystemAgent, String> {
    let mut slot = SESSION.lock().map_err(|_| AGENT_UNAVAILABLE)?;
    if !crate::ohos::foreground() {
        return Err(AGENT_UNAVAILABLE.into());
    }
    let session = slot.get_or_insert_with(Session::start);
    let (client, server) = tokio::io::duplex(64 * 1024);
    session
        .connections
        .send(Ok(server))
        .map_err(|_| AGENT_UNAVAILABLE)?;
    Ok(AgentClient::connect(client).dynamic())
}

#[tauri::command]
pub(crate) fn clear_ssh_agent() {
    clear();
}

#[tauri::command]
pub(crate) async fn load_ssh_agent_key(
    app: AppHandle,
    on_auth: Channel<Challenge>,
) -> Result<String, String> {
    storage::blocking(app.clone(), |s| s.require_unlocked()).await?;
    let text = import_key(app.clone()).await?;
    // Acquire the endpoint before prompting. A lock or background event
    // revokes this endpoint even if the app becomes active again.
    let mut agent = open_agent(None).await?;
    let pending = app.state::<Pending>();
    let send = |challenge| on_auth.send(challenge).map_err(|_| CANCELLED.into());
    let prompts = Prompts {
        pending: &pending,
        target: "AnyTerm SSH Agent",
        send: &send,
    };
    let key = unlock_key(text, None, &prompts).await?;
    storage::blocking(app.clone(), |s| s.require_unlocked()).await?;
    tokio::time::timeout(
        NETWORK_DEADLINE,
        agent.add_identity(&key, &[Constraint::KeyLifetime { seconds: 3600 }]),
    )
    .await
    .map_err(|_| AGENT_UNAVAILABLE)?
    .map_err(|_| AGENT_UNAVAILABLE)?;
    Ok(fingerprint(key.public_key()))
}
