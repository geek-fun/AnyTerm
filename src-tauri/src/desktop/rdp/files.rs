//! Delayed clipboard rendering. Only native selections may supply outbound bytes.
#[cfg(any(desktop, target_env = "ohos"))]
use crate::desktop::{Input, Protocol, Sessions, CLOSED};
#[cfg(desktop)]
use crate::terminal_clipboard::TerminalClipboard;
use crate::terminal_files::safe_name;
use ironrdp::cliprdr::pdu::*;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Error, Read, Result, Seek, SeekFrom, Write},
    path::Path,
};
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Manager;
#[cfg(any(desktop, target_env = "ohos"))]
use tauri::State;

const MAX_ITEMS: usize = 512;
const MAX_TOTAL: u64 = 8 * 1024 * 1024 * 1024;
const MAX_CHUNK: u32 = 4 * 1024 * 1024;
const CHUNK: u32 = 512 * 1024;
const TRANSFER: &str = "RDP_TRANSFER";

pub(crate) enum Offer {
    Files(Upload),
    Image(Vec<u8>),
}

fn invalid() -> Error {
    Error::other(TRANSFER)
}

#[derive(Default)]
pub(crate) struct Upload {
    pub descriptors: Vec<FileDescriptor>,
    sources: Vec<Option<File>>,
    total: u64,
    names: HashSet<String>,
}

fn valid(name: &str) -> bool {
    safe_name(name) && !ironrdp::cliprdr::is_windows_device_name(name)
}

impl Upload {
    pub(super) fn add(&mut self, path: &Path, parent: &str) -> Result<()> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| valid(n))
            .ok_or_else(invalid)?;
        let relative = if parent.is_empty() {
            name.to_owned()
        } else {
            format!("{parent}\\{name}")
        };
        if self.sources.len() >= MAX_ITEMS
            || relative.encode_utf16().count() > 259
            || !self.names.insert(relative.to_lowercase())
        {
            return Err(invalid());
        }
        let meta = path.symlink_metadata()?;
        let mut descriptor = FileDescriptor::new(name);
        if !parent.is_empty() {
            descriptor = descriptor.with_relative_path(parent)
        }
        if meta.is_dir() {
            self.descriptors
                .push(descriptor.with_attributes(ClipboardFileAttributes::DIRECTORY));
            self.sources.push(None);
            for child in path.read_dir()? {
                self.add(&child?.path(), &relative)?
            }
        } else if meta.is_file() {
            let file = File::open(path)?;
            let opened = file.metadata()?;
            if !opened.is_file() || path.symlink_metadata()?.is_symlink() {
                return Err(invalid());
            }
            let len = opened.len();
            self.total = self
                .total
                .checked_add(len)
                .filter(|&v| v <= MAX_TOTAL)
                .ok_or_else(invalid)?;
            self.descriptors.push(
                descriptor
                    .with_attributes(ClipboardFileAttributes::NORMAL)
                    .with_file_size(len),
            );
            self.sources.push(Some(file));
        } else {
            return Err(invalid());
        }
        Ok(())
    }
    pub fn read(&mut self, req: &FileContentsRequest) -> Result<FileContentsResponse<'static>> {
        let index = usize::try_from(req.index).map_err(|_| invalid())?;
        let file = self
            .sources
            .get_mut(index)
            .and_then(Option::as_mut)
            .ok_or_else(invalid)?;
        let size = self.descriptors[index].file_size.ok_or_else(invalid)?;
        if file.metadata()?.len() != size {
            return Err(invalid());
        }
        if req.flags == FileContentsFlags::SIZE {
            return Ok(FileContentsResponse::new_size_response(req.stream_id, size));
        }
        if req.flags != FileContentsFlags::RANGE
            || req.position > size
            || req.requested_size > MAX_CHUNK
            || req.requested_size == 0
        {
            return Err(invalid());
        }
        let mut bytes = vec![0; (size - req.position).min(req.requested_size.into()) as usize];
        file.seek(SeekFrom::Start(req.position))?;
        file.read_exact(&mut bytes)?;
        Ok(FileContentsResponse::new_data_response(
            req.stream_id,
            bytes,
        ))
    }
}

