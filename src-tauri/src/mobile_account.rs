//! Mobile tokens and installation proof stay in native storage. The webview
//! receives only a per-login handle, which is never accepted by the server.
#[path = "mobile_account/security.rs"]
mod security;
#[path = "mobile_account/state.rs"]
mod state;
use state::{checked_tokens, current, expired, LoginFlow, Plan, Session, Vault};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    sync::{LazyLock, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_mobile_account::native;
use tokio::sync::Mutex;
use uuid::Uuid;

const APP: &str = "anyterm";
const BASE: &str = "https://geekfun-api.wentsen.com";
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("mobile account client")
});

pub(crate) fn init(handle: &AppHandle) {
    let _ = APP_HANDLE.set(handle.clone());
}
static LOCK: Mutex<LoginFlow> = Mutex::const_new(LoginFlow::new());

pub(crate) fn app() -> Result<&'static tauri::AppHandle, String> {
    APP_HANDLE.get().ok_or_else(|| "account_storage".into())
}

async fn read() -> Result<Vault, String> {
    let raw = native(app()?, "readSession", json!({})).await?;
    let value = raw["value"].as_str().ok_or("account_storage")?;
    if value.is_empty() {
        let installation = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let vault = Vault {
            installation,
            session: None,
        };
        save(&vault).await?;
        return Ok(vault);
    }
    serde_json::from_str(value).map_err(|_| "account_storage".into())
}

async fn save(vault: &Vault) -> Result<(), String> {
    let text = serde_json::to_string(vault).map_err(|_| "account_storage")?;
    native(app()?, "writeSession", json!({"value":text})).await?;
    Ok(())
}

async fn device(vault: &Vault, full: bool) -> Result<Value, String> {
    let device = native(app()?, "device", json!({})).await?;
    let mut proof = json!({
        "app": APP, "deviceKey": device["deviceKey"], "installationKey": vault.installation
    });
    if full {
        proof["platform"] = json!(std::env::consts::OS);
        proof["model"] = device["model"].clone();
        proof["brand"] = device["brand"].clone();
    }
    Ok(proof)
}

async fn post(path: &str, body: Value, access: Option<&str>) -> Result<Value, String> {
    let request = HTTP.post(format!("{}{path}", BASE)).json(&body);
    let request = if let Some(token) = access {
        request.bearer_auth(token)
    } else {
        request
    };
    let response = request.send().await.map_err(|_| "network")?;
    let status = response.status();
    if status.is_server_error() {
        return Err("network".into());
    }
    if status.as_u16() == 429 {
        return Err("429".into());
    }
    if status.as_u16() == 401 {
        return Err(expired());
    }
    let mut raw = response
        .json::<Value>()
        .await
        .map_err(|_| "invalid_response")?;
    let code = raw["code"].as_u64().ok_or("invalid_response")?;
    if (status.is_success() && matches!(code, 2000 | 2001))
        || (status.as_u16() == 409 && code == 5040)
    {
        return Ok(raw["data"].take());
    }
    Err(code.to_string())
}

async fn renew(vault: &mut Vault, handle: &str) -> Result<(), String> {
    let mut body = device(vault, false).await?;
    let s = current(vault, handle)?;
    body["refresh_token"] = json!(s.tokens.refresh_token);
    let tokens = checked_tokens(post("/api/v1/mobile/refresh", body, None).await?)?;
    if tokens.account != s.tokens.account {
        return Err(expired());
    }
    vault.session.as_mut().ok_or_else(expired)?.tokens = tokens;
    save(vault).await
}

async fn clear_session(vault: &mut Vault, handle: &str) -> Result<(), String> {
    if vault.clear_session(handle) {
        security::clear(handle).await;
        invalidate(app()?);
        save(vault).await?;
    }
    Ok(())
}

