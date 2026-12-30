//! Session-bound JSON responses for local Streamable HTTP clients on HarmonyOS.
//! The bridge still owns all grants, operator prompts, session checks and audit records.
use super::*;
use axum::{extract::DefaultBodyLimit, Extension};
use std::{collections::HashMap, sync::Arc, time::Instant};
use uuid::Uuid;

const SESSION: &str = "mcp-session-id";
const IDLE_LIMIT: Duration = Duration::from_secs(24 * 3600);

#[derive(Default, Clone)]
struct Clients(Arc<Mutex<HashMap<Uuid, (Uuid, Instant)>>>);

impl Clients {
    // Keep the wire token out of audit rows. Background job ownership uses
    // the stable, distinct internal ID even across new HTTP connections.
    fn initialize(&self) -> Result<Uuid, StatusCode> {
        let mut clients = self.0.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        clients.retain(|_, (_, last)| last.elapsed() < IDLE_LIMIT);
        if clients.len() >= 128 {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let token = Uuid::new_v4();
        clients.insert(token, (Uuid::new_v4(), Instant::now()));
        Ok(token)
    }

    fn resolve(&self, headers: &HeaderMap, remove: bool) -> Result<Uuid, StatusCode> {
        if headers.get_all(SESSION).iter().count() != 1 {
            return Err(StatusCode::BAD_REQUEST);
        }
        let token = headers
            .get(SESSION)
            .and_then(|value| value.to_str().ok())
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or(StatusCode::BAD_REQUEST)?;
        let mut clients = self.0.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let (id, last) = clients.get_mut(&token).ok_or(StatusCode::NOT_FOUND)?;
        if last.elapsed() >= IDLE_LIMIT {
            clients.remove(&token);
            return Err(StatusCode::NOT_FOUND);
        }
        *last = Instant::now();
        let owner = *id;
        if remove {
            clients.remove(&token);
        }
        Ok(owner)
    }
}

const VERSION: &str = "2025-06-18";
const VERSIONS: &[&str] = &["2025-03-26", VERSION, "2025-11-25"];

pub(super) fn routes() -> Router<AppHandle> {
    Router::new()
        .route("/mcp", post(handle).delete(end_session))
        .layer(Extension(Clients::default()))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
}

fn error(id: &Value, code: i32, message: &str) -> HttpResponse {
    Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})).into_response()
}

fn invocation(params: &Value) -> Option<Invocation> {
    let name = params.get("name")?.as_str()?;
    if !catalog().iter().any(|tool| tool["name"] == name) {
        return None;
    }
    let mut arguments = match params.get("arguments") {
        None => serde_json::Map::new(),
        Some(value) => value.as_object()?.clone(),
    };
    let connection_id = match arguments.remove("connection_id") {
        None => None,
        Some(Value::String(value)) => Some(value),
        _ => return None,
    };
    Some(Invocation {
        name: name.to_owned(),
        connection_id,
        args: Value::Object(arguments),
    })
}

fn tool_result(response: Response) -> Value {
    let text = if response.status == 200 {
        response.data.unwrap_or_default().to_string()
    } else {
        response
            .message
            .unwrap_or_else(|| "Request declined.".to_string())
    };
    json!({"content":[{"type":"text","text":text}],"isError":response.status != 200})
}

fn validate_request(inner: &Mutex<Inner>, headers: &HeaderMap) -> Result<(), StatusCode> {
    let inner = inner.lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if headers.get_all(header::AUTHORIZATION).iter().count() != 1
        || !is_authenticated(&inner, headers)
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    validate_version(headers)
}

fn validate_version(headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut versions = headers.get_all("mcp-protocol-version").iter();
    if versions
        .next()
        .is_some_and(|v| !VERSIONS.iter().any(|version| v == version))
        || versions.next().is_some()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

fn rejection(status: StatusCode) -> HttpResponse {
    if status != StatusCode::UNAUTHORIZED {
        return status.into_response();
    }
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
    )
        .into_response()
}

async fn end_session(
    HttpState(app): HttpState<AppHandle>,
    Extension(clients): Extension<Clients>,
    headers: HeaderMap,
) -> HttpResponse {
    if let Err(status) = validate_request(&app.state::<Runtime>().inner, &headers) {
        return rejection(status);
    }
    match clients.resolve(&headers, true) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(code) => code.into_response(),
    }
}

