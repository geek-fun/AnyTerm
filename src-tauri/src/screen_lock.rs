//! Translate desktop session-lock notifications to a vault lock.
use tauri::AppHandle;

#[cfg(target_os = "macos")]
pub(crate) fn watch(app: &AppHandle) {
    use objc2::{define_class, rc::Retained, sel, AnyThread, DefinedClass};
    use objc2_foundation::{
        NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior,
        NSObject, NSString,
    };
    use std::cell::RefCell;

    define_class!(
        #[unsafe(super(NSObject))]
        #[ivars = AppHandle]
        struct ScreenLockObserver;

        impl ScreenLockObserver {
            #[unsafe(method(screenDidLock:))]
            fn screen_did_lock(&self, _notification: &NSNotification) {
                crate::storage::lock_on_screen_event(self.ivars());
            }
        }
    );

    thread_local! {
        static OBSERVER: RefCell<Option<Retained<ScreenLockObserver>>> = const { RefCell::new(None) };
    }
    let observer = ScreenLockObserver::alloc().set_ivars(app.clone());
    // SAFETY: NSObject initializes the allocated subclass, whose selector takes an NSNotification.
    let observer: Retained<ScreenLockObserver> = unsafe { objc2::msg_send![super(observer), init] };
    unsafe {
        NSDistributedNotificationCenter::defaultCenter()
            .addObserver_selector_name_object_suspensionBehavior(
                &observer,
                sel!(screenDidLock:),
                Some(&NSString::from_str("com.apple.screenIsLocked")),
                None,
                NSNotificationSuspensionBehavior::DeliverImmediately,
            );
    }
    OBSERVER.with(|slot| slot.replace(Some(observer)));
}

#[cfg(target_os = "windows")]
pub(crate) fn watch(app: &AppHandle) {
    use tauri::Manager;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::RemoteDesktop::{
            WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
            NOTIFY_FOR_THIS_SESSION,
        },
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{WM_NCDESTROY, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK},
        },
    };

    unsafe extern "system" fn notify(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        let app = data as *mut AppHandle;
        // SAFETY: the subclass owns the boxed handle until its window is destroyed.
        unsafe {
            if message == WM_WTSSESSION_CHANGE && wparam == WTS_SESSION_LOCK as WPARAM {
                crate::storage::lock_on_screen_event(&*app);
            } else if message == WM_NCDESTROY {
                WTSUnRegisterSessionNotification(hwnd);
                RemoveWindowSubclass(hwnd, Some(notify), id);
                drop(Box::from_raw(app));
            }
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
    }

    if let Some(hwnd) = app
        .get_webview_window("main")
        .and_then(|window| window.hwnd().ok())
    {
        let hwnd = hwnd.0 as HWND;
        // SAFETY: setup runs on the window thread and the subclass frees the context when removed.
        unsafe {
            if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0 {
                let context = Box::into_raw(Box::new(app.clone()));
                if SetWindowSubclass(hwnd, Some(notify), 1, context as usize) != 0 {
                    return;
                }
                WTSUnRegisterSessionNotification(hwnd);
                drop(Box::from_raw(context));
            }
        }
    }
    log::warn!("Could not subscribe to Windows session lock notifications");
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
pub(crate) fn watch(app: &AppHandle) {
    let desktop = app.clone();
    tauri::async_runtime::spawn(async move {
        if watch_screensaver(&desktop).await.is_err() {
            log::warn!("Could not subscribe to desktop screen lock notifications");
        }
    });
    let session = app.clone();
    tauri::async_runtime::spawn(async move {
        if watch_logind(&session).await.is_err() {
            log::debug!("Could not subscribe to logind session lock notifications");
        }
    });
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
async fn watch_screensaver(app: &AppHandle) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let connection = zbus::Connection::session().await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .member("ActiveChanged")?
        .build();
    let mut events = zbus::MessageStream::for_match_rule(rule, &connection, Some(16)).await?;
    while let Some(message) = events.next().await {
        let message = message?;
        let header = message.header();
        if header.interface().is_some_and(|interface| {
            matches!(
                interface.as_str(),
                "org.freedesktop.ScreenSaver"
                    | "org.gnome.ScreenSaver"
                    | "org.cinnamon.ScreenSaver"
                    | "org.mate.ScreenSaver"
                    | "org.xfce.ScreenSaver",
            )
        }) && message.body().deserialize::<bool>().unwrap_or(false)
        {
            crate::storage::lock_on_screen_event(app);
        }
    }
    Ok(())
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
async fn watch_logind(app: &AppHandle) -> zbus::Result<()> {
    use futures_util::StreamExt;
    let connection = zbus::Connection::system().await?;
    let manager = zbus::Proxy::new(
        &connection,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let path: zbus::zvariant::OwnedObjectPath = match std::env::var("XDG_SESSION_ID") {
        Ok(id) => manager.call("GetSession", &(id,)).await?,
        Err(_) => {
            manager
                .call("GetSessionByPID", &(std::process::id(),))
                .await?
        }
    };
    let session = zbus::Proxy::new(
        &connection,
        "org.freedesktop.login1",
        path,
        "org.freedesktop.login1.Session",
    )
    .await?;
    let mut events = session.receive_signal("Lock").await?;
    while events.next().await.is_some() {
        crate::storage::lock_on_screen_event(app);
    }
    Ok(())
}

#[cfg(not(any(
    all(target_os = "linux", not(target_env = "ohos")),
    target_os = "macos",
    target_os = "windows"
)))]
pub(crate) fn watch(_app: &AppHandle) {}