async fn revoke(mut vault: Vault, handle: &str) -> Result<(), String> {
    let Ok(s) = current(&vault, handle) else {
        return Ok(());
    };
    let lease = s.tokens.refresh_token.clone();
    clear_session(&mut vault, handle).await?;
    // Local sign-out must survive a network outage.
    if let Ok(mut proof) = device(&vault, false).await {
        proof["refresh_token"] = json!(lease);
        tauri::async_runtime::spawn(async move {
            let _ = post("/api/v1/mobile/logout", proof, None).await;
        });
    }
    Ok(())
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Apple,
    Google,
    Password,
}

async fn get(path: &str, token: Option<&str>) -> Result<Value, String> {
    let request = HTTP.get(format!("{}{path}", BASE));
    let response = if let Some(token) = token {
        request.bearer_auth(token)
    } else {
        request
    }
    .send()
    .await
    .map_err(|_| "network")?;
    if response.status().as_u16() == 429 {
        return Err("429".into());
    }
    if response.status().as_u16() == 401 {
        return Err(expired());
    }
    if !response.status().is_success() {
        return Err("network".into());
    }
    let mut body = response
        .json::<Value>()
        .await
        .map_err(|_| "invalid_response")?;
    if body["code"] != 2000 {
        return Err("invalid_response".into());
    }
    Ok(body["data"].take())
}

async fn providers() -> Result<Value, String> {
    let config = get(
        &format!(
            "/api/v1/mobile/providers?app={APP}&platform={}",
            std::env::consts::OS
        ),
        None,
    )
    .await?;
    #[cfg(target_os = "ios")]
    let (apple, google_enabled) = {
        let signed = native(app()?, "capabilities", json!({})).await?;
        let apple = signed["apple"] == true
            && config["apple"].is_string()
            && config["apple"] == signed["bundle"];
        let google_enabled = config["google"].as_str().is_some_and(|client| {
            let reverse = client.split('.').rev().collect::<Vec<_>>().join(".");
            signed["schemes"]
                .as_array()
                .is_some_and(|values| values.iter().any(|v| v.as_str() == Some(reverse.as_str())))
        });
        (apple, apple && google_enabled)
    };
    #[cfg(target_os = "android")]
    let (apple, google_enabled) = (false, true);
    let google = config["google"]
        .as_str()
        .filter(|v| google_enabled && v.ends_with(".apps.googleusercontent.com"));
    Ok(json!({"apple":apple,"google":google.is_some(),"client":google}))
}

fn text<'a>(body: &'a Value, field: &str) -> Result<&'a str, String> {
    body[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "invalid_response".into())
}

async fn google(client: &str) -> Result<String, String> {
    let response = native(app()?, "google", json!({"clientId":client})).await?;
    if response["cancelled"] == true {
        return Err("cancelled".into());
    }
    #[cfg(target_os = "android")]
    return Ok(text(&response, "idToken")?.to_owned());
    #[cfg(target_os = "ios")]
    {
        let form = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", client)
            .append_pair("code", text(&response, "code")?)
            .append_pair("code_verifier", text(&response, "verifier")?)
            .append_pair("redirect_uri", text(&response, "redirect")?)
            .append_pair("grant_type", "authorization_code")
            .finish();
        let token = HTTP
            .post("https://oauth2.googleapis.com/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form)
            .send()
            .await
            .map_err(|_| "network")?
            .json::<Value>()
            .await
            .map_err(|_| "invalid_response")?;
        Ok(text(&token, "id_token")?.to_owned())
    }
}

async fn apple_prompt(intent: &str) -> Result<Value, String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use sha2::{Digest, Sha256};
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let start = post(
        "/api/v1/apple/start",
        json!({"app":APP,"intent":intent,"challenge":challenge}),
        None,
    )
    .await?;
    let state = text(&start, "state")?;
    let result = native(
        app()?,
        "apple",
        json!({"state":state,"nonce":text(&start,"nonce")?}),
    )
    .await?;
    if result["cancelled"] == true {
        return Err("cancelled".into());
    }
    if text(&result, "state")? != state {
        return Err("invalid_response".into());
    }
    let mut body = json!({"state":state,"code":text(&result,"code")?,"verifier":verifier});
    if let Some(name) = result["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body["name"] = json!(name.chars().take(100).collect::<String>());
    }
    Ok(body)
}

