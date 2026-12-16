//! Wave Editor TWE (XGworks' Job ▸ Wave Editor TWE, Twe.pdf): a sound file
//! as channels of samples with its sample size, rate and loop, read from and
//! written to WAV (loop in the "smpl" chunk) or AIFF (MARK / INST), and the
//! edits of TWE's Edit and File menus. The signal processing (resampling,
//! time stretching, pitch shifting, EQ, loop crossfade) is this program's
//! own; TWE.EXE's code is not ported.

use std::ops::Range;

/// A sound file being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub rate: u32,
    /// sample size: 8 / 16 / 24 / 32
    pub bits: u16,
    /// the file is an AIFF (else WAV)
    pub aiff: bool,
    /// channels × frames, -1.0 … 1.0
    pub ch: Vec<Vec<f32>>,
    /// loop range (start, end), end exclusive
    pub lp: Option<(usize, usize)>,
    /// Loop button: the loop plays and is saved (WAV: only then)
    pub loop_on: bool,
}

/// What Copy / Cut put on TWE's clipboard.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub rate: u32,
    pub ch: Vec<Vec<f32>>,
}

impl Clip {
    pub fn frames(&self) -> usize {
        self.ch.first().map_or(0, |c| c.len())
    }
}

impl Sound {
    /// Silence of `frames` frames.
    pub fn new(rate: u32, bits: u16, channels: usize, frames: usize) -> Sound {
        Sound { rate, bits, aiff: false, ch: vec![vec![0.0; frames]; channels.clamp(1, 2)], lp: None, loop_on: false }
    }

    pub fn frames(&self) -> usize {
        self.ch.first().map_or(0, |c| c.len())
    }

    pub fn channels(&self) -> usize {
        self.ch.len()
    }

    pub fn len_ms(&self) -> f64 {
        self.frames() as f64 * 1000.0 / self.rate.max(1) as f64
    }

    /// Bytes of sample data in the file.
    pub fn data_size(&self) -> usize {
        self.frames() * self.channels() * (self.bits as usize / 8).max(1)
    }

    /// The file's bytes (WAV or AIFF as `aiff` says).
    pub fn encode(&self) -> Vec<u8> {
        if self.aiff {
            self.to_aiff()
        } else {
            self.to_wav()
        }
    }

    /// A WAV or AIFF file.
    pub fn decode(b: &[u8]) -> Option<Sound> {
        if b.len() >= 12 && &b[0..4] == b"FORM" {
            Sound::from_aiff(b)
        } else {
            Sound::from_wav(b)
        }
    }

    /// Interleaved for playing.
    pub fn to_pcm(&self) -> crate::wave::Pcm {
        self.pcm_range(0..self.frames())
    }

    /// Interleaved frames `r`.
    pub fn pcm_range(&self, r: Range<usize>) -> crate::wave::Pcm {
        let n = self.channels();
        let r = r.start.min(self.frames())..r.end.min(self.frames());
        let mut samples = Vec::with_capacity(r.len() * n);
        for i in r {
            for c in &self.ch {
                samples.push(c[i]);
            }
        }
        crate::wave::Pcm { rate: self.rate, channels: n as u16, samples }
    }

    /// From interleaved audio.
    pub fn from_pcm(p: &crate::wave::Pcm, bits: u16) -> Sound {
        let n = p.channels.max(1) as usize;
        let mut ch = vec![Vec::with_capacity(p.frames()); n];
        for f in p.samples.chunks_exact(n) {
            for (c, &x) in ch.iter_mut().zip(f) {
                c.push(x);
            }
        }
        Sound { rate: p.rate, bits, aiff: false, ch, lp: None, loop_on: false }
    }

    // -----------------------------------------------------------------------
    // WAV
    // -----------------------------------------------------------------------

    pub fn from_wav(b: &[u8]) -> Option<Sound> {
        let pcm = crate::wave::decode_wav(b)?;
        let le16 = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let le32 = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (mut bits, mut lp) = (16u16, None);
        let mut i = 12;
        while i + 8 <= b.len() {
            let len = le32(i + 4) as usize;
            let body = i + 8;
            match &b[i..i + 4] {
                b"fmt " if len >= 16 && body + 16 <= b.len() => bits = le16(body + 14),
                // smpl: 36 bytes, then the loops (24 bytes: id, type, start, end, fraction, count)
                b"smpl" if len >= 60 && body + 60 <= b.len() && le32(body + 28) > 0 => {
                    let (s, e) = (le32(body + 36 + 8) as usize, le32(body + 36 + 12) as usize);
                    if e >= s {
                        lp = Some((s, e + 1));
                    }
                }
                _ => {}
            }
            i = body + len + (len & 1);
        }
        let mut s = Sound::from_pcm(&pcm, if matches!(bits, 8 | 16 | 24 | 32) { bits } else { 16 });
        let n = s.frames();
        s.lp = lp.map(|(a, e)| (a.min(n), e.min(n))).filter(|(a, e)| e > a);
        s.loop_on = s.lp.is_some();
        Some(s)
    }

