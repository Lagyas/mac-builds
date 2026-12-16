//! Voice To Score (XGworks' Vts.dll plug-in, Vts.hlp): a melody sung into a
//! WAVE block becomes MIDI notes. The dialog's parameters are the original's
//! (notes per measure 6 / 8 / 12 / 16, chromatic or the key's scale, the key
//! range of the voice, sensitivity, qualification, note-on delay), the
//! conversion is our own (the original's VtsCore.dll is not ported): YIN pitch
//! tracking on the audio taken down to ~11 kHz, notes split where the pitch
//! moves or the voice starts again, short ones dropped, the pitch folded into
//! the range, snapped to the scale, the starts put on the grid. As the
//! original's advice says, each note lasts until the next one (here: unless
//! the voice is silent for a beat or more in between).

use crate::autoarr::{self, Key};
use crate::listev::TimeMap;
use crate::wave::Pcm;
use crate::EditNote;

/// Notes per measure (radio buttons 20620..20623).
pub const GRIDS: [u32; 4] = [6, 8, 12, 16];

/// The Key Range dialog's ranges (Vts.dll 0x1000ad50): name, low, high.
pub const RANGES: [(&str, u8, u8); 6] = [
    ("Full range", 40, 84),
    ("Bass (low male voice)", 40, 64),
    ("Baritone (normal male voice)", 45, 67),
    ("Tenor (high male voice, low female)", 50, 71),
    ("Alto (female voice)", 55, 77),
    ("Soprano (high female voice)", 60, 84),
];

/// Custom range limits (the dialog's spin boxes).
pub const CUSTOM_MIN: u8 = 40;
pub const CUSTOM_MAX: u8 = 84;

#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Notes per measure: the grid of the note starts.
    pub grid: u32,
    /// false = chromatic (all notes), true = the scale of the detected key.
    pub diatonic: bool,
    pub lo: u8,
    pub hi: u8,
    /// 0 (Low) .. 100 (High): higher splits more notes.
    pub sensitivity: u8,
    /// 0 (Long) .. 100 (Short): the shortest note kept.
    pub qualification: u8,
    /// 0 (Zero) .. 100 (1 measure): note starts moved earlier before the grid.
    pub delay: u8,
}

impl Default for Params {
    /// vts.ini as XGworks installs it: 16 per measure, chromatic, full range,
    /// sliders in the middle, no delay compensation.
    fn default() -> Params {
        Params { grid: 16, diatonic: false, lo: 40, hi: 84, sensitivity: 50, qualification: 50, delay: 0 }
    }
}

/// One channel of the take: Lch / Mix / Rch (mono files: the file).
pub fn channel(p: &Pcm, which: usize) -> Vec<f32> {
    let ch = p.channels.max(1) as usize;
    if ch == 1 {
        return p.samples.clone();
    }
    p.samples
        .chunks(ch)
        .map(|f| match which {
            0 => f[0],
            2 => f[1.min(ch - 1)],
            _ => f.iter().sum::<f32>() / ch as f32,
        })
        .collect()
}

/// The format of a WAV file: rate, bits, channels.
pub fn wav_format(b: &[u8]) -> Option<(u32, u16, u16)> {
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"fmt " && i + 24 <= b.len() {
            let ch = u16::from_le_bytes([b[i + 10], b[i + 11]]);
            let rate = u32::from_le_bytes(b[i + 12..i + 16].try_into().ok()?);
            let bits = u16::from_le_bytes([b[i + 22], b[i + 23]]);
            return Some((rate, bits, ch));
        }
        i += 8 + n + (n & 1);
    }
    None
}

/// Pitch frames every 10 ms: (MIDI pitch or NaN when unvoiced, RMS level).
pub struct Track {
    pub hop_ms: f64,
    pub frames: Vec<(f32, f32)>,
}

const HOP_MS: f64 = 10.0;
/// Pitches looked for: C1 .. C6 (the voice ranges and an octave around).
const F_LO: f32 = 32.7 * 2.0; // C2
const F_HI: f32 = 1046.5; // C6

fn midi_of(f: f32) -> f32 {
    69.0 + 12.0 * (f / 440.0).log2()
}

/// YIN pitch tracking (de Cheveigné & Kawahara 2002) on the signal taken down
/// to about 11 kHz, fed piece by piece (Voice To Score R converts while the
/// take is still recording).
pub struct PitchTracker {
    d: usize,
    sr: f32,
    rate: u32,
    tau_min: usize,
    tau_max: usize,
    hop: usize,
    /// The input taken down (from the take's start).
    y: Vec<f32>,
    /// A started group of `d` input samples.
    part: (f32, usize),
    next: usize,
    dbuf: Vec<f32>,
    pub frames: Vec<(f32, f32)>,
}

