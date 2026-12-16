//! Plug-in ▸ Auto Arranger: chords for a melody (AA.hlp). The workflow and
//! the window follow XGworks — a mood ("曲調", 8 of them), the key detected
//! from the melody or taken from the master track's Key Signature, chord
//! candidates per 4 / 2 / 1 / ½ bar, the chosen progression written as XF
//! chord events — but the choice of chords is this program's own: XGworks
//! decides with a generated rule system (RuleUser.dll) that is not ported.
//! Style blocks are not made (XGworks' .STX styles are encrypted); style
//! blocks a song already has follow the new chords.

use crate::listev::TimeMap;
use crate::{EditNote, EditTrack, Event};

/// Notes shorter than a 32nd (gate 60 at 480 clocks) are not melody (AA.hlp).
pub const MIN_GATE_480: u32 = 60;

/// The moods of the original (aa.ini [ChordType]), in its order.
pub const MOODS: [&str; 8] = [
    "Standard",
    "Bright (major chords)",
    "Simple (three chords)",
    "Dark (minor chords)",
    "Thrilling (minor 9th chords)",
    "Jazzy (9th chords)",
    "Novel (dominant chords)",
    "Mellow (dominant 9th chords)",
];

/// A chord: root pitch class 0..11 and XF chord type 0..33.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: u8,
    pub typ: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub tonic: u8,
    pub minor: bool,
}

const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
const FLAT_NAMES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

impl Key {
    /// Keys written with flats (F, Bb … / D minor, G minor …).
    pub fn flats(&self) -> bool {
        let major = if self.minor { (self.tonic + 3) % 12 } else { self.tonic };
        matches!(major, 1 | 3 | 5 | 6 | 8 | 10)
    }

    pub fn name(&self) -> String {
        let n = if self.flats() { FLAT_NAMES } else { NAMES };
        format!("{} {}", n[self.tonic as usize % 12], if self.minor { "minor" } else { "major" })
    }

    pub fn scale(&self) -> [u8; 7] {
        let st: [u8; 7] = if self.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
        st.map(|s| (s + self.tonic) % 12)
    }
}

/// Intervals of the XF chord types (0..29; 30.. are not offered).
pub fn chord_tones(typ: u8) -> &'static [u8] {
    const T: [&[u8]; 30] = [
        &[0, 4, 7],
        &[0, 4, 7, 9],
        &[0, 4, 7, 11],
        &[0, 4, 7, 11, 6],
        &[0, 4, 7, 2],
        &[0, 4, 7, 11, 2],
        &[0, 4, 7, 9, 2],
        &[0, 4, 8],
        &[0, 3, 7],
        &[0, 3, 7, 9],
        &[0, 3, 7, 10],
        &[0, 3, 6, 10],
        &[0, 3, 7, 2],
        &[0, 3, 7, 10, 2],
        &[0, 3, 7, 10, 5],
        &[0, 3, 7, 11],
        &[0, 3, 7, 11, 2],
        &[0, 3, 6],
        &[0, 3, 6, 9],
        &[0, 4, 7, 10],
        &[0, 5, 7, 10],
        &[0, 4, 6, 10],
        &[0, 4, 7, 10, 2],
        &[0, 4, 7, 10, 6],
        &[0, 4, 7, 10, 9],
        &[0, 4, 7, 10, 1],
        &[0, 4, 7, 10, 8],
        &[0, 4, 7, 10, 3],
        &[0, 4, 8, 11],
        &[0, 4, 8, 10],
    ];
    T.get(typ as usize).copied().unwrap_or(&[0, 4, 7])
}

impl Chord {
    pub fn has(&self, pc: u8) -> bool {
        chord_tones(self.typ).iter().any(|&i| (self.root + i) % 12 == pc % 12)
    }