    pub fn to_wav(&self) -> Vec<u8> {
        let ch = self.channels().max(1) as u16;
        let bytes = (self.bits / 8).max(1);
        let data = self.pcm_bytes(false);
        let smpl = self.loop_on && self.lp.is_some();
        let smpl_len = 36 + 24;
        let total = 4 + (8 + 16) + (8 + data.len() + (data.len() & 1)) + if smpl { 8 + smpl_len } else { 0 };
        let mut b = Vec::with_capacity(total + 8);
        b.extend(b"RIFF");
        b.extend((total as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(ch.to_le_bytes());
        b.extend(self.rate.to_le_bytes());
        b.extend((self.rate * ch as u32 * bytes as u32).to_le_bytes());
        b.extend((ch * bytes).to_le_bytes());
        b.extend(self.bits.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(&data);
        if data.len() & 1 == 1 {
            b.push(0);
        }
        if let (true, Some((s, e))) = (smpl, self.lp) {
            b.extend(b"smpl");
            b.extend((smpl_len as u32).to_le_bytes());
            for v in [0u32, 0, 1_000_000_000 / self.rate.max(1), 60, 0, 0, 0, 1, 0] {
                b.extend(v.to_le_bytes());
            }
            for v in [0u32, 0, s as u32, e.saturating_sub(1) as u32, 0, 0] {
                b.extend(v.to_le_bytes());
            }
        }
        b
    }

    /// The samples as integers of `bits` (WAV: little-endian, 8 bit unsigned;
    /// AIFF: big-endian, 8 bit signed).
    fn pcm_bytes(&self, aiff: bool) -> Vec<u8> {
        let bytes = (self.bits / 8).max(1) as usize;
        let mut d = Vec::with_capacity(self.frames() * self.channels() * bytes);
        for i in 0..self.frames() {
            for c in &self.ch {
                let x = c[i].clamp(-1.0, 1.0) as f64;
                match self.bits {
                    8 => {
                        let v = (x * 127.0).round() as i8;
                        d.push(if aiff { v as u8 } else { (v as i16 + 128) as u8 });
                    }
                    24 => {
                        let v = ((x * 8_388_607.0).round() as i32).to_le_bytes();
                        if aiff {
                            d.extend([v[2], v[1], v[0]]);
                        } else {
                            d.extend(&v[..3]);
                        }
                    }
                    32 => {
                        let v = (x * 2_147_483_647.0).round() as i32;
                        d.extend(if aiff { v.to_be_bytes() } else { v.to_le_bytes() });
                    }
                    _ => {
                        let v = (x * 32767.0).round() as i16;
                        d.extend(if aiff { v.to_be_bytes() } else { v.to_le_bytes() });
                    }
                }
            }
        }
        d
    }

    // -----------------------------------------------------------------------
    // AIFF
    // -----------------------------------------------------------------------

    pub fn from_aiff(b: &[u8]) -> Option<Sound> {
        if b.len() < 12 || &b[0..4] != b"FORM" || !(&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
            return None;
        }
        let be16 = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
        let be32 = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (mut comm, mut ssnd, mut marks, mut sustain) = (None, None, Vec::new(), None);
        let mut i = 12;
        while i + 8 <= b.len() {
            let len = be32(i + 4) as usize;
            let body = i + 8;
            let end = (body + len).min(b.len());
            match &b[i..i + 4] {
                b"COMM" if len >= 18 && body + 18 <= b.len() => {
                    let rate = ext_to_f64(&b[body + 8..body + 18]);
                    comm = Some((be16(body) as usize, be32(body + 2) as usize, be16(body + 6), rate));
                }
                b"SSND" if len >= 8 && body + 8 <= end => ssnd = Some(&b[body + 8 + be32(body) as usize..end]),
                b"MARK" if len >= 2 => {
                    let n = be16(body) as usize;
                    let mut p = body + 2;
                    for _ in 0..n {
                        if p + 7 > end {
                            break;
                        }
                        let (id, pos) = (be16(p), be32(p + 2) as usize);
                        let l = b[p + 6] as usize;
                        p += 6 + 1 + l + ((1 + l) & 1);
                        marks.push((id, pos));
                    }
                }
                // INST: 8 bytes of key / velocity / gain, then the sustain loop
                b"INST" if len >= 20 && body + 20 <= b.len() => sustain = Some((be16(body + 8), be16(body + 10), be16(body + 12))),
                _ => {}
            }
            i = body + len + (len & 1);
        }
        let (n, frames, bits, rate) = comm?;
        let d = ssnd?;
        let n = n.max(1);
        let bytes = (bits as usize).div_ceil(8);
        let mut ch = vec![Vec::with_capacity(frames); n];
        for (k, s) in d.chunks_exact(bytes).take(frames * n).enumerate() {
            let x = match bytes {
                1 => s[0] as i8 as f32 / 128.0,
                2 => i16::from_be_bytes([s[0], s[1]]) as f32 / 32768.0,
                3 => (i32::from_be_bytes([s[0], s[1], s[2], 0]) >> 8) as f32 / 8_388_608.0,
                4 => i32::from_be_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                _ => return None,
            };
            ch[k % n].push(x);
        }
        let mut s = Sound { rate: rate.round() as u32, bits: (bytes * 8) as u16, aiff: true, ch, lp: None, loop_on: false };
        if let Some((mode, a, e)) = sustain {
            let at = |id: u16| marks.iter().find(|m| m.0 == id).map(|m| m.1);
            if let (Some(a), Some(e)) = (at(a), at(e)) {
                let f = s.frames();
                if e.min(f) > a {
                    s.lp = Some((a, e.min(f)));
                    s.loop_on = mode != 0;
                }
            }
        }
        Some(s)
    }

    pub fn to_aiff(&self) -> Vec<u8> {
        let mut chunks: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
        let mut comm = Vec::new();
        comm.extend((self.channels() as u16).to_be_bytes());
        comm.extend((self.frames() as u32).to_be_bytes());
        comm.extend(self.bits.to_be_bytes());
        comm.extend(f64_to_ext(self.rate as f64));
        chunks.push((b"COMM", comm));
        if let Some((s, e)) = self.lp {
            let mut mark = Vec::new();
            mark.extend(2u16.to_be_bytes());
            for (id, pos, name) in [(1u16, s as u32, &b"beg loop"[..]), (2, e as u32, &b"end loop"[..])] {
                mark.extend(id.to_be_bytes());
                mark.extend(pos.to_be_bytes());
                mark.push(name.len() as u8);
                mark.extend(name);
                if (1 + name.len()) & 1 == 1 {
                    mark.push(0);
                }
            }
            chunks.push((b"MARK", mark));
            let mut inst = vec![60u8, 0, 0, 127, 1, 127, 0, 0];
            inst.extend((self.loop_on as u16).to_be_bytes());
            inst.extend(1u16.to_be_bytes());
            inst.extend(2u16.to_be_bytes());
            inst.extend([0u8; 6]);
            chunks.push((b"INST", inst));
        }
        let mut ssnd = vec![0u8; 8];
        ssnd.extend(self.pcm_bytes(true));
        chunks.push((b"SSND", ssnd));
        let mut body = b"AIFF".to_vec();
        for (id, d) in chunks {
            body.extend(id);
            body.extend((d.len() as u32).to_be_bytes());
            body.extend(&d);
            if d.len() & 1 == 1 {
                body.push(0);
            }
        }
        let mut b = b"FORM".to_vec();
        b.extend((body.len() as u32).to_be_bytes());
        b.extend(body);
        b
    }
}

/// An 80-bit IEEE extended float (AIFF's sample rate).
fn ext_to_f64(b: &[u8]) -> f64 {
    let e = (((b[0] & 0x7F) as i32) << 8) | b[1] as i32;
    let m = u64::from_be_bytes([b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9]]);
    if e == 0 && m == 0 {
        return 0.0;
    }
    let v = m as f64 * 2f64.powi(e - 16383 - 63);
    if b[0] & 0x80 != 0 {
        -v
    } else {
        v
    }
}

fn f64_to_ext(v: f64) -> [u8; 10] {
    let mut out = [0u8; 10];
    if v <= 0.0 {
        return out;
    }
    let e = v.log2().floor() as i32;
    let m = (v / 2f64.powi(e - 63)).round() as u64;
    let e = (e + 16383) as u16;
    out[..2].copy_from_slice(&e.to_be_bytes());
    out[2..].copy_from_slice(&m.to_be_bytes());
    out
}

// ---------------------------------------------------------------------------
// the Edit menu
// ---------------------------------------------------------------------------

/// Channels an edit works on: bit 0 = Ch1, bit 1 = Ch2.
pub type Mask = u8;
pub const BOTH: Mask = 3;

/// The channels of `mask` that `s` has.
fn chans(s: &Sound, mask: Mask) -> Vec<usize> {
    (0..s.channels()).filter(|c| mask & (1 << c) != 0).collect()
}

/// The clip's channel for the k-th target channel (a mono clip feeds every
/// channel; a stereo clip into one channel gives its matching side).
fn clip_ch(clip: &Clip, target: usize) -> &[f32] {
    &clip.ch[target.min(clip.ch.len().saturating_sub(1))]
}

impl Sound {
    fn clamp(&self, r: &Range<usize>) -> Range<usize> {
        let n = self.frames();
        r.start.min(n)..r.end.min(n).max(r.start.min(n))
    }

    /// Every frame of channel `c` in `r` through `f(index in r, value)`.
    pub fn map(&mut self, r: Range<usize>, mask: Mask, mut f: impl FnMut(usize, usize, f32) -> f32) {
        let r = self.clamp(&r);
        for c in chans(self, mask) {
            for (k, x) in self.ch[c][r.clone()].iter_mut().enumerate() {
                *x = f(c, k, *x);
            }
        }
    }

    pub fn copy(&self, r: Range<usize>, mask: Mask) -> Clip {
        let r = self.clamp(&r);
        Clip { rate: self.rate, ch: chans(self, mask).into_iter().map(|c| self.ch[c][r.clone()].to_vec()).collect() }
    }

    /// Clear: the frames go (all channels), the rest slides forward.
    pub fn remove(&mut self, r: Range<usize>) {
        let r = self.clamp(&r);
        for c in &mut self.ch {
            c.drain(r.clone());
        }
        self.lp = self.lp.and_then(|(a, e)| {
            let f = |p: usize| if p >= r.end { p - r.len() } else { p.min(r.start) };
            let (a, e) = (f(a), f(e));
            (e > a).then_some((a, e))
        });
    }

    /// Trim: only `r` stays.
    pub fn trim(&mut self, r: Range<usize>) {
        let r = self.clamp(&r);
        let n = self.frames();
        self.remove(r.end..n);
        self.remove(0..r.start);
    }

    fn grow(&mut self, frames: usize) {
        for c in &mut self.ch {
            if c.len() < frames {
                c.resize(frames, 0.0);
            }
        }
    }

    /// Paste: the clip over the frames from `at` (longer: the file grows).
    pub fn paste(&mut self, at: usize, clip: &Clip, mask: Mask) {
        let at = at.min(self.frames());
        self.grow(at + clip.frames());
        for (k, c) in chans(self, mask).into_iter().enumerate() {
            let src = clip_ch(clip, k);
            self.ch[c][at..at + src.len()].copy_from_slice(src);
        }
    }

    /// Insert: the clip at `at` (every channel), the rest slides back.
    pub fn insert(&mut self, at: usize, clip: &Clip) {
        let at = at.min(self.frames());
        let n = clip.frames();
        for (k, c) in self.ch.iter_mut().enumerate() {
            let src = clip_ch(clip, k);
            c.splice(at..at, src.iter().copied());
        }
        self.lp = self.lp.map(|(a, e)| (if a >= at { a + n } else { a }, if e > at { e + n } else { e }));
    }

    /// Mix: the clip added to the frames from `at`.
    pub fn mix(&mut self, at: usize, clip: &Clip, mask: Mask) {
        let at = at.min(self.frames());
        self.grow(at + clip.frames());
        for (k, c) in chans(self, mask).into_iter().enumerate() {
            for (d, s) in self.ch[c][at..].iter_mut().zip(clip_ch(clip, k)) {
                *d = (*d + s).clamp(-1.0, 1.0);
            }
        }
    }

    pub fn reverse(&mut self, r: Range<usize>, mask: Mask) {
        let r = self.clamp(&r);
        for c in chans(self, mask) {
            self.ch[c][r.clone()].reverse();
        }
    }

    pub fn invert(&mut self, r: Range<usize>, mask: Mask) {
        self.map(r, mask, |_, _, x| -x);
    }

    pub fn fade_in(&mut self, r: Range<usize>, mask: Mask) {
        let n = self.clamp(&r).len().max(1) as f32;
        self.map(r, mask, |_, k, x| x * k as f32 / n);
    }

    pub fn fade_out(&mut self, r: Range<usize>, mask: Mask) {
        let n = self.clamp(&r).len().max(1) as f32;
        self.map(r, mask, |_, k, x| x * (n - 1.0 - k as f32).max(0.0) / n);
    }

    pub fn silence(&mut self, r: Range<usize>, mask: Mask) {
        self.map(r, mask, |_, _, _| 0.0);
    }

    /// Gain… by a factor (Rate[%] / 100 or 10^(dB / 20)).
    pub fn gain(&mut self, r: Range<usize>, mask: Mask, factor: f32) {
        self.map(r, mask, |_, _, x| (x * factor).clamp(-1.0, 1.0));
    }

    /// The highest |sample| of the channels in `r`.
    pub fn peak(&self, r: Range<usize>, mask: Mask) -> f32 {
        let r = self.clamp(&r);
        chans(self, mask).into_iter().flat_map(|c| self.ch[c][r.clone()].iter()).fold(0.0f32, |m, x| m.max(x.abs()))
    }

    /// Normalize…: the peak becomes `pct` % of full scale.
    pub fn normalize(&mut self, r: Range<usize>, mask: Mask, pct: f32) {
        let pk = self.peak(r.clone(), mask);
        if pk > 0.0 {
            self.gain(r, mask, pct / 100.0 / pk);
        }
    }

    /// DC Offset…: each channel's mean (None) or a value in the file's
    /// sample units is taken off the whole file.
    pub fn dc_offset(&mut self, value: Option<f64>) {
        let full = (1u64 << (self.bits.clamp(8, 32) - 1)) as f64;
        for c in &mut self.ch {
            let off = match value {
                Some(v) => v / full,
                None => c.iter().map(|&x| x as f64).sum::<f64>() / c.len().max(1) as f64,
            } as f32;
            for x in c.iter_mut() {
                *x = (*x - off).clamp(-1.0, 1.0);
            }
        }
    }

    /// The mean of channel `c` in the file's sample units.
    pub fn dc_value(&self, c: usize) -> f64 {
        let full = (1u64 << (self.bits.clamp(8, 32) - 1)) as f64;
        self.ch.get(c).map_or(0.0, |c| c.iter().map(|&x| x as f64).sum::<f64>() / c.len().max(1) as f64 * full)
    }

    /// Selection To New: a new sound of the selection.
    pub fn selection_to_new(&self, r: Range<usize>, mask: Mask) -> Sound {
        let clip = self.copy(r, mask);
        Sound { rate: self.rate, bits: self.bits, aiff: self.aiff, ch: clip.ch, lp: None, loop_on: false }
    }

    // -----------------------------------------------------------------------
    // the File menu
    // -----------------------------------------------------------------------

    /// Add Channel: mono → stereo with a silent channel 2.
    pub fn add_channel(&mut self) {
        if self.channels() == 1 {
            let n = self.frames();
            self.ch.push(vec![0.0; n]);
        }
    }

    /// Delete Channel…: stereo → mono without channel `c`.
    pub fn delete_channel(&mut self, c: usize) {
        if self.channels() == 2 && c < 2 {
            self.ch.remove(c);
        }
    }

    pub fn swap_channels(&mut self) {
        if self.channels() == 2 {
            self.ch.swap(0, 1);
        }
    }

    /// Convert Bit Size…: the samples rounded to `bits`.
    pub fn convert_bits(&mut self, bits: u16) {
        self.bits = bits;
        let q = (1u64 << (bits.clamp(8, 32) - 1)) as f64 - 1.0;
        for c in &mut self.ch {
            for x in c.iter_mut() {
                *x = ((*x as f64 * q).round() / q) as f32;
            }
        }
    }

    /// Resample…: a new rate through a Kaiser-windowed sinc low-pass filter
    /// of `order` taps and `rejection` dB stopband.
    pub fn resample(&mut self, rate: u32, order: usize, rejection: f64) {
        if rate == self.rate || rate == 0 {
            return;
        }
        let n = self.frames();
        let out = ((n as f64) * rate as f64 / self.rate as f64).round() as usize;
        let k = Kernel::new(order, rejection, out as f64 / n.max(1) as f64);
        for c in &mut self.ch {
            *c = k.run(c, out);
        }
        let f = |p: usize| ((p as f64) * rate as f64 / self.rate as f64).round() as usize;
        self.lp = self.lp.map(|(a, e)| (f(a).min(out), f(e).min(out))).filter(|(a, e)| e > a);
        self.rate = rate;
    }
}

// ---------------------------------------------------------------------------
// sinc interpolation
// ---------------------------------------------------------------------------

fn bessel_i0(x: f64) -> f64 {
    let (mut s, mut t) = (1.0, 1.0);
    for k in 1..50 {
        t *= (x / 2.0 / k as f64).powi(2);
        s += t;
        if t < 1e-12 * s {
            break;
        }
    }
    s
}

/// A low-pass interpolation kernel for one length ratio.
struct Kernel {
    /// half width in input samples
    half: f64,
    /// cutoff in cycles per input sample
    fc: f64,
    beta: f64,
    i0b: f64,
}

impl Kernel {
    /// `ratio` = output length / input length.
    fn new(order: usize, rejection: f64, ratio: f64) -> Kernel {
        let order = order.clamp(4, 4096) as f64;
        let a = rejection.clamp(20.0, 200.0);
        let beta = if a > 50.0 { 0.1102 * (a - 8.7) } else { 0.5842 * (a - 21.0).powf(0.4) + 0.07886 * (a - 21.0) };
        let scale = ratio.min(1.0);
        // the transition band the order allows, below the (new) Nyquist
        let tw = (a - 8.0) / (2.285 * order) / (2.0 * std::f64::consts::PI);
        let fc = ((0.5 - tw / 2.0) * scale).max(0.05 * scale);
        Kernel { half: order / 2.0 / scale, fc, beta, i0b: bessel_i0(beta) }
    }

    /// `x` interpolated to `out` samples over the same span.
    fn run(&self, x: &[f32], out: usize) -> Vec<f32> {
        if x.is_empty() || out == 0 {
            return vec![0.0; out];
        }
        let step = x.len() as f64 / out as f64;
        // the window, tabulated (the Bessel function is slow)
        const TAB: usize = 2048;
        let tab: Vec<f64> = (0..=TAB).map(|i| bessel_i0(self.beta * (1.0 - (i as f64 / TAB as f64).powi(2)).max(0.0).sqrt()) / self.i0b).collect();
        let w = |u: f64| {
            let p = u.abs() * TAB as f64;
            let i = p as usize;
            if i >= TAB {
                return 0.0;
            }
            tab[i] + (tab[i + 1] - tab[i]) * (p - i as f64)
        };
        let pi = std::f64::consts::PI;
        (0..out)
            .map(|n| {
                let t = n as f64 * step;
                let lo = (t - self.half).ceil().max(0.0) as usize;
                let hi = ((t + self.half).floor() as usize).min(x.len() - 1);
                let mut s = 0.0;
                for (k, &v) in x.iter().enumerate().take(hi + 1).skip(lo) {
                    let d = t - k as f64;
                    let a = 2.0 * self.fc * d;
                    let sinc = if a.abs() < 1e-9 { 1.0 } else { (pi * a).sin() / (pi * a) };
                    s += v as f64 * 2.0 * self.fc * sinc * w(d / self.half);
                }
                s as f32
            })
            .collect()
    }
}

/// `x` brought to `out` samples (a pitch change by the length ratio).
pub fn stretch_rate(x: &[f32], out: usize) -> Vec<f32> {
    Kernel::new(32, 80.0, out as f64 / x.len().max(1) as f64).run(x, out)
}

// ---------------------------------------------------------------------------
// Time Comp / Exp, Pitch Shift (WSOLA)
// ---------------------------------------------------------------------------

/// The channels made `out` frames long without changing the pitch (waveform
/// similarity overlap-add: 50 ms Hann windows, each placed where it best
/// continues the one before).
pub fn time_stretch(x: &[Vec<f32>], out: usize, rate: u32) -> Vec<Vec<f32>> {
    let n = x.first().map_or(0, |c| c.len());
    let w = ((rate as usize / 20).max(64)) & !1;
    if n < 2 * w || out < 2 * w {
        return x.iter().map(|c| stretch_rate(c, out)).collect();
    }
    let hs = w / 2;
    let ha = hs as f64 * n as f64 / out as f64;
    let tol = (w / 4) as isize;
    let guide: Vec<f32> = (0..n).map(|i| x.iter().map(|c| c[i]).sum::<f32>() / x.len() as f32).collect();
    let win: Vec<f32> = (0..w).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / w as f32).cos()).collect();
    let mut y = vec![vec![0.0f32; out + w]; x.len()];
    let mut wsum = vec![0.0f32; out + w];
    let last = (n - w) as isize;
    let mut prev: isize = 0;
    let mut k = 0usize;
    while k * hs < out {
        let nominal = (k as f64 * ha).round() as isize;
        let pos = if k == 0 {
            0
        } else {
            // the natural continuation of the previous window
            let target = (prev + hs as isize).min(last);
            let score = |p: isize, step: usize| -> f32 { (0..hs).step_by(step).map(|i| guide[(target as usize) + i] * guide[p as usize + i]).sum() };
            let (lo, hi) = ((nominal - tol).clamp(0, last), (nominal + tol).clamp(0, last));
            let mut best = nominal.clamp(0, last);
            let mut bs = f32::MIN;
            let mut p = lo;
            while p <= hi {
                let s = score(p, 4);
                if s > bs {
                    bs = s;
                    best = p;
                }
                p += 2;
            }
            let (lo, hi) = ((best - 2).max(0), (best + 2).min(last));
            for p in lo..=hi {
                let s = score(p, 1);
                if s > bs {
                    bs = s;
                    best = p;
                }
            }
            best
        };
        let o = k * hs;
        for (c, ch) in x.iter().enumerate() {
            for i in 0..w {
                y[c][o + i] += ch[pos as usize + i] * win[i];
            }
        }
        for i in 0..w {
            wsum[o + i] += win[i];
        }
        prev = pos;
        k += 1;
    }
    for c in &mut y {
        for (v, s) in c.iter_mut().zip(&wsum) {
            if *s > 1e-3 {
                *v /= s;
            }
        }
        c.truncate(out);
    }
    y
}

