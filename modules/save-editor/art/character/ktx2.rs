//! KTX 2.0 files (Khronos KTX 2.0; the Data Format Descriptor of the Khronos Data Format Specification 1.3) holding a
//! game texture's mip levels unchanged: BCn passes through, so the renderer uploads the game's own blocks.
//!
//! | at | what |
//! |---|---|
//! | 0 | identifier `«KTX 20»\r\n\x1A\n` |
//! | 12 | u32 vkFormat, typeSize, pixelWidth, pixelHeight, pixelDepth 0, layerCount 0, faceCount 1, levelCount, supercompressionScheme 0 |
//! | 48 | u32 dfdByteOffset, dfdByteLength, kvdByteOffset 0, kvdByteLength 0; u64 sgdByteOffset 0, sgdByteLength 0 |
//! | 80 | level index: per level (0 = largest first) u64 byteOffset, byteLength, uncompressedByteLength |
//! | … | DFD (u32 total size, one basic descriptor block), then the level data from the smallest level to the largest, each on a multiple of lcm(block bytes, 4) |

pub const IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

/// The Vulkan format of a `keen::PixelFormat` name (the game's enum is Vulkan's numbering; this maps by name, so a
/// renumbered enum cannot change it). None: not written as KTX2 (the WebP fallback only).
pub fn vk_format(name: &str) -> Option<u32> {
    Some(match name {
        "R8G8B8A8_unorm" => 37,
        "R8G8B8A8_srgb" => 43,
        "BC1_RGB_unorm_block" => 131,
        "BC1_RGB_srgb_block" => 132,
        "BC1_RGBA_unorm_block" => 133,
        "BC1_RGBA_srgb_block" => 134,
        "BC2_unorm_block" => 135,
        "BC2_srgb_block" => 136,
        "BC3_unorm_block" => 137,
        "BC3_srgb_block" => 138,
        "BC4_unorm_block" => 139,
        "BC5_unorm_block" => 141,
        "BC7_unorm_block" => 145,
        "BC7_srgb_block" => 146,
        _ => return None,
    })
}

pub fn is_srgb(vk: u32) -> bool {
    matches!(vk, 43 | 132 | 134 | 136 | 138 | 146)
}

/// (bytes per block or texel, block width/height): BCn 4x4, RGBA8 1x1.
fn block(vk: u32) -> (u32, u32) {
    match vk {
        131..=134 | 139 => (8, 4),
        135..=138 | 141 | 145 | 146 => (16, 4),
        _ => (4, 1),
    }
}

/// The bytes of one level of `w` x `h`.
pub fn level_bytes(vk: u32, w: u32, h: u32) -> usize {
    let (bb, bd) = block(vk);
    (w.max(1).div_ceil(bd) * h.max(1).div_ceil(bd) * bb) as usize
}

const MODEL_RGBSDA: u8 = 1;
const MODEL_BC1A: u8 = 128;
const MODEL_BC2: u8 = 129;
const MODEL_BC3: u8 = 130;
const MODEL_BC4: u8 = 131;
const MODEL_BC5: u8 = 132;
const MODEL_BC7: u8 = 134;
const CH_ALPHA: u8 = 15;
/// Sample qualifier: the channel is linear even in an sRGB format (alpha).
const Q_LINEAR: u8 = 0x10;

/// The Data Format Descriptor (its u32 total size first).
fn dfd(vk: u32) -> Vec<u8> {
    let srgb = is_srgb(vk);
    // (bit offset, bit length - 1, channel, lower, upper)
    let full = u32::MAX;
    let (model, samples): (u8, Vec<(u16, u8, u8, u32, u32)>) = match vk {
        131 | 132 => (MODEL_BC1A, vec![(0, 63, 0, 0, full)]),
        133 | 134 => (MODEL_BC1A, vec![(0, 63, 1, 0, full)]),
        135 | 136 => (
            MODEL_BC2,
            vec![
                (0, 63, CH_ALPHA | if srgb { Q_LINEAR } else { 0 }, 0, full),
                (64, 63, 0, 0, full),
            ],
        ),
        137 | 138 => (
            MODEL_BC3,
            vec![
                (0, 63, CH_ALPHA | if srgb { Q_LINEAR } else { 0 }, 0, full),
                (64, 63, 0, 0, full),
            ],
        ),
        139 => (MODEL_BC4, vec![(0, 63, 0, 0, full)]),
        141 => (MODEL_BC5, vec![(0, 63, 0, 0, full), (64, 63, 1, 0, full)]),
        145 | 146 => (MODEL_BC7, vec![(0, 127, 0, 0, full)]),
        _ => (
            MODEL_RGBSDA,
            vec![
                (0, 7, 0, 0, 255),
                (8, 7, 1, 0, 255),
                (16, 7, 2, 0, 255),
                (24, 7, CH_ALPHA | if srgb { Q_LINEAR } else { 0 }, 0, 255),
            ],
        ),
    };
    let (bb, bd) = block(vk);
    let size = 24 + 16 * samples.len() as u32;
    let mut d = Vec::with_capacity(4 + size as usize);
    d.extend_from_slice(&(4 + size).to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes()); // vendorId 0 (Khronos), descriptorType 0 (basic)
    d.extend_from_slice(&(2u32 | (size << 16)).to_le_bytes()); // versionNumber 2, descriptorBlockSize
                                                               // colorModel, colorPrimaries BT709, transferFunction (2 sRGB, 1 linear), flags (straight alpha)
    d.extend_from_slice(&[model, 1, if srgb { 2 } else { 1 }, 0]);
    let dim = (bd - 1) as u8;
    d.extend_from_slice(&[dim, dim, 0, 0]);
    let mut planes = [0u8; 8];
    planes[0] = bb as u8;
    d.extend_from_slice(&planes);
    for (off, len, ch, lo, hi) in samples {
        d.extend_from_slice(&(off as u32 | (len as u32) << 16 | (ch as u32) << 24).to_le_bytes());
        d.extend_from_slice(&[0, 0, 0, 0]);
        d.extend_from_slice(&lo.to_le_bytes());
        d.extend_from_slice(&hi.to_le_bytes());
    }
    d
}

