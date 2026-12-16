//! Staff window (Staff.hlp, ref. orig_shots/staff_1.png): the Piano Roll's
//! time axis and tools, but the track drawn as notation — clef, key and
//! time signature on the left, note heads on a 5-line staff (treble, bass
//! or grand staff), stems, flags / beams within a beat, dots, ties across
//! bar lines, accidentals by the key signature, rests in the gaps.
//! Glyphs (clefs, accidentals, rests, flags, digits) come from XGworks'
//! own XGmusic.ttf (XG4), symbol code points U+F0xx; heads, stems, beams
//! and ties are drawn.
//!
//! The roll works on a "virtual pitch" (row); here a row is a diatonic step
//! (C = 0, D = 1 … one octave = 7), so the roll's linear y mapping places
//! notes on lines and spaces (`key_h` = half a staff space).

use eframe::egui::{self, Color32, FontFamily, FontId, Painter, Pos2, Stroke, Vec2};
use xgworks_core::EditNote;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clef {
    Treble,
    Bass,
    Grand,
    /// C clef on the middle line (Setup ▸ Layout "アルト").
    Alto,
    /// C clef on the fourth line (Setup ▸ Layout "テナー").
    Tenor,
}

#[derive(Clone, Debug)]
pub struct StaffInfo {
    /// Key signature at the song start: sharps (+) / flats (−).
    pub sf: i8,
    /// Time signature at the song start.
    pub ts_num: u32,
    pub ts_den: u32,
    /// Key changes later in the song: (tick, sharps), in time order.
    pub keys: Vec<(u32, i8)>,
    /// Time signature changes later in the song: (tick of the bar it
    /// starts, numerator, denominator), in time order.
    pub sigs: Vec<(u32, u32, u32)>,
    pub clef: Clef,
    /// Written = sounding + this (guitar / bass are written an octave up).
    pub written: i8,
    /// Setup ▸ Display Quantize: the shortest value shown (4, 8, 16, 32 =
    /// quarter … 32nd note); notes are drawn on that grid. XGworks: 16th.
    pub min_div: u32,
}

impl Default for StaffInfo {
    fn default() -> Self {
        StaffInfo { sf: 0, ts_num: 4, ts_den: 4, keys: Vec::new(), sigs: Vec::new(), clef: Clef::Treble, written: 0, min_div: 16 }
    }
}

/// Lines of the treble (E4 G4 B4 D5 F5) and bass (G2 B2 D3 F3 A3) staff, as steps.
pub const TREBLE_LINES: [i32; 5] = [37, 39, 41, 43, 45];
pub const BASS_LINES: [i32; 5] = [25, 27, 29, 31, 33];
/// Alto (F3 A3 C4 E4 G4) and tenor (D3 F3 A3 C4 E4) staff lines, as steps.
pub const ALTO_LINES: [i32; 5] = [31, 33, 35, 37, 39];
pub const TENOR_LINES: [i32; 5] = [29, 31, 33, 35, 37];
const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B (letters C=0)
const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
const LETTER_PC: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Alteration the key gives a letter (−1, 0, +1).
pub fn key_alt(sf: i8, letter: usize) -> i32 {
    if sf > 0 {
        if SHARP_ORDER[..sf as usize].contains(&letter) {
            return 1;
        }
    } else if sf < 0 && FLAT_ORDER[..(-sf) as usize].contains(&letter) {
        return -1;
    }
    0
}

/// (step, alteration) of a MIDI pitch, spelled with sharps in sharp keys
/// (and C), flats in flat keys.
pub fn spell(p: u8, sf: i8) -> (i32, i32) {
    let pc = p as i32 % 12;
    let oct = p as i32 / 12;
    let (letter, alt) = if sf < 0 {
        [(0, 0), (1, -1), (1, 0), (2, -1), (2, 0), (3, 0), (4, -1), (4, 0), (5, -1), (5, 0), (6, -1), (6, 0)][pc as usize]
    } else {
        [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (3, 1), (4, 0), (4, 1), (5, 0), (5, 1), (6, 0)][pc as usize]
    };
    // a key's own spelling wins (E# / Cb are not used)
    (oct * 7 + letter, alt)
}

/// The pitch a step gets in the key (for entering / moving notes).
pub fn pitch_of_step(step: i32, sf: i8) -> u8 {
    let (oct, letter) = (step.div_euclid(7), step.rem_euclid(7) as usize);
    (oct * 12 + LETTER_PC[letter] + key_alt(sf, letter)).clamp(0, 127) as u8
}

/// Clef for a track: treble / bass by the notes' middle, grand for a wide range.
pub fn clef_for(notes: &[EditNote]) -> Clef {
    if notes.is_empty() {
        return Clef::Treble;
    }
    let mut p: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
    p.sort();
    let (lo, hi, mid) = (p[p.len() / 10], p[p.len() * 9 / 10], p[p.len() / 2]);
    if lo < 53 && hi > 67 {
        Clef::Grand
    } else if mid < 60 {
        Clef::Bass
    } else {
        Clef::Treble
    }
}

/// Note values (ticks for ppqn) from the whole note down to the 32nd:
/// (ticks, flags, dotted, open head, stem).
fn values(ppqn: u32) -> Vec<(u32, u8, bool, bool, bool)> {
    let q = ppqn;
    vec![
        (q * 4, 0, false, true, false),
        (q * 3, 0, true, true, true),
        (q * 2, 0, false, true, true),
        (q * 3 / 2, 0, true, false, true),
        (q, 0, false, false, true),
        (q * 3 / 4, 1, true, false, true),
        (q / 2, 1, false, false, true),
        (q * 3 / 8, 2, true, false, true),
        (q / 4, 2, false, false, true),
        (q / 8, 3, false, false, true),
    ]
}