    /// The XF chord event's data (FF 7F 43 7B 01 cr ct 7F 7F).
    pub fn xf_data(&self, key: &Key) -> Vec<u8> {
        const SHARP: [(u8, u8); 12] = [(1, 3), (1, 4), (2, 3), (2, 4), (3, 3), (4, 3), (4, 4), (5, 3), (5, 4), (6, 3), (6, 4), (7, 3)];
        const FLAT: [(u8, u8); 12] = [(1, 3), (2, 2), (2, 3), (3, 2), (3, 3), (4, 3), (5, 2), (5, 3), (6, 2), (6, 3), (7, 2), (7, 3)];
        let (n, a) = if key.flats() { FLAT } else { SHARP }[self.root as usize % 12];
        vec![0x43, 0x7B, 0x01, a << 4 | n, self.typ, 0x7F, 0x7F]
    }

    /// The chord read back from XF chord data.
    pub fn from_xf(d: &[u8]) -> Option<Chord> {
        const NAT: [i32; 8] = [0, 0, 2, 4, 5, 7, 9, 11];
        if d.len() < 5 || d[0..3] != [0x43, 0x7B, 0x01] {
            return None;
        }
        let n = (d[3] & 0x0F) as usize;
        (1..=7).contains(&n).then(|| Chord { root: (NAT[n] + (d[3] >> 4) as i32 - 3).rem_euclid(12) as u8, typ: d[4] })
    }
}

// ---------------------------------------------------------------------------
// the melody
// ---------------------------------------------------------------------------

/// The melody of the notes: one voice (the highest of notes starting
/// together, each note cut at the next), notes shorter than a 32nd left out.
pub fn melody<'a>(notes: impl Iterator<Item = &'a EditNote>, ppqn: u32) -> Vec<EditNote> {
    let min = MIN_GATE_480 * ppqn / 480;
    let mut v: Vec<EditNote> = notes.filter(|n| n.dur >= min).cloned().collect();
    v.sort_by_key(|n| (n.tick, std::cmp::Reverse(n.pitch)));
    v.dedup_by_key(|n| n.tick);
    for k in 1..v.len() {
        let t = v[k].tick;
        let p = &mut v[k - 1];
        if p.tick + p.dur > t {
            p.dur = t - p.tick;
        }
    }
    v
}

/// The key of the melody (Krumhansl–Kessler profiles against the durations
/// of its pitch classes, the end note counting extra).
pub fn detect_key(mel: &[EditNote]) -> Key {
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut h = [0f32; 12];
    for n in mel {
        h[n.pitch as usize % 12] += n.dur as f32;
    }
    if let Some(l) = mel.last() {
        h[l.pitch as usize % 12] += l.dur.max(1) as f32 * 2.0;
    }
    let corr = |p: &[f32; 12], t: usize| {
        let (mx, mp) = (h.iter().sum::<f32>() / 12.0, p.iter().sum::<f32>() / 12.0);
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let x = h[(i + t) % 12] - mx;
            let y = p[i] - mp;
            a += x * y;
            b += x * x;
            c += y * y;
        }
        a / (b * c).sqrt().max(1e-6)
    };
    let mut best = (Key { tonic: 0, minor: false }, f32::MIN);
    for t in 0..12 {
        for (minor, p) in [(false, &MAJ), (true, &MIN)] {
            let r = corr(p, t) + if minor { -0.02 } else { 0.0 };
            if r > best.1 {
                best = (Key { tonic: t as u8, minor }, r);
            }
        }
    }
    best.0
}

/// The first Key Signature (FF 59 sf mi) of the song.
pub fn key_signature(tracks: &[EditTrack]) -> Option<Key> {
    let mut ks: Vec<(u32, i8, bool)> = tracks
        .iter()
        .flat_map(|t| &t.others)
        .filter_map(|e| match e {
            Event::Meta { t, mtype: 0x59, data } if data.len() >= 2 => Some((*t, data[0] as i8, data[1] != 0)),
            _ => None,
        })
        .collect();
    ks.sort_by_key(|k| k.0);
    let &(_, sf, minor) = ks.first()?;
    let major = (sf as i32 * 7).rem_euclid(12) as u8;
    Some(Key { tonic: if minor { (major + 9) % 12 } else { major }, minor })
}

