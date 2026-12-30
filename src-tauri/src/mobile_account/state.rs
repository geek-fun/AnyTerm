use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
pub(super) struct Vault {
    pub(super) installation: String,
    pub(super) session: Option<Session>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Session {
    pub(super) handle: String,
    pub(super) email: String,
    #[serde(flatten)]
    pub(super) tokens: Tokens,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Tokens {
    #[serde(rename = "accountId")]
    pub(super) account: String,
    pub(super) access_token: String,
    pub(super) refresh_token: String,
}

impl Session {
    pub(super) fn public(&self) -> Value {
        json!({"handle": self.handle, "accountId": self.tokens.account, "email": self.email})
    }
}

pub(super) fn expired() -> String {
    "SESSION_REJECTED".into()
}

pub(super) fn checked_tokens(data: Value) -> Result<Tokens, String> {
    let tokens: Tokens = serde_json::from_value(data).map_err(|_| "invalid_response")?;
    if tokens.account.is_empty()
        || !tokens.access_token.starts_with("ma1.")
        || !tokens.refresh_token.starts_with("mr1.")
    {
        return Err("invalid_response".into());
    }
    Ok(tokens)
}

pub(super) fn current<'a>(vault: &'a Vault, handle: &str) -> Result<&'a Session, String> {
    vault
        .session
        .as_ref()
        .filter(|s| s.handle == handle)
        .ok_or_else(expired)
}

pub(super) struct Plan {
    pub(super) handle: String,
    checked: Instant,
    pub(super) expiry: Option<String>,
}

impl Plan {
    pub(super) const ENDPOINT: &'static str = "/api/v1/entitlements";

    pub(super) fn from_entitlements(handle: &str, data: &Value) -> Self {
        Self {
            handle: handle.into(),
            checked: Instant::now(),
            expiry: data["ultimateExpiresAt"].as_str().map(String::from),
        }
    }

    pub(super) fn fresh(&self) -> bool {
        self.fresh_at(Instant::now())
    }

    fn fresh_at(&self, now: Instant) -> bool {
        now.duration_since(self.checked) < Duration::from_secs(60)
    }

    pub(super) fn active(&self) -> bool {
        self.fresh()
            && self
                .expiry
                .as_deref()
                .and_then(|raw| OffsetDateTime::parse(raw, &Rfc3339).ok())
                .is_some_and(|date| date > OffsetDateTime::now_utc())
    }
}

