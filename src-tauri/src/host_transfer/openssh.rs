use super::{
    as_utf8, local_username, read_source, PortableHost, INVALID, MAX_FILE_BYTES, MAX_HOSTS,
    READ_FAILED, TOO_LARGE,
};
use crate::storage::AuthMethod;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
struct Directive<'a> {
    key: &'a str,
    value: &'a str,
    raw: &'a str,
}

fn split(line: &str) -> Option<Directive<'_>> {
    let line = line.trim();
    let end = line.find(|c: char| c.is_ascii_whitespace() || c == '=')?;
    let key = &line[..end];
    let value = line[end..].trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '=');
    if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || key.is_empty() {
        return None;
    }
    Some(Directive {
        key,
        value,
        raw: line,
    })
}

fn words(value: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut chars = value.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match ch {
            '"' => quoted = !quoted,
            '\\' if chars
                .peek()
                .is_some_and(|next| next.is_whitespace() || matches!(next, '"' | '#' | '\\')) =>
            {
                word.push(chars.next().expect("escaped character"));
            }
            '#' if !quoted && word.is_empty() => break,
            ch if ch.is_ascii_whitespace() && !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            _ => word.push(ch),
        }
    }
    if quoted {
        return Vec::new();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

pub(super) fn can_store(line: &str) -> bool {
    !line.contains(['\r', '\n', '\0'])
        && split(line).is_some_and(|option| {
            let key = option.key.to_ascii_lowercase();
            // Command strings and environment assignments can carry inline credentials.
            if matches!(
                key.as_str(),
                "proxycommand" | "localcommand" | "remotecommand" | "knownhostscommand" | "setenv"
            ) || (key == "match"
                && words(option.value)
                    .iter()
                    .any(|word| word.trim_start_matches('!').eq_ignore_ascii_case("exec")))
            {
                return false;
            }
            // PasswordAuthentication and similar switches hold boolean values.
            ![
                "password",
                "passphrase",
                "privatekey",
                "secret",
                "credential",
                "token",
            ]
            .iter()
            .any(|suffix| key.ends_with(suffix))
                && !option.value.contains("PRIVATE KEY-----")
        })
}

struct Section<'a> {
    patterns: Option<Vec<String>>,
    options: Vec<Directive<'a>>,
    conditional: bool,
}

pub(super) fn read(path: &Path) -> Result<Vec<PortableHost>, &'static str> {
    let root = dunce::canonicalize(path.parent().ok_or(READ_FAILED)?).map_err(|_| READ_FAILED)?;
    let mut contents = String::new();
    let mut remaining_includes = 256;
    read_with_includes(
        path,
        &root,
        &mut contents,
        &mut Vec::new(),
        &mut remaining_includes,
    )?;
    parse(&contents)
}

fn read_with_includes(
    path: &Path,
    root: &Path,
    contents: &mut String,
    ancestry: &mut Vec<PathBuf>,
    remaining: &mut usize,
) -> Result<(), &'static str> {
    let mut top_level = true;
    ancestry.push(dunce::canonicalize(path).map_err(|_| READ_FAILED)?);
    let data = read_source(path)?;
    for line in as_utf8(&data)?.lines() {
        if (contents.len() + line.len() + 1) as u64 > MAX_FILE_BYTES {
            return Err(TOO_LARGE);
        }
        contents.push_str(line);
        contents.push('\n');
        let Some(directive) = split(line) else {
            continue;
        };
        let key = directive.key.to_ascii_lowercase();
        top_level &= key != "host" && key != "match";
        if !top_level || key != "include" {
            continue;
        }
        // Only expand static, unconditional includes within the selected config directory.
        // Keep conditional, external, or tokenized includes as text on the imported host.
        for pattern in words(directive.value) {
            if pattern.contains(['%', '$']) {
                continue;
            }
            let pattern = data_studio_agent::net::ssh_config::expand_home(&pattern);
            let relative = if pattern.is_absolute() {
                let Ok(relative) = pattern.strip_prefix(root) else {
                    continue;
                };
                relative
            } else {
                &pattern
            };
            if relative
                .components()
                .any(|part| part == std::path::Component::ParentDir)
            {
                continue;
            }
            let (Some(root_str), Some(relative)) = (root.to_str(), relative.to_str()) else {
                continue;
            };
            let expression = format!(
                "{}/{}",
                glob::Pattern::escape(root_str),
                relative.replace('\\', "/")
            );
            let options = glob::MatchOptions {
                require_literal_separator: true,
                ..Default::default()
            };
            let Ok(matches) = glob::glob_with(&expression, options) else {
                continue;
            };
            for entry in matches {
                let path = dunce::canonicalize(entry.map_err(|_| READ_FAILED)?)
                    .map_err(|_| READ_FAILED)?;
                if !path.starts_with(root) || ancestry.contains(&path) || !path.is_file() {
                    continue;
                }
                if *remaining == 0 || ancestry.len() >= 16 {
                    return Err(TOO_LARGE);
                }
                *remaining -= 1;
                read_with_includes(&path, root, contents, ancestry, remaining)?;
                // Host and Match blocks from the included file end at its boundary.
                contents.push_str("Host *\n");
            }
        }
    }
    ancestry.pop();
    Ok(())
}