// ---------------------------------------------------------------------------
// the chords a mood offers
// ---------------------------------------------------------------------------

/// (degree in semitones from the tonic, XF type, preference 0..1).
fn mood_chords(mood: usize, minor: bool) -> Vec<(u8, u8, f32)> {
    // XF types used: 0 maj, 1 6, 2 M7, 4 add9, 5 M7(9), 6 6(9), 8 m, 10 m7,
    // 11 m7b5, 12 madd9, 13 m7(9), 15 mM7, 16 mM7(9), 19 7, 20 7sus4,
    // 22 7(9), 24 7(13), 25 7(b9), 27 7(#9)
    if !minor {
        match mood {
            1 => vec![(0, 0, 1.0), (5, 0, 1.0), (7, 0, 0.9), (7, 19, 0.8), (2, 0, 0.6), (10, 0, 0.6), (8, 0, 0.5), (4, 0, 0.5), (0, 4, 0.6), (5, 4, 0.5), (9, 8, 0.3), (2, 8, 0.3)],
            2 => vec![(0, 0, 1.0), (5, 0, 1.0), (7, 19, 1.0), (7, 0, 0.7), (9, 8, 0.3)],
            3 => vec![(9, 8, 1.0), (2, 8, 1.0), (4, 8, 0.9), (9, 10, 0.7), (2, 10, 0.7), (4, 10, 0.6), (5, 8, 0.5), (0, 0, 0.5), (5, 0, 0.4), (7, 0, 0.4), (4, 19, 0.6), (11, 11, 0.4)],
            4 => vec![(2, 13, 1.0), (4, 13, 0.9), (9, 13, 1.0), (9, 16, 0.6), (5, 5, 0.7), (0, 5, 0.6), (7, 22, 0.5), (7, 25, 0.6), (4, 25, 0.6), (11, 11, 0.5), (0, 4, 0.4)],
            5 => vec![(0, 5, 1.0), (0, 6, 0.8), (2, 13, 1.0), (4, 13, 0.7), (5, 5, 0.9), (7, 22, 1.0), (9, 13, 0.8), (9, 22, 0.6), (2, 22, 0.6), (7, 24, 0.6), (11, 11, 0.5), (4, 10, 0.5)],
            6 => vec![(0, 19, 0.8), (5, 19, 0.9), (7, 19, 1.0), (2, 19, 0.9), (4, 19, 0.9), (9, 19, 0.9), (10, 19, 0.7), (7, 27, 0.5), (0, 0, 0.4), (2, 10, 0.4), (5, 0, 0.4)],
            7 => vec![(0, 22, 0.9), (5, 22, 1.0), (7, 22, 1.0), (2, 22, 0.8), (9, 22, 0.8), (7, 24, 0.8), (0, 24, 0.6), (2, 13, 0.6), (4, 13, 0.4), (10, 22, 0.5)],
            _ => vec![(0, 0, 1.0), (5, 0, 0.9), (7, 0, 0.9), (7, 19, 0.9), (9, 8, 0.8), (2, 8, 0.7), (4, 8, 0.5), (0, 2, 0.5), (5, 2, 0.5), (2, 10, 0.6), (9, 10, 0.5), (2, 19, 0.4), (4, 19, 0.4), (7, 20, 0.4), (11, 11, 0.2)],
        }
    } else {
        match mood {
            1 => vec![(3, 0, 1.0), (8, 0, 1.0), (10, 0, 1.0), (7, 19, 0.8), (0, 8, 0.7), (5, 8, 0.5), (5, 0, 0.5), (3, 4, 0.5)],
            2 => vec![(0, 8, 1.0), (5, 8, 1.0), (7, 19, 1.0), (7, 0, 0.5), (8, 0, 0.3)],
            3 => vec![(0, 8, 1.0), (5, 8, 1.0), (7, 8, 0.8), (0, 10, 0.7), (5, 10, 0.7), (7, 19, 0.7), (2, 11, 0.6), (3, 0, 0.4), (8, 0, 0.4), (10, 0, 0.3)],
            4 => vec![(0, 13, 1.0), (0, 16, 0.8), (5, 13, 1.0), (7, 25, 0.8), (7, 13, 0.6), (2, 11, 0.7), (3, 5, 0.6), (8, 5, 0.7), (10, 22, 0.4), (0, 12, 0.5)],
            5 => vec![(0, 13, 1.0), (5, 13, 0.9), (2, 11, 0.9), (7, 25, 0.9), (3, 5, 0.8), (8, 5, 0.8), (10, 22, 0.7), (7, 22, 0.5), (0, 16, 0.5)],
            6 => vec![(7, 19, 1.0), (0, 19, 0.7), (5, 19, 0.8), (2, 19, 0.6), (3, 19, 0.6), (8, 19, 0.8), (10, 19, 0.8), (7, 27, 0.6), (0, 8, 0.5), (5, 8, 0.4)],
            7 => vec![(7, 22, 1.0), (10, 22, 0.9), (5, 22, 0.8), (8, 22, 0.7), (0, 13, 0.7), (5, 13, 0.6), (7, 25, 0.7), (3, 5, 0.4)],
            _ => vec![(0, 8, 1.0), (5, 8, 0.9), (7, 19, 1.0), (7, 8, 0.5), (3, 0, 0.8), (8, 0, 0.8), (10, 0, 0.7), (0, 10, 0.5), (5, 10, 0.5), (2, 11, 0.5), (3, 2, 0.3), (8, 2, 0.4), (7, 20, 0.3)],
        }
    }
}

