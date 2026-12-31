use crate::device_identity;
use reqwest::{Client, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use std::{
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(desktop)]
use tauri_plugin_deep_link::DeepLinkExt;
#[cfg(desktop)]
use tauri_plugin_opener::OpenerExt;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

const CONSOLE: &str = "https://console.geekfun.club";
const CONSOLE_API: &str = "https://geekfun-api.wentsen.com";
const KEYCHAIN_ACCOUNT: &str = "console-device-session";
const AUTH_EVENT: &str = "anyterm-account-changed";
const CHECK_INTERVAL: Duration = Duration::from_secs(60);
const SIGN_IN_WINDOW: Duration = Duration::from_secs(600);
const UNAVAILABLE: &str = "ACCOUNT_UNAVAILABLE";
const SIGN_IN_REQUIRED: &str = "ACCOUNT_SIGN_IN_REQUIRED";
const ACCOUNT_DISABLED: &str = "ACCOUNT_DISABLED";
pub(crate) const PLATFORM_ACCOUNT_ENABLED: bool = false;

static API: LazyLock<Api> = LazyLock::new(|| {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("ANYTERM_CONSOLE_API_URL") {
        if let Ok(url) = Url::parse(&base) {
            if url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")
                && url.port().is_some()
                && url.path() == "/"
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
            {
                return Api::new(url.as_str().trim_end_matches('/'));
            }
        }
    }
    Api::new(CONSOLE_API)
});

struct Api {
    base: String,
    client: Client,
}

impl Api {
    fn new(base: &str) -> Self {
        Self {
            base: base.into(),
            client: Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("console client configuration"),
        }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, &'static str> {
        let response = request.send().await.map_err(|_| UNAVAILABLE)?;
        let status = response.status();
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(SIGN_IN_REQUIRED);
        }
        let body: Envelope<T> = response.json().await.map_err(|_| UNAVAILABLE)?;
        match body.code {
            5030 => Err("ACCOUNT_DEVICE_LIMIT"),
            4002 | 4003 => Err(SIGN_IN_REQUIRED),
            2000 if status.is_success() => body.data.ok_or(UNAVAILABLE),
            _ => Err(UNAVAILABLE),
        }
    }

    async fn activate(
        &self,
        access: &str,
        device: &device_identity::DevicePayload,
    ) -> Result<String, &'static str> {
        let response: RefreshLease = self
            .call(
                self.client
                    .post(format!("{}/api/v1/devices/activate", self.base))
                    .bearer_auth(access)
                    .json(&json!({ "device":device })),
            )
            .await?;
        Ok(response.refresh_token)
    }

    async fn refresh(
        &self,
        refresh: &str,
        device: &device_identity::DevicePayload,
    ) -> Result<Tokens, &'static str> {
        self.call(
            self.client
                .post(format!("{}/api/v1/auth/refresh", self.base))
                .json(&json!({ "refresh_token":refresh, "device":device })),
        )
        .await
    }

    async fn subscriptions(&self, access: &str) -> Result<Plan, &'static str> {
        self.call(
            self.client
                .get(format!("{}/api/v1/subscriptions", self.base))
                .bearer_auth(access),
        )
        .await
    }

    async fn logout(&self, refresh: String) {
        let _ = self
            .client
            .post(format!("{}/api/v1/auth/logout", self.base))
            .json(&json!({ "refresh_token":refresh }))
            .send()
            .await;
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: u16,
    data: Option<T>,
}

#[derive(Deserialize)]
struct RefreshLease {
    #[serde(alias = "refreshToken")]
    refresh_token: String,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    ultimate_expires_at: Option<String>,
}

impl Plan {
    fn expiry(&self) -> Option<OffsetDateTime> {
        self.ultimate_expires_at
            .as_deref()
            .and_then(|value| OffsetDateTime::parse(value, &Rfc3339).ok())
    }
}

#[derive(Default)]
struct Login {
    state: Option<(String, Instant)>,
}