/// Split `len` ticks into note values (largest first); tiny rests of the
/// grid are dropped.
fn decompose(len: u32, ppqn: u32, min: u32) -> Vec<(u32, u8, bool, bool, bool)> {
    // no value shorter than the display grid, no dot that needs a shorter one
    let vals: Vec<_> = values(ppqn).into_iter().filter(|v| v.0 >= min && (!v.2 || v.0 >= 3 * min)).collect();
    let min = min.max(1);
    let mut out = Vec::new();
    let mut left = len;
    while left + min / 2 >= min && out.len() < 8 {
        let Some(v) = vals.iter().find(|v| v.0 <= left + min / 2) else { break };
        out.push(*v);
        left = left.saturating_sub(v.0);
    }
    if out.is_empty() {
        out.push(*vals.last().unwrap());
    }
    out
}

/// One drawn head: a piece of a note between bar lines.
struct Piece {
    tick: u32,
    step: i32,
    alt: i32,
    flags: u8,
    dotted: bool,
    open: bool,
    stem: bool,
    sel: bool,
    /// Tied to the next piece of the same note.
    tie: bool,
}

fn glyph(code: u32) -> String {
    char::from_u32(0xF000 + code).map(|c| c.to_string()).unwrap_or_default()
}

fn music(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("xgmusic".into()))
}

pub fn has_font(ctx: &egui::Context) -> bool {
    ctx.fonts(|f| f.families().contains(&FontFamily::Name("xgmusic".into())))
}

/// Where the notation is drawn: the screen (egui Painter) or an SVG page.
pub trait Canvas {
    fn line_segment(&self, pts: [Pos2; 2], stroke: Stroke);
    fn circle_filled(&self, c: Pos2, r: f32, col: Color32);
    fn add(&self, shape: egui::Shape);
    fn rect_filled(&self, r: egui::Rect, rounding: f32, col: Color32);
    fn text(&self, pos: Pos2, align: egui::Align2, text: &str, font: FontId, col: Color32);
    /// A music glyph with the top of its ink at `at` (every XGmusic glyph
    /// starts at the font's ascender line; one em = 4 staff spaces here).
    fn glyph(&self, at: Pos2, code: u32, size: f32, col: Color32);
    fn music_font(&self) -> bool;
}

impl Canvas for Painter {
    fn line_segment(&self, pts: [Pos2; 2], stroke: Stroke) {
        Painter::line_segment(self, pts, stroke);
    }
    fn circle_filled(&self, c: Pos2, r: f32, col: Color32) {
        Painter::circle_filled(self, c, r, col);
    }
    fn add(&self, shape: egui::Shape) {
        Painter::add(self, shape);
    }
    fn rect_filled(&self, r: egui::Rect, rounding: f32, col: Color32) {
        Painter::rect_filled(self, r, rounding, col);
    }
    fn text(&self, pos: Pos2, align: egui::Align2, text: &str, font: FontId, col: Color32) {
        Painter::text(self, pos, align, text, font, col);
    }
    fn glyph(&self, at: Pos2, code: u32, size: f32, col: Color32) {
        let g = self.layout_no_wrap(glyph(code), music(size), col);
        self.galley(at, g, col);
    }
    fn music_font(&self) -> bool {
        has_font(self.ctx())
    }
}

fn put(p: &dyn Canvas, at: Pos2, code: u32, size: f32, col: Color32) {
    p.glyph(at, code, size, col);
}

/// Everything the staff drawing needs from the roll.
pub struct View<'a> {
    pub x_of: &'a dyn Fn(u32) -> f32,
    /// y of a step's line / space centre.
    pub y_step: &'a dyn Fn(i32) -> f32,
    pub half: f32,
    pub left: f32,
    pub right: f32,
    pub gx0: f32,
    pub ppqn: u32,
    /// Room after the key / time signature changes the time axis leaves
    /// (`StaffInfo::change_gaps`); empty where it is linear.
    pub gaps: &'a [(u32, f32)],
}

impl View<'_> {
    /// x of the bar line at `t`: before the room a change there leaves.
    fn bar_x(&self, t: u32) -> f32 {
        (self.x_of)(t) - self.gaps.iter().find(|g| g.0 == t).map_or(0.0, |g| g.1)
    }
}

/// The Staff's time axis: `ppt` pixels a tick from `t0` at `gx0`, with the
/// room of every change after `t0` (`gaps`: tick, width, in time order)
/// added after its bar line, so the new key / time signature does not
/// cover the bar's first notes.
#[derive(Clone)]
pub struct Axis {
    pub gx0: f32,
    pub t0: f32,
    pub ppt: f32,
    pub gaps: Vec<(u32, f32)>,
}

impl Axis {
    pub fn new(gx0: f32, t0: f32, ppt: f32, gaps: Vec<(u32, f32)>) -> Self {
        let gaps = gaps.into_iter().filter(|g| g.0 as f32 > t0).collect();
        Axis { gx0, t0, ppt, gaps }
    }

    pub fn x_of(&self, t: u32) -> f32 {
        let room: f32 = self.gaps.iter().take_while(|g| g.0 <= t).map(|g| g.1).sum();
        self.gx0 + (t as f32 - self.t0) * self.ppt + room
    }

    /// The tick at `x`; inside a change's room, the change's tick.
    pub fn tick_of(&self, x: f32) -> u32 {
        let mut room = 0.0;
        for &(c, w) in &self.gaps {
            let xc = self.gx0 + (c as f32 - self.t0) * self.ppt + room;
            if x < xc {
                break;
            }
            if x < xc + w {
                return c;
            }
            room += w;
        }
        ((x - room - self.gx0) / self.ppt + self.t0).max(0.0) as u32
    }
}

