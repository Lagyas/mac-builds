//! XGworks' Style track: style blocks (`S4SB` chunks after `S4ST`) and how
//! they play.
//!
//! A style block (`CSmf::LoadStyleBlk` 0x630256 / `SaveStyleBlk` 0x45a775)
//! carries the section's patterns itself: per style slot 0..15 a setup block
//! and a phrase block (indices into the song's `S4WB` pool, 0 = none) and the
//! phrase's chord table (`_STYLE_CTAB`, the style's note-transposition
//! rules). So a song made with styles plays from its own data; the style
//! files it was made from (`*.STX`) are not needed (and not read).
//!
//! Payload: mute[16], numerator, denominator, measure clock BE32, section
//! clock BE32, tempo switch, tempo (3 bytes, µs per quarter), start BE32,
//! end BE32, 32 reserved bytes, setup index BE32 × 16, then per slot the
//! phrase index BE32 + chord table (77 bytes), then the style file path,
//! style name and section name (var-len length + text).
//!
//! Playing (`CStyleBlk::Play` 0x5900c9, `CEditor::StyleExpand*` 0x48fb81…):
//! each phrase repeats every section length from the block's start to its
//! end (or the next block's start); its events go out on the chord table's
//! destination channel, notes moved to the chord in force (XF chord meta
//! events `FF 7F 43 7B 01 cr ct bn bt`) by `style_note` (`FUN_0069ab35`).
//! The tables it uses are XGworks' own, read from XGworks.exe at run time
//! (`set_tables`); without them the notes play as written.

use crate::{be_u32, read_varlen, textenc, write_varlen, EditTrack, Event};
use std::sync::OnceLock;

/// Chord table (`_STYLE_CTAB`) offsets, as `FUN_0069ab35` reads them.
pub mod ctab {
    pub const SRC_CH: usize = 0;
    pub const NAME: usize = 1;
    pub const DEST_CH: usize = 9;
    pub const NOTE_ON: usize = 0x0B; // 12: plays for this chord root
    pub const CHORD_ON: usize = 0x17; // 35: plays for this chord type
    pub const SRC_ROOT: usize = 0x3A;
    pub const SRC_CHORD: usize = 0x3B;
    pub const NTR: usize = 0x3C; // 0 root transpose, 1 root fixed, else none
    pub const NTT: usize = 0x3D; // 0 bypass, 1 melody, 2 chord, 3 bass, 4/5 minor
    pub const HIGH_KEY: usize = 0x3E;
    pub const LOW: usize = 0x3F;
    pub const HIGH: usize = 0x40;
    pub const RTR: usize = 0x41; // 0 stop, 1 pitch shift, 2 … to root, 3 retrigger, 4 … to root
    pub const LEN: usize = 77;
}

/// One style slot: its phrase (events in ticks from the section start, on
/// the style's source channel) and chord table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StylePhrase {
    pub events: Vec<Event>,
    pub ctab: Vec<u8>,
}