async fn handle(
    HttpState(app): HttpState<AppHandle>,
    Extension(clients): Extension<Clients>,
    mut headers: HeaderMap,
    Json(body): Json<Value>,
) -> HttpResponse {
    if let Err(status) = validate_request(&app.state::<Runtime>().inner, &headers) {
        return rejection(status);
    }
    if body["jsonrpc"] != "2.0" || !body["method"].is_string() {
        return error(&Value::Null, -32600, "Invalid request");
    }
    let initializing = body["method"] == "initialize";
    let owner = if initializing {
        if headers.contains_key(SESSION) {
            return StatusCode::BAD_REQUEST.into_response();
        }
        None
    } else {
        match clients.resolve(&headers, false) {
            Ok(id) => Some(id),
            Err(status) => return status.into_response(),
        }
    };
    let Some(id) = body.get("id") else {
        // Notifications never execute tools or grant access.
        return StatusCode::ACCEPTED.into_response();
    };
    if !id.is_string() && !id.is_i64() && !id.is_u64() {
        return error(&Value::Null, -32600, "Invalid request ID");
    }
    let result = match body["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let requested = body["params"]["protocolVersion"]
                .as_str()
                .unwrap_or_default();
            let version = if VERSIONS.contains(&requested) {
                requested
            } else {
                VERSION
            };
            json!({"protocolVersion":version, "capabilities":{"tools":{}},
                "serverInfo":{"name":"AnyTerm","version":app.package_info().version.to_string()}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":catalog()}),
        "tools/call" => {
            let Some(owner) = owner else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let Some(call) = invocation(&body["params"]) else {
                return error(id, -32602, "Unknown tool or invalid arguments");
            };
            if crate::storage::blocking(app.clone(), |s| s.require_unlocked())
                .await
                .is_err()
            {
                return StatusCode::FORBIDDEN.into_response();
            }
            headers.insert(
                "x-data-studio-client",
                HeaderValue::from_static("MCP (localhost)"),
            );
            headers.insert(
                "x-data-studio-session",
                HeaderValue::from_str(&owner.to_string()).unwrap(),
            );
            tool_result(invoke(HttpState(app.clone()), headers, Json(call)).await.0)
        }
        _ => return error(id, -32601, "Method not found"),
    };
    let mut response = Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response();
    if initializing {
        match clients.initialize() {
            Ok(token) => {
                response
                    .headers_mut()
                    .insert(SESSION, HeaderValue::from_str(&token.to_string()).unwrap());
            }
            Err(code) => return code.into_response(),
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_optional_but_must_be_unique_and_supported() {
        let mut headers = HeaderMap::new();
        assert_eq!(validate_version(&headers), Ok(()));
        let key = "mcp-protocol-version";
        headers.insert(key, VERSION.parse().unwrap());
        assert_eq!(validate_version(&headers), Ok(()));
        headers.append(key, VERSION.parse().unwrap());
        assert_eq!(validate_version(&headers), Err(StatusCode::BAD_REQUEST));
        headers.insert(key, "unknown".parse().unwrap());
        assert_eq!(validate_version(&headers), Err(StatusCode::BAD_REQUEST));
    }

    #[test]
    fn poisoned_state_fails_closed() {
        let state = Arc::new(Mutex::new(Inner::default()));
        let other = Arc::clone(&state);
        let _ = std::thread::spawn(move || {
            let _guard = other.lock().unwrap();
            panic!("simulated interrupted update");
        })
        .join();
        assert_eq!(
            validate_request(&state, &HeaderMap::new()),
            Err(StatusCode::SERVICE_UNAVAILABLE)
        );
    }

    #[test]
    fn sessions_isolate_job_owners_and_revoke_immediately() {
        let _router = routes();
        let clients = Clients::default();
        let mut headers = HeaderMap::new();
        assert_eq!(
            clients.resolve(&headers, false),
            Err(StatusCode::BAD_REQUEST)
        );
        let first = clients.initialize().unwrap();
        headers.insert(SESSION, first.to_string().parse().unwrap());
        let owner = clients.resolve(&headers, false).unwrap();
        assert_ne!(first, owner);
        assert_eq!(clients.resolve(&headers, false), Ok(owner));
        let second = clients.initialize().unwrap();
        headers.append(SESSION, second.to_string().parse().unwrap());
        assert_eq!(
            clients.resolve(&headers, false),
            Err(StatusCode::BAD_REQUEST)
        );
        headers.insert(SESSION, second.to_string().parse().unwrap());
        assert_ne!(clients.resolve(&headers, true), Ok(owner));
        assert_eq!(clients.resolve(&headers, false), Err(StatusCode::NOT_FOUND));
        headers.insert(SESSION, first.to_string().parse().unwrap());
        assert_eq!(clients.resolve(&headers, false), Ok(owner));
    }
    #[test]
    fn maps_calls_without_trusting_outer_connection_or_client_fields() {
        let params = json!({"name": RUN,"connection_id":"outer","arguments":{"connection_id":"approved","session_id":"tab","command":"pwd"}});
        let request = invocation(&params).unwrap();
        assert_eq!(request.connection_id.as_deref(), Some("approved"));
        assert_eq!(request.args, json!({"session_id":"tab","command":"pwd"}));
        assert!(invocation(&json!({"name":RUN,"arguments":{"connection_id":true}})).is_none());
        assert!(invocation(&json!({"name":"other"})).is_none());
        assert_eq!(tool_result(Response::error(403, "Denied"))["isError"], true);
        assert_eq!(
            tool_result(Response::ok(json!({"ok":true})))["isError"],
            false
        );
    }
}