/// The chords of a mood in a key, with their preference.
pub fn palette(mood: usize, key: &Key) -> Vec<(Chord, f32)> {
    mood_chords(mood, key.minor).into_iter().map(|(d, t, p)| (Chord { root: (key.tonic + d) % 12, typ: t }, p)).collect()
}

// ---------------------------------------------------------------------------
// fitting chords to the melody
// ---------------------------------------------------------------------------

/// How well a chord fits the melody in [from, to): −1..1 (notes weighted by
/// their length in the span, more on the span's start and on beats; a
/// chord tone counts +1, a scale tone −0.35, another tone −1), None
/// without melody.
fn fit(mel: &[EditNote], from: u32, to: u32, c: &Chord, key: &Key, beat: u32) -> Option<f32> {
    let scale = key.scale();
    let (mut s, mut w) = (0f32, 0f32);
    for n in mel.iter().filter(|n| n.tick < to && n.tick + n.dur > from) {
        let len = (n.tick + n.dur).min(to) - n.tick.max(from);
        let accent = if n.tick <= from { 2.0 } else if beat > 0 && (n.tick - from) % beat == 0 { 1.4 } else { 1.0 };
        let wt = len as f32 * accent;
        let pc = n.pitch % 12;
        s += wt * if c.has(pc) { 1.0 } else if scale.contains(&pc) { -0.35 } else { -1.0 };
        w += wt;
    }
    (w > 0.0).then(|| s / w - 0.03 * (chord_tones(c.typ).len() as f32 - 3.0))
}

/// One candidate span (a block of the "recommended chords"): its chords,
/// best first, with their scores.
#[derive(Clone, Debug)]
pub struct Span {
    pub from: u32,
    pub to: u32,
    pub chords: Vec<(Chord, f32)>,
}

/// The result: the key, the progression (tick, chord) and the candidates
/// per 4 bars, 2 bars, 1 bar and ½ bar.
#[derive(Clone, Debug)]
pub struct Arrangement {
    pub key: Key,
    pub from: u32,
    pub to: u32,
    pub chords: Vec<(u32, Chord)>,
    pub levels: [Vec<Span>; 4],
}

pub const LEVELS: [&str; 4] = ["4 bars", "2 bars", "1 bar", "1/2 bar"];

