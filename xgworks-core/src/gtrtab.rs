//! Guitar Arranger (GtrAr.dll, GtrAr.hlp): guitar / bass groups of string
//! tracks, tunings, frets, the 6-string split and the chord window's chord
//! files.
//!
//! A group is one track per string. Each string track's InstType (S4WT header
//! +7..+10, see `EditTrack::inst_type`) is, as written by the Setup dialog
//! (GtrAr.dll 0x1004c7e9): kind 5 = Gtr Tab (Multi Track) / 6 = Bass Tab,
//! group letter index (A = 0), `string << 4 | strings - 1`, open-string note.

use crate::{EditBlock, EditNote, EditTrack};

/// The "Tuning Variation" list (dialog init data of the Setup dialog 24001),
/// strings 1.. (high to low).
pub const TUNINGS: [(&str, &[u8]); 13] = [
    ("Standard", &[64, 59, 55, 50, 45, 40]),
    ("Open D", &[62, 57, 54, 50, 45, 38]),
    ("Open E", &[64, 59, 56, 52, 47, 40]),
    ("Open G", &[62, 59, 55, 50, 43, 38]),
    ("Open A", &[64, 61, 57, 52, 45, 40]),
    ("Open B", &[63, 59, 54, 51, 47, 42]),
    ("Drop D", &[64, 59, 55, 50, 45, 38]),
    ("DADGAD", &[62, 57, 55, 50, 45, 38]),
    ("Bass 4", &[43, 38, 33, 28]),
    ("Bass high C", &[48, 43, 38, 33, 28]),
    ("Bass high B", &[47, 43, 38, 33, 28]),
    ("Bass low B", &[43, 38, 33, 28, 23]),
    ("Bass 6", &[48, 43, 38, 33, 28, 23]),
];

/// First bass tuning in `TUNINGS`.
pub const FIRST_BASS: usize = 8;

/// Frets 0..=24.
pub const MAX_FRET: u8 = 24;

/// XGworks note name: 60 = C3 ("E3(64)").
pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[n as usize % 12], n as i32 / 12 - 2)
}

/// Fret of `pitch` on a string tuned to `open` (None = not playable, shown "?").
pub fn fret(pitch: u8, open: u8) -> Option<u8> {
    pitch.checked_sub(open).filter(|&f| f <= MAX_FRET)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub bass: bool,
    /// Group letter index (A = 0 .. H = 7).
    pub letter: u8,
    /// Per string (1..): (track index, open-string note).
    pub strings: Vec<(usize, u8)>,
}

impl Group {
    pub fn name(&self) -> String {
        format!("{}{}", if self.bass { "Bass" } else { "Guitar" }, (b'A' + self.letter) as char)
    }
    pub fn tuning(&self) -> Vec<u8> {
        self.strings.iter().map(|s| s.1).collect()
    }
}

/// Decode a track's group membership: (bass, letter, string index, strings, open note).
pub fn membership(t: &EditTrack) -> Option<(bool, u8, usize, usize, u8)> {
    let [kind, letter, sub, open] = t.inst_type().to_be_bytes();
    matches!(kind, 5 | 6).then(|| (kind == 6, letter & 7, (sub >> 4) as usize, (sub & 0x0F) as usize + 1, open))
}

/// All guitar / bass groups of the song (Guitar first, then by letter).
pub fn groups(tracks: &[EditTrack]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (ti, t) in tracks.iter().enumerate() {
        let Some((bass, letter, s, n, open)) = membership(t) else { continue };
        let g = match out.iter_mut().position(|g| g.bass == bass && g.letter == letter) {
            Some(i) => &mut out[i],
            None => {
                out.push(Group { bass, letter, strings: vec![(usize::MAX, 0); n.clamp(1, 6)] });
                out.last_mut().unwrap()
            }
        };
        if s < g.strings.len() && g.strings[s].0 == usize::MAX {
            g.strings[s] = (ti, open);
        }
    }
    for g in &mut out {
        g.strings.retain(|s| s.0 != usize::MAX);
    }
    out.sort_by_key(|g| (g.bass, g.letter));
    out
}

/// The group a track belongs to.
pub fn group_of(tracks: &[EditTrack], ti: usize) -> Option<Group> {
    groups(tracks).into_iter().find(|g| g.strings.iter().any(|s| s.0 == ti))
}

/// The first free group letter (GuitarA..H / BassA..H).
pub fn free_letter(tracks: &[EditTrack], bass: bool) -> Option<u8> {
    let used: Vec<u8> = groups(tracks).iter().filter(|g| g.bass == bass).map(|g| g.letter).collect();
    (0..8).find(|l| !used.contains(l))
}

/// Make `strings` (track, channel 0..15, open note) a group: InstType and
/// channel set; several blocks of a string track are merged into one
/// (GtrAr.hlp "Grouping dialog").
pub fn set_group(tracks: &mut [EditTrack], strings: &[(usize, u8, u8)], bass: bool, letter: u8) {
    let n = strings.len().clamp(1, 6) as u32;
    for (s, &(ti, ch, open)) in strings.iter().enumerate() {
        let Some(t) = tracks.get_mut(ti) else { continue };
        let v = (if bass { 6u32 } else { 5 }) << 24 | (letter as u32 & 7) << 16 | ((s as u32) << 4 | (n - 1)) << 8 | open.min(127) as u32;
        t.set_inst_type(v);
        t.channel = ch & 0x0F;
        merge_blocks(t);
    }
}