/// Extra rows between the treble and bass staff of the grand staff.
pub const GRAND_GAP: i32 = 4;

/// A note as the Staff shows it: start and end rounded to the display grid
/// `q`, at least `q` long.
pub fn quantize_shown(n: &EditNote, q: u32) -> EditNote {
    let q = q.max(1);
    let round = |t: u32| (t + q / 2) / q * q;
    let start = round(n.tick);
    let end = round(n.tick + n.dur).max(start + q);
    EditNote { tick: start, dur: end - start, ..n.clone() }
}

impl StaffInfo {
    /// Ticks of the Display Quantize grid.
    pub fn grid(&self, ppqn: u32) -> u32 {
        (ppqn * 4 / self.min_div.clamp(4, 32)).max(1)
    }

    /// Display row of a step (the grand staff leaves a gap below middle C).
    pub fn row(&self, step: i32) -> i32 {
        if self.clef == Clef::Grand && step < 35 {
            step - GRAND_GAP
        } else {
            step
        }
    }

    /// Step of a display row (rows in the gap count as middle C).
    pub fn step_of_row(&self, row: i32) -> i32 {
        if self.clef == Clef::Grand && row < 35 {
            (row + GRAND_GAP).min(35)
        } else {
            row
        }
    }

    /// The song's key / time signature events (FF 59 / FF 58: tick and
    /// sharps, tick and num / den) into the start values and the changes.
    /// A time signature takes effect at the bar it falls in, rounded up
    /// (as the measure numbers count, listev::TimeMap).
    pub fn set_changes(&mut self, mut keys: Vec<(u32, i8)>, mut sigs: Vec<(u32, u32, u32)>, ppqn: u32) {
        keys.sort_by_key(|k| k.0);
        sigs.sort_by_key(|s| s.0);
        self.keys.clear();
        self.sigs.clear();
        for (t, sf) in keys {
            let sf = sf.clamp(-7, 7);
            if t == 0 {
                self.sf = sf;
            } else if self.sf_at(t) != sf {
                self.keys.retain(|k| k.0 != t);
                self.keys.push((t, sf));
            }
        }
        for (t, n, d) in sigs {
            if n == 0 {
                continue;
            }
            let d = d.clamp(1, 64);
            let (start, len) = self.bar_at(t, ppqn);
            let at = if start == t { t } else { start + len };
            if at == 0 {
                (self.ts_num, self.ts_den) = (n, d);
            } else if self.sig_at(at) != (n, d) {
                self.sigs.retain(|s| s.0 < at);
                self.sigs.push((at, n, d));
            }
        }
    }

    /// The key in force at `t`.
    pub fn sf_at(&self, t: u32) -> i8 {
        self.keys.iter().take_while(|k| k.0 <= t).last().map_or(self.sf, |k| k.1)
    }

    /// The time signature in force at `t`.
    pub fn sig_at(&self, t: u32) -> (u32, u32) {
        self.sigs.iter().take_while(|s| s.0 <= t).last().map_or((self.ts_num, self.ts_den), |s| (s.1, s.2))
    }

    /// The bar `t` falls in: (start tick, length).
    pub fn bar_at(&self, t: u32, ppqn: u32) -> (u32, u32) {
        let from = self.sigs.iter().take_while(|s| s.0 <= t).last().map_or(0, |s| s.0);
        let (n, d) = self.sig_at(t);
        let len = (ppqn * 4 * n.max(1) / d.max(1)).max(1);
        (from + (t - from) / len * len, len)
    }

    /// Beat length at `t`.
    fn beat_at(&self, t: u32, ppqn: u32) -> u32 {
        (ppqn * 4 / self.sig_at(t).1.max(1)).max(1)
    }

    /// The values in force at `t` as the start values (a staff's head
    /// drawn there: key and time signature of that point).
    pub fn at(&self, t: u32) -> StaffInfo {
        let (n, d) = self.sig_at(t);
        StaffInfo { sf: self.sf_at(t), ts_num: n, ts_den: d, keys: Vec::new(), sigs: Vec::new(), ..self.clone() }
    }

    fn staves(&self) -> Vec<[i32; 5]> {
        match self.clef {
            Clef::Treble => vec![TREBLE_LINES],
            Clef::Bass => vec![BASS_LINES],
            Clef::Grand => vec![TREBLE_LINES, BASS_LINES],
            Clef::Alto => vec![ALTO_LINES],
            Clef::Tenor => vec![TENOR_LINES],
        }
    }

    /// The top line of the first staff and the bottom line of the last, as steps.
    pub fn outer_lines(&self) -> (i32, i32) {
        let s = self.staves();
        (s[0][4], s[s.len() - 1][0])
    }

    /// The step in the middle of the staves (where a new view is centred).
    pub fn centre(&self) -> f32 {
        let (top, bottom) = self.outer_lines();
        (self.row(top) + self.row(bottom)) as f32 / 2.0
    }

