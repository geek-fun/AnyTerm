use super::{browser, checked_path, child_path, connect, copy, live_host, missing, Host, Runtime};
use crate::{host_transfer::file_dialog, storage, SshSessions};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc,
    },
};
use tauri::{AppHandle, Manager, State};
use tokio::sync::Semaphore;
use uuid::Uuid;
#[cfg(desktop)]
type LocalDocument = PathBuf;
#[cfg(mobile)]
type LocalDocument = crate::mobile_files::FilePath;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Direction {
    Upload,
    Download,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Status {
    Queued,
    Running,
    Cancelling,
    Paused,
    Failed,
    Complete,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Job {
    id: Uuid,
    host_id: String,
    host: String,
    direction: Direction,
    status: Status,
    local: PathBuf,
    // Grants are process-local. Only the display name is persisted and sent to the UI.
    #[cfg(mobile)]
    #[serde(skip)]
    document: Option<LocalDocument>,
    remote: String,
    bytes: u64,
    total: Option<u64>,
    error: Option<String>,
    #[serde(default)]
    uncertain: bool,
    #[serde(default)]
    destination: Option<copy::Destination>,
}

impl Job {
    // A changed destination requires a fresh preview and a newly sampled job.
    fn check_destination(&self) -> Result<(), String> {
        if self.error.as_deref() == Some(copy::DESTINATION_CHANGED) {
            return Err(copy::DESTINATION_CHANGED.into());
        }
        Ok(())
    }

    #[cfg(any(mobile, test))]
    fn retry_after_pick(&self, original: &Self) -> Option<Self> {
        #[cfg(mobile)]
        if self.document.is_some() {
            return None;
        }
        (matches!(self.status, Status::Paused | Status::Failed)
            && self.id == original.id
            && self.direction == original.direction
            && self.local == original.local
            && self.remote == original.remote
            && self.host_id == original.host_id)
            .then(|| self.clone())
    }
}

struct Progress {
    cancelled: AtomicBool,
    bytes: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            bytes: AtomicU64::new(0),
            total: AtomicU64::new(u64::MAX),
        }
    }

    fn update(&self, job: &mut Job) {
        job.bytes = self.bytes.load(Relaxed);
        let total = self.total.load(Relaxed);
        job.total = (total != u64::MAX).then_some(total);
    }
}

pub(super) struct RemoteWrite {
    host_id: String,
    label: String,
    path: String,
}

fn same_target(id: &str, label: &str, other_id: &str, other_label: &str) -> bool {
    (!id.is_empty() && id == other_id) || label == other_label
}

pub(super) struct Queue {
    jobs: Vec<Job>,
    writes: Vec<std::sync::Weak<RemoteWrite>>,
    loaded: bool,
    progress: HashMap<Uuid, Arc<Progress>>,
    leases: HashMap<Uuid, Host>,
    slots: Arc<Semaphore>,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            writes: Vec::new(),
            loaded: false,
            progress: HashMap::new(),
            leases: HashMap::new(),
            slots: Arc::new(Semaphore::new(3)),
        }
    }
}

impl Queue {
    // Dropping the last token also releases the path on cancellation or timeout.
    pub(super) fn reserve_write(
        &mut self,
        host: &Host,
        path: &str,
    ) -> Result<Arc<RemoteWrite>, String> {
        self.writes.retain(|write| write.strong_count() != 0);
        self.check_remote(host, path)?;
        let write = Arc::new(RemoteWrite {
            host_id: host.id.clone(),
            label: host.label.clone(),
            path: path.into(),
        });
        self.writes.push(Arc::downgrade(&write));
        Ok(write)
    }

    pub(super) fn check_remote(&self, host: &Host, path: &str) -> Result<(), String> {
        if self.jobs.iter().any(|job| {
            self.progress.contains_key(&job.id)
                && same_target(&job.host_id, &job.host, &host.id, &host.label)
                && paths_overlap(path, &job.remote)
        }) || self
            .writes
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .any(|w| {
                same_target(&w.host_id, &w.label, &host.id, &host.label)
                    && paths_overlap(&w.path, path)
            })
        {
            return Err("SFTP_DESTINATION_BUSY".into());
        }
        Ok(())
    }