/// Merge a track's blocks into one (named after the first).
pub fn merge_blocks(t: &mut EditTrack) {
    if t.blocks.len() > 1 {
        let start = t.blocks.iter().map(|b| b.start).min().unwrap_or(0);
        let end = t.blocks.iter().map(|b| b.end).max().unwrap_or(start);
        let first = t.blocks[0].clone();
        t.blocks = vec![EditBlock { start, end, ..first }];
    }
}

/// Indices of tracks that are empty (no events, no name) — the Split dialog
/// offers them as string tracks.
pub fn empty_tracks(tracks: &[EditTrack]) -> Vec<usize> {
    tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.conductor && t.notes.is_empty() && t.others.is_empty() && t.blocks.is_empty() && membership(t).is_none())
        .map(|(i, _)| i)
        .collect()
}

// ---------------------------------------------------------------------------
// chord files (.chd: lo.chd, hi1.chd, hi2.chd, custom)
// ---------------------------------------------------------------------------

/// Muted string in a chord file.
pub const MUTE: u8 = 128;

/// Chord positions: [root 0..11 (C..B)][type 0..34 (XF order)] → notes of
/// strings 1..6 (`MUTE` = not played).
pub type ChordFile = Vec<Vec<[u8; 6]>>;

/// Parse a chord file: INI `[RootN]` `TypeM=n1,n2,n3,n4,n5,n6,`.
pub fn parse_chd(text: &str) -> ChordFile {
    let mut out = vec![vec![[MUTE; 6]; 35]; 12];
    let mut root = None;
    for l in text.lines() {
        let l = l.trim();
        if let Some(r) = l.strip_prefix("[Root").and_then(|r| r.strip_suffix(']')) {
            root = r.parse::<usize>().ok().filter(|&r| r < 12);
        } else if let (Some(r), Some((k, v))) = (root, l.split_once('=')) {
            if let Some(ty) = k.trim().strip_prefix("Type").and_then(|x| x.parse::<usize>().ok()).filter(|&t| t < 35) {
                let mut s = [MUTE; 6];
                for (i, n) in v.split(',').filter(|x| !x.trim().is_empty()).take(6).enumerate() {
                    s[i] = n.trim().parse().unwrap_or(MUTE);
                }
                out[r][ty] = s;
            }
        }
    }
    out
}

pub fn write_chd(c: &ChordFile) -> String {
    let mut s = String::new();
    for (r, types) in c.iter().enumerate() {
        s += &format!("[Root{r}]\r\n");
        for (t, n) in types.iter().enumerate() {
            s += &format!("Type{t}=");
            for v in n {
                s += &format!("{v},");
            }
            s += "\r\n";
        }
    }
    s
}

/// A chord's notes for the strings of `tuning`: the file's notes are for
/// standard tuning; another tuning keeps each string's fret position moved to
/// sound the same pitch where possible (GtrAr.hlp: "shown at the fret
/// positions of that tuning").
pub fn chord_notes(file_notes: &[u8; 6], tuning: &[u8]) -> Vec<Option<u8>> {
    tuning
        .iter()
        .enumerate()
        .map(|(s, &open)| {
            let n = *file_notes.get(s)?;
            (n != MUTE && n >= open && n - open <= MAX_FRET).then_some(n)
        })
        .collect()
}

/// Notes of one string between `from` and `to` (for tests / the tab view).
pub fn notes_in(t: &EditTrack, from: u32, to: u32) -> impl Iterator<Item = &EditNote> {
    t.notes.iter().filter(move |n| n.tick >= from && n.tick < to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_chords() {
        let mut tr: Vec<EditTrack> = (0..8).map(|_| EditTrack::default()).collect();
        let strings: Vec<(usize, u8, u8)> = (0..6).map(|s| (s + 1, s as u8, TUNINGS[0].1[s])).collect();
        set_group(&mut tr, &strings, false, 0);
        assert_eq!(tr[1].inst_type(), 0x0500_0540);
        assert_eq!(tr[6].inst_type(), 0x0500_5528);
        let g = groups(&tr);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name(), "GuitarA");
        assert_eq!(g[0].tuning(), [64, 59, 55, 50, 45, 40]);
        assert_eq!(free_letter(&tr, false), Some(1));
        assert_eq!(note_name(64), "E3");
        assert_eq!(fret(42, 40), Some(2));
        let c = parse_chd("[Root0]\r\nType0=64,60,55,52,48,128,\r\n");
        assert_eq!(c[0][0], [64, 60, 55, 52, 48, 128]);
        assert_eq!(parse_chd(&write_chd(&c)), c);
    }
}

// ---------------------------------------------------------------------------
// the 6-string split (XGworks.exe CTab::Split 0x6ca46e)
// ---------------------------------------------------------------------------

/// What the split looks at, in time order: notes and pitch bends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SplitItem {
    Note { t: u32, gate: u32, pitch: u8 },
    Bend,
}

/// The split's result per note: string (0 = string 1) and fret (may be
/// outside 0–24: no fret fits, shown "?").
pub type Place = (usize, i32);

struct Splitter<'a> {
    open: &'a [u8],
    out: Vec<Option<Place>>,
}