    /// Staff lines, clef, key and time signature (left of `gx0`).
    pub fn draw_staff(&self, p: &dyn Canvas, v: &View) {
        let font = p.music_font();
        let space = v.half * 2.0;
        let size = space * 4.0;
        for lines in self.staves() {
            for &l in &lines {
                let y = (v.y_step)(l);
                p.line_segment([Pos2::new(v.left + 4.0, y), Pos2::new(v.right, y)], Stroke::new(1.0_f32, Color32::BLACK));
            }
            let treble = lines == TREBLE_LINES;
            let c_clef = lines == ALTO_LINES || lines == TENOR_LINES;
            // clef: treble curls around G4 (line 2), bass dots around F3 (line 4),
            // the C clef (XGmusic U+F022) centred on middle C's line
            let mut x = v.left + 8.0;
            if font {
                let top = (v.y_step)(lines[4]);
                if treble {
                    put(p, Pos2::new(x, top - space * 1.5), 0x26, size, Color32::BLACK);
                } else if c_clef {
                    let up = if lines == TENOR_LINES { space } else { 0.0 };
                    put(p, Pos2::new(x, top - up), 0x22, size, Color32::BLACK);
                } else {
                    put(p, Pos2::new(x, top), 0x27, size, Color32::BLACK);
                }
            } else {
                let name = if treble { "G" } else if c_clef { "C" } else { "F" };
                let at = if c_clef { 35 } else { lines[2] };
                p.text(Pos2::new(x, (v.y_step)(at)), egui::Align2::LEFT_CENTER, name, FontId::proportional(space * 3.0), Color32::BLACK);
            }
            x += space * 3.2;
            x = key_sig(p, v, &lines, x, 0, self.sf, font);
            x += space * 0.5;
            if self.ts_num > 0 {
                time_sig(p, v, &lines, x, self.ts_num, self.ts_den, font);
            }
        }
    }

    /// Bar lines through the staves; where the key or the time signature
    /// changes after `t0` (before `t1`), a double bar line (key) and the new key (naturals
    /// for what it cancels first) and / or time signature right after it.
    pub fn draw_bars(&self, p: &dyn Canvas, v: &View, t0: u32, t1: u32) {
        let staves = self.staves();
        let top = (v.y_step)(staves[0][4]);
        let bot = (v.y_step)(staves.last().unwrap()[0]);
        let mut t = self.bar_at(t0, v.ppqn).0;
        while t <= t1 {
            let x = v.bar_x(t);
            if x >= v.gx0 {
                p.line_segment([Pos2::new(x - 3.0, top), Pos2::new(x - 3.0, bot)], Stroke::new(1.0_f32, Color32::BLACK));
            }
            t += self.bar_at(t, v.ppqn).1;
        }
        let font = p.music_font();
        let space = v.half * 2.0;
        let mut at: Vec<u32> = self.keys.iter().map(|k| k.0).chain(self.sigs.iter().map(|s| s.0)).filter(|&c| c > t0 && c < t1).collect();
        at.sort();
        at.dedup();
        for c in at {
            let x = v.bar_x(c);
            if x < v.gx0 {
                continue;
            }
            let key = self.keys.iter().find(|k| k.0 == c).map(|k| k.1);
            let sig = self.sigs.iter().find(|s| s.0 == c).map(|s| (s.1, s.2));
            if key.is_some() && self.bar_at(c, v.ppqn).0 == c {
                p.line_segment([Pos2::new(x - 6.0, top), Pos2::new(x - 6.0, bot)], Stroke::new(1.0_f32, Color32::BLACK));
            }
            for lines in &staves {
                let mut kx = x + space * 0.4;
                if let Some(sf) = key {
                    kx = key_sig(p, v, lines, kx, self.sf_at(c - 1), sf, font) + space * 0.3;
                }
                if let Some((n, d)) = sig {
                    time_sig(p, v, lines, kx, n, d, font);
                }
            }
        }
    }

    /// The room each key / time signature change needs after its bar line
    /// (`half` = half a staff space): (tick, width), in time order.
    pub fn change_gaps(&self, half: f32) -> Vec<(u32, f32)> {
        let space = half * 2.0;
        let mut at: Vec<u32> = self.keys.iter().map(|k| k.0).chain(self.sigs.iter().map(|s| s.0)).filter(|&c| c > 0).collect();
        at.sort();
        at.dedup();
        at.into_iter()
            .map(|c| {
                let mut w = space * 0.4;
                if let Some(sf) = self.keys.iter().find(|k| k.0 == c).map(|k| k.1) {
                    let old = self.sf_at(c - 1);
                    let (n_old, n_new) = (old.unsigned_abs().min(7) as usize, sf.unsigned_abs().min(7) as usize);
                    let cancel = if sf == 0 || (old > 0) != (sf > 0) { n_old } else { n_old.saturating_sub(n_new) };
                    w += (cancel + n_new) as f32 * space + space * 0.3;
                }
                if let Some((n, d)) = self.sigs.iter().find(|s| s.0 == c).map(|s| (s.1, s.2)) {
                    w += n.max(d).to_string().len() as f32 * space * 2.0;
                }
                // the first note's accidental and head
                (c, w + space * 2.6)
            })
            .collect()
    }

    /// Which staff a step is drawn on (grand staff: from middle C up = treble).
    fn lines_for(&self, step: i32) -> [i32; 5] {
        match self.clef {
            Clef::Treble => TREBLE_LINES,
            Clef::Bass => BASS_LINES,
            Clef::Alto => ALTO_LINES,
            Clef::Tenor => TENOR_LINES,
            Clef::Grand => {
                if step >= 35 {
                    TREBLE_LINES
                } else {
                    BASS_LINES
                }
            }
        }
    }