/// Chords for the melody: the best path over half bars (a chord per half
/// bar, changing it cheaper on a bar, functional moves — a fifth down,
/// dominant to tonic — a little better, the tonic at the start and the end).
pub fn arrange(mel: &[EditNote], tm: &TimeMap, mood: usize, key: Key) -> Option<Arrangement> {
    let first = mel.first()?;
    let last_end = mel.iter().map(|n| n.tick + n.dur).max()?;
    // bars from the first melody bar to the bar after the last note
    let (m0, _, _) = tm.to_mbc(first.tick);
    let mut bars: Vec<u32> = vec![tm.from_mbc(m0, 1, 0)];
    while *bars.last().unwrap() < last_end {
        let b = *bars.last().unwrap();
        bars.push(b + tm.bar_len(b).max(1));
    }
    let (from, to) = (bars[0], *bars.last().unwrap());
    // units: half bars where the bar splits in two whole beats, else bars
    let mut units: Vec<(u32, u32, bool)> = Vec::new();
    for w in bars.windows(2) {
        let (b, e) = (w[0], w[1]);
        let beat = tm.beat_len(b).max(1);
        let beats = (e - b) / beat;
        if beats % 2 == 0 && beats >= 2 {
            let mid = b + beats / 2 * beat;
            units.push((b, mid, true));
            units.push((mid, e, false));
        } else {
            units.push((b, e, true));
        }
    }
    let pal = palette(mood, &key);
    let k = pal.len();
    let tonic = |c: &Chord| c.root == key.tonic && (c.has((key.tonic + if key.minor { 3 } else { 4 }) % 12));
    let dominant = |c: &Chord| c.root == (key.tonic + 7) % 12 && c.has((key.tonic + 11) % 12);
    let fits: Vec<Vec<f32>> = units.iter().map(|&(b, e, _)| pal.iter().map(|(c, p)| fit(mel, b, e, c, &key, tm.beat_len(b)).unwrap_or(0.0) + 0.12 * p).collect()).collect();
    let has_mel: Vec<bool> = units.iter().map(|&(b, e, _)| mel.iter().any(|n| n.tick < e && n.tick + n.dur > b)).collect();
    let first_u = has_mel.iter().position(|&x| x).unwrap_or(0);
    let last_u = has_mel.iter().rposition(|&x| x).unwrap_or(units.len() - 1);
    let trans = |a: usize, b: usize, bar_start: bool| -> f32 {
        if a == b {
            return 0.0;
        }
        let (ca, cb) = (pal[a].0, pal[b].0);
        let mut s = if bar_start { -0.06 } else { -0.2 };
        let iv = (cb.root as i32 - ca.root as i32).rem_euclid(12);
        if iv == 5 {
            s += 0.08;
        }
        if dominant(&ca) && tonic(&cb) {
            s += 0.1;
        }
        if ca.root == cb.root {
            s -= 0.05; // C → C7 and the like: rather keep one
        }
        s
    };
    // Viterbi
    let n = units.len();
    let mut score = vec![vec![f32::MIN; k]; n];
    let mut back = vec![vec![0usize; k]; n];
    for c in 0..k {
        score[0][c] = fits[0][c] + if first_u == 0 && tonic(&pal[c].0) { 0.15 } else { 0.0 };
    }
    for u in 1..n {
        for c in 0..k {
            let mut best = (f32::MIN, 0);
            for p in 0..k {
                let v = score[u - 1][p] + trans(p, c, units[u].2);
                if v > best.0 {
                    best = (v, p);
                }
            }
            let mut bonus = 0.0;
            if u == first_u && tonic(&pal[c].0) {
                bonus += 0.15;
            }
            if u == last_u && tonic(&pal[c].0) {
                bonus += 0.3;
            }
            score[u][c] = best.0 + fits[u][c] + bonus;
            back[u][c] = best.1;
        }
    }
    let mut path = vec![0usize; n];
    path[n - 1] = (0..k).max_by(|&a, &b| score[n - 1][a].total_cmp(&score[n - 1][b])).unwrap_or(0);
    for u in (1..n).rev() {
        path[u - 1] = back[u][path[u]];
    }
    // no chord before the melody starts (an upbeat), from its first unit on
    let mut chords: Vec<(u32, Chord)> = Vec::new();
    for u in first_u..n {
        let c = pal[path[u]].0;
        if chords.last().map(|x| x.1) != Some(c) {
            chords.push((units[u].0, c));
        }
    }
    // candidates per level
    let mut levels: [Vec<Span>; 4] = Default::default();
    for (li, bars_per) in [8usize, 4, 2, 1].into_iter().enumerate() {
        // in half-bar units where bars split, else whole bars for "½"
        let mut spans: Vec<(u32, u32)> = Vec::new();
        if li < 3 {
            let step = bars_per / 2;
            let mut i = 0;
            while i + 1 < bars.len() {
                let j = (i + step).min(bars.len() - 1);
                spans.push((bars[i], bars[j]));
                i = j;
            }
        } else {
            spans = units.iter().map(|&(b, e, _)| (b, e)).collect();
        }
        for (b, e) in spans {
            let mut list: Vec<(Chord, f32)> = pal.iter().filter_map(|(c, p)| fit(mel, b, e, c, &key, tm.beat_len(b)).map(|f| (*c, f + 0.12 * p))).collect();
            if list.is_empty() {
                continue;
            }
            list.sort_by(|a, b| b.1.total_cmp(&a.1));
            list.truncate(6);
            levels[li].push(Span { from: b, to: e, chords: list });
        }
    }
    Some(Arrangement { key, from, to, chords, levels })
}

