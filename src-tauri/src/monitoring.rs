use crate::{connect_host, hosts, ssh_auth, ConnectedHost, ForwardingHandler, SshSessions};
use data_studio_agent::net::russh;
use russh::{client, Channel, ChannelMsg, Sig};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tauri::{ipc, AppHandle, State};
use tokio::{sync::watch, time::timeout};

const SAMPLE_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_SAMPLE_BYTES: usize = 16 * 1024;
const CANCELLED: &str = "MONITOR_CANCELLED";

// Each command is fixed. The exec channel is independent of the interactive shell.
const SAMPLE_SCRIPT: &str = r#"
export LC_ALL=C
test -r /proc/stat && test -r /proc/meminfo && test -r /proc/uptime && test -r /proc/net/dev || exit 3
cpu_ticks() {
    awk '/^cpu / { total = 0; for (i = 2; i <= 9; i++) total += $i; printf "%.0f %.0f ", total, $5 + $6; exit }' /proc/stat
}
cpu_ticks
sleep 1
cpu_ticks
awk '/^MemTotal:/ { total = $2 } /^MemAvailable:/ { available = $2; found = 1 } END { if (total && found) printf "%s %s ", total, available }' /proc/meminfo
df -Pk / | awk 'NR == 2 { sub(/%$/, "", $5); printf "%s ", $5 }'
awk '{ printf "%.0f\n", $1 * 1000 }' /proc/uptime
# Older mawk versions lack POSIX character classes. Use default field splitting
# after separating the interface from a potentially unpadded receive counter.
awk 'NR > 2 { sub(/:/, " "); if ($1 != "lo") print $1, $2, $10 }' /proc/net/dev
"#;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResourceSample {
    cpu: u8,
    memory: u8,
    disk: u8,
    uptime_seconds: u64,
    latency_ms: u64,
    rx_bytes_per_second: Option<f64>,
    tx_bytes_per_second: Option<f64>,
}

struct NetworkSnapshot {
    uptime_ms: u64,
    interfaces: HashMap<String, (u64, u64)>,
}

impl NetworkSnapshot {
    fn rates_since(&self, previous: &Self) -> Option<(f64, f64)> {
        let elapsed = self
            .uptime_ms
            .checked_sub(previous.uptime_ms)
            .filter(|&ms| ms > 0)?;
        // A change in the set of interfaces or a reset starts a new baseline.
        if self.interfaces.len() != previous.interfaces.len() {
            return None;
        }
        let elapsed = elapsed as f64 / 1000.0;
        let (received, sent) =
            self.interfaces
                .iter()
                .try_fold((0_u128, 0_u128), |total, (name, &(rx, tx))| {
                    let &(previous_rx, previous_tx) = previous.interfaces.get(name)?;
                    Some((
                        total.0 + u128::from(rx.checked_sub(previous_rx)?),
                        total.1 + u128::from(tx.checked_sub(previous_tx)?),
                    ))
                })?;
        Some((received as f64 / elapsed, sent as f64 / elapsed))
    }
}

fn parse_sample(
    bytes: &[u8],
    latency_ms: u64,
) -> Result<(ResourceSample, NetworkSnapshot), String> {
    let invalid = || "MONITOR_INVALID_RESPONSE".to_string();
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let mut lines = text.lines();
    let values: Vec<u64> = lines
        .next()
        .ok_or_else(invalid)?
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| invalid())?;
    let &[total_before, idle_before, total_after, idle_after, memory_total, memory_available, disk, uptime_ms] =
        values.as_slice()
    else {
        return Err(invalid());
    };
    let total = total_after
        .checked_sub(total_before)
        .filter(|&value| value > 0)
        .ok_or_else(invalid)?;
    let idle = idle_after
        .checked_sub(idle_before)
        .filter(|&value| value <= total)
        .ok_or_else(invalid)?;
    if memory_total == 0 || memory_available > memory_total || disk > 100 {
        return Err(invalid());
    }
    let percentage = |used: u64, capacity: u64| {
        ((u128::from(used) * 100 + u128::from(capacity) / 2) / u128::from(capacity)) as u8
    };
    let mut interfaces = HashMap::new();
    for line in lines {
        let mut fields = line.split_whitespace();
        let name = fields.next().ok_or_else(invalid)?;
        let counter = |value: Option<&str>| {
            value
                .and_then(|value| value.parse().ok())
                .ok_or_else(invalid)
        };
        let counters = (counter(fields.next())?, counter(fields.next())?);
        if fields.next().is_some() || interfaces.insert(name.to_owned(), counters).is_some() {
            return Err(invalid());
        }
    }
    Ok((
        ResourceSample {
            cpu: percentage(total - idle, total),
            memory: percentage(memory_total - memory_available, memory_total),
            disk: disk as u8,
            uptime_seconds: uptime_ms / 1000,
            latency_ms,
            rx_bytes_per_second: None,
            tx_bytes_per_second: None,
        },
        NetworkSnapshot {
            uptime_ms,
            interfaces,
        },
    ))
}

