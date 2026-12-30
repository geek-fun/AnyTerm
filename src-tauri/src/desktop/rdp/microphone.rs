//! Keep the negotiated audio channel while releasing the OS input device on mute.
#[cfg(target_env = "ohos")]
use super::ohos_audio::RdpeaiCaptureBackend;
use ironrdp::rdpsnd::pdu::AudioFormat;
use ironrdp_rdpeai::client::{AudioPacketSink, RdpeaiCaptureHandler};
#[cfg(desktop)]
use ironrdp_rdpsnd_native::RdpeaiCaptureBackend;
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    Arc, Mutex, Weak,
};

const IDLE: u8 = 0;
const LIVE: u8 = 1;
const UNAVAILABLE: u8 = 2;

#[derive(Default, Clone)]
pub(super) struct Control {
    enabled: Arc<AtomicBool>,
    status: Arc<AtomicU8>,
    current: Arc<Mutex<Weak<Mutex<Source>>>>,
}
impl Control {
    pub fn set(&self, enabled: bool) {
        if self.enabled.swap(enabled, Ordering::AcqRel) == enabled {
            return;
        }
        let source = self.current.lock().ok().and_then(|c| c.upgrade());
        if let Some(source) = source {
            if let Ok(mut source) = source.lock() {
                source.apply(self);
            }
        }
    }
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }
    pub fn status(&self) -> u8 {
        self.status.load(Ordering::Acquire)
    }
    pub fn handler(&self) -> Box<dyn RdpeaiCaptureHandler> {
        Box::new(Handler {
            control: self.clone(),
            formats: RdpeaiCaptureBackend::new(),
            source: Default::default(),
        })
    }
}

struct Request {
    capture: AudioFormat,
    encode: AudioFormat,
    packet_size: usize,
    sink: Arc<Mutex<AudioPacketSink>>,
}
#[derive(Default)]
struct Source {
    request: Option<Request>,
    device: Option<RdpeaiCaptureBackend>,
}

impl Source {
    fn apply(&mut self, control: &Control) -> i32 {
        if let Some(mut device) = self.device.take() {
            device.close()
        }
        control.status.store(IDLE, Ordering::Release);
        let Some(request) = self.request.as_ref().filter(|_| control.enabled()) else {
            return 0;
        };
        let mut device = RdpeaiCaptureBackend::new();
        let sink = request.sink.clone();
        let result = device.open(
            &request.capture,
            &request.encode,
            request.packet_size,
            Box::new(move |packet| {
                if let Ok(mut sink) = sink.lock() {
                    sink(packet)
                }
            }),
        );
        if result == 0 {
            self.device = Some(device);
            control.status.store(LIVE, Ordering::Release);
        } else {
            control.status.store(UNAVAILABLE, Ordering::Release)
        }
        result
    }
}

struct Handler {
    control: Control,
    formats: RdpeaiCaptureBackend,
    source: Arc<Mutex<Source>>,
}
impl RdpeaiCaptureHandler for Handler {
    fn supported_formats(&self) -> &[AudioFormat] {
        self.formats.supported_formats()
    }
    fn choose_formats(&self, formats: &[AudioFormat]) -> Vec<AudioFormat> {
        self.formats.choose_formats(formats)
    }
    fn open(
        &mut self,
        capture: &AudioFormat,
        encode: &AudioFormat,
        packet_size: usize,
        sink: AudioPacketSink,
    ) -> i32 {
        let Ok(mut current) = self.control.current.lock() else {
            return -1;
        };
        if let Some(other) = current.upgrade() {
            if !Arc::ptr_eq(&other, &self.source) {
                return -1;
            }
        }
        *current = Arc::downgrade(&self.source);
        let Ok(mut source) = self.source.lock() else {
            return -1;
        };
        source.request = Some(Request {
            capture: capture.clone(),
            encode: encode.clone(),
            packet_size,
            sink: Arc::new(Mutex::new(sink)),
        });
        source.apply(&self.control)
    }
    fn set_format(&mut self, encode: &AudioFormat, packet_size: usize) -> bool {
        let Ok(mut source) = self.source.lock() else {
            return false;
        };
        let Some(request) = source.request.as_mut() else {
            return false;
        };
        request.encode = encode.clone();
        request.packet_size = packet_size;
        source
            .device
            .as_mut()
            .is_none_or(|device| device.set_format(encode, packet_size))
    }
    fn close(&mut self) {
        if let Ok(mut source) = self.source.lock() {
            if source.request.take().is_some() {
                source.apply(&self.control);
            }
        }
    }
}
impl Drop for Handler {
    fn drop(&mut self) {
        self.close()
    }
}
