//! Best-effort host metadata from an authenticated connection. No background logins.
use crate::{
    storage::{
        self,
        unified::{ConnectionProtocol, ConnectionRecord},
    },
    ChannelMsg, ForwardingHandler, Handle,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::time::{timeout, Duration};

const MAX_OUTPUT: usize = 8192;

// Only fixed, non-interactive commands run on a separate exec channel. Never feed
// server output back to a shell or forward raw output to the UI.
async fn query(handle: &Handle<ForwardingHandler>, command: &'static str) -> Option<String> {
    let mut channel = handle.channel_open_session().await.ok()?;
    channel.exec(true, command).await.ok()?;
    channel.eof().await.ok()?;
    let mut bytes = Vec::new();
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => {
                if data.len() > MAX_OUTPUT - bytes.len() {
                    return None;
                }
                bytes.extend_from_slice(&data);
            }
            ChannelMsg::ExitStatus { exit_status } if exit_status != 0 => return None,
            ChannelMsg::Failure => return None,
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    String::from_utf8(bytes)
        .ok()
        .map(|text| text.trim().to_owned())
}

fn with_version(name: &str, version: &str) -> String {
    let version = version.trim().trim_matches(['"', '\'']);
    if version.len() <= 32
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        format!("{name} {version}")
    } else {
        name.to_owned()
    }
}

fn linux(release: &str) -> String {
    let field = |prefix: &str| {
        release
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_default()
            .trim()
            .trim_matches(['"', '\''])
    };
    let name = match field("ID=") {
        "debian" => "Debian",
        "ubuntu" => "Ubuntu",
        "fedora" => "Fedora",
        "rhel" => "Red Hat Enterprise Linux",
        "centos" => "CentOS",
        "rocky" => "Rocky Linux",
        "almalinux" => "AlmaLinux",
        "amzn" => "Amazon Linux",
        "alpine" => "Alpine Linux",
        "linuxmint" => "Linux Mint",
        "arch" => "Arch Linux",
        "raspbian" => "Raspberry Pi OS",
        "kali" => "Kali Linux",
        "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" => "openSUSE",
        "sles" => "SUSE Linux",
        "nixos" => "NixOS",
        "ol" => "Oracle Linux",
        _ => return "Linux".into(),
    };
    with_version(name, field("VERSION_ID="))
}

fn windows(text: &str) -> Option<String> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("Microsoft Windows ["))?;
    let version = line
        .trim_end()
        .strip_suffix(']')?
        .split_whitespace()
        .next_back()?;
    Some(with_version("Windows", version))
}

pub(crate) async fn detect(handle: &Handle<ForwardingHandler>) -> Option<String> {
    timeout(Duration::from_secs(2), async {
        let kernel = query(handle, "uname -s").await.unwrap_or_default();
        match kernel.as_str() {
            "Linux" => Some(linux(
                &query(handle, "cat /etc/os-release")
                    .await
                    .unwrap_or_default(),
            )),
            "Darwin" => Some(with_version(
                "macOS",
                &query(handle, "sw_vers -productVersion")
                    .await
                    .unwrap_or_default(),
            )),
            "FreeBSD" | "NetBSD" | "OpenBSD" | "DragonFly" => {
                let version = query(handle, "uname -r").await.unwrap_or_default();
                Some(with_version(
                    &kernel,
                    version.split('-').next().unwrap_or_default(),
                ))
            }
            "SunOS" => Some("Solaris".into()),
            "" => windows(&query(handle, "cmd.exe /d /c ver").await?),
            _ => None,
        }
    })
    .await
    .ok()
    .flatten()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Update {
    host_id: String,
    operating_system: String,
    revision: i64,
    updated_at: i64,
}

// Retain only routing metadata, never usernames or credentials.
pub(crate) struct Target {
    connection_id: String,
    protocol: ConnectionProtocol,
    address: String,
    port: u16,
    hops: Vec<String>,
    proxy: bool,
    tunnel: Option<String>,
}

impl Target {
    pub(crate) fn ssh(id: String, target: &storage::HostTarget) -> Self {
        Self {
            connection_id: id,
            protocol: ConnectionProtocol::Ssh,
            address: target.host.clone(),
            port: target.port,
            hops: target.route_hops.clone(),
            proxy: target.use_system_proxy,
            tunnel: None,
        }
    }
    #[cfg(any(desktop, target_env = "ohos"))]
    pub(crate) fn rdp(id: String, address: String, port: u16, tunnel: Option<String>) -> Self {
        Self {
            connection_id: id,
            protocol: ConnectionProtocol::Rdp,
            address,
            port,
            hops: vec![],
            proxy: false,
            tunnel,
        }
    }

    fn matches(&self, connection: &ConnectionRecord) -> bool {
        self.protocol == connection.protocol
            && self.port == connection.port
            && self.tunnel == connection.desktop_ssh_connection_id
            && self.proxy == connection.use_system_proxy
            && self.hops == connection.route_hops
            && (self.tunnel.is_some()
                || self
                    .address
                    .trim()
                    .eq_ignore_ascii_case(&connection.effective_host))
    }

    pub(crate) fn apply(
        self,
        storage: &mut storage::Storage,
        system: String,
    ) -> Result<Option<Update>, &'static str> {
        use rusqlite::OptionalExtension;
        let conn = storage.connection_record(&self.connection_id)?;
        if !self.matches(&conn) || conn.repair_issue.is_some() {
            return Ok(None);
        }
        // The RDP general capability is a platform family. Preserve a more
        // specific result already reported through SSH on the same machine.
        storage.db.query_row(
            "UPDATE host_records SET operating_system=?1, revision=revision+1, updated_at=unixepoch()
             WHERE id=?2 AND operating_system IS NOT ?1
               AND (operating_system IS NULL OR (?3 AND
                (?1 NOT IN ('Linux','macOS','Windows','FreeBSD','OpenBSD','NetBSD','DragonFly')
                  OR operating_system IN ('Linux','macOS','Windows','FreeBSD','OpenBSD','NetBSD','DragonFly'))))
             RETURNING revision, updated_at",
            rusqlite::params![system, conn.host_id, self.protocol == ConnectionProtocol::Ssh],
            |row| {
                Ok(Update {
                    host_id: conn.host_id.clone(),
                    operating_system: system.clone(),
                    revision: row.get(0)?,
                    updated_at: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(|_| "STORAGE_ERROR")
    }

    pub(crate) async fn record(self, app: AppHandle, system: String) {
        if self.connection_id.is_empty() {
            return;
        }
        if let Ok(Some(update)) =
            storage::blocking(app.clone(), move |store| self.apply(store, system)).await
        {
            let _ = app.emit("host-system-detected", update);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_platforms_and_numeric_versions_leave_the_transport() {
        assert_eq!(
            linux("NAME=Ubuntu\nVERSION_ID=\"24.04\"\nID=ubuntu"),
            "Ubuntu 24.04"
        );
        assert_eq!(linux("ID=debian\nVERSION_ID=12\r\n"), "Debian 12");
        assert_eq!(
            linux("ID=unknown\nPRETTY_NAME=untrusted\nVERSION_ID=9"),
            "Linux"
        );
        assert_eq!(linux("ID=alpine\nVERSION_ID=3.20\x1b[0m"), "Alpine Linux");
        assert_eq!(
            windows("Microsoft Windows [Version 10.0.22631.1]").as_deref(),
            Some("Windows 10.0.22631.1")
        );
        assert_eq!(windows("some windows server"), None);
        assert_eq!(with_version("macOS", "15.6.1"), "macOS 15.6.1");
    }
}