async fn collect(channel: &mut Channel<client::Msg>) -> Result<Vec<u8>, String> {
    // Use a POSIX interpreter even when the account's login shell is fish or csh.
    let channel_error = |_| "MONITOR_CHANNEL".to_string();
    channel.exec(true, "sh -s").await.map_err(channel_error)?;
    channel
        .data(SAMPLE_SCRIPT.as_bytes())
        .await
        .map_err(channel_error)?;
    channel.eof().await.map_err(channel_error)?;
    let mut output = Vec::new();
    let mut exit_status = None;
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => {
                if output.len() + data.len() > MAX_SAMPLE_BYTES {
                    return Err("MONITOR_INVALID_RESPONSE".into());
                }
                output.extend_from_slice(&data);
            }
            ChannelMsg::ExitStatus {
                exit_status: status,
            } => exit_status = Some(status),
            ChannelMsg::Failure => return Err("MONITOR_CHANNEL".into()),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    match exit_status {
        Some(0) => Ok(output),
        Some(3) => Err("MONITOR_UNSUPPORTED".into()),
        _ => Err("MONITOR_CHANNEL".into()),
    }
}

async fn sample_resources(
    handle: &client::Handle<ForwardingHandler>,
    cancel: &mut watch::Receiver<bool>,
) -> Result<(ResourceSample, NetworkSnapshot), String> {
    if *cancel.borrow() {
        return Err(CANCELLED.into());
    }
    let start = Instant::now();
    // Finish opening the channel so a concurrent stop can explicitly close it.
    let mut channel = timeout(SAMPLE_TIMEOUT, handle.channel_open_session())
        .await
        .map_err(|_| "MONITOR_TIMEOUT".to_string())?
        .map_err(|_| "MONITOR_CHANNEL".to_string())?;
    let latency_ms = start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let result = tokio::select! {
        biased;
        _ = cancel.wait_for(|stopped| *stopped) => Err(CANCELLED.to_string()),
        result = timeout(SAMPLE_TIMEOUT.saturating_sub(start.elapsed()), collect(&mut channel)) =>
            result.map_err(|_| "MONITOR_TIMEOUT".to_string()).and_then(|sample| sample),
    };
    let _ = timeout(Duration::from_millis(150), async {
        if matches!(&result, Err(error) if error == CANCELLED || error == "MONITOR_TIMEOUT") {
            let _ = channel.signal(Sig::TERM).await;
        }
        channel.close().await
    })
    .await;
    parse_sample(&result?, latency_ms)
}

pub(crate) async fn sample_for_session(
    sessions: &SshSessions,
    connection_id: &str,
    identity: &crate::hosts::HostIdentity,
    session_id: &str,
    cancel: &mut watch::Receiver<bool>,
) -> Result<ResourceSample, String> {
    let handle = {
        let map = sessions.0.lock().await;
        map.get(session_id)
            .filter(|s| s.connection_id == connection_id && &s.host_identity == identity)
            .map(|s| Arc::clone(&s.handle))
            .ok_or("SSH_SESSION_NOT_FOUND")?
    };
    let (sample, _) = sample_resources(&handle, cancel).await?;
    Ok(sample)
}

type SshHandle = client::Handle<ForwardingHandler>;

#[derive(Default)]
struct SampleState {
    connection: Option<ConnectedHost>,
    baseline: Option<(Weak<SshHandle>, NetworkSnapshot)>,
}