impl PitchTracker {
    pub fn new(rate: u32) -> PitchTracker {
        let d = ((rate as f32 / 11025.0).round() as usize).max(1);
        let sr = rate.max(1) as f32 / d as f32;
        let tau_min = (sr / F_HI).floor().max(2.0) as usize;
        let tau_max = (sr / F_LO).ceil() as usize;
        let hop = ((sr as f64 * HOP_MS / 1000.0).round() as usize).max(1);
        PitchTracker { d, sr, rate, tau_min, tau_max, hop, y: Vec::new(), part: (0.0, 0), next: 0, dbuf: vec![0.0; tau_max + 1], frames: Vec::new() }
    }

    pub fn hop_ms(&self) -> f64 {
        self.hop as f64 * self.d as f64 * 1000.0 / self.rate.max(1) as f64
    }

    /// More mono input; the frames it completes are added.
    pub fn push(&mut self, x: &[f32]) {
        for &v in x {
            self.part.0 += v;
            self.part.1 += 1;
            if self.part.1 == self.d {
                self.y.push(self.part.0 / self.d as f32);
                self.part = (0.0, 0);
            }
        }
        let (w, tau_max, tau_min) = (self.tau_max, self.tau_max, self.tau_min);
        while self.next + w + tau_max <= self.y.len() {
            let s = &self.y[self.next..self.next + w + tau_max];
            let rms = (s[..w].iter().map(|v| v * v).sum::<f32>() / w as f32).sqrt();
            // difference function, cumulative mean normalised
            let dbuf = &mut self.dbuf;
            let mut run = 0f32;
            dbuf[0] = 1.0;
            for tau in 1..=tau_max {
                let mut acc = 0f32;
                for j in 0..w {
                    let v = s[j] - s[j + tau];
                    acc += v * v;
                }
                run += acc;
                dbuf[tau] = if run > 0.0 { acc * tau as f32 / run } else { 1.0 };
            }
            let mut pick = None;
            let mut tau = tau_min;
            while tau < tau_max {
                if dbuf[tau] < 0.15 {
                    while tau + 1 < tau_max && dbuf[tau + 1] < dbuf[tau] {
                        tau += 1;
                    }
                    pick = Some(tau);
                    break;
                }
                tau += 1;
            }
            if pick.is_none() {
                // no clear period: the best one if it is still fairly periodic
                let (bt, bv) = (tau_min..tau_max).map(|t| (t, dbuf[t])).fold((0, f32::MAX), |a, b| if b.1 < a.1 { b } else { a });
                if bv < 0.3 {
                    pick = Some(bt);
                }
            }
            let p = match pick {
                Some(t) if t > tau_min && t < tau_max => {
                    let (a, b, c) = (dbuf[t - 1], dbuf[t], dbuf[t + 1]);
                    let den = a - 2.0 * b + c;
                    let ft = if den.abs() > 1e-9 { t as f32 + 0.5 * (a - c) / den } else { t as f32 };
                    midi_of(self.sr / ft)
                }
                _ => f32::NAN,
            };
            self.frames.push((p, rms));
            self.next += self.hop;
        }
    }

    pub fn track(&self) -> Track {
        Track { hop_ms: self.hop_ms(), frames: self.frames.clone() }
    }
}

pub fn pitch_track(x: &[f32], rate: u32) -> Track {
    let mut t = PitchTracker::new(rate);
    t.push(x);
    t.track()
}

/// A note found in the take: start / end in ms from the take's start.
#[derive(Clone, Debug, PartialEq)]
pub struct Sung {
    pub on_ms: f64,
    pub off_ms: f64,
    /// The median pitch (fractional).
    pub pitch: f32,
    pub level: f32,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// How notes are cut from the pitch track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegOpts {
    /// 0 (Low) .. 100 (High): higher splits more notes.
    pub sensitivity: u8,
    /// 0 (Long) .. 100 (Short): the shortest note kept.
    pub qualification: u8,
    /// The room's noise (16-bit RMS, Voice To Score R's noise check; 0 = by
    /// the take's loudest part only).
    pub noise: u32,
}

impl Params {
    pub fn seg(&self) -> SegOpts {
        SegOpts { sensitivity: self.sensitivity, qualification: self.qualification, noise: 0 }
    }
}

