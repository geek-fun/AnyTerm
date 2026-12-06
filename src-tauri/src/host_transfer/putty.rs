use super::{as_utf8, local_username, AuthMethod, PortableHost, INVALID};
use std::collections::HashMap;

const SESSIONS: &str = r"Software\SimonTatham\PuTTY\Sessions";
const HIVE: &str = "HKEY_CURRENT_USER";
const STRINGS: &[&str] = &["HostName", "UserName", "Protocol", "PublicKeyFile"];
const NUMBERS: &[&str] = &["PortNumber", "PingInterval", "PingIntervalSecs"];

#[derive(Default)]
struct Session {
    strings: HashMap<String, String>,
    numbers: HashMap<String, u32>,
}

impl Session {
    fn to_host(&self, encoded_name: &str) -> Option<PortableHost> {
        let name = decode_name(encoded_name);
        let text = |key: &str| {
            self.strings
                .get(key)
                .map(String::as_str)
                .unwrap_or_default()
                .trim()
        };
        let number = |key: &str| self.numbers.get(key).copied();
        let address = text("hostname");
        let protocol = text("protocol");
        if name.eq_ignore_ascii_case("Default Settings")
            || address.is_empty()
            || (!protocol.is_empty() && !protocol.eq_ignore_ascii_case("ssh"))
        {
            return None;
        }
        let (inline_user, address) = address.rsplit_once('@').unwrap_or(("", address));
        let username = [inline_user, text("username")]
            .into_iter()
            .find(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(local_username);
        let port = u16::try_from(number("portnumber").unwrap_or(22)).ok()?;
        if port == 0 || address.is_empty() {
            return None;
        }
        let seconds = number("pinginterval")
            .unwrap_or(0)
            .saturating_mul(60)
            .saturating_add(number("pingintervalsecs").unwrap_or(0));
        let mut host = PortableHost::new(name, address.to_owned(), port, username);
        host.keepalive_seconds = (seconds >= 5).then_some(seconds);
        let identity = text("publickeyfile");
        if !identity.is_empty() {
            // Keep the original path for review. PuTTY's PPK format requires an agent or conversion.
            if identity.to_ascii_lowercase().ends_with(".ppk") {
                host.details
                    .ssh_options
                    .push(format!("PublicKeyFile {identity}"));
            } else {
                host.auth_method = AuthMethod::KeyFile;
                host.identity_file = Some(identity.to_owned());
            }
        } else {
            host.auth_method = AuthMethod::Password;
        }
        Some(host)
    }
}

fn decode_name(encoded: &str) -> String {
    let mut output = Vec::new();
    let mut rest = encoded.as_bytes();
    while let [byte, tail @ ..] = rest {
        if let [b'%', a, b, tail @ ..] = rest {
            if let Some(value) = (*a as char).to_digit(16).zip((*b as char).to_digit(16)) {
                output.push((value.0 * 16 + value.1) as u8);
                rest = tail;
                continue;
            }
        }
        output.push(*byte);
        rest = tail;
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn quoted_value(value: &str) -> Option<String> {
    let mut chars = value.strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut decoded = String::new();
    while let Some(ch) = chars.next() {
        decoded.push(if ch == '\\' { chars.next()? } else { ch });
    }
    Some(decoded)
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<PortableHost>, &'static str> {
    let utf16;
    let text = if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if bytes.len() % 2 != 0 {
            return Err(INVALID);
        }
        let units: Vec<_> = bytes
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        utf16 = String::from_utf16(&units).map_err(|_| INVALID)?;
        &utf16
    } else {
        as_utf8(bytes)?
    };
    let mut lines = text.lines();
    if !matches!(
        lines.next().map(str::trim),
        Some("Windows Registry Editor Version 5.00" | "REGEDIT4")
    ) {
        return Err(INVALID);
    }
    let prefix = format!("{HIVE}\\{SESSIONS}\\").to_ascii_lowercase();
    let mut name = None;
    let mut session = Session::default();
    let mut hosts = Vec::new();
    for line in lines.map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            if let Some(host) = name.and_then(|name| session.to_host(name)) {
                hosts.push(host);
            }
            session = Session::default();
            name = section
                .to_ascii_lowercase()
                .starts_with(&prefix)
                .then(|| &section[prefix.len()..])
                .filter(|name| !name.contains('\\'));
        } else if name.is_some() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let Some(key) = key.strip_prefix('"').and_then(|key| key.strip_suffix('"')) else {
                continue;
            };
            if STRINGS.iter().any(|known| key.eq_ignore_ascii_case(known)) {
                if let Some(value) = quoted_value(value) {
                    session.strings.insert(key.to_ascii_lowercase(), value);
                }
            } else if NUMBERS.iter().any(|known| key.eq_ignore_ascii_case(known)) {
                if let Some(number) = value
                    .strip_prefix("dword:")
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                {
                    session.numbers.insert(key.to_ascii_lowercase(), number);
                }
            }
        }
    }
    if let Some(host) = name.and_then(|name| session.to_host(name)) {
        hosts.push(host);
    }
    Ok(hosts)
}