impl Sound {
    /// Time Comp / Exp…: the selection (all channels) made `new_len` frames.
    pub fn time_comp(&mut self, r: Range<usize>, new_len: usize) {
        let r = self.clamp(&r);
        if r.is_empty() || new_len == 0 {
            return;
        }
        let seg: Vec<Vec<f32>> = self.ch.iter().map(|c| c[r.clone()].to_vec()).collect();
        let y = time_stretch(&seg, new_len, self.rate);
        for (c, s) in self.ch.iter_mut().zip(y) {
            c.splice(r.clone(), s);
        }
        let d = new_len as isize - r.len() as isize;
        let f = |p: usize| if p >= r.end { (p as isize + d).max(0) as usize } else { p };
        self.lp = self.lp.map(|(a, e)| (f(a), f(e))).filter(|(a, e)| e > a);
    }

    /// Pitch Shift…: the selection's pitch times `ratio`, its length kept.
    pub fn pitch_shift(&mut self, r: Range<usize>, mask: Mask, ratio: f64) {
        let r = self.clamp(&r);
        if r.len() < 2 || ratio <= 0.0 || (ratio - 1.0).abs() < 1e-6 {
            return;
        }
        let cs = chans(self, mask);
        let seg: Vec<Vec<f32>> = cs.iter().map(|&c| self.ch[c][r.clone()].to_vec()).collect();
        let long = ((r.len() as f64) * ratio).round().max(2.0) as usize;
        let y = time_stretch(&seg, long, self.rate);
        for (&c, s) in cs.iter().zip(y) {
            let s = stretch_rate(&s, r.len());
            self.ch[c][r.clone()].copy_from_slice(&s);
        }
    }
}