/// The notes of a pitch track (before range / scale / grid).
pub fn segment(tr: &Track, p: &SegOpts) -> Vec<Sung> {
    let n = tr.frames.len();
    if n == 0 {
        return Vec::new();
    }
    let peak = tr.frames.iter().map(|f| f.1).fold(0f32, f32::max);
    // the noise gate: 40 dB under the loudest part, at least -60 dBFS, and
    // over the room's noise
    let gate = (peak * 0.01).max(0.001).max(p.noise as f32 * 1.5 / 32768.0);
    let mut pitch: Vec<f32> = tr.frames.iter().map(|&(f, r)| if r >= gate { f } else { f32::NAN }).collect();
    // median of 5 over voiced frames (removes single-frame octave jumps)
    let raw = pitch.clone();
    for i in 0..n {
        if raw[i].is_nan() {
            continue;
        }
        let mut w: Vec<f32> = raw[i.saturating_sub(2)..(i + 3).min(n)].iter().copied().filter(|v| !v.is_nan()).collect();
        pitch[i] = median(&mut w);
    }
    let s = p.sensitivity.min(100) as f32 / 100.0;
    let thr = 1.0 - 0.6 * s; // semitones away from the note that count as a move
    let need = (8.0 - 6.0 * s).round().max(1.0) as usize; // frames the move must last
    let reatt = 2.0 - 1.2 * s; // level rise (×) that starts the same pitch again
    let q = p.qualification.min(100) as f64 / 100.0;
    let min_ms = 200.0 - 160.0 * q;

    let mut out: Vec<Sung> = Vec::new();
    let mut cur: Option<(usize, Vec<f32>, f32)> = None; // start frame, pitches, max level
    let close = |cur: &mut Option<(usize, Vec<f32>, f32)>, end: usize, out: &mut Vec<Sung>| {
        if let Some((a, mut ps, lv)) = cur.take() {
            let on = a as f64 * tr.hop_ms;
            let off = end as f64 * tr.hop_ms;
            if off - on >= min_ms && !ps.is_empty() {
                out.push(Sung { on_ms: on, off_ms: off, pitch: median(&mut ps), level: lv });
            }
        }
    };
    let mut i = 0;
    while i < n {
        let f = pitch[i];
        let lv = tr.frames[i].1;
        if f.is_nan() {
            close(&mut cur, i, &mut out);
            i += 1;
            continue;
        }
        match &mut cur {
            None => cur = Some((i, vec![f], lv)),
            Some((_, ps, mx)) => {
                let centre = {
                    let mut c = ps.clone();
                    median(&mut c)
                };
                let moved = (0..need).all(|k| pitch.get(i + k).is_some_and(|v| !v.is_nan() && (v - centre).abs() > thr));
                let prev_lv = tr.frames[i.saturating_sub(3)..i].iter().map(|x| x.1).fold(f32::MAX, f32::min);
                let again = lv > prev_lv * reatt && lv > gate * 4.0 && ps.len() * tr.hop_ms as usize >= min_ms as usize;
                if moved || again {
                    close(&mut cur, i, &mut out);
                    cur = Some((i, vec![f], lv));
                } else {
                    ps.push(f);
                    *mx = mx.max(lv);
                }
            }
        }
        i += 1;
    }
    close(&mut cur, n, &mut out);
    out
}

/// The pitch folded by octaves into the range when it is outside and the
/// folded pitch fits (the range is a guide: other notes stay).
fn fold(p: f32, lo: u8, hi: u8) -> f32 {
    let (lo, hi) = (lo as f32 - 0.5, hi as f32 + 0.5);
    let mut q = p;
    while q < lo && q + 12.0 <= hi {
        q += 12.0;
    }
    while q > hi && q - 12.0 >= lo {
        q -= 12.0;
    }
    q
}

/// The result of a conversion.
#[derive(Clone, Debug)]
pub struct Conversion {
    pub notes: Vec<EditNote>,
    /// The key the notes were snapped to (diatonic only).
    pub key: Option<Key>,
}

/// Where the notes start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grid {
    /// As sung (Voice To Score R: no quantize).
    Free,
    /// n per measure (Voice To Score).
    Measure(u32),
    /// n per quarter note (Voice To Score R: 8th, triplets, 16th).
    Quarter(u32),
}

/// The pitches: every note, the key's scale where the voice is not clearly
/// off it (Voice To Score R's "prefer"), or only the key's scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scale {
    All,
    Prefer,
    Only,
}