    async fn load(&mut self, app: &AppHandle) -> Result<(), String> {
        if self.loaded {
            return Ok(());
        }
        self.jobs = storage::blocking(app.clone(), |store| {
            let mut statement = store
                .db
                .prepare("SELECT job FROM sftp_transfers ORDER BY rowid DESC")
                .map_err(|_| storage::DB_ERROR)?;
            let jobs = statement
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|_| storage::DB_ERROR)?;
            jobs.map(|row| {
                let mut job: Job = serde_json::from_str(&row.map_err(|_| storage::DB_ERROR)?)
                    .map_err(|_| storage::DB_ERROR)?;
                if matches!(
                    job.status,
                    Status::Queued | Status::Running | Status::Cancelling
                ) {
                    job.status = Status::Paused;
                }
                Ok(job)
            })
            .collect()
        })
        .await?;
        self.loaded = true;
        Ok(())
    }

    fn index(&self, id: Uuid) -> Result<usize, String> {
        self.jobs
            .iter()
            .position(|job| job.id == id)
            .ok_or_else(|| "SFTP_TRANSFER_NOT_FOUND".into())
    }

    async fn resume_host(
        &self,
        job: &Job,
        sessions: &SshSessions,
        session_id: Option<&str>,
    ) -> Result<Host, String> {
        if let Some(host) = self
            .leases
            .get(&job.id)
            .filter(|host| !host.transport.0.session().is_closed())
        {
            return Ok(host.clone());
        }
        let host = live_host(sessions, session_id.ok_or("SFTP_RECONNECT_REQUIRED")?).await?;
        if job.host_id != host.id || job.host != host.label {
            return Err("SFTP_RECONNECT_REQUIRED".into());
        }
        Ok(host)
    }

    fn check_conflicts(&self, job: &Job, host: &Host) -> Result<(), String> {
        self.check_remote(host, &job.remote)?;
        if self.jobs.iter().any(|other| {
            self.progress.contains_key(&other.id)
                && other.local == job.local
                && (job.direction == Direction::Download || other.direction == Direction::Download)
        }) {
            return Err("SFTP_DESTINATION_BUSY".into());
        }
        Ok(())
    }

    fn snapshot(&self) -> Vec<Job> {
        self.jobs
            .iter()
            .cloned()
            .map(|mut job| {
                if let Some(progress) = self.progress.get(&job.id) {
                    progress.update(&mut job);
                }
                job
            })
            .collect()
    }

    fn spawn(&mut self, app: AppHandle, job: Job, host: Host) {
        let progress = Arc::new(Progress::new());
        self.progress.insert(job.id, progress.clone());
        self.leases.insert(job.id, host.clone());
        let slots = self.slots.clone();
        tauri::async_runtime::spawn(async move {
            let runtime = app.state::<Runtime>();
            let _permit = slots
                .acquire_owned()
                .await
                .expect("transfer queue is never closed");
            {
                let mut queue = runtime.queue.lock().await;
                if let Ok(index) = queue.index(job.id) {
                    if !progress.cancelled.load(Relaxed) {
                        queue.jobs[index].status = Status::Running;
                    }
                }
            }
            let cancelled = || progress.cancelled.load(Relaxed);
            let report = |bytes, total| {
                progress.total.store(total, Relaxed);
                progress.bytes.store(bytes, Relaxed);
            };
            let result = if cancelled() {
                Err("SFTP_PAUSED".into())
            } else {
                #[cfg(mobile)]
                let result = run_mobile(&app, &job, &host, cancelled, report).await;
                #[cfg(desktop)]
                let result = match job.direction {
                    Direction::Upload => {
                        copy::upload(
                            &host,
                            &job.local,
                            &job.remote,
                            job.id,
                            job.destination,
                            cancelled,
                            report,
                        )
                        .await
                    }
                    Direction::Download => {
                        copy::download(&host, &job.remote, &job.local, job.id, cancelled, report)
                            .await
                    }
                };
                result
            };
            let mut queue = runtime.queue.lock().await;
            let Ok(index) = queue.index(job.id) else {
                return;
            };
            let mut job = job;
            progress.update(&mut job);
            match result {
                Ok(()) => {
                    job.status = Status::Complete;
                    job.uncertain = false;
                    #[cfg(mobile)]
                    {
                        job.document = None;
                    }
                    queue.leases.remove(&job.id);
                }
                Err(error) if error == "SFTP_PAUSED" => {
                    job.status = Status::Paused;
                    job.uncertain = false;
                }
                Err(error) => {
                    job.status = Status::Failed;
                    job.uncertain = error == "SFTP_RESULT_UNCERTAIN";
                    job.error = Some(error);
                    if host.transport.0.session().is_closed() {
                        queue.leases.remove(&job.id);
                    }
                }
            }
            if let Err(error) = persist(&app, &[job.clone()]).await {
                log::error!("Could not persist file transfer outcome: {error}");
            }
            queue.progress.remove(&job.id);
            queue.jobs[index] = job;
        });
    }
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a == b
        || (a == "/" || b == "/")
        || a.strip_prefix(b).is_some_and(|part| part.starts_with('/'))
        || b.strip_prefix(a).is_some_and(|part| part.starts_with('/'))
}