impl Login {
    fn consume(&mut self, state: &str) -> bool {
        if self.state.as_ref().is_some_and(|(expected, issued)| {
            expected == state && issued.elapsed() < SIGN_IN_WINDOW
        }) {
            self.state.take();
            return true;
        }
        false
    }
}

#[derive(Default)]
struct Session {
    loaded: bool,
    refresh_token: Option<String>,
    access_token: Option<String>,
    lease_dirty: bool,
    plan: Option<Plan>,
    checked_at: Option<Instant>,
    error: Option<&'static str>,
}

impl Session {
    fn plan_active(&self) -> bool {
        self.refresh_token.is_some()
            && self.error.is_none()
            && self
                .checked_at
                .is_some_and(|checked| checked.elapsed() < CHECK_INTERVAL)
            && self
                .plan
                .as_ref()
                .and_then(Plan::expiry)
                .is_some_and(|expiry| expiry > OffsetDateTime::now_utc())
    }

    fn view(&self, signing_in: bool) -> AccountView {
        AccountView {
            signed_in: self.refresh_token.is_some(),
            signing_in,
            ultimate: self.plan_active(),
            expires_at: self
                .plan
                .as_ref()
                .and_then(|plan| plan.ultimate_expires_at.clone()),
            error: self.error,
        }
    }
}

#[derive(Default)]
pub(crate) struct Runtime {
    session: AsyncMutex<Session>,
    login: Mutex<Login>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountView {
    signed_in: bool,
    signing_in: bool,
    ultimate: bool,
    expires_at: Option<String>,
    error: Option<&'static str>,
}

impl AccountView {
    fn disabled() -> Self {
        Self {
            signed_in: false,
            signing_in: false,
            ultimate: false,
            expires_at: None,
            error: None,
        }
    }
}

#[cfg(desktop)]
fn keychain(service: &str) -> Result<keyring::Entry, &'static str> {
    keyring::Entry::new(service, KEYCHAIN_ACCOUNT).map_err(|_| UNAVAILABLE)
}

#[cfg(desktop)]
async fn load_lease(app: &AppHandle) -> Result<Option<String>, &'static str> {
    let service = app.config().identifier.clone();
    tokio::task::spawn_blocking(move || match keychain(&service)?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(UNAVAILABLE),
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[cfg(desktop)]
async fn save_lease(app: &AppHandle, token: Option<String>) -> Result<(), &'static str> {
    let service = app.config().identifier.clone();
    tokio::task::spawn_blocking(move || {
        let entry = keychain(&service)?;
        if let Some(token) = token {
            entry.set_password(&token).map_err(|_| UNAVAILABLE)
        } else {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(UNAVAILABLE),
            }
        }
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[cfg(target_env = "ohos")]
async fn load_lease(_: &AppHandle) -> Result<Option<String>, &'static str> {
    let value = crate::ohos::account_asset(KEYCHAIN_ACCOUNT, crate::ohos_bridge::Asset::Read)
        .await
        .map_err(|_| UNAVAILABLE)?;
    if value.is_empty() {
        return Ok(None);
    }
    value
        .strip_prefix("lease:")
        .map(|token| Some(token.to_owned()))
        .ok_or(UNAVAILABLE)
}

#[cfg(target_env = "ohos")]
async fn save_lease(_: &AppHandle, token: Option<String>) -> Result<(), &'static str> {
    use crate::ohos_bridge::Asset;
    let lease = token.map(|token| format!("lease:{token}"));
    let operation = lease.as_deref().map_or(Asset::Clear, Asset::Write);
    crate::ohos::account_asset(KEYCHAIN_ACCOUNT, operation)
        .await
        .map(|_| ())
        .map_err(|_| UNAVAILABLE)
}

async fn device(app: &AppHandle) -> Result<device_identity::DevicePayload, &'static str> {
    let dir = app.path().app_data_dir().map_err(|_| UNAVAILABLE)?;
    tokio::task::spawn_blocking(move || device_identity::build_payload(&dir))
        .await
        .map_err(|_| UNAVAILABLE)
}