    /// Notes, rests, ties. `sel(i)` = note i is selected.
    pub fn draw_notes(&self, p: &dyn Canvas, v: &View, notes: &[EditNote], sel: &dyn Fn(usize) -> bool, t0: u32, t1: u32) {
        let font = p.music_font();
        let ppqn = v.ppqn;
        let space = v.half * 2.0;
        let gsize = space * 4.0;
        // Display Quantize: starts and ends on the grid, at least one step long
        let q = self.grid(v.ppqn);
        let shown: Vec<EditNote> = notes.iter().map(|n| quantize_shown(n, q)).collect();
        let notes = &shown[..];
        // pieces of every visible note, split at bar lines and into values
        let mut pieces: Vec<Piece> = Vec::new();
        for (i, n) in notes.iter().enumerate() {
            let end = n.tick + n.dur.max(1);
            if end < t0.saturating_sub(ppqn * 16) || n.tick > t1 + ppqn * 16 {
                continue;
            }
            let (step, alt) = spell((n.pitch as i32 + self.written as i32).clamp(0, 127) as u8, self.sf_at(n.tick));
            let mut t = n.tick;
            let mut first = true;
            while t < end {
                let (bs, bl) = self.bar_at(t, ppqn);
                let bar_end = bs + bl;
                let seg = end.min(bar_end) - t;
                let vals = decompose(seg, v.ppqn, q);
                for (k, val) in vals.iter().enumerate() {
                    let last_of_note = t + val.0 >= end || (k + 1 == vals.len() && bar_end >= end);
                    pieces.push(Piece {
                        tick: t,
                        step,
                        alt: if first { alt } else { i32::MIN },
                        flags: val.1,
                        dotted: val.2,
                        open: val.3,
                        stem: val.4,
                        sel: sel(i),
                        tie: !last_of_note,
                    });
                    first = false;
                    t += val.0;
                    if t >= end {
                        break;
                    }
                }
                t = t.max(bar_end.min(end));
                if t < end {
                    if let Some(l) = pieces.last_mut() {
                        l.tie = true;
                    }
                }
            }
        }
        pieces.sort_by_key(|q| (q.tick, q.step));

        // accidentals: shown when the alteration differs from the key or from
        // the same step earlier in the bar
        let mut shown: Vec<(u32, i32, i32)> = Vec::new(); // (bar start, step, alt)
        let head_w = space * 1.25;
        for q in &pieces {
            if q.alt == i32::MIN {
                continue;
            }
            let b = self.bar_at(q.tick, ppqn).0;
            let letter = q.step.rem_euclid(7) as usize;
            let prev = shown.iter().rev().find(|s| s.0 == b && s.1 == q.step).map(|s| s.2);
            let expect = prev.unwrap_or_else(|| key_alt(self.sf_at(q.tick), letter));
            if q.alt != expect {
                let x = (v.x_of)(q.tick) - head_w * 0.5 - space * 0.9;
                if x > v.gx0 && q.tick <= t1 {
                    accidental(p, Pos2::new(x, (v.y_step)(q.step)), if q.alt == 0 { 0 } else { q.alt }, space, font);
                }
                shown.push((b, q.step, q.alt));
            }
        }

        // chords: pieces at the same tick on the same staff share a stem
        let mut i = 0;
        let mut chords: Vec<(usize, usize)> = Vec::new();
        while i < pieces.len() {
            let mut j = i + 1;
            while j < pieces.len() && pieces[j].tick == pieces[i].tick && self.lines_for(pieces[j].step) == self.lines_for(pieces[i].step) && pieces[j].flags == pieces[i].flags {
                j += 1;
            }
            chords.push((i, j));
            i = j;
        }
        // beams: consecutive flagged chords inside one beat
        let beat_of = |t: u32| {
            let (bs, _) = self.bar_at(t, ppqn);
            (bs, (t - bs) / self.beat_at(t, ppqn))
        };
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for (ci, &(a, _)) in chords.iter().enumerate() {
            let q = &pieces[a];
            let joinable = |g: &Vec<usize>| {
                let &last = g.last().unwrap();
                let lp = &pieces[chords[last].0];
                lp.flags > 0 && q.flags > 0 && beat_of(lp.tick) == beat_of(q.tick) && self.lines_for(lp.step) == self.lines_for(q.step)
            };
            if q.flags > 0 && groups.last().is_some_and(joinable) {
                groups.last_mut().unwrap().push(ci);
            } else {
                groups.push(vec![ci]);
            }
        }
        for g in &groups {
            let steps: Vec<i32> = g.iter().flat_map(|&c| (chords[c].0..chords[c].1).map(|k| pieces[k].step)).collect();
            let lines = self.lines_for(steps[0]);
            let avg = steps.iter().sum::<i32>() as f32 / steps.len() as f32;
            let up = avg < lines[2] as f32;
            let stem_len = space * 3.5;
            // stem end y per chord; a beam group shares one height
            let ends: Vec<f32> = g
                .iter()
                .map(|&c| {
                    let (a, b) = chords[c];
                    let ys: Vec<f32> = (a..b).map(|k| (v.y_step)(pieces[k].step)).collect();
                    if up {
                        ys.iter().cloned().fold(f32::MAX, f32::min) - stem_len
                    } else {
                        ys.iter().cloned().fold(f32::MIN, f32::max) + stem_len
                    }
                })
                .collect();
            let beam_y = if g.len() > 1 {
                Some(if up { ends.iter().cloned().fold(f32::MAX, f32::min) } else { ends.iter().cloned().fold(f32::MIN, f32::max) })
            } else {
                None
            };
            let mut stem_xs = Vec::new();
            for (gi, &c) in g.iter().enumerate() {
                let (a, b) = chords[c];
                let x = (v.x_of)(pieces[a].tick);
                if x < v.gx0 - space || x > v.right + space || pieces[a].tick > t1 {
                    stem_xs.push(x);
                    continue;
                }
                for q in &pieces[a..b] {
                    let col = if q.sel { Color32::from_rgb(220, 0, 0) } else { Color32::BLACK };
                    let y = (v.y_step)(q.step);
                    head(p, Pos2::new(x, y), space, q.open, col);
                    if q.dotted {
                        let dy = if q.step % 2 == lines[0] % 2 { -v.half } else { 0.0 };
                        p.circle_filled(Pos2::new(x + head_w * 0.5 + space * 0.5, y + dy), space * 0.15, col);
                    }
                    ledger(p, x, q.step, &lines, v, head_w);
                    if q.tie {
                        let x2 = x + space * 2.4;
                        let dy = if up { space * 0.6 } else { -space * 0.6 };
                        tie(p, Pos2::new(x + head_w * 0.3, y + dy), Pos2::new(x2, y + dy), up, col);
                    }
                }
                let q = &pieces[a];
                if q.stem {
                    let col = if pieces[a..b].iter().any(|q| q.sel) { Color32::from_rgb(220, 0, 0) } else { Color32::BLACK };
                    let sx = if up { x + head_w * 0.5 - 0.5 } else { x - head_w * 0.5 + 0.5 };
                    let ys: Vec<f32> = (a..b).map(|k| (v.y_step)(pieces[k].step)).collect();
                    let far = if up { ys.iter().cloned().fold(f32::MIN, f32::max) } else { ys.iter().cloned().fold(f32::MAX, f32::min) };
                    let end = beam_y.unwrap_or(ends[gi]);
                    p.line_segment([Pos2::new(sx, far), Pos2::new(sx, end)], Stroke::new(1.2_f32, col));
                    if beam_y.is_none() && q.flags > 0 {
                        flag(p, Pos2::new(sx, end), q.flags, up, space, font, gsize, col);
                    }
                }
                stem_xs.push(if up { x + head_w * 0.5 - 0.5 } else { x - head_w * 0.5 + 0.5 });
            }
            if let Some(by) = beam_y {
                let n = g.iter().map(|&c| pieces[chords[c].0].flags).min().unwrap_or(1).max(1);
                let (x0, x1) = (stem_xs[0], *stem_xs.last().unwrap());
                for k in 0..n {
                    let y = if up { by + k as f32 * space * 0.75 } else { by - k as f32 * space * 0.75 };
                    let th = space * 0.45;
                    let r = egui::Rect::from_min_max(Pos2::new(x0, y - th / 2.0), Pos2::new(x1, y + th / 2.0));
                    p.rect_filled(r, 0.0, Color32::BLACK);
                }
            }
        }

        // rests: bar-wise gaps of this track
        let mut bs = self.bar_at(t0, ppqn).0;
        while bs <= t1 {
            let bar = self.bar_at(bs, ppqn).1;
            let be = bs + bar;
            let mut covered: Vec<(u32, u32)> = notes.iter().filter(|n| n.tick < be && n.tick + n.dur > bs).map(|n| (n.tick.max(bs), (n.tick + n.dur).min(be))).collect();
            covered.sort();
            let mut t = bs;
            let mut gaps = Vec::new();
            for (s, e) in covered {
                if s > t {
                    gaps.push((t, s));
                }
                t = t.max(e);
            }
            if t < be {
                gaps.push((t, be));
            }
            for (s, e) in gaps {
                let mut at = s;
                for val in decompose(e - s, v.ppqn, q) {
                    if e - s < q {
                        break;
                    }
                    let x = (v.x_of)(at);
                    if x > v.gx0 && x < v.right {
                        for lines in self.staves() {
                            rest(p, Pos2::new(x, (v.y_step)(lines[2])), &val, (e - s) >= bar, space, font, gsize, &lines, v);
                        }
                    }
                    at += val.0;
                }
            }
            bs = be;
        }
    }
}