impl Vault {
    pub(super) fn sync_profile(&mut self, handle: &str, profile: &Value) -> Result<bool, String> {
        let session = current(self, handle)?;
        let account = profile["accountId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("invalid_response")?;
        if account != session.tokens.account {
            return Err(expired());
        }
        let Some(email) = profile["email"]
            .as_str()
            .filter(|v| !v.is_empty() && *v != session.email)
        else {
            return Ok(false);
        };
        self.session.as_mut().ok_or_else(expired)?.email = email.to_owned();
        Ok(true)
    }

    pub(super) fn clear_session(&mut self, handle: &str) -> bool {
        if current(self, handle).is_err() {
            return false;
        }
        self.session = None;
        true
    }
}

#[derive(Clone)]
pub(super) struct Pending {
    id: String,
    pub(super) secret: String,
    issued: Instant,
    pub(super) kind: &'static str,
    pub(super) email: String,
}

// Access is serialized with vault writes. Only the native prompt releases the lock.
pub(super) struct LoginFlow {
    prompt: Option<Uuid>,
    pending: Option<Pending>,
}

impl LoginFlow {
    pub(super) const fn new() -> Self {
        Self {
            prompt: None,
            pending: None,
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    pub(super) fn start(&mut self) -> Uuid {
        self.reset();
        let id = Uuid::new_v4();
        self.prompt = Some(id);
        id
    }

    pub(super) fn resume(&mut self, id: Uuid) -> Result<(), String> {
        if self.prompt != Some(id) {
            return Err("cancelled".into());
        }
        self.prompt = None;
        Ok(())
    }

    pub(super) fn park(&mut self, kind: &'static str, secret: String, email: String) -> String {
        let id = Uuid::new_v4().to_string();
        self.pending = Some(Pending {
            id: id.clone(),
            secret,
            issued: Instant::now(),
            kind,
            email,
        });
        id
    }

    pub(super) fn pending(&mut self, id: &str) -> Result<Pending, String> {
        self.pending_at(id, Instant::now())
    }

    fn pending_at(&mut self, id: &str, now: Instant) -> Result<Pending, String> {
        if self.pending.as_ref().is_some_and(|item| {
            now.duration_since(item.issued).as_secs()
                >= if item.kind == "replace" { 300 } else { 180 }
        }) {
            self.pending = None;
        }
        self.pending
            .as_ref()
            .filter(|item| item.id == id)
            .cloned()
            .ok_or_else(|| "5043".into())
    }

    pub(super) fn complete(&mut self, result: Result<Value, String>) -> Result<Value, String> {
        if !matches!(&result, Err(code) if matches!(code.as_str(),"network" | "429" | "4291" | "4292"))
        {
            self.pending = None;
        }
        result
    }
}

pub(super) struct Challenge {
    pub(super) handle: String,
    pub(super) reference: String,
    pub(super) field: &'static str,
    pub(super) value: String,
    pub(super) issued: Instant,
}

impl Challenge {
    pub(super) fn matches(&self, handle: &str, reference: &str, field: &str) -> bool {
        self.matches_at(handle, reference, field, Instant::now())
    }

    fn matches_at(&self, handle: &str, reference: &str, field: &str, now: Instant) -> bool {
        self.handle == handle
            && self.reference == reference
            && self.field == field
            && now.duration_since(self.issued).as_secs()
                < if field == "challenge" { 600 } else { 180 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vault {
        serde_json::from_value(json!({
            "installation":"device",
            "session":{"handle":"current","email":"old@example.test","accountId":"owner",
                "access_token":"ma1.test", "refresh_token":"mr1.test"}
        }))
        .unwrap()
    }

    #[test]
    fn token_validation_rejects_swapped_credentials_and_hides_secrets() {
        let vault = fixture();
        let session = current(&vault, "current").unwrap();
        assert_eq!(
            session.public(),
            json!({"handle":"current","accountId":"owner","email":"old@example.test"})
        );
        let mut data = serde_json::to_value(&session.tokens).unwrap();
        assert!(checked_tokens(data.clone()).is_ok());
        for (field, invalid) in [
            ("accountId", ""),
            ("access_token", "mr1.test"),
            ("refresh_token", "ma1.test"),
        ] {
            let mut bad = data.clone();
            bad[field] = json!(invalid);
            assert!(checked_tokens(bad).is_err());
        }
        data.as_object_mut().unwrap().remove("access_token");
        assert!(checked_tokens(data).is_err());
    }

    #[test]
    fn profile_changes_and_revocation_are_scoped_to_the_current_login() {
        let mut vault = fixture();
        let profile = json!({"email":"new@example.test","accountId":"owner"});
        assert_eq!(vault.sync_profile("other", &profile), Err(expired()));
        assert_eq!(
            vault.sync_profile("current", &json!({})),
            Err("invalid_response".into())
        );
        assert_eq!(
            vault.sync_profile(
                "current",
                &json!({"accountId":"other","email":"wrong@example.test"})
            ),
            Err(expired())
        );
        assert_eq!(vault.sync_profile("current", &profile), Ok(true));
        assert_eq!(vault.sync_profile("current", &profile), Ok(false));
        assert!(!vault.clear_session("old"));
        let mut restored: Vault =
            serde_json::from_value(serde_json::to_value(vault).unwrap()).unwrap();
        assert_eq!(
            current(&restored, "current").unwrap().email,
            "new@example.test"
        );
        assert!(restored.clear_session("current"));
        assert!(restored.session.is_none());
        assert_eq!(restored.installation, "device");
    }

    #[test]
    fn cancelled_or_superseded_prompts_cannot_resume() {
        let mut flow = LoginFlow::new();
        let first = flow.start();
        let second = flow.start();
        assert!(flow.resume(first).is_err());
        assert!(flow.resume(second).is_ok());
        assert!(flow.resume(second).is_err());
        let third = flow.start();
        flow.reset();
        assert!(flow.resume(third).is_err());
    }

    #[test]
    fn pending_requests_survive_transient_errors_only_until_completion() {
        for kind in ["apple", "google", "replace"] {
            let mut flow = LoginFlow::new();
            let id = flow.park(kind, "opaque".into(), "demo@example.test".into());
            assert_ne!(id, "opaque");
            assert!(flow.pending("wrong").is_err());
            for reason in ["network", "429", "4291", "4292"] {
                assert!(flow.complete(Err(reason.into())).is_err());
                let pending = flow.pending(&id).unwrap();
                assert_eq!(pending.secret, "opaque");
                assert_eq!(pending.email, "demo@example.test");
            }
            flow.complete(Ok(Value::Null)).unwrap();
            assert!(flow.pending(&id).is_err());
            let id = flow.park(kind, "secret".into(), String::new());
            assert!(flow.complete(Err("5043".into())).is_err());
            assert!(flow.pending(&id).is_err());
        }
    }

    #[test]
    fn challenges_are_bound_to_handle_action_reference_and_expiry() {
        for (field, ttl) in [("challenge", 600), ("confirmation", 180)] {
            let challenge = Challenge {
                handle: "a".into(),
                reference: "ref".into(),
                field,
                value: "server".into(),
                issued: Instant::now(),
            };
            assert_ne!(challenge.value, challenge.reference);
            assert!(challenge.matches("a", "ref", field));
            assert!(!challenge.matches("b", "ref", field));
            assert!(!challenge.matches("a", "server", field));
            assert!(!challenge.matches("a", "ref", "unknown"));
            let deadline = challenge.issued + Duration::from_secs(ttl);
            assert!(challenge.matches_at("a", "ref", field, deadline - Duration::from_secs(1)));
            assert!(!challenge.matches_at("a", "ref", field, deadline));
        }
    }

    #[test]
    fn resending_never_extends_the_original_deadline() {
        for (kind, ttl) in [("replace", 300), ("apple", 180), ("google", 180)] {
            let mut flow = LoginFlow::new();
            let id = flow.park(kind, "secret".into(), String::new());
            let deadline = flow.pending(&id).unwrap().issued + Duration::from_secs(ttl);
            assert!(flow.complete(Err("network".into())).is_err());
            assert!(flow
                .pending_at(&id, deadline - Duration::from_secs(1))
                .is_ok());
            assert!(flow.pending_at(&id, deadline).is_err());
            assert!(flow.pending.is_none());
        }
    }

    #[test]
    fn mobile_plan_reads_ultimate_expiry_from_account_entitlements() {
        assert_eq!(Plan::ENDPOINT, "/api/v1/entitlements");
        let expiry = "2100-01-01T00:00:00.000Z";
        let paid = Plan::from_entitlements("current", &json!({"ultimateExpiresAt": expiry}));
        assert!(paid.active());
        assert_eq!(paid.handle, "current");
        assert_eq!(paid.expiry.as_deref(), Some(expiry));

        let free = Plan::from_entitlements(
            "current",
            &json!({"ultimateExpiresAt": null, "versionLockHorizon": expiry}),
        );
        assert!(!free.active());
        assert_eq!(free.expiry, None);
    }

    #[test]
    fn only_fresh_plans_with_a_future_expiry_are_active() {
        let mut plan = Plan {
            handle: "owner".into(),
            checked: Instant::now(),
            expiry: None,
        };
        assert_eq!(plan.handle, "owner");
        assert!(!plan.active());
        for date in ["invalid", "2000-01-01T00:00:00Z"] {
            plan.expiry = Some(date.into());
            assert!(!plan.active());
        }
        plan.expiry = Some("2100-01-01T00:00:00Z".into());
        assert!(plan.active());
        assert!(!plan.fresh_at(plan.checked + Duration::from_secs(60)));
    }
}