/// The XF chords of the song in [from, to): (tick, chord).
pub fn song_chords(tracks: &[EditTrack], from: u32, to: u32) -> Vec<(u32, Chord)> {
    let mut v: Vec<(u32, Chord)> = tracks
        .iter()
        .flat_map(|t| &t.others)
        .filter_map(|e| match e {
            Event::Meta { t, mtype: 0x7F, data } if *t >= from && *t < to => Chord::from_xf(data).map(|c| (*t, c)),
            _ => None,
        })
        .collect();
    v.sort_by_key(|c| c.0);
    v
}

/// The chord sounding at `tick` (the last XF chord at or before it).
pub fn chord_at(tracks: &[EditTrack], tick: u32) -> Option<Chord> {
    song_chords(tracks, 0, tick + 1).last().map(|c| c.1)
}

/// Replace the XF chords in [from, to) of every track with `chords` on the
/// master track; the chord sounding at `to` before goes on there again
/// unless one is at `to` already. Returns the chords written.
pub fn write_chords(tracks: &mut [EditTrack], master: usize, from: u32, to: u32, chords: &[(u32, Chord)], key: &Key) -> usize {
    let after = chord_at(tracks, to.saturating_sub(1));
    let at_to = song_chords(tracks, to, to + 1).len();
    for t in tracks.iter_mut() {
        t.others.retain(|e| !matches!(e, Event::Meta { t, mtype: 0x7F, data } if *t >= from && *t < to && Chord::from_xf(data).is_some()));
    }
    let Some(m) = tracks.get_mut(master) else { return 0 };
    let mut n = 0;
    for (t, c) in chords.iter().filter(|c| c.0 >= from && c.0 < to) {
        m.others.push(Event::Meta { t: *t, mtype: 0x7F, data: c.xf_data(key) });
        n += 1;
    }
    if let (Some(a), 0) = (after, at_to) {
        if chords.last().map(|c| c.1) != Some(a) && to > from {
            m.others.push(Event::Meta { t: to, mtype: 0x7F, data: a.xf_data(key) });
        }
    }
    m.others.sort_by_key(|e| e.t());
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(t: u32, d: u32, p: u8) -> EditNote {
        EditNote { tick: t, dur: d, pitch: p, vel: 100 }
    }

    /// "Twinkle twinkle": C C G G A A G- | F F E E D D C-
    fn twinkle() -> Vec<EditNote> {
        let ps = [60, 60, 67, 67, 69, 69, 67, 67, 65, 65, 64, 64, 62, 62, 60, 60];
        ps.iter().enumerate().map(|(i, &p)| note(i as u32 * 480, 470, p)).collect()
    }

    #[test]
    fn key_and_chords() {
        let mel = melody(twinkle().iter(), 480);
        assert_eq!(detect_key(&mel), Key { tonic: 0, minor: false });
        let tm = TimeMap::new(&[], 480);
        let a = arrange(&mel, &tm, 0, Key { tonic: 0, minor: false }).unwrap();
        assert_eq!((a.from, a.to), (0, 4 * 1920));
        // starts and ends on C, the "A A" half bar under F (or Am), "F F" under F
        assert_eq!(a.chords[0], (0, Chord { root: 0, typ: 0 }));
        assert_eq!(a.chords.last().unwrap().1.root, 0);
        let at = |t: u32| a.chords.iter().rev().find(|c| c.0 <= t).unwrap().1;
        assert!(at(1920).has(69), "{:?}", at(1920));
        assert!(at(3840).has(65), "{:?}", at(3840));
        assert!(at(3840 + 960).has(64) || at(3840 + 960).has(62), "{:?}", a.chords);
        assert_eq!(a.levels[2].len(), 4);
        assert_eq!(a.levels[0].len(), 1);
        assert_eq!(a.levels[3].len(), 8);
        // the simple mood stays with three chords
        let s = arrange(&mel, &tm, 2, Key { tonic: 0, minor: false }).unwrap();
        assert!(s.chords.iter().all(|c| [0, 5, 7].contains(&c.1.root)), "{:?}", s.chords);
    }

    #[test]
    fn minor_key_and_signature() {
        // A minor: A C E A G# A
        let mel: Vec<EditNote> = [57, 60, 64, 69, 68, 69].iter().enumerate().map(|(i, &p)| note(i as u32 * 480, 470, p)).collect();
        assert_eq!(detect_key(&mel), Key { tonic: 9, minor: true });
        let t = EditTrack { others: vec![Event::Meta { t: 0, mtype: 0x59, data: vec![0xFE, 1] }], ..Default::default() };
        assert_eq!(key_signature(&[t]), Some(Key { tonic: 7, minor: true })); // 2 flats minor = G minor
        assert_eq!(Key { tonic: 7, minor: true }.name(), "G minor");
    }

    #[test]
    fn melody_and_writing() {
        let ns = vec![note(0, 480, 60), note(0, 480, 64), note(240, 30, 70), note(480, 960, 62)];
        let m = melody(ns.iter(), 480);
        assert_eq!(m.iter().map(|n| (n.tick, n.pitch, n.dur)).collect::<Vec<_>>(), vec![(0, 64, 480), (480, 62, 960)]);
        let key = Key { tonic: 5, minor: false };
        let c = Chord { root: 10, typ: 19 };
        assert_eq!(Chord::from_xf(&c.xf_data(&key)), Some(c));
        assert_eq!(c.xf_data(&key)[3], 0x27); // Bb
        let mut tr = vec![EditTrack {
            others: vec![Event::Meta { t: 0, mtype: 0x7F, data: Chord { root: 0, typ: 0 }.xf_data(&key) }, Event::Meta { t: 1920, mtype: 0x7F, data: Chord { root: 7, typ: 0 }.xf_data(&key) }],
            ..Default::default()
        }];
        let n = write_chords(&mut tr, 0, 960, 3840, &[(960, Chord { root: 5, typ: 0 })], &key);
        assert_eq!(n, 1);
        let all = song_chords(&tr, 0, 10000);
        assert_eq!(all.iter().map(|c| (c.0, c.1.root)).collect::<Vec<_>>(), vec![(0, 0), (960, 5), (3840, 7)]);
    }
}