impl StylePhrase {
    pub fn name(&self) -> String {
        let n = self.ctab.get(ctab::NAME..ctab::NAME + 8).unwrap_or(&[]);
        textenc::decode(n).trim_end().to_string()
    }
    /// The channel the phrase plays on (0..15).
    pub fn dest(&self) -> u8 {
        self.ctab.get(ctab::DEST_CH).copied().unwrap_or(0) & 0x0F
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleBlock {
    /// Per part (destination channel): 1 = muted.
    pub mute: [u8; 16],
    pub numerator: u8,
    pub denominator: u8,
    pub meas_clock: u32,
    pub section_clock: u32,
    pub tempo_on: bool,
    pub tempo: [u8; 3],
    pub start: u32,
    pub end: u32,
    pub reserved: Vec<u8>,
    /// Per slot: setup events (slot 0: SysEx for the whole style).
    pub setup: Vec<Option<Vec<Event>>>,
    pub phrases: Vec<Option<StylePhrase>>,
    pub file: String,
    pub style: String,
    pub section: String,
}

fn read_text(p: &[u8], i: &mut usize) -> String {
    let n = read_varlen(p, i) as usize;
    let end = (*i + n).min(p.len());
    let s = textenc::decode(&p[*i..end]);
    *i = end;
    s
}

fn write_text(out: &mut Vec<u8>, s: &str) {
    let b = textenc::encode(s);
    out.extend(write_varlen(b.len() as u32));
    out.extend(b);
}

impl StyleBlock {
    /// Decode an `S4SB` payload; `blocks` = the song's `S4WB` payloads.
    pub fn parse(p: &[u8], blocks: &[&[u8]]) -> Option<StyleBlock> {
        if p.len() < 0x86 + 16 * 81 {
            return None;
        }
        let block = |idx: u32| (idx != 0).then(|| blocks.get(idx as usize).map(|b| crate::parse_s4wb(b))).flatten();
        let mut s = StyleBlock {
            numerator: p[0x10],
            denominator: p[0x11],
            meas_clock: be_u32(p, 0x12),
            section_clock: be_u32(p, 0x16),
            tempo_on: p[0x1A] != 0,
            tempo: [p[0x1B], p[0x1C], p[0x1D]],
            start: be_u32(p, 0x1E),
            end: be_u32(p, 0x22),
            reserved: p[0x26..0x46].to_vec(),
            ..Default::default()
        };
        s.mute.copy_from_slice(&p[..16]);
        s.setup = (0..16).map(|k| block(be_u32(p, 0x46 + 4 * k))).collect();
        let mut i = 0x86;
        for _ in 0..16 {
            let idx = be_u32(p, i);
            let ct = p[i + 4..i + 4 + ctab::LEN].to_vec();
            s.phrases.push(block(idx).map(|events| StylePhrase { events, ctab: ct }));
            i += 4 + ctab::LEN;
        }
        s.file = read_text(p, &mut i);
        s.style = read_text(p, &mut i);
        s.section = read_text(p, &mut i);
        Some(s)
    }

    /// Encode as an `S4SB` payload; the setup and phrase blocks are appended
    /// to `blocks` (the song's `S4WB` pool) and referenced by index.
    pub fn encode(&self, blocks: &mut Vec<Vec<u8>>) -> Vec<u8> {
        let mut add = |evs: &Vec<Event>| {
            blocks.push(crate::encode_s4wb(evs));
            (blocks.len() - 1) as u32
        };
        let mut p = self.mute.to_vec();
        p.extend([self.numerator, self.denominator]);
        p.extend(self.meas_clock.to_be_bytes());
        p.extend(self.section_clock.to_be_bytes());
        p.push(self.tempo_on as u8);
        p.extend(self.tempo);
        p.extend(self.start.to_be_bytes());
        p.extend(self.end.to_be_bytes());
        let mut res = self.reserved.clone();
        res.resize(32, 0);
        p.extend(res);
        for k in 0..16 {
            let idx = self.setup.get(k).and_then(|s| s.as_ref()).map_or(0, &mut add);
            p.extend(idx.to_be_bytes());
        }
        for k in 0..16 {
            let ph = self.phrases.get(k).and_then(|s| s.as_ref());
            p.extend(ph.map_or(0, |ph| add(&ph.events)).to_be_bytes());
            let mut ct = ph.map_or(Vec::new(), |ph| ph.ctab.clone());
            ct.resize(ctab::LEN, 0);
            p.extend(ct);
        }
        write_text(&mut p, &self.file);
        write_text(&mut p, &self.style);
        write_text(&mut p, &self.section);
        p
    }

    /// The block's label in the Track View ("Main A"…).
    pub fn label(&self) -> String {
        if self.section.is_empty() { self.style.clone() } else { self.section.clone() }
    }
}

// ---------------------------------------------------------------------------
// the Style track (S4ST)
// ---------------------------------------------------------------------------

/// `S4ST` offsets (`CSmf::LoadStyle` 0x62fcb7): count at 2, then per style
/// part (by channel) port, channel, transpose offset, transpose, transpose
/// switch, solo, mute; Setup and Style Tempo switches; name.
pub mod s4st {
    pub const COUNT: usize = 2;
    pub const PORT: usize = 6;
    pub const CH: usize = 22;
    pub const TRANS_OFS: usize = 38;
    pub const TRANS: usize = 39;
    pub const TRANS_ON: usize = 55;
    pub const NAME: usize = 137;
    pub const SOLO: usize = 71;
    pub const MUTE: usize = 87;
    pub const SETUP: usize = 103;
    pub const TEMPO: usize = 104;
}

/// The song's Style track settings (`S4ST`, on the first track).
pub fn style_trk(tracks: &[EditTrack]) -> Vec<u8> {
    let st = tracks.iter().map(|t| &t.style_trk).find(|s| s.len() > s4st::TEMPO);
    st.cloned().unwrap_or_else(crate::default_s4st)
}

/// Write the block count into an `S4ST` payload.
pub fn set_count(st: &mut Vec<u8>, n: usize) {
    if st.len() < 6 {
        *st = crate::default_s4st();
    }
    st[s4st::COUNT..s4st::COUNT + 4].copy_from_slice(&(n as u32).to_be_bytes());
}

// ---------------------------------------------------------------------------
// chords and the note transposition
// ---------------------------------------------------------------------------

/// The chord the style follows (`FUN_0069bf16`): root 0..11, XF chord type
/// 0..34, on-bass note (0x7F none) and bass chord type (0x7F none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub root: u8,
    pub typ: u8,
    pub bass: u8,
    pub btype: u8,
}

impl Default for Chord {
    fn default() -> Self {
        Chord { root: 0, typ: 0, bass: 0x7F, btype: 0x7F }
    }
}

/// XF chord root byte (high nibble 3 = natural, low nibble 1..7 = C..B).
fn xf_root(b: u8) -> Option<u8> {
    const STEP: [i32; 8] = [0, 0, 2, 4, 5, 7, 9, 11];
    let n = (b & 0x0F) as usize;
    if n == 0 || n > 7 {
        return None;
    }
    Some((STEP[n] + (b >> 4) as i32 - 3).rem_euclid(12) as u8)
}

impl Chord {
    /// From an XF chord meta's data (`43 7B 01 cr ct bn bt`).
    pub fn from_xf(data: &[u8]) -> Option<Chord> {
        if data.len() < 7 || data[..3] != [0x43, 0x7B, 0x01] {
            return None;
        }
        Some(Chord {
            root: xf_root(data[3]).unwrap_or(0),
            typ: data[4].min(0x22),
            bass: xf_root(data[5]).unwrap_or(0x7F),
            btype: data[6],
        })
    }
}

/// The song's chord changes (XF chord meta events), in time order.
pub fn chord_line(tracks: &[EditTrack]) -> Vec<(u32, Chord)> {
    let mut v: Vec<(u32, Chord)> = tracks
        .iter()
        .flat_map(|t| &t.others)
        .filter_map(|e| match e {
            Event::Meta { t, mtype: 0x7F, data } => Chord::from_xf(data).map(|c| (*t, c)),
            _ => None,
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v
}

fn chord_at(line: &[(u32, Chord)], t: u32) -> Chord {
    let i = line.partition_point(|x| x.0 <= t);
    if i == 0 { Chord::default() } else { line[i - 1].1 }
}

/// XGworks' note-transposition tables (XGworks.exe 0x711860: degree of a
/// note per [NTT][source chord][interval]; 0x712238: its shift per
/// [NTT][degree][chord type][interval]).
pub struct Tables {
    degree: Vec<u8>,
    shift: Vec<i8>,
}

const DEG_AT: usize = 0x711860 - 0x401000;
const SHIFT_AT: usize = 0x712238 - 0x401000;
const DEG_LEN: usize = 6 * 35 * 12;
const SHIFT_LEN: usize = 6 * 9 * 35 * 12;

static TABLES: OnceLock<Tables> = OnceLock::new();

/// Read the tables from XGworks.exe's bytes (once; later calls are ignored).
/// Returns whether they are in place.
pub fn set_tables(exe: &[u8]) -> bool {
    // the root step table right after them (C D E F G A B) checks the image
    let ok = exe.len() > SHIFT_AT + SHIFT_LEN + 8 && exe[SHIFT_AT + SHIFT_LEN..SHIFT_AT + SHIFT_LEN + 7] == [0, 2, 4, 5, 7, 9, 11];
    if ok {
        let _ = TABLES.set(Tables {
            degree: exe[DEG_AT..DEG_AT + DEG_LEN].to_vec(),
            shift: exe[SHIFT_AT..SHIFT_AT + SHIFT_LEN].iter().map(|&b| b as i8).collect(),
        });
    }
    TABLES.get().is_some()
}

pub fn has_tables() -> bool {
    TABLES.get().is_some()
}

/// The note `note` of a phrase played over `ch` (`FUN_0069ab35`); `None` =
/// the part is silent for that chord. `root_only` = to the chord's root.
pub fn style_note(note: u8, ct: &[u8], ch: Chord, root_only: bool) -> Option<u8> {
    use ctab::*;
    if ct.len() < LEN {
        return Some(note);
    }
    let (root, typ, bass) = (ch.root as i32 % 12, (ch.typ as usize).min(34), ch.bass as i32);
    if ct[NOTE_ON + root as usize] == 0 || ct[CHORD_ON + typ] == 0 {
        return None;
    }
    let Some(tb) = TABLES.get() else { return Some(note) };
    let (sr, sc, ntt) = (ct[SRC_ROOT] as i32 % 12, (ct[SRC_CHORD] as usize).min(34), ct[NTT] as usize);
    if ntt > 5 {
        return Some(note);
    }
    let deg = |iv: i32| tb.degree[ntt * 420 + sc * 12 + iv.rem_euclid(12) as usize] as usize;
    let shift = |d: usize, iv: i32| tb.shift.get(ntt * 3780 + d * 420 + typ * 12 + iv.rem_euclid(12) as usize).copied().unwrap_or(0) as i32;
    let on_bass = ntt == 3 && bass < 12 && ch.btype == 0x7F;
    let mut n = note as i32;
    match ct[NTR] {
        0 => {
            if on_bass && (sr == n % 12 || root_only) {
                n = n / 12 * 12 + bass;
            } else {
                if n < sr {
                    n += 12;
                }
                n -= sr;
                if root_only {
                    n = n / 12 * 12;
                }
                n += root + shift(deg(n), n);
            }
            if (ct[HIGH_KEY] as i32) < root {
                n -= 12;
            }
        }
        1 => {
            let mut d = deg(n % 12 - sr);
            if (4..=6).contains(&d) {
                d -= ((root + 13 - sr).rem_euclid(12) / 4) as usize;
                if d < 4 {
                    d += 3;
                }
            } else if (7..=8).contains(&d) {
                d -= ((root + 14 - sr).rem_euclid(12) / 6) as usize;
                if d < 7 {
                    d += 2;
                }
            }
            n += shift(d, n % 12 - root);
            if root_only {
                n = n / 12 * 12 + root;
            } else if on_bass && n % 12 == root {
                n = n / 12 * 12 + bass;
            }
        }
        _ => {}
    }
    let (lo, hi) = (ct[LOW] as i32, ct[HIGH] as i32);
    if lo <= hi {
        while n > hi {
            n -= 12;
        }
        while n < lo {
            n += 12;
        }
    }
    Some((n & 0x7F) as u8)
}

// ---------------------------------------------------------------------------
// playing
// ---------------------------------------------------------------------------

fn set_channel(e: &Event, ch: u8) -> Event {
    match e {
        Event::Note { t, note, vel, gate, .. } => Event::Note { t: *t, ch, note: *note, vel: *vel, gate: *gate },
        Event::Chan { t, data } if !data.is_empty() => {
            let mut d = data.clone();
            d[0] = d[0] & 0xF0 | ch;
            Event::Chan { t: *t, data: d }
        }
        other => other.clone(),
    }
}

/// One note of a phrase at `t`..`t + gate` over the chord line, split where
/// the chord changes as its retrigger rule says.
fn expand_note(out: &mut Vec<Event>, line: &[(u32, Chord)], ct: &[u8], (t, ch, note, vel, gate): (u32, u8, u8, u8, u32)) {
    let end = t + gate;
    let rtr = ct.get(ctab::RTR).copied().unwrap_or(0);
    let Some(mut cur) = style_note(note, ct, chord_at(line, t), false) else { return };
    let mut from = t;
    let changes = line.iter().filter(|x| x.0 > t && x.0 < end).map(|x| (x.0, x.1));
    for (at, c) in changes {
        let next = match rtr {
            1 | 3 => style_note(note, ct, c, false),
            2 | 4 => Some((note / 12 * 12 + c.root) & 0x7F),
            _ => None,
        };
        let Some(next) = next else {
            out.push(Event::Note { t: from, ch, note: cur, vel, gate: at - from });
            return;
        };
        if next == cur && rtr <= 2 {
            continue; // pitch shift: the note just sounds on
        }
        out.push(Event::Note { t: from, ch, note: cur, vel, gate: at - from });
        if rtr <= 2 {
            // pitch shift: portamento control from the note sounding so far
            out.push(Event::Chan { t: at, data: vec![0xB0 | ch, 0x54, cur] });
        }
        cur = next;
        from = at;
    }
    out.push(Event::Note { t: from, ch, note: cur, vel, gate: end - from });
}

/// The events the song's style blocks play (absolute ticks), with the
/// Style track's part mute / solo and Setup switch applied.
pub fn style_events(tracks: &[EditTrack]) -> Vec<Event> {
    style_events_of(tracks, None)
}

/// As `style_events`, only for the block `only` (index in time order) when
/// given (Expand to MIDI tracks).
pub fn style_events_of(tracks: &[EditTrack], only: Option<usize>) -> Vec<Event> {
    let styles: Vec<&StyleBlock> = {
        let mut v: Vec<&StyleBlock> = tracks.iter().flat_map(|t| &t.styles).collect();
        v.sort_by_key(|s| s.start);
        v
    };
    if styles.is_empty() {
        return Vec::new();
    }
    let st = style_trk(tracks);
    let any_solo = st[s4st::SOLO..s4st::SOLO + 16].iter().any(|&b| b != 0);
    let audible = |ch: u8| {
        let c = ch as usize;
        if any_solo { st[s4st::SOLO + c] != 0 } else { st[s4st::MUTE + c] == 0 }
    };
    let setup_on = st[s4st::SETUP] != 0;
    // the Style track's Trns moves the chords (`FUN_0069ab35`'s offset)
    let ofs = st[s4st::TRANS_OFS] as i8 as i32;
    let line: Vec<(u32, Chord)> = chord_line(tracks)
        .into_iter()
        .map(|(t, mut c)| {
            if ofs != 0 {
                c.root = (c.root as i32 + ofs).rem_euclid(12) as u8;
                if c.bass < 12 {
                    c.bass = (c.bass as i32 + ofs).rem_euclid(12) as u8;
                }
            }
            (t, c)
        })
        .collect();
    let mut out = Vec::new();
    for (k, s) in styles.iter().enumerate() {
        if only.is_some_and(|o| o != k) {
            continue;
        }
        let stop = styles.get(k + 1).map_or(s.end, |n| n.start.min(s.end));
        if stop <= s.start {
            continue;
        }
        let sect = s.section_clock.max(1);
        for (slot, ph) in s.phrases.iter().enumerate() {
            let Some(ph) = ph else { continue };
            let ch = ph.dest();
            // the block's mute is by part (the destination channel), as
            // `CPhraseBlk::Play` checks it
            if s.mute[ch as usize] != 0 || !audible(ch) {
                continue;
            }
            let tr = if st[s4st::TRANS_ON + ch as usize] != 0 { st[s4st::TRANS + ch as usize] as i8 as i32 } else { 0 };
            let mut seg = s.start;
            while seg < stop {
                let seg_end = (seg + sect).min(stop);
                if setup_on {
                    if slot == 0 {
                        // slot 0's setup = the style's SysEx (`PlaySetup()`)
                        if let Some(Some(su)) = s.setup.first() {
                            out.extend(su.iter().filter(|e| matches!(e, Event::Sysex { .. })).map(|e| at(e.clone(), seg)));
                        }
                    } else if let Some(Some(su)) = s.setup.get(slot) {
                        out.extend(su.iter().map(|e| at(set_channel(e, ch), seg)));
                    }
                }
                for e in &ph.events {
                    let t = seg + e.t();
                    if t >= seg_end {
                        break;
                    }
                    match e {
                        Event::Note { note, vel, gate, .. } => {
                            let gate = (*gate).min(seg_end - t).max(1);
                            let n0 = out.len();
                            expand_note(&mut out, &line, &ph.ctab, (t, ch, *note, *vel, gate));
                            // the part's own transpose (Style track Properties)
                            if tr != 0 {
                                for e in &mut out[n0..] {
                                    match e {
                                        Event::Note { note, .. } => *note = (*note as i32 + tr).clamp(0, 127) as u8,
                                        Event::Chan { data, .. } if data.len() == 3 && data[1] == 0x54 => {
                                            data[2] = (data[2] as i32 + tr).clamp(0, 127) as u8
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        Event::Meta { .. } => {}
                        other => out.push(set_channel(&other.shifted(seg), ch)),
                    }
                }
                seg = seg_end;
            }
        }
    }
    out
}

/// A setup event at the section start (setup blocks are sent at once).
fn at(e: Event, seg: u32) -> Event {
    e.shifted(seg.wrapping_sub(e.t()))
}

/// The tempo changes the style blocks make (their own tempo, when the
/// block's and the Style track's Style Tempo switches are on).
pub fn style_tempos(tracks: &[EditTrack]) -> Vec<(u32, u32)> {
    let st = style_trk(tracks);
    if st[s4st::TEMPO] == 0 {
        return Vec::new();
    }
    let mut v: Vec<(u32, u32)> = tracks
        .iter()
        .flat_map(|t| &t.styles)
        .filter(|s| s.tempo_on)
        .map(|s| (s.start, u32::from_be_bytes([0, s.tempo[0], s.tempo[1], s.tempo[2]])))
        .filter(|x| x.1 > 0)
        .collect();
    v.sort_by_key(|x| x.0);
    v
}

/// The Style track's name (S4ST, after the switches).
pub fn track_name(st: &[u8]) -> String {
    let mut i = s4st::NAME;
    if i >= st.len() { String::new() } else { read_text(st, &mut i) }
}

pub fn set_track_name(st: &mut Vec<u8>, name: &str) {
    st.truncate(s4st::NAME);
    st.resize(s4st::NAME, 0);
    write_text(st, name);
}

impl StyleBlock {
    /// Bars the block spans (its measure length).
    pub fn bars(&self) -> u32 {
        (self.end.saturating_sub(self.start) + self.meas_clock.max(1) - 1) / self.meas_clock.max(1)
    }
    /// Tempo in BPM (from µs per quarter).
    pub fn bpm(&self) -> f64 {
        let us = u32::from_be_bytes([0, self.tempo[0], self.tempo[1], self.tempo[2]]);
        if us == 0 { 0.0 } else { 60_000_000.0 / us as f64 }
    }
    /// Split at `at` (inside the block): this one ends there, the returned
    /// one starts there (Scissors; the pattern starts again at the cut).
    pub fn split(&mut self, at: u32) -> Option<StyleBlock> {
        if at <= self.start || at >= self.end {
            return None;
        }
        let mut b = self.clone();
        b.start = at;
        self.end = at;
        Some(b)
    }
}

/// Keep the style blocks in time order (playing and the lane rely on it).
pub fn sort_blocks(v: &mut [StyleBlock]) {
    v.sort_by_key(|s| s.start);
}

/// Glue (Bond): the first block reaches to the end of the last; the others
/// go. The first keeps its style and section (Track.hlp), a gap between is
/// filled with it.
pub fn glue(v: &mut Vec<StyleBlock>, idx: &[usize]) -> Option<usize> {
    let mut idx: Vec<usize> = idx.iter().copied().filter(|&i| i < v.len()).collect();
    idx.sort();
    idx.dedup();
    if idx.len() < 2 {
        return None;
    }
    let end = idx.iter().map(|&i| v[i].end).max().unwrap_or(0);
    let first = idx[0];
    v[first].end = end;
    for &i in idx[1..].iter().rev() {
        v.remove(i);
    }
    Some(first)
}

/// Expand to MIDI tracks: the block's parts as new tracks, one per channel
/// (named after the part's phrase), the chords applied as they play.
pub fn expand(tracks: &[EditTrack], only: usize) -> Vec<EditTrack> {
    let ev = style_events_of(tracks, Some(only));
    let mut names: [String; 16] = Default::default();
    if let Some(s) = tracks.iter().flat_map(|t| &t.styles).nth(only) {
        for ph in s.phrases.iter().flatten() {
            let n = &mut names[ph.dest() as usize];
            if n.is_empty() {
                *n = ph.name();
            }
        }
    }
    let mut per: Vec<Vec<Event>> = vec![Vec::new(); 16];
    for e in ev {
        let ch = match &e {
            Event::Note { ch, .. } => *ch,
            Event::Chan { data, .. } => data.first().map_or(0, |b| b & 0x0F),
            _ => 0, // the style's SysEx goes with its first part
        };
        per[ch as usize].push(e);
    }
    let first = per.iter().position(|v| v.iter().any(|e| !matches!(e, Event::Sysex { .. })));
    if let Some(f) = first {
        let sx: Vec<Event> = per[0].iter().filter(|e| matches!(e, Event::Sysex { .. })).cloned().collect();
        if f != 0 && !sx.is_empty() {
            per[0].retain(|e| !matches!(e, Event::Sysex { .. }));
            per[f].splice(0..0, sx);
        }
    }
    let mut out = Vec::new();
    for (ch, evs) in per.into_iter().enumerate() {
        if evs.iter().all(|e| matches!(e, Event::Sysex { .. })) {
            continue;
        }
        let mut t = EditTrack { name: names[ch].clone(), channel: ch as u8, ..Default::default() };
        for e in evs {
            match e {
                Event::Note { t: tk, note, vel, gate, .. } => t.notes.push(crate::EditNote { tick: tk, dur: gate, pitch: note, vel }),
                other => t.others.push(other),
            }
        }
        t.notes.sort_by_key(|n| n.tick);
        t.others.sort_by_key(|e| e.t());
        out.push(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ct(ntr: u8, ntt: u8, src_root: u8, src_chord: u8, rtr: u8) -> Vec<u8> {
        let mut c = vec![0u8; ctab::LEN];
        c[ctab::DEST_CH] = 11;
        for k in 0..47 {
            c[ctab::NOTE_ON + k] = 1;
        }
        c[ctab::SRC_ROOT] = src_root;
        c[ctab::SRC_CHORD] = src_chord;
        c[ctab::NTR] = ntr;
        c[ctab::NTT] = ntt;
        c[ctab::HIGH_KEY] = 11;
        c[ctab::LOW] = 0;
        c[ctab::HIGH] = 127;
        c[ctab::RTR] = rtr;
        c
    }

    #[test]
    fn xf_chords() {
        // F#m7 on A: cr = 0x44 (F, #), type 0x0B? (any), bass 0x36 (A natural)
        let c = Chord::from_xf(&[0x43, 0x7B, 0x01, 0x44, 0x08, 0x36, 0x7F]).unwrap();
        assert_eq!((c.root, c.typ, c.bass, c.btype), (6, 8, 9, 0x7F));
        assert_eq!(Chord::from_xf(&[0x43, 0x7B, 0x01, 0x31, 0, 0x7F, 0x7F]).unwrap().bass, 0x7F);
        assert_eq!(xf_root(0x27), Some(10)); // Bb
    }

    #[test]
    fn mute_masks_and_no_tables() {
        let mut c = ct(0, 0, 0, 0, 0);
        if !has_tables() {
            assert_eq!(style_note(64, &c, Chord::default(), false), Some(64));
        }
        c[ctab::CHORD_ON + 5] = 0;
        assert_eq!(style_note(64, &c, Chord { typ: 5, ..Chord::default() }, false), None);
        c[ctab::NOTE_ON + 2] = 0;
        assert_eq!(style_note(64, &c, Chord { root: 2, ..Chord::default() }, false), None);
    }

    #[test]
    fn style_block_roundtrip() {
        let mut ph = StylePhrase { events: vec![Event::Note { t: 0, ch: 0, note: 60, vel: 100, gate: 120 }], ctab: ct(0, 2, 0, 2, 3) };
        ph.ctab[ctab::NAME..ctab::NAME + 8].copy_from_slice(b"Piano   ");
        let mut phrases = vec![None; 16];
        phrases[0] = Some(ph);
        let mut setup = vec![None; 16];
        setup[0] = Some(vec![Event::Sysex { t: 0, status: 0xF0, data: vec![0x43, 0x10, 0x4C, 0, 0, 0x7E, 0, 0xF7] }]);
        let s = StyleBlock {
            numerator: 4,
            denominator: 2,
            meas_clock: 1920,
            section_clock: 7680,
            tempo: [0x07, 0xA1, 0x20],
            start: 1920,
            end: 17280,
            reserved: vec![0; 32],
            setup,
            phrases,
            file: "C:\\STYLE\\x.STX".into(),
            style: "Pop".into(),
            section: "Main A".into(),
            ..Default::default()
        };
        let mut pool = vec![vec![0u8; 4]];
        let p = s.encode(&mut pool);
        let refs: Vec<&[u8]> = pool.iter().map(|b| b.as_slice()).collect();
        let back = StyleBlock::parse(&p, &refs).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.phrases[0].as_ref().unwrap().name(), "Piano");
        assert_eq!(back.label(), "Main A");
    }

    #[test]
    fn plays_looped_on_dest_channel() {
        let ph = StylePhrase { events: vec![Event::Note { t: 0, ch: 0, note: 60, vel: 100, gate: 100 }], ctab: ct(2, 0, 0, 0, 0) };
        let mut phrases = vec![None; 16];
        phrases[3] = Some(ph);
        let s = StyleBlock { section_clock: 480, start: 0, end: 1440, phrases, setup: vec![None; 16], ..Default::default() };
        let tr = vec![EditTrack { styles: vec![s], ..Default::default() }];
        let ev = style_events(&tr);
        let notes: Vec<(u32, u8, u8)> = ev
            .iter()
            .filter_map(|e| match e {
                Event::Note { t, ch, note, .. } => Some((*t, *ch, *note)),
                _ => None,
            })
            .collect();
        assert_eq!(notes, vec![(0, 11, 60), (480, 11, 60), (960, 11, 60)]);
        let ex = expand(&tr, 0);
        assert_eq!(ex.len(), 1);
        assert_eq!((ex[0].channel, ex[0].notes.len()), (11, 3));
    }

    #[test]
    fn split_glue_tempo() {
        let s = StyleBlock { start: 0, end: 7680, meas_clock: 1920, section_clock: 3840, tempo_on: true, tempo: [0x07, 0xA1, 0x20], ..Default::default() };
        let mut a = s.clone();
        let b = a.split(1920).unwrap();
        assert_eq!((a.start, a.end, b.start, b.end, a.bars(), b.bars()), (0, 1920, 1920, 7680, 1, 3));
        assert!(a.clone().split(0).is_none());
        let mut v = vec![a, b];
        assert_eq!(glue(&mut v, &[0, 1]), Some(0));
        assert_eq!((v.len(), v[0].end), (1, 7680));
        assert!((s.bpm() - 120.0).abs() < 0.01);
        let mut st = crate::default_s4st();
        let tr = vec![EditTrack { styles: vec![s], style_trk: st.clone(), ..Default::default() }];
        assert!(style_tempos(&tr).is_empty()); // the track's switch is off
        st[s4st::TEMPO] = 1;
        set_track_name(&mut st, "Style");
        assert_eq!(track_name(&st), "Style");
        let tr = vec![EditTrack { styles: tr[0].styles.clone(), style_trk: st, ..Default::default() }];
        assert_eq!(style_tempos(&tr), vec![(0, 500_000)]);
    }
}