impl Splitter<'_> {
    fn n(&self) -> usize {
        self.open.len()
    }
    fn o(&self, s: usize) -> i32 {
        self.open[s] as i32
    }
    fn place(&self, s: usize, q: u8) -> Place {
        (s, q as i32 - self.o(s))
    }

    /// One chord window (sorted distinct pitches) → a place per pitch (`FUN_006cafc0`).
    fn chord(&self, w: &[u8]) -> Vec<Place> {
        let n = self.n();
        let (lo, hi) = (w[0], *w.last().unwrap());
        let second = w.get(1).copied().unwrap_or(lo);
        let (mut span, mut mode) = (3i32, 0u8);
        let fits = |p: i32| self.o(n - 1) + p <= lo as i32 && hi as i32 <= self.o(0) + p + 3;
        if w.len() == 2 {
            if hi as i32 - lo as i32 == 7 {
                span = 12;
                mode = 1;
            } else if hi as i32 - lo as i32 == 12 {
                mode = 2;
                span = 12;
                for p in 1..21 {
                    if fits(p) {
                        if let Some(r) = self.try_pos(w, p, mode, true) {
                            return r;
                        }
                    }
                }
            }
        } else if w.len() == 3 && second as i32 - lo as i32 == 7 && hi as i32 - lo as i32 == 12 {
            span = 12;
            mode = 1;
        }
        for strict in [true, false] {
            for p in 0..21 {
                if fits(p) {
                    if let Some(r) = self.try_pos(w, p, mode, strict) {
                        return r;
                    }
                }
            }
        }
        // fallback: the first position the chord's range fits, strings by order
        let mut p = 0;
        while p < 24 && ((lo as i32) < self.o(n - 1) + p || self.o(0) + p + 3 < hi as i32) {
            p += 1;
        }
        let (mut prev, mut s) = (0x80u8, n - 1);
        w.iter()
            .map(|&q| {
                if prev < q && s > 0 {
                    s -= 1;
                } else if q < prev {
                    s = n - 1;
                }
                while s > 0 && self.o(s) + span + p < q as i32 {
                    s -= 1;
                }
                while self.o(s) + 20 < q as i32 && s > 0 {
                    s -= 1;
                }
                while (q as i32) < self.o(s) && s + 1 < n {
                    s += 1;
                }
                prev = q;
                self.place(s, q)
            })
            .collect()
    }

    /// A chord at position `p` (`FUN_006cb6f0`): None if it does not fit.
    fn try_pos(&self, w: &[u8], p: i32, mode: u8, strict: bool) -> Option<Vec<Place>> {
        let n = self.n();
        let (mut used, mut last_fret, mut s, mut prev) = (0u32, 0i32, n as i32 - 1, 0x80u8);
        let mut out = Vec::new();
        for &q in w {
            if q < prev {
                s = n as i32 - 1;
            }
            while s >= 0 && (self.o(s as usize) + p + 3 < q as i32 || (q as i32) < self.o(s as usize) + p) {
                s -= 1;
            }
            if s < 0 {
                return None;
            }
            let mut su = s as usize;
            while self.o(su) + 20 < q as i32 && su > 0 {
                su -= 1;
            }
            s = su as i32;
            if mode == 2 {
                let f = q as i32 - self.o(su);
                if f <= last_fret {
                    return None;
                }
                last_fret = f;
            }
            let bit = 1u32 << su;
            if strict && used & bit != 0 {
                return None;
            }
            used |= bit;
            prev = q;
            out.push(self.place(su, q));
        }
        if mode == 1 {
            // a power chord on neighbouring strings
            let mut cnt = 0;
            for s in 0..n {
                if cnt >= w.len() {
                    break;
                }
                if used & (1 << s) == 0 {
                    if cnt > 0 {
                        return None;
                    }
                } else {
                    cnt += 1;
                }
            }
        }
        Some(out)
    }

    /// Place the notes `idx` of a chord section by their window (`FUN_006cac6a`).
    fn assign_chord(&mut self, items: &[SplitItem], from: usize, to: usize, w: &[u8]) {
        if w.is_empty() {
            return;
        }
        let places = self.chord(w);
        for (k, it) in items.iter().enumerate().take(to).skip(from) {
            if let SplitItem::Note { pitch, .. } = it {
                if let Some(i) = w.iter().position(|q| q == pitch) {
                    self.out[k] = Some(places[i]);
                }
            }
        }
    }

    /// Insert a pitch into the sorted chord window (`FUN_006cad52`).
    fn insert(&self, w: &mut Vec<u8>, p: u8) {
        if w.contains(&p) {
            return;
        }
        match w.iter().position(|&q| q > p) {
            Some(i) if w.len() < self.n() => w.insert(i, p),
            _ => w.push(p),
        }
    }

    /// A chord section (`FUN_006ca815`).
    fn poly(&mut self, items: &[SplitItem], start: usize, end: usize, range: i32) {
        let n = self.n();
        let mut w: Vec<u8> = Vec::new();
        let (mut count, mut lo, mut hi, mut wstart) = (0, 0u8, 0u8, start);
        let mut pos = start;
        loop {
            let cur = pos;
            if pos >= end {
                if count >= 1 {
                    self.assign_chord(items, wstart, pos, &w.clone());
                }
                return;
            }
            let it = items[pos];
            pos += 1;
            let SplitItem::Note { pitch: p, .. } = it else { continue };
            if (p as i32) < self.o(n - 1) {
                self.out[cur] = Some(self.place(n - 1, p));
                continue;
            }
            if p as i32 > self.o(0) + 24 {
                self.out[cur] = Some(self.place(0, p));
                continue;
            }
            if count == 0 {
                self.insert(&mut w, p);
                lo = p;
                hi = p;
                count = 1;
                wstart = cur;
                continue;
            }
            let restart = if p > hi {
                if lo as i32 + range < p as i32 {
                    true
                } else {
                    hi = p;
                    false
                }
            } else if lo <= p {
                false
            } else if hi as i32 <= p as i32 + range {
                lo = p;
                false
            } else {
                true
            };
            if restart {
                self.assign_chord(items, wstart, cur, &w.clone());
                w.clear();
                pos = cur;
                count = 0;
                continue;
            }
            self.insert(&mut w, p);
            count += 1;
            if w.len() > n {
                w.pop();
                self.assign_chord(items, wstart, pos, &w.clone());
                w.clear();
                pos = cur;
                count = 0;
            }
        }
    }

    /// Melody notes at position `p` (`FUN_006cc202`): None if one does not fit.
    fn fit_line(&self, notes: &[(usize, u8)], p: i32) -> Option<Vec<(usize, Place)>> {
        let n = self.n();
        let mut out = Vec::new();
        for &(k, q) in notes {
            let mut s = 0;
            while s < n && ((q as i32 + (s == 2) as i32) < self.o(s) + p || self.o(s) + p + 3 < q as i32) {
                s += 1;
            }
            if s >= n {
                return None;
            }
            while (q as i32) < self.o(s) && s + 1 < n {
                s += 1;
            }
            out.push((k, self.place(s, q)));
        }
        Some(out)
    }

    /// A melody section (`FUN_006cbf2e`).
    fn assign_line(&mut self, notes: &[(usize, u8)], hi: u8, bend: bool) {
        if notes.is_empty() {
            return;
        }
        let order: Vec<i32> = if bend { (3..21).chain(0..3).collect() } else { (0..21).collect() };
        for p in order {
            if hi as i32 <= self.o(0) + p + 3 {
                if let Some(r) = self.fit_line(notes, p) {
                    for (k, pl) in r {
                        self.out[k] = Some(pl);
                    }
                    return;
                }
            }
        }
        let n = self.n();
        let mut p = 0;
        while p < 24 && self.o(0) + p + 3 < hi as i32 {
            p += 1;
        }
        for &(k, q) in notes {
            let mut s = 0;
            while s + 1 < n && ((q as i32 + (s == 2) as i32) < self.o(s) + p || self.o(s) + p + 4 < q as i32) {
                s += 1;
            }
            while (q as i32) < self.o(s) && s + 1 < n {
                s += 1;
            }
            self.out[k] = Some(self.place(s, q));
        }
    }

    /// A melody section's notes in groups (`FUN_006cb9e9`).
    fn mono(&mut self, items: &[SplitItem], start: usize, end: usize, range: i32) {
        let mut w: Vec<(usize, u8)> = Vec::new();
        let (mut bend, mut t_prev, mut lo, mut hi) = (false, 0u32, 0u8, 0u8);
        let mut pos = start;
        loop {
            let cur = pos;
            if pos >= end {
                let ws = std::mem::take(&mut w);
                self.assign_line(&ws, hi, bend);
                return;
            }
            let it = items[pos];
            pos += 1;
            let SplitItem::Note { t, gate, pitch: p } = it else {
                if !w.is_empty() {
                    bend = true;
                }
                continue;
            };
            let prev_t = t_prev;
            t_prev = t;
            let flush = |me: &mut Self, w: &mut Vec<(usize, u8)>, hi: u8, bend: bool| {
                let ws = std::mem::take(w);
                me.assign_line(&ws, hi, bend);
            };
            if w.is_empty() {
                w.push((cur, p));
                lo = p;
                hi = p;
                if gate < 45 {
                    flush(self, &mut w, hi, bend);
                    bend = false;
                }
                continue;
            }
            if t > prev_t + 240 || gate <= 44 {
                flush(self, &mut w, hi, bend);
                pos = cur;
                bend = false;
                continue;
            }
            if p < lo {
                if range + (p as i32) < hi as i32 {
                    flush(self, &mut w, hi, bend);
                    pos = cur;
                    bend = false;
                } else {
                    lo = p;
                    w.push((cur, p));
                }
            } else if p <= hi {
                w.push((cur, p));
            } else if p as i32 <= range + lo as i32 {
                hi = p;
                w.push((cur, p));
            } else {
                flush(self, &mut w, hi, bend);
                pos = cur;
                bend = false;
            }
        }
    }

    /// Where a section ends and whether it is chords (`FUN_006ca610`).
    fn section(items: &[SplitItem], pos: &mut usize) -> bool {
        let note = |i: usize| match items[i] {
            SplitItem::Note { t, gate, .. } => Some((t, gate)),
            SplitItem::Bend => None,
        };
        let mut i = *pos;
        let (mut t1, mut g1) = loop {
            if i >= items.len() {
                *pos = items.len();
                return false;
            }
            i += 1;
            if let Some(x) = note(i - 1) {
                break x;
            }
        };
        *pos = i;
        let (mut poly, mut first) = (false, true);
        while i < items.len() {
            let here = i;
            i += 1;
            let Some((t2, g2)) = note(here) else { continue };
            if t1 + g1 < g1 * 3 / 8 + t2 && t1 + g1 < t2 + g2 * 2 / 3 {
                // one after the other
                t1 = t2;
                *pos = here;
                if first {
                    poly = false;
                }
                g1 = g2;
                if poly {
                    return true;
                }
            } else {
                if t1 + g1 < t2 + g2 {
                    t1 = t2;
                    g1 = g2;
                }
                if first {
                    poly = true;
                }
                if !poly {
                    return false;
                }
                *pos = here;
            }
            first = false;
        }
        *pos = items.len();
        poly
    }
}

