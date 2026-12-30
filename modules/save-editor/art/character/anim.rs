//! `keen::JointAnimation` (the game's skeletal clip codec; a port of the reader and sampler of Kiln's MIT
//! `tools/kfc/kfc/anim.py`, docs/re/npc-internals.md: 5,461 of 5,461 clips round-trip) and the skeleton maths for the
//! creator's still pose.
//!
//! A clip (root 48 B, layout 0x6f67dedc): `u64 hierarchyHash, f32 positionFactor, positionTangent, scaleFactor`, at
//! 0x14 the segment headers `{i32 rel, u32 count}` (20 B each: `u32 offset, u16 start, end, orientation used, animated,
//! position used, animated, scale used, animated`), at 0x1c the data `{i32 rel, u32 16-byte blocks}`, at 0x24 `u16 fps,
//! frameCount, jointCount, flags` (1 = loop). In a segment each channel lists its animated tracks (u64 key masks, then
//! per track the joint and per key value + tangent as i16), its constant tracks (joint, value) and its default joints
//! (the skeleton's default pose); channels end on 8 bytes. Orientation keys are 4 x i16 / 32767 with tangents x 2^-17 per
//! frame; positions 3 x i16 x positionFactor, tangents x positionTangent; scales x scaleFactor, tangents x 2^-17. A
//! track is a cubic Hermite spline between the two keys around the sample time.

const ORIENT_VALUE_SCALE: f64 = 1.0 / 32767.0;
const ORIENT_TANGENT_SCALE: f64 = 1.0 / 131072.0;

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub joint: u16,
    pub mask: u64,
    /// (value, tangent) per key, raw i16.
    pub keys: Vec<(Vec<i16>, Vec<i16>)>,
}

#[derive(Debug, Clone, Default)]
pub struct Channel {
    pub animated: Vec<Track>,
    pub constant: Vec<(u16, Vec<i16>)>,
    pub default: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub start: u16,
    pub end: u16,
    pub orientation: Channel,
    pub position: Channel,
    pub scale: Channel,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub hierarchy_hash: u64,
    pub position_factor: f64,
    pub position_tangent: f64,
    pub scale_factor: f64,
    pub fps: u16,
    pub frame_count: u16,
    pub joint_count: u16,
    pub flags: u16,
    pub segments: Vec<Segment>,
}

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.o..self.o.checked_add(n)?)?;
        self.o += n;
        Some(s)
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|x| u16::from_le_bytes([x[0], x[1]]))
    }
    fn i16s(&mut self, n: usize) -> Option<Vec<i16>> {
        self.take(2 * n).map(|x| {
            x.chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect()
        })
    }
    fn u64(&mut self) -> Option<u64> {
        self.take(8)
            .map(|x| u64::from_le_bytes(x.try_into().unwrap()))
    }
}

fn read_channel(
    r: &mut Rd,
    base: usize,
    used: usize,
    nonconst: usize,
    comps: usize,
) -> Option<Channel> {
    let masks = (0..nonconst)
        .map(|_| r.u64())
        .collect::<Option<Vec<u64>>>()?;
    let mut c = Channel::default();
    for mask in masks {
        let joint = r.u16()?;
        let keys = (0..mask.count_ones())
            .map(|_| Some((r.i16s(comps)?, r.i16s(comps)?)))
            .collect::<Option<Vec<_>>>()?;
        c.animated.push(Track { joint, mask, keys });
    }
    for _ in 0..used.checked_sub(nonconst)? {
        let joint = r.u16()?;
        c.constant.push((joint, r.i16s(comps)?));
    }
    let n = r.u16()? as usize;
    c.default = (0..n).map(|_| r.u16()).collect::<Option<Vec<_>>>()?;
    r.o = base + (r.o - base).div_ceil(8) * 8;
    Some(c)
}

fn i32_at(b: &[u8], o: usize) -> Option<i64> {
    b.get(o..o + 4)
        .map(|x| i32::from_le_bytes(x.try_into().unwrap()) as i64)
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4)
        .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
}
fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}
fn f32_at(b: &[u8], o: usize) -> Option<f64> {
    b.get(o..o + 4)
        .map(|x| f32::from_le_bytes(x.try_into().unwrap()) as f64)
}

