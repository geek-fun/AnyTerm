use crate::{ForwardingHandler, SshSessions};
use data_studio_agent::net::russh;
use russh::{client, Channel, ChannelMsg};
use std::time::{Duration, Instant};
use tauri::State;

const SAMPLE_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_SAMPLE_BYTES: usize = 2048;

// Run a fixed, read-only probe on a separate exec channel. No host-controlled values
// become shell arguments, and the interactive shell never receives this command.
const SAMPLE_COMMAND: &str = r#"
export LC_ALL=C
test -r /proc/stat && test -r /proc/meminfo && test -r /proc/uptime || exit 3
cpu_ticks() {
    awk '/^cpu / { total = 0; for (i = 2; i <= 9; i++) total += $i; printf "%.0f %.0f\n", total, $5 + $6; exit }' /proc/stat
}
cpu_ticks
sleep 1
cpu_ticks
awk '/^MemTotal:/ { total = $2 } /^MemAvailable:/ { available = $2; found = 1 } END { if (total && found) print total, available }' /proc/meminfo
df -Pk / | awk 'NR == 2 { sub(/%$/, "", $5); print $5 }'
awk '{ print int($1) }' /proc/uptime
"#;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResourceSample {
    cpu: u8,
    memory: u8,
    disk: u8,
    uptime_seconds: u64,
    latency_ms: u64,
}

fn parse_sample(bytes: &[u8], latency_ms: u64) -> Result<ResourceSample, String> {
    let invalid = || "MONITOR_INVALID_RESPONSE".to_string();
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let values: Vec<u64> = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| invalid())?;
    let [total_before, idle_before, total_after, idle_after, memory_total, memory_available, disk, uptime_seconds] =
        values.as_slice()
    else {
        return Err(invalid());
    };
    let total = total_after
        .checked_sub(*total_before)
        .filter(|value| *value > 0)
        .ok_or_else(invalid)?;
    let idle = idle_after
        .checked_sub(*idle_before)
        .filter(|value| *value <= total)
        .ok_or_else(invalid)?;
    if *memory_total == 0 || memory_available > memory_total || *disk > 100 {
        return Err(invalid());
    }
    let percentage = |used: u64, capacity: u64| {
        ((used as u128 * 100 + capacity as u128 / 2) / capacity as u128) as u8
    };
    Ok(ResourceSample {
        cpu: percentage(total - idle, total),
        memory: percentage(memory_total - memory_available, *memory_total),
        disk: *disk as u8,
        uptime_seconds: *uptime_seconds,
        latency_ms,
    })
}

async fn collect(channel: &mut Channel<client::Msg>) -> Result<Vec<u8>, String> {
    channel
        .exec(true, SAMPLE_COMMAND)
        .await
        .map_err(|_| "MONITOR_CHANNEL".to_string())?;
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

#[tauri::command]
pub(crate) async fn ssh_sample_resources(
    sessions: State<'_, SshSessions>,
    session_id: String,
) -> Result<ResourceSample, String> {
    let handle = {
        let map = sessions.0.lock().await;
        map.get(&session_id)
            .map(|session| session.handle.clone())
            .ok_or_else(|| "MONITOR_DISCONNECTED".to_string())?
    };
    sample_resources(&handle).await
}

async fn sample_resources(
    handle: &client::Handle<ForwardingHandler>,
) -> Result<ResourceSample, String> {
    let start = Instant::now();
    let mut channel = tokio::time::timeout(SAMPLE_TIMEOUT, handle.channel_open_session())
        .await
        .map_err(|_| "MONITOR_TIMEOUT".to_string())?
        .map_err(|_| "MONITOR_CHANNEL".to_string())?;
    let latency_ms = start.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let result = tokio::time::timeout(
        SAMPLE_TIMEOUT.saturating_sub(start.elapsed()),
        collect(&mut channel),
    )
    .await;
    let _ = tokio::time::timeout(Duration::from_millis(150), channel.close()).await;
    let bytes = result.map_err(|_| "MONITOR_TIMEOUT".to_string())??;
    parse_sample(&bytes, latency_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resource_usage_from_counter_deltas() {
        let sample = parse_sample(b"1000 700\n1300 850\n4000 1000\n86\n9001\n", 18).unwrap();
        assert_eq!((sample.cpu, sample.memory, sample.disk), (50, 75, 86));
        assert_eq!((sample.uptime_seconds, sample.latency_ms), (9001, 18));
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
    // Uses a disposable SSH server with the password supplied by the test harness.
    #[test]
    #[ignore = "requires a local Linux SSH fixture"]
    fn samples_a_linux_host_without_interrupting_its_shell() {
        use crate::{connect_authenticated, AuthArgs};

        tauri::async_runtime::block_on(async {
            let port = std::env::var("ANYTERM_TEST_SSH_PORT")
                .unwrap()
                .parse()
                .unwrap();
            let password = std::env::var("ANYTERM_TEST_SSH_PASSWORD").unwrap();
            let known_hosts =
                std::env::temp_dir().join(format!("anyterm-monitor-test-{}", std::process::id()));
            let handle = connect_authenticated(
                known_hosts.clone(),
                AuthArgs {
                    host: "127.0.0.1".into(),
                    port,
                    username: "anytermtest".into(),
                },
                None,
                async move { Ok(password.into()) },
            )
            .await
            .unwrap();

            let mut shell = handle.channel_open_session().await.unwrap();
            shell
                .request_pty(true, "xterm", 80, 24, 0, 0, &[])
                .await
                .unwrap();
            assert!(matches!(shell.wait().await, Some(ChannelMsg::Success)));
            shell.request_shell(true).await.unwrap();

            let sample = sample_resources(&handle).await.unwrap();
            assert!(sample.uptime_seconds > 0);
            assert!(sample.cpu <= 100 && sample.memory <= 100 && sample.disk <= 100);

            shell
                .data(&b"printf 'ANYTERM_%s\\n' 'PTY_READY'\n"[..])
                .await
                .unwrap();
            let transcript = tokio::time::timeout(Duration::from_secs(5), async {
                let mut transcript = Vec::new();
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
                String::from_utf8_lossy(&transcript).into_owned()
            })
            .await
            .unwrap();
            assert!(transcript.contains("ANYTERM_PTY_READY"), "{transcript}");
            assert!(!transcript.contains("/proc/stat"), "{transcript}");
            shell.close().await.unwrap();
            std::fs::remove_file(known_hosts).unwrap();
        });
    }
}