/// The 6-string split: a string and fret for each note of `items` (time
/// order) on strings tuned `open` (string 1 first). Chords (notes sounding
/// together) take a hand position 0–20 four frets wide, preferring one note
/// per string (fifths and octaves as power chords); melodies take the lowest
/// position their notes fit, groups broken by a rest over 240 ticks, a note
/// under 45 ticks or a range over 16 semitones (after a pitch bend from the
/// 3rd fret on).
pub fn split(items: &[SplitItem], open: &[u8]) -> Vec<Option<Place>> {
    let mut sp = Splitter { open, out: vec![None; items.len()] };
    if open.is_empty() {
        return sp.out;
    }
    let lo = *open.iter().min().unwrap() as i32;
    let hi = (*open.iter().max().unwrap() as i32 + 3).min(127);
    let range = hi - lo;
    let mut pos = 0;
    while pos < items.len() {
        let start = pos;
        let poly = Splitter::section(items, &mut pos);
        if poly {
            sp.poly(items, start, pos, range);
        } else {
            sp.mono(items, start, pos, 16);
        }
        if pos == start {
            pos += 1;
        }
    }
    sp.out
}

#[cfg(test)]
mod split_tests {
    use super::*;

    fn notes(v: &[(u32, u32, u8)]) -> Vec<SplitItem> {
        v.iter().map(|&(t, gate, pitch)| SplitItem::Note { t, gate, pitch }).collect()
    }