#[cfg(desktop)]
pub(super) fn image(data: arboard::ImageData<'_>) -> Result<Offer> {
    if data.width == 0
        || data.height == 0
        || data.width > 8192
        || data.height > 8192
        || data.width * data.height > 16 * 1024 * 1024
    {
        return Err(invalid());
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, data.width as u32, data.height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(&data.bytes)?;
    ironrdp_cliprdr_format::bitmap::png_to_cf_dib(&png)
        .map(Offer::Image)
        .map_err(|_| invalid())
}

#[cfg(any(target_env = "ohos", test))]
fn selected_image(file: impl Read) -> Result<Offer> {
    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
    let header = decoder.read_header_info().map_err(|_| invalid())?;
    if header.width > 8192
        || header.height > 8192
        || header.width * header.height > 16 * 1024 * 1024
    {
        return Err(invalid());
    }
    ironrdp_cliprdr_format::bitmap::png_to_cf_dib(&bytes)
        .map(Offer::Image)
        .map_err(|_| invalid())
}

#[cfg(any(desktop, target_env = "ohos"))]
fn select(app: &AppHandle, picker: bool) -> std::result::Result<Option<Offer>, String> {
    #[cfg(target_env = "ohos")]
    let paths = {
        if !picker {
            let path = crate::host_transfer::file_dialog(app)
                .add_filter("PNG", &["png"])
                .blocking_pick_file();
            return path
                .map(|path| selected_image(File::open(path)?))
                .transpose()
                .map_err(|_| TRANSFER.into());
        }
        let Some(files) = crate::host_transfer::file_dialog(app).blocking_pick_files() else {
            return Ok(None);
        };
        files
    };
    #[cfg(desktop)]
    let paths = if picker {
        let Some(files) = crate::host_transfer::file_dialog(app).blocking_pick_files() else {
            return Ok(None);
        };
        files
            .into_iter()
            .map(|f| f.into_path().map_err(|_| TRANSFER))
            .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        let clipboard = app.state::<TerminalClipboard>();
        match clipboard.with_clipboard(|c| c.get().file_list()) {
            Ok(paths) if !paths.is_empty() => paths,
            _ => {
                let data = clipboard
                    .with_clipboard(|c| c.get_image())
                    .map_err(|_| "RDP_EMPTY")?;
                return image(data).map(Some).map_err(|_| TRANSFER.into());
            }
        }
    };
    let mut files = Upload::default();
    for path in paths {
        files.add(&path, "").map_err(|_| TRANSFER)?
    }
    Ok(Some(Offer::Files(files)))
}

#[cfg(any(desktop, target_env = "ohos"))]
#[tauri::command]
pub(crate) async fn desktop_offer(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    id: String,
    picker: bool,
) -> std::result::Result<bool, String> {
    let tx = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map
            .get(&id)
            .filter(|s| s.protocol == Protocol::Rdp)
            .ok_or(CLOSED)?;
        if session.is_view_only() {
            return Err("DESKTOP_VIEW_ONLY".into());
        }
        session.tx.clone()
    };
    let Some(offer) = tauri::async_runtime::spawn_blocking(move || select(&app, picker))
        .await
        .map_err(|_| TRANSFER)??
    else {
        return Ok(false);
    };
    let permit = tx.reserve().await.map_err(|_| CLOSED)?;
    let map = sessions.0.lock().map_err(|_| CLOSED)?;
    let session = map
        .get(&id)
        .filter(|s| s.tx.same_channel(&tx))
        .ok_or(CLOSED)?;
    if session.is_view_only() {
        return Err("DESKTOP_VIEW_ONLY".into());
    }
    permit.send(vec![Input::Offer(Box::new(offer))]);
    Ok(true)
}

pub(super) struct Download {
    // Keep the create-new handles and drop them before removing the staging directory.
    items: Vec<(Option<File>, Option<u64>)>,
    root: tempfile::TempDir,
    current: usize,

    position: u64,
    pub received: u64,
    total: u64,
    pending: Option<FileContentsRequest>,
}