impl SampleState {
    async fn disconnect(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.chain.disconnect().await;
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target {
    connection_id: String,
    session_id: Option<String>,
    run_id: String,
}

struct Run {
    id: String,
    session_id: Option<String>,
    cancel: watch::Sender<bool>,
    busy: bool,
    sample: SampleState,
}

#[derive(Default)]
pub(crate) struct Runtime(Mutex<HashMap<String, Run>>);

#[tauri::command]
pub(crate) fn ssh_monitor_start(runtime: State<'_, Runtime>, target: Target) -> Result<(), String> {
    let mut runs = runtime.0.lock().map_err(|_| "MONITOR_STATE")?;
    if runs.contains_key(&target.connection_id) {
        return Err("MONITOR_BUSY".into());
    }
    let (cancel, _) = watch::channel(false);
    runs.insert(
        target.connection_id,
        Run {
            id: target.run_id,
            session_id: target.session_id,
            cancel,
            busy: false,
            sample: SampleState::default(),
        },
    );
    Ok(())
}

#[tauri::command]
pub(crate) async fn ssh_monitor_stop(
    runtime: State<'_, Runtime>,
    target: Target,
) -> Result<(), String> {
    let idle = {
        let mut runs = runtime.0.lock().map_err(|_| "MONITOR_STATE")?;
        let Some(run) = runs
            .get(&target.connection_id)
            .filter(|run| run.id == target.run_id)
        else {
            return Ok(());
        };
        run.cancel.send_replace(true);
        if run.busy {
            None
        } else {
            runs.remove(&target.connection_id)
        }
    };
    if let Some(mut run) = idle {
        run.sample.disconnect().await;
    }
    Ok(())
}

async fn resolve_handle(
    app: &AppHandle,
    sessions: &SshSessions,
    target: &Target,
    on_auth: ipc::Channel<ssh_auth::Challenge>,
    state: &mut SampleState,
) -> Result<Arc<SshHandle>, String> {
    if let Some(id) = &target.session_id {
        return sessions
            .0
            .lock()
            .await
            .get(id)
            .filter(|session| {
                session.connection_id == target.connection_id && !session.handle.is_closed()
            })
            .map(|session| Arc::clone(&session.handle))
            .ok_or_else(|| "MONITOR_DISCONNECTED".to_string());
    }

    let hops = hosts::saved_session(app, target.connection_id.clone(), None).await?;
    let identity = &hops.last().ok_or("SSH_HOST_NOT_FOUND")?.0;
    let live = sessions
        .0
        .lock()
        .await
        .values()
        .find(|session| {
            session.connection_id == target.connection_id
                && &session.host_identity == identity
                && session.proxy_enabled == identity.target().use_system_proxy
                && !session.handle.is_closed()
        })
        .map(|session| Arc::clone(&session.handle));
    if let Some(handle) = live {
        state.disconnect().await;
        return Ok(handle);
    }

    if let Some(connection) = state.connection.as_ref().filter(|connection| {
        &connection.identity == identity
            && connection.proxy_enabled == identity.target().use_system_proxy
            && !connection.chain.session().is_closed()
    }) {
        return Ok(connection.chain.session());
    }
    state.disconnect().await;
    let connection = connect_host(app.clone(), hops, None, on_auth).await?;
    let handle = connection.chain.session();
    state.connection = Some(connection);
    Ok(handle)
}

#[tauri::command]
pub(crate) async fn ssh_sample_resources(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    runtime: State<'_, Runtime>,
    target: Target,
    on_auth: ipc::Channel<ssh_auth::Challenge>,
) -> Result<ResourceSample, String> {
    let (mut state, mut cancel) = {
        let mut runs = runtime.0.lock().map_err(|_| "MONITOR_STATE")?;
        let run = runs
            .get_mut(&target.connection_id)
            .filter(|run| {
                run.id == target.run_id
                    && run.session_id == target.session_id
                    && !*run.cancel.borrow()
            })
            .ok_or(CANCELLED)?;
        if run.busy {
            return Err("MONITOR_BUSY".into());
        }
        run.busy = true;
        (std::mem::take(&mut run.sample), run.cancel.subscribe())
    };

    let handle = tokio::select! {
        biased;
        _ = cancel.wait_for(|stopped| *stopped) => Err(CANCELLED.to_string()),
        result = resolve_handle(&app, &sessions, &target, on_auth, &mut state) => result,
    };
    let result = async {
        let handle = handle?;
        let (mut sample, current) = sample_resources(&handle, &mut cancel).await?;
        if let Some((_, previous)) = state
            .baseline
            .take()
            .filter(|(owner, _)| Weak::ptr_eq(owner, &Arc::downgrade(&handle)))
        {
            if let Some((rx, tx)) = current.rates_since(&previous) {
                sample.rx_bytes_per_second = Some(rx);
                sample.tx_bytes_per_second = Some(tx);
            }
        }
        state.baseline = Some((Arc::downgrade(&handle), current));
        Ok(sample)
    }
    .await;
    if result.is_err() {
        state.disconnect().await;
    }

    {
        let mut runs = runtime.0.lock().map_err(|_| "MONITOR_STATE")?;
        let run = runs.get_mut(&target.connection_id).ok_or(CANCELLED)?;
        if !*run.cancel.borrow() {
            run.sample = state;
            run.busy = false;
            return result;
        }
    }
    // Keep the host reserved until the old channel and its owned transport are closed.
    state.disconnect().await;
    runtime
        .0
        .lock()
        .map_err(|_| "MONITOR_STATE")?
        .remove(&target.connection_id);
    Err(CANCELLED.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resource_usage_from_counter_deltas() {
        let (sample, _) =
            parse_sample(b"1000 700 1300 850 4000 1000 86 9001000\neth0 8 12\n", 18).unwrap();
        assert_eq!((sample.cpu, sample.memory, sample.disk), (50, 75, 86));
        assert_eq!((sample.uptime_seconds, sample.latency_ms), (9001, 18));
    }

    #[cfg(unix)]
    #[test]
    fn linux_sampler_handles_padded_and_unpadded_network_counters_on_legacy_awk() {
        let dir = tempfile::tempdir().unwrap();
        let proc = dir.path().join("proc");
        std::fs::create_dir(&proc).unwrap();
        std::fs::create_dir(proc.join("net")).unwrap();
        std::fs::write(proc.join("stat"), "cpu  20 0 0 80 0 0 0 0\n").unwrap();
        std::fs::write(
            proc.join("meminfo"),
            "MemTotal: 4000 kB\nMemAvailable: 1000 kB\n",
        )
        .unwrap();
        std::fs::write(proc.join("uptime"), "123.45 100.00\n").unwrap();
        std::fs::write(
            proc.join("net/dev"),
            concat!(
                "Inter-| Receive | Transmit\n face | bytes | bytes\n",
                "     lo:  8 0 0 0 0 0 0 0 8 0 0 0 0 0 0 0\n",
                "   eth0:12345678901 1 2 3 4 5 6 7  999 0 0 0 0 0 0 0\n",
                "  wlan0:\t  17 1 2 3 4 5 6 7  42 0 0 0 0 0 0 0\n",
            ),
        )
        .unwrap();
        // Modern awk would silently accept a reintroduced character class that mawk 1.3.3 cannot use.
        assert!(!SAMPLE_SCRIPT.contains("[:space:]"));
        let script = SAMPLE_SCRIPT.replace("/proc/", "./proc/");
        let output = std::process::Command::new("sh")
            .current_dir(dir.path())
            .arg("-c")
            .arg(format!(
                "sleep() {{ echo 'cpu  30 0 0 90 0 0 0 0' > ./proc/stat; }}\n{script}"
            ))
            .output()
            .unwrap();
        assert!(output.status.success());
        let (sample, snapshot) = parse_sample(&output.stdout, 0).unwrap();
        assert_eq!((sample.cpu, sample.memory), (50, 75));
        assert_eq!(
            snapshot.interfaces,
            HashMap::from([
                ("eth0".into(), (12345678901, 999)),
                ("wlan0".into(), (17, 42)),
            ])
        );
    }

    #[test]
    fn rejects_invalid_counters_and_partial_samples() {
        for input in [
            "1000 700 1000 700 4000 1000 86 9001",
            "1000 700 1300 650 4000 1000 86 9001",
            "1000 700 1300 850 4000 5000 86 9001",
            "1000 700 1300 850 4000 1000 101 9001",
            "1000 700 1300 850",
        ] {
            assert!(parse_sample(input.as_bytes(), 0).is_err(), "{input}");
        }
    }
    #[test]
    fn network_rates_use_elapsed_time_and_reset_when_counters_change() {
        let previous = NetworkSnapshot {
            uptime_ms: 1_500,
            interfaces: HashMap::from([("eth0".into(), (100, 500)), ("eth1".into(), (20, 10))]),
        };
        let mut next = NetworkSnapshot {
            uptime_ms: 3_500,
            interfaces: HashMap::from([("eth0".into(), (120, 530)), ("eth1".into(), (200, 180))]),
        };
        assert_eq!(next.rates_since(&previous), Some((100.0, 100.0)));
        next.uptime_ms = previous.uptime_ms;
        assert_eq!(next.rates_since(&previous), None);
        next.uptime_ms += 2_000;
        next.interfaces.get_mut("eth1").unwrap().0 = 1;
        assert_eq!(next.rates_since(&previous), None);
        next.interfaces.remove("eth1");
        assert_eq!(next.rates_since(&previous), None);
    }

    #[test]
    #[ignore = "requires a local Linux SSH fixture"]
    fn samples_a_password_authenticated_linux_host() {
        test_linux_sampler(false);
    }

    #[test]
    #[ignore = "requires a local Linux SSH fixture with an authorized key"]
    fn samples_a_key_authenticated_linux_host() {
        test_linux_sampler(true);
    }

    fn test_linux_sampler(key: bool) {
        use crate::{connect_authenticated, connect_transport, AuthArgs};

        tauri::async_runtime::block_on(async {
            let port = std::env::var("ANYTERM_TEST_SSH_PORT")
                .unwrap()
                .parse()
                .unwrap();
            let known_hosts =
                std::env::temp_dir().join(format!("anyterm-monitor-test-{}", uuid::Uuid::new_v4()));
            let host = "127.0.0.1";
            let user = "anytermtest";
            let handle = if key {
                let path = std::env::var("ANYTERM_TEST_SSH_KEY").unwrap();
                let key = Arc::new(russh::keys::load_secret_key(path, None).unwrap());
                let mut handle = connect_transport(known_hosts.clone(), host, port, None)
                    .await
                    .unwrap();
                let result = handle
                    .authenticate_publickey(
                        user,
                        russh::keys::PrivateKeyWithHashAlg::new(key, None),
                    )
                    .await
                    .unwrap();
                assert!(result.success());
                handle
            } else {
                let password = std::env::var("ANYTERM_TEST_SSH_PASSWORD").unwrap();
                connect_authenticated(
                    known_hosts.clone(),
                    AuthArgs {
                        host: host.into(),
                        port,
                        username: user.into(),
                    },
                    None,
                    async move { Ok(password.into()) },
                )
                .await
                .unwrap()
            };

            let system = crate::host_system::detect(&handle).await.unwrap();
            assert!(!system.is_empty());
            if let Ok(expected) = std::env::var("ANYTERM_TEST_SSH_SYSTEM") {
                assert_eq!(system, expected);
            }
            let mut shell = handle.channel_open_session().await.unwrap();
            // This fixture sends input directly and has no emulator to answer terminal queries.
            shell
                .request_pty(true, "dumb", 80, 24, 0, 0, &[])
                .await
                .unwrap();
            assert!(matches!(shell.wait().await, Some(ChannelMsg::Success)));
            shell.request_shell(true).await.unwrap();

            let (stop, mut cancel) = watch::channel(false);
            let (sample, previous) = sample_resources(&handle, &mut cancel).await.unwrap();
            assert!(sample.uptime_seconds > 0);
            assert!(sample.cpu <= 100 && sample.memory <= 100 && sample.disk <= 100);
            assert!(!previous.interfaces.is_empty());

            let (sample, current) = sample_resources(&handle, &mut cancel).await.unwrap();
            let rates = current.rates_since(&previous).unwrap();
            assert!(rates.0 > 0.0 && rates.1 > 0.0);
            eprintln!("Linux sample: {sample:?}, network rates: {rates:?}");

            let (cancelled, _) = tokio::join!(sample_resources(&handle, &mut cancel), async {
                tokio::time::sleep(Duration::from_millis(250)).await;
                stop.send_replace(true);
            },);
            assert!(matches!(cancelled, Err(error) if error == CANCELLED));

            shell
                .data(&b"printf 'ANYTERM_%s\\n' 'PTY_READY'\r"[..])
                .await
                .unwrap();
            let mut transcript = Vec::new();
            let output = timeout(Duration::from_secs(5), async {
                while let Some(message) = shell.wait().await {
                    if let ChannelMsg::Data { data } = message {
                        transcript.extend_from_slice(&data);
                        if transcript
                            .windows(b"ANYTERM_PTY_READY".len())
                            .any(|part| part == b"ANYTERM_PTY_READY")
                        {
                            break;
                        }
                    }
                }
            })
            .await;
            let transcript = String::from_utf8_lossy(&transcript);
            assert!(
                output.is_ok(),
                "timed out waiting for the PTY: {transcript}"
            );
            assert!(transcript.contains("ANYTERM_PTY_READY"), "{transcript}");
            assert!(!transcript.contains("/proc/stat"), "{transcript}");
            shell.close().await.unwrap();
            std::fs::remove_file(known_hosts).unwrap();
        });
    }
}