async fn proof(method: Provider, password: &str, intent: &str) -> Result<Value, String> {
    if matches!(method, Provider::Password) {
        if password.is_empty() {
            return Err("4001".into());
        }
        return Ok(json!({"password":password}));
    }
    let config = providers().await?;
    match method {
        Provider::Apple if config["apple"] == true => {
            post("/api/v1/apple/finish", apple_prompt(intent).await?, None).await
        }
        Provider::Google => Ok(json!({"google":google(text(&config,"client")?).await?,
              "client":{"app":APP,"platform":std::env::consts::OS}})),
        _ => Err("invalid_provider".into()),
    }
}

async fn finish(
    flow: &mut LoginFlow,
    vault: &mut Vault,
    email: String,
    result: Value,
) -> Result<Value, String> {
    if let Some(challenge) = result["confirmation"].as_str() {
        let id = flow.park("replace", challenge.into(), email);
        return Ok(
            json!({"confirmation":id,"model":result["current"]["model"],"deviceClass":result["current"]["deviceClass"]}),
        );
    }
    if result["needs_consent"] == true {
        let id = flow.park(
            "apple",
            text(&result, "registration")?.to_owned(),
            String::new(),
        );
        return Ok(json!({"registration":id}));
    }
    let tokens = checked_tokens(result)?;
    let email = if email.is_empty() {
        get("/api/v1/identities", Some(&tokens.access_token))
            .await
            .ok()
            .and_then(|data| data["email"].as_str().map(str::to_owned))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "GEEKFUN".into())
    } else {
        email
    };
    let session = Session {
        handle: Uuid::new_v4().to_string(),
        email,
        tokens,
    };
    let response = session.public();
    invalidate(app()?);
    vault.session = Some(session);
    save(vault).await?;
    Ok(response)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Restore,
    #[cfg(target_os = "android")]
    Appearance {
        dark: bool,
    },
    Code {
        email: String,
        register: bool,
    },
    Reset {
        email: String,
    },
    Login {
        email: String,
        password: String,
        verification: String,
    },
    LoginCode {
        email: String,
        code: String,
        verification: String,
    },
    Register {
        email: String,
        code: String,
        password: String,
        verification: String,
        consent: bool,
    },
    Confirm {
        confirmation: String,
    },
    Cancel,
    Providers,
    Provider {
        provider: Provider,
    },
    Consent {
        registration: String,
        consent: bool,
    },
    Legal {
        document: String,
    },
    Security {
        handle: String,
        change: security::Change,
    },
}

