//! Text sync and explicit, revocable image and file clipboard actions.
use super::files::{Download, Offer};
use std::time::{Duration, Instant};
use tauri::AppHandle;
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Status {
    files: bool,
    receive: bool,
    state: &'static str,
    bytes: u64,
}
#[derive(Clone, Copy, PartialEq)]
enum Pending {
    Text,
    Files,
    Stale,
}

use super::{protocol_error, CliprdrClient, Input};
use crate::desktop::MAX_TEXT;
use ironrdp::{
    cliprdr::{backend::CliprdrBackend, pdu::*},
    session::ActiveStage,
};
use std::io::Result;
use zeroize::Zeroizing;

const UNICODE: ClipboardFormatId = ClipboardFormatId::CF_UNICODETEXT;

#[derive(Default)]
pub(super) struct Clipboard {
    destination: Option<std::path::PathBuf>,
    active: bool,
    files: bool,
    file_format: Option<ClipboardFormatId>,
    offer: Option<Box<Offer>>,
    status: Option<Status>,
    download: Option<Download>,
    #[cfg(target_env = "ohos")]
    export: Option<tokio::sync::oneshot::Receiver<&'static str>>,
    next_stream: u32,
    receive: bool,
    activity: Option<Instant>,
    file_reply: Option<FileContentsResponse<'static>>,
    image_reply: bool,
    enabled: bool,
    ready: bool,
    availability: Option<bool>,
    pending: std::collections::VecDeque<Pending>,
    announce: bool,
    fetch: bool,
    reply: Option<bool>,
    local: Option<Zeroizing<String>>,
    remote: Option<String>,
}

impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clipboard")
    }
}
ironrdp::core::impl_as_any!(Clipboard);

impl CliprdrBackend for Clipboard {
    fn max_message_size(&self) -> Option<usize> {
        Some(MAX_TEXT * 2 + 16)
    }
    fn temporary_directory(&self) -> &str {
        ""
    }
    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        if cfg!(all(mobile, not(target_env = "ohos"))) {
            return ClipboardGeneralCapabilityFlags::empty();
        }
        ClipboardGeneralCapabilityFlags::STREAM_FILECLIP_ENABLED
            | ClipboardGeneralCapabilityFlags::FILECLIP_NO_FILE_PATHS
            | ClipboardGeneralCapabilityFlags::HUGE_FILE_SUPPORT_ENABLED
    }
    fn on_ready(&mut self) {
        self.ready = true;
        self.availability = Some(true);
    }
    fn on_format_list_response(&mut self, ok: bool) {
        if !ok {
            self.stop("failed");
            self.sharing(false);
            self.ready = false;
            self.availability = Some(false);
            self.announce = false;
        }
    }
    fn on_request_format_list(&mut self) {
        self.announce = true;
    }
    fn on_process_negotiated_capabilities(&mut self, flags: ClipboardGeneralCapabilityFlags) {
        self.files = cfg!(desktop)
            && flags.contains(ClipboardGeneralCapabilityFlags::STREAM_FILECLIP_ENABLED);
        self.report("idle", 0);
    }
    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        self.local = None;
        self.invalidate_pending();
        let changed = self.file_format.is_some() || self.activity.is_some();
        self.file_format = formats
            .iter()
            .find(|f| f.name() == Some(&ClipboardFormatName::FILE_LIST))
            .map(|f| f.id())
            .filter(|_| self.files);
        if changed || self.file_format.is_some() {
            self.stop(if self.download.is_some() {
                "failed"
            } else {
                "idle"
            })
        }
        self.fetch =
            self.enabled && self.file_format.is_none() && formats.iter().any(|f| f.id() == UNICODE);
    }
    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        self.image_reply = request.format == ClipboardFormatId::CF_DIB;
        self.reply = Some(self.enabled && request.format == UNICODE);
    }
    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        let pending = self.pending.pop_front();
        if pending == Some(Pending::Files) {
            self.stop("failed");
            return;
        }
        if pending == Some(Pending::Text)
            && self.enabled
            && !response.is_error()
            && response.data().len() <= MAX_TEXT * 2 + 2
        {
            self.remote = response
                .to_unicode_string()
                .ok()
                .filter(|s| s.len() <= MAX_TEXT);
        }
    }
    fn on_remote_file_list(&mut self, files: &[FileDescriptor], _: Option<u32>) {
        if self.pending.pop_front() != Some(Pending::Files) {
            return;
        }
        match self
            .destination
            .as_ref()
            .and_then(|dir| Download::new(dir, files).ok())
        {
            Some(download) => {
                self.download = Some(download);
                self.activity = Some(Instant::now());
            }
            None => self.stop("failed"),
        }
    }
    fn on_file_contents_request(&mut self, req: FileContentsRequest) {
        let response = match self.offer.as_deref_mut() {
            Some(Offer::Files(upload)) => upload.read(&req).ok(),
            _ => None,
        };
        if let Some(reply) = response {
            self.activity = Some(Instant::now());
            self.file_reply = Some(reply)
        } else {
            self.file_reply = Some(FileContentsResponse::new_error(req.stream_id));
            if self.offer.is_some() {
                self.stop("failed");
                self.announce = true
            }
        }
    }
    fn on_file_contents_response(&mut self, response: FileContentsResponse<'_>) {
        let Some(download) = self.download.as_mut() else {
            return;
        };
        if download.accept(response).is_err() {
            self.stop("failed")
        } else if !download.waiting() {
            let bytes = download.received;
            self.activity = Some(Instant::now());
            self.report("receiving", bytes);
        }
    }
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}
}