fn saved_transfers(jobs: &[Job]) -> Vec<Job> {
    // A quick connection has no saved ID. Keep its paths and endpoint in memory only.
    jobs.iter()
        .filter(|job| !job.host_id.is_empty())
        .cloned()
        .collect()
}

async fn persist(app: &AppHandle, jobs: &[Job]) -> Result<(), String> {
    let jobs = saved_transfers(jobs);
    if jobs.is_empty() {
        return Ok(());
    }
    storage::blocking(app.clone(), |store| {
        let tx = store.db.transaction().map_err(|_| storage::DB_ERROR)?;
        for job in jobs {
            let data = serde_json::to_string(&job).map_err(|_| storage::DB_ERROR)?;
            tx.execute(
                "INSERT INTO sftp_transfers (id, job) VALUES (?1, ?2)
                ON CONFLICT(id) DO UPDATE SET job = excluded.job",
                params![job.id.to_string(), data],
            )
            .map_err(|_| storage::DB_ERROR)?;
        }
        tx.commit().map_err(|_| storage::DB_ERROR)
    })
    .await
}

#[cfg(mobile)]
async fn run_mobile(
    app: &AppHandle,
    job: &Job,
    host: &Host,
    cancelled: impl Fn() -> bool + Copy,
    report: impl Fn(u64, u64),
) -> Result<(), String> {
    let document = job.document.clone().ok_or("SFTP_INVALID_PATH")?;
    match job.direction {
        Direction::Upload => {
            let reader = app.clone();
            let (file, _access) = tauri::async_runtime::spawn_blocking(move || {
                crate::mobile_files::open(&reader, &document, false)
            })
            .await
            .map_err(super::detail)?
            .map_err(|_| "SFTP_INVALID_PATH")?;
            copy::upload_file(
                host,
                tokio::fs::File::from_std(file),
                &job.remote,
                job.id,
                job.destination,
                cancelled,
                report,
            )
            .await
        }
        Direction::Download => {
            // Preserve the partial file for resume. Open the granted destination only after verification.
            let target = tempfile::NamedTempFile::new()
                .map_err(super::detail)?
                .into_temp_path();
            copy::download(host, &job.remote, &target, job.id, cancelled, report).await?;
            crate::mobile_files::export_stage(app, document, target).await
        }
    }
}