/// How the sung notes become MIDI notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub grid: Grid,
    pub scale: Scale,
    pub lo: u8,
    pub hi: u8,
    /// 0..100 % of a measure moved earlier before the grid.
    pub delay: u8,
    /// Some = every note at this velocity.
    pub fixed_vel: Option<u8>,
    /// Octaves added to every note.
    pub octave: i8,
}

impl Params {
    pub fn placement(&self) -> Placement {
        Placement {
            grid: Grid::Measure(self.grid),
            scale: if self.diatonic { Scale::Only } else { Scale::All },
            lo: self.lo,
            hi: self.hi,
            delay: self.delay,
            fixed_vel: None,
            octave: 0,
        }
    }
}

/// The grid step at `t` (0 = free).
fn grid_at(tm: &TimeMap, g: Grid, t: u32) -> u32 {
    match g {
        Grid::Free => 0,
        Grid::Measure(n) => (tm.bar_len(t) / n.max(1)).max(1),
        Grid::Quarter(n) => (tm.ppqn / n.max(1)).max(1),
    }
}

/// The sung notes put into the song: `at` = where the take's 0 ms is.
pub fn place(sung: &[Sung], at: u32, tm: &TimeMap, p: &Params) -> Conversion {
    place_with(sung, at, tm, &p.placement())
}

pub fn place_with(sung: &[Sung], at: u32, tm: &TimeMap, p: &Placement) -> Conversion {
    let t0 = tm.to_ms(at);
    let tick = |ms: f64| tm.from_ms(t0 + ms);
    let peak = sung.iter().map(|s| s.level).fold(0f32, f32::max).max(1e-6);
    let mut v: Vec<(u32, u32, f32, u8)> = sung
        .iter()
        .map(|s| {
            let db = 20.0 * (s.level / peak).max(1e-4).log10(); // 0 .. -80
            let vel = p.fixed_vel.unwrap_or((110.0 + db * 1.5).clamp(30.0, 127.0) as u8);
            (tick(s.on_ms), tick(s.off_ms), fold(s.pitch, p.lo, p.hi), vel)
        })
        .collect();
    // the scale
    let mut key = None;
    let rounded: Vec<EditNote> = v.iter().map(|&(a, b, f, vel)| EditNote { tick: a, dur: b.saturating_sub(a).max(1), pitch: f.round().clamp(0.0, 127.0) as u8, vel }).collect();
    let pitches: Vec<u8> = if p.scale != Scale::All && !rounded.is_empty() {
        let k = autoarr::detect_key(&rounded);
        key = Some(k);
        let sc = k.scale();
        let in_sc = |x: f32| sc.contains(&((x as i32).rem_euclid(12) as u8));
        v.iter()
            .map(|&(_, _, f, _)| {
                let r = f.round();
                // "prefer": a note sung clearly on an off-scale pitch stays
                if in_sc(r) || (p.scale == Scale::Prefer && (f - r).abs() < 0.25) {
                    return r.clamp(0.0, 127.0) as u8;
                }
                // the nearer scale note above / below
                let (up, dn) = (r + 1.0, r - 1.0);
                let pick = if (f - up).abs() <= (f - dn).abs() { up } else { dn };
                let pick = if in_sc(pick) { pick } else if pick == up { dn } else { up };
                pick.clamp(0.0, 127.0) as u8
            })
            .collect()
    } else {
        rounded.iter().map(|n| n.pitch).collect()
    };
    let shift = |x: u8| (x as i32 + 12 * p.octave as i32).clamp(0, 127) as u8;
    // the grid, after the note-on delay compensation
    for (k, n) in v.iter_mut().enumerate() {
        let bar = tm.bar_len(n.0).max(1);
        let comp = (bar as u64 * p.delay.min(100) as u64 / 100) as u32;
        let t = n.0.saturating_sub(comp);
        let grid = grid_at(tm, p.grid, t);
        n.0 = if grid == 0 {
            t
        } else {
            // grid positions counted from the bar the note is in
            let (m, _, _) = tm.to_mbc(t);
            let bs = tm.from_mbc(m, 0, 0);
            bs + ((t - bs + grid / 2) / grid) * grid
        };
        n.2 = shift(pitches[k]) as f32;
    }
    // one note per grid position: the longer one
    let mut notes: Vec<(u32, u32, u8, u8)> = Vec::new();
    for &(a, b, f, vel) in &v {
        match notes.last_mut() {
            Some(l) if l.0 == a => {
                if b > l.1 {
                    *l = (a, b, f as u8, vel);
                }
            }
            _ => notes.push((a, b, f as u8, vel)),
        }
    }
    // each note lasts until the next one (not across a silence of a beat or
    // more); the last one to its own end, at least one grid step
    let mut out = Vec::new();
    for k in 0..notes.len() {
        let (a, b, f, vel) = notes[k];
        let grid = grid_at(tm, p.grid, a);
        let own = b.max(a + grid.max(1));
        let own_q = if grid == 0 { own } else { a + own.saturating_sub(a).div_ceil(grid) * grid };
        let end = match notes.get(k + 1) {
            Some(nx) if nx.0 <= own + tm.beat_len(own) => nx.0,
            Some(nx) => own_q.min(nx.0),
            None => own_q,
        };
        out.push(EditNote { tick: a, dur: end.saturating_sub(a).max(1), pitch: f, vel });
    }
    Conversion { notes: out, key }
}