/// Step of the k-th sharp / flat of a key signature on a staff.
fn key_step(lines: &[i32; 5], sharp: bool, k: usize) -> i32 {
    const SHARP_T: [i32; 7] = [45, 42, 46, 43, 40, 44, 41];
    const FLAT_T: [i32; 7] = [41, 44, 40, 43, 39, 42, 38];
    let shift = if *lines == TREBLE_LINES {
        0
    } else if *lines == ALTO_LINES || *lines == TENOR_LINES {
        -7
    } else {
        -14
    };
    let mut st = if sharp { SHARP_T[k] } else { FLAT_T[k] } + shift;
    // tenor clef sharps stay within the staff (above its top only F#)
    if *lines == TENOR_LINES && sharp && st > lines[4] + 1 {
        st -= 7;
    }
    st
}

/// The key signature `sf` from `x`, after naturals for the accidentals of
/// `old` it cancels (C major, the other kind, or fewer of the same kind);
/// returns the x after it.
fn key_sig(p: &dyn Canvas, v: &View, lines: &[i32; 5], mut x: f32, old: i8, sf: i8, font: bool) -> f32 {
    let space = v.half * 2.0;
    let (n_old, n_new) = (old.unsigned_abs().min(7) as usize, sf.unsigned_abs().min(7) as usize);
    let cancel = if sf == 0 || (old > 0) != (sf > 0) { 0..n_old } else { n_new.min(n_old)..n_old };
    for k in cancel {
        accidental(p, Pos2::new(x, (v.y_step)(key_step(lines, old > 0, k))), 0, space, font);
        x += space;
    }
    for k in 0..n_new {
        accidental(p, Pos2::new(x, (v.y_step)(key_step(lines, sf > 0, k))), if sf > 0 { 1 } else { -1 }, space, font);
        x += space;
    }
    x
}

