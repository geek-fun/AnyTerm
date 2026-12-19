use super::{invalid, raw, tiles, Stream, MAX_TEXT};
use flate2::Decompress;
use std::io::{Error, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

const MAX_PIXELS: usize = 16 * 1024 * 1024;
const DESKTOP_SIZE: i32 = -223;
const EXTENDED_DESKTOP_SIZE: i32 = -308;

pub(super) struct Desktop {
    pub width: u16,
    pub height: u16,
    zlib: Decompress,
    pub displays: Vec<super::Display>,
    pub layout_changed: bool,
}

impl Desktop {
    fn resize(&mut self, width: u16, height: u16) -> Result<()> {
        if width == 0
            || height == 0
            || width > 8192
            || height > 8192
            || width as usize * height as usize > MAX_PIXELS
        {
            return Err(Error::other("VNC_SIZE"));
        }
        self.width = width;
        self.height = height;
        Ok(())
    }

    pub async fn init(io: &mut Stream, encodings: &[i32]) -> Result<Self> {
        let mut desktop = Self {
            width: 0,
            height: 0,
            zlib: Decompress::new(true),
            displays: vec![],
            layout_changed: false,
        };
        desktop.resize(io.read_u16().await?, io.read_u16().await?)?;
        io.read_exact(&mut [0; 16]).await?;
        let name_len = io.read_u32().await? as usize;
        if name_len > MAX_TEXT {
            return Err(invalid());
        }
        io.read_exact(&mut vec![0; name_len]).await?;

        // SetPixelFormat: little-endian, true-colour RGBX, 24 useful bits.
        io.write_all(&[
            0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0,
        ])
        .await?;
        let mut message = vec![2, 0, 0, encodings.len() as u8 + 2];
        for encoding in encodings
            .iter()
            .copied()
            .chain([DESKTOP_SIZE, EXTENDED_DESKTOP_SIZE])
        {
            message.extend_from_slice(&encoding.to_be_bytes());
        }
        io.write_all(&message).await?;
        Ok(desktop)
    }

    fn check_rect(&self, x: u16, y: u16, w: u16, h: u16) -> Result<()> {
        if w == 0
            || h == 0
            || x > self.width
            || y > self.height
            || w > self.width - x
            || h > self.height - y
        {
            return Err(invalid());
        }
        Ok(())
    }

    // One IPC buffer per update. Each operation begins with a byte followed by
    // big-endian x, y, width and height. Pixel data is RGBA for canvas ImageData.
    pub async fn update(&mut self, io: &mut (impl AsyncRead + Unpin)) -> Result<(Vec<u8>, bool)> {
        io.read_u8().await?;
        let count = io.read_u16().await?;
        let mut frame = vec![0];
        let mut resized = false;
        let mut remaining = MAX_PIXELS * 2;
        for _ in 0..count {
            let x = io.read_u16().await?;
            let y = io.read_u16().await?;
            let w = io.read_u16().await?;
            let h = io.read_u16().await?;
            let encoding = io.read_i32().await?;
            let resize = matches!(encoding, DESKTOP_SIZE | EXTENDED_DESKTOP_SIZE);
            if resize {
                let mut displays = Vec::new();
                if encoding == EXTENDED_DESKTOP_SIZE {
                    let screens = io.read_u8().await? as usize;
                    io.read_exact(&mut [0; 3]).await?;
                    for _ in 0..screens {
                        let screen = super::Display {
                            id: io.read_u32().await?,
                            x: io.read_u16().await?,
                            y: io.read_u16().await?,
                            width: io.read_u16().await?,
                            height: io.read_u16().await?,
                        };
                        let _flags = io.read_u32().await?;
                        if screen.fits(w, h) {
                            displays.push(screen)
                        }
                    }
                    if x == 1 && y != 0 {
                        continue;
                    }
                }
                if displays != self.displays {
                    self.layout_changed = true;
                    self.displays = displays;
                }
                // Some servers repeat ExtendedDesktopSize on every full refresh.
                if (self.width, self.height) == (w, h) {
                    continue;
                }
                if resized {
                    return Err(invalid());
                }
                self.resize(w, h)?;
                resized = true;
            } else {
                self.check_rect(x, y, w, h)?;
                remaining = remaining
                    .checked_sub(w as usize * h as usize)
                    .ok_or_else(invalid)?;
            }
            frame.push(if resize {
                2
            } else if encoding == 1 {
                1
            } else {
                0
            });
            for n in [x, y, w, h] {
                frame.extend_from_slice(&n.to_be_bytes());
            }
            if resize {
                continue;
            }
            if encoding == 1 {
                let sx = io.read_u16().await?;
                let sy = io.read_u16().await?;
                self.check_rect(sx, sy, w, h)?;
                frame.extend_from_slice(&sx.to_be_bytes());
                frame.extend_from_slice(&sy.to_be_bytes());
                continue;
            }
            let (w, h) = (w as usize, h as usize);
            let start = frame.len();
            frame.resize(start + w * h * 4, 0);
            let rgba = &mut frame[start..];
            match encoding {
                0 => raw(io, rgba).await?,
                5 => tiles::hextile(io, w, h, rgba).await?,
                16 => {
                    let len = io.read_u32().await? as usize;
                    if len == 0 || len > w * h * 5 + 65536 {
                        return Err(invalid());
                    }
                    let mut compressed = vec![0; len];
                    io.read_exact(&mut compressed).await?;
                    tiles::zrle(&mut self.zlib, &compressed, w, h, rgba)?;
                }
                _ => return Err(invalid()),
            }
        }
        Ok((frame, resized))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn same_size_layout_changes_keep_monitor_ids() {
        let mut desktop = Desktop {
            width: 1280,
            height: 800,
            zlib: Decompress::new(true),
            displays: vec![],
            layout_changed: false,
        };
        let mut frame = vec![0, 0, 1, 0, 0, 0, 0, 5, 0, 3, 32];
        frame.extend(EXTENDED_DESKTOP_SIZE.to_be_bytes());
        frame.extend([2, 0, 0, 0]);
        for id in [0u32, 1] {
            frame.extend((id + 8).to_be_bytes());
            frame.extend((id as u16 * 640).to_be_bytes());
            frame.extend([0, 0, 2, 128, 3, 32, 0, 0, 0, 0]);
        }
        assert!(!desktop.update(&mut frame.as_slice()).await.unwrap().1);
        assert!(desktop.layout_changed);
        assert_eq!((desktop.displays[1].id, desktop.displays[1].x), (9, 640));
        desktop.layout_changed = false;
        desktop.update(&mut frame.as_slice()).await.unwrap();
        assert!(!desktop.layout_changed);
    }
    #[tokio::test]
    async fn repeated_tigervnc_resize_is_a_single_operation() {
        let mut desktop = Desktop {
            width: 1280,
            height: 800,
            zlib: Decompress::new(true),
            displays: vec![],
            layout_changed: false,
        };
        let mut bytes = vec![0, 0, 3];
        for (w, h) in [(1280u16, 800u16), (1024, 768), (1024, 768)] {
            bytes.extend([0; 4]);
            bytes.extend(w.to_be_bytes());
            bytes.extend(h.to_be_bytes());
            bytes.extend(EXTENDED_DESKTOP_SIZE.to_be_bytes());
            bytes.extend([0; 4]);
        }
        let (frame, resized) = desktop.update(&mut bytes.as_slice()).await.unwrap();
        assert!(resized);
        assert_eq!(frame, [0, 2, 0, 0, 0, 0, 4, 0, 3, 0]);
        assert!(desktop.check_rect(0, 0, 1025, 768).is_err());
    }
}