/// Cents of a rate ratio (Pitch Shift's two boxes).
pub fn cents(ratio: f64) -> f64 {
    1200.0 * ratio.max(1e-6).log2()
}

// ---------------------------------------------------------------------------
// EQ…
// ---------------------------------------------------------------------------

/// One band of the parametric equalizer: Q = 0 makes Low a low shelf and
/// High a high shelf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub gain: f64,
    pub freq: f64,
    pub q: f64,
}

/// Low, Mid, High as they start (all three presence filters).
pub const EQ_INIT: [Band; 3] = [Band { gain: 0.0, freq: 250.0, q: 1.0 }, Band { gain: 0.0, freq: 1000.0, q: 1.0 }, Band { gain: 0.0, freq: 4000.0, q: 1.0 }];

/// Biquad coefficients (b0 b1 b2 a1 a2, a0 = 1) of band `i` (0 Low, 1 Mid, 2 High).
pub fn biquad(i: usize, b: Band, rate: u32) -> [f64; 5] {
    let fs = rate.max(1) as f64;
    let f = b.freq.clamp(10.0, fs * 0.49);
    let a = 10f64.powf(b.gain / 40.0);
    let w = 2.0 * std::f64::consts::PI * f / fs;
    let (sn, cs) = w.sin_cos();
    let shelf = b.q <= 0.0 && i != 1;
    let (b0, b1, b2, a0, a1, a2) = if shelf {
        let al = sn / 2.0 * std::f64::consts::SQRT_2;
        let sa = 2.0 * a.sqrt() * al;
        if i == 0 {
            (a * ((a + 1.0) - (a - 1.0) * cs + sa), 2.0 * a * ((a - 1.0) - (a + 1.0) * cs), a * ((a + 1.0) - (a - 1.0) * cs - sa), (a + 1.0) + (a - 1.0) * cs + sa, -2.0 * ((a - 1.0) + (a + 1.0) * cs), (a + 1.0) + (a - 1.0) * cs - sa)
        } else {
            (a * ((a + 1.0) + (a - 1.0) * cs + sa), -2.0 * a * ((a - 1.0) + (a + 1.0) * cs), a * ((a + 1.0) + (a - 1.0) * cs - sa), (a + 1.0) - (a - 1.0) * cs + sa, 2.0 * ((a - 1.0) - (a + 1.0) * cs), (a + 1.0) - (a - 1.0) * cs - sa)
        }
    } else {
        let al = sn / (2.0 * b.q.max(0.05));
        (1.0 + al * a, -2.0 * cs, 1.0 - al * a, 1.0 + al / a, -2.0 * cs, 1.0 - al / a)
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// The equalizer's response in dB at `f` Hz (the dialog's curve).
pub fn eq_response(bands: &[Band; 3], rate: u32, f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / rate.max(1) as f64;
    let (c1, s1, c2, s2) = (w.cos(), -w.sin(), (2.0 * w).cos(), -(2.0 * w).sin());
    bands
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let [b0, b1, b2, a1, a2] = biquad(i, *b, rate);
            let (nr, ni) = (b0 + b1 * c1 + b2 * c2, b1 * s1 + b2 * s2);
            let (dr, di) = (1.0 + a1 * c1 + a2 * c2, a1 * s1 + a2 * s2);
            10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di).max(1e-30)).log10()
        })
        .sum()
}

