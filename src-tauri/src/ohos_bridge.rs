//! Shared contracts for the synchronous vault and document APIs.
use serde::Serialize;
use std::future::Future;

#[derive(Serialize)]
#[serde(tag = "op", content = "secret", rename_all = "lowercase")]
pub(crate) enum Asset<'a> {
    Read,
    Write(&'a str),
    Clear,
}

// Storage can be opened by a Tokio worker before the blocking vault commands
// run. Entering another runtime on that worker would poison the storage lock.
pub(crate) fn wait_for_host(
    call: impl Future<Output = Result<String, ()>> + Send + 'static,
) -> Result<String, ()> {
    use tokio::runtime::{Handle, RuntimeFlavor};

    match Handle::try_current().map(|handle| handle.runtime_flavor()) {
        Err(_) => tauri::async_runtime::block_on(call),
        Ok(RuntimeFlavor::MultiThread) => {
            tokio::task::block_in_place(|| tauri::async_runtime::block_on(call))
        }
        // A current-thread runtime cannot yield its worker with block_in_place.
        Ok(_) => std::thread::Builder::new()
            .spawn(move || tauri::async_runtime::block_on(call))
            .map_err(|_| ())?
            .join()
            .map_err(|_| ())?,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    fn cleanup_while_locked() {
        let storage = Mutex::new(true);
        {
            let mut pending = storage.lock().unwrap();
            let result = wait_for_host(async {
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                Err(())
            });
            assert!(result.is_err());
            assert!(*pending);
            wait_for_host(async { Ok(String::new()) }).unwrap();
            *pending = false;
        }
        assert!(!*storage.lock().unwrap());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn cleanup_on_startup_worker_and_blocking_pool() {
        tokio::spawn(async { cleanup_while_locked() })
            .await
            .unwrap();
        tokio::task::spawn_blocking(cleanup_while_locked)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn cleanup_on_single_thread_runtime() {
        cleanup_while_locked();
    }

    #[test]
    fn asset_values_cannot_select_an_operation() {
        assert_eq!(json!(Asset::Read), json!({"op":"read"}));
        assert_eq!(json!(Asset::Clear), json!({"op":"clear"}));
        for value in ["read", "clear"] {
            assert_eq!(
                json!(Asset::Write(value)),
                json!({"op":"write","secret":value})
            );
        }
    }
}
