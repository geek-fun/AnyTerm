use serde_json::Value;
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    AppHandle, Manager, Runtime,
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_mobile_account);

struct Native<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("mobile-account")
        .setup(|app, api| {
            #[cfg(target_os = "ios")]
            let handle = api.register_ios_plugin(init_plugin_mobile_account)?;
            #[cfg(target_os = "android")]
            let handle =
                api.register_android_plugin("club.geekfun.account", "MobileAccountPlugin")?;
            app.manage(Native(handle));
            Ok(())
        })
        .build()
}

// Deliberately no JS-facing plugin commands. Credentials are managed by the Rust session layer.
pub async fn native<R: Runtime>(
    app: &AppHandle<R>,
    command: &'static str,
    args: Value,
) -> Result<Value, String> {
    app.state::<Native<R>>()
        .0
        .run_mobile_plugin_async(command, args)
        .await
        .map_err(|_| match command {
            "readSession" | "writeSession" => "account_storage".to_string(),
            _ => "unavailable".to_string(),
        })
}

// Called on the vault's blocking worker. These commands have no JavaScript interface.
#[cfg(target_os = "android")]
pub fn vault_key<R: Runtime>(
    app: &AppHandle<R>,
    command: &str,
    args: Value,
) -> Result<Value, String> {
    app.state::<Native<R>>()
        .0
        .run_mobile_plugin(command, args)
        .map_err(|_| "Keystore unavailable".into())
}

// reqwest and the shared Agent both need the Android system trust store.
#[cfg(target_os = "android")]
#[jni::jni_mangle("club.geekfun.account.MobileAccountPlugin")]
pub fn initTls<'caller>(
    mut unowned_env: jni::EnvUnowned<'caller>,
    _this: jni::objects::JObject<'caller>,
    context: jni::objects::JObject<'caller>,
) {
    unowned_env
        .with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}