async fn refresh(app: &AppHandle, session: &mut Session, force: bool) -> Result<(), &'static str> {
    if !session.loaded {
        session.refresh_token = load_lease(app).await?;
        session.loaded = true;
    }
    if session.lease_dirty {
        save_lease(app, session.refresh_token.clone()).await?;
        session.lease_dirty = false;
    }
    let refresh = session.refresh_token.as_deref().ok_or(SIGN_IN_REQUIRED)?;
    if !force
        && session.error.is_none()
        && session
            .checked_at
            .is_some_and(|checked| checked.elapsed() < CHECK_INTERVAL)
    {
        return Ok(());
    }
    let plan = if let Some(access) = &session.access_token {
        match API.subscriptions(access).await {
            Ok(plan) => Some(plan),
            Err(SIGN_IN_REQUIRED) => None,
            Err(error) => return Err(error),
        }
    } else {
        None
    };
    let plan = match plan {
        Some(plan) => plan,
        None => {
            let tokens = API.refresh(refresh, &device(app).await?).await?;
            // Update memory even when the OS keychain is temporarily unavailable.
            session.refresh_token = Some(tokens.refresh_token);
            session.access_token = Some(tokens.access_token);
            session.lease_dirty = true;
            save_lease(app, session.refresh_token.clone()).await?;
            session.lease_dirty = false;
            API.subscriptions(session.access_token.as_deref().ok_or(SIGN_IN_REQUIRED)?)
                .await?
        }
    };
    session.plan = Some(plan);
    session.checked_at = Some(Instant::now());
    session.error = None;
    Ok(())
}

async fn sync(app: &AppHandle, session: &mut Session, force: bool) -> Result<(), &'static str> {
    if let Err(error) = refresh(app, session, force).await {
        session.checked_at = None;
        if error == SIGN_IN_REQUIRED && session.refresh_token.is_some() {
            save_lease(app, None).await?;
            *session = Session {
                loaded: true,
                ..Session::default()
            };
        }
        session.error = (error != SIGN_IN_REQUIRED).then_some(error);
        return Err(error);
    }
    Ok(())
}

fn parse_callback(url: &Url) -> Option<(String, String)> {
    if url.scheme() != "anyterm"
        || url.host_str() != Some("auth")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !matches!(url.path(), "" | "/")
        || url.fragment().is_some()
    {
        return None;
    }
    let mut state = None;
    let mut token = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state"
                if state.is_none()
                    && value.len() == 64
                    && value.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
            {
                state = Some(value.into_owned());
            }
            "token"
                if token.is_none()
                    && !value.is_empty()
                    && value.len() <= 8192
                    && !value.chars().any(char::is_control) =>
            {
                token = Some(value.into_owned());
            }
            _ => return None,
        }
    }
    Some((state?, token?))
}

pub(crate) async fn finish_sign_in(app: AppHandle, url: Url) {
    if !PLATFORM_ACCOUNT_ENABLED {
        return;
    }
    let Some((auth_state, access_token)) = parse_callback(&url) else {
        return;
    };
    let runtime = app.state::<Runtime>();
    let mut session = runtime.session.lock().await;
    if !runtime.login.lock().unwrap().consume(&auth_state) {
        return;
    }

    let activated = async {
        let plan = API.subscriptions(&access_token).await?;
        let refresh_token = API.activate(&access_token, &device(&app).await?).await?;
        save_lease(&app, Some(refresh_token.clone())).await?;
        Ok::<_, &'static str>((plan, refresh_token))
    }
    .await;
    match activated {
        Ok((plan, refresh_token)) => {
            *session = Session {
                loaded: true,
                refresh_token: Some(refresh_token),
                access_token: Some(access_token),
                lease_dirty: false,
                plan: Some(plan),
                checked_at: Some(Instant::now()),
                error: None,
            };
        }
        Err(error) => session.error = Some(error),
    }
    drop(session);
    let _ = app.emit(AUTH_EVENT, ());
    #[cfg(desktop)]
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_focus();
    }
}

