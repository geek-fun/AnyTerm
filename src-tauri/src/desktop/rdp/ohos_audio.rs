//! PCM streams for RDPSND and AUDIN. The OS callbacks may outlive a stop request,
//! so pass a revocable ID across the ABI instead of borrowing the Rust handler.
use ironrdp::rdpsnd::{
    client::RdpsndClientHandler,
    pdu::{AudioFormat, AudioFormatFlags, PitchPdu, VolumePdu, WaveFormat},
};
use ironrdp_rdpeai::client::{AudioPacketSink, RdpeaiCaptureHandler};
use std::{
    borrow::Cow,
    collections::{HashMap, VecDeque},
    ffi::c_void,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, LazyLock, Mutex,
    },
};

extern "C" {
    fn anyterm_start_audio(id: usize, input: i32, rate: i32, channels: i32) -> *mut c_void;
    fn anyterm_stop_audio(stream: *mut c_void, input: i32);
}

static NEXT: AtomicUsize = AtomicUsize::new(1);
type Buffer = Arc<Mutex<VecDeque<u8>>>;
static STREAMS: LazyLock<Mutex<HashMap<usize, Buffer>>> = LazyLock::new(Default::default);
const LIMIT: usize = 192_000;

#[derive(Debug)]
struct Stream {
    id: usize,
    input: bool,
    handle: usize,
    buffer: Buffer,
    format: AudioFormat,
}

impl Stream {
    fn start(format: &AudioFormat, input: bool) -> Option<Self> {
        if !supported().contains(format) {
            return None;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let buffer = Arc::new(Mutex::new(VecDeque::with_capacity(LIMIT)));
        STREAMS.lock().ok()?.insert(id, buffer.clone());
        // SAFETY: The callback context is only used as an integer lookup key.
        let handle = unsafe {
            anyterm_start_audio(
                id,
                input.into(),
                format.n_samples_per_sec as i32,
                format.n_channels.into(),
            )
        };
        if handle.is_null() {
            STREAMS.lock().ok()?.remove(&id);
            return None;
        }
        Some(Self {
            id,
            input,
            handle: handle as usize,
            buffer,
            format: format.clone(),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Ok(mut streams) = STREAMS.lock() {
            streams.remove(&self.id);
        }
        // SAFETY: Each successfully started stream owns its handle until this call.
        unsafe { anyterm_stop_audio(self.handle as *mut c_void, self.input.into()) }
    }
}

fn buffer(id: usize) -> Option<Buffer> {
    STREAMS.try_lock().ok()?.get(&id).cloned()
}

fn append(buffer: &Buffer, data: &[u8]) {
    if let Ok(mut queue) = buffer.try_lock() {
        if queue.len() + data.len() <= LIMIT {
            queue.extend(data);
        }
    }
}

#[no_mangle]
unsafe extern "C" fn anyterm_render(id: usize, data: *mut u8, length: i32) {
    if data.is_null() || length <= 0 {
        return;
    }
    // SAFETY: OHAudio supplies the writable callback buffer for this call only.
    let output = unsafe { std::slice::from_raw_parts_mut(data, length as usize) };
    output.fill(0);
    if let Some(queue) = buffer(id) {
        if let Ok(mut queue) = queue.try_lock() {
            let count = output.len().min(queue.len());
            for (dest, byte) in output.iter_mut().zip(queue.drain(..count)) {
                *dest = byte;
            }
        }
    }
}

#[no_mangle]
unsafe extern "C" fn anyterm_capture(id: usize, data: *const u8, length: i32) {
    if data.is_null() || length <= 0 || !crate::ohos::foreground() {
        return;
    }
    if let Some(queue) = buffer(id) {
        // SAFETY: The bytes are copied before returning the borrowed buffer to OHAudio.
        append(&queue, unsafe {
            std::slice::from_raw_parts(data, length as usize)
        });
    }
}

fn supported() -> &'static [AudioFormat] {
    static PCM: LazyLock<Vec<AudioFormat>> = LazyLock::new(|| {
        [48000, 44100, 24000, 16000, 8000]
            .into_iter()
            .flat_map(|rate| {
                [2u16, 1].map(|channels| AudioFormat {
                    format: WaveFormat::PCM,
                    n_channels: channels,
                    n_samples_per_sec: rate,
                    n_avg_bytes_per_sec: rate * u32::from(channels) * 2,
                    n_block_align: channels * 2,
                    bits_per_sample: 16,
                    data: None,
                })
            })
            .collect()
    });
    &PCM
}

fn offered(formats: &[AudioFormat]) -> Vec<AudioFormat> {
    supported()
        .iter()
        .filter(|f| formats.contains(f))
        .cloned()
        .collect()
}

#[derive(Default, Debug)]
pub(super) struct RdpsndBackend(Option<Stream>);
impl RdpsndBackend {
    pub fn new() -> Self {
        Self::default()
    }
}
impl RdpsndClientHandler for RdpsndBackend {
    fn get_flags(&self) -> AudioFormatFlags {
        AudioFormatFlags::ALIVE
    }
    fn get_formats(&self) -> &[AudioFormat] {
        supported()
    }
    fn choose_formats(&self, server: &[AudioFormat]) -> Vec<AudioFormat> {
        offered(server)
    }
    fn wave(&mut self, format: &AudioFormat, _: u32, data: Cow<'_, [u8]>) {
        if self.0.as_ref().is_none_or(|s| &s.format != format) {
            self.0 = Stream::start(format, false);
        }
        if let Some(stream) = &self.0 {
            append(&stream.buffer, &data);
        }
    }
    fn set_volume(&mut self, _: VolumePdu) {}
    fn set_pitch(&mut self, _: PitchPdu) {}
    fn close(&mut self) {
        self.0 = None;
    }
}

#[derive(Default)]
pub(super) struct RdpeaiCaptureBackend {
    stream: Option<Stream>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl RdpeaiCaptureBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl RdpeaiCaptureHandler for RdpeaiCaptureBackend {
    fn supported_formats(&self) -> &[AudioFormat] {
        supported()
    }
    fn choose_formats(&self, server: &[AudioFormat]) -> Vec<AudioFormat> {
        offered(server)
    }
    fn open(
        &mut self,
        _: &AudioFormat,
        encode: &AudioFormat,
        size: usize,
        mut sink: AudioPacketSink,
    ) -> i32 {
        self.close();
        if !(1..=LIMIT).contains(&size) || !crate::ohos::foreground() {
            return -1;
        }
        let Some(stream) = Stream::start(encode, true) else {
            return -1;
        };
        let id = stream.id;
        // Packet assembly and network delivery must never block the audio callback.
        let worker = std::thread::Builder::new()
            .name("rdp-audio".into())
            .spawn(move || loop {
                let queue = STREAMS
                    .lock()
                    .ok()
                    .and_then(|streams| streams.get(&id).cloned());
                let Some(queue) = queue else {
                    break;
                };
                let data = queue.lock().ok().and_then(|mut q| {
                    (q.len() >= size).then(|| q.drain(..size).collect::<Vec<_>>())
                });
                if let Some(data) = data {
                    if crate::ohos::foreground() {
                        sink(data);
                    }
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            });
        let Ok(worker) = worker else {
            return -1;
        };
        self.stream = Some(stream);
        self.worker = Some(worker);
        0
    }
    fn set_format(&mut self, format: &AudioFormat, _: usize) -> bool {
        self.stream
            .as_ref()
            .is_some_and(|stream| &stream.format == format)
    }
    fn close(&mut self) {
        self.stream = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
