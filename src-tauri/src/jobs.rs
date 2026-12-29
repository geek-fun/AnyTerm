//! Bounded, in-memory SSH jobs. Only the existing approved Assistant and MCP
//! execution paths can start work. Retrying a status request never runs a command.
use crate::{agent, ai_permissions, terminal_context, SshSessions};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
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

pub(crate) fn background(args: &Value, local: bool) -> Result<bool, &'static str> {
    match args.get("background") {
        None | Some(Value::Bool(false)) => Ok(false),
        Some(Value::Bool(true)) if local => Err("Background execution requires SSH."),
        Some(Value::Bool(true)) => Ok(true),
        _ => Err("background must be a boolean."),
    }
}

pub(crate) fn validate_action(args: &Value) -> Result<(), &'static str> {
    if !matches!(args["action"].as_str(), Some("status" | "cancel")) {
        return Err("Expected status or cancel.");
    }
    if args["job_id"]
        .as_str()
        .is_none_or(|id| id.trim().is_empty())
    {
        return Err("job_id is required.");
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq, Hash)]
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
    ticket: Option<crate::tasks::Ticket>,
    cancel: watch::Sender<bool>,
    disconnected: bool,
    state: JobState,
}

enum JobState {
    Running(Arc<Progress>),
    Finished {
        status: &'static str,
        error: Option<String>,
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
    fn stop(&mut self, disconnected: bool) {
        if self.running() && !*self.cancel.borrow() {
            if let Some(ref ticket) = self.ticket {
                ticket.finish(
                    crate::tasks::Phase::CancelRequested,
                    if disconnected {
                        "disconnected"
                    } else {
                        "operator"
                    },
                )
            }
            self.disconnected = disconnected;
            self.cancel.send_replace(true);
        }
    }
    fn view(&self) -> Value {
        let (state, code, elapsed, bytes, output, error) = match &self.state {
            JobState::Finished {
                status,
                code,
                elapsed,
                bytes,
                output,
                error,
            } => (
                *status,
                *code,
                *elapsed,
                *bytes,
                output.clone(),
                error.as_deref(),
            ),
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
                None,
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
            "output": output,
            "error": error
        })
    }
}

#[derive(Default)]
pub(crate) struct Jobs(Mutex<VecDeque<Job>>);

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, VecDeque<Job>> {
        // Teardown must still stop live channels if a previous caller panicked.
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn disconnect_session(&self, session: &str) {
        for job in self.lock().iter_mut().filter(|j| j.session == session) {
            job.stop(true);
        }
    }

    pub fn access(&self, owner: &Owner, session: &str, args: &Value) -> Result<Value, String> {
        validate_action(args)?;
        let id = args["job_id"].as_str().ok_or(NOT_FOUND)?;
        let mut jobs = self.lock();
        let job = jobs
            .iter_mut()
            .find(|j| {
                j.id == id
                    && j.session == session
                    && &j.owner == owner
                    && j.ticket.as_ref().is_none_or(|t| t.can_release())
            })
            .ok_or(NOT_FOUND)?;
        if args["action"] == "cancel" {
            job.stop(false);
        }
        Ok(job.view())
    }
}

#[tauri::command]
pub(crate) async fn terminal_jobs(jobs: State<'_, Jobs>) -> Result<Vec<Value>, String> {
    let jobs = jobs.lock();
    Ok(jobs.iter().map(Job::view).collect())
}

#[tauri::command]
pub(crate) fn cancel_terminal_job(
    app: AppHandle,
    jobs: State<'_, Jobs>,
    job_id: String,
) -> Result<(), String> {
    jobs.lock()
        .iter_mut()
        .find(|job| job.id == job_id)
        .ok_or(NOT_FOUND)?
        .stop(false);
    let _ = app.emit("terminal-jobs-changed", ());
    Ok(())
}

fn outcome(
    disconnected: bool,
    code: Option<i64>,
    error: Option<&str>,
) -> (&'static str, Option<String>) {
    match (code, error) {
        (Some(0), _) => ("completed", None),
        (Some(_), _) => ("failed", None),
        _ if disconnected || error == Some(ai_permissions::DISCONNECTED) => ("disconnected", None),
        (_, Some("cancelled")) => ("unknown", None),
        (_, Some(ai_permissions::REVOKED)) => ("revoked", None),
        (_, Some(message)) if message.contains("timed out") => ("timeout", None),
        (_, Some(message)) => ("failed", Some(terminal_context::redact(message))),
        _ => ("unknown", None),
    }
}