    #[test]
    fn open_chord_and_melody() {
        let std = TUNINGS[0].1;
        // E major open chord: E2 B2 E3 G#3 B3 E4 together
        let chord = notes(&[(0, 480, 40), (0, 480, 47), (0, 480, 52), (0, 480, 56), (0, 480, 59), (0, 480, 64)]);
        let r = split(&chord, std);
        let strings: Vec<usize> = r.iter().map(|x| x.unwrap().0).collect();
        let frets: Vec<i32> = r.iter().map(|x| x.unwrap().1).collect();
        assert_eq!(strings, vec![5, 4, 3, 2, 1, 0]);
        assert_eq!(frets, vec![0, 2, 2, 1, 0, 0]);
        // a C major scale from C3: low position, frets 0–3
        let scale = notes(&[(0, 200, 48), (240, 200, 50), (480, 200, 52), (720, 200, 53), (960, 200, 55), (1200, 200, 57), (1440, 200, 59), (1680, 200, 60)]);
        let r = split(&scale, std);
        assert!(r.iter().all(|x| x.is_some_and(|(_, f)| (0..=3).contains(&f))), "{r:?}");
        // every note gets a string, playable notes a fret 0..24
        assert!(r.iter().all(|x| x.is_some_and(|(s, f)| s < 6 && (0..=24).contains(&f))));
    }

    #[test]
    fn out_of_range_and_bass() {
        let bass = TUNINGS[FIRST_BASS].1; // G D A E
        let r = split(&notes(&[(0, 480, 28), (480, 480, 31), (960, 480, 33)]), bass);
        assert!(r.iter().all(|x| x.is_some_and(|(s, f)| s < 4 && (0..=24).contains(&f))), "{r:?}");
        // too low for the lowest string: there, fret below 0 ("?")
        let low = split(&notes(&[(0, 480, 20), (0, 480, 22)]), TUNINGS[0].1);
        assert!(low.iter().all(|x| x.is_some_and(|(s, f)| s == 5 && f < 0)), "{low:?}");
    }
}

/// Split track `src` into the string tracks `strings` (track, channel, open
/// note) as a new group (GtrAr's 6-string Split, `FUN_006cc383` for the
/// other events): notes to their strings, controllers / programs to every
/// string, pitch bends to the strings sounding then, SysEx and meta events
/// to string 1; the source track muted. Returns the notes moved.
pub fn split_track(tracks: &mut [EditTrack], src: usize, strings: &[(usize, u8, u8)], bass: bool, letter: u8) -> usize {
    use crate::Event;
    let open: Vec<u8> = strings.iter().map(|s| s.2).collect();
    let mut notes = tracks[src].notes.clone();
    notes.sort_by_key(|n| (n.tick, n.pitch));
    let bends: Vec<u32> = tracks[src].others.iter().filter(|e| matches!(e, Event::Chan { data, .. } if data[0] & 0xF0 == 0xE0)).map(|e| e.t()).collect();
    // notes and bends in time order (a bend between notes marks the melody)
    let mut items: Vec<(u32, Option<usize>)> = notes.iter().enumerate().map(|(i, n)| (n.tick, Some(i))).chain(bends.iter().map(|&t| (t, None))).collect();
    items.sort_by_key(|x| (x.0, x.1.is_none()));
    let si: Vec<SplitItem> = items
        .iter()
        .map(|&(_, k)| match k {
            Some(i) => SplitItem::Note { t: notes[i].tick, gate: notes[i].dur, pitch: notes[i].pitch },
            None => SplitItem::Bend,
        })
        .collect();
    let places = split(&si, &open);
    let mut per: Vec<Vec<EditNote>> = vec![Vec::new(); strings.len()];
    for (k, &(_, i)) in items.iter().enumerate() {
        if let (Some(i), Some((s, _))) = (i, places[k]) {
            per[s.min(strings.len() - 1)].push(notes[i].clone());
        }
    }
    let end = tracks[src].notes.iter().map(|n| n.tick + n.dur).chain(tracks[src].others.iter().map(|e| e.t())).max().unwrap_or(0);
    let start = tracks[src].blocks.iter().map(|b| b.start).min().unwrap_or(0);
    let others = tracks[src].others.clone();
    let name = Group { bass, letter, strings: Vec::new() }.name();
    let moved = notes.len();
    for (s, &(ti, ch, _)) in strings.iter().enumerate() {
        let t = &mut tracks[ti];
        t.channel = ch & 0x0F;
        let chan = |d: &Vec<u8>| {
            let mut d = d.clone();
            d[0] = d[0] & 0xF0 | (ch & 0x0F);
            d
        };
        for e in &others {
            match e {
                Event::Chan { t: tk, data } if data[0] & 0xF0 == 0xE0 => {
                    let sounding = per.iter().enumerate().any(|(q, v)| v.iter().any(|n| n.tick <= *tk && *tk < n.tick + n.dur) && q == s);
                    let any = per.iter().any(|v| v.iter().any(|n| n.tick <= *tk && *tk < n.tick + n.dur));
                    if sounding || (!any && s == 0) {
                        t.others.push(Event::Chan { t: *tk, data: chan(data) });
                    }
                }
                Event::Chan { t: tk, data } => t.others.push(Event::Chan { t: *tk, data: chan(data) }),
                _ if s == 0 => t.others.push(e.clone()),
                _ => {}
            }
        }
        t.notes = std::mem::take(&mut per[s]);
        t.notes.sort_by_key(|n| n.tick);
        if t.name.is_empty() {
            t.name = format!("{name} {}", s + 1);
        }
        t.blocks = vec![EditBlock { name: name.clone(), start, end: end.max(start + 1), raw: Vec::new(), uid: 0, link: None }];
    }
    set_group(tracks, strings, bass, letter);
    let (solo, _) = (tracks[src].solo(), ());
    tracks[src].set_solo_mute(solo, true);
    moved
}