#[cfg(desktop)]
pub(crate) fn listen(app: &AppHandle) {
    if !PLATFORM_ACCOUNT_ENABLED {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        if app.deep_link().register_all().is_err() {
            log::warn!("Could not register the AnyTerm account return link");
        }
    }
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            tauri::async_runtime::spawn(finish_sign_in(handle.clone(), url));
        }
    });
}

#[tauri::command]
pub(crate) async fn start_anyterm_sign_in(
    _app: AppHandle,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    if !PLATFORM_ACCOUNT_ENABLED {
        return Err(ACCOUNT_DISABLED.into());
    }
    let mut session = runtime.session.lock().await;
    let state = Uuid::new_v4().simple().to_string() + &Uuid::new_v4().simple().to_string();
    runtime.login.lock().unwrap().state = Some((state.clone(), Instant::now()));
    let url = format!("{CONSOLE}/login?source=anyterm&state={state}");
    #[cfg(desktop)]
    let opened = _app.opener().open_url(url, None::<&str>).is_ok();
    #[cfg(target_env = "ohos")]
    let opened = crate::ohos::open_url(&url).await.is_ok();
    if !opened {
        runtime.login.lock().unwrap().state = None;
        return Err("ACCOUNT_BROWSER_UNAVAILABLE".into());
    }
    session.error = None;
    Ok(())
}

#[tauri::command]
pub(crate) async fn get_anyterm_account(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    force: bool,
) -> Result<AccountView, String> {
    if !PLATFORM_ACCOUNT_ENABLED {
        return Ok(AccountView::disabled());
    }
    let mut session = runtime.session.lock().await;
    if !session.loaded || session.refresh_token.is_some() {
        let _ = sync(&app, &mut session, force).await;
    }
    let signing_in = runtime
        .login
        .lock()
        .unwrap()
        .state
        .as_ref()
        .is_some_and(|(_, issued)| issued.elapsed() < SIGN_IN_WINDOW);
    Ok(session.view(signing_in))
}