/// A time signature from `x`: numerator over the upper half of the staff,
/// denominator over the lower.
fn time_sig(p: &dyn Canvas, v: &View, lines: &[i32; 5], x: f32, num: u32, den: u32, font: bool) {
    let space = v.half * 2.0;
    let digits = |n: u32| n.to_string().chars().map(|c| 0x30 + c.to_digit(10).unwrap_or(0)).collect::<Vec<_>>();
    for (num, y_step) in [(num, lines[3]), (den, lines[1])] {
        let mut dx = x;
        for d in digits(num) {
            if font {
                let top = if y_step == lines[3] { (v.y_step)(lines[4]) } else { (v.y_step)(lines[2]) };
                put(p, Pos2::new(dx, top), d, space * 4.0, Color32::BLACK);
            } else {
                p.text(Pos2::new(dx, (v.y_step)(y_step)), egui::Align2::LEFT_CENTER, &(((d - 0x30) as u8 + b'0') as char).to_string(), FontId::proportional(space * 2.0), Color32::BLACK);
            }
            dx += space * 1.6;
        }
    }
}

fn head(p: &dyn Canvas, c: Pos2, space: f32, open: bool, col: Color32) {
    // an ellipse tilted like engraved note heads
    let (rx, ry, a) = (space * 0.62, space * 0.45, -0.35f32);
    let pts: Vec<Pos2> = (0..16)
        .map(|k| {
            let t = k as f32 / 16.0 * std::f32::consts::TAU;
            let (x, y) = (rx * t.cos(), ry * t.sin());
            Pos2::new(c.x + x * a.cos() - y * a.sin(), c.y + x * a.sin() + y * a.cos())
        })
        .collect();
    if open {
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.6_f32, col)));
    } else {
        p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
    }
}

fn ledger(p: &dyn Canvas, x: f32, step: i32, lines: &[i32; 5], v: &View, head_w: f32) {
    let w = head_w * 0.9;
    let mut s = lines[4] + 2;
    while s <= step {
        let y = (v.y_step)(s);
        p.line_segment([Pos2::new(x - w, y), Pos2::new(x + w, y)], Stroke::new(1.0_f32, Color32::BLACK));
        s += 2;
    }
    let mut s = lines[0] - 2;
    while s >= step {
        let y = (v.y_step)(s);
        p.line_segment([Pos2::new(x - w, y), Pos2::new(x + w, y)], Stroke::new(1.0_f32, Color32::BLACK));
        s -= 2;
    }
}

fn tie(p: &dyn Canvas, a: Pos2, b: Pos2, below: bool, col: Color32) {
    let mid = Pos2::new((a.x + b.x) / 2.0, a.y + if below { 4.0 } else { -4.0 });
    let pts: Vec<Pos2> = (0..=12)
        .map(|k| {
            let t = k as f32 / 12.0;
            let u = 1.0 - t;
            Pos2::new(u * u * a.x + 2.0 * u * t * mid.x + t * t * b.x, u * u * a.y + 2.0 * u * t * mid.y + t * t * b.y)
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.0_f32, col)));
}

/// # / b / natural at `c` (centre on the line / space).
fn accidental(p: &dyn Canvas, c: Pos2, alt: i32, space: f32, font: bool) {
    if font {
        let code = match alt {
            1 => 0x41,
            -1 => 0x42,
            2 => 0x3E,
            -2 => 0x3F,
            _ => 0x40,
        };
        let top = match alt {
            -1 => c.y - space * 1.75,
            _ => c.y - space * 1.42,
        };
        put(p, Pos2::new(c.x - space * 0.4, top), code, space * 4.0, Color32::BLACK);
    } else {
        let s = match alt {
            1 => "#",
            -1 => "b",
            _ => "n",
        };
        p.text(c, egui::Align2::CENTER_CENTER, s, FontId::proportional(space * 1.8), Color32::BLACK);
    }
}