#[cfg(test)]
mod split_track_tests {
    use super::*;
    use crate::Event;

    #[test]
    fn a_track_into_strings() {
        let mut tr: Vec<EditTrack> = (0..7).map(|_| EditTrack::default()).collect();
        tr[0].channel = 3;
        tr[0].notes = vec![
            EditNote { tick: 0, dur: 480, pitch: 40, vel: 90 },
            EditNote { tick: 0, dur: 480, pitch: 47, vel: 90 },
            EditNote { tick: 0, dur: 480, pitch: 52, vel: 90 },
            EditNote { tick: 0, dur: 480, pitch: 56, vel: 90 },
            EditNote { tick: 0, dur: 480, pitch: 59, vel: 90 },
            EditNote { tick: 0, dur: 480, pitch: 64, vel: 90 },
        ];
        tr[0].others = vec![Event::Chan { t: 0, data: vec![0xC3, 25] }, Event::Meta { t: 0, mtype: 0x03, data: b"Gtr".to_vec() }];
        let strings: Vec<(usize, u8, u8)> = TUNINGS[0].1.iter().enumerate().map(|(s, &o)| (s + 1, 3, o)).collect();
        assert_eq!(split_track(&mut tr, 0, &strings, false, 0), 6);
        for s in 0..6 {
            let t = &tr[s + 1];
            assert_eq!(t.notes.len(), 1, "string {}", s + 1);
            assert_eq!(t.notes[0].pitch, [64, 59, 56, 52, 47, 40][s]);
            assert!(t.others.iter().any(|e| matches!(e, Event::Chan { data, .. } if data == &vec![0xC3, 25])));
            assert_eq!(membership(t).map(|m| (m.0, m.1, m.2, m.3)), Some((false, 0, s, 6)));
        }
        assert!(tr[1].others.iter().any(|e| matches!(e, Event::Meta { .. })) && !tr[2].others.iter().any(|e| matches!(e, Event::Meta { .. })));
        assert!(tr[0].mute());
        assert_eq!(groups(&tr).len(), 1);
    }
}

// ---------------------------------------------------------------------------
// the pitch bend window's guitar techniques (XG4\Pb\<technique>\*.mid)
// ---------------------------------------------------------------------------

/// Techniques of the pitch bend window: folder in XG4\Pb, name, files.
pub const BENDS: [(&str, &str, &[&str]); 14] = [
    ("ChoU", "Choking up", &["Q_1", "Q_2", "1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2", "2W_1", "2W_2"]),
    ("ChoD", "Choking down (release)", &["Q_1", "Q_2", "1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2", "2W_1", "2W_2"]),
    ("ChoUD", "Choking up and down", &["Q_1", "Q_2", "1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2", "2W_1", "2W_2"]),
    ("HOn", "Hammering on", &["1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2"]),
    ("POff", "Pulling off", &["1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2"]),
    ("SlideU", "Slide up", &["1H", "1W", "1WH", "2W", "2WH", "3W", "3WH", "4W", "4WH", "5W", "5WH", "6W"]),
    ("SlideD", "Slide down", &["1H", "1W", "1WH", "2W", "2WH", "3W", "3WH", "4W", "4WH", "5W", "5WH", "6W"]),
    ("Tril", "Trill", &["1H_1", "1H_2", "1W_1", "1W_2", "1WH_1", "1WH_2"]),
    ("Vib", "Vibrato", &["1", "4", "8", "16"]),
    ("BottleU", "Bottleneck slide up", &["1H", "1W", "1WH", "2W", "2WH", "3W", "3WH", "4W", "4WH", "5W", "5WH", "6W"]),
    ("BottleD", "Bottleneck slide down", &["1H", "1W", "1WH", "2W", "2WH", "3W", "3WH", "4W", "4WH", "5W", "5WH", "6W"]),
    ("BottleVib", "Bottleneck vibrato", &["1", "4", "8"]),
    ("ArmU", "Arm up", &["6W"]),
    ("ArmD", "Arm down", &["6W"]),
];

/// "1W_2" → "whole tone (2)", "Q_1" → "1/4 tone (1)", "4" → "depth 4".
pub fn bend_label(file: &str) -> String {
    let (size, var) = file.split_once('_').map_or((file, None), |(a, b)| (a, Some(b)));
    let tones = match size {
        "Q" => "1/4 tone".to_string(),
        "1H" => "half tone".to_string(),
        "1W" => "whole tone".to_string(),
        s if s.ends_with("WH") => format!("{}.5 tones", &s[..s.len() - 2]),
        s if s.ends_with('W') => format!("{} tones", &s[..s.len() - 1]),
        s => format!("depth {s}"),
    };
    match var {
        Some(v) => format!("{tones} ({v})"),
        None => tones,
    }
}