#[tauri::command]
pub(crate) async fn sign_out_anyterm(
    app: AppHandle,
    runtime: State<'_, Runtime>,
) -> Result<(), String> {
    if !PLATFORM_ACCOUNT_ENABLED {
        return Ok(());
    }
    let mut session = runtime.session.lock().await;
    let refresh = if session.loaded {
        session.refresh_token.clone()
    } else {
        load_lease(&app).await?
    };
    save_lease(&app, None).await?;
    runtime.login.lock().unwrap().state = None;
    *session = Session {
        loaded: true,
        ..Session::default()
    };
    drop(session);
    let _ = app.emit(AUTH_EVENT, ());
    if let Some(refresh) = refresh {
        tauri::async_runtime::spawn(API.logout(refresh));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        http::{header, HeaderMap},
        routing::{get, post},
        Json, Router,
    };
    use serde_json::Value;

    #[test]
    fn callback_requires_the_exact_scheme_endpoint_and_one_time_state() {
        let state = "a".repeat(64);
        let good = Url::parse(&format!("anyterm://auth?state={state}&token=fixture")).unwrap();
        let (parsed_state, token) = parse_callback(&good).unwrap();
        assert_eq!(
            (parsed_state.as_str(), token.as_str()),
            (state.as_str(), "fixture")
        );

        for bad in [
            format!("other://auth?state={state}&token=fixture"),
            format!("anyterm://auth/path?state={state}&token=fixture"),
            format!("anyterm://auth?state={state}&token=first&token=second"),
            "anyterm://auth?token=fixture".to_owned(),
        ] {
            assert!(parse_callback(&Url::parse(&bad).unwrap()).is_none());
        }
        let mut login = Login {
            state: Some((state.clone(), Instant::now())),
        };
        assert!(!login.consume("wrong state"));
        assert!(login.consume(&state));
        assert!(!login.consume(&state));
        login.state = Some((state.clone(), Instant::now() - SIGN_IN_WINDOW));
        assert!(!login.consume(&state));
    }

    #[test]
    fn account_view_reports_only_a_fresh_active_plan() {
        let mut session = Session {
            refresh_token: Some("fixture".into()),
            checked_at: Some(Instant::now()),
            plan: Some(Plan {
                ultimate_expires_at: Some("2200-01-01T00:00:00Z".into()),
            }),
            ..Session::default()
        };
        assert!(session.view(false).ultimate);
        let token = session.refresh_token.take();
        assert!(!session.view(false).ultimate);
        session.refresh_token = token;
        session.checked_at = Some(Instant::now() - CHECK_INTERVAL);
        assert!(!session.view(false).ultimate);
        session.checked_at = Some(Instant::now());
        session.plan.as_mut().unwrap().ultimate_expires_at = Some("2000-01-01T00:00:00Z".into());
        assert!(!session.view(false).ultimate);
        session.plan.as_mut().unwrap().ultimate_expires_at = Some("undetermined".into());
        assert!(!session.view(false).ultimate);
    }

    #[test]
    fn signed_out_status_never_claims_an_active_plan() {
        let view = Session::default().view(false);
        assert!(!view.signed_in);
        assert!(!view.ultimate);
        assert!(view.expires_at.is_none());
    }

    #[test]
    fn platform_account_is_disabled_before_v1() {
        assert!(!PLATFORM_ACCOUNT_ENABLED);
        let view = AccountView::disabled();
        assert!(!view.signed_in);
        assert!(!view.signing_in);
        assert!(!view.ultimate);
        assert!(view.expires_at.is_none());
        assert!(view.error.is_none());
    }

    #[tokio::test]
    async fn console_client_activates_a_device_rotates_its_lease_and_checks_ultimate() {
        let router = Router::new()
            .route("/api/v1/devices/activate", post(|headers: HeaderMap, Json(request): Json<Value>| async move {
                assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-browser-access");
                assert!(request["device"]["fingerprint"].as_str().is_some_and(|hash| hash.len() == 64));
                assert!(!request.to_string().contains("fixture-raw-id"));
                Json(json!({"code":2000,"data":{"refreshToken":"fixture-device-lease"}}))
            }))
            .route("/api/v1/auth/refresh", post(|Json(request): Json<Value>| async move {
                assert_eq!(request["refresh_token"], "fixture-device-lease");
                assert_eq!(request["device"]["platform"], "macos");
                Json(json!({"code":2000,"data":{"access_token":"fixture-rotated-access","refresh_token":"fixture-rotated-lease"}}))
            }))
            .route("/api/v1/subscriptions", get(|headers: HeaderMap| async move {
                if headers[header::AUTHORIZATION] == "Bearer fixture-rotated-access" {
                    (StatusCode::OK, Json(json!({"code":2000,"data":{"ultimateExpiresAt":"2200-01-01T00:00:00Z"}})))
                } else {
                    (StatusCode::UNAUTHORIZED, Json(json!({"code":4002})))
                }
            }));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        let api = Api::new(&format!("http://{address}"));
        let device = device_identity::compose_payload(
            &device_identity::RawIdentity {
                primary: Some("fixture-raw-id".into()),
                secondary: vec![],
                is_virtual: false,
            },
            "fixture-install",
            "Fixture Mac",
            "macos",
        );
        let lease = api
            .activate("fixture-browser-access", &device)
            .await
            .unwrap();
        let tokens = api.refresh(&lease, &device).await.unwrap();
        assert_eq!(tokens.refresh_token, "fixture-rotated-lease");
        assert!(api
            .subscriptions(&tokens.access_token)
            .await
            .unwrap()
            .expiry()
            .is_some_and(|expiry| expiry > OffsetDateTime::now_utc()));
        assert!(matches!(
            api.subscriptions("expired").await,
            Err(SIGN_IN_REQUIRED)
        ));
        server.abort();
    }
}