#[tauri::command]
pub async fn mobile_account(request: Request) -> Result<Value, String> {
    let request = match request {
        #[cfg(target_os = "android")]
        Request::Appearance { dark } => {
            return native(app()?, "appearance", json!({"dark":dark})).await
        }
        Request::Providers => {
            let config = providers().await?;
            return Ok(json!({"apple":config["apple"],"google":config["google"]}));
        }
        Request::Legal { document } => {
            return native(app()?, "legal", json!({"document":document})).await
        }
        Request::Code { email, register } => {
            return post(
                "/api/accounts/mailer",
                json!({
                    "email": email, "email_type": if register {"REGISTER"} else {"LOGIN"}
                }),
                None,
            )
            .await
        }
        Request::Reset { email } => {
            return post("/api/auth/forgot-password", json!({"email":email}), None).await
        }
        Request::Security { handle, change } => {
            let mut flow = LOCK.lock().await;
            let mut vault = read().await?;
            current(&vault, &handle)?;
            let body = if change.needs_prompt() {
                // Do not keep credentials or the vault lock across a native sheet.
                drop(vault);
                drop(flow);
                let proof = security::prepare(&handle, change).await?;
                flow = LOCK.lock().await;
                vault = read().await?;
                current(&vault, &handle)?;
                proof
            } else {
                security::prepare(&handle, change).await?
            };
            let result = security::run(&mut vault, &handle, body).await;
            if matches!(&result, Err(e) if *e == expired())
                || matches!(&result, Ok(value) if value["signOut"] == true)
            {
                flow.reset();
                clear_session(&mut vault, &handle).await?;
            }
            return result;
        }
        Request::Provider { provider } => {
            let prompt = LOCK.lock().await.start();
            let config = providers().await?;
            let credential = match provider {
                Provider::Apple if config["apple"] == true => apple_prompt("login").await?,
                Provider::Google => json!({"id_token":google(text(&config,"client")?).await?}),
                _ => return Err("invalid_provider".into()),
            };
            let mut flow = LOCK.lock().await;
            flow.resume(prompt)?;
            let mut vault = read().await?;
            let mut body = credential;
            body["mobile"] = device(&vault, true).await?;
            let result = match provider {
                Provider::Apple => post("/api/v1/apple/finish", body, None).await?,
                Provider::Google => {
                    body["mode"] = json!("google");
                    let token = text(&body, "id_token")?.to_owned();
                    match post("/api/auth/login", body, None).await {
                        Err(code) if code == "4015" => {
                            let id = flow.park("google", token, String::new());
                            return Ok(json!({"registration":id}));
                        }
                        result => result?,
                    }
                }
                Provider::Password => unreachable!(),
            };
            return finish(&mut flow, &mut vault, String::new(), result).await;
        }
        Request::Cancel => {
            LOCK.lock().await.reset();
            return Ok(Value::Null);
        }
        request => request,
    };
    let mut flow = LOCK.lock().await;
    let mut vault = read().await?;
    if matches!(
        request,
        Request::Login { .. } | Request::LoginCode { .. } | Request::Register { .. }
    ) {
        flow.reset();
    }
    let (email, result) = match request {
        #[cfg(target_os = "android")]
        Request::Appearance { .. } => unreachable!(),
        Request::Providers
        | Request::Legal { .. }
        | Request::Cancel
        | Request::Provider { .. }
        | Request::Code { .. }
        | Request::Reset { .. }
        | Request::Security { .. } => unreachable!(),
        Request::Restore => return Ok(vault.session.as_ref().map_or(Value::Null, Session::public)),
        Request::Login {
            email,
            password,
            verification,
        } => {
            let body = json!({"email":email, "password":password,"mode":"password","mobile":device(&vault,true).await?, "turnstile_token":verification});
            (email, post("/api/auth/login", body, None).await?)
        }
        Request::LoginCode {
            email,
            code,
            verification,
        } => {
            let body = json!({"email":email,"code":code,"mode":"code","mobile":device(&vault,true).await?,"turnstile_token":verification});
            (email, post("/api/auth/login", body, None).await?)
        }
        Request::Register {
            email,
            code,
            password,
            verification,
            consent,
        } => {
            if !consent {
                return Err("consent".into());
            }
            let body = json!({"email":email,"password":password,"mode":"password","code":code,"consent":true,"mobile":device(&vault,true).await?,"turnstile_token":verification});
            (email, post("/api/auth/register", body, None).await?)
        }
        Request::Consent {
            registration,
            consent,
        } => {
            if !consent {
                return Err("consent".into());
            }
            let pending = flow.pending(&registration)?;
            let mobile = device(&vault, true).await?;
            let (path, body) = match pending.kind {
                "apple" => (
                    "/api/v1/apple/register",
                    json!({"registration":pending.secret,"mobile":mobile,"consent":true}),
                ),
                "google" => (
                    "/api/auth/register",
                    json!({"mode":"google","id_token":pending.secret,"mobile":mobile,"consent":true}),
                ),
                _ => return Err("5043".into()),
            };
            (String::new(), flow.complete(post(path, body, None).await)?)
        }
        Request::Confirm { confirmation } => {
            let pending = flow.pending(&confirmation)?;
            if pending.kind != "replace" {
                return Err("5043".into());
            }
            let mut body = device(&vault, false).await?;
            body["confirmation"] = json!(pending.secret);
            (
                pending.email,
                flow.complete(post("/api/v1/mobile/confirm", body, None).await)?,
            )
        }
    };
    finish(&mut flow, &mut vault, email, result).await
}

