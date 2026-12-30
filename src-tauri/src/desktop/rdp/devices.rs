#[cfg(target_env = "ohos")]
use super::ohos_audio::RdpsndBackend;
use super::{AppHandle, ClientConnector, DesktopSize, Error, Result, Target};
use crate::desktop::Display;
use ironrdp::{
    dvc::DrdynvcClient,
    pdu::gcc::{ClientMonitorData, Monitor, MonitorFlags},
    rdpdr::{NoopRdpdrBackend, Rdpdr},
    rdpsnd::client::{Rdpsnd, RdpsndDvcState, DVC_CHANNEL_NAME, LOSSY_DVC_CHANNEL_NAME},
    svc::SvcMessage,
};
#[cfg(desktop)]
use ironrdp_rdpsnd_native::cpal::RdpsndBackend;
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, sync::Mutex, time::Instant};
use tauri::Manager;
use tokio::sync::mpsc;

#[derive(Default)]
pub(crate) struct Folders(Mutex<HashMap<String, (Instant, PathBuf)>>);

impl Folders {
    pub(crate) fn clear(&self) {
        if let Ok(mut grants) = self.0.lock() {
            grants.clear()
        }
    }
}

#[tauri::command]
pub(crate) fn desktop_release_folder(grants: tauri::State<'_, Folders>, token: String) {
    if let Ok(mut grants) = grants.0.lock() {
        grants.remove(&token);
    }
}

#[derive(Serialize)]
pub(crate) struct Grant {
    token: String,
    name: String,
}

const FOLDER: &str = "RDP_FOLDER";
const LAYOUT: &str = "RDP_LAYOUT";

// Only a native picker can authorize a mount. Never use a path supplied by the webview.
#[tauri::command]
pub(crate) async fn desktop_pick_folder(
    app: AppHandle,
) -> std::result::Result<Option<Grant>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = crate::host_transfer::file_dialog(&app).blocking_pick_folder() else {
            return Ok(None);
        };
        #[cfg(desktop)]
        let file = file.into_path().map_err(|_| FOLDER)?;
        let path = dunce::canonicalize(file).map_err(|_| FOLDER)?;
        if !path.is_dir() || dirs::home_dir().as_ref() == Some(&path) {
            return Err(FOLDER.to_string());
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(FOLDER)?
            .to_owned();
        let token = uuid::Uuid::new_v4().to_string();
        let folders = app.state::<Folders>();
        let mut grants = folders.0.lock().map_err(|_| FOLDER)?;
        grants.retain(|_, (time, _)| time.elapsed().as_secs() < 1800);
        grants.insert(token.clone(), (Instant::now(), path));
        Ok(Some(Grant { token, name }))
    })
    .await
    .map_err(|_| FOLDER)?
}

const SHARED_DRIVE: u32 = 1;

// Retire the local backend independently of the server's drive announcement acknowledgement.
mod shared_drive {
    use ironrdp::{
        pdu::PduResult,
        rdpdr::{
            backend::RdpdrBackend,
            pdu::{
                efs::{DeviceControlRequest, ServerDeviceAnnounceResponse, ServerDriveIoRequest},
                esc::{ScardCall, ScardIoCtlCode},
            },
            NoopRdpdrBackend,
        },
        svc::SvcMessage,
    };

    #[derive(Debug)]
    pub(super) struct SharedFolder(pub(super) Box<dyn RdpdrBackend>);
    ironrdp::core::impl_as_any!(SharedFolder);
    impl RdpdrBackend for SharedFolder {
        fn max_filesystem_message_size(&self) -> Option<usize> {
            self.0.max_filesystem_message_size()
        }
        fn reset(&mut self) -> PduResult<()> {
            self.0.reset()
        }
        fn handle_server_device_announce_response(
            &mut self,
            pdu: ServerDeviceAnnounceResponse,
        ) -> PduResult<()> {
            self.0.handle_server_device_announce_response(pdu)
        }
        fn handle_scard_call(
            &mut self,
            req: DeviceControlRequest<ScardIoCtlCode>,
            call: ScardCall,
        ) -> PduResult<Vec<SvcMessage>> {
            self.0.handle_scard_call(req, call)
        }
        fn handle_drive_io_request(
            &mut self,
            req: ServerDriveIoRequest,
        ) -> PduResult<Vec<SvcMessage>> {
            self.0.handle_drive_io_request(req)
        }
        fn remove_drive(&mut self, _: u32) -> PduResult<Vec<SvcMessage>> {
            let mut retired = std::mem::replace(&mut self.0, Box::new(NoopRdpdrBackend));
            retired.reset()?;
            Ok(Vec::new())
        }
    }
}