pub(crate) async fn start(
    app: &AppHandle,
    owner: Owner,
    connection: &str,
    session: &str,
    target: crate::hosts::HostIdentity,
    command: &str,
    ticket: crate::tasks::Ticket,
    allowed: impl Fn(&AppHandle) -> bool + Send + Sync + 'static,
) -> Result<Value, String> {
    let label = target.label();
    let db = app.state::<agent::Runtime>().database(app).await?.clone();
    let command = command.to_owned();
    let connection = connection.to_owned();
    // Both policy and identity reads can block on the vault or SQLite. Never
    // hold a session lock while waiting for them, including at job admission.
    let check = {
        let app = app.clone();
        let connection = connection.clone();
        let command = command.clone();
        let target = target.clone();
        let receipt = ticket.clone();
        let validate = Arc::new(move || {
            receipt.valid(&app)
                && allowed(&app)
                && app
                    .state::<terminal_context::CommandPolicy>()
                    .validate(&command)
                    .is_ok()
                && crate::hosts::review_identity(&app, &connection)
                    .ok()
                    .as_ref()
                    == Some(&target)
        });
        move || {
            let validate = validate.clone();
            async move {
                tokio::task::spawn_blocking(move || validate())
                    .await
                    .unwrap_or(false)
            }
        }
    };
    if !check().await {
        return Err(NOT_FOUND.into());
    }
    let id = Uuid::new_v4().to_string();
    let progress = Arc::new(Progress::default());
    let (cancel, rx) = watch::channel(false);
    let display = terminal_context::redact(&command);
    let initial = {
        let sessions = app.state::<SshSessions>();
        let live = sessions.0.lock().await;
        if !live
            .get(session)
            .is_some_and(|s| s.connection_id == connection && s.host_identity == target)
        {
            return Err(NOT_FOUND.into());
        }
        let jobs = app.state::<Jobs>();
        let mut list = jobs.lock();
        if list.iter().filter(|j| j.running()).count() >= MAX_RUNNING {
            return Err("Background job limit reached.".into());
        }
        if list.len() >= LIMIT {
            if let Some(i) = list.iter().rposition(|j| !j.running()) {
                list.remove(i);
            }
        }
        let job = Job {
            ticket: Some(ticket.clone()),
            id: id.clone(),
            session: session.into(),
            owner: owner.clone(),
            label: label.clone(),
            command: display.clone(),
            started: Instant::now(),
            state: JobState::Running(progress.clone()),
            cancel,
            disconnected: false,
        };
        let view = job.view();
        ticket.running(Some(&id));
        list.push_front(job);
        view
    };
    let _ = app.emit("terminal-jobs-changed", ());
    let app = app.clone();
    let session = session.to_owned();
    tauri::async_runtime::spawn(async move {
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
        if progress.bytes.load(Ordering::Relaxed) > 0 {
            ticket.output()
        }
        let output = progress.output.excerpt();
        let (duration, status) = {
            let jobs = app.state::<Jobs>();
            let mut list = jobs.lock();
            let Some(job) = list.iter_mut().find(|j| j.id == id) else {
                return;
            };
            let (status, error) = outcome(
                job.disconnected,
                code,
                res.as_ref().err().map(String::as_str),
            );
            let ms = job.started.elapsed().as_millis() as u64;
            let bytes = progress.bytes.load(Ordering::Relaxed);
            ticket.complete(code);
            job.state = JobState::Finished {
                status,
                error,
                code,
                elapsed: ms,
                bytes,
                output,
            };
            (ms, status)
        };
        let _ = app.emit("terminal-jobs-changed", ());
        if !matches!(status, "cancelled" | "disconnected") {
            let _ = app.emit("terminal-job-finished", status);
        }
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
                if status == "disconnected" {
                    Some(ai_permissions::DISCONNECTED.into())
                } else {
                    res.err()
                },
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
    fn foreground_and_background_flags_are_unambiguous() {
        assert_eq!(background(&json!({}), true), Ok(false));
        assert_eq!(background(&json!({"background": false}), true), Ok(false));
        assert_eq!(background(&json!({"background": true}), false), Ok(true));
        assert!(background(&json!({"background": true}), true).is_err());
        for flag in [json!(1), json!("false"), Value::Null] {
            assert!(background(&json!({"background": flag}), false).is_err());
        }
    }

    #[test]
    fn distinguish_disconnect_revocation_and_channel_errors() {
        assert_eq!(outcome(true, None, Some("cancelled")).0, "disconnected");
        assert_eq!(
            outcome(false, None, Some(ai_permissions::DISCONNECTED)).0,
            "disconnected"
        );
        assert_eq!(
            outcome(false, None, Some(ai_permissions::REVOKED)).0,
            "revoked"
        );
        assert_eq!(outcome(false, None, Some("cancelled")).0, "unknown");
        assert_eq!(
            outcome(false, None, Some("The host declined the command.")),
            ("failed", Some("The host declined the command.".into()))
        );
        assert_eq!(outcome(true, Some(0), None).0, "completed");
    }

    #[test]
    fn status_and_cancel_require_the_original_caller_and_tab() {
        let jobs = Jobs::default();
        let (cancel, rx) = watch::channel(false);
        let owner = Owner::Mcp("client".into(), "caller".into());
        let progress = Arc::new(Progress::default());
        progress.output.append(b"API_TOKEN=test\n");
        progress.add(15);
        jobs.lock().push_back(Job {
            ticket: None,
            id: "ticket".into(),
            session: "tab".into(),
            owner: owner.clone(),
            label: "host".into(),
            command: "make".into(),
            started: Instant::now(),
            state: JobState::Running(progress),
            cancel,
            disconnected: false,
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
        jobs.disconnect_session("tab");
        assert!(
            !jobs.lock()[0].disconnected,
            "user cancellation won the race"
        );
        let (new_cancel, new_rx) = watch::channel(false);
        jobs.lock()[0].cancel = new_cancel;
        jobs.disconnect_session("other");
        assert!(!*new_rx.borrow());
        jobs.disconnect_session("tab");
        assert!(*new_rx.borrow());
        assert!(jobs.lock()[0].disconnected);
    }
}
