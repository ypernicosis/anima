// Port of wxWidgets 3.3 src/common/imagpng.cpp (wxPNGHandler::SaveFile) over libpng 1.6 (pngwutil.c: png_write_find_filter, png_deflate_claim, png_write_IDAT) and zlib 1.3.1 deflate: the bytes of the PNG that wxImage::SaveFile writes.

use std::os::raw::c_int;

use libz_sys as z;

use super::{Resolution, WxImage};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const IDAT_SIZE: usize = 8192;

fn crc32(bytes: &[u8]) -> u32 {
    crate::project::zip::crc32(bytes)
}

pub fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (i32::from(a), i32::from(b), i32::from(c));
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn filtered(kind: u8, row: &[u8], previous: &[u8], bytes_per_pixel: usize) -> Vec<u8> {
    (0..row.len())
        .map(|at| {
            let left = if at >= bytes_per_pixel { row[at - bytes_per_pixel] } else { 0 };
            let up = previous[at];
            let up_left = if at >= bytes_per_pixel { previous[at - bytes_per_pixel] } else { 0 };
            let value = row[at];
            match kind {
                1 => value.wrapping_sub(left),
                2 => value.wrapping_sub(up),
                3 => value.wrapping_sub(((u16::from(left) + u16::from(up)) >> 1) as u8),
                4 => value.wrapping_sub(paeth(left, up, up_left)),
                _ => value,
            }
        })
        .collect()
}

fn cost(row: &[u8]) -> u64 {
    row.iter().map(|&value| if value < 128 { u64::from(value) } else { 256 - u64::from(value) }).sum()
}

fn scanlines(rows: &[Vec<u8>], bytes_per_pixel: usize, adaptive: bool) -> Vec<u8> {
    let mut raw = Vec::new();
    let mut previous = vec![0u8; rows.first().map_or(0, Vec::len)];
    for (at, row) in rows.iter().enumerate() {
        let kinds: &[u8] = if !adaptive {
            &[0]
        } else if at == 0 {
            &[0, 1, 3]
        } else {
            &[0, 1, 2, 3, 4]
        };
        let mut best: Option<(u8, Vec<u8>, u64)> = None;
        for &kind in kinds {
            let candidate = filtered(kind, row, &previous, bytes_per_pixel);
            let sum = cost(&candidate);
            if best.as_ref().is_none_or(|(_, _, least)| sum < *least) {
                best = Some((kind, candidate, sum));
            }
        }
        let (kind, line, _) = best.expect("a filter is tried");
        raw.push(kind);
        raw.extend_from_slice(&line);
        previous.clone_from(row);
    }
    raw
}

pub fn deflate(raw: &[u8], level: c_int, window_bits: c_int, strategy: c_int) -> Vec<u8> {
    let mut slot = std::mem::MaybeUninit::<z::z_stream>::zeroed();
    unsafe {
        let started = z::deflateInit2_(slot.as_mut_ptr(), level, z::Z_DEFLATED, window_bits, 8, strategy, z::zlibVersion(), std::mem::size_of::<z::z_stream>() as c_int);
        assert_eq!(started, z::Z_OK, "zlib starts");
        let stream = &mut *slot.as_mut_ptr();
        let mut out = vec![0u8; raw.len() + raw.len() / 100 + 1024];
        stream.next_in = raw.as_ptr() as *mut u8;
        stream.avail_in = raw.len() as u32;
        stream.next_out = out.as_mut_ptr();
        stream.avail_out = out.len() as u32;
        let done = z::deflate(stream, z::Z_FINISH);
        assert_eq!(done, z::Z_STREAM_END, "zlib finishes");
        out.truncate(stream.total_out as usize);
        z::deflateEnd(stream);
        out
    }
}

fn libpng_window_bits(data_size: usize) -> c_int {
    let mut window_bits = 15;
    if data_size <= 16384 {
        let mut half_window_size = 1usize << (window_bits - 1);
        while data_size + 262 <= half_window_size && window_bits > 8 {
            half_window_size >>= 1;
            window_bits -= 1;
        }
    }
    window_bits
}

fn tuned_header(stream: &mut [u8], width: usize, height: usize, bits_per_pixel: usize) {
    let cmf = u32::from(stream[0]);
    if cmf & 0x0f != 8 || cmf & 0xf0 > 0x70 || stream.len() < 2 || height >= 16384 || width >= 16384 {
        return;
    }
    let uncompressed = height * ((width * bits_per_pixel + 15) >> 3);
    let mut info = cmf >> 4;
    let mut half = 1usize << (info + 7);
    if uncompressed <= half && half >= 256 {
        loop {
            half >>= 1;
            info -= 1;
            if !(uncompressed <= half && info > 0) {
                break;
            }
        }
        let cmf = (cmf & 0x0f) | (info << 4);
        stream[0] = cmf as u8;
        let flags = u32::from(stream[1]) & 0xe0;
        stream[1] = (flags + 0x1f - ((cmf << 8) + flags) % 0x1f) as u8;
    }
}