impl Clipboard {
    pub fn new(destination: Option<std::path::PathBuf>) -> Self {
        Self {
            destination,
            ..Default::default()
        }
    }

    fn report(&mut self, state: &'static str, bytes: u64) {
        self.status = Some(Status {
            files: self.files,
            receive: self.file_format.is_some(),
            state,
            bytes,
        })
    }
    fn stop(&mut self, state: &'static str) {
        self.receive = false;
        self.download = None;
        #[cfg(target_env = "ohos")]
        {
            self.export = None;
        }
        self.activity = None;
        self.offer = None;
        for pending in &mut self.pending {
            if *pending == Pending::Files {
                *pending = Pending::Stale
            }
        }
        self.report(state, 0)
    }
    fn invalidate_pending(&mut self) {
        // Replies arrive in request order, even after tab changes or a newer copy.
        for current in &mut self.pending {
            if *current == Pending::Text {
                *current = Pending::Stale
            }
        }
    }

    fn revoke(&mut self) {
        self.sharing(false);
        self.announce |= self.offer.is_some();
        self.file_reply = None;
        if self.activity.is_some()
            || self.download.is_some()
            || self.offer.is_some()
            || self.receive
        {
            self.stop("idle");
        }
    }

    fn sharing(&mut self, enabled: bool) {
        self.enabled = self.ready && enabled;
        if !self.enabled {
            self.invalidate_pending();
            self.announce |= self.ready && self.local.is_some();
            self.local = None;
            self.remote = None;
            self.fetch = false;
        }
    }
}

pub(super) fn revoke(stage: &mut ActiveStage) {
    if let Some(text) = stage
        .get_svc_processor_mut::<CliprdrClient>()
        .and_then(|c| c.downcast_backend_mut::<Clipboard>())
    {
        text.revoke();
    }
}