#[cfg(not(windows))]
pub(super) fn read_registry() -> Result<Vec<PortableHost>, &'static str> {
    Err("HOST_IMPORT_SOURCE_UNAVAILABLE")
}

#[cfg(windows)]
pub(super) fn read_registry() -> Result<Vec<PortableHost>, &'static str> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    match root.open_subkey(SESSIONS) {
        Ok(key) => read_sessions(&key),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(super::READ_FAILED),
    }
}

#[cfg(windows)]
fn read_sessions(key: &winreg::RegKey) -> Result<Vec<PortableHost>, &'static str> {
    let mut hosts = Vec::new();
    for name in key.enum_keys() {
        let name = name.map_err(|_| super::READ_FAILED)?;
        let values = match key.open_subkey(&name) {
            Ok(values) => values,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err(super::READ_FAILED),
        };
        let mut session = Session::default();
        for field in STRINGS {
            if let Ok(value) = values.get_value::<String, _>(field) {
                session.strings.insert(field.to_ascii_lowercase(), value);
            }
        }
        for field in NUMBERS {
            if let Ok(value) = values.get_value::<u32, _>(field) {
                session.numbers.insert(field.to_ascii_lowercase(), value);
            }
        }
        if let Some(host) = session.to_host(&name) {
            hosts.push(host);
        }
        if hosts.len() > super::MAX_HOSTS {
            return Err(super::TOO_LARGE);
        }
    }
    Ok(hosts)
}

#[cfg(all(test, windows))]
#[test]
fn imports_real_windows_registry_values() {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!(r"Software\AnyTermTest-{}", uuid::Uuid::new_v4());
    let (sessions, _) = root.create_subkey(&path).unwrap();
    let (session, _) = sessions.create_subkey("Windows%20fixture").unwrap();
    session
        .set_value("HostName", &"registry.example.test")
        .unwrap();
    session.set_value("UserName", &"operator").unwrap();
    session.set_value("Protocol", &"ssh").unwrap();
    session.set_value("PortNumber", &2224u32).unwrap();
    session.set_value("PingIntervalSecs", &30u32).unwrap();
    session
        .set_value("ProxyPassword", &"fixture-secret")
        .unwrap();
    drop(session);
    let result = read_sessions(&sessions);
    drop(sessions);
    root.delete_subkey_all(path).unwrap();
    let hosts = result.unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].name, "Windows fixture");
    assert_eq!(hosts[0].host, "registry.example.test");
    assert_eq!(hosts[0].username, "operator");
    assert_eq!(hosts[0].port, 2224);
    assert_eq!(hosts[0].keepalive_seconds, Some(30));
    assert!(hosts[0].details.ssh_options.is_empty());
}