#[allow(clippy::too_many_arguments)]
fn flag(p: &dyn Canvas, at: Pos2, n: u8, up: bool, space: f32, font: bool, size: f32, col: Color32) {
    if font {
        // up-stem flags 0x4B.. hang down from the stem end, down-stem 0x4E..
        let code = if up { 0x4A + n as u32 } else { 0x4D + n as u32 };
        let top = if up { at.y } else { at.y - space * 3.2 };
        put(p, Pos2::new(at.x - 0.5, top), code, size, col);
    } else {
        for k in 0..n {
            let y = at.y + if up { k as f32 * space * 0.7 } else { -(k as f32) * space * 0.7 };
            p.line_segment([Pos2::new(at.x, y), Pos2::new(at.x + space, y + if up { space } else { -space })], Stroke::new(1.5_f32, col));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rest(p: &dyn Canvas, mid: Pos2, val: &(u32, u8, bool, bool, bool), whole_bar: bool, space: f32, font: bool, size: f32, lines: &[i32; 5], v: &View) {
    let col = Color32::from_gray(40);
    let (ticks, flags, dotted, open, _) = *val;
    let q = v.ppqn;
    if open || whole_bar {
        // whole rest hangs from line 4, half rest sits on line 3
        let whole = whole_bar || ticks >= q * 4;
        let y = if whole { (v.y_step)(lines[3]) } else { (v.y_step)(lines[2]) - space * 0.5 };
        let r = egui::Rect::from_min_size(Pos2::new(mid.x, y), Vec2::new(space * 1.1, space * 0.5));
        p.rect_filled(r, 0.0, col);
        return;
    }
    if font {
        let (code, up) = match flags {
            0 => (0x52, 1.65),
            1 => (0x53, 1.0),
            2 => (0x54, 1.0),
            _ => (0x55, 1.6),
        };
        put(p, Pos2::new(mid.x, mid.y - space * up), code, size, col);
    } else {
        p.text(mid, egui::Align2::LEFT_CENTER, "z", FontId::proportional(space * 2.0), col);
    }
    if dotted {
        p.circle_filled(Pos2::new(mid.x + space * 1.4, mid.y - space * 0.5), space * 0.15, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_and_keys() {
        assert_eq!(spell(60, 0), (35, 0)); // C4
        assert_eq!(spell(61, 0), (35, 1)); // C#4
        assert_eq!(spell(61, -2), (36, -1)); // Db4
        assert_eq!(key_alt(1, 3), 1); // G major: F#
        assert_eq!(key_alt(-1, 6), -1); // F major: Bb
        assert_eq!(pitch_of_step(38, 1), 66); // F#4 in G major
        assert_eq!(pitch_of_step(35, 0), 60);
    }

    #[test]
    fn note_values() {
        let d = decompose(480 * 5 / 2, 480, 60); // half + eighth
        assert_eq!(d.iter().map(|v| v.0).collect::<Vec<_>>(), vec![960, 240]);
        assert_eq!(decompose(720, 480, 60)[0].2, true); // dotted quarter
        // 16th grid: a dotted 8th; 8th grid: 3 eighths are a dotted quarter
        assert_eq!(decompose(360, 480, 120).iter().map(|v| (v.0, v.2)).collect::<Vec<_>>(), vec![(360, true)]);
        assert_eq!(decompose(720, 480, 240).iter().map(|v| (v.0, v.2)).collect::<Vec<_>>(), vec![(720, true)]);
        // quarter grid: two quarters stay a half, nothing shorter than a quarter
        assert!(decompose(480 * 3, 480, 480).iter().all(|v| v.0 >= 480));
        assert_eq!(clef_for(&[EditNote { tick: 0, dur: 1, pitch: 40, vel: 1 }]), Clef::Bass);
    }

    #[test]
    fn key_and_time_changes() {
        let mut i = StaffInfo::default();
        // D major from the start, Bb major at bar 3; 3/4 written mid-bar 2
        // (takes effect at bar 3), 4/4 again at bar 7's start
        i.set_changes(vec![(0, 2), (3840, -2), (5000, -2)], vec![(0, 4, 4), (2400, 3, 4), (3840 + 4 * 1440, 4, 4)], 480);
        assert_eq!((i.sf, i.keys.clone()), (2, vec![(3840, -2)]));
        assert_eq!(i.sigs, vec![(3840, 3, 4), (3840 + 4 * 1440, 4, 4)]);
        assert_eq!(i.sf_at(3839), 2);
        assert_eq!(i.sf_at(3840), -2);
        assert_eq!(i.bar_at(3000, 480), (1920, 1920));
        assert_eq!(i.bar_at(3840 + 1500, 480), (3840 + 1440, 1440));
        assert_eq!(i.bar_at(3840 + 5760 + 10, 480), (9600, 1920));
        let h = i.at(4000);
        assert_eq!((h.sf, h.ts_num, h.ts_den), (-2, 3, 4));
        // pitch 63: D# in D major, Eb in Bb major
        assert_eq!(spell(63, i.sf_at(0)), (35 + 1, 1));
        assert_eq!(spell(63, i.sf_at(4000)), (35 + 2, -1));
    }

    #[test]
    fn room_after_changes() {
        let mut i = StaffInfo::default();
        // D major → Bb major + 3/4 at bar 3, 4/4 at bar 7
        i.set_changes(vec![(0, 2), (3840, -2)], vec![(0, 4, 4), (3840, 3, 4), (3840 + 4 * 1440, 4, 4)], 480);
        let g = i.change_gaps(5.0);
        assert_eq!(g.len(), 2);
        // 2 naturals + 2 flats + one digit column, more than just the time signature
        assert!(g[0].1 > g[1].1 + 4.0 * 10.0 - 1.0, "{g:?}");
        let a = Axis::new(100.0, 0.0, 0.1, g.clone());
        // before the change linear, after it shifted by its room
        assert_eq!(a.x_of(1920), 100.0 + 192.0);
        assert_eq!(a.x_of(3840), 100.0 + 384.0 + g[0].1);
        // the bar line stays where it would be, the room is the change's tick
        assert_eq!(a.tick_of(100.0 + 384.0 + 1.0), 3840);
        for t in [0, 1000, 3839, 3840, 5000, 9600, 12000] {
            assert_eq!(a.tick_of(a.x_of(t) + 0.05), t, "tick {t}");
        }
        // scrolled past the first change: only the second one leaves room
        let b = Axis::new(0.0, 4000.0, 0.1, g.clone());
        assert_eq!(b.gaps.len(), 1);
        assert_eq!(b.x_of(5000), 100.0);
    }

    #[test]
    fn alto_and_tenor_staves() {
        // Setup > Layout: the C clef on middle C's line (step 35)
        let mut i = StaffInfo { clef: Clef::Alto, ..StaffInfo::default() };
        assert_eq!(i.outer_lines(), (39, 31));
        assert_eq!(i.centre(), 35.0);
        i.clef = Clef::Tenor;
        assert_eq!(i.outer_lines(), (37, 29));
        assert_eq!(TENOR_LINES[3], 35);
        assert_eq!(i.lines_for(60), TENOR_LINES);
        i.clef = Clef::Grand;
        assert_eq!(i.outer_lines(), (45, 25));
    }

    #[test]
    fn display_quantize() {
        // 16th grid at 480 ppqn: a note at 130 for 50 ticks shows at 120 for a 16th
        let info = StaffInfo::default();
        assert_eq!(info.grid(480), 120);
        let n = quantize_shown(&EditNote { tick: 130, dur: 50, pitch: 60, vel: 100 }, 120);
        assert_eq!((n.tick, n.dur), (120, 120));
        // a slightly short quarter becomes a quarter
        let n = quantize_shown(&EditNote { tick: 479, dur: 430, pitch: 60, vel: 100 }, 120);
        assert_eq!((n.tick, n.dur), (480, 480));
    }
}