pub(super) fn update(stage: &mut ActiveStage, event: Input) {
    let Some(text) = stage
        .get_svc_processor_mut::<CliprdrClient>()
        .and_then(|c| c.downcast_backend_mut::<Clipboard>())
    else {
        return;
    };
    match event {
        Input::Active { enabled } => text.active = enabled,
        Input::Sharing { enabled } => text.sharing(enabled),
        Input::Offer(offer) => {
            if !text.ready || (!text.files && matches!(*offer, Offer::Files(_))) {
                text.stop("unsupported");
                return;
            }
            text.stop("idle");
            text.sharing(false);
            text.file_format = None;
            text.offer = Some(offer);
            text.activity = Some(Instant::now());
            text.announce = true;
            text.report("offered", 0);
        }
        Input::ReceiveFiles
            if text.ready && text.file_format.is_some() && text.activity.is_none() =>
        {
            text.sharing(false);
            text.announce = false;
            text.receive = true;
            text.activity = Some(Instant::now());
            text.report("receiving", 0);
        }
        Input::CancelTransfer => {
            text.announce |= text.offer.is_some();
            text.stop("idle");
        }
        Input::Clipboard { text: value } if text.enabled && text.activity.is_none() => {
            text.invalidate_pending();
            if text.file_format.take().is_some() {
                text.report("idle", 0)
            }
            text.local = Some(Zeroizing::new(value));
            text.announce = true;
        }
        _ => {}
    }
}

#[derive(Default)]
pub(super) struct Updates {
    pub status: Option<Status>,
    pub frames: Vec<Vec<u8>>,
    pub remote: Option<String>,
    pub availability: Option<bool>,
}