// Native authorization follows the same short recheck window as desktop. A WebView
// account handle identifies the session but cannot grant access to an Agent tool.
#[derive(Default)]
pub(crate) struct Runtime(std::sync::Mutex<Option<Plan>>);

pub(crate) fn invalidate(app: &AppHandle) {
    *app.state::<Runtime>().0.lock().unwrap() = None;
    app.state::<crate::agent::Runtime>().cancel_all();
}

async fn plan(vault: &mut Vault, handle: &str) -> Result<Plan, String> {
    let path = "/api/v1/subscriptions";
    let result = match get(path, Some(&current(vault, handle)?.tokens.access_token)).await {
        Err(e) if e == expired() => {
            renew(vault, handle).await?;
            get(path, Some(&current(vault, handle)?.tokens.access_token)).await?
        }
        other => other?,
    };
    Ok(Plan {
        handle: handle.into(),
        checked: Instant::now(),
        expiry: result["ultimateExpiresAt"].as_str().map(String::from),
    })
}

#[tauri::command]
pub(crate) async fn get_anyterm_account(app: AppHandle, force: bool) -> Result<Value, String> {
    let mut flow = LOCK.lock().await;
    let mut vault = read().await?;
    let signed_out = || json!({"signedIn":false, "signingIn":false, "ultimate":false, "expiresAt":null,"error":null});
    let Some(session) = &vault.session else {
        invalidate(&app);
        return Ok(signed_out());
    };
    let handle = session.handle.clone();
    let mut view = session.public();
    let state = app.state::<Runtime>();
    let cached = state
        .0
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|p| p.handle == handle && p.fresh());
    if force || !cached {
        match plan(&mut vault, &handle).await {
            Ok(updated) => *state.0.lock().unwrap() = Some(updated),
            Err(e) if e == expired() => {
                flow.reset();
                clear_session(&mut vault, &handle).await?;
                return Ok(signed_out());
            }
            Err(_) => {
                invalidate(&app);
                view["error"] = json!("ACCOUNT_UNAVAILABLE");
            }
        }
    }
    let cached = state.0.lock().unwrap();
    view["signedIn"] = json!(true);
    view["signingIn"] = json!(false);
    view["ultimate"] = json!(cached.as_ref().is_some_and(Plan::active));
    view["expiresAt"] = json!(cached.as_ref().and_then(|p| p.expiry.as_deref()));
    Ok(view)
}

pub(crate) async fn require(app: &AppHandle) -> Result<(), &'static str> {
    let view = get_anyterm_account(app.clone(), false)
        .await
        .map_err(|_| "ACCOUNT_UNAVAILABLE")?;
    if view["signedIn"] != true {
        return Err("ACCOUNT_SIGN_IN_REQUIRED");
    }
    if !view["error"].is_null() {
        return Err("ACCOUNT_UNAVAILABLE");
    }
    if !check_current(app) {
        return Err("ACCOUNT_ULTIMATE_REQUIRED");
    }
    Ok(())
}

pub(crate) fn check_current(app: &AppHandle) -> bool {
    app.state::<Runtime>()
        .0
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(Plan::active)
}

#[tauri::command]
pub(crate) async fn sign_out_anyterm(handle: String) -> Result<(), String> {
    let mut flow = LOCK.lock().await;
    let vault = read().await?;
    if current(&vault, &handle).is_ok() {
        flow.reset();
    }
    revoke(vault, &handle).await
}
