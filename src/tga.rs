//! Minimal TGA decoder for KotOR save screenshots (`Screen.tga`).
//! Supports 24-bit and 32-bit uncompressed (type 2) and RLE (type 10) true-color images.
use anyhow::{bail, ensure, Context, Result};

const MAX_DIM: usize = 4096;

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode(data: &[u8]) -> Result<Image> {
    ensure!(data.len() >= 18, "Truncated TGA header");
    let id_len = data[0] as usize;
    let color_map_type = data[1];
    let image_type = data[2];
    let width = u16::from_le_bytes([data[12], data[13]]) as usize;
    let height = u16::from_le_bytes([data[14], data[15]]) as usize;
    let bpp = data[16];
    let desc = data[17];

    ensure!(color_map_type == 0, "Color-mapped TGA is unsupported");
    ensure!(
        matches!(image_type, 2 | 10),
        "Unsupported TGA image type {image_type}"
    );
    ensure!(
        width > 0 && height > 0 && width <= MAX_DIM && height <= MAX_DIM,
        "Invalid TGA dimensions {width}x{height}"
    );
    let stride = match bpp {
        24 => 3usize,
        32 => 4usize,
        _ => bail!("Unsupported TGA bit depth {bpp}"),
    };
    let mut pos = 18usize.checked_add(id_len).context("TGA header overflow")?;
    ensure!(pos <= data.len(), "Truncated TGA image ID");

    let pixel_count = width.checked_mul(height).context("TGA size overflow")?;
    let mut pixels = Vec::with_capacity(pixel_count * 4);

    let push_pixel = |out: &mut Vec<u8>, p: &[u8]| {
        out.push(p[2]);
        out.push(p[1]);
        out.push(p[0]);
        out.push(if stride == 4 { p[3] } else { 255 });
    };

    if image_type == 2 {
        let need = pixel_count * stride;
        let body = data
            .get(pos..pos.checked_add(need).context("TGA size overflow")?)
            .context("Truncated TGA pixel data")?;
        for chunk in body.chunks_exact(stride) {
            push_pixel(&mut pixels, chunk);
        }
    } else {
        let mut decoded = 0usize;
        while decoded < pixel_count {
            let hdr = *data.get(pos).context("Truncated TGA RLE packet")?;
            pos += 1;
            let count = (hdr & 0x7f) as usize + 1;
            ensure!(decoded + count <= pixel_count, "TGA RLE packet overflows image");
            if hdr & 0x80 != 0 {
                let p = data
                    .get(pos..pos + stride)
                    .context("Truncated TGA RLE pixel")?;
                pos += stride;
                for _ in 0..count {
                    push_pixel(&mut pixels, p);
                }
            } else {
                let need = count * stride;
                let chunk = data
                    .get(pos..pos + need)
                    .context("Truncated TGA raw packet")?;
                pos += need;
                for p in chunk.chunks_exact(stride) {
                    push_pixel(&mut pixels, p);
                }
            }
            decoded += count;
        }
    }

    let top_origin = desc & 0x20 != 0;
    let right_origin = desc & 0x10 != 0;
    let row_bytes = width * 4;
    if !top_origin {
        for y in 0..height / 2 {
            let top = y * row_bytes;
            let bot = (height - 1 - y) * row_bytes;
            let (head, tail) = pixels.split_at_mut(bot);
            head[top..top + row_bytes].swap_with_slice(&mut tail[..row_bytes]);
        }
    }
    if right_origin {
        for row in pixels.chunks_exact_mut(row_bytes) {
            for x in 0..width / 2 {
                let a = x * 4;
                let b = (width - 1 - x) * 4;
                let (head, tail) = row.split_at_mut(b);
                head[a..a + 4].swap_with_slice(&mut tail[..4]);
            }
        }
    }

    Ok(Image {
        width: width as u32,
        height: height as u32,
        rgba: pixels,
    })
}
