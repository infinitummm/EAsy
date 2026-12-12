//! Pure-Rust BGRA8 -> DXT5 (BC3) TEX converter for custom UI/HUD textures.

pub const TEX_MAGIC: &[u8; 4] = b"TEX\0";
pub const TEX_HEADER: usize = 12;
pub const TEX_DXT5: u8 = 12;
pub const TEX_BGRA8: u8 = 20;

#[inline]
fn to_565(r: i32, g: i32, b: i32) -> u16 {
    let r5 = ((r * 31 + 127) / 255) as u16;
    let g6 = ((g * 63 + 127) / 255) as u16;
    let b5 = ((b * 31 + 127) / 255) as u16;
    (r5 << 11) | (g6 << 5) | b5
}

#[inline]
fn from_565(v: u16) -> [i32; 3] {
    let r = ((v >> 11) & 31) as i32;
    let g = ((v >> 5) & 63) as i32;
    let b = (v & 31) as i32;
    [(r * 255 + 15) / 31, (g * 255 + 31) / 63, (b * 255 + 15) / 31]
}

pub fn bgra_tex_as_dxt5(tex: &[u8], header_override: Option<&[u8]>) -> Option<Vec<u8>> {
    if tex.len() < TEX_HEADER || &tex[0..4] != TEX_MAGIC {
        return None;
    }
    let width = u16::from_le_bytes(tex[4..6].try_into().ok()?) as usize;
    let height = u16::from_le_bytes(tex[6..8].try_into().ok()?) as usize;
    let fmt = tex[9];
    let mipmaps = (tex[11] & 1) != 0;
    if fmt != TEX_BGRA8
        || mipmaps
        || width == 0
        || height == 0
        || width % 4 != 0
        || height % 4 != 0
        || tex.len() != TEX_HEADER + width * height * 4
    {
        return None;
    }

    let mut out = Vec::with_capacity(TEX_HEADER + width * height);
    if let Some(h) = header_override {
        out.extend_from_slice(&h[..TEX_HEADER]);
    } else {
        out.extend_from_slice(&tex[..9]);
        out.push(TEX_DXT5);
        out.extend_from_slice(&tex[10..TEX_HEADER]);
    }

    let pixels = &tex[TEX_HEADER..];
    for by in 0..(height / 4) {
        for bx in 0..(width / 4) {
            let mut rgb = [[0i32; 3]; 16];
            let mut alpha = [0i32; 16];
            let mut a0 = 0i32;
            let mut a1 = 255i32;
            let mut high = [-1i32; 3];
            let mut low = [256i32; 3];
            let mut any_shown = false;

            for py in 0..4 {
                for px in 0..4 {
                    let i = py * 4 + px;
                    let off = ((by * 4 + py) * width + (bx * 4 + px)) * 4;
                    let b = pixels[off] as i32;
                    let g = pixels[off + 1] as i32;
                    let r = pixels[off + 2] as i32;
                    let a = pixels[off + 3] as i32;
                    rgb[i] = [r, g, b];
                    alpha[i] = a;
                    if a > a0 { a0 = a; }
                    if a < a1 { a1 = a; }
                    if a > 0 {
                        any_shown = true;
                        for c in 0..3 {
                            if rgb[i][c] > high[c] { high[c] = rgb[i][c]; }
                            if rgb[i][c] < low[c] { low[c] = rgb[i][c]; }
                        }
                    }
                }
            }
            if !any_shown {
                high = [0, 0, 0];
                low = [0, 0, 0];
            }

            let span = (a0 - a1).max(1);
            let mut a_bits = 0u64;
            for (i, &a) in alpha.iter().enumerate() {
                let idx: u64 = if a0 == a1 {
                    0
                } else {
                    let level = ((a0 - a) * 14 + span) / (2 * span);
                    match level {
                        0 => 0,
                        7 => 1,
                        v => (v + 1) as u64,
                    }
                };
                a_bits |= (idx & 7) << (3 * i);
            }

            let mut c0 = to_565(high[0], high[1], high[2]);
            let mut c1 = to_565(low[0], low[1], low[2]);
            if c0 < c1 {
                std::mem::swap(&mut c0, &mut c1);
            }
            let e0 = from_565(c0);
            let e1 = from_565(c1);
            let axis = [e0[0] - e1[0], e0[1] - e1[1], e0[2] - e1[2]];
            let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).max(1);
            let mut c_bits = 0u32;
            let map_step = [1u32, 3, 2, 0];
            for (i, p) in rgb.iter().enumerate() {
                let idx = if c0 == c1 {
                    0u32
                } else {
                    let along = (p[0] - e1[0]) * axis[0]
                        + (p[1] - e1[1]) * axis[1]
                        + (p[2] - e1[2]) * axis[2];
                    let step = ((along * 6 + len) / (2 * len)).clamp(0, 3) as usize;
                    map_step[step]
                };
                c_bits |= (idx & 3) << (2 * i);
            }

            let mut block = [0u8; 16];
            block[0] = a0 as u8;
            block[1] = a1 as u8;
            for k in 0..6 {
                block[2 + k] = ((a_bits >> (8 * k)) & 0xFF) as u8;
            }
            block[8] = (c0 & 0xFF) as u8;
            block[9] = (c0 >> 8) as u8;
            block[10] = (c1 & 0xFF) as u8;
            block[11] = (c1 >> 8) as u8;
            for k in 0..4 {
                block[12 + k] = ((c_bits >> (8 * k)) & 0xFF) as u8;
            }
            out.extend_from_slice(&block);
        }
    }
    Some(out)
}
