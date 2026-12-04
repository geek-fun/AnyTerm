use data_studio_agent::net::route::FeatureSet;
use tauri::AppHandle;

#[allow(dead_code)]
enum Policy {
    Open,
    Ultimate,
}

const POLICY: Policy = Policy::Open;

pub(crate) async fn gate(app: &AppHandle) -> FeatureSet {
    match POLICY {
        Policy::Open => FeatureSet::ALL,
        Policy::Ultimate if crate::account::require(app).await.is_ok() => FeatureSet::ALL,
        Policy::Ultimate => FeatureSet::DIRECT,
    }
}

#[tauri::command]
pub(crate) async fn ssh_route_allowed(app: AppHandle) -> bool {
    let allowed = gate(&app).await;
    allowed.ssh_jumps && allowed.proxy
}