impl Download {
    #[cfg(all(mobile, not(target_env = "ohos")))]
    pub fn finish(self, _: Option<&AppHandle>) -> Result<bool> {
        Err(invalid())
    }
    pub fn new(dir: &Path, files: &[FileDescriptor]) -> Result<Self> {
        if files.is_empty() || files.len() > MAX_ITEMS {
            return Err(invalid());
        }
        let root = tempfile::Builder::new()
            .prefix("AnyTerm-")
            .tempdir_in(dir)?;
        let mut items = Vec::new();
        let mut total = 0u64;
        let mut seen = HashSet::new();
        for descriptor in files {
            let mut path = root.path().to_path_buf();
            for name in descriptor
                .relative_path
                .iter()
                .flat_map(|s| s.split('\\'))
                .chain([descriptor.name.as_str()])
            {
                if !valid(name) {
                    return Err(invalid());
                }
                path.push(name);
            }
            if !seen.insert(path.to_string_lossy().to_lowercase()) {
                return Err(invalid());
            }
            let item = if descriptor
                .attributes
                .unwrap_or_else(ClipboardFileAttributes::empty)
                .contains(ClipboardFileAttributes::DIRECTORY)
            {
                fs::create_dir_all(&path)?;
                (None, Some(0))
            } else {
                fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
                let handle = File::create_new(&path)?;
                total = total
                    .checked_add(descriptor.file_size.unwrap_or(0))
                    .filter(|n| *n <= MAX_TOTAL)
                    .ok_or_else(invalid)?;
                (Some(handle), descriptor.file_size)
            };
            items.push(item);
        }
        Ok(Self {
            root,
            items,
            current: 0,

            position: 0,
            received: 0,
            total,
            pending: None,
        })
    }
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }
    pub fn next(&mut self, id: u32) -> Result<Option<FileContentsRequest>> {
        while let Some((handle, size)) = self.items.get_mut(self.current) {
            if *size == Some(self.position) {
                if let Some(file) = handle.take() {
                    file.sync_all()?
                }
                self.current += 1;
                self.position = 0;
                continue;
            }
            let (flags, requested_size) = match size {
                Some(len) => (
                    FileContentsFlags::RANGE,
                    (*len - self.position).min(CHUNK.into()) as u32,
                ),
                None => (FileContentsFlags::SIZE, 8),
            };
            let req = FileContentsRequest {
                stream_id: id,
                index: self.current as i32,
                flags,
                position: self.position,
                requested_size,
                data_id: None,
            };
            self.pending = Some(req.clone());
            return Ok(Some(req));
        }
        Ok(None)
    }
    pub fn accept(&mut self, response: FileContentsResponse<'_>) -> Result<()> {
        if self
            .pending
            .as_ref()
            .is_none_or(|req| req.stream_id != response.stream_id())
        {
            return Ok(());
        }
        let req = self.pending.take().ok_or_else(invalid)?;
        let bytes = response.data();
        if response.is_error() || bytes.is_empty() || bytes.len() > req.requested_size as usize {
            return Err(invalid());
        }
        if req.flags == FileContentsFlags::SIZE {
            let size = u64::from_le_bytes(bytes.try_into().map_err(|_| invalid())?);
            self.total = self
                .total
                .checked_add(size)
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or_else(invalid)?;
            self.items[self.current].1 = Some(size);
        } else {
            self.items[self.current]
                .0
                .as_mut()
                .ok_or_else(invalid)?
                .write_all(bytes)?;
            self.position += bytes.len() as u64;
            self.received += bytes.len() as u64;
        }
        Ok(())
    }
    #[cfg(target_env = "ohos")]
    pub fn export(self, app: AppHandle) -> tokio::sync::oneshot::Receiver<&'static str> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        tauri::async_runtime::spawn_blocking(move || {
            // The peer cannot choose a local path. Prompt for each completed file.
            let mut pending = vec![self.root.path().to_path_buf()];
            while let Some(path) = pending.pop() {
                if tx.is_closed() {
                    return Ok(());
                }
                if path.is_dir() {
                    for entry in path.read_dir()? {
                        pending.push(entry?.path());
                    }
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(invalid)?;
                let Some(dest) = crate::ohos::file_dialog(&app)
                    .set_file_name(name)
                    .blocking_save_file()
                else {
                    let _ = tx.send("idle");
                    return Ok::<_, Error>(());
                };
                if tx.is_closed() {
                    return Ok(());
                }
                crate::mobile_files::export(&app, &dest, File::open(path)?)?;
            }
            let _ = tx.send("saved");
            Ok(())
        });
        rx
    }

    #[cfg(desktop)]
    pub fn finish(self, app: Option<&AppHandle>) -> Result<bool> {
        if self.current != self.items.len() {
            return Err(invalid());
        }
        let paths = self
            .root
            .path()
            .read_dir()?
            .map(|item| item.map(|d| d.path()))
            .collect::<Result<Vec<_>>>()?;
        let _ = self.root.keep();
        let Some(app) = app else { return Ok(false) };
        Ok(app
            .state::<TerminalClipboard>()
            .with_clipboard(|c| c.set().file_list(&paths))
            .is_ok())
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn nested_multichunk_transfer_preserves_bytes_empty_files_and_sibling_directories() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Report");
        let sub = root.join("Q1");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir(root.join("Q2")).unwrap();
        let bytes: Vec<_> = (0..(CHUNK * 2 + 13)).map(|n| (n % 251) as u8).collect();
        fs::write(sub.join("数据.txt"), &bytes).unwrap();
        fs::write(root.join("empty"), []).unwrap();
        let mut upload = Upload::default();
        upload.add(&root, "").unwrap();
        let mut download = Download::new(dir.path(), &upload.descriptors).unwrap();
        let mut id = 1;
        while let Some(req) = download.next(id).unwrap() {
            let res = upload.read(&req).unwrap();
            download.accept(res).unwrap();
            id += 1;
        }
        assert_eq!(id, 4);
        let destination = download.root.path().join("Report");
        download.finish(None).unwrap();
        assert_eq!(fs::read(destination.join("Q1/数据.txt")).unwrap(), bytes);
        assert!(destination.join("Q2").is_dir());
        assert_eq!(fs::metadata(destination.join("empty")).unwrap().len(), 0);
    }

    #[test]
    fn rejects_ambiguous_paths_and_oversize_lists_before_receiving_bytes() {
        let dir = tempfile::tempdir().unwrap();
        for name in [".", "..", "CON.txt", "file:stream", "a/b", "a\\b", "name."] {
            assert!(Download::new(dir.path(), &[FileDescriptor::new(name)]).is_err())
        }
        for parent in ["..", "C:\\Windows", "\\", "a\\..", "bad/name"] {
            assert!(Download::new(
                dir.path(),
                &[FileDescriptor::new("x").with_relative_path(parent)]
            )
            .is_err())
        }
        let file = FileDescriptor::new("data");
        assert!(Download::new(dir.path(), &[file.clone(), FileDescriptor::new("DATA")]).is_err());
        assert!(Download::new(dir.path(), &[file.with_file_size(MAX_TOTAL + 1)]).is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn unknown_sizes_stale_responses_cancellation_and_oversized_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let mut download = Download::new(dir.path(), &[FileDescriptor::new("one")]).unwrap();
        assert_eq!(
            download.next(1).unwrap().unwrap().flags,
            FileContentsFlags::SIZE
        );
        download
            .accept(FileContentsResponse::new_size_response(1, 8))
            .unwrap();
        assert_eq!(download.next(2).unwrap().unwrap().requested_size, 8);
        download
            .accept(FileContentsResponse::new_data_response(1, vec![4; 8]))
            .unwrap();
        assert!(download.waiting());
        assert!(download
            .accept(FileContentsResponse::new_data_response(2, vec![0; 9]))
            .is_err());
        drop(download);
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn only_selected_files_answer_bounded_requests() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one");
        fs::write(&path, b"one").unwrap();
        let mut upload = Upload::default();
        upload.add(&path, "").unwrap();
        let mut req = FileContentsRequest {
            flags: FileContentsFlags::RANGE,
            index: 0,
            stream_id: 1,
            position: 0,
            requested_size: MAX_CHUNK + 1,
            data_id: None,
        };
        assert!(upload.read(&req).is_err());
        req.requested_size = 3;
        req.index = 1;
        assert!(upload.read(&req).is_err());
        req.index = 0;
        req.position = u64::MAX;
        assert!(upload.read(&req).is_err());
        req.position = 0;
        fs::write(&path, b"changed").unwrap();
        assert!(upload.read(&req).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(upload.add(&link, "").is_err());
        }
    }

    #[test]
    fn selected_png_is_bounded_and_offered_as_a_bitmap() {
        assert!(selected_image(&b"invalid"[..]).is_err());
        for (width, height, valid) in [(1, 1, true), (8193, 1, false)] {
            let mut png = Vec::new();
            let mut encoder = png::Encoder::new(&mut png, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![255; width as usize * 4])
                .unwrap();
            let result = selected_image(&png[..]);
            if valid {
                let Offer::Image(dib) = result.unwrap() else {
                    panic!()
                };
                assert!(ironrdp_cliprdr_format::bitmap::validate_dib(&dib).is_ok());
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn image_is_a_windows_dib() {
        let Offer::Image(bytes) = image(arboard::ImageData {
            width: 2,
            height: 1,
            bytes: vec![255, 0, 0, 255, 0, 0, 255, 255].into(),
        })
        .unwrap() else {
            panic!()
        };
        assert_eq!(&bytes[..4], &40u32.to_le_bytes());
        assert_eq!(&bytes[40..43], &[0, 0, 255]);
        assert!(ironrdp_cliprdr_format::bitmap::validate_dib(&bytes).is_ok());
    }
}