async fn start(
    app: &AppHandle,
    host: Host,
    direction: Direction,
    paths: Vec<(LocalDocument, String)>,
) -> Result<(), String> {
    // The native document picker may outlive the unlocked workspace.
    super::require_file_access(app)?;
    let runtime = app.state::<Runtime>();
    let sftp = if direction == Direction::Upload {
        Some(connect(&host).await?)
    } else {
        None
    };
    let mut jobs: Vec<Job> = Vec::new();
    for (local, remote) in paths {
        let job = Job {
            id: Uuid::new_v4(),
            host_id: host.id.clone(),
            host: host.label.clone(),
            direction,
            status: Status::Queued,
            #[cfg(desktop)]
            local,
            #[cfg(mobile)]
            local: PathBuf::from(crate::mobile_files::name(app, &local).await?),
            #[cfg(mobile)]
            document: Some(local),
            destination: if let Some(sftp) = &sftp {
                copy::upload_destination(sftp, &remote).await?
            } else {
                None
            },
            remote,
            bytes: 0,
            total: None,
            error: None,
            uncertain: false,
        };
        copy::remote_stage(&job.remote, job.id)?;
        if jobs.iter().any(|existing| existing.remote == job.remote) {
            return Err("SFTP_DESTINATION_BUSY".into());
        }
        jobs.push(job);
    }
    let mut queue = runtime.queue.lock().await;
    queue.load(app).await?;
    for job in &jobs {
        queue.check_conflicts(job, &host)?;
    }
    persist(app, &jobs).await?;
    for job in jobs {
        queue.jobs.insert(0, job.clone());
        queue.spawn(app.clone(), job, host.clone());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn transfer_list(
    app: AppHandle,
    runtime: State<'_, Runtime>,
) -> Result<Vec<Job>, String> {
    let mut queue = runtime.queue.lock().await;
    queue.load(&app).await?;
    Ok(queue.snapshot())
}

#[tauri::command]
pub(crate) async fn transfer_upload(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    directory: String,
    dropped: Option<Vec<PathBuf>>,
) -> Result<(), String> {
    checked_path(&directory)?;
    let host = browser(&app, &runtime, &tab).await?;
    #[cfg(desktop)]
    let paths = match dropped {
        Some(paths) => paths,
        None => {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || file_dialog(&app).blocking_pick_files())
                .await
                .map_err(super::detail)?
                .unwrap_or_default()
                .into_iter()
                .map(|path| path.into_path().map_err(super::detail))
                .collect::<Result<Vec<_>, _>>()?
        }
    };
    #[cfg(desktop)]
    let paths = paths
        .into_iter()
        .map(|path| {
            if !path.is_absolute() {
                return Err("SFTP_INVALID_PATH".into());
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("SFTP_INVALID_PATH")?;
            let target = child_path(&directory, name)?;
            Ok((path, target))
        })
        .collect::<Result<Vec<_>, String>>()?;
    #[cfg(mobile)]
    let paths = {
        let files = match dropped {
            #[cfg(target_env = "ohos")]
            Some(tokens) => crate::ohos::take_file_drop(&tokens)?,
            #[cfg(not(target_env = "ohos"))]
            Some(_) => return Err("SFTP_INVALID_PATH".into()),
            None => {
                let picker = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    file_dialog(&picker).blocking_pick_files()
                })
                .await
                .map_err(super::detail)?
                .unwrap_or_default()
            }
        };
        let mut paths = Vec::with_capacity(files.len());
        for file in files {
            let name = crate::mobile_files::name(&app, &file).await?;
            paths.push((file, child_path(&directory, &name)?));
        }
        paths
    };
    if paths.is_empty() {
        return Ok(());
    }
    start(&app, host, Direction::Upload, paths).await
}

#[tauri::command]
pub(crate) async fn transfer_download(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    path: String,
) -> Result<(), String> {
    let host = browser(&app, &runtime, &tab).await?;
    let name = checked_path(&path)?
        .rsplit('/')
        .next()
        .ok_or("SFTP_INVALID_PATH")?
        .to_owned();
    if name.is_empty() {
        return Err("SFTP_INVALID_PATH".into());
    }
    // A remote name can contain characters interpreted as path separators by Windows dialogs.
    let suggest = if name.contains(['\\', ':']) {
        "download".into()
    } else {
        name
    };
    let dialog_app = app.clone();
    let file = tauri::async_runtime::spawn_blocking(move || {
        file_dialog(&dialog_app)
            .set_file_name(suggest)
            .blocking_save_file()
    })
    .await
    .map_err(super::detail)?;
    let Some(file) = file else {
        return Ok(());
    };
    #[cfg(desktop)]
    let file = file.into_path().map_err(super::detail)?;
    start(&app, host, Direction::Download, vec![(file, path)]).await
}

#[tauri::command]
pub(crate) async fn transfer_cancel(runtime: State<'_, Runtime>, id: Uuid) -> Result<(), String> {
    let mut queue = runtime.queue.lock().await;
    let index = queue.index(id)?;
    if let Some(progress) = queue.progress.get(&id) {
        progress.cancelled.store(true, Relaxed);
        queue.jobs[index].status = Status::Cancelling;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn transfer_retry(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    id: Uuid,
    session_id: Option<String>,
) -> Result<(), String> {
    super::require_file_access(&app)?;
    let mut queue = runtime.queue.lock().await;
    queue.load(&app).await?;
    let index = queue.index(id)?;
    let mut job = queue.jobs[index].clone();
    if !matches!(job.status, Status::Paused | Status::Failed) {
        return Ok(());
    }
    job.check_destination()?;
    #[cfg(mobile)]
    let (mut queue, index) = {
        if job.document.is_none() {
            drop(queue);
            let picker = app.clone();
            let name = job.local.to_string_lossy().into_owned();
            if !crate::terminal_files::safe_name(&name) {
                return Err("SFTP_INVALID_PATH".into());
            }
            let direction = job.direction;
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let dialog = file_dialog(&picker);
                match direction {
                    Direction::Upload => dialog.blocking_pick_file(),
                    Direction::Download => dialog.set_file_name(name).blocking_save_file(),
                }
            })
            .await
            .map_err(super::detail)?;
            let Some(picked) = picked else {
                return Ok(());
            };
            if direction == Direction::Upload
                && PathBuf::from(crate::mobile_files::name(&app, &picked).await?) != job.local
            {
                return Err("SFTP_INVALID_PATH".into());
            }
            let queue = runtime.queue.lock().await;
            let index = queue.index(id)?;
            let Some(latest) = queue.jobs[index].retry_after_pick(&job) else {
                return Ok(());
            };
            latest.check_destination()?;
            job = latest;
            job.document = Some(picked);
            (queue, index)
        } else {
            (queue, index)
        }
    };
    #[cfg(mobile)]
    super::require_file_access(&app)?;
    let host = queue
        .resume_host(&job, &sessions, session_id.as_deref())
        .await?;
    queue.check_conflicts(&job, &host)?;
    job.error = None;
    job.status = Status::Queued;
    job.uncertain = false;
    persist(&app, &[job.clone()]).await?;
    queue.jobs[index] = job.clone();
    queue.spawn(app.clone(), job, host);
    Ok(())
}

