//! Bounded, in-memory SSH jobs. Only the existing approved Assistant and MCP
//! execution paths can start work. Retrying a status request never runs a command.
use crate::{account, agent, ai_permissions, terminal_context, SshSessions};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::watch;
use uuid::Uuid;

pub(crate) const JOB: &str = "anyterm__command_job";
const NOT_FOUND: &str = "Job unavailable for this caller or terminal.";
const MAX_RUNNING: usize = 6;
const LIMIT: usize = 32;
const TIME_LIMIT: u64 = 24 * 60 * 60;

#[derive(Clone, PartialEq)]
pub(crate) enum Owner {
    Assistant(String),
    Mcp(String, String),
}

#[derive(Default)]
pub(crate) struct Progress {
    pub output: terminal_context::Output,
    bytes: AtomicU64,
}

impl Progress {
    pub fn add(&self, n: usize) {
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
}

struct Job {
    id: String,
    session: String,
    owner: Owner,
    label: String,
    command: String,
    started: Instant,
    cancel: watch::Sender<bool>,
    state: JobState,
}

enum JobState {
    Running(Arc<Progress>),
    Finished {
        status: &'static str,
        code: Option<i64>,
        elapsed: u64,
        bytes: u64,
        output: String,
    },
}

impl Job {
    fn running(&self) -> bool {
        matches!(self.state, JobState::Running(_))
    }
    fn view(&self) -> Value {
        let (state, code, elapsed, bytes, output) = match &self.state {
            JobState::Finished {
                status,
                code,
                elapsed,
                bytes,
                output,
            } => (*status, *code, *elapsed, *bytes, output.clone()),
            JobState::Running(progress) => (
                if *self.cancel.borrow() {
                    "stopping"
                } else {
                    "running"
                },
                None,
                self.started.elapsed().as_millis() as u64,
                progress.bytes.load(Ordering::Relaxed),
                progress.output.excerpt(),
            ),
        };
        json!({
            "job_id": self.id,
            "session_id": self.session,
            "target": self.label,
            "source": if matches!(self.owner, Owner::Assistant(_)) {"assistant"} else {"mcp"},
            "command": self.command,
            "status": state,
            "exit_status": code,
            "duration_ms": elapsed,
            "bytes": bytes,
            "output": output
        })
    }
}

#[derive(Default)]
pub(crate) struct Jobs(Mutex<VecDeque<Job>>);

impl Jobs {
    pub fn cancel_session(&self, session: &str) {
        for job in self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|j| j.session == session && j.running())
        {
            job.cancel.send_replace(true);
        }
    }

    pub fn access(&self, owner: &Owner, session: &str, args: &Value) -> Result<Value, String> {
        let id = args["job_id"].as_str().ok_or(NOT_FOUND)?;
        let jobs = self.0.lock().unwrap();
        let job = jobs
            .iter()
            .find(|j| j.id == id && j.session == session && &j.owner == owner)
            .ok_or(NOT_FOUND)?;
        match args["action"].as_str() {
            Some("status") => {}
            Some("cancel") => {
                if job.running() {
                    job.cancel.send_replace(true);
                }
            }
            _ => return Err("Expected status or cancel.".into()),
        }
        Ok(job.view())
    }
}

#[tauri::command]
pub(crate) async fn terminal_jobs(jobs: State<'_, Jobs>) -> Result<Vec<Value>, String> {
    let jobs = jobs.0.lock().map_err(|_| "Job state unavailable.")?;
    Ok(jobs.iter().map(Job::view).collect())
}

#[tauri::command]
pub(crate) fn cancel_terminal_job(jobs: State<'_, Jobs>, job_id: String) -> Result<(), String> {
    let jobs = jobs.0.lock().unwrap();
    let job = jobs.iter().find(|job| job.id == job_id).ok_or(NOT_FOUND)?;
    if job.running() {
        job.cancel.send_replace(true);
    }
    Ok(())
}