/// A technique file's pitch bend curve: (ticks from its first bend, value
/// −8192..8191) in `ppqn`, and its bend range (RPN 0, semitones).
pub fn bend_template(bytes: &[u8], ppqn: u16) -> Option<(Vec<(u32, i16)>, u8)> {
    use crate::Event;
    let (tracks, tp) = crate::edit_model(bytes);
    let k = ppqn as f64 / tp.max(1) as f64;
    let mut range = 2u8;
    let mut pb: Vec<(u32, i16)> = Vec::new();
    for e in tracks.iter().flat_map(|t| &t.others) {
        if let Event::Chan { t, data } = e {
            match data[0] & 0xF0 {
                0xE0 if data.len() == 3 => pb.push(((*t as f64 * k).round() as u32, ((data[1] as i32 | (data[2] as i32) << 7) - 8192) as i16)),
                0xB0 if data.len() == 3 && data[1] == 6 => range = data[2],
                _ => {}
            }
        }
    }
    pb.sort_by_key(|x| x.0);
    let t0 = pb.first()?.0;
    Some((pb.into_iter().map(|(t, v)| (t - t0, v)).collect(), range))
}

/// Put a technique on notes of a string track: its bend range (RPN 0) and
/// curve from each note's start (cut at the note's end), the bend back to
/// the centre at the end. Returns the notes done.
pub fn apply_bend(t: &mut EditTrack, notes: &[usize], curve: &[(u32, i16)], range: u8) -> usize {
    use crate::Event;
    let ch = t.channel & 0x0F;
    let cc = |tick: u32, c: u8, v: u8| Event::Chan { t: tick, data: vec![0xB0 | ch, c, v] };
    let pbv = |tick: u32, v: i16| {
        let u = (v as i32 + 8192).clamp(0, 16383) as u16;
        Event::Chan { t: tick, data: vec![0xE0 | ch, (u & 0x7F) as u8, (u >> 7) as u8] }
    };
    let mut n = 0;
    for &i in notes {
        let Some(note) = t.notes.get(i).cloned() else { continue };
        let (start, end) = (note.tick, note.tick + note.dur);
        // the range just before the note (RPN 0 = range, then null)
        let at = start.saturating_sub(3);
        t.others.extend([cc(at, 101, 0), cc(at, 100, 0), cc(at, 6, range), cc(at, 38, 0), cc(at, 101, 127), cc(at, 100, 127)]);
        for &(dt, v) in curve {
            if start + dt >= end {
                break;
            }
            t.others.push(pbv(start + dt, v));
        }
        t.others.push(pbv(end, 0));
        n += 1;
    }
    t.others.sort_by_key(|e| e.t());
    n
}

/// The pitch bend window's adjustments of a template (PitchBend.hlp):
/// horizontal offset (clocks), horizontal scale (%) between the blue (`a`)
/// and red (`b`) lines (clocks from the template start), vertical scale (%)
/// and offset (bend value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendAdjust {
    pub off_t: i32,
    pub scale_t: u32,
    pub a: u32,
    pub b: u32,
    pub scale_v: u32,
    pub off_v: i32,
}

impl Default for BendAdjust {
    fn default() -> Self {
        BendAdjust { off_t: 0, scale_t: 100, a: 0, b: 0, scale_v: 100, off_v: 0 }
    }
}

/// The template with the window's adjustments: (clocks from the note start,
/// may be < 0 with a negative offset; value).
pub fn adjust_bend(curve: &[(u32, i16)], adj: &BendAdjust) -> Vec<(i64, i16)> {
    let (a, b) = (adj.a.min(adj.b) as f64, adj.a.max(adj.b) as f64);
    let k = adj.scale_t.max(1) as f64 / 100.0;
    curve
        .iter()
        .map(|&(t, v)| {
            let t = t as f64;
            let t2 = if t <= a { t } else if t <= b { a + (t - a) * k } else { t + (b - a) * (k - 1.0) };
            let v2 = (v as f64 * adj.scale_v as f64 / 100.0 + adj.off_v as f64).round().clamp(-8192.0, 8191.0) as i16;
            (t2.round() as i64 + adj.off_t as i64, v2)
        })
        .collect()
}