#[tauri::command]
pub(crate) async fn transfer_forget(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    id: Uuid,
    session_id: Option<String>,
) -> Result<(), String> {
    super::require_file_access(&app)?;
    let mut queue = runtime.queue.lock().await;
    queue.load(&app).await?;
    let index = queue.index(id)?;
    if queue.progress.contains_key(&id) {
        return Err("SFTP_DESTINATION_BUSY".into());
    }
    let job = &queue.jobs[index];
    if job.status != Status::Complete {
        match job.direction {
            Direction::Download => {
                #[cfg(desktop)]
                let path = copy::local_stage(&job.local, id)?;
                #[cfg(mobile)]
                let path = copy::local_stage(&std::env::temp_dir().join("download"), id)?;
                match tokio::fs::remove_file(path).await {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(super::detail(error)),
                }
            }
            Direction::Upload => {
                let host = queue
                    .resume_host(job, &sessions, session_id.as_deref())
                    .await?;
                let sftp = connect(&host).await?;
                match sftp.remove_file(copy::remote_stage(&job.remote, id)?).await {
                    Ok(()) => {}
                    Err(error) if missing(&error) => {}
                    Err(error) => return Err(super::detail(error)),
                }
            }
        }
    }
    storage::blocking(app, move |store| {
        store
            .db
            .execute("DELETE FROM sftp_transfers WHERE id = ?1", [id.to_string()])
            .map_err(|_| storage::DB_ERROR)?;
        Ok(())
    })
    .await?;
    queue.jobs.remove(index);
    queue.leases.remove(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn quick_targets_only_share_a_destination_when_their_endpoints_match() {
        assert!(!super::same_target("", "a:22", "", "b:22"));
        assert!(super::same_target("", "a:22", "", "a:22"));
        assert!(super::same_target("id", "a:22", "id", "b:22"));
    }

    use super::*;

    fn paused_upload() -> Job {
        Job {
            id: Uuid::new_v4(),
            host_id: "id".into(),
            host: "host".into(),
            direction: Direction::Upload,
            status: Status::Paused,
            local: "report.txt".into(),
            remote: "/report.txt".into(),
            destination: None,
            #[cfg(mobile)]
            document: None,
            bytes: 0,
            total: None,
            error: None,
            uncertain: false,
        }
    }

    #[test]
    fn quick_transfers_do_not_persist_endpoints_or_paths() {
        let saved = paused_upload();
        let quick = Job {
            host_id: String::new(),
            ..paused_upload()
        };
        let jobs = saved_transfers(&[quick, saved.clone()]);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, saved.id);
    }

    #[test]
    fn retry_after_pick_keeps_current_progress_and_rechecks_the_destination() {
        let original = paused_upload();
        let mut latest = Job {
            bytes: 80,
            total: Some(100),
            status: Status::Failed,
            ..original.clone()
        };
        latest.error = Some(copy::DESTINATION_CHANGED.into());
        assert_eq!(
            latest.check_destination(),
            Err(copy::DESTINATION_CHANGED.into())
        );
        latest.error = Some("SFTP_RESULT_UNCERTAIN".into());
        assert!(latest.check_destination().is_ok());
        let retry = latest.retry_after_pick(&original).unwrap();
        assert_eq!(retry.bytes, 80);
        assert_eq!(retry.total, Some(100));
        latest.status = Status::Running;
        assert!(latest.retry_after_pick(&original).is_none());
        latest.status = Status::Paused;
        latest.remote = "/other.txt".into();
        assert!(latest.retry_after_pick(&original).is_none());
    }
}