fn retire_backend(channel: &mut Rdpdr) -> Result<()> {
    use ironrdp::rdpdr::backend::RdpdrBackend;
    channel
        .downcast_backend_mut::<shared_drive::SharedFolder>()
        .ok_or_else(|| Error::other(FOLDER))?
        .remove_drive(SHARED_DRIVE)
        .map_err(|_| Error::other(FOLDER))?;
    Ok(())
}

fn drive(path: PathBuf) -> Result<Rdpdr> {
    if dunce::canonicalize(&path).ok().as_ref() != Some(&path) || !path.is_dir() {
        return Err(Error::other(FOLDER));
    }
    #[cfg(not(windows))]
    let backend = Box::new(ironrdp_rdpdr_native::backend::NixRdpdrBackend::new(
        path.into_os_string()
            .into_string()
            .map_err(|_| Error::other(FOLDER))?,
    ));
    #[cfg(windows)]
    let backend = {
        use ironrdp::rdpdr::backend::RdpdrBackendFactory;
        use ironrdp_rdpdr_native::{RedirectedDrive, WindowsRdpdrBackendFactory};
        let drive = RedirectedDrive::new(SHARED_DRIVE, "Shared", path, false)
            .map_err(|_| Error::other(FOLDER))?;
        WindowsRdpdrBackendFactory::new(drive)
            .build_rdpdr_backend()
            .map_err(|_| Error::other(FOLDER))?
            .into_parts()
            .0
    };
    Ok(Rdpdr::new(
        Box::new(shared_drive::SharedFolder(backend)),
        "AnyTerm".into(),
    )
    .with_drives(Some(vec![(SHARED_DRIVE, "Shared".into())])))
}

pub(super) fn displays(monitors: &[Monitor], size: DesktopSize) -> Result<Vec<Display>> {
    let fail = || Error::other(LAYOUT);
    let left = monitors.iter().map(|m| m.left).min().ok_or_else(fail)?;
    let top = monitors.iter().map(|m| m.top).min().ok_or_else(fail)?;
    let coord =
        |val: i32, base: i32| u16::try_from(i64::from(val) - i64::from(base)).map_err(|_| fail());
    monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let item = Display {
                id: i as u32,
                x: coord(m.left, left)?,
                y: coord(m.top, top)?,
                width: coord(m.right, m.left)?.checked_add(1).ok_or_else(fail)?,
                height: coord(m.bottom, m.top)?.checked_add(1).ok_or_else(fail)?,
            };
            if !item.fits(size.width, size.height) {
                return Err(fail());
            }
            Ok(item)
        })
        .collect()
}

#[cfg(desktop)]
fn monitor_rects(app: &AppHandle) -> Result<Vec<[i32; 4]>> {
    let fail = || Error::other(LAYOUT);
    let screens = app.available_monitors().map_err(|_| fail())?;
    let primary = app
        .primary_monitor()
        .map_err(|_| fail())?
        .ok_or_else(fail)?;
    let origin = primary.position();
    screens
        .into_iter()
        .map(|screen| {
            Ok([
                screen.position().x.checked_sub(origin.x).ok_or_else(fail)?,
                screen.position().y.checked_sub(origin.y).ok_or_else(fail)?,
                screen.size().width.try_into().map_err(|_| fail())?,
                screen.size().height.try_into().map_err(|_| fail())?,
            ])
        })
        .collect()
}

fn layout(screens: Vec<[i32; 4]>) -> Result<(ClientMonitorData, DesktopSize)> {
    let fail = || Error::other(LAYOUT);
    if !(2..=16).contains(&screens.len()) || !screens.iter().any(|[x, y, _, _]| *x == 0 && *y == 0)
    {
        return Err(fail());
    }
    let mut monitors = Vec::new();
    for [left, top, width, height] in screens {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || !(-8192..=8192).contains(&left)
            || !(-8192..=8192).contains(&top)
        {
            return Err(fail());
        }
        let right = left + width - 1;
        let bottom = top + height - 1;
        if monitors.iter().any(|m: &Monitor| {
            left <= m.right && top <= m.bottom && right >= m.left && bottom >= m.top
        }) {
            return Err(fail());
        }
        monitors.push(Monitor {
            left,
            top,
            right,
            bottom,
            flags: if left == 0 && top == 0 {
                MonitorFlags::PRIMARY
            } else {
                MonitorFlags::empty()
            },
        });
    }
    monitors.sort_by_key(|m| m.flags.is_empty());
    let width = monitors.iter().map(|m| m.right).max().unwrap()
        - monitors.iter().map(|m| m.left).min().unwrap()
        + 1;
    let height = monitors.iter().map(|m| m.bottom).max().unwrap()
        - monitors.iter().map(|m| m.top).min().unwrap()
        + 1;
    if width > 8192 || height > 8192 || width * height > 16 * 1024 * 1024 {
        return Err(fail());
    }
    Ok((
        ClientMonitorData { monitors },
        DesktopSize {
            width: width as u16,
            height: height as u16,
        },
    ))
}

