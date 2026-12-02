use regex::{Regex, RegexSet};
use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_store::StoreExt;

const CAPACITY: usize = 128 * 1024;
const CONTEXT_LIMIT: usize = 12 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Output(Arc<Mutex<VecDeque<u8>>>);

impl Output {
    pub(crate) fn append(&self, chunk: &[u8]) {
        let mut output = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let chunk = &chunk[chunk.len().saturating_sub(CAPACITY)..];
        let excess = (output.len() + chunk.len()).saturating_sub(CAPACITY);
        output.drain(..excess);
        output.extend(chunk);
    }

    pub(crate) fn excerpt(&self) -> String {
        let output = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let bytes: Vec<_> = output.iter().copied().collect();
        drop(output);
        let text = strip_ansi_escapes::strip(bytes);
        let text = String::from_utf8_lossy(&text)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let text = redact(&text);
        let start = text.ceil_char_boundary(text.len().saturating_sub(CONTEXT_LIMIT));
        text[start..].trim().to_owned()
    }
}

static PRIVATE_KEYS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----|\z)").unwrap()
});
static ASSIGNMENTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(\b[\w.-]*(?:pass(?:word|wd)|secret|token|api[_-]?key|access[_-]?key|client[_-]?key)[\w.-]*["']?\s*[:=]\s*)(?:"[^"\n]*"|'[^'\n]*'|[^\s,;]+)"#).unwrap()
});
static URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([a-zA-Z][a-zA-Z0-9+.-]*://)[^\s/@]+:[^\s/@]+@").unwrap());
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:bearer\s+[a-z0-9._~+/=-]+|(?:sk-(?:proj-|ant-)?|gh[pousr]_|github_pat_|xox[baprs]-)[a-z0-9_-]{12,}|(?:AKIA|ASIA)[A-Z0-9]{16}|eyJ[a-z0-9_-]+\.[a-z0-9_-]+\.[a-z0-9_-]+)\b").unwrap()
});

pub(crate) fn redact(text: &str) -> String {
    let text = PRIVATE_KEYS.replace_all(text, "[redacted private key]");
    let text = ASSIGNMENTS.replace_all(&text, "${1}[redacted]");
    let text = URL_CREDENTIALS.replace_all(&text, "${1}[redacted]@");
    TOKENS.replace_all(&text, "[redacted token]").into_owned()
}

static DENIED_COMMANDS: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        r"(?i)(?:^|[\s;&|()]|/)rm\s+[^\n]*(?:--(?:recursive|force)|-[a-z]*[rf])",
        r"(?i)(?:^|[\s;&|()]|/)(?:dd|mkfs(?:\.[\w-]+)?|wipefs|shutdown|reboot)\b",
        r"(?i)>{1,2}\s*/dev/",
        r"\(\s*\)\s*\{",
    ])
    .unwrap()
});

pub(crate) fn validate_suggestion(command: &str) -> Result<(), String> {
    if command.trim().is_empty()
        || command.len() > 1000
        || command.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err("ASSISTANT_COMMAND_INVALID".into());
    }
    if DENIED_COMMANDS.is_match(command) {
        return Err("ASSISTANT_COMMAND_BLOCKED".into());
    }
    Ok(())
}

const RULES_STORE: &str = ".assistant.st";
const RULES_KEY: &str = "blockedCommandPatterns";

#[derive(Default)]
pub(crate) struct CommandPolicy(Mutex<CommandRules>);

#[derive(Default)]
struct CommandRules {
    patterns: Vec<String>,
    compiled: RegexSet,
}

impl CommandRules {
    fn new(patterns: Vec<String>) -> Result<Self, String> {
        if patterns.len() > 32 || patterns.iter().any(|p| p.is_empty() || p.len() > 200) {
            return Err("ASSISTANT_RULES_INVALID".into());
        }
        let compiled = RegexSet::new(&patterns).map_err(|_| "ASSISTANT_RULES_INVALID")?;
        Ok(Self { patterns, compiled })
    }
}

impl CommandPolicy {
    pub(crate) fn restore(app: &AppHandle) -> Result<(), String> {
        let store = app
            .store_builder(RULES_STORE)
            .disable_auto_save()
            .build()
            .map_err(|_| "ASSISTANT_RULES_UNAVAILABLE")?;
        if let Some(value) = store.get(RULES_KEY) {
            let patterns = serde_json::from_value(value).map_err(|_| "ASSISTANT_RULES_INVALID")?;
            *app.state::<Self>().0.lock().unwrap() = CommandRules::new(patterns)?;
        }
        Ok(())
    }

    pub(crate) fn validate(&self, command: &str) -> Result<(), String> {
        validate_suggestion(command)?;
        if self.0.lock().unwrap().compiled.is_match(command) {
            return Err("ASSISTANT_COMMAND_BLOCKED".into());
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) fn get_assistant_command_rules(policy: State<'_, CommandPolicy>) -> Vec<String> {
    policy.0.lock().unwrap().patterns.clone()
}

#[tauri::command]
pub(crate) fn save_assistant_command_rules(
    app: AppHandle,
    policy: State<'_, CommandPolicy>,
    patterns: Vec<String>,
) -> Result<Vec<String>, String> {
    let rules = CommandRules::new(patterns)?;
    let mut active = policy.0.lock().unwrap();
    let store = app
        .store_builder(RULES_STORE)
        .disable_auto_save()
        .build()
        .map_err(|_| "ASSISTANT_RULES_UNAVAILABLE")?;
    store.set(RULES_KEY, serde_json::json!(rules.patterns));
    if store.save().is_err() {
        store.set(RULES_KEY, serde_json::json!(active.patterns));
        return Err("ASSISTANT_RULES_UNAVAILABLE".into());
    }
    *active = rules;
    Ok(active.patterns.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_terminal_output_and_redacts_common_secrets() {
        let output = Output::default();
        output.append(&vec![b'x'; CAPACITY * 2]);
        output
            .append(b"\n\x1b[31mAPI_TOKEN=\"a secret\"\x1b[0m\nhttps://user:secret@example.test\n");
        output
            .append(b"-----BEGIN PRIVATE KEY-----\nopaque\n-----END PRIVATE KEY-----\nlast line\n");
        assert_eq!(output.0.lock().unwrap().len(), CAPACITY);
        let excerpt = output.excerpt();
        assert!(excerpt.len() <= CONTEXT_LIMIT);
        assert!(excerpt.contains("API_TOKEN=[redacted]"));
        assert!(excerpt.contains("https://[redacted]@example.test"));
        assert!(excerpt.contains("[redacted private key]"));
        assert!(excerpt.ends_with("last line"));
        assert!(!excerpt.contains("secret"));
        assert!(!excerpt.contains('\x1b'));
    }

    #[test]
    fn rejects_controls_and_blocked_command_patterns() {
        assert!(validate_suggestion("ls -lah").is_ok());
        assert!(validate_suggestion("ls\n").is_err());
        assert!(validate_suggestion("ls\x1b").is_err());
        assert!(validate_suggestion("sudo /bin/rm -rf /").is_err());
    }

    #[test]
    fn user_rules_extend_the_default_command_policy() {
        let rules = CommandRules::new(vec![r"\bgit\s+push\b".into()]).unwrap();
        let policy = CommandPolicy(Mutex::new(rules));
        assert!(policy.validate("git status").is_ok());
        assert!(policy.validate("git push").is_err());
        assert!(policy.validate("sudo /bin/rm -rf /").is_err());
        assert!(CommandRules::new(vec!["(".into()]).is_err());
    }
}
