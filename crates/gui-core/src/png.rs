//! Small dependency-free PNG decoder (inflate + unfilter), enough for UI assets.
//!
//! Supports every color type and bit depth, palette + `tRNS` transparency, and non-interlaced
//! files. Interlaced (Adam7) files are rejected with an error; re-save them without interlacing.

/// Decoded straight-alpha RGBA8.
pub struct Decoded {
    /// width in pixels
    pub width: u32,
    /// height in pixels
    pub height: u32,
    /// pixels, 4 bytes (R, G, B, A) each, row by row; `width * height * 4` bytes
    pub rgba: Vec<u8>,
}

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}

impl<'a> Bits<'a> {
    fn need(&mut self, n: u32) -> Result<(), String> {
        while self.nbits < n {
            let b = *self
                .d
                .get(self.pos)
                .ok_or("deflate: unexpected end of data")?;
            self.pos += 1;
            self.bit |= (b as u32) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }
    fn get(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.nbits -= n;
        Ok(v)
    }
}

/// Canonical Huffman table (counts per length + symbols sorted by code), as in zlib's `puff`.
struct Huff {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let mut offs = [0u16; 16];
        for i in 1..16 {
            offs[i] = offs[i - 1] + count[i - 1];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, symbol }
    }

    fn decode(&self, b: &mut Bits) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.get(1)? as i32;
            let c = self.count[len] as i32;
            if code - c < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += c;
            first += c;
            first <<= 1;
            code <<= 1;
        }
        Err("deflate: bad huffman code".into())
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Inflate a zlib stream. `limit` caps the output size (guards against decompression bombs).
pub fn inflate_zlib(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    if data.len() < 2 || data[0] & 0x0f != 8 {
        return Err("zlib: bad header".into());
    }
    let mut b = Bits {
        d: &data[2..],
        pos: 0,
        bit: 0,
        nbits: 0,
    };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.get(1)?;
        match b.get(2)? {
            0 => {
                b.bit = 0;
                b.nbits = 0;
                let p = b.pos;
                if p + 4 > b.d.len() {
                    return Err("deflate: truncated stored block".into());
                }
                let len = u16::from_le_bytes([b.d[p], b.d[p + 1]]) as usize;
                let nlen = u16::from_le_bytes([b.d[p + 2], b.d[p + 3]]) as usize;
                if len != (!nlen & 0xffff) {
                    return Err("deflate: stored block length mismatch".into());
                }
                let s = p + 4;
                let chunk =
                    b.d.get(s..s + len)
                        .ok_or("deflate: truncated stored block")?;
                out.extend_from_slice(chunk);
                b.pos = s + len;
            }
            t @ (1 | 2) => {
                let (lit, dist) = if t == 1 {
                    let mut l = [0u8; 288];
                    for (i, v) in l.iter_mut().enumerate() {
                        *v = match i {
                            0..=143 => 8,
                            144..=255 => 9,
                            256..=279 => 7,
                            _ => 8,
                        };
                    }
                    (Huff::new(&l), Huff::new(&[5u8; 30]))
                } else {
                    let nlen = b.get(5)? as usize + 257;
                    let ndist = b.get(5)? as usize + 1;
                    let ncode = b.get(4)? as usize + 4;
                    if nlen > 286 || ndist > 30 {
                        return Err("deflate: too many codes".into());
                    }
                    const ORDER: [usize; 19] = [
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let mut cl = [0u8; 19];
                    for &o in ORDER.iter().take(ncode) {
                        cl[o] = b.get(3)? as u8;
                    }
                    let clh = Huff::new(&cl);
                    let mut lengths = vec![0u8; nlen + ndist];
                    let mut i = 0;
                    while i < nlen + ndist {
                        let sym = clh.decode(&mut b)?;
                        if sym < 16 {
                            lengths[i] = sym as u8;
                            i += 1;
                        } else {
                            let (prev, rep) = match sym {
                                16 => {
                                    if i == 0 {
                                        return Err("deflate: repeat with no previous".into());
                                    }
                                    (lengths[i - 1], 3 + b.get(2)? as usize)
                                }
                                17 => (0, 3 + b.get(3)? as usize),
                                _ => (0, 11 + b.get(7)? as usize),
                            };
                            if i + rep > nlen + ndist {
                                return Err("deflate: repeat overflows".into());
                            }
                            for _ in 0..rep {
                                lengths[i] = prev;
                                i += 1;
                            }
                        }
                    }
                    (Huff::new(&lengths[..nlen]), Huff::new(&lengths[nlen..]))
                };
                loop {
                    let sym = lit.decode(&mut b)? as usize;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let s = sym - 257;
                        if s >= 29 {
                            return Err("deflate: bad length symbol".into());
                        }
                        let len = LEN_BASE[s] as usize + b.get(LEN_EXTRA[s] as u32)? as usize;
                        let ds = dist.decode(&mut b)? as usize;
                        if ds >= 30 {
                            return Err("deflate: bad distance symbol".into());
                        }
                        let d = DIST_BASE[ds] as usize + b.get(DIST_EXTRA[ds] as u32)? as usize;
                        if d > out.len() {
                            return Err("deflate: distance too far back".into());
                        }
                        for _ in 0..len {
                            out.push(out[out.len() - d]);
                        }
                    }
                    if out.len() > limit {
                        return Err("deflate: output too large".into());
                    }
                }
            }
            _ => return Err("deflate: bad block type".into()),
        }
        if out.len() > limit {
            return Err("deflate: output too large".into());
        }
        if last == 1 {
            return Ok(out);
        }
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (a as i32, b as i32, c as i32);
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

/// Decode PNG file `bytes` into RGBA8, or an error text (not a PNG, interlaced, corrupt, ...).
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 8 || bytes[..8] != SIG {
        return Err("not a PNG file".into());
    }
    let mut pos = 8;
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0u32, 0u32, 0u8, 0u8, 0u8);
    let mut have_header = false;
    let (mut plte, mut trns): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    let mut idat: Vec<u8> = Vec::new();
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let body = bytes
            .get(pos + 8..pos + 8 + len)
            .ok_or("PNG: truncated chunk")?;
        pos += 12 + len; // length + type + body + crc (not verified)
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err("PNG: bad IHDR".into());
                }
                w = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                h = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                depth = body[8];
                ctype = body[9];
                interlace = body[12];
                have_header = true;
            }
            b"PLTE" => plte = body.to_vec(),
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
    }
    if !have_header || w == 0 || h == 0 {
        return Err("PNG: missing or empty header".into());
    }
    if w > 16384 || h > 16384 {
        return Err("PNG: image too large".into());
    }
    if interlace != 0 {
        return Err("PNG: interlaced files are not supported (re-save without interlacing)".into());
    }
    let channels: usize = match ctype {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("PNG: bad color type".into()),
    };
    let ok_depth = match ctype {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        _ => matches!(depth, 8 | 16),
    };
    if !ok_depth {
        return Err("PNG: bad bit depth".into());
    }
    if ctype == 3 && plte.is_empty() {
        return Err("PNG: palette image without PLTE".into());
    }
    let bits_pp = channels * depth as usize;
    let stride = (w as usize * bits_pp).div_ceil(8);
    let bpp = bits_pp.div_ceil(8).max(1);
    let expected = (stride + 1) * h as usize;
    let raw = inflate_zlib(&idat, expected + 1024)?;
    if raw.len() < expected {
        return Err("PNG: pixel data too short".into());
    }

    // unfilter in place into `img` (h rows of `stride`)
    let mut img = vec![0u8; stride * h as usize];
    for y in 0..h as usize {
        let f = raw[y * (stride + 1)];
        let src = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let (before, cur_and_after) = img.split_at_mut(y * stride);
        let cur = &mut cur_and_after[..stride];
        let prev: &[u8] = if y == 0 {
            &[]
        } else {
            &before[(y - 1) * stride..]
        };
        for i in 0..stride {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = if y > 0 { prev[i] } else { 0 };
            let c = if y > 0 && i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = src[i].wrapping_add(match f {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => paeth(a, b, c),
                _ => return Err("PNG: bad filter type".into()),
            });
        }
    }

    // sample extraction (scaled to 8 bits where depth != 8)
    let max = (1u32 << depth) - 1;
    let sample = |row: &[u8], idx: usize| -> u32 {
        match depth {
            8 => row[idx] as u32,
            16 => ((row[idx * 2] as u32) << 8) | row[idx * 2 + 1] as u32,
            d => {
                let per = 8 / d as usize;
                let byte = row[idx / per];
                let shift = 8 - d as usize * (idx % per + 1);
                ((byte >> shift) as u32) & max
            }
        }
    };
    let to8 = |v: u32| -> u8 {
        match depth {
            8 => v as u8,
            16 => (v >> 8) as u8,
            _ => (v * 255 / max) as u8,
        }
    };

    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let row = &img[y * stride..(y + 1) * stride];
        for x in 0..w as usize {
            let o = (y * w as usize + x) * 4;
            let px: [u8; 4] = match ctype {
                0 => {
                    let v = sample(row, x);
                    let g = to8(v);
                    let a = if trns.len() >= 2 && v == ((trns[0] as u32) << 8 | trns[1] as u32) {
                        0
                    } else {
                        255
                    };
                    [g, g, g, a]
                }
                2 => {
                    let (r, g, b) = (
                        sample(row, x * 3),
                        sample(row, x * 3 + 1),
                        sample(row, x * 3 + 2),
                    );
                    let key = trns.len() >= 6
                        && r == ((trns[0] as u32) << 8 | trns[1] as u32)
                        && g == ((trns[2] as u32) << 8 | trns[3] as u32)
                        && b == ((trns[4] as u32) << 8 | trns[5] as u32);
                    [to8(r), to8(g), to8(b), if key { 0 } else { 255 }]
                }
                3 => {
                    let i = sample(row, x) as usize;
                    let p = plte
                        .get(i * 3..i * 3 + 3)
                        .ok_or("PNG: palette index out of range")?;
                    [p[0], p[1], p[2], trns.get(i).copied().unwrap_or(255)]
                }
                4 => {
                    let g = to8(sample(row, x * 2));
                    [g, g, g, to8(sample(row, x * 2 + 1))]
                }
                _ => [
                    to8(sample(row, x * 4)),
                    to8(sample(row, x * 4 + 1)),
                    to8(sample(row, x * 4 + 2)),
                    to8(sample(row, x * 4 + 3)),
                ],
            };
            rgba[o..o + 4].copy_from_slice(&px);
        }
    }
    Ok(Decoded {
        width: w,
        height: h,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const RGBA40: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 40, 0, 0, 0, 40, 8,
        6, 0, 0, 0, 140, 254, 184, 109, 0, 0, 6, 213, 73, 68, 65, 84, 120, 218, 213, 215, 107, 108,
        147, 215, 25, 192, 241, 199, 56, 188, 220, 156, 132, 154, 0, 38, 36, 135, 0, 230, 34, 47,
        149, 44, 62, 100, 107, 123, 166, 117, 214, 134, 60, 144, 34, 180, 185, 43, 61, 31, 152, 63,
        32, 11, 84, 171, 83, 179, 142, 158, 105, 173, 181, 117, 22, 149, 34, 52, 185, 93, 123, 214,
        110, 233, 68, 51, 90, 165, 253, 16, 180, 237, 172, 107, 221, 20, 76, 2, 206, 205, 185, 157,
        220, 156, 216, 113, 156, 196, 185, 57, 33, 9, 16, 202, 101, 29, 222, 105, 114, 180, 33, 22,
        18, 40, 69, 75, 62, 252, 228, 203, 251, 90, 178, 158, 215, 127, 61, 175, 1, 0, 82, 26, 192,
        45, 3, 192, 191, 140, 0, 95, 152, 0, 254, 137, 0, 110, 154, 1, 110, 88, 0, 174, 91, 1, 174,
        21, 0, 124, 142, 1, 174, 218, 0, 166, 237, 0, 87, 10, 1, 46, 59, 0, 46, 17, 128, 41, 39,
        192, 164, 11, 96, 194, 13, 112, 177, 8, 96, 156, 2, 140, 121, 0, 146, 94, 128, 209, 98,
        128, 17, 31, 192, 48, 3, 24, 42, 1, 24, 44, 5, 72, 148, 1, 12, 148, 3, 244, 115, 128, 62,
        63, 64, 60, 0, 208, 27, 4, 136, 133, 0, 122, 4, 64, 52, 12, 16, 137, 1, 116, 39, 0, 186,
        146, 0, 97, 29, 104, 112, 75, 3, 93, 106, 177, 90, 38, 191, 96, 10, 52, 157, 180, 76, 210,
        75, 105, 210, 114, 73, 147, 86, 72, 43, 165, 85, 210, 106, 105, 141, 100, 144, 210, 165,
        12, 41, 83, 90, 43, 61, 34, 25, 165, 117, 82, 150, 180, 94, 218, 32, 109, 148, 76, 210, 38,
        41, 91, 218, 44, 229, 72, 185, 18, 146, 182, 72, 121, 210, 86, 105, 155, 180, 93, 50, 75,
        59, 164, 157, 210, 174, 148, 30, 12, 224, 209, 235, 151, 165, 244, 122, 189, 146, 166, 44,
        87, 52, 101, 133, 178, 82, 89, 165, 172, 86, 214, 40, 6, 37, 93, 201, 80, 50, 149, 181,
        202, 35, 138, 81, 89, 167, 100, 41, 235, 103, 164, 205, 76, 80, 142, 18, 64, 78, 16, 228,
        4, 33, 109, 145, 65, 112, 83, 67, 203, 111, 24, 208, 234, 235, 70, 148, 121, 205, 132, 178,
        62, 71, 104, 211, 85, 51, 66, 211, 22, 180, 253, 138, 21, 237, 190, 92, 128, 30, 189, 132,
        209, 158, 41, 27, 250, 230, 164, 29, 225, 137, 66, 244, 221, 139, 14, 180, 119, 156, 160,
        253, 99, 78, 116, 32, 233, 66, 79, 141, 186, 17, 25, 41, 66, 63, 25, 166, 232, 240, 144, 7,
        29, 29, 244, 162, 231, 18, 197, 232, 103, 3, 62, 68, 251, 25, 122, 185, 175, 4, 189, 18,
        47, 69, 175, 246, 150, 161, 19, 177, 114, 244, 90, 15, 71, 44, 234, 71, 127, 140, 4, 208,
        201, 238, 32, 122, 175, 43, 132, 62, 12, 11, 116, 186, 51, 140, 120, 71, 12, 125, 210, 158,
        64, 103, 218, 146, 168, 170, 85, 7, 102, 184, 161, 129, 150, 90, 172, 150, 64, 36, 155,
        225, 151, 255, 255, 32, 222, 84, 152, 178, 81, 49, 221, 45, 18, 57, 65, 57, 94, 0, 57, 65,
        144, 19, 132, 85, 15, 81, 222, 2, 199, 49, 92, 213, 240, 234, 105, 3, 206, 186, 98, 196,
        232, 178, 9, 239, 190, 132, 240, 158, 41, 51, 198, 147, 22, 188, 119, 194, 138, 15, 92, 44,
        192, 100, 28, 227, 195, 99, 54, 252, 92, 210, 142, 233, 104, 33, 126, 101, 196, 129, 79,
        12, 19, 204, 134, 156, 248, 228, 160, 11, 127, 152, 112, 99, 62, 80, 132, 207, 244, 83, 92,
        211, 231, 193, 34, 238, 197, 209, 222, 98, 60, 20, 243, 225, 169, 30, 134, 111, 70, 75,
        112, 90, 164, 20, 103, 116, 151, 97, 83, 87, 57, 222, 22, 230, 56, 191, 211, 143, 11, 58,
        2, 248, 201, 246, 32, 222, 215, 22, 194, 142, 86, 129, 15, 137, 48, 62, 210, 18, 195, 69,
        205, 9, 252, 82, 83, 18, 31, 111, 212, 129, 13, 166, 53, 88, 147, 90, 172, 150, 64, 36, 22,
        248, 197, 215, 31, 196, 107, 11, 110, 8, 189, 126, 131, 242, 223, 32, 102, 109, 82, 178,
        103, 220, 71, 36, 114, 130, 114, 228, 0, 114, 130, 32, 39, 8, 25, 119, 145, 53, 207, 177,
        175, 130, 192, 148, 70, 50, 39, 13, 4, 77, 24, 201, 163, 23, 77, 4, 143, 35, 178, 127, 204,
        76, 72, 210, 66, 142, 142, 90, 9, 29, 41, 32, 175, 14, 99, 194, 134, 108, 228, 189, 65, 59,
        225, 137, 66, 82, 53, 224, 32, 162, 159, 144, 190, 62, 39, 153, 138, 187, 72, 170, 215, 77,
        50, 98, 69, 36, 183, 135, 146, 252, 168, 135, 60, 17, 241, 146, 125, 221, 197, 228, 153,
        46, 31, 57, 18, 102, 228, 197, 206, 18, 114, 188, 163, 148, 188, 217, 94, 70, 78, 181, 149,
        147, 191, 181, 114, 82, 41, 252, 164, 165, 37, 64, 226, 205, 65, 50, 217, 20, 34, 183, 26,
        5, 73, 111, 8, 147, 156, 80, 140, 124, 163, 62, 65, 30, 175, 75, 146, 31, 212, 234, 192, 9,
        147, 26, 172, 77, 45, 86, 75, 32, 146, 199, 224, 216, 195, 190, 101, 154, 59, 136, 183,
        254, 39, 8, 189, 126, 179, 146, 163, 228, 62, 104, 36, 114, 98, 242, 50, 0, 200, 9, 130,
        81, 189, 190, 23, 185, 247, 113, 46, 133, 49, 141, 102, 37, 13, 116, 247, 168, 145, 226,
        17, 19, 61, 48, 140, 232, 225, 33, 51, 165, 131, 22, 122, 34, 97, 165, 39, 7, 10, 40, 239,
        199, 180, 166, 207, 70, 163, 113, 59, 157, 234, 45, 164, 105, 49, 7, 53, 245, 16, 154, 31,
        117, 210, 39, 35, 46, 234, 232, 118, 211, 35, 93, 69, 244, 165, 48, 165, 190, 78, 15, 61,
        213, 225, 165, 31, 183, 23, 211, 80, 155, 143, 198, 91, 25, 157, 22, 37, 116, 101, 75, 41,
        205, 105, 46, 163, 214, 166, 114, 250, 189, 70, 78, 15, 54, 248, 169, 59, 20, 160, 191,
        170, 15, 210, 55, 234, 66, 180, 172, 86, 208, 138, 154, 48, 109, 174, 142, 209, 68, 48, 65,
        175, 95, 72, 82, 195, 121, 29, 120, 32, 169, 193, 250, 212, 98, 181, 4, 34, 177, 195, 11,
        247, 23, 196, 235, 95, 203, 134, 152, 43, 136, 89, 72, 217, 50, 227, 43, 68, 98, 186, 45,
        146, 204, 57, 34, 249, 114, 147, 200, 9, 194, 6, 117, 238, 189, 218, 118, 151, 247, 25, 12,
        105, 108, 211, 160, 129, 237, 73, 24, 217, 254, 1, 19, 59, 220, 143, 216, 203, 125, 102,
        198, 226, 22, 118, 186, 215, 202, 106, 98, 5, 172, 175, 7, 179, 155, 81, 27, 91, 23, 177,
        179, 252, 238, 66, 246, 253, 46, 7, 59, 20, 38, 236, 197, 78, 39, 243, 117, 184, 216, 7,
        237, 110, 86, 217, 86, 196, 34, 173, 148, 77, 11, 15, 75, 111, 241, 178, 157, 205, 197,
        236, 59, 77, 62, 118, 176, 145, 177, 231, 27, 74, 88, 113, 168, 148, 253, 185, 190, 140,
        85, 212, 149, 179, 246, 90, 206, 38, 106, 252, 108, 69, 117, 128, 229, 5, 131, 236, 177,
        11, 33, 246, 195, 243, 130, 61, 91, 21, 102, 222, 202, 24, 123, 231, 92, 130, 125, 20, 72,
        178, 166, 179, 58, 40, 129, 65, 13, 178, 83, 139, 213, 18, 136, 228, 105, 120, 254, 222,
        54, 196, 239, 238, 33, 136, 183, 30, 40, 8, 189, 62, 79, 217, 170, 108, 187, 159, 72, 114,
        231, 216, 36, 119, 70, 146, 123, 71, 36, 27, 213, 15, 93, 78, 80, 94, 46, 128, 205, 234,
        156, 133, 236, 184, 237, 57, 135, 62, 141, 163, 184, 129, 227, 94, 35, 39, 49, 19, 167, 61,
        136, 179, 168, 153, 243, 136, 133, 139, 110, 43, 159, 234, 42, 224, 25, 97, 204, 243, 59,
        109, 124, 95, 135, 157, 31, 105, 47, 228, 199, 219, 28, 252, 84, 43, 225, 149, 194, 201,
        227, 45, 46, 126, 171, 217, 205, 115, 154, 138, 248, 227, 141, 148, 31, 108, 240, 240, 99,
        33, 47, 127, 163, 190, 152, 255, 181, 206, 199, 155, 107, 25, 159, 168, 41, 225, 134, 234,
        82, 110, 9, 150, 113, 251, 133, 114, 238, 58, 207, 185, 183, 202, 207, 75, 43, 3, 60, 112,
        46, 200, 99, 129, 16, 255, 226, 172, 224, 217, 103, 194, 252, 91, 159, 197, 248, 143, 43,
        18, 252, 133, 79, 147, 252, 117, 191, 14, 252, 16, 215, 96, 75, 106, 177, 90, 2, 145, 184,
        224, 167, 11, 255, 169, 158, 111, 67, 188, 189, 64, 16, 239, 44, 16, 196, 187, 255, 9, 98,
        214, 118, 197, 60, 227, 1, 111, 183, 22, 218, 36, 27, 213, 134, 184, 61, 146, 28, 245, 227,
        151, 19, 148, 151, 112, 246, 248, 86, 245, 120, 167, 93, 146, 128, 168, 38, 182, 71, 12,
        98, 111, 183, 81, 28, 237, 50, 137, 19, 97, 36, 78, 119, 154, 133, 232, 176, 136, 171, 237,
        86, 97, 106, 43, 16, 79, 180, 98, 113, 72, 216, 196, 175, 91, 236, 226, 84, 115, 161, 168,
        110, 114, 136, 100, 35, 17, 233, 13, 78, 97, 13, 185, 196, 143, 234, 221, 226, 88, 93, 145,
        120, 187, 150, 138, 138, 26, 143, 232, 173, 246, 138, 101, 193, 98, 177, 227, 130, 79, 216,
        207, 51, 241, 108, 85, 137, 248, 109, 101, 169, 248, 203, 185, 50, 209, 22, 40, 23, 215,
        206, 114, 145, 125, 198, 47, 190, 253, 89, 64, 56, 43, 130, 226, 55, 159, 134, 196, 251,
        126, 33, 106, 63, 9, 139, 241, 143, 99, 34, 243, 31, 9, 177, 231, 163, 164, 120, 234, 239,
        58, 8, 67, 68, 3, 115, 106, 177, 90, 2, 145, 252, 28, 220, 119, 223, 16, 191, 159, 231,
        150, 233, 15, 243, 108, 136, 63, 45, 184, 33, 230, 10, 66, 175, 223, 161, 236, 84, 118, 61,
        172, 72, 118, 205, 179, 73, 238, 140, 36, 79, 69, 242, 229, 103, 228, 4, 229, 101, 157,
        221, 36, 59, 103, 222, 251, 55, 92, 129, 24, 253, 14, 50, 137, 180, 0, 0, 0, 0, 73, 69, 78,
        68, 174, 66, 96, 130,
    ];
    const PAL: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 2, 4, 3,
        0, 0, 0, 98, 68, 11, 110, 0, 0, 0, 9, 80, 76, 84, 69, 255, 0, 0, 0, 255, 0, 0, 0, 255, 45,
        74, 205, 138, 0, 0, 0, 2, 116, 82, 78, 83, 255, 128, 8, 15, 179, 106, 0, 0, 0, 16, 73, 68,
        65, 84, 120, 218, 99, 96, 84, 16, 96, 80, 18, 96, 0, 0, 1, 165, 0, 100, 85, 220, 216, 165,
        0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    #[test]
    fn decodes_rgba_with_all_filters_and_dynamic_huffman() {
        let d = decode(RGBA40).unwrap();
        assert_eq!((d.width, d.height), (40, 40));
        for y in 0..40usize {
            for x in 0..40usize {
                let o = (y * 40 + x) * 4;
                let want = [
                    (x * 6) as u8,
                    (y * 6) as u8,
                    ((x * y) & 255) as u8,
                    (255 - (x + y)) as u8,
                ];
                assert_eq!(&d.rgba[o..o + 4], &want, "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn decodes_4bit_palette_with_trns() {
        let d = decode(PAL).unwrap();
        assert_eq!((d.width, d.height), (5, 2));
        let px = |x: usize, y: usize| d.rgba[(y * 5 + x) * 4..(y * 5 + x) * 4 + 4].to_vec();
        assert_eq!(px(0, 0), [255, 0, 0, 255]);
        assert_eq!(px(1, 0), [0, 255, 0, 128]);
        assert_eq!(px(2, 0), [0, 0, 255, 255]);
        assert_eq!(px(4, 0), [0, 255, 0, 128]);
        assert_eq!(px(0, 1), [0, 0, 255, 255]);
        assert_eq!(px(4, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(b"nope").is_err());
        assert!(decode(&RGBA40[..100]).is_err());
        assert!(crate::Image::from_png(&RGBA40[..RGBA40.len() / 2]).is_err());
        assert!(crate::Image::from_png(RGBA40).is_ok());
    }

    #[test]
    fn fit_rects() {
        use crate::{ImageFit, Rect};
        let b = Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        };
        assert_eq!(ImageFit::Fill.dest(b, 10.0, 10.0), b);
        let c = ImageFit::Contain.dest(b, 10.0, 10.0);
        assert_eq!((c.x, c.y, c.w, c.h), (25.0, 0.0, 50.0, 50.0));
        let v = ImageFit::Cover.dest(b, 10.0, 10.0);
        assert_eq!((v.x, v.y, v.w, v.h), (0.0, -25.0, 100.0, 100.0));
    }
}

/// Encode straight RGBA8 as a PNG (stored, uncompressed deflate blocks: big but dependency-free,
/// fine for screenshots).
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn crc(data: &[u8], seed: u32) -> u32 {
        let mut c = !seed;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let c = crc(data, crc(kind, 0));
        out.extend_from_slice(&c.to_be_bytes());
    }
    let (w, h) = (width as usize, height as usize);
    // raw scanlines: filter byte 0 + the row
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
    }
    // zlib stream of stored blocks
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(b) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in &raw {
        s1 = (s1 + b as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    z.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod encode_tests {
    use super::*;

    #[test]
    fn encoded_png_decodes_back() {
        let (w, h) = (70u32, 9u32);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        let png = encode_rgba(w, h, &rgba);
        let d = decode(&png).expect("our own PNG decodes");
        assert_eq!((d.width, d.height), (w, h));
        assert_eq!(d.rgba, rgba);
    }
}
