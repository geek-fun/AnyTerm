use super::{protocol_error, DecodedImage, Duration, Notify, Result};
use ironrdp::pdu::geometry::{InclusiveRectangle as Rect, Rectangle};
use tokio::time::{sleep_until, Instant};

const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const MAX_REGIONS: usize = 64;

fn area(rect: &Rect) -> usize {
    usize::from(rect.width()) * usize::from(rect.height())
}

// IronRDP has already composited every change into DecodedImage. A graphics
// update can be just a few scanlines, not a display frame. Remember only which
// pixels to sample when the webview has room for another presentation.
#[derive(Default)]
pub(super) struct Presentation {
    regions: Vec<Rect>,
    deadline: Option<Instant>,
    in_flight: bool,
}

impl Presentation {
    pub fn damage(&mut self, pixels: &DecodedImage, mut rect: Rect) -> Result<()> {
        if rect.right >= pixels.width()
            || rect.bottom >= pixels.height()
            || rect.right < rect.left
            || rect.bottom < rect.top
        {
            return Err(protocol_error());
        }
        self.deadline
            .get_or_insert_with(|| Instant::now() + FRAME_INTERVAL);
        // Collapse adjacent strips and overwrites, without turning two distant
        // cursor changes into a full-screen copy.
        self.regions.retain(|old| {
            let union = rect.union(old);
            if area(&union) > area(old) + area(&rect) {
                return true;
            }
            rect = union;
            false
        });
        self.regions.push(rect);
        if self.regions.len() > MAX_REGIONS {
            self.collapse();
        }
        Ok(())
    }

    fn collapse(&mut self) {
        let bounds = Rect::union_all(&self.regions);
        self.regions.clear();
        self.regions.push(bounds);
    }

    pub fn refresh(&mut self, pixels: &DecodedImage) -> Result<()> {
        self.damage(
            pixels,
            Rect {
                left: 0,
                top: 0,
                right: pixels.width() - 1,
                bottom: pixels.height() - 1,
            },
        )
    }

    // Graphics and control messages share a single primary-view acknowledgement.
    pub async fn drain(&mut self, ack: &Notify) -> Result<()> {
        if self.in_flight {
            super::super::await_consumer(ack).await?;
            self.in_flight = false;
        }
        Ok(())
    }

    pub async fn ready(&mut self, ack: &Notify) -> Result<()> {
        let Some(deadline) = self.deadline else {
            return std::future::pending().await;
        };
        sleep_until(deadline).await;
        self.drain(ack).await
    }

    pub fn take(&mut self, pixels: &DecodedImage) -> Vec<u8> {
        self.deadline = None;
        self.in_flight = true;
        let mut count = self.regions.iter().map(area).sum::<usize>();
        if count > usize::from(pixels.width()) * usize::from(pixels.height()) {
            self.collapse();
            count = area(&self.regions[0]);
        }
        let mut frame = Vec::with_capacity(1 + 9 * self.regions.len() + count * 4);
        frame.push(0);
        for rect in self.regions.drain(..) {
            frame.push(0);
            for value in [rect.left, rect.top, rect.width(), rect.height()] {
                frame.extend(value.to_be_bytes());
            }
            let len = usize::from(rect.width()) * 4;
            for row in rect.top..=rect.bottom {
                let start = usize::from(row) * pixels.stride() + usize::from(rect.left) * 4;
                frame.extend_from_slice(&pixels.data()[start..start + len]);
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironrdp::graphics::image_processing::PixelFormat;

    fn strip(y: u16) -> Rect {
        Rect {
            left: 0,
            top: y,
            right: 255,
            bottom: y,
        }
    }

    #[tokio::test]
    async fn batches_scanlines_and_samples_the_latest_frame_after_backpressure() {
        let pixels = DecodedImage::new(PixelFormat::RgbA32, 256, 120);
        let ack = Notify::new();
        let mut video = Presentation::default();
        video.damage(&pixels, strip(0)).unwrap();
        let first = video.deadline;
        for y in 1..120 {
            video.damage(&pixels, strip(y)).unwrap();
        }
        assert_eq!(first, video.deadline);
        video.ready(&ack).await.unwrap();
        let bytes = video.take(&pixels);
        assert_eq!(&bytes[..10], &[0, 0, 0, 0, 0, 0, 1, 0, 0, 120]);
        assert_eq!(bytes.len(), 10 + 256 * 120 * 4);

        // A slow consumer must not build a queue of obsolete images.
        for _ in 0..300 {
            video.damage(&pixels, strip(1)).unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(35), video.ready(&ack))
                .await
                .is_err()
        );
        video.damage(&pixels, strip(119)).unwrap();
        ack.notify_one();
        video.ready(&ack).await.unwrap();
        let bytes = video.take(&pixels);
        assert_eq!(bytes.len(), 1 + 2 * (9 + 256 * 4));
        assert!(video.deadline.is_none());
    }

    #[test]
    fn bounds_fragmentation_and_rejects_invalid_damage() {
        let pixels = DecodedImage::new(PixelFormat::RgbA32, 256, 256);
        let mut video = Presentation::default();
        assert!(video.damage(&pixels, strip(256)).is_err());
        assert!(video
            .damage(
                &pixels,
                Rect {
                    left: 8,
                    right: 0,
                    ..strip(2)
                }
            )
            .is_err());
        for y in (0..256).step_by(2) {
            video.damage(&pixels, strip(y)).unwrap();
            assert!(video.regions.len() <= MAX_REGIONS);
        }
        video.refresh(&pixels).unwrap();
        assert_eq!(video.take(&pixels).len(), 10 + 256 * 256 * 4);
    }
}