fn pixels_per_metre(value: i32, unit: i32) -> u32 {
    if unit == 2 { (value * 100) as u32 } else { (f64::from(value) / 0.0254) as u32 }
}

fn physical_dimensions(resolution: Resolution) -> Option<[u8; 9]> {
    (resolution.x != 0 && resolution.y != 0).then(|| {
        let mut body = [0u8; 9];
        body[..4].copy_from_slice(&pixels_per_metre(resolution.x, resolution.unit).to_be_bytes());
        body[4..8].copy_from_slice(&pixels_per_metre(resolution.y, resolution.unit).to_be_bytes());
        body[8] = 1;
        body
    })
}

struct Palette {
    colours: Vec<[u8; 3]>,
    alpha: Vec<u8>,
    indices: Vec<u8>,
}

fn opacity(image: &WxImage, at: usize) -> u8 {
    let colour = [image.rgb[at * 3], image.rgb[at * 3 + 1], image.rgb[at * 3 + 2]];
    match (&image.alpha, image.mask) {
        (Some(alpha), _) => alpha[at],
        (None, Some(mask)) if mask == colour => 0,
        _ => 255,
    }
}

fn palette_of(image: &WxImage) -> Option<Palette> {
    let mut colours: Vec<[u8; 3]> = Vec::new();
    let mut alpha: Vec<u8> = Vec::new();
    if let (Some(mask), None) = (image.mask, &image.alpha) {
        colours.push(mask);
        alpha.push(0);
    }
    let mut indices = Vec::with_capacity(image.width * image.height);
    for at in 0..image.width * image.height {
        let colour = [image.rgb[at * 3], image.rgb[at * 3 + 1], image.rgb[at * 3 + 2]];
        let level = opacity(image, at);
        let index = match colours.iter().zip(&alpha).position(|(known, &known_level)| *known == colour && known_level == level) {
            Some(index) => index,
            None => {
                if colours.len() == 256 {
                    return None;
                }
                colours.push(colour);
                alpha.push(level);
                colours.len() - 1
            }
        };
        indices.push(index as u8);
    }
    if image.alpha.is_none() && image.mask.is_some() && !indices.contains(&0) {
        colours[0] = [0; 3];
    }
    Some(Palette { colours, alpha, indices })
}

pub fn encode(image: &WxImage) -> Vec<u8> {
    let (width, height) = (image.width, image.height);
    let palette = if image.palette { palette_of(image) } else { None };
    let mut out = SIGNATURE.to_vec();
    let (colour_type, bytes_per_pixel, rows): (u8, usize, Vec<Vec<u8>>) = match &palette {
        Some(palette) => (3, 1, palette.indices.chunks(width).map(<[u8]>::to_vec).collect()),
        None => {
            let with_alpha = image.alpha.is_some() || image.mask.is_some();
            let bytes_per_pixel = if with_alpha { 4 } else { 3 };
            let rows = (0..height)
                .map(|y| {
                    let mut row = Vec::with_capacity(width * bytes_per_pixel);
                    for x in 0..width {
                        let at = y * width + x;
                        row.extend_from_slice(&image.rgb[at * 3..at * 3 + 3]);
                        if with_alpha {
                            row.push(opacity(image, at));
                        }
                    }
                    row
                })
                .collect();
            (if with_alpha { 6 } else { 2 }, bytes_per_pixel, rows)
        }
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, colour_type, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"sBIT", &vec![8u8; if colour_type == 6 { 4 } else { 3 }]);
    if let Some(palette) = &palette {
        chunk(&mut out, b"PLTE", &palette.colours.iter().flatten().copied().collect::<Vec<u8>>());
        if image.alpha.is_some() {
            chunk(&mut out, b"tRNS", &palette.alpha);
        } else if image.mask.is_some() {
            chunk(&mut out, b"tRNS", &[0]);
        }
    }
    if let Some(body) = physical_dimensions(image.resolution) {
        chunk(&mut out, b"pHYs", &body);
    }
    let adaptive = palette.is_none();
    let raw = scanlines(&rows, bytes_per_pixel, adaptive);
    let mut stream = deflate(&raw, 6, libpng_window_bits(raw.len()), if adaptive { z::Z_FILTERED } else { z::Z_DEFAULT_STRATEGY });
    tuned_header(&mut stream, width, height, bytes_per_pixel * 8);
    for part in stream.chunks(IDAT_SIZE) {
        chunk(&mut out, b"IDAT", part);
    }
    chunk(&mut out, b"IEND", &[]);
    out
}