/// The whole conversion of one channel of a take placed at `at`.
pub fn convert(x: &[f32], rate: u32, at: u32, tm: &TimeMap, p: &Params) -> Conversion {
    let tr = pitch_track(x, rate);
    let sung = segment(&tr, &p.seg());
    place(&sung, at, tm, p)
}

/// Voice To Score R's tempo check: the tempo of taps (ms), 20..300.
pub fn tap_tempo(taps_ms: &[f64]) -> Option<u32> {
    let n = taps_ms.len();
    if n < 3 {
        return None;
    }
    // the last 8 intervals, the median one
    let mut iv: Vec<f32> = taps_ms.windows(2).rev().take(8).map(|w| (w[1] - w[0]) as f32).filter(|d| *d > 150.0 && *d < 3000.0).collect();
    if iv.len() < 2 {
        return None;
    }
    let m = median(&mut iv);
    Some(((60000.0 / m).round() as u32).clamp(20, 300))
}

/// The room's noise as Voice To Score R shows it: 16-bit RMS of the input.
pub fn noise_level(x: &[f32]) -> u32 {
    if x.is_empty() {
        return 0;
    }
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    ((rms * 32768.0).round() as u32).clamp(1, 32767)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hz(m: f32) -> f32 {
        440.0 * 2f32.powf((m - 69.0) / 12.0)
    }

    /// A sung line: (MIDI pitch or 0 = silence, ms), a voice-like tone with
    /// a few harmonics and a little vibrato.
    fn sing(rate: u32, line: &[(f32, f64)]) -> Vec<f32> {
        let mut out = Vec::new();
        let mut ph = 0f32;
        let mut t = 0f32;
        for &(m, ms) in line {
            let n = (ms * rate as f64 / 1000.0) as usize;
            for _ in 0..n {
                t += 1.0 / rate as f32;
                if m == 0.0 {
                    out.push(0.0);
                    continue;
                }
                let f = hz(m) * (1.0 + 0.004 * (2.0 * std::f32::consts::PI * 5.0 * t).sin());
                ph += 2.0 * std::f32::consts::PI * f / rate as f32;
                out.push(0.5 * ph.sin() + 0.25 * (2.0 * ph).sin() + 0.12 * (3.0 * ph).sin());
            }
        }
        out
    }

    fn tm120() -> TimeMap {
        TimeMap::new(&[], 480)
    }

    #[test]
    fn finds_a_sung_scale() {
        // C D E F G as quarters at 120 bpm (500 ms), sung a bit late
        let x = sing(44100, &[(0.0, 30.0), (60.0, 480.0), (62.0, 500.0), (64.0, 500.0), (65.0, 500.0), (67.0, 450.0), (0.0, 300.0)]);
        let c = convert(&x, 44100, 1920, &tm120(), &Params::default());
        let got: Vec<(u32, u8)> = c.notes.iter().map(|n| (n.tick, n.pitch)).collect();
        assert_eq!(got, vec![(1920, 60), (2400, 62), (2880, 64), (3360, 65), (3840, 67)], "{:?}", c.notes);
        // each lasts until the next one
        assert_eq!(c.notes[0].dur, 480);
        assert!(c.notes[4].dur >= 360);
    }

    #[test]
    fn the_range_folds_octaves_and_the_scale_snaps() {
        let p = Params { lo: 60, hi: 84, diatonic: true, ..Params::default() };
        let x = sing(22050, &[(48.0, 500.0), (52.3, 500.0), (61.4, 500.0), (55.0, 500.0), (60.0, 500.0), (0.0, 200.0)]);
        let c = convert(&x, 22050, 0, &tm120(), &p);
        let ps: Vec<u8> = c.notes.iter().map(|n| n.pitch).collect();
        // 48 → 60, 52.3 → 64, 55 → 67; 61.4 is off the C major scale → 62
        assert_eq!(ps, vec![60, 64, 62, 67, 60], "{:?}", c.key);
        assert_eq!(c.key, Some(Key { tonic: 0, minor: false }));
    }

    #[test]
    fn short_blips_are_dropped_by_qualification() {
        let x = sing(44100, &[(64.0, 500.0), (72.0, 70.0), (64.0, 500.0), (0.0, 200.0)]);
        let long = convert(&x, 44100, 0, &tm120(), &Params { qualification: 0, ..Params::default() });
        assert!(long.notes.iter().all(|n| n.pitch == 64), "{:?}", long.notes);
        let short = convert(&x, 44100, 0, &tm120(), &Params { qualification: 100, ..Params::default() });
        assert!(short.notes.iter().any(|n| n.pitch == 72), "{:?}", short.notes);
    }

    #[test]
    fn silence_ends_a_note_and_grid_rounds() {
        // a note, two beats of silence, a note: the first does not run on
        let x = sing(44100, &[(67.0, 400.0), (0.0, 1100.0), (67.0, 400.0), (0.0, 200.0)]);
        let c = convert(&x, 44100, 0, &tm120(), &Params { grid: 8, ..Params::default() });
        assert_eq!(c.notes.len(), 2);
        assert_eq!(c.notes[0].tick, 0);
        assert!(c.notes[0].dur <= 480, "{:?}", c.notes);
        assert_eq!(c.notes[1].tick % 240, 0);
    }

    #[test]
    fn fed_in_pieces_is_the_same() {
        let x = sing(44100, &[(60.0, 300.0), (64.0, 300.0)]);
        let whole = pitch_track(&x, 44100);
        let mut t = PitchTracker::new(44100);
        for c in x.chunks(1000) {
            t.push(c);
        }
        assert_eq!(t.frames.len(), whole.frames.len());
        assert!(t.frames.iter().zip(&whole.frames).all(|(a, b)| (a.0.is_nan() && b.0.is_nan()) || (a.0 - b.0).abs() < 1e-3));
    }

    #[test]
    fn r_options_quantize_scale_velocity_octave() {
        let x = sing(44100, &[(0.0, 60.0), (60.0, 450.0), (61.1, 500.0), (62.0, 500.0), (64.0, 500.0), (0.0, 200.0)]);
        let tr = pitch_track(&x, 44100);
        let sung = segment(&tr, &SegOpts { sensitivity: 50, qualification: 50, noise: 200 });
        let tm = tm120();
        let base = Placement { grid: Grid::Quarter(2), scale: Scale::All, lo: 40, hi: 84, delay: 0, fixed_vel: Some(127), octave: 1 };
        let c = place_with(&sung, 0, &tm, &base);
        assert_eq!(c.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![72, 73, 74, 76]);
        assert!(c.notes.iter().all(|n| n.vel == 127 && n.tick % 240 == 0));
        // 61.1 is clearly C#: "prefer" keeps it, "only" puts it on the scale
        let pre = place_with(&sung, 0, &tm, &Placement { scale: Scale::Prefer, octave: 0, ..base });
        assert_eq!(pre.notes[1].pitch, 61);
        let only = place_with(&sung, 0, &tm, &Placement { scale: Scale::Only, octave: 0, ..base });
        assert_ne!(only.notes[1].pitch, 61);
        // free: as sung (60 ms late)
        let free = place_with(&sung, 0, &tm, &Placement { grid: Grid::Free, ..base });
        assert!(free.notes[0].tick > 0 && free.notes[0].tick % 240 != 0);
    }

    #[test]
    fn tap_tempo_and_noise() {
        let taps: Vec<f64> = (0..6).map(|k| k as f64 * 500.0).collect();
        assert_eq!(tap_tempo(&taps), Some(120));
        assert_eq!(tap_tempo(&taps[..2]), None);
        assert_eq!(noise_level(&[0.01; 100]), 328);
    }

    #[test]
    fn wav_format_reads_the_header() {
        let p = Pcm { rate: 22050, channels: 2, samples: vec![0.0; 8] };
        assert_eq!(wav_format(&crate::wave::encode_wav(&p)), Some((22050, 16, 2)));
        assert_eq!(channel(&p, 1).len(), 4);
    }
}