/// A raw `keen::JointAnimation` resource; None when it does not hold together.
pub fn parse(raw: &[u8]) -> Option<Clip> {
    let hh = u64::from_le_bytes(raw.get(0..8)?.try_into().ok()?);
    let (pf, pt, sf) = (f32_at(raw, 8)?, f32_at(raw, 12)?, f32_at(raw, 16)?);
    let (hrel, hn) = (i32_at(raw, 0x14)?, u32_at(raw, 0x18)? as usize);
    let (drel, dn) = (i32_at(raw, 0x1c)?, u32_at(raw, 0x20)?);
    let (fps, frames, joints, flags) = (
        u16_at(raw, 0x24)?,
        u16_at(raw, 0x26)?,
        u16_at(raw, 0x28)?,
        u16_at(raw, 0x2a)?,
    );
    let hbase = usize::try_from(0x14 + hrel).ok()?;
    let dbase = if dn != 0 {
        usize::try_from(0x1c + drel).ok()?
    } else {
        0
    };
    if hn > 4096 {
        return None;
    }
    let mut segments = Vec::with_capacity(hn);
    // every segment reads its own run of the data: all of them together read no more than the resource holds (segments
    // pointed at the same bytes again would decode them over and over)
    let mut read = 0usize;
    for i in 0..hn {
        let h = hbase + i * 20;
        let off = u32_at(raw, h)? as usize;
        let v: Vec<u16> = (0..8)
            .map(|k| u16_at(raw, h + 4 + 2 * k))
            .collect::<Option<_>>()?;
        let mut r = Rd {
            b: raw,
            o: dbase.checked_add(off)?,
        };
        let start = r.o;
        let orientation = read_channel(&mut r, dbase, v[2] as usize, v[3] as usize, 4)?;
        let position = read_channel(&mut r, dbase, v[4] as usize, v[5] as usize, 3)?;
        let scale = read_channel(&mut r, dbase, v[6] as usize, v[7] as usize, 3)?;
        read = read.checked_add(r.o.checked_sub(start)?)?;
        if read > raw.len() {
            return None;
        }
        segments.push(Segment {
            start: v[0],
            end: v[1],
            orientation,
            position,
            scale,
        });
    }
    if segments.is_empty() || fps == 0 {
        return None;
    }
    Some(Clip {
        hierarchy_hash: hh,
        position_factor: pf,
        position_tangent: pt,
        scale_factor: sf,
        fps,
        frame_count: frames,
        joint_count: joints,
        flags,
        segments,
    })
}

fn hermite(v0: f64, t0: f64, v1: f64, t1: f64, u: f64, dt: f64) -> f64 {
    let (u2, u3) = (u * u, u * u * u);
    v0 * (2.0 * u3 - 3.0 * u2 + 1.0)
        + t0 * dt * (u3 - 2.0 * u2 + u)
        + v1 * (-2.0 * u3 + 3.0 * u2)
        + t1 * dt * (u3 - u2)
}

fn sample_track(
    t: &Track,
    seg_start: u16,
    f: f64,
    vscale: f64,
    tscale: f64,
    comps: usize,
) -> Option<Vec<f64>> {
    let frames: Vec<i64> = (0..64)
        .filter(|i| t.mask >> i & 1 == 1)
        .map(|i| seg_start as i64 + i)
        .collect();
    if frames.is_empty() || frames.len() != t.keys.len() {
        return None;
    }
    // the two keys around f; the game takes bits below min(f - start + 1, 63) as "at or before"
    let k = (f as i64 - seg_start as i64 + 1).min(63);
    let lo = frames
        .iter()
        .rposition(|&fr| fr - (seg_start as i64) < k)
        .unwrap_or(0);
    let hi = (lo + 1).min(frames.len() - 1);
    let (f0, f1) = (frames[lo] as f64, frames[hi] as f64);
    let dt = f1 - f0;
    let u = if dt != 0.0 { (f - f0) / dt } else { 0.0 };
    let ((v0, t0), (v1, t1)) = (&t.keys[lo], &t.keys[hi]);
    (0..comps)
        .map(|c| {
            Some(hermite(
                *v0.get(c)? as f64 * vscale,
                *t0.get(c)? as f64 * tscale,
                *v1.get(c)? as f64 * vscale,
                *t1.get(c)? as f64 * tscale,
                u,
                dt,
            ))
        })
        .collect()
}