impl Sound {
    /// EQ…: the three bands over the selection (the filters run in over the
    /// frames before it, so the selection does not start with a click).
    pub fn equalize(&mut self, r: Range<usize>, mask: Mask, bands: &[Band; 3]) {
        let r = self.clamp(&r);
        let co: Vec<[f64; 5]> = (0..3).map(|i| biquad(i, bands[i], self.rate)).collect();
        let pre = r.start.saturating_sub(self.rate as usize / 10);
        for c in chans(self, mask) {
            let mut st = [[0.0f64; 4]; 3];
            for i in pre..r.end {
                let mut v = self.ch[c][i] as f64;
                for (k, [b0, b1, b2, a1, a2]) in co.iter().enumerate() {
                    let [x1, x2, y1, y2] = st[k];
                    let y = b0 * v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
                    st[k] = [v, x1, y, y1];
                    v = y;
                }
                if i >= r.start {
                    self.ch[c][i] = (v as f32).clamp(-1.0, 1.0);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Loop Crossfade…
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Linear,
    /// gentler than linear: the crossfade keeps more level
    PlusExp,
    /// steeper: the crossfade has less level
    MinusExp,
}

fn fade(c: Curve, t: f32) -> f32 {
    match c {
        Curve::Linear => t,
        Curve::PlusExp => (t * std::f32::consts::FRAC_PI_2).sin(),
        Curve::MinusExp => t * t,
    }
}

impl Sound {
    /// Loop Crossfade…: the frames before the loop end fade into the ones
    /// before the loop start (`sustain` % of the loop), so the jump back is
    /// smooth; with `release` (Sustain + Release) the frames after the loop
    /// end also fade from the ones after the loop start into their own, so
    /// leaving the loop is smooth too.
    pub fn loop_crossfade(&mut self, sustain: f32, release: Option<f32>, curve: Curve) -> bool {
        let Some((s, e)) = self.lp else { return false };
        let len = e - s;
        let n = ((len as f32 * sustain / 100.0) as usize).min(s).min(len);
        let f = self.frames();
        for c in &mut self.ch {
            let orig = c.clone();
            for k in 0..n {
                let t = (k + 1) as f32 / n as f32;
                c[e - n + k] = orig[e - n + k] * fade(curve, 1.0 - t) + orig[s - n + k] * fade(curve, t);
            }
            if let Some(rel) = release {
                let m = ((len as f32 * rel / 100.0) as usize).min(f - e).min(len);
                for k in 0..m {
                    let t = (k + 1) as f32 / m as f32;
                    c[e + k] = orig[s + k] * fade(curve, 1.0 - t) + orig[e + k] * fade(curve, t);
                }
            }
        }
        n > 0
    }
}

// ---------------------------------------------------------------------------
// Auto Snap
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Snap {
    #[default]
    None,
    ZeroCross,
    Level,
}

impl Sound {
    /// A new start (`forward`) or end of a range moved by Auto Snap, always
    /// into the range: to the next zero crossing, or (Level) to the nearby
    /// frame with the level of `other` (the range's other end). The top
    /// selected channel decides.
    pub fn snap(&self, pos: usize, forward: bool, mode: Snap, other: Option<usize>, mask: Mask) -> usize {
        let Some(&c) = chans(self, mask).first() else { return pos };
        let x = &self.ch[c];
        let n = x.len();
        if n < 2 || pos >= n {
            return pos;
        }
        let reach = (self.rate as usize / 20).max(64);
        let idx = |k: usize| if forward { pos + k } else { pos.wrapping_sub(k) };
        match mode {
            Snap::None => pos,
            Snap::ZeroCross => {
                for k in 0..reach {
                    let (i, j) = (idx(k), idx(k + 1));
                    if i >= n || j >= n {
                        break;
                    }
                    if x[i] == 0.0 {
                        return i;
                    }
                    if (x[i] > 0.0) != (x[j] > 0.0) {
                        return if forward { j } else { i };
                    }
                }
                pos
            }
            Snap::Level => {
                let Some(o) = other.filter(|&o| o < n) else { return pos };
                let up = |i: usize| x[(i + 1).min(n - 1)] >= x[i.saturating_sub(1)];
                let (target, rising) = (x[o], up(o));
                let mut best = (f32::MAX, pos);
                for k in 0..reach {
                    let i = idx(k);
                    // never past the other end
                    if i >= n || (forward && i >= o) || (!forward && i <= o) {
                        break;
                    }
                    if up(i) != rising {
                        continue;
                    }
                    let d = (x[i] - target).abs();
                    if d < best.0 {
                        best = (d, i);
                    }
                }
                if best.0 < 0.02 {
                    best.1
                } else {
                    pos
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// New…
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initial {
    Silence,
    /// "what was left on the disk": noise
    Garbage,
    Square,
    Sawtooth,
    Triangle,
    Sine,
}

/// New…: a sound of `frames` frames, `amp` 0 … 1 of full scale, `freq` Hz.
pub fn generate(init: Initial, rate: u32, bits: u16, channels: usize, frames: usize, amp: f32, freq: f64) -> Sound {
    let mut s = Sound::new(rate, bits, channels, frames);
    let mut seed = 0x2545_F491u32;
    let per = rate.max(1) as f64 / freq.max(0.01);
    let one: Vec<f32> = (0..frames)
        .map(|i| {
            let ph = (i as f64 / per).fract();
            let v = match init {
                Initial::Silence => 0.0,
                Initial::Garbage => {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as f64 / u32::MAX as f64 * 2.0 - 1.0
                }
                Initial::Square => {
                    if ph < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                Initial::Sawtooth => 2.0 * ph - 1.0,
                Initial::Triangle => 1.0 - 4.0 * (ph - 0.5).abs(),
                Initial::Sine => (2.0 * std::f64::consts::PI * ph).sin(),
            };
            v as f32 * amp
        })
        .collect();
    for c in &mut s.ch {
        c.copy_from_slice(&one);
    }
    s.convert_bits(bits);
    s
}

// ---------------------------------------------------------------------------
// drawing
// ---------------------------------------------------------------------------

/// Min / max of every `BLOCK` frames, so a long file draws fast.
#[derive(Clone, Debug, Default)]
pub struct Peaks {
    mm: Vec<Vec<(f32, f32)>>,
}

const BLOCK: usize = 256;

impl Peaks {
    pub fn of(s: &Sound) -> Peaks {
        Peaks {
            mm: s.ch.iter().map(|c| c.chunks(BLOCK).map(|b| b.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)))).collect()).collect(),
        }
    }

    /// Min / max of channel `c` over frames `a..b`.
    pub fn range(&self, s: &Sound, c: usize, a: usize, b: usize) -> (f32, f32) {
        let x = &s.ch[c];
        let b = b.min(x.len());
        if a >= b {
            return (0.0, 0.0);
        }
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        let mut i = a;
        while i < b {
            if i % BLOCK == 0 && i + BLOCK <= b {
                if let Some(&(l, h)) = self.mm.get(c).and_then(|m| m.get(i / BLOCK)) {
                    lo = lo.min(l);
                    hi = hi.max(h);
                    i += BLOCK;
                    continue;
                }
            }
            lo = lo.min(x[i]);
            hi = hi.max(x[i]);
            i += 1;
        }
        (lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, f: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f64::consts::PI * f * i as f64 / rate as f64).sin() as f32 * 0.5).collect()
    }

    /// Zero crossings per second of a signal: twice its frequency.
    fn freq(x: &[f32], rate: u32) -> f64 {
        let z = x.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
        z as f64 / 2.0 / (x.len() as f64 / rate as f64)
    }

    #[test]
    fn wav_and_aiff_round_trip_with_loop() {
        for bits in [8u16, 16, 24, 32] {
            let mut s = generate(Initial::Sine, 22050, bits, 2, 1000, 0.5, 441.0);
            s.ch[1].iter_mut().for_each(|x| *x = -*x);
            s.lp = Some((100, 900));
            s.loop_on = true;
            let w = Sound::decode(&s.to_wav()).unwrap();
            let mut a_in = s.clone();
            a_in.aiff = true;
            let a = Sound::decode(&a_in.encode()).unwrap();
            for t in [&w, &a] {
                assert_eq!((t.rate, t.bits, t.channels(), t.frames(), t.lp, t.loop_on), (22050, bits, 2, 1000, Some((100, 900)), true), "{bits}");
                let err = t.ch.iter().flatten().zip(s.ch.iter().flatten()).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
                assert!(err < 2.0 / (1u32 << (bits - 1)) as f32, "{bits}: {err}");
            }
            assert!(a.aiff && !w.aiff);
        }
        // WAV keeps the loop only while Loop is on; AIFF keeps it off
        let mut s = generate(Initial::Silence, 8000, 16, 1, 100, 0.0, 1.0);
        s.lp = Some((10, 20));
        assert_eq!(Sound::decode(&s.to_wav()).unwrap().lp, None);
        s.aiff = true;
        let a = Sound::decode(&s.encode()).unwrap();
        assert_eq!((a.lp, a.loop_on), (Some((10, 20)), false));
        // the core's player reads the AIFF too
        assert_eq!(crate::wave::decode_wav(&s.encode()).unwrap().frames(), 100);
    }

    #[test]
    fn cut_paste_insert_mix_trim() {
        let mut s = Sound::new(1000, 16, 2, 0);
        s.ch[0] = (0..10).map(|i| i as f32 / 10.0).collect();
        s.ch[1] = vec![0.5; 10];
        s.lp = Some((6, 9));
        let clip = s.copy(2..5, BOTH);
        s.remove(2..5);
        assert_eq!(s.frames(), 7);
        assert_eq!(s.ch[0][2], 0.5);
        assert_eq!(s.lp, Some((3, 6)));
        s.insert(2, &clip);
        assert_eq!(s.ch[0][..6], [0.0, 0.1, 0.2, 0.3, 0.4, 0.5]);
        assert_eq!(s.lp, Some((6, 9)));
        // paste past the end grows the file; only channel 2 is written
        let one = s.copy(0..3, 1);
        s.paste(8, &one, 2);
        assert_eq!(s.frames(), 11);
        assert_eq!(s.ch[1][8..], [0.0, 0.1, 0.2]);
        assert_eq!(s.ch[0][10], 0.0);
        s.mix(0, &Clip { rate: 1000, ch: vec![vec![0.25; 2]] }, BOTH);
        assert_eq!((s.ch[0][1], s.ch[1][0]), (0.35, 0.75));
        s.trim(1..4);
        assert_eq!(s.frames(), 3);
        assert_eq!(s.lp, None);
        let n = s.selection_to_new(1..3, 2);
        assert_eq!((n.channels(), n.frames()), (1, 2));
    }

    #[test]
    fn levels_fades_and_channels() {
        let mut s = Sound::new(1000, 16, 1, 0);
        s.ch[0] = vec![0.2, -0.4, 0.1, 0.3];
        s.normalize(0..4, BOTH, 50.0);
        assert!((s.peak(0..4, BOTH) - 0.5).abs() < 1e-6);
        s.invert(0..4, BOTH);
        s.reverse(0..4, BOTH);
        assert!((s.ch[0][0] + 0.375).abs() < 1e-6 && (s.ch[0][2] - 0.5).abs() < 1e-6);
        s.fade_in(0..4, BOTH);
        assert_eq!(s.ch[0][0], 0.0);
        s.fade_out(0..4, BOTH);
        assert_eq!(s.ch[0][3], 0.0);
        s.ch[0] = vec![0.5; 4];
        s.dc_offset(None);
        assert!(s.ch[0].iter().all(|x| x.abs() < 1e-6));
        s.add_channel();
        s.ch[1] = vec![1.0; 4];
        s.swap_channels();
        assert_eq!(s.ch[0][0], 1.0);
        s.delete_channel(0);
        assert_eq!((s.channels(), s.ch[0][0]), (1, 0.0));
        let mut q = Sound::new(1000, 16, 1, 1);
        q.ch[0][0] = 0.3;
        q.convert_bits(8);
        assert_eq!((q.bits, q.ch[0][0]), (8, 38.0 / 127.0));
    }

    #[test]
    fn resample_keeps_the_pitch_and_scales_the_loop() {
        let mut s = Sound::new(44100, 16, 1, 0);
        s.ch[0] = sine(44100, 440.0, 44100);
        s.lp = Some((4410, 44100));
        s.resample(22050, 64, 90.0);
        assert_eq!((s.rate, s.frames(), s.lp), (22050, 22050, Some((2205, 22050))));
        assert!((freq(&s.ch[0], 22050) - 440.0).abs() < 2.0);
        assert!((s.peak(1000..21000, 1) - 0.5).abs() < 0.02);
        // a tone above the new Nyquist is filtered away
        let mut h = Sound::new(44100, 16, 1, 0);
        h.ch[0] = sine(44100, 15000.0, 8820);
        h.resample(22050, 64, 90.0);
        assert!(h.peak(200..4200, 1) < 0.01, "{}", h.peak(200..4200, 1));
    }

    #[test]
    fn time_and_pitch() {
        let rate = 22050;
        let mut s = Sound::new(rate, 16, 1, 0);
        s.ch[0] = sine(rate, 220.0, rate as usize);
        s.time_comp(0..rate as usize, rate as usize * 3 / 2);
        assert_eq!(s.frames(), rate as usize * 3 / 2);
        assert!((freq(&s.ch[0][2000..30000], rate) - 220.0).abs() < 4.0, "{}", freq(&s.ch[0][2000..30000], rate));
        let mut p = Sound::new(rate, 16, 1, 0);
        p.ch[0] = sine(rate, 220.0, rate as usize);
        p.pitch_shift(0..rate as usize, BOTH, 1.5);
        assert_eq!(p.frames(), rate as usize);
        assert!((freq(&p.ch[0][2000..20000], rate) - 330.0).abs() < 6.0, "{}", freq(&p.ch[0][2000..20000], rate));
        assert!((cents(2.0) - 1200.0).abs() < 1e-9);
    }

    #[test]
    fn eq_boosts_its_band() {
        let rate = 44100;
        let mut b = EQ_INIT;
        b[1].gain = 12.0;
        assert!((eq_response(&b, rate, 1000.0) - 12.0).abs() < 0.1);
        assert!(eq_response(&b, rate, 60.0).abs() < 1.0);
        b[0] = Band { gain: -12.0, freq: 200.0, q: 0.0 };
        assert!((eq_response(&b, rate, 30.0) + 12.0).abs() < 0.5);
        let mut s = Sound::new(rate, 16, 1, 0);
        s.ch[0] = sine(rate, 1000.0, 22050).iter().map(|x| x * 0.2).collect();
        s.equalize(0..22050, BOTH, &b);
        let pk = s.peak(5000..22050, 1);
        assert!((pk / 0.1 - 10f32.powf(12.0 / 20.0)).abs() < 0.3, "{pk}");
    }

    #[test]
    fn crossfade_snap_and_new() {
        let mut s = Sound::new(1000, 16, 1, 0);
        s.ch[0] = (0..100).map(|i| i as f32 / 100.0).collect();
        s.lp = Some((40, 80));
        assert!(s.loop_crossfade(50.0, Some(25.0), Curve::Linear));
        // the last frame before the end is (almost) the one before the start
        assert!((s.ch[0][79] - 0.39).abs() < 1e-5);
        // leaving the loop starts like the loop start, ends in the release
        assert!((s.ch[0][80] - (0.40 * 0.9 + 0.80 * 0.1)).abs() < 1e-5);
        assert!((s.ch[0][89] - 0.89).abs() < 1e-5);
        let mut z = Sound::new(1000, 16, 1, 0);
        z.ch[0] = vec![0.3, 0.2, 0.1, -0.1, -0.2, 0.2, 0.4];
        assert_eq!(z.snap(0, true, Snap::ZeroCross, None, BOTH), 3);
        assert_eq!(z.snap(6, false, Snap::ZeroCross, None, BOTH), 5);
        let mut l = Sound::new(1000, 16, 1, 0);
        l.ch[0] = vec![0.0, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0, -0.5, 0.0, 0.5, 0.9, 0.4];
        assert_eq!(l.snap(11, false, Snap::Level, Some(1), BOTH), 9);
        let g = generate(Initial::Square, 8000, 16, 2, 100, 0.5, 1000.0);
        assert_eq!(g.channels(), 2);
        assert!((g.ch[1][0] - 0.5).abs() < 1e-4 && (g.ch[1][4] + 0.5).abs() < 1e-4);
        let p = Peaks::of(&g);
        assert_eq!(p.range(&g, 0, 0, 100), (g.ch[0][4], g.ch[0][0]));
    }
}