pub(super) struct Devices {
    pub app: Option<AppHandle>,
    pub destination: Option<PathBuf>,
    pub mic: mpsc::Receiver<Vec<SvcMessage>>,
    source: mpsc::Sender<Vec<SvcMessage>>,
    pub forwarding: super::microphone::Control,
    folder_active: bool,
    pub requested: Option<(ClientMonitorData, DesktopSize)>,
}

impl Devices {
    pub fn new(app: Option<AppHandle>) -> Self {
        let (source, mic) = mpsc::channel(8);
        Self {
            #[cfg(desktop)]
            destination: app.as_ref().and_then(|_| dirs::download_dir()),
            #[cfg(target_env = "ohos")]
            destination: Some(std::env::temp_dir()),
            app,
            source,
            mic,
            forwarding: Default::default(),
            folder_active: false,
            requested: None,
        }
    }
    pub fn set_mic(&mut self, enabled: bool) {
        self.forwarding.set(enabled);
        if !enabled {
            while self.mic.try_recv().is_ok() {}
        }
    }
    pub fn sending(&self) -> bool {
        self.forwarding.enabled()
    }
    pub async fn configure(
        &mut self,
        target: &Target,
        cfg: &mut ironrdp::connector::Config,
    ) -> Result<()> {
        if target.profile.preferences.span {
            #[cfg(desktop)]
            let screens = monitor_rects(self.app.as_ref().ok_or_else(|| Error::other(LAYOUT))?)?;
            #[cfg(target_env = "ohos")]
            let screens = crate::ohos::displays().await?;
            let (data, size) = layout(screens)?;
            cfg.monitor_layout = Some(data.clone());
            cfg.desktop_size = size;
            self.requested = Some((data, size));
        }
        Ok(())
    }
    pub fn withdraw_folder(
        &mut self,
        stage: &mut ironrdp::session::ActiveStage,
    ) -> Result<Option<Vec<u8>>> {
        if !self.folder_active {
            return Ok(None);
        }
        let channel = stage
            .get_svc_processor_mut::<Rdpdr>()
            .ok_or_else(|| Error::other(FOLDER))?;
        retire_backend(channel)?;
        let messages = channel
            .remove_drive(SHARED_DRIVE)
            .map_err(|_| Error::other(FOLDER))?;
        self.folder_active = false;
        if messages.is_empty() {
            return Ok(None);
        }
        stage
            .process_svc_processor_messages::<Rdpdr>(messages.into())
            .map(Some)
            .map_err(|_| Error::other(FOLDER))
    }
    pub fn attach(
        &mut self,
        mut connector: ClientConnector,
        target: &Target,
    ) -> Result<ClientConnector> {
        let sound = target.profile.preferences.sound;
        if let Some(token) = &target.folder {
            let app = self.app.as_ref().ok_or_else(|| Error::other(FOLDER))?;
            let folders = app.state::<Folders>();
            let grants = folders.0.lock().map_err(|_| Error::other(FOLDER))?;
            let (_, path) = grants
                .get(token)
                .filter(|(time, _)| time.elapsed().as_secs() < 1800)
                .ok_or_else(|| Error::other(FOLDER))?;
            connector = connector.with_static_channel(drive(path.clone())?);
            self.folder_active = true;
        } else if sound || target.microphone {
            connector = connector
                .with_static_channel(Rdpdr::new(Box::new(NoopRdpdrBackend), "AnyTerm".into()));
        }
        let mut dvc = DrdynvcClient::new();
        if sound {
            connector = connector.with_static_channel(Rdpsnd::new(Box::new(RdpsndBackend::new())));
            let playback = RdpsndDvcState::new(Box::new(RdpsndBackend::new()));
            let lossy = playback.clone();
            dvc = dvc
                .with_dynamic_channel_factory(DVC_CHANNEL_NAME, move || playback.channel())
                .with_dynamic_channel_factory(LOSSY_DVC_CHANNEL_NAME, move || {
                    lossy.lossy_channel()
                });
        }
        if target.microphone {
            let source = self.source.clone();
            let forwarding = self.forwarding.clone();
            dvc = dvc.with_dynamic_channel_factory(ironrdp_rdpeai::CHANNEL_NAME, move || {
                let tx = source.clone();
                let forwarding = forwarding.clone();
                ironrdp_rdpeai::client::RdpeaiClient::new(
                    forwarding.handler(),
                    Box::new(move |_, messages| {
                        if forwarding.enabled() {
                            let _ = tx.try_send(messages);
                        }
                        Ok(())
                    }),
                )
            });
        }
        if target.microphone || sound {
            connector = connector.with_static_channel(dvc)
        }
        Ok(connector)
    }
    pub fn consume(&self, token: Option<String>) -> Result<()> {
        if let (Some(app), Some(token)) = (&self.app, token) {
            app.state::<Folders>()
                .0
                .lock()
                .map_err(|_| Error::other(FOLDER))?
                .remove(&token)
                .ok_or_else(|| Error::other(FOLDER))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_external_display_layout_before_requesting_span() {
        let (data, size) = layout(vec![[-1600, 0, 1600, 900], [0, 0, 1920, 1080]]).unwrap();
        assert_eq!((size.width, size.height), (3520, 1080));
        assert!(data.monitors[0].flags.contains(MonitorFlags::PRIMARY));
        for invalid in [
            vec![[0, 0, 1920, 1080]],
            vec![[0, 0, 1920, 1080], [0, 0, 1920, 1080]],
            vec![[1, 0, 1000, 900], [1001, 0, 1000, 900]],
            vec![[0, 0, 1, 1], [i32::MAX, 0, 10, 10]],
        ] {
            assert!(layout(invalid).is_err());
        }
    }

    #[test]
    fn translates_monitors_left_of_primary_and_rejects_out_of_bounds() {
        let size = DesktopSize {
            width: 3200,
            height: 1080,
        };
        let mut monitors = vec![
            Monitor {
                left: 0,
                top: 0,
                right: 1919,
                bottom: 1079,
                flags: MonitorFlags::PRIMARY,
            },
            Monitor {
                left: -1280,
                top: 0,
                right: -1,
                bottom: 719,
                flags: MonitorFlags::empty(),
            },
        ];
        let layout = displays(&monitors, size).unwrap();
        assert_eq!((layout[0].x, layout[0].width), (1280, 1920));
        assert_eq!((layout[1].x, layout[1].width), (0, 1280));
        monitors[0].right = i32::MAX;
        assert!(displays(&monitors, size).is_err());
    }

    #[test]
    fn disabling_microphone_discards_queued_packets() {
        let mut devices = Devices::new(None);
        assert!(!devices.sending());
        devices.set_mic(true);
        devices.source.try_send(vec![]).unwrap();
        devices.set_mic(false);
        assert!(!devices.sending());
        assert!(devices.mic.try_recv().is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn removing_the_shared_drive_discards_the_unix_backend() {
        let dir = tempfile::tempdir().unwrap();
        let mut channel = drive(dunce::canonicalize(dir.path()).unwrap()).unwrap();
        let backend = channel
            .downcast_backend_mut::<shared_drive::SharedFolder>()
            .unwrap();
        assert!(!backend.0.as_any().is::<NoopRdpdrBackend>());
        // RDPDR server announce activates the registered drive on the backend.
        use ironrdp::svc::SvcProcessor;
        let announce = [0x72, 0x44, 0x6e, 0x49, 1, 0, 12, 0, 1, 0, 0, 0];
        channel.process(&announce).unwrap();
        retire_backend(&mut channel).unwrap();
        assert!(channel
            .downcast_backend_mut::<shared_drive::SharedFolder>()
            .unwrap()
            .0
            .as_any()
            .is::<NoopRdpdrBackend>());
        channel.remove_drive(SHARED_DRIVE).unwrap();
        channel.process(&announce).unwrap();
        let backend = channel
            .downcast_backend_mut::<shared_drive::SharedFolder>()
            .unwrap();
        assert!(backend.0.as_any().is::<NoopRdpdrBackend>());
    }

    #[test]
    fn redirection_requires_a_real_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(dir.path()).unwrap();
        assert!(drive(path.clone()).is_ok());
        assert!(drive(path.join("missing")).is_err());
    }
}
