use super::invalid;
use flate2::{Decompress, FlushDecompress};
use std::io::{Read, Result};
use tokio::io::{AsyncRead, AsyncReadExt};

type Pixel = [u8; 4];

async fn pixel(io: &mut (impl AsyncRead + Unpin)) -> Result<Pixel> {
    let mut rgba = [0; 4];
    io.read_exact(&mut rgba).await?;
    rgba[3] = 255;
    Ok(rgba)
}

pub(super) async fn hextile(
    io: &mut (impl AsyncRead + Unpin),
    width: usize,
    height: usize,
    out: &mut [u8],
) -> Result<()> {
    let mut background = None;
    let mut foreground = None;
    for y in (0..height).step_by(16) {
        for x in (0..width).step_by(16) {
            let w = 16.min(width - x);
            let h = 16.min(height - y);
            let flags = io.read_u8().await?;
            if flags & 1 != 0 {
                for row in y..y + h {
                    let start = (row * width + x) * 4;
                    super::raw(io, &mut out[start..start + w * 4]).await?;
                }
                continue;
            }
            if flags & 2 != 0 {
                background = Some(pixel(io).await?);
            }
            let bg = background.ok_or_else(invalid)?;
            for row in y..y + h {
                let start = (row * width + x) * 4;
                out[start..start + w * 4].as_chunks_mut::<4>().0.fill(bg);
            }
            if flags & 4 != 0 {
                foreground = Some(pixel(io).await?);
            }
            if flags & 8 == 0 {
                continue;
            }
            for _ in 0..io.read_u8().await? {
                let color = if flags & 16 != 0 {
                    pixel(io).await?
                } else {
                    foreground.ok_or_else(invalid)?
                };
                let xy = io.read_u8().await? as usize;
                let wh = io.read_u8().await? as usize;
                let (left, top) = (xy >> 4, xy & 15);
                let (right, bottom) = (left + (wh >> 4) + 1, top + (wh & 15) + 1);
                if right > w || bottom > h {
                    return Err(invalid());
                }
                for row in top..bottom {
                    let start = ((y + row) * width + x + left) * 4;
                    out[start..start + (right - left) * 4]
                        .as_chunks_mut::<4>()
                        .0
                        .fill(color);
                }
            }
        }
    }
    Ok(())
}

fn byte(input: &mut &[u8]) -> Result<u8> {
    let (next, rest) = input.split_first().ok_or_else(invalid)?;
    *input = rest;
    Ok(*next)
}

fn compact(input: &mut &[u8]) -> Result<Pixel> {
    let mut pixel = [255; 4];
    Read::read_exact(input, &mut pixel[..3])?;
    Ok(pixel)
}

fn tile(input: &mut &[u8], w: usize, h: usize, stride: usize, out: &mut [u8]) -> Result<()> {
    let mode = byte(input)?;
    let rle = mode >= 128;
    let size = (mode & 127) as usize;
    if (!rle && size > 16) || mode == 129 {
        return Err(invalid());
    }
    let mut colors = [[0; 4]; 127];
    let palette = &mut colors[..size];
    for color in palette.iter_mut() {
        *color = compact(input)?;
    }
    let bits = match size {
        2 => 1,
        3..=4 => 2,
        _ => 4,
    };
    let (pixels, _) = out.as_chunks_mut::<4>();
    let mut packed = 0;
    let mut offset = 0;
    while offset < w * h {
        let mut run = 1;
        let color = if size == 0 {
            compact(input)?
        } else if rle {
            let index = byte(input)?;
            if index & 128 != 0 {
                run = 0;
            }
            *palette.get((index & 127) as usize).ok_or_else(invalid)?
        } else if size == 1 {
            run = w * h;
            palette[0]
        } else {
            // Packed palette indices restart on a byte boundary on every row.
            let shift = (offset % w * bits) % 8;
            if shift == 0 {
                packed = byte(input)?;
            }
            let index = (packed >> (8 - shift - bits)) & ((1 << bits) - 1);
            *palette.get(index as usize).ok_or_else(invalid)?
        };
        if rle && (size == 0 || run == 0) {
            run = 1;
            loop {
                let n = byte(input)?;
                run += n as usize;
                if run > w * h - offset {
                    return Err(invalid());
                }
                if n != 255 {
                    break;
                }
            }
        }
        // Solid tiles and long runs span scanlines. Fill one contiguous
        // row at a time without touching a neighbouring tile's columns.
        let end = offset + run;
        while offset < end {
            let column = offset % w;
            let start = offset / w * stride + column;
            let len = (end - offset).min(w - column);
            pixels[start..start + len].fill(color);
            offset += len;
        }
    }
    Ok(())
}

// RFC 6143 uses one continuous zlib stream for all ZRLE rectangles in a connection.
pub(super) fn zrle(
    zlib: &mut Decompress,
    compressed: &[u8],
    width: usize,
    height: usize,
    out: &mut [u8],
) -> Result<()> {
    let tiles = width.div_ceil(64) * height.div_ceil(64);
    // Allow a full palette per tile and a length byte per pixel, plus a sentinel.
    let mut data = Vec::with_capacity(width * height * 4 + tiles * 382 + 1);
    let before = zlib.total_in();
    zlib.decompress_vec(compressed, &mut data, FlushDecompress::Sync)
        .map_err(|_| invalid())?;
    if zlib.total_in() - before != compressed.len() as u64 || data.len() == data.capacity() {
        return Err(invalid());
    }
    let mut input = data.as_slice();
    for y in (0..height).step_by(64) {
        for x in (0..width).step_by(64) {
            tile(
                &mut input,
                64.min(width - x),
                64.min(height - y),
                width,
                &mut out[(y * width + x) * 4..],
            )?;
        }
    }
    if !input.is_empty() {
        return Err(invalid());
    }
    Ok(())
}