pub(super) fn drain(stage: &mut ActiveStage, app: Option<&AppHandle>) -> Result<Updates> {
    let Some(channel) = stage.get_svc_processor_mut::<CliprdrClient>() else {
        return Ok(Updates::default());
    };
    let text = channel
        .downcast_backend_mut::<Clipboard>()
        .ok_or_else(protocol_error)?;
    #[cfg(target_env = "ohos")]
    if let Some(export) = text.export.as_mut() {
        match export.try_recv() {
            Ok(state) => text.stop(state),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                text.activity = Some(Instant::now())
            }
            Err(_) => text.stop("failed"),
        }
    }
    if text.activity.is_some_and(|t| {
        t.elapsed() > Duration::from_secs(if text.offer.is_some() { 300 } else { 60 })
    }) {
        text.announce |= text.offer.is_some();
        text.stop("expired");
    }
    let remote = text.remote.take();
    let availability = text.availability.take();
    let announce = std::mem::take(&mut text.announce);
    let fetch = std::mem::take(&mut text.fetch);
    if fetch {
        text.pending.push_back(Pending::Text);
    }
    let receive = std::mem::take(&mut text.receive)
        .then_some(text.file_format)
        .flatten();
    if receive.is_some() {
        text.pending.push_back(Pending::Files)
    }
    let file_reply = text.file_reply.take();
    let mut request = None;
    if let Some(download) = text.download.as_mut().filter(|v| !v.waiting()) {
        text.next_stream = text.next_stream.wrapping_add(1);
        match download.next(text.next_stream) {
            Ok(Some(req)) => request = Some(req),
            #[cfg(target_env = "ohos")]
            Ok(None) => match (text.download.take(), app.filter(|_| text.active)) {
                (Some(download), Some(app)) => text.export = Some(download.export(app.clone())),
                _ => text.stop("failed"),
            },
            #[cfg(not(target_env = "ohos"))]
            Ok(None) => {
                let completed = text
                    .download
                    .take()
                    .and_then(|d| d.finish(app.filter(|_| text.active)).ok());
                text.stop(match completed {
                    Some(true) => "received",
                    Some(false) => "saved",
                    None => "failed",
                })
            }
            Err(_) => text.stop("failed"),
        }
    }
    let mut status = text.status.take();
    let descriptors = match text.offer.as_deref() {
        Some(Offer::Files(files)) if announce => Some(files.descriptors.clone()),
        _ => None,
    };
    let formats = if text.local.is_some() {
        vec![ClipboardFormat::new(UNICODE)]
    } else if matches!(text.offer.as_deref(), Some(Offer::Image(_))) {
        vec![ClipboardFormat::new(ClipboardFormatId::CF_DIB)]
    } else {
        vec![]
    };
    let reply = text.reply.take().map(|allowed| match &text.local {
        Some(value) if allowed => FormatDataResponse::new_unicode_string(value),
        _ if text.image_reply => match text.offer.as_deref() {
            Some(Offer::Image(data)) => FormatDataResponse::new_data(data.clone()),
            _ => FormatDataResponse::new_error(),
        },
        _ => FormatDataResponse::new_error(),
    });
    let mut messages = Vec::new();
    if announce {
        let msg = if let Some(files) = descriptors {
            channel.initiate_file_copy(files)
        } else {
            channel.initiate_copy(&formats)
        };
        messages.push(msg.map_err(|_| protocol_error())?)
    }
    if let Some(id) = receive {
        messages.push(channel.initiate_paste(id).map_err(|_| protocol_error())?)
    }
    if let Some(reply) = file_reply {
        messages.push(
            channel
                .submit_file_contents(reply)
                .map_err(|_| protocol_error())?,
        )
    }
    if let Some(req) = request {
        match channel.request_file_contents(req) {
            Ok(msg) => messages.push(msg),
            Err(_) => {
                let text = channel
                    .downcast_backend_mut::<Clipboard>()
                    .ok_or_else(protocol_error)?;
                text.stop("failed");
                status = text.status.take();
            }
        }
    }
    if fetch {
        messages.push(
            channel
                .initiate_paste(UNICODE)
                .map_err(|_| protocol_error())?,
        );
    }
    if let Some(reply) = reply {
        messages.push(
            channel
                .submit_format_data(reply)
                .map_err(|_| protocol_error())?,
        );
    }
    let frames = messages
        .into_iter()
        .map(|msg| {
            stage
                .process_svc_processor_messages(msg)
                .map_err(|_| protocol_error())
        })
        .collect::<Result<_>>()?;
    Ok(Updates {
        status,
        frames,
        remote,
        availability,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoking_in_flight_offers_preserves_empty_format_list() {
        let mut c = Clipboard::default();
        c.on_ready();
        c.sharing(true);
        c.local = Some(Zeroizing::new("private".into()));
        c.activity = Some(Instant::now());
        c.pending.push_back(Pending::Files);
        c.revoke();
        c.revoke();
        assert!(c.announce && !c.enabled && c.local.is_none() && c.activity.is_none());
        assert!(c.pending.front() == Some(&Pending::Stale));
    }

    #[test]
    fn only_current_unicode_text_crosses_an_enabled_channel() {
        let mut backend = Clipboard::default();
        backend.sharing(true);
        assert!(!backend.enabled);
        backend.on_ready();
        backend.sharing(true);
        backend.on_remote_copy(&[ClipboardFormat::new(ClipboardFormatId::CF_TEXT)]);
        assert!(!backend.fetch);
        backend.on_remote_copy(&[ClipboardFormat::new(UNICODE)]);
        assert!(backend.fetch);
        backend.pending.push_back(Pending::Text);
        backend.sharing(false);
        backend.sharing(true);
        backend.on_format_data_response(FormatDataResponse::new_unicode_string("previous"));
        assert!(backend.remote.is_none());
        backend.pending.push_back(Pending::Text);
        backend.on_format_data_response(FormatDataResponse::new_unicode_string("Aé中文"));
        assert_eq!(backend.remote.as_deref(), Some("Aé中文"));
        backend.local = Some(Zeroizing::new("private".into()));
        backend.on_format_list_response(false);
        backend.on_format_data_request(FormatDataRequest { format: UNICODE });
        assert_eq!(backend.reply, Some(false));
        assert!(backend.local.is_none() && backend.remote.is_none());
        assert_eq!(backend.availability, Some(false));
    }
}