pub(crate) async fn start(
    app: &AppHandle,
    owner: Owner,
    connection: &str,
    session: &str,
    target: crate::hosts::HostIdentity,
    command: &str,
    allowed: impl Fn(&AppHandle) -> bool + Send + Sync + 'static,
) -> Result<Value, String> {
    let label = target.label();
    let db = app.state::<agent::Runtime>().database(app).await?.clone();
    if !app
        .state::<SshSessions>()
        .0
        .lock()
        .await
        .get(session)
        .is_some_and(|s| s.connection_id == connection && s.host_identity == target)
        || crate::hosts::review_identity(app, connection)? != target
        || !allowed(app)
        || !account::check_current(app)
    {
        return Err(NOT_FOUND.into());
    }
    let id = Uuid::new_v4().to_string();
    let progress = Arc::new(Progress::default());
    let (cancel, rx) = watch::channel(false);
    let display = terminal_context::redact(command);
    let initial = {
        let jobs = app.state::<Jobs>();
        let mut list = jobs.0.lock().unwrap();
        if list.iter().filter(|j| j.running()).count() >= MAX_RUNNING {
            return Err("Background job limit reached.".into());
        }
        if list.len() >= LIMIT {
            if let Some(i) = list.iter().rposition(|j| !j.running()) {
                list.remove(i);
            }
        }
        let job = Job {
            id: id.clone(),
            session: session.into(),
            owner: owner.clone(),
            label: label.clone(),
            command: display.clone(),
            started: Instant::now(),
            state: JobState::Running(progress.clone()),
            cancel,
        };
        let view = job.view();
        list.push_front(job);
        view
    };
    let _ = app.emit("terminal-jobs-changed", ());
    let app = app.clone();
    let connection = connection.to_owned();
    let session = session.to_owned();
    let command = command.to_owned();
    tauri::async_runtime::spawn(async move {
        let check = || {
            account::check_current(&app)
                && allowed(&app)
                && app
                    .state::<terminal_context::CommandPolicy>()
                    .validate(&command)
                    .is_ok()
                && crate::hosts::review_identity(&app, &connection)
                    .ok()
                    .as_ref()
                    == Some(&target)
        };
        let sessions = app.state::<SshSessions>();
        let res = ai_permissions::run_channel(
            &sessions,
            &|s| s.connection_id == connection && s.host_identity == target,
            &check,
            &session,
            &command,
            &rx,
            TIME_LIMIT,
            true,
            Some(&progress),
        )
        .await;
        let code = res.as_ref().ok().and_then(|v| v["exit_status"].as_i64());
        let status = match (&res, code) {
            (Ok(_), Some(0)) => "completed",
            (Ok(_), Some(_)) => "failed",
            (Err(e), _) if e == "cancelled" => "cancelled",
            (Err(e), _) if e.contains("revoked") => "revoked",
            (Err(e), _) if e.contains("timed out") => "timeout",
            _ => "unknown",
        };
        let output = progress.output.excerpt();
        let duration = {
            let jobs = app.state::<Jobs>();
            let mut list = jobs.0.lock().unwrap();
            let Some(job) = list.iter_mut().find(|j| j.id == id) else {
                return;
            };
            let ms = job.started.elapsed().as_millis() as u64;
            let bytes = progress.bytes.load(Ordering::Relaxed);
            job.state = JobState::Finished {
                status,
                code,
                elapsed: ms,
                bytes,
                output,
            };
            ms
        };
        let _ = app.emit("terminal-jobs-changed", ());
        let _ = app.emit("terminal-job-finished", status);
        let (kind, actor) = match owner {
            Owner::Assistant(_) => ("assistant", "Terminal Assistant".to_owned()),
            Owner::Mcp(name, _) => ("mcp", name),
        };
        let caller = ai_permissions::CallerContext {
            actor_kind: kind.into(),
            actor_name: actor,
            session_id: Some(session),
            target_id: Some(connection),
            target_label: Some(label),
        };
        ai_permissions::record_audit(
            &db,
            caller.audit_entry(
                JOB,
                format!("{id} {status} · {display}"),
                terminal_context::risk_level_str(terminal_context::classify_command_risk(&command)),
                "approved",
                code,
                Some(duration as i64),
                res.err(),
            ),
        )
        .await;
    });
    Ok(initial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_cancel_require_the_original_caller_and_tab() {
        let jobs = Jobs::default();
        let (cancel, rx) = watch::channel(false);
        let owner = Owner::Mcp("client".into(), "caller".into());
        let progress = Arc::new(Progress::default());
        progress.output.append(b"API_TOKEN=test\n");
        progress.add(15);
        jobs.0.lock().unwrap().push_back(Job {
            id: "ticket".into(),
            session: "tab".into(),
            owner: owner.clone(),
            label: "host".into(),
            command: "make".into(),
            started: Instant::now(),
            state: JobState::Running(progress),
            cancel,
        });
        let args = json!({"action":"cancel","job_id":"ticket"});
        assert!(jobs
            .access(&Owner::Assistant("caller".into()), "tab", &args)
            .is_err());
        assert!(jobs
            .access(&Owner::Mcp("client".into(), "other".into()), "tab", &args)
            .is_err());
        assert!(jobs.access(&owner, "different", &args).is_err());
        assert!(!*rx.borrow());
        let status = jobs
            .access(&owner, "tab", &json!({"action":"status","job_id":"ticket"}))
            .unwrap();
        assert_eq!(status["bytes"], 15);
        assert_eq!(status["output"], "API_TOKEN=[redacted]");
        assert_eq!(status["status"], "running");
        assert_eq!(
            jobs.access(&owner, "tab", &args).unwrap()["status"],
            "stopping"
        );
        assert!(*rx.borrow());
    }
}