/// The pitch bend window's Insert on note `i` of `t`: the range (RPN 0) and
/// the adjusted curve from the note's start, cut at its end, then back to
/// the centre. `join` (結合): the next note is joined to this one first (one
/// note up to the next one's end). `add` (加算): the curve is added to the
/// bends already there, else they are replaced. Returns the note's index.
pub fn insert_bend(t: &mut EditTrack, i: usize, curve: &[(i64, i16)], range: u8, add: bool, join: bool) -> Option<usize> {
    use crate::Event;
    let ch = t.channel & 0x0F;
    let note = t.notes.get(i)?.clone();
    let mut end = note.tick + note.dur;
    let mut idx = i;
    if join {
        if let Some(j) = (0..t.notes.len()).filter(|&j| j != i && t.notes[j].tick > note.tick).min_by_key(|&j| t.notes[j].tick) {
            end = end.max(t.notes[j].tick + t.notes[j].dur);
            t.notes.remove(j);
            if j < idx {
                idx -= 1;
            }
            t.notes[idx].dur = end - note.tick;
        }
    }
    let start = note.tick;
    let is_pb = |e: &Event| matches!(e, Event::Chan { data, .. } if data.len() == 3 && data[0] == 0xE0 | ch);
    let pb_val = |e: &Event| match e {
        Event::Chan { data, .. } => (data[1] as i32 | (data[2] as i32) << 7) - 8192,
        _ => 0,
    };
    // the bends already there: value in force at a tick
    let mut old: Vec<(u32, i32)> = t.others.iter().filter(|e| is_pb(e)).map(|e| (e.t(), pb_val(e))).collect();
    old.sort_by_key(|x| x.0);
    let old_at = |tick: u32| old.iter().take_while(|x| x.0 <= tick).last().map_or(0, |x| x.1);
    let tpl: Vec<(u32, i32)> = curve.iter().map(|&(dt, v)| ((start as i64 + dt).max(start as i64) as u32, v as i32)).filter(|x| x.0 < end).collect();
    let tpl_at = |tick: u32| tpl.iter().take_while(|x| x.0 <= tick).last().map_or(0, |x| x.1);
    let mut times: Vec<u32> = tpl.iter().map(|x| x.0).collect();
    if add {
        times.extend(old.iter().map(|x| x.0).filter(|&x| x >= start && x < end));
    }
    times.sort();
    times.dedup();
    let after = if add { old_at(end) } else { 0 };
    let pbv = |tick: u32, v: i32| {
        let u = (v + 8192).clamp(0, 16383) as u16;
        Event::Chan { t: tick, data: vec![0xE0 | ch, (u & 0x7F) as u8, (u >> 7) as u8] }
    };
    let mut new: Vec<Event> = times.iter().map(|&x| pbv(x, tpl_at(x) + if add { old_at(x) } else { 0 })).collect();
    new.push(pbv(end, after));
    t.others.retain(|e| !(is_pb(e) && e.t() >= start && e.t() <= end));
    let cc = |tick: u32, c: u8, v: u8| Event::Chan { t: tick, data: vec![0xB0 | ch, c, v] };
    let at = start.saturating_sub(3);
    t.others.extend([cc(at, 101, 0), cc(at, 100, 0), cc(at, 6, range), cc(at, 38, 0), cc(at, 101, 127), cc(at, 100, 127)]);
    t.others.extend(new);
    t.others.sort_by_key(|e| e.t());
    Some(idx)
}

#[cfg(test)]
mod bend_tests {
    use super::*;
    use crate::Event;

    #[test]
    fn labels_and_curve() {
        assert_eq!(bend_label("1W_2"), "whole tone (2)");
        assert_eq!(bend_label("Q_1"), "1/4 tone (1)");
        assert_eq!(bend_label("2WH"), "2.5 tones");
        assert_eq!(bend_label("16"), "depth 16");
        let mut t = EditTrack { channel: 2, notes: vec![EditNote { tick: 480, dur: 240, pitch: 64, vel: 90 }], ..Default::default() };
        let curve = [(0, 0), (100, 700), (200, 1365), (400, 1365)];
        assert_eq!(apply_bend(&mut t, &[0], &curve, 12), 1);
        let pbs: Vec<(u32, Vec<u8>)> = t.others.iter().filter_map(|e| match e {
            Event::Chan { t, data } if data[0] == 0xE2 => Some((*t, data.clone())),
            _ => None,
        }).collect();
        assert_eq!(pbs.len(), 4); // 3 inside the note, the reset at its end
        assert_eq!(pbs.last().unwrap(), &(720, vec![0xE2, 0, 64]));
        assert!(t.others.iter().any(|e| matches!(e, Event::Chan { data, .. } if data == &vec![0xB2, 6, 12])));
    }

    #[test]
    fn window_adjust_join_add() {
        let curve = [(0u32, 0i16), (100, 1000), (200, 2000)];
        let adj = BendAdjust { off_t: 10, scale_t: 200, a: 100, b: 200, scale_v: 50, off_v: 100, };
        assert_eq!(adjust_bend(&curve, &adj), vec![(10, 100), (110, 600), (310, 1100)]);
        let mk = || EditTrack {
            channel: 0,
            notes: vec![EditNote { tick: 0, dur: 240, pitch: 60, vel: 90 }, EditNote { tick: 240, dur: 240, pitch: 62, vel: 90 }],
            others: vec![Event::Chan { t: 0, data: vec![0xE0, 0, 0x50] }],
            ..Default::default()
        };
        let c = adjust_bend(&curve, &BendAdjust::default());
        let pbs = |t: &EditTrack| -> Vec<(u32, i32)> { t.others.iter().filter_map(|e| match e {
            Event::Chan { t, data } if data[0] == 0xE0 => Some((*t, (data[1] as i32 | (data[2] as i32) << 7) - 8192)),
            _ => None,
        }).collect() };
        // replace: the old bend at 0 goes, curve cut at the note end, centre after
        let mut t = mk();
        assert_eq!(insert_bend(&mut t, 0, &c, 2, false, false), Some(0));
        assert_eq!(pbs(&t), vec![(0, 0), (100, 1000), (200, 2000), (240, 0)]);
        // add: on top of the old 2048
        let mut t = mk();
        insert_bend(&mut t, 0, &c, 2, true, false);
        assert_eq!(pbs(&t), vec![(0, 2048), (100, 3048), (200, 4048), (240, 2048)]);
        // join: one note to 480, the whole curve fits
        let mut t = mk();
        insert_bend(&mut t, 0, &c, 2, false, true);
        assert_eq!(t.notes.len(), 1);
        assert_eq!(t.notes[0].dur, 480);
        assert_eq!(pbs(&t).last(), Some(&(480, 0)));
    }
}
