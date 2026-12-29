//! Local operation receipts contain no command arguments, file contents or terminal output.
use crate::{ai_permissions::LOCAL_CONNECTION_ID, jobs::Owner, storage};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

const LIMIT: usize = 128;
const DENIED: &str = "AGENT_ACCESS_REVOKED";
const STALE: &str = "AGENT_REQUEST_EXPIRED";
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn uuid() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target {
    host_id: String,
    connection_id: String,
    session_id: Option<String>,
    environment: Option<String>,
    label: String,
    route: Vec<String>,
    revisions: Vec<i64>,
}

pub(crate) fn unlocked(app: &AppHandle) -> bool {
    storage::with(app, |store| Ok(!store.is_locked())).unwrap_or(false)
}

impl Target {
    pub fn capture(
        app: &AppHandle,
        id: &str,
        session: Option<&str>,
        label: &str,
    ) -> Result<Self, String> {
        storage::with(app, |store| {
            if store.is_locked() {
                return Err(DENIED);
            }
            let mut target = Self {
                connection_id: id.into(),
                session_id: session.map(str::to_owned),
                label: label.into(),
                ..Self::default()
            };
            if id == LOCAL_CONNECTION_ID || id.is_empty() {
                return Ok(target);
            }
            let connection = store.connection_record(id)?;
            let host = store.host_record(&connection.host_id)?;
            target.environment = host.environment;
            target.host_id = connection.host_id;
            for hop in connection.route_hops {
                let row = store.connection_record(&hop)?;
                target
                    .route
                    .push(format!("{}:{}", row.effective_host, row.port));
                target.revisions.push(row.revision);
            }
            target.revisions.push(connection.revision);
            Ok(target)
        })
        .map_err(str::to_owned)
    }
    fn current(&self, app: &AppHandle) -> bool {
        Self::capture(
            app,
            &self.connection_id,
            self.session_id.as_deref(),
            &self.label,
        )
        .as_ref()
        .ok()
            == Some(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Phase {
    Requested,
    WaitingApproval,
    WaitingInput,
    Approved,
    Dispatched,
    Running,
    OutputAvailable,
    CancelRequested,
    Cancelled,
    Rejected,
    Expired,
    Revoked,
    Succeeded,
    Failed,
    Unknown,
}
impl Phase {
    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Cancelled
                | Self::Rejected
                | Self::Expired
                | Self::Revoked
                | Self::Succeeded
                | Self::Failed
                | Self::Unknown
        )
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    sequence: u64,
    phase: Phase,
    at: u64,
    cause: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Operation {
    id: String,
    task_id: String,
    request_id: String,
    attempt_id: Option<String>,
    caller_id: String,
    caller: String,
    source: &'static str,
    #[serde(skip)]
    owner: Owner,
    #[serde(skip)]
    payload: [u8; 32],
    #[serde(skip)]
    withheld: bool,
    target: Target,
    capability: String,
    phase: Phase,
    started_at: u64,
    events: Vec<Event>,
    #[serde(skip)]
    deadline: Option<Instant>,
    expires_at: Option<u64>,
    job_id: Option<String>,
}
impl Operation {
    fn event(&mut self, phase: Phase, cause: &'static str) {
        if self.phase.terminal() || self.events.last().is_some_and(|e| e.phase == phase) {
            return;
        }
        self.phase = phase;
        self.events.push(Event {
            sequence: self.events.len() as u64 + 1,
            phase,
            at: now(),
            cause,
        });
    }
    fn interrupt(&mut self, cause: &'static str) {
        self.event(
            if self.attempt_id.is_some() {
                Phase::Unknown
            } else if cause == "interrupted" {
                Phase::Cancelled
            } else {
                Phase::Revoked
            },
            cause,
        );
    }
    fn expire(&mut self) {
        if self.attempt_id.is_none() && self.deadline.is_some_and(|d| Instant::now() >= d) {
            self.event(Phase::Expired, "timeout");
        }
    }
}

struct Baseline {
    caller: String,
    target: Target,
    path: String,
    revision: String,
    text: String,
    until: Instant,
}

#[derive(Default)]
struct Book {
    entries: VecDeque<Operation>,
    blocked: HashMap<Owner, String>,
    taken: HashMap<(Owner, Option<String>), String>,
    paused: bool,
    // Scope temporary diagnostic grants to the exact caller, route and live terminal.
    diagnostics: HashMap<String, (Target, Instant)>,
    // Redacted baselines are separate from receipts and never serialized.
    baselines: VecDeque<Baseline>,
}
#[derive(Clone, Default)]
pub(crate) struct Tasks(Arc<Mutex<Book>>);

#[derive(Clone)]
pub(crate) struct Ticket {
    tasks: Tasks,
    pub id: String,
    pub request: String,
    pub target: Target,
}
impl Tasks {
    fn lock(&self) -> MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn allowed(&self, owner: &Owner, session: Option<&str>) -> bool {
        let b = self.lock();
        !b.paused
            && !b.blocked.contains_key(owner)
            && !b
                .taken
                .contains_key(&(owner.clone(), session.map(str::to_owned)))
    }
    pub fn start(
        &self,
        owner: Owner,
        target: Target,
        capability: &str,
        args: &serde_json::Value,
    ) -> Result<Ticket, String> {
        let mut book = self.lock();
        if book.paused
            || book.blocked.contains_key(&owner)
            || book
                .taken
                .contains_key(&(owner.clone(), target.session_id.clone()))
        {
            return Err(DENIED.into());
        }
        book.diagnostics.retain(|_, (_, end)| Instant::now() < *end);
        for item in book.entries.iter_mut() {
            item.expire()
        }
        let caller_id = book
            .entries
            .iter()
            .find(|t| t.owner == owner)
            .map(|t| t.caller_id.clone())
            .or_else(|| {
                book.taken
                    .iter()
                    .find(|((o, _), _)| o == &owner)
                    .map(|(_, id)| id.clone())
            })
            .unwrap_or_else(uuid);
        if book.entries.len() >= LIMIT {
            let idx = book
                .entries
                .iter()
                .rposition(|t| t.phase.terminal())
                .ok_or("AGENT_BUSY")?;
            book.entries.remove(idx);
        }
        let (source, caller) = match &owner {
            Owner::Assistant(_) => ("assistant", "Assistant".to_string()),
            Owner::Mcp(client, _) => ("mcp", crate::terminal_context::redact(client)),
        };
        let ticket = Ticket {
            tasks: self.clone(),
            id: uuid(),
            request: uuid(),
            target: target.clone(),
        };
        let task_id = if capability == crate::jobs::JOB {
            args["job_id"]
                .as_str()
                .and_then(|id| {
                    book.entries.iter().find(|o| {
                        o.owner == owner && o.target == target && o.job_id.as_deref() == Some(id)
                    })
                })
                .map(|o| o.task_id.clone())
        } else {
            None
        }
        .unwrap_or_else(|| ticket.id.clone());
        let mut item = Operation {
            task_id,
            id: ticket.id.clone(),
            request_id: ticket.request.clone(),
            attempt_id: None,
            caller_id,
            payload: Sha256::digest(args.to_string()).into(),
            withheld: false,
            owner,
            caller,
            source,
            capability: capability.into(),
            phase: Phase::Requested,
            events: vec![],
            started_at: now(),
            deadline: None,
            expires_at: None,
            job_id: None,
            target,
        };
        item.event(Phase::Requested, "request");
        book.entries.push_front(item);
        Ok(ticket)
    }

    // A later re-share must never resurrect the old grant or a pending decision.
    pub fn revoke_mcp(&self, host: Option<&str>, session: Option<&str>) {
        let mut b = self.lock();
        let matches = |t: &Target| {
            host.is_none_or(|h| h == t.connection_id)
                && session.is_none_or(|id| Some(id) == t.session_id.as_deref())
        };
        b.diagnostics.retain(|_, (target, _)| !matches(target));
        b.baselines.retain(|r| !matches(&r.target));
        for t in &mut b.entries {
            if matches!(t.owner, Owner::Mcp(..))
                && matches(&t.target)
                && (session.is_none()
                    || matches!(
                        t.capability.as_str(),
                        "anyterm__read_terminal_output"
                            | "anyterm__host_resources"
                            | "anyterm__sftp_list"
                            | "anyterm__sftp_read"
                            | "anyterm__sftp_write"
                    ))
            {
                t.withheld = true;
                t.interrupt("revoked");
            }
        }
    }
    pub fn interrupt(&self, session: Option<&str>, cause: &'static str) {
        let mut book = self.lock();
        book.baselines
            .retain(|r| session.is_some() && r.target.session_id.as_deref() != session);
        book.diagnostics
            .retain(|_, (t, _)| session.is_some() && t.session_id.as_deref() != session);
        for item in &mut book.entries {
            if session.is_none() || item.target.session_id.as_deref() == session {
                item.withheld = true;
                item.interrupt(cause)
            }
        }
    }
    pub fn lookup(
        &self,
        id: &str,
        target: &Target,
        thread: &str,
        name: &str,
        args: &serde_json::Value,
    ) -> Option<Ticket> {
        let b = self.lock();
        let item = b.entries.iter().find(|item| {
            item.id == id
                && item.capability == name
                && item.payload == <[u8; 32]>::from(Sha256::digest(args.to_string()))
                && &item.target == target
                && matches!(&item.owner,Owner::Assistant(s) if s==thread)
        })?;
        Some(Ticket {
            tasks: self.clone(),
            id: item.id.clone(),
            request: item.request_id.clone(),
            target: target.clone(),
        })
    }
    pub fn forget(&self, thread: Option<&str>) {
        let mut book = self.lock();

        book.baselines.clear();
        book.entries.retain(|t| {
            !t.phase.terminal()
                || !matches!(&t.owner,Owner::Assistant(s) if thread.is_none_or(|id|id==s))
        });
    }
}
impl Ticket {
    fn update<T>(&self, f: impl FnOnce(&mut Operation) -> T) -> Result<T, String> {
        let mut book = self.tasks.lock();
        let item = book
            .entries
            .iter_mut()
            .find(|i| i.id == self.id)
            .ok_or(STALE)?;
        item.expire();
        if item.phase.terminal() {
            return Err(STALE.into());
        }
        Ok(f(item))
    }
    pub fn active(&self) -> bool {
        self.update(|_| ()).is_ok()
    }
    pub fn valid(&self, app: &AppHandle) -> bool {
        self.target.current(app) && self.active()
    }
    pub fn can_release(&self) -> bool {
        let book = self.tasks.lock();
        book.entries.iter().any(|t| {
            t.id == self.id
                && !t.withheld
                && matches!(
                    t.phase,
                    Phase::Running
                        | Phase::OutputAvailable
                        | Phase::CancelRequested
                        | Phase::Succeeded
                        | Phase::Failed
                        | Phase::Unknown
                )
        })
    }
    pub fn releasable(&self, app: &AppHandle, background: bool) -> bool {
        self.target.current(app)
            && if background {
                self.can_release()
            } else {
                self.active()
            }
    }
    pub fn expires_at(&self) -> Option<u64> {
        self.tasks
            .lock()
            .entries
            .iter()
            .find(|e| e.id == self.id)
            .and_then(|e| e.expires_at)
    }
    pub fn waiting(&self, ttl: Duration) -> Result<(), String> {
        self.update(|t| {
            if t.phase != Phase::Requested {
                return Err(STALE.to_owned());
            }
            t.deadline = Some(Instant::now() + ttl);
            t.expires_at = Some(now() + ttl.as_millis() as u64);
            t.event(Phase::WaitingApproval, "review");
            Ok(())
        })?
    }
    pub fn decide(&self, request: &str, approve: bool) -> Result<(), String> {
        self.update(|t| {
            if t.request_id != request || t.phase != Phase::WaitingApproval {
                return Err(STALE.to_owned());
            }
            t.event(
                if approve {
                    Phase::Approved
                } else {
                    Phase::Rejected
                },
                "operator",
            );
            Ok(())
        })?
    }
    pub fn dispatch(&self) -> Result<(), String> {
        self.update(|t| {
            if t.phase == Phase::Requested {
                t.event(Phase::Approved, "policy")
            }
            if t.phase != Phase::Approved {
                return Err(STALE.to_owned());
            }
            t.attempt_id = Some(uuid());
            t.event(Phase::Dispatched, "dispatch");
            Ok(())
        })?
    }
    pub fn await_terminal(&self, id: &str) -> Result<(), String> {
        self.update(|t| {
            if t.phase != Phase::Dispatched
                || t.capability != "anyterm__open_session"
                || t.target.session_id.is_some()
                || id.trim().is_empty()
            {
                return Err(STALE.to_owned());
            }
            t.target.session_id = Some(id.into());
            t.event(Phase::WaitingInput, "terminal");
            Ok(())
        })?
    }
    pub fn running(&self, job_id: Option<&str>) {
        let _ = self.update(|t| {
            if matches!(t.phase, Phase::Dispatched | Phase::WaitingInput) {
                t.job_id = job_id.map(str::to_owned);
                t.event(Phase::Running, "accepted");
            }
        });
    }
    pub fn output(&self) {
        let _ = self.update(|t| {
            if matches!(t.phase, Phase::Dispatched | Phase::Running) {
                t.event(Phase::OutputAvailable, "output")
            }
        });
    }
    pub fn finish(&self, phase: Phase, cause: &'static str) {
        let _ = self.update(|t| t.event(phase, cause));
    }
    pub fn complete(&self, code: Option<i64>) {
        match code {
            Some(0) => self.finish(Phase::Succeeded, "exit"),
            Some(_) => self.finish(Phase::Failed, "exit"),
            None => self.finish(Phase::Unknown, "missingExit"),
        }
    }
    pub fn interrupted(&self, cause: &'static str) {
        let _ = self.update(|t| {
            if t.job_id.is_none() {
                t.interrupt(cause)
            }
        });
    }
    pub fn guard(&self) -> Guard {
        Guard(self.clone())
    }
    pub fn remember_read(&self, path: &str, doc: &crate::sftp::Document) {
        if doc.text.len() > 64 * 1024 {
            return;
        }
        let mut b = self.tasks.lock();
        let Some(t) = b.entries.iter().find(|t| {
            t.id == self.id && !t.phase.terminal() && t.capability == "anyterm__sftp_read"
        }) else {
            return;
        };
        let caller = t.caller_id.clone();
        b.baselines.truncate(7);
        b.baselines.push_front(Baseline {
            caller,
            target: self.target.clone(),
            path: path.into(),
            revision: doc.revision.clone(),
            text: crate::terminal_context::redact(&doc.text),
            until: Instant::now() + Duration::from_secs(300),
        });
    }
    pub fn preview(&self, args: &serde_json::Value) -> serde_json::Value {
        let mut view = args.clone();
        if let Some(map) = view.as_object_mut() {
            map.remove("previous");
        }
        let Some(content) = args["content"].as_str() else {
            return view;
        };
        view["content"] = crate::terminal_context::redact(content).into();
        let b = self.tasks.lock();
        if let Some(t) = b
            .entries
            .iter()
            .find(|t| t.id == self.id && !t.phase.terminal())
        {
            if let Some(prior) = b.baselines.iter().find(|r| {
                r.caller == t.caller_id
                    && r.target == self.target
                    && r.path == args["path"]
                    && r.revision == args["revision"]
                    && Instant::now() < r.until
            }) {
                view["previous"] = prior.text.clone().into();
            }
        }
        view
    }
    pub fn diagnostic(&self) -> bool {
        let book = self.tasks.lock();
        book.entries
            .iter()
            .find(|t| t.id == self.id)
            .is_some_and(|t| {
                t.capability == "anyterm__host_resources"
                    && book
                        .diagnostics
                        .get(&t.caller_id)
                        .is_some_and(|(target, end)| target == &t.target && Instant::now() < *end)
            })
    }
    pub fn allow_diagnostic(&self) -> Result<(), String> {
        let mut book = self.tasks.lock();
        let t = book
            .entries
            .iter()
            .find(|t| {
                t.id == self.id
                    && t.phase == Phase::Approved
                    && t.capability == "anyterm__host_resources"
            })
            .ok_or(STALE)?;
        if t.deadline.is_none_or(|d| Instant::now() >= d) {
            return Err(STALE.into());
        }
        let key = t.caller_id.clone();
        book.diagnostics.insert(
            key,
            (
                self.target.clone(),
                Instant::now() + Duration::from_secs(300),
            ),
        );
        Ok(())
    }
}
pub(crate) struct Guard(Ticket);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.interrupted("interrupted")
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    version: u8,
    generated_at: u64,
    taken: Vec<String>,
    restricted: Vec<String>,
    entries: Vec<Operation>,
    blocked: Vec<String>,
    paused: bool,
    temporary: HashMap<String, u64>,
}

#[tauri::command]
pub(crate) async fn agent_activity(
    app: AppHandle,
    tasks: State<'_, Tasks>,
) -> Result<Snapshot, String> {
    if !unlocked(&app) {
        return Err(DENIED.into());
    }
    let mut b = tasks.lock();
    for t in &mut b.entries {
        t.expire()
    }
    b.diagnostics
        .retain(|_, (_, deadline)| Instant::now() < *deadline);
    b.baselines.retain(|r| Instant::now() < r.until);
    Ok(Snapshot {
        version: 1,
        restricted: b
            .blocked
            .values()
            .chain(b.taken.values())
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        generated_at: now(),
        taken: b
            .entries
            .iter()
            .filter(|t| {
                b.taken
                    .contains_key(&(t.owner.clone(), t.target.session_id.clone()))
            })
            .map(|t| t.id.clone())
            .collect(),
        entries: b.entries.iter().cloned().collect(),
        blocked: b.blocked.values().cloned().collect(),
        paused: b.paused,
        temporary: b
            .entries
            .iter()
            .filter_map(|t| {
                let (target, end) = b.diagnostics.get(&t.caller_id)?;
                (target == &t.target).then(|| {
                    (
                        t.id.clone(),
                        now() + end.saturating_duration_since(Instant::now()).as_millis() as u64,
                    )
                })
            })
            .collect(),
    })
}

// Persist only the global stop switch. A reboot must never re-enable agent
// access. A marker contains no session identifiers or capabilities.
const PAUSE_MARKER: &str = "agent-access-paused";
pub(crate) fn restore(app: &AppHandle) {
    let paused = storage::app_dir(app)
        .map(|dir| dir.join(PAUSE_MARKER).try_exists().unwrap_or(true))
        .unwrap_or(true);
    app.state::<Tasks>().lock().paused = paused;
}

fn set_pause(dir: &std::path::Path, paused: bool) -> std::io::Result<()> {
    let marker = dir.join(PAUSE_MARKER);
    if paused {
        std::fs::create_dir_all(dir)?;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(marker)
        {
            Ok(file) => file.sync_all(),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    } else {
        match std::fs::remove_file(marker) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

#[tauri::command]
pub(crate) fn control_agent(
    app: AppHandle,
    tasks: State<'_, Tasks>,
    action: String,
    id: Option<String>,
) -> Result<(), String> {
    if !unlocked(&app) {
        return Err(DENIED.into());
    }
    let persist = |paused| {
        set_pause(&storage::app_dir(&app)?, paused)
            .map_err(|_| "AGENT_ACCESS_SAVE_FAILED".to_string())
    };
    if action == "resumeAll" {
        persist(false)?;
    }
    let cancel = tasks.control(&action, id.as_ref())?;
    if action == "revokeAll" {
        app.state::<crate::agent::Runtime>().cancel_all()
    } else if let Some(thread) = cancel {
        app.state::<crate::agent::Runtime>().cancel(&thread)
    }
    crate::mcp_bridge::prune_requests(&app, action == "revokeAll");
    if action == "revokeAll" {
        persist(true)?;
    }
    Ok(())
}

pub(crate) fn invalidate(app: &AppHandle) {
    if let Some(tasks) = app.try_state::<Tasks>() {
        tasks.interrupt(None, "locked");
    }
    if let Some(agent) = app.try_state::<crate::agent::Runtime>() {
        agent.cancel_all()
    }
    crate::mcp_bridge::prune_requests(app, true);
}

impl Tasks {
    fn control(&self, action: &str, id: Option<&String>) -> Result<Option<String>, String> {
        let mut b = self.lock();
        let mut cancel = None;
        match action {
            "resumeAll" => {
                b.paused = false;
                return Ok(None);
            }
            "revokeAll" => {
                b.paused = true;
                b.diagnostics.clear();
                b.baselines.clear();
                for t in &mut b.entries {
                    t.withheld = true;
                    t.interrupt("revoked")
                }
            }
            "clear" => {
                b.diagnostics.clear();
                b.baselines.clear();
                b.entries.retain(|t| !t.phase.terminal());
                return Ok(None);
            }
            "unblock" => {
                let caller = id.ok_or(STALE)?;
                b.taken.retain(|_, v| v != caller);
                b.blocked.retain(|_, v| v != caller);
                return Ok(None);
            }
            "takeOver" | "revoke" | "resume" | "endGrant" => {
                let item = b.entries.iter().find(|t| Some(&t.id) == id).ok_or(STALE)?;
                let caller = item.caller_id.clone();
                let session = item.target.session_id.clone();
                let owner = item.owner.clone();
                if action == "resume" {
                    if b.blocked.remove(&owner).is_none() {
                        b.taken.remove(&(owner, session));
                    }
                    return Ok(None);
                }
                if let Owner::Assistant(thread) = &item.owner {
                    cancel = Some(thread.clone())
                }
                b.diagnostics.remove(&caller);
                b.baselines.retain(|r| r.caller != caller);
                if action == "endGrant" {
                    return Ok(None);
                }
                let takeover = action == "takeOver";
                if takeover {
                    b.taken.insert((owner, session.clone()), caller.clone());
                } else {
                    b.blocked.insert(owner, caller.clone());
                }
                for t in &mut b.entries {
                    if t.caller_id == caller
                        && (!takeover || (t.target.session_id == session && t.job_id.is_none()))
                    {
                        t.withheld = true;
                        t.interrupt(if takeover { "takeover" } else { "revoked" });
                    }
                }
            }
            _ => return Err(STALE.into()),
        }

        Ok(cancel)
    }
}
#[cfg(test)]
mod tests;