/// A KTX2 file of `levels` (level 0 = `w` x `h`, each next one half the size). None: a level has the wrong length or the
/// format is not one [`vk_format`] gives.
pub fn write(vk: u32, w: u32, h: u32, levels: &[&[u8]]) -> Option<Vec<u8>> {
    if levels.is_empty() || w == 0 || h == 0 {
        return None;
    }
    for (i, l) in levels.iter().enumerate() {
        if l.len() != level_bytes(vk, w >> i, h >> i) {
            return None;
        }
    }
    let (bb, _) = block(vk);
    let align = lcm(bb as usize, 4);
    let n = levels.len();
    let dfd = dfd(vk);
    let dfd_at = 80 + 24 * n;
    let mut at = dfd_at + dfd.len();
    let mut offs = vec![0usize; n];
    for i in (0..n).rev() {
        at = at.div_ceil(align) * align;
        offs[i] = at;
        at += levels[i].len();
    }
    let mut out = Vec::with_capacity(at);
    out.extend_from_slice(&IDENTIFIER);
    for v in [vk, 1, w, h, 0, 0, 1, n as u32, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [dfd_at as u32, dfd.len() as u32, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    for i in 0..n {
        for v in [
            offs[i] as u64,
            levels[i].len() as u64,
            levels[i].len() as u64,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out.extend_from_slice(&dfd);
    for i in (0..n).rev() {
        out.resize(offs[i], 0);
        out.extend_from_slice(levels[i]);
    }
    Some(out)
}

fn lcm(a: usize, b: usize) -> usize {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

/// Reads back (vkFormat, width, height, levels as slices): the check the tests and a renderer do.
pub fn read(b: &[u8]) -> Option<(u32, u32, u32, Vec<&[u8]>)> {
    if b.get(..12)? != IDENTIFIER {
        return None;
    }
    let u32_at = |o: usize| {
        b.get(o..o + 4)
            .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
    };
    let u64_at = |o: usize| {
        b.get(o..o + 8)
            .map(|x| u64::from_le_bytes(x.try_into().unwrap()))
    };
    let (vk, w, h, n) = (u32_at(12)?, u32_at(20)?, u32_at(24)?, u32_at(40)? as usize);
    let mut levels = Vec::with_capacity(n);
    for i in 0..n {
        let o = u64_at(80 + 24 * i)? as usize;
        let len = u64_at(88 + 24 * i)? as usize;
        levels.push(b.get(o..o + len)?);
    }
    Some((vk, w, h, levels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_levels_smallest_first_aligned_with_a_descriptor() {
        // BC7 sRGB 8x8: levels 8x8 (4 blocks), 4x4 (1), 2x2 (1), 1x1 (1)
        let l0 = vec![1u8; 64];
        let (l1, l2, l3) = (vec![2u8; 16], vec![3u8; 16], vec![4u8; 16]);
        let f = write(146, 8, 8, &[&l0, &l1, &l2, &l3]).unwrap();
        assert_eq!(&f[..12], &IDENTIFIER);
        let (vk, w, h, lv) = read(&f).unwrap();
        assert_eq!((vk, w, h, lv.len()), (146, 8, 8, 4));
        assert_eq!(lv, vec![&l0[..], &l1[..], &l2[..], &l3[..]]);
        // smallest level first in the file, every level on a 16-byte boundary (lcm(16, 4))
        let off = |i: usize| u64::from_le_bytes(f[80 + 24 * i..88 + 24 * i].try_into().unwrap());
        assert!(off(3) < off(2) && off(2) < off(1) && off(1) < off(0));
        assert!((0..4).all(|i| off(i) % 16 == 0));
        // the DFD: BC7 model 134, sRGB transfer 2, 4x4 blocks of 16 bytes, one 128-bit sample
        let dfd_at = u32::from_le_bytes(f[48..52].try_into().unwrap()) as usize;
        let d = &f[dfd_at..];
        assert_eq!(u32::from_le_bytes(d[0..4].try_into().unwrap()), 4 + 24 + 16);
        assert_eq!((d[12], d[14], d[16], d[17], d[20]), (134, 2, 3, 3, 16));
        assert_eq!(
            u32::from_le_bytes(d[28..32].try_into().unwrap()) >> 16 & 0xff,
            127
        );
        // BC5 linear: two 64-bit samples (red, green); BC1: 8-byte blocks, 8-byte alignment
        let bc5 = write(141, 4, 4, &[&[0u8; 16]]).unwrap();
        let d5 = &bc5[u32::from_le_bytes(bc5[48..52].try_into().unwrap()) as usize..];
        assert_eq!(
            (
                d5[12],
                d5[14],
                u32::from_le_bytes(d5[0..4].try_into().unwrap())
            ),
            (132, 1, 4 + 24 + 32)
        );
        let bc1 = write(131, 4, 4, &[&[9u8; 8]]).unwrap();
        assert_eq!(read(&bc1).unwrap().3, vec![&[9u8; 8][..]]);
        // a level of the wrong size or an unknown format is refused
        assert!(write(146, 8, 8, &[&l1]).is_none());
        assert!(write(146, 0, 8, &[&l0]).is_none());
        assert_eq!(vk_format("BC7_srgb_block"), Some(146));
        assert_eq!(vk_format("BC6H_ufloat_block"), None);
        assert!(is_srgb(146) && !is_srgb(141));
    }
}