/// A skeleton's default pose: per joint (quaternion xyzw, position, scale), parent-relative, game space.
#[derive(Debug, Clone, Default)]
pub struct DefaultPose {
    pub rot: Vec<[f64; 4]>,
    pub pos: Vec<[f64; 3]>,
    pub scl: Vec<[f64; 3]>,
}

/// The pose at frame `f` (fractional): per joint (quaternion, position, scale), game space. Joints the segment does not
/// list keep the default pose.
pub fn sample_frame(clip: &Clip, f: f64, d: &DefaultPose) -> Option<DefaultPose> {
    let fi = f as i64;
    let s = clip
        .segments
        .iter()
        .find(|s| fi < s.end as i64)
        .unwrap_or_else(|| clip.segments.last().unwrap());
    let n = clip.joint_count as usize;
    if d.rot.len() < n || d.pos.len() < n || d.scl.len() < n {
        return None;
    }
    let mut out = DefaultPose {
        rot: d.rot[..n].to_vec(),
        pos: d.pos[..n].to_vec(),
        scl: d.scl[..n].to_vec(),
    };
    let j = |x: u16| -> Option<usize> { ((x as usize) < n).then_some(x as usize) };
    for t in &s.orientation.animated {
        let q = sample_track(t, s.start, f, ORIENT_VALUE_SCALE, ORIENT_TANGENT_SCALE, 4)?;
        let m = q.iter().map(|x| x * x).sum::<f64>().sqrt();
        let m = if m > 0.0 { m } else { 1.0 };
        out.rot[j(t.joint)?] = [q[0] / m, q[1] / m, q[2] / m, q[3] / m];
    }
    for (jt, v) in &s.orientation.constant {
        out.rot[j(*jt)?] = [0, 1, 2, 3].map(|c| v[c] as f64 * ORIENT_VALUE_SCALE);
    }
    for t in &s.position.animated {
        let p = sample_track(
            t,
            s.start,
            f,
            clip.position_factor,
            clip.position_tangent,
            3,
        )?;
        out.pos[j(t.joint)?] = [p[0], p[1], p[2]];
    }
    for (jt, v) in &s.position.constant {
        out.pos[j(*jt)?] = [0, 1, 2].map(|c| v[c] as f64 * clip.position_factor);
    }
    for t in &s.scale.animated {
        let p = sample_track(t, s.start, f, clip.scale_factor, ORIENT_TANGENT_SCALE, 3)?;
        out.scl[j(t.joint)?] = [p[0], p[1], p[2]];
    }
    for (jt, v) in &s.scale.constant {
        out.scl[j(*jt)?] = [0, 1, 2].map(|c| v[c] as f64 * clip.scale_factor);
    }
    Some(out)
}

/// The pose at `time` seconds (anim.py `sample`): loops when the clip loops, else holds the last frame.
pub fn sample(clip: &Clip, time: f64, d: &DefaultPose) -> Option<DefaultPose> {
    let f = time * clip.fps as f64;
    let mut fi = f as i64;
    let mut frac = f - fi as f64;
    if clip.flags == 1 && clip.frame_count > 0 {
        fi %= clip.frame_count as i64;
    } else if clip.flags == 0 && fi >= clip.frame_count as i64 {
        fi = clip.frame_count as i64 - 1;
        frac = 0.999;
    }
    sample_frame(clip, fi as f64 + frac, d)
}