pub(super) fn parse(text: &str) -> Result<Vec<PortableHost>, &'static str> {
    if text.contains('\0')
        || text.lines().any(|line| {
            let line = line.trim_start();
            (line.starts_with("-----BEGIN ") && line.ends_with("PRIVATE KEY-----"))
                || line.starts_with("PuTTY-User-Key-File-")
        })
    {
        return Err(INVALID);
    }
    let mut aliases = Vec::new();
    let mut seen = HashSet::new();
    let mut sections: Vec<Section<'_>> = Vec::new();
    let mut section = Section {
        patterns: None,
        options: Vec::new(),
        conditional: false,
    };
    for directive in text
        .lines()
        .filter_map(split)
        .filter(|line| !line.raw.starts_with('#'))
    {
        if directive.key.eq_ignore_ascii_case("Host") {
            let patterns = words(directive.value);
            for name in &patterns {
                if !name.contains(['*', '?', '!']) && seen.insert(name.to_ascii_lowercase()) {
                    aliases.push(name.clone());
                }
            }
            sections.push(section);
            section = Section {
                patterns: Some(patterns),
                options: Vec::new(),
                conditional: false,
            };
        } else {
            if directive.key.eq_ignore_ascii_case("Match") {
                section.conditional = true;
            }
            section.options.push(directive);
        }
    }
    sections.push(section);
    if aliases.len() > MAX_HOSTS {
        return Err(TOO_LARGE);
    }

    let user = local_username();
    let mut bytes = 0;
    aliases
        .into_iter()
        .map(|alias| {
            let mut host = PortableHost::new(alias.clone(), alias.clone(), 22, user.clone());
            let mut used = HashSet::new();
            let mut identity = None;
            for section in &sections {
                if let Some(patterns) = &section.patterns {
                    if !matches_host(&alias, patterns) {
                        continue;
                    }
                }
                let mut conditional = false;
                for option in &section.options {
                    let key = option.key.to_ascii_lowercase();
                    conditional |= section.conditional && key == "match";
                    let mapped = !conditional
                        && match key.as_str() {
                            "hostname"
                            | "user"
                            | "port"
                            | "identityfile"
                            | "serveraliveinterval" => {
                                let value = words(option.value);
                                value.first().is_some_and(|value| {
                                    if used.contains(&key) {
                                        return false;
                                    }
                                    match key.as_str() {
                                        "hostname" => host.host = value.replace("%h", &alias),
                                        "user" => host.username = value.clone(),
                                        "port" => {
                                            let Some(port) =
                                                value.parse().ok().filter(|port| *port != 0)
                                            else {
                                                return false;
                                            };
                                            host.port = port;
                                        }
                                        "identityfile" => {
                                            identity = Some((value.clone(), option.raw))
                                        }
                                        "serveraliveinterval" => {
                                            // The shared SSH transport supports an interval of at least 5 seconds.
                                            let seconds = value.parse().ok();
                                            host.keepalive_seconds =
                                                seconds.filter(|seconds| *seconds >= 5);
                                            used.insert(key.clone());
                                            return host.keepalive_seconds.is_some();
                                        }
                                        _ => unreachable!(),
                                    }
                                    used.insert(key.clone());
                                    true
                                })
                            }
                            _ => false,
                        };
                    if !mapped && can_store(option.raw) {
                        bytes += option.raw.len();
                        if bytes as u64 > MAX_FILE_BYTES {
                            return Err(TOO_LARGE);
                        }
                        host.details.ssh_options.push(option.raw.to_owned());
                    }
                }
            }
            if let Some((value, raw)) = identity {
                let path = expand_identity(&value, &host, &alias);
                if let Some(path) = path {
                    host.auth_method = AuthMethod::KeyFile;
                    host.identity_file = Some(path);
                } else {
                    bytes += raw.len();
                    host.details.ssh_options.push(raw.to_owned());
                }
            }
            bytes += host.name.len()
                + host.host.len()
                + host.username.len()
                + host.identity_file.as_deref().map_or(0, str::len);
            if bytes as u64 > MAX_FILE_BYTES {
                return Err(TOO_LARGE);
            }
            Ok(host)
        })
        .collect()
}

fn expand_identity(value: &str, host: &PortableHost, alias: &str) -> Option<String> {
    let mut path = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            path.push(ch);
            continue;
        }
        match chars.next()? {
            '%' => path.push('%'),
            'h' => path.push_str(&host.host),
            'n' => path.push_str(alias),
            'r' => path.push_str(&host.username),
            'p' => path.push_str(&host.port.to_string()),
            'd' => path.push_str(dirs::home_dir()?.to_str()?),
            _ => return None,
        }
    }
    (!path.contains("${")
        && (Path::new(&path).is_absolute() || path.starts_with("~/") || path.starts_with("~\\")))
    .then_some(path)
}

fn matches_host(alias: &str, patterns: &[String]) -> bool {
    let mut matched = false;
    for pattern in patterns {
        if let Some(excluded) = pattern.strip_prefix('!') {
            if wildcard_match(alias.as_bytes(), excluded.as_bytes()) {
                return false;
            }
        } else {
            matched |= wildcard_match(alias.as_bytes(), pattern.as_bytes());
        }
    }
    matched
}

fn wildcard_match(mut value: &[u8], mut pattern: &[u8]) -> bool {
    let mut retry = None;
    while let [ch, tail @ ..] = value {
        match pattern {
            [b'*', rest @ ..] => {
                retry = Some((value, rest));
                pattern = rest;
            }
            [head, rest @ ..] if *head == b'?' || head.eq_ignore_ascii_case(ch) => {
                value = tail;
                pattern = rest;
            }
            _ => match retry {
                Some(([_first, rest @ ..], after_star)) => {
                    retry = Some((rest, after_star));
                    value = rest;
                    pattern = after_star;
                }
                _ => return false,
            },
        }
    }
    pattern.iter().all(|ch| *ch == b'*')
}