/// FNV-1a 64 over the skeleton's u32 joint name hashes (little-endian): a clip's `hierarchyHash`.
pub fn hierarchy_hash(names: &[u32]) -> u64 {
    let mut v: u64 = 0xcbf2_9ce4_8422_2325;
    for n in names {
        for b in n.to_le_bytes() {
            v = (v ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    v
}

// ---------------------------------------------------------------- matrices (row-major 4x4, f64)

pub type M4 = [[f64; 4]; 4];

pub const IDENTITY: M4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

pub fn quat_mat(q: [f64; 4]) -> [[f64; 3]; 3] {
    let [x, y, z, w] = q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// T · R · S.
pub fn trs(q: [f64; 4], t: [f64; 3], s: [f64; 3]) -> M4 {
    let r = quat_mat(q);
    let mut m = IDENTITY;
    for a in 0..3 {
        for b in 0..3 {
            m[a][b] = r[a][b] * s[b];
        }
        m[a][3] = t[a];
    }
    m
}

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut m = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            m[i][j] = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

/// Game (left-handed) ↔ right-handed: S·M·S with S = diag(-1, 1, 1, 1).
pub fn mirror(m: &M4) -> M4 {
    let s = |i: usize| if i == 0 { -1.0 } else { 1.0 };
    let mut o = *m;
    for i in 0..4 {
        for j in 0..4 {
            o[i][j] = m[i][j] * s(i) * s(j);
        }
    }
    o
}

/// Column-major 16 floats (three.js `Matrix4.fromArray`).
pub fn col_major(m: &M4) -> Vec<f32> {
    (0..16).map(|k| m[k % 4][k / 4] as f32).collect()
}

/// A quaternion mirrored on x: (x, -y, -z, w).
pub fn mirror_quat(q: [f64; 4]) -> [f64; 4] {
    [q[0], -q[1], -q[2], q[3]]
}

/// Per joint, the world matrices of a parent-relative pose (parents before children, as the game stores them; a parent
/// index that is not earlier is treated as a root).
pub fn globals(parents: &[i32], pose: &DefaultPose) -> Vec<M4> {
    let mut g: Vec<M4> = Vec::with_capacity(parents.len());
    for (i, &p) in parents.iter().enumerate() {
        let l = trs(pose.rot[i], pose.pos[i], pose.scl[i]);
        let m = if p >= 0 && (p as usize) < i {
            mul(&g[p as usize], &l)
        } else {
            l
        };
        g.push(m);
    }
    g
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One segment: orientation (1 animated joint 0 with keys at frames 0 and 4, 1 constant joint 1), position (joint 0
    /// constant), scale (all default).
    pub(crate) fn tiny_clip(hh: u64) -> Vec<u8> {
        let mut data = Vec::new();
        // orientation: masks
        data.extend_from_slice(&0b10001u64.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes()); // joint 0
        for (v, t) in [
            ([0i16, 0, 0, 32767], [0i16; 4]),
            ([0, 0, 23170, 23170], [0; 4]),
        ] {
            v.iter()
                .chain(t.iter())
                .for_each(|x| data.extend_from_slice(&x.to_le_bytes()));
        }
        data.extend_from_slice(&1u16.to_le_bytes()); // constant joint 1
        [0i16, 23170, 0, 23170]
            .iter()
            .for_each(|x| data.extend_from_slice(&x.to_le_bytes()));
        data.extend_from_slice(&0u16.to_le_bytes()); // no default joints
        while data.len() % 8 != 0 {
            data.push(0);
        }
        // position: joint 0 constant (1, 2, 3) x factor 0.01; joint 1 default
        data.extend_from_slice(&0u16.to_le_bytes());
        [100i16, 200, 300]
            .iter()
            .for_each(|x| data.extend_from_slice(&x.to_le_bytes()));
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        while data.len() % 8 != 0 {
            data.push(0);
        }
        // scale: both default
        data.extend_from_slice(&2u16.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        while data.len() % 16 != 0 {
            data.push(0);
        }
        data.extend_from_slice(&[0u8; 16]);
        let mut root = vec![0u8; 48];
        root[0..8].copy_from_slice(&hh.to_le_bytes());
        root[8..12].copy_from_slice(&0.01f32.to_le_bytes());
        root[12..16].copy_from_slice(&0.01f32.to_le_bytes());
        root[16..20].copy_from_slice(&1.0f32.to_le_bytes());
        root[0x14..0x18].copy_from_slice(&(48i32 - 0x14).to_le_bytes());
        root[0x18..0x1c].copy_from_slice(&1u32.to_le_bytes());
        let dat = 48 + 32; // header 20 B, padded to 16
        root[0x1c..0x20].copy_from_slice(&((dat - 0x1c) as i32).to_le_bytes());
        root[0x20..0x24].copy_from_slice(&((data.len() / 16) as u32).to_le_bytes());
        for (i, v) in [30u16, 5, 2, 1].iter().enumerate() {
            root[0x24 + 2 * i..0x26 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        let mut hdr = vec![0u8; 32];
        for (i, v) in [0u16, 63, 2, 1, 1, 0, 0, 0].iter().enumerate() {
            hdr[4 + 2 * i..6 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        [root, hdr, data].concat()
    }

    #[test]
    fn parses_and_samples_a_clip() {
        let raw = tiny_clip(hierarchy_hash(&[1, 2]));
        let c = parse(&raw).unwrap();
        assert_eq!(
            (
                c.fps,
                c.frame_count,
                c.joint_count,
                c.flags,
                c.segments.len()
            ),
            (30, 5, 2, 1, 1)
        );
        assert_eq!(c.hierarchy_hash, hierarchy_hash(&[1, 2]));
        let d = DefaultPose {
            rot: vec![[0.0, 0.0, 0.0, 1.0]; 2],
            pos: vec![[0.0, 0.5, 0.0]; 2],
            scl: vec![[1.0; 3]; 2],
        };
        let p = sample(&c, 0.0, &d).unwrap();
        assert!((p.rot[0][3] - 1.0).abs() < 1e-4, "frame 0 is the first key");
        assert!((p.rot[1][1] - 0.7071).abs() < 1e-3, "the constant track");
        assert!((p.pos[0][0] - 1.0).abs() < 1e-6 && (p.pos[0][2] - 3.0).abs() < 1e-6);
        assert_eq!(
            p.pos[1],
            [0.0, 0.5, 0.0],
            "a default joint keeps the default pose"
        );
        // frame 4 is the second key: 90° about z
        let p4 = sample_frame(&c, 4.0, &d).unwrap();
        assert!((p4.rot[0][2] - 0.7071).abs() < 1e-3);
        // halfway the Hermite (tangents 0) eases between them
        let p2 = sample_frame(&c, 2.0, &d).unwrap();
        assert!(p2.rot[0][2] > 0.1 && p2.rot[0][2] < 0.6);
        assert!(parse(&raw[..40]).is_none(), "a short clip is refused");
    }

    #[test]
    fn segments_that_read_the_same_bytes_again_are_refused() {
        let raw = tiny_clip(1);
        // the segment table moved to the end, the one segment listed n times (all over the same data)
        let with = |n: usize| {
            let mut r = raw.clone();
            let at = r.len();
            let first = r[48..68].to_vec();
            (0..n).for_each(|_| r.extend_from_slice(&first));
            r[0x14..0x18].copy_from_slice(&((at - 0x14) as i32).to_le_bytes());
            r[0x18..0x1c].copy_from_slice(&(n as u32).to_le_bytes());
            r
        };
        assert_eq!(parse(&with(1)).unwrap().segments.len(), 1);
        assert!(
            parse(&with(64)).is_none(),
            "64 segments over one run of data"
        );
    }

    #[test]
    fn matrices() {
        let m = trs([0.0, 0.0, 0.0, 1.0], [1.0, 2.0, 3.0], [1.0; 3]);
        let mm = mirror(&m);
        assert_eq!(mm[0][3], -1.0);
        assert_eq!(mirror(&mm), m);
        let c = col_major(&m);
        assert_eq!(&c[12..15], &[1.0, 2.0, 3.0]);
        let g = globals(
            &[-1, 0],
            &DefaultPose {
                rot: vec![[0.0, 0.0, 0.0, 1.0]; 2],
                pos: vec![[0.0, 1.0, 0.0]; 2],
                scl: vec![[1.0; 3]; 2],
            },
        );
        assert_eq!(g[1][1][3], 2.0);
        // a mirrored quaternion is the mirrored rotation
        let q = [0.1, 0.2, 0.3, (1.0f64 - 0.14).sqrt()];
        let a = mirror(&trs(q, [0.0; 3], [1.0; 3]));
        let b = trs(mirror_quat(q), [0.0; 3], [1.0; 3]);
        assert!((0..4).all(|i| (0..4).all(|j| (a[i][j] - b[i][j]).abs() < 1e-9)));
    }
}
