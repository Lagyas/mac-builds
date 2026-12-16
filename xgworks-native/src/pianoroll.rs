//! Piano Roll window, laid out like XGworks' "Piano Roll" (checked against the
//! original, see F:\rea\orig_shots\02_main.png):
//!
//! - top toolbar: track selector, vertical zoom, quantize FREE / 1/4 / 1/8 /
//!   1/16, dotted, triplet
//! - ruler with bar numbers and markers (FF 06)
//! - left: vertical keyboard, octave C labels in red (Yamaha naming, C3 = 60)
//! - note grid: grey rows for black keys, blue bar lines, notes as blue bars
//! - bottom controller pane: controller selector (the original's 44 entries,
//!   read from the running XGworks), value box, 127/64 scale, the events
//! - bottom tool bar: select / pencil / eraser, line shapes, Interval
//! - status: pitch under the mouse "A0(33)" and position "MMMM: B: TTT"

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use xgworks_core::listev::TimeMap;
use xgworks_core::{EditNote, EditTrack, Event};

use crate::icons;

#[path = "pbwin.rs"]
mod pbwin;

/// Drum window (Drum.hlp, ref. orig_shots/drum_2.png): the same window as the
/// Piano Roll, but rows are drum instruments in the order of XGworks'
/// inst.ini [User] (Brush…, cymbals, hi-hats, snares, kicks, toms,
/// percussion), with the kit's instrument names on the left buttons, and
/// notes drawn as "drum marks" (balls sized by velocity, coloured by kind).
#[derive(Clone)]
pub struct DrumMap {
    /// Row (top = 0) → note number.
    pub order: [u8; 128],
    /// Instrument name per note ("************" = none).
    pub names: Vec<String>,
    /// Kind per note (inst.ini InstColor): 0 snare/brush, 1 percussion,
    /// 2 kick, 3 hi-hat, 4 cymbal, 5 tom.
    pub kinds: [u8; 128],
}

impl DrumMap {
    /// From inst.ini (order + kinds) and a name lookup for the kit.
    pub fn new(inst_ini: &str, name: impl Fn(u8) -> Option<String>) -> DrumMap {
        let mut order: Vec<u8> = Vec::new();
        let mut kinds = [1u8; 128];
        let mut in_user = false;
        for line in inst_ini.lines() {
            let l = line.trim();
            if l.starts_with('[') {
                in_user = l.eq_ignore_ascii_case("[User]");
                continue;
            }
            if !in_user {
                continue;
            }
            let Some((k, v)) = l.split_once('=') else { continue };
            if let Some(row) = k.strip_prefix("InstColor").and_then(|r| r.parse::<usize>().ok()) {
                if let Some(&n) = order.get(row) {
                    kinds[n as usize] = v.trim().parse().unwrap_or(1);
                }
            } else if k.parse::<usize>().is_ok() {
                let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = digits.parse::<u8>() {
                    if n < 128 && !order.contains(&n) {
                        order.push(n);
                    }
                }
            }
        }
        if order.is_empty() {
            // no inst.ini: plain order, highest note on top like the Piano Roll
            order = (0..128u8).rev().collect();
            for (n, k) in kinds.iter_mut().enumerate() {
                *k = match n {
                    35 | 36 => 2,
                    42 | 44 | 46 => 3,
                    49 | 51 | 52 | 53 | 55 | 57 | 59 => 4,
                    41 | 43 | 45 | 47 | 48 | 50 => 5,
                    37 | 38 | 40 => 0,
                    _ => 1,
                };
            }
        }
        for n in 0..128u8 {
            if !order.contains(&n) {
                order.push(n);
            }
        }
        let mut o = [0u8; 128];
        o.copy_from_slice(&order[..128]);
        let names = (0..128u8).map(|n| name(n).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "************".into())).collect();
        DrumMap { order: o, names, kinds }
    }

    fn colour(&self, note: u8) -> Color32 {
        kind_colour(self.kinds[note as usize & 127])
    }
}

/// The drum mark colour of a kind (inst.ini InstColor).
pub fn kind_colour(kind: u8) -> Color32 {
    match kind {
        0 => Color32::from_rgb(20, 40, 230),
        2 => Color32::from_rgb(70, 70, 70),
        3 => Color32::from_rgb(255, 110, 20),
        4 => Color32::from_rgb(220, 40, 220),
        5 => Color32::from_rgb(70, 160, 255),
        _ => Color32::from_rgb(40, 170, 60),
    }
}

const KEY_W: f32 = 120.0;
const RULER_H: f32 = 18.0;
const CTRL_H: f32 = 72.0;
/// The time scroll bar under the controller pane, its zoom buttons.
const SB_H: f32 = 18.0;
/// Horizontal zoom range (pixels per tick); the buttons double / halve it.
const PPT_MIN: f32 = 0.01;
const PPT_MAX: f32 = 4.0;
/// Vertical zoom range (row height).
const KEY_H_MIN: f32 = 3.0;
const KEY_H_MAX: f32 = 24.0;

const BLUE_NOTE: Color32 = Color32::from_rgb(0, 0, 220);
const SEL_NOTE: Color32 = Color32::from_rgb(220, 0, 0);
const BAR_LINE: Color32 = Color32::from_rgb(40, 40, 255);
const CTRL_LINE: Color32 = Color32::from_rgb(230, 0, 230);
const LABEL_RED: Color32 = Color32::from_rgb(220, 0, 0);
const MARKER: Color32 = Color32::from_rgb(0, 170, 190);

/// Controller list exactly as the original's combo box (CB_GETLBTEXT).
pub const CONTROLLERS: [&str; 44] = [
    "Velocity", "PolyAftr", "Program", "AftrTouch", "PitchBend", "Lyric", "Chord", "Tempo", "MstrVol",
    "BankMSB", "Mod", "BrthCtrl", "PrtTm", "EntryMSB", "Volume", "Pan", "Exp", "BankLSB", "EntryLSB",
    "Hold1", "Portament", "Sostenuto", "SoftPedal", "HrmncCntnt", "ReleaseTm", "AttackTm", "Brightness",
    "PrtCtrl", "RevSend", "ChoSend", "VarSend", "RPN Inc", "RPN Dec", "NRPN LSB", "NRPN MSB", "RPN LSB",
    "RPN MSB", "AllSndOff", "RstAllCtrl", "AllNoteOff", "OmniOff", "OmnOn", "Mono", "Poly",
];
/// CC numbers for entries 9.. of `CONTROLLERS`.
const CC_NUMS: [u8; 35] = [
    0, 1, 2, 5, 6, 7, 10, 11, 32, 38, 64, 65, 66, 67, 71, 72, 73, 74, 84, 91, 93, 94, 96, 97, 98, 99, 100, 101,
    120, 121, 123, 124, 125, 126, 127,
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Velocity,
    PolyAftr,
    Program,
    AftrTouch,
    PitchBend,
    Lyric,
    Chord,
    Tempo,
    MstrVol,
    Cc(u8),
}

fn ctl_of(i: usize) -> Ctl {
    match i {
        0 => Ctl::Velocity,
        1 => Ctl::PolyAftr,
        2 => Ctl::Program,
        3 => Ctl::AftrTouch,
        4 => Ctl::PitchBend,
        5 => Ctl::Lyric,
        6 => Ctl::Chord,
        7 => Ctl::Tempo,
        8 => Ctl::MstrVol,
        n => Ctl::Cc(CC_NUMS[n - 9]),
    }
}

impl Ctl {
    /// (min, max, centre line) of the value axis.
    fn range(self) -> (i32, i32, Option<i32>) {
        match self {
            Ctl::PitchBend => (-8192, 8191, Some(0)),
            Ctl::Tempo => (30, 300, None),
            Ctl::Cc(10) => (0, 127, Some(64)),
            _ => (0, 127, Some(64)),
        }
    }
    fn editable(self) -> bool {
        !matches!(self, Ctl::Lyric | Ctl::Chord | Ctl::PolyAftr | Ctl::MstrVol)
    }
    /// Value of an event of this controller on the track, if it is one.
    fn value(self, e: &Event, ch: u8) -> Option<i32> {
        match (self, e) {
            (Ctl::Cc(n), Event::Chan { data, .. }) if data.len() >= 3 && data[0] == 0xB0 | ch && data[1] == n => {
                Some(data[2] as i32)
            }
            (Ctl::Program, Event::Chan { data, .. }) if data.len() >= 2 && data[0] == 0xC0 | ch => Some(data[1] as i32),
            (Ctl::AftrTouch, Event::Chan { data, .. }) if data.len() >= 2 && data[0] == 0xD0 | ch => Some(data[1] as i32),
            (Ctl::PolyAftr, Event::Chan { data, .. }) if data.len() >= 3 && data[0] == 0xA0 | ch => Some(data[2] as i32),
            (Ctl::PitchBend, Event::Chan { data, .. }) if data.len() >= 3 && data[0] == 0xE0 | ch => {
                Some(((data[2] as i32) << 7 | data[1] as i32) - 8192)
            }
            (Ctl::Tempo, Event::Meta { mtype: 0x51, data, .. }) if data.len() == 3 => {
                let us = (data[0] as u32) << 16 | (data[1] as u32) << 8 | data[2] as u32;
                Some((60_000_000.0 / us.max(1) as f64).round() as i32)
            }
            (Ctl::Lyric, Event::Meta { mtype: 0x05, .. }) => Some(64),
            (Ctl::Chord, Event::Meta { mtype: 0x7F, .. }) => Some(64),
            (Ctl::MstrVol, Event::Sysex { data, .. })
                if data.len() >= 7 && data[0] == 0x43 && data[2] == 0x4C && data[3..6] == [0, 0, 4] =>
            {
                Some(data[6] as i32)
            }
            _ => None,
        }
    }
    fn make(self, t: u32, ch: u8, v: i32) -> Option<Event> {
        let b = |x: i32| x.clamp(0, 127) as u8;
        Some(match self {
            Ctl::Cc(n) => Event::Chan { t, data: vec![0xB0 | ch, n, b(v)] },
            Ctl::Program => Event::Chan { t, data: vec![0xC0 | ch, b(v)] },
            Ctl::AftrTouch => Event::Chan { t, data: vec![0xD0 | ch, b(v)] },
            Ctl::PitchBend => {
                let u = (v.clamp(-8192, 8191) + 8192) as u16;
                Event::Chan { t, data: vec![0xE0 | ch, (u & 0x7F) as u8, (u >> 7) as u8] }
            }
            Ctl::Tempo => {
                let us = (60_000_000.0 / v.clamp(20, 400) as f64).round() as u32;
                Event::Meta { t, mtype: 0x51, data: vec![(us >> 16) as u8, (us >> 8) as u8, us as u8] }
            }
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Select,
    Pencil,
    Eraser,
}

/// Pencil edit shapes of the controller pane (CTRL.HLP: straight line,
/// free hand, parabola A / B, sine curve; command IDs 47006..47010).
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Line,
    Free,
    ParabolaA,
    ParabolaB,
    Sine,
}

impl Shape {
    /// The curve from the press point (0, 0) to the drag point (1, 1), as
    /// XGworks.exe computes it (0x63e16f / 0x63e553 / 0x63de11): parabola A
    /// y = √x, parabola B y = x², sine y = sin(2πx) — one full period over the
    /// drag, the vertical drag being the amplitude; with Ctrl held when the
    /// drag started the sine's amplitude grows from 0 (y = x·sin(2πx)).
    fn curve(self, x: f64, ctrl: bool) -> f64 {
        match self {
            Shape::ParabolaA => x.sqrt(),
            Shape::ParabolaB => x * x,
            Shape::Sine if ctrl => x * (std::f64::consts::TAU * x).sin(),
            Shape::Sine => (std::f64::consts::TAU * x).sin(),
            Shape::Line | Shape::Free => x,
        }
    }
}

#[derive(Clone, Copy)]
enum Drag {
    None,
    Create { pitch: u8, start: u32, cur: u32 },
    Move { dtick: i64, dpitch: i32, anchor: usize },
    Resize { anchor: usize, dlen: i64 },
    Rubber { from: Pos2 },
    Ctrl { from: Pos2 },
}

/// Per-window state.
pub struct RollState {
    pub track: usize,
    px_per_tick: f32,
    t0: f32,
    key_h: f32,
    top_pitch: f32,
    quant: u32, // 0 = FREE, else note value denominator 4/8/16
    dotted: bool,
    /// Tuplet grid: 0 = none, 3 = triplets … 15 (Setup ▸ Grid ▸ Tuplet).
    tuplet: u32,
    tool: Tool,
    shape: Shape,
    /// Ctrl was held when the controller drag started (growing sine).
    curve_ctrl: bool,
    interval: u32,
    /// The control sections (1–3, Piano.hlp "コントロールセクション分割"):
    /// controller and value box of each.
    ctl: [usize; 3],
    ctl_value: [i32; 3],
    n_ctl: usize,
    /// The section a controller drag started in.
    ctl_k: usize,
    /// Selected controller events (indices into the track's others) of
    /// control section `ctl_sel_k` (Edit ▸ Select All ▸ Control Section n,
    /// or the arrow dragged over a section); the velocity section selects notes.
    ctl_sel: Vec<usize>,
    ctl_sel_k: usize,
    /// Copied controller events (ticks from the first), and whether Paste
    /// takes them (the last copy was of controller events).
    ctl_clip: Vec<Event>,
    paste_ctl: bool,
    /// Setup ▸ Cursor Display.
    show_cursor: bool,
    /// The ruler's Display Format: Time (min: sec) instead of Measure No.
    pub time_fmt: bool,
    /// Staff: Setup ▸ Display Quantize (4 / 8 / 16 / 32, XGworks: 16th).
    disp_q: u32,
    /// Staff: Setup ▸ Layout (段設定) - the staff chosen (None = by the notes).
    pub layout: Option<crate::staff::Clef>,
    /// Staff: the other tracks shown with the edited one (Staff.hlp: blocks
    /// selected together open in one window, one of them is edited), each
    /// with its Layout, in track order.
    pub others: Vec<(usize, Option<crate::staff::Clef>)>,
    /// Their staves (the app refreshes them, in the order of `others`).
    pub other_staves: Vec<crate::staff::StaffInfo>,
    /// Pixels the other tracks' staves are scrolled up.
    others_scroll: f32,
    /// Print / Export with other tracks: the dialog choosing the staves to
    /// print (XGworks menu 5200 Print All / Print None); unticked tracks.
    pub print_dlg: bool,
    pub print_skip: Vec<usize>,
    /// Right click on a note: its pop-up menu (XGworks menu 6006 / Staff 5014) at a position.
    note_menu: Option<Pos2>,
    /// Right click on an empty place: the tools pop-up menu.
    tool_menu: Option<Pos2>,
    /// The note's Properties dialog: (note index, [measure, beat, clock, pitch, gate beats, gate clocks, velocity]).
    props: Option<(usize, [i32; 7])>,
    /// Staff: right click on the clef / key area - its pop-up menu (XGworks 5008).
    staff_menu: Option<Pos2>,
    /// The keyboard's / instrument button's pop-up menu (XGworks 6009): where, which note.
    kb_menu: Option<(Pos2, u8)>,
    /// Drum ▸ instrument button ▸ Properties: the window's own kit, row
    /// order and colours (drumprops.rs), and the request for the dialog.
    pub drum_kit: Option<String>,
    pub drum_order: Option<[u8; 128]>,
    pub drum_kinds: Vec<(u8, u8)>,
    pub drum_props_req: Option<u8>,
    /// An instrument button being dragged to another row (its note).
    kb_drag: Option<u8>,
    /// Staff ▸ Key/Time Signature Settings for the measure of this tick; the app opens it.
    pub ks_req: Option<u32>,
    sel: Vec<usize>,
    drag: Drag,
    free_path: Vec<Pos2>,
    hover: String,
    pub new_vel: u8,
    fitted: bool,
    ppqn: u32,
    /// Edit cursor (paste position), set by clicking the ruler or empty grid.
    cursor: u32,
    /// Steps made this frame, for the song's history (the app takes them).
    pub history_out: Vec<crate::history::Step>,
    /// Ctrl+Z (true) / Ctrl+Y (false) pressed here: the app walks the history.
    pub undo_req: Option<bool>,
    /// Some = Drum window (rows = drum instruments), refreshed by the app.
    pub drum: Option<DrumMap>,
    /// Some = Staff window (notation), refreshed by the app.
    pub staff: Option<crate::staff::StaffInfo>,
    /// Staff window: "Print / Export…" was clicked (the app writes the SVG).
    pub export_req: bool,
    /// Note palette (ShortCut.hlp): length of notes the pencil enters, as
    /// (quarter-note multiple ×12, so triplets are whole numbers); 0 = the grid.
    pub note_len: u32,
    /// Edit ▸ Repeat (Alt+R): [from bar, to bar, insert bar, times].
    repeat: Option<[u32; 4]>,
    /// Alt+S / Alt+M: toggle the track's solo (true) / mute (false); the app does it.
    pub flag_req: Option<bool>,
    /// Alt+O: Track record (the track records / none does); the app does it.
    pub rec_req: bool,
    /// The Pitch Bend window (toolbar button 8, Alt+D).
    pb: Option<pbwin::PbWin>,
    /// The time scale to open with (pixels per quarter note, the last one
    /// used, from the settings) instead of fitting the song.
    pub preset_ppq: Option<f32>,
}

impl RollState {
    pub fn new_staff(track: usize, info: crate::staff::StaffInfo) -> Self {
        let mut st = RollState::new(track);
        st.key_h = 5.0;
        st.quant = 8;
        st.staff = Some(info);
        st
    }

    pub fn new_drum(track: usize, map: DrumMap) -> Self {
        let mut st = RollState::new(track);
        st.key_h = 24.0;
        st.tool = Tool::Pencil;
        st.drum = Some(map);
        st
    }

    /// The zoom to remember: (pixels per quarter note, row height), once the
    /// window has been drawn.
    pub fn zoom(&self) -> Option<(f32, f32)> {
        self.fitted.then_some((self.px_per_tick * self.ppqn.max(1) as f32, self.key_h))
    }

    /// Staff: edit track `i` (one of the tracks shown, or another one).
    pub fn edit_staff(&mut self, i: usize) {
        if i == self.track {
            return;
        }
        if let Some(k) = self.others.iter().position(|o| o.0 == i) {
            let (t, l) = self.others.remove(k);
            self.other_staves.clear();
            self.others.push((self.track, self.layout));
            self.others.sort_by_key(|o| o.0);
            self.track = t;
            self.layout = l;
        } else {
            self.track = i;
        }
        self.sel.clear();
        self.fitted = false;
    }

    pub fn set_key_h(&mut self, h: f32) {
        self.key_h = h.clamp(KEY_H_MIN, KEY_H_MAX);
    }

    pub fn new(track: usize) -> Self {
        RollState {
            track,
            px_per_tick: 0.25,
            t0: 0.0,
            key_h: 10.0,
            top_pitch: 84.0,
            quant: 16,
            dotted: false,
            tuplet: 0,
            tool: Tool::Pencil,
            shape: Shape::Free,
            curve_ctrl: false,
            interval: 200,
            ctl: [0, 4, 10],
            ctl_value: [64, 0, 64],
            n_ctl: 1,
            ctl_k: 0,
            ctl_sel: Vec::new(),
            ctl_sel_k: 0,
            ctl_clip: Vec::new(),
            paste_ctl: false,
            show_cursor: true,
            time_fmt: false,
            disp_q: 16,
            layout: None,
            others: Vec::new(),
            other_staves: Vec::new(),
            others_scroll: 0.0,
            print_dlg: false,
            print_skip: Vec::new(),
            note_menu: None,
            tool_menu: None,
            props: None,
            staff_menu: None,
            kb_menu: None,
            drum_kit: None,
            drum_order: None,
            drum_kinds: Vec::new(),
            drum_props_req: None,
            kb_drag: None,
            ks_req: None,
            sel: Vec::new(),
            drag: Drag::None,
            free_path: Vec::new(),
            hover: String::new(),
            new_vel: 100,
            fitted: false,
            ppqn: 480,
            cursor: 0,
            history_out: Vec::new(),
            undo_req: None,
            drum: None,
            staff: None,
            export_req: false,
            note_len: 0,
            repeat: None,
            preset_ppq: None,
            flag_req: None,
            rec_req: false,
            pb: None,
        }
    }
}

/// Song context a roll needs besides its track.
/// Steps above the top line and below the bottom line of another track's staff.
const OTHER_MARGIN: i32 = 7;

/// Height of another track's staff in the Staff window.
fn other_staff_h(info: &crate::staff::StaffInfo, key_h: f32) -> f32 {
    let (top, bottom) = info.outer_lines();
    (info.row(top) - info.row(bottom) + 2 * OTHER_MARGIN) as f32 * key_h
}

/// Setup ▸ Layout's choices (None = Auto, by the notes).
pub const LAYOUTS: [(Option<crate::staff::Clef>, &str); 6] = [
    (None, "Auto"),
    (Some(crate::staff::Clef::Treble), "Upper"),
    (Some(crate::staff::Clef::Bass), "Lower"),
    (Some(crate::staff::Clef::Grand), "Both"),
    (Some(crate::staff::Clef::Alto), "Alto"),
    (Some(crate::staff::Clef::Tenor), "Tenor"),
];

pub struct RollCtx<'a> {
    /// Track indices listed in the selector (conductor hidden), display number = position + 1.
    pub visible: &'a [usize],
    pub ppqn: u32,
    pub total_ticks: u32,
    pub markers: &'a [(u32, String)],
    pub track_names: &'a [String],
    pub play_tick: Option<f32>,
    /// Record / Play settings ▸ Scroll: the view pages along with the playhead.
    pub follow: bool,
    /// Shared note clipboard (all piano rolls): notes relative to tick 0.
    pub clipboard: &'a std::cell::RefCell<Vec<EditNote>>,
    /// Play a note of the track for monitoring (note, velocity).
    pub monitor: &'a dyn Fn(u8, u8),
    /// Send MIDI out of the track's port (the Pitch Bend window's Monitor).
    pub send: &'a dyn Fn(&[u8]),
    /// Song time of a tick in ms (tempo map).
    pub tick_ms: &'a dyn Fn(u32) -> f64,
    /// The song's measures (time signatures) and tempo map.
    pub tm: &'a TimeMap,
}

/// The note palette: (label, length in twelfths of a quarter note, key, with Ctrl).
pub const PALETTE: [(&str, u32, egui::Key, bool); 15] = [
    ("1", 48, egui::Key::F2, false),
    ("1/2.", 36, egui::Key::F3, false),
    ("1/2", 24, egui::Key::F4, false),
    ("1/4.", 18, egui::Key::F5, false),
    ("1/4", 12, egui::Key::F6, false),
    ("1/8.", 9, egui::Key::F7, false),
    ("1/8", 6, egui::Key::F8, false),
    ("1/16.", 9 / 2, egui::Key::F9, false),
    ("1/16", 3, egui::Key::F10, false),
    ("1/32.", 2, egui::Key::F11, false),
    ("1/32", 1, egui::Key::F12, false),
    ("1/2 3", 16, egui::Key::F1, true),
    ("1/4 3", 8, egui::Key::F2, true),
    ("1/8 3", 4, egui::Key::F3, true),
    ("1/16 3", 2, egui::Key::F5, true),
];
/// Shift+F2..F12: velocity ppp..fff (List.hlp values).
const VEL_KEYS: [(egui::Key, u8, &str); 11] = [
    (egui::Key::F2, 8, "ppp"),
    (egui::Key::F3, 24, "pp"),
    (egui::Key::F4, 40, "p"),
    (egui::Key::F5, 56, "mp"),
    (egui::Key::F6, 72, "mf"),
    (egui::Key::F7, 88, "f"),
    (egui::Key::F8, 104, "ff"),
    (egui::Key::F9, 120, "fff"),
    (egui::Key::F10, 127, "fff"),
    (egui::Key::F11, 127, "fff"),
    (egui::Key::F12, 127, "fff"),
];

/// Sort notes by (tick, pitch) and remap the selection to the new order.
fn sort_notes(notes: &mut Vec<EditNote>, sel: &mut Vec<usize>) {
    let mut idx: Vec<usize> = (0..notes.len()).collect();
    idx.sort_by_key(|&i| (notes[i].tick, notes[i].pitch));
    let mut pos = vec![0usize; notes.len()];
    for (new, &old) in idx.iter().enumerate() {
        pos[old] = new;
    }
    let sorted: Vec<EditNote> = idx.iter().map(|&i| notes[i].clone()).collect();
    *notes = sorted;
    for s in sel.iter_mut() {
        *s = pos[*s];
    }
    sel.sort();
    sel.dedup();
}

/// The selected notes for the clipboard, times from the first one.
fn sel_notes(tr: &EditTrack, sel: &[usize]) -> Vec<EditNote> {
    let v: Vec<EditNote> = sel.iter().filter_map(|&i| tr.notes.get(i).cloned()).collect();
    let t0 = v.iter().map(|n| n.tick).min().unwrap_or(0);
    v.into_iter().map(|mut n| { n.tick -= t0; n }).collect()
}

/// Note Properties values of a note: [measure, beat, clock, pitch, gate beats,
/// gate clocks, velocity] (the song's measures and beats).
fn props_of(n: &EditNote, tm: &TimeMap) -> [i32; 7] {
    let (m, b, c) = tm.to_mbc(n.tick);
    let q = tm.beat_len(n.tick).max(1) as i32;
    [m as i32, b as i32, c as i32, n.pitch as i32, n.dur as i32 / q, n.dur as i32 % q, n.vel as i32]
}

/// The note the Properties values give (the tick and length at least 0 / 1).
fn note_of_props(v: &[i32; 7], tm: &TimeMap) -> EditNote {
    let tick = tm.from_mbc(v[0].max(1) as u32, v[1].max(1) as u32, 0) as i64 + v[2] as i64;
    let tick = tick.max(0) as u32;
    let q = tm.beat_len(tick).max(1) as i64;
    let dur = (v[4] as i64 * q + v[5] as i64).max(1) as u32;
    EditNote { tick, dur, pitch: v[3].clamp(0, 127) as u8, vel: v[6].clamp(1, 127) as u8 }
}

/// The Drum window's rows: `note`'s row moved to row `to` (the rows between move up / down).
pub fn move_row(order: &mut [u8; 128], note: u8, to: usize) {
    let Some(from) = order.iter().position(|&n| n == note) else { return };
    let mut v = order.to_vec();
    let n = v.remove(from);
    v.insert(to.min(127), n);
    order.copy_from_slice(&v);
}

impl RollState {
    /// Select every note of `pitch` (a key's / instrument's row); `add` keeps
    /// the selection there is.
    fn select_row(&mut self, tr: &EditTrack, pitch: u8, add: bool) {
        if !add {
            self.sel.clear();
        }
        for (i, n) in tr.notes.iter().enumerate() {
            if n.pitch == pitch && !self.sel.contains(&i) {
                self.sel.push(i);
            }
        }
        self.sel.sort_unstable();
    }

    /// The pop-up menus of the note and of the tools, and the Note Properties
    /// dialog (Piano.hlp "ノートバーのポップアップメニュー", Staff.hlp; XGworks
    /// menus 6006 / 5014 / 6005).
    fn popups(&mut self, ctx: &egui::Context, tr: &mut EditTrack, cx: &RollCtx) -> bool {
        let mut changed = false;
        if let Some(at) = self.note_menu {
            let mut close = false;
            let is_staff = self.staff.is_some();
            let r = egui::Area::new(egui::Id::new(("note_menu", self.track))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(150.0);
                    if ui.button("Copy").clicked() {
                        *cx.clipboard.borrow_mut() = sel_notes(tr, &self.sel);
                        self.paste_ctl = false;
                        crate::clip::announce(ctx, "notes");
                        close = true;
                    }
                    if ui.button("Delete").clicked() && !self.sel.is_empty() {
                        self.snapshot(tr, "Delete event");
                        let sel = std::mem::take(&mut self.sel);
                        let mut k = 0;
                        tr.notes.retain(|_| {
                            k += 1;
                            !sel.contains(&(k - 1))
                        });
                        changed = true;
                        close = true;
                    }
                    if is_staff {
                        // Staff.hlp "半音上げる / 半音下げる": out of the key (dragging keeps to the scale)
                        ui.separator();
                        for (label, d) in [("Semitone Up", 1i32), ("Semitone Down", -1)] {
                            if ui.button(label).clicked() && !self.sel.is_empty() {
                                self.snapshot(tr, "Change event");
                                for &i in &self.sel {
                                    if let Some(n) = tr.notes.get_mut(i) {
                                        n.pitch = (n.pitch as i32 + d).clamp(0, 127) as u8;
                                    }
                                }
                                if let Some(n) = self.sel.first().and_then(|&i| tr.notes.get(i)) {
                                    (cx.monitor)(n.pitch, n.vel);
                                }
                                changed = true;
                                close = true;
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Properties…").clicked() {
                        if let Some(&i) = self.sel.first() {
                            if let Some(n) = tr.notes.get(i) {
                                self.props = Some((i, props_of(n, cx.tm)));
                            }
                        }
                        close = true;
                    }
                });
            });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (ctx.input(|i| i.pointer.primary_clicked()) && !r.response.contains_pointer()) {
                self.note_menu = None;
            }
        }
        if let Some((at, note)) = self.kb_menu {
            let mut close = false;
            let r = egui::Area::new(egui::Id::new(("kb_menu", self.track))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(120.0);
                    if ui.button("Select All").clicked() {
                        self.select_row(tr, note, false);
                        close = true;
                    }
                    // Drum.hlp: the instrument's Properties (XGworks menu 6010)
                    if self.drum.is_some() {
                        ui.separator();
                        if ui.button("Properties…").clicked() {
                            self.drum_props_req = Some(note);
                            close = true;
                        }
                    }
                });
            });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (ctx.input(|i| i.pointer.primary_clicked()) && !r.response.contains_pointer()) {
                self.kb_menu = None;
            }
        }
        if let Some(at) = self.staff_menu {
            // Staff.hlp: the staff header's menu - Key/Time Signature Settings, Layout
            let mut close = false;
            let r = egui::Area::new(egui::Id::new(("staff_menu", self.track))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(200.0);
                    if ui.button("Key/Time Signature Settings…").clicked() {
                        self.ks_req = Some(self.cursor);
                        close = true;
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("Layout").strong());
                    use crate::staff::Clef;
                    for (c, name) in [(None, "Auto"), (Some(Clef::Treble), "Upper"), (Some(Clef::Bass), "Lower"), (Some(Clef::Grand), "Both"), (Some(Clef::Alto), "Alto"), (Some(Clef::Tenor), "Tenor")] {
                        if ui.radio(self.layout == c, name).clicked() {
                            self.layout = c;
                            self.fitted = false;
                            close = true;
                        }
                    }
                });
            });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (ctx.input(|i| i.pointer.primary_clicked()) && !r.response.contains_pointer()) {
                self.staff_menu = None;
            }
        }
        if let Some(at) = self.tool_menu {
            let mut close = false;
            let r = egui::Area::new(egui::Id::new(("tool_menu", self.track))).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(120.0);
                    for (t, label) in [(Tool::Select, "Arrow"), (Tool::Pencil, "Pencil"), (Tool::Eraser, "Eraser")] {
                        if ui.radio(self.tool == t, label).clicked() {
                            self.tool = t;
                            close = true;
                        }
                    }
                });
            });
            if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (ctx.input(|i| i.pointer.primary_clicked()) && !r.response.contains_pointer()) {
                self.tool_menu = None;
            }
        }
        if let Some((i, mut v)) = self.props {
            let mut act = 0;
            egui::Window::new("Note Properties").id(egui::Id::new(("note_props", self.track))).collapsible(false).resizable(false).show(ctx, |ui| {
                egui::Grid::new("np").num_columns(4).show(ui, |ui| {
                    ui.label("Location");
                    ui.add(egui::DragValue::new(&mut v[0]).range(1..=9999)).on_hover_text("Measure");
                    ui.add(egui::DragValue::new(&mut v[1]).range(1..=4)).on_hover_text("Beat");
                    ui.add(egui::DragValue::new(&mut v[2]).range(0..=cx.ppqn as i32 - 1)).on_hover_text("Clock");
                    ui.end_row();
                    ui.label("Note");
                    ui.add(egui::DragValue::new(&mut v[3]).range(0..=127));
                    ui.label(note_name(v[3].clamp(0, 127) as u8));
                    ui.end_row();
                    ui.label("Gate time");
                    ui.add(egui::DragValue::new(&mut v[4]).range(0..=9999)).on_hover_text("Beats");
                    ui.add(egui::DragValue::new(&mut v[5]).range(0..=cx.ppqn as i32 - 1)).on_hover_text("Clocks");
                    ui.end_row();
                    ui.label("Velocity");
                    ui.add(egui::DragValue::new(&mut v[6]).range(1..=127));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button(egui::RichText::new("OK").strong()).clicked() {
                        act = 1;
                    }
                    if ui.button("Update").on_hover_text("Apply and keep the dialog open").clicked() {
                        act = 2;
                    }
                    if ui.button("Cancel").clicked() {
                        act = 3;
                    }
                });
            });
            self.props = Some((i, v));
            if (act == 1 || act == 2) && i < tr.notes.len() {
                self.snapshot(tr, "Change event");
                tr.notes[i] = note_of_props(&v, cx.tm);
                self.sel = vec![i];
                sort_notes(&mut tr.notes, &mut self.sel);
                let ni = self.sel.first().copied().unwrap_or(i);
                self.props = Some((ni, props_of(&tr.notes[ni], cx.tm)));
                changed = true;
            }
            if act == 1 || act == 3 || i >= tr.notes.len() {
                self.props = None;
            }
        }
        changed
    }

    /// The track's notes / events before an edit named `name` (XGworks'
    /// undo names), handed to the song's history.
    fn snapshot(&mut self, tr: &EditTrack, name: &str) {
        // indices into the events do not survive an edit
        self.ctl_sel.clear();
        let snap = crate::history::Snap::Tracks(vec![(self.track, tr.notes.clone(), tr.others.clone())]);
        self.history_out.push(crate::history::Step { name: name.into(), snap });
    }

    /// After the song's history was walked: indices may point elsewhere.
    pub fn after_undo(&mut self) {
        self.sel.clear();
    }

    /// Length of the notes the pencil (and step recording) enters: the note
    /// palette's, else the quantize step (at least a 16th).
    pub fn pencil_len(&self, ppqn: u32) -> u32 {
        if self.note_len > 0 {
            (ppqn * self.note_len / 12).max(1)
        } else {
            self.step(ppqn).max(ppqn / 4)
        }
    }
}

pub fn note_name(p: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[p as usize % 12], p as i32 / 12 - 2)
}

fn is_black(p: u8) -> bool {
    matches!(p % 12, 1 | 3 | 6 | 8 | 10)
}

/// "MMMM: B: TTT" (1-based measure and beat, 4/4).
/// A location as the status line shows it: measure: beat: clock, or
/// min: sec: msec (the ruler's Display Format).
pub fn pos_text(tick: u32, tm: &TimeMap, time: bool) -> String {
    tm.loc_text(tick, time).join(": ")
}

/// The grid in clocks: a note value (1 whole … 32), dotted, or an n-tuplet:
/// n notes in the time of the largest power of two ≤ n — the ratios of
/// XGworks' note value table (XGworks.exe 0x6f9a58: triplets 2/3,
/// quadruplets 4/4, quintuplets 4/5 … nonuplets 8/9). The menu commands
/// 46009–46038 set grid = note + 7 × (dotted 1 | tuplet 2…15).
pub fn grid_step(ppqn: u32, quant: u32, dotted: bool, tuplet: u32) -> u32 {
    if quant == 0 {
        return 1;
    }
    let base = ppqn * 4 / quant;
    let s = if tuplet >= 2 {
        let m = 1u32 << (31 - tuplet.leading_zeros());
        base * m / tuplet
    } else if dotted {
        base * 3 / 2
    } else {
        base
    };
    s.max(1)
}

impl RollState {
    /// Edit ▸ Select All ▸ Control Section k: every event of its controller
    /// (the velocity section: every note).
    fn select_section(&mut self, tr: &EditTrack, k: usize) {
        let ctl = ctl_of(self.ctl[k]);
        let ch = tr.channel & 0x0F;
        if ctl == Ctl::Velocity {
            self.sel = (0..tr.notes.len()).collect();
            self.ctl_sel.clear();
        } else {
            self.sel.clear();
            self.ctl_sel = (0..tr.others.len()).filter(|&i| ctl.value(&tr.others[i], ch).is_some()).collect();
            self.ctl_sel_k = k;
        }
    }

    fn step(&self, ppqn: u32) -> u32 {
        if self.quant == 0 {
            return 1;
        }
        grid_step(ppqn, self.quant, self.dotted, self.tuplet)
    }

    /// Draw the whole roll; returns true when the track was edited.
    pub fn ui(&mut self, ui: &mut egui::Ui, tracks: &mut [EditTrack], cx: &RollCtx) -> bool {
        let mut changed = false;
        if self.track >= tracks.len() {
            return false;
        }
        self.toolbar(ui, cx, &tracks[self.track]);
        let ppqn = cx.ppqn.max(1);
        self.ppqn = ppqn;
        let step = self.step(ppqn);
        // "virtual pitch": the Drum window's row order mapped onto 127..0
        let mut vmap = [0u8; 128];
        let mut rmap = [0u8; 128];
        for i in 0..128u8 {
            vmap[i as usize] = i;
            rmap[i as usize] = i;
        }
        if let Some(d) = &self.drum {
            for (row, &note) in d.order.iter().enumerate() {
                let v = 127 - row as u8;
                vmap[note as usize] = v;
                rmap[v as usize] = note;
            }
        }
        // Staff: rows = diatonic steps (lines and spaces), spelled in the key
        // in force at the note's tick (a table per key, -7 ..= 7)
        let mut vkey = [[0u8; 128]; 15];
        let mut rkey = [[0u8; 128]; 15];
        if let Some(info) = &self.staff {
            let w = info.written as i32;
            for sf in -7i8..=7 {
                let k = (sf + 7) as usize;
                for i in 0..128u8 {
                    let step = crate::staff::spell((i as i32 + w).clamp(0, 127) as u8, sf).0;
                    vkey[k][i as usize] = info.row(step).clamp(0, 127) as u8;
                    rkey[k][i as usize] = (crate::staff::pitch_of_step(info.step_of_row(i as i32), sf) as i32 - w).clamp(0, 127) as u8;
                }
            }
            vmap = vkey[(info.sf + 7) as usize];
            rmap = rkey[(info.sf + 7) as usize];
        }
        let is_drum = self.drum.is_some();
        let is_staff = self.staff.is_some();
        if let Some(i) = &mut self.staff {
            i.min_div = self.disp_q;
        }
        let disp_grid = self.staff.as_ref().map_or(1, |i| i.grid(ppqn));
        let vp = move |n: u8| vmap[n as usize & 127];
        let rp = move |v: u8| rmap[v as usize & 127];
        // the same at a tick (the Staff: in the key there)
        let staff_keys = self.staff.as_ref().map(|i| (i.sf, i.keys.clone()));
        let sf_at = |t: u32| staff_keys.as_ref().map(|(sf, keys)| keys.iter().take_while(|k| k.0 <= t).last().map_or(*sf, |k| k.1));
        let vpt = |n: u8, t: u32| match sf_at(t) {
            Some(sf) => vkey[(sf + 7) as usize][n as usize & 127],
            None => vmap[n as usize & 127],
        };
        let rpt = |v: u8, t: u32| match sf_at(t) {
            Some(sf) => rkey[(sf + 7) as usize][v as usize & 127],
            None => rmap[v as usize & 127],
        };

        // layout: ruler, notes, controller pane, tool bar, status
        let avail = ui.available_rect_before_wrap();
        // controller pane, time scroll bar, tool bar, status
        let n_ctl = self.n_ctl.clamp(1, 3);
        let bottom_h = CTRL_H * n_ctl as f32 + SB_H + 4.0 + 30.0 + 18.0;
        let ruler = Rect::from_min_size(avail.min, Vec2::new(avail.width(), RULER_H));
        let mut notes = Rect::from_min_max(Pos2::new(avail.left(), ruler.bottom()), Pos2::new(avail.right(), avail.bottom() - bottom_h));
        let ctrl = Rect::from_min_size(Pos2::new(avail.left(), notes.bottom() + 2.0), Vec2::new(avail.width(), CTRL_H * n_ctl as f32));
        // Staff with other tracks: their staves in a band below the edited one
        let others_h: f32 = self.other_staves.iter().map(|i| other_staff_h(i, self.key_h)).sum();
        let band = (is_staff && !self.others.is_empty() && self.other_staves.len() == self.others.len()).then(|| {
            let h = others_h.min(notes.height() * 0.5);
            let b = Rect::from_min_max(Pos2::new(notes.left(), notes.bottom() - h), notes.max);
            notes.max.y = b.top() - 3.0;
            b
        });
        let mut staff_switch: Option<usize> = None;
        let grid_w = (avail.width() - KEY_W).max(50.0);
        if !self.fitted {
            self.px_per_tick = match self.preset_ppq {
                Some(q) => (q / ppqn as f32).clamp(PPT_MIN, PPT_MAX),
                None => (grid_w / cx.total_ticks.max(ppqn * 16) as f32).max(0.05),
            };
            let t = &tracks[self.track];
            if let Some(info) = &self.staff {
                let rows = notes.height() / self.key_h;
                let centre = info.centre();
                self.top_pitch = (centre + rows / 2.0).clamp(rows.min(127.0), 127.0);
            } else if let (Some(lo), Some(hi)) = (t.notes.iter().map(|n| vp(n.pitch)).min(), t.notes.iter().map(|n| vp(n.pitch)).max()) {
                let rows = notes.height() / self.key_h;
                self.top_pitch = ((lo as f32 + hi as f32) / 2.0 + rows / 2.0).clamp(rows, 127.0);
            }
            self.fitted = true;
        }

        // ---- input: wheel = vertical scroll, Shift = horizontal, Ctrl = zoom
        if let Some(b) = band.filter(|b| ui.rect_contains_pointer(*b)) {
            let d = ui.input(|i| i.raw_scroll_delta.y);
            self.others_scroll = (self.others_scroll - d).clamp(0.0, (others_h - b.height()).max(0.0));
        } else if ui.rect_contains_pointer(Rect::from_min_max(ruler.min, ctrl.max)) {
            let (d, zoom, shift, ctrl_m, mouse) = ui.input(|i| {
                (i.raw_scroll_delta, i.zoom_delta(), i.modifiers.shift, i.modifiers.ctrl, i.pointer.hover_pos())
            });
            let gx0 = avail.left() + KEY_W;
            if ctrl_m && zoom != 1.0 {
                let mx = mouse.map_or(0.0, |p| (p.x - gx0).max(0.0));
                let at = self.t0 + mx / self.px_per_tick;
                self.px_per_tick = (self.px_per_tick * zoom).clamp(PPT_MIN, PPT_MAX);
                self.t0 = (at - mx / self.px_per_tick).max(0.0);
            } else if shift || d.x != 0.0 {
                let dx = if d.x != 0.0 { d.x } else { d.y };
                self.t0 = (self.t0 - dx / self.px_per_tick).clamp(0.0, cx.total_ticks as f32);
            } else if d.y != 0.0 {
                let rows = notes.height() / self.key_h;
                self.top_pitch = (self.top_pitch + d.y / self.key_h).clamp(rows.min(127.0), 127.0);
            }
        }

        let gx0 = avail.left() + KEY_W;
        // Scroll: a playhead leaving the view turns the page
        if let (true, Some(t)) = (cx.follow, cx.play_tick) {
            let page = ((notes.right() - gx0) / self.px_per_tick).max(1.0);
            if t < self.t0 || t >= self.t0 + page * 0.95 {
                self.t0 = t.max(0.0);
            }
        }
        let (t0, ppt) = (self.t0, self.px_per_tick);
        // the Staff leaves room after each key / time signature change
        let axis = crate::staff::Axis::new(gx0, t0, ppt, self.staff.as_ref().map_or(Vec::new(), |i| i.change_gaps(self.key_h)));
        let gaps = axis.gaps.clone();
        let (ax, ax2) = (axis.clone(), axis);
        let x_of = move |t: u32| ax.x_of(t);
        let tick_of = move |x: f32| ax2.tick_of(x);
        let snap = |t: u32| if step <= 1 { t } else { (t + step / 2) / step * step };
        let key_h = self.key_h;
        let top = self.top_pitch;
        let y_of = |p: u8| notes.top() + (top - p as f32 - 1.0) * key_h;
        let pitch_of = |y: f32| (top - 1.0 - ((y - notes.top()) / key_h).floor()).clamp(0.0, 127.0) as u8;
        let tm = cx.tm;
        let time_fmt = self.time_fmt;

        // ---------------- ruler (Piano.hlp "ロケーションセクション": measure
        // numbers, the beats too when zoomed in; or the time, min: sec: msec)
        let p = ui.painter_at(ruler);
        p.rect_filled(ruler, 0.0, Color32::WHITE);
        let tick_mark = |x: f32, h: f32| p.line_segment([Pos2::new(x, ruler.bottom() - h), Pos2::new(x, ruler.bottom())], Stroke::new(1.0_f32, Color32::GRAY));
        let label = |x: f32, s: String, col: Color32| p.text(Pos2::new(x + 2.0, ruler.bottom() - 2.0), egui::Align2::LEFT_BOTTOM, s, egui::FontId::monospace(10.0), col);
        let t_right = tick_of(ruler.right());
        if time_fmt {
            // a label every 1 / 2 / 5 / 10 / 15 / 30 / 60 s, at least 70 px apart
            let (ms0, ms1) = (tm.to_ms(t0 as u32), tm.to_ms(t_right));
            let px_per_ms = (ruler.right() - gx0) / (ms1 - ms0).max(1.0) as f32;
            let step = [1000u64, 2000, 5000, 10_000, 15_000, 30_000, 60_000, 120_000, 300_000].into_iter().find(|s| *s as f32 * px_per_ms >= 70.0).unwrap_or(600_000);
            let mut ms = (ms0 as u64) / step * step;
            while (ms as f64) <= ms1 {
                let x = x_of(tm.from_ms(ms as f64));
                if x >= gx0 {
                    tick_mark(x, 6.0);
                    label(x, format!("{}:{:02}", ms / 60_000, ms / 1000 % 60), Color32::BLACK);
                }
                ms += step;
            }
        } else {
            let (m0, _, _) = tm.to_mbc(t0 as u32);
            let bar_px = tm.bar_len(t0 as u32) as f32 * ppt;
            let label_every = ((40.0 / bar_px.max(0.01)).ceil() as u32).max(1);
            let mut m = m0;
            loop {
                let t = tm.from_mbc(m, 1, 0);
                let x = x_of(t);
                if x > ruler.right() {
                    break;
                }
                let beat = tm.beat_len(t).max(1);
                let beats = tm.bar_len(t) / beat;
                if x >= gx0 {
                    tick_mark(x, 6.0);
                    if (m - 1) % label_every == 0 {
                        label(x, format!("{m}"), Color32::BLACK);
                    }
                }
                // the beats when there is room for their numbers
                let beat_px = beat as f32 * ppt;
                for b in 1..beats {
                    let xb = x_of(t + b * beat);
                    if xb >= gx0 && xb <= ruler.right() && beat_px >= 6.0 {
                        tick_mark(xb, 3.0);
                        if beat_px >= 28.0 {
                            label(xb, format!("{}", b + 1), Color32::from_gray(120));
                        }
                    }
                }
                m += 1;
            }
        }
        for (t, name) in cx.markers {
            let x = x_of(*t);
            if x >= gx0 && x <= ruler.right() {
                p.add(egui::Shape::convex_polygon(
                    vec![Pos2::new(x - 4.0, ruler.bottom() - 6.0), Pos2::new(x + 4.0, ruler.bottom() - 6.0), Pos2::new(x, ruler.bottom())],
                    MARKER, Stroke::NONE));
                p.text(Pos2::new(x, ruler.top()), egui::Align2::CENTER_TOP, name, egui::FontId::proportional(10.0), Color32::BLACK);
            }
        }

        let rr = ui.interact(Rect::from_min_max(Pos2::new(gx0, ruler.top()), ruler.max), ui.id().with(("roll_ruler", self.track)), Sense::click());
        if let Some(pos) = rr.interact_pointer_pos().filter(|_| rr.clicked()) {
            self.cursor = snap(tick_of(pos.x));
        }
        // right click: Display Format (XGworks menu 4163)
        rr.context_menu(|ui| {
            ui.menu_button("Display Format", |ui| {
                if ui.radio(!self.time_fmt, "Measure No.").clicked() {
                    self.time_fmt = false;
                    ui.close_menu();
                }
                if ui.radio(self.time_fmt, "Time").clicked() {
                    self.time_fmt = true;
                    ui.close_menu();
                }
            });
        });

        // ---------------- keyboard + grid
        let p = ui.painter_at(notes);
        p.rect_filled(notes, 0.0, Color32::WHITE);
        let kb = Rect::from_min_max(notes.min, Pos2::new(gx0, notes.bottom()));
        let first = pitch_of(notes.bottom() - 1.0);
        let last = pitch_of(notes.top() + 1.0);
        for pi in first..=last {
            if is_staff {
                break;
            }
            let y = y_of(pi);
            let row = Rect::from_min_size(Pos2::new(gx0, y), Vec2::new(notes.right() - gx0, key_h));
            if let Some(d) = &self.drum {
                // striped rows, instrument buttons with the kit's names
                let note = rp(pi);
                if pi % 2 == 0 {
                    p.rect_filled(row, 0.0, Color32::from_gray(200));
                }
                let btn = Rect::from_min_max(Pos2::new(kb.left() + 1.0, y + 1.0), Pos2::new(gx0 - 2.0, y + key_h - 1.0));
                p.rect_filled(btn, 0.0, Color32::from_gray(236));
                p.rect_stroke(btn, 0.0, Stroke::new(1.0_f32, Color32::from_gray(120)));
                let sw = Rect::from_min_size(Pos2::new(btn.left() + 3.0, btn.center().y - 5.0), Vec2::splat(10.0));
                p.circle_filled(sw.center(), 4.5, d.colour(note));
                p.text(Pos2::new(sw.right() + 4.0, btn.center().y), egui::Align2::LEFT_CENTER, &d.names[note as usize],
                    egui::FontId::proportional((key_h * 0.55).clamp(8.0, 12.0)), Color32::BLACK);
                continue;
            }
            if is_black(pi) {
                p.rect_filled(row, 0.0, Color32::from_gray(192));
                p.rect_filled(Rect::from_min_size(Pos2::new(kb.left(), y + 1.0), Vec2::new(KEY_W * 0.5, key_h - 2.0)), 1.0, Color32::BLACK);
            }
            p.line_segment([Pos2::new(gx0, y + key_h), Pos2::new(notes.right(), y + key_h)], Stroke::new(1.0_f32, Color32::from_gray(225)));
            if pi % 12 == 0 || pi % 12 == 5 {
                // white-key boundary under C and F
                p.line_segment([Pos2::new(kb.left(), y + key_h), Pos2::new(gx0, y + key_h)], Stroke::new(1.0_f32, Color32::BLACK));
            }
            if pi % 12 == 0 {
                p.text(Pos2::new(gx0 - 22.0, y + key_h / 2.0), egui::Align2::CENTER_CENTER, note_name(pi),
                    egui::FontId::monospace(9.0), LABEL_RED);
            }
        }
        p.line_segment([Pos2::new(gx0, notes.top()), Pos2::new(gx0, notes.bottom())], Stroke::new(1.0_f32, Color32::BLACK));
        // beat / bar lines (the song's measures)
        let mut m = tm.to_mbc(t0 as u32).0;
        'bars: loop {
            let bt = tm.from_mbc(m, 1, 0);
            let beat = tm.beat_len(bt).max(1);
            let len = tm.bar_len(bt).max(beat);
            let mut t = bt;
            while t < bt + len {
                let x = x_of(t);
                if x > notes.right() {
                    break 'bars;
                }
                if x > gx0 {
                    let col = if is_staff { Color32::from_gray(225) } else if t == bt { BAR_LINE } else { Color32::from_gray(205) };
                    p.line_segment([Pos2::new(x, notes.top()), Pos2::new(x, notes.bottom())], Stroke::new(1.0_f32, col));
                }
                t += beat;
            }
            m += 1;
        }

        // staff: lines, clef, key / time signature, bar lines
        let staff_info = self.staff.clone();
        let y_step = |st: i32| y_of(staff_info.as_ref().map_or(st, |i| i.row(st)).clamp(0, 127) as u8) + key_h / 2.0;
        let t_end = tick_of(notes.right());
        if let Some(info) = &self.staff {
            let v = crate::staff::View { x_of: &x_of, y_step: &y_step, half: key_h, left: notes.left(), right: notes.right(), gx0, ppqn, gaps: &gaps };
            // the head: key and time signature in force at the left edge
            info.at(t0 as u32).draw_staff(&p, &v);
            info.draw_bars(&p, &v, t0 as u32, t_end);
        }

        // notes
        let trk_ch = tracks[self.track].channel & 0x0F;
        let mark_r = |vel: u8| (key_h * 0.5 - 2.0).max(3.0) * (0.45 + 0.55 * vel as f32 / 127.0);
        let note_rect = |n: &EditNote| {
            if is_staff {
                // where the Staff draws it (Display Quantize)
                let t = crate::staff::quantize_shown(n, disp_grid).tick;
                let c = Pos2::new(x_of(t), y_of(vpt(n.pitch, n.tick)) + key_h / 2.0);
                return Rect::from_center_size(c, Vec2::new(key_h * 2.6, key_h * 2.0));
            }
            if is_drum {
                let c = Pos2::new(x_of(n.tick), y_of(vp(n.pitch)) + key_h / 2.0);
                return Rect::from_center_size(c, Vec2::splat(2.0 * mark_r(n.vel).max(4.0)));
            }
            let x = x_of(n.tick).max(gx0);
            Rect::from_min_max(Pos2::new(x, y_of(vp(n.pitch)) + 1.0), Pos2::new(x_of(n.tick + n.dur).max(x + 2.0), y_of(vp(n.pitch)) + key_h - 1.0))
        };
        {
            let trk = &tracks[self.track];
            if let Some(info) = &self.staff {
                let v = crate::staff::View { x_of: &x_of, y_step: &y_step, half: key_h, left: notes.left(), right: notes.right(), gx0, ppqn, gaps: &gaps };
                let sel = &self.sel;
                info.draw_notes(&p, &v, &trk.notes, &|i| sel.contains(&i), t0 as u32, t_end);
            }
            for (i, n) in trk.notes.iter().enumerate() {
                if is_staff {
                    break;
                }
                let r = note_rect(n);
                if r.right() < gx0 || r.left() > notes.right() || r.bottom() < notes.top() || r.top() > notes.bottom() {
                    continue;
                }
                if let Some(d) = &self.drum {
                    let col = if self.sel.contains(&i) { SEL_NOTE } else { d.colour(n.pitch) };
                    let rad = mark_r(n.vel);
                    p.circle_filled(r.center(), rad, col);
                    p.circle_filled(r.center() - Vec2::splat(rad * 0.35), rad * 0.3, Color32::from_white_alpha(140));
                    continue;
                }
                p.rect_filled(r, 2.0, if self.sel.contains(&i) { SEL_NOTE } else { BLUE_NOTE });
            }
        }

        // the other tracks' staves (display only; a click edits that track)
        if let Some(band) = band {
            let bp = ui.painter_at(band);
            bp.rect_filled(band, 0.0, Color32::WHITE);
            self.others_scroll = self.others_scroll.clamp(0.0, (others_h - band.height()).max(0.0));
            let mut y = band.top() - self.others_scroll;
            let mut hits = Vec::new();
            for (k, info) in self.other_staves.iter().enumerate() {
                let mut info = info.clone();
                info.min_div = self.disp_q;
                let h = other_staff_h(&info, key_h);
                let r = Rect::from_min_size(Pos2::new(band.left(), y), Vec2::new(band.width(), h));
                y += h;
                if r.bottom() < band.top() || r.top() > band.bottom() {
                    continue;
                }
                let top_row = info.row(info.outer_lines().0) + OTHER_MARGIN;
                let inf = &info;
                let ys = move |st: i32| r.top() + (top_row - inf.row(st)) as f32 * key_h + key_h / 2.0;
                let v = crate::staff::View { x_of: &x_of, y_step: &ys, half: key_h, left: band.left(), right: band.right(), gx0, ppqn, gaps: &gaps };
                info.at(t0 as u32).draw_staff(&bp, &v);
                info.draw_bars(&bp, &v, t0 as u32, t_end);
                let ti = self.others[k].0;
                if let Some(t) = tracks.get(ti) {
                    info.draw_notes(&bp, &v, &t.notes, &|_| false, t0 as u32, t_end);
                }
                let name = cx.track_names.get(ti).map_or("", |s| s.as_str());
                bp.text(Pos2::new(band.left() + 4.0, r.top() + 2.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(11.0), Color32::BLACK);
                bp.line_segment([Pos2::new(band.left(), r.bottom()), Pos2::new(band.right(), r.bottom())], Stroke::new(1.0_f32, Color32::from_gray(200)));
                hits.push((r, ti));
            }
            bp.line_segment([band.left_top(), band.right_top()], Stroke::new(2.0_f32, Color32::from_gray(150)));
            // the edited track's name in red (Staff.hlp)
            let name = cx.track_names.get(self.track).map_or("", |s| s.as_str());
            p.text(Pos2::new(notes.left() + 4.0, notes.top() + 2.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(11.0), Color32::RED);
            let br = ui.interact(band, ui.id().with(("roll_others", self.track)), Sense::click());
            if let Some(pos) = br.interact_pointer_pos().filter(|_| br.clicked()) {
                staff_switch = hits.iter().find(|h| h.0.contains(pos)).map(|h| h.1);
            }
            br.on_hover_text("Click a staff to edit its track");
        }

        // note-area interaction
        let grid_rect = Rect::from_min_max(Pos2::new(gx0, notes.top()), notes.max);
        let resp = ui.interact(grid_rect, ui.id().with(("roll_grid", self.track)), Sense::click_and_drag());
        let kb_resp = ui.interact(kb, ui.id().with(("roll_kb", self.track)), if is_drum { Sense::click_and_drag() } else { Sense::click() });
        // Drum.hlp: dragging an instrument button up / down moves its row there
        if is_drum {
            if kb_resp.drag_started_by(egui::PointerButton::Primary) {
                self.kb_drag = ui.input(|i| i.pointer.press_origin()).map(|p| rp(pitch_of(p.y)));
            }
            if let (Some(_), Some(pos)) = (self.kb_drag, kb_resp.interact_pointer_pos().filter(|_| kb_resp.dragged())) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let y = y_of(pitch_of(pos.y));
                p.line_segment([Pos2::new(kb.left(), y), Pos2::new(kb.right(), y)], Stroke::new(2.0_f32, SEL_NOTE));
            }
            if kb_resp.drag_stopped() {
                if let (Some(note), Some(pos), Some(d)) = (self.kb_drag.take(), kb_resp.interact_pointer_pos(), self.drum.as_mut()) {
                    move_row(&mut d.order, note, 127 - pitch_of(pos.y) as usize);
                    self.drum_order = Some(d.order);
                }
            }
        }
        if is_staff && kb_resp.secondary_clicked() {
            self.staff_menu = kb_resp.interact_pointer_pos();
        } else if let Some(pos) = kb_resp.interact_pointer_pos().filter(|_| kb_resp.secondary_clicked()) {
            // Piano.hlp / Drum.hlp: right-click a key / an instrument button = [Select All]
            self.kb_menu = Some((pos, rp(pitch_of(pos.y))));
        }
        if let Some(pos) = kb_resp.interact_pointer_pos().filter(|_| kb_resp.clicked()) {
            let n = rp(pitch_of(pos.y));
            (cx.monitor)(n, self.new_vel);
            if !is_staff && kb_resp.double_clicked() {
                // double-click a key / an instrument button = select its whole row,
                // with Ctrl added to the selection (Piano.hlp, Drum.hlp)
                let add = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                self.select_row(&tracks[self.track], n, add);
            }
        }
        if let Some(pos) = resp.hover_pos().or(kb_resp.hover_pos()) {
            let pi = rp(pitch_of(pos.y));
            self.hover = match &self.drum {
                Some(d) => format!("{}  {}({})", d.names[pi as usize].trim(), note_name(pi), pi),
                None => format!("{}({})", note_name(pi), pi),
            };
            if resp.hovered() {
                self.hover = format!("{}   {}", self.hover, pos_text(tick_of(pos.x), tm, time_fmt));
            }
        }
        let hit = |pos: Pos2, notes: &[EditNote]| notes.iter().rposition(|n| note_rect(n).contains(pos));
        let near_end = |pos: Pos2, n: &EditNote| !is_drum && !is_staff && (note_rect(n).right() - pos.x).abs() <= 4.0;
        let tr = &mut tracks[self.track];
        // a click in the grid takes the keyboard back from the toolbar fields,
        // otherwise Del / Ctrl+C / Ctrl+V would keep going to a DragValue
        if resp.is_pointer_button_down_on() {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        let (shift, ctrl_m) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl || i.modifiers.command));
        // where the button went down (drag starts are detected only after some
        // movement, by then the pointer may already have left the note)
        let press = ui.input(|i| i.pointer.press_origin());

        if let Some(pos) = resp.hover_pos() {
            // the tool's cursor, as the original (pencil / eraser from XGworks.exe)
            let on = hit(pos, &tr.notes);
            if on.is_some_and(|i| near_end(pos, &tr.notes[i])) && self.tool != Tool::Eraser {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            } else {
                match self.tool {
                    Tool::Pencil => crate::cursors::show(ui.ctx(), crate::cursors::Cur::Pencil),
                    Tool::Eraser => crate::cursors::show(ui.ctx(), crate::cursors::Cur::Eraser),
                    Tool::Select if on.is_some() => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                    Tool::Select => {}
                }
            }
        }

        // clicks
        if resp.secondary_clicked() && self.tool != Tool::Eraser {
            // Piano.hlp: on a note its pop-up menu (the note selected), elsewhere the tools
            if let Some(pos) = resp.interact_pointer_pos() {
                match hit(pos, &tr.notes) {
                    Some(i) => {
                        if !self.sel.contains(&i) {
                            self.sel = vec![i];
                        }
                        self.note_menu = Some(pos);
                        self.tool_menu = None;
                    }
                    None => {
                        self.tool_menu = Some(pos);
                        self.note_menu = None;
                    }
                }
            }
        } else if resp.secondary_clicked() || (resp.clicked() && self.tool == Tool::Eraser) {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some(i) = hit(pos, &tr.notes) {
                    self.snapshot(tr, "Delete event");
                    tr.notes.remove(i);
                    self.sel.clear();
                    changed = true;
                }
            }
        } else if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                match hit(pos, &tr.notes) {
                    Some(i) if shift || ctrl_m => {
                        if let Some(k) = self.sel.iter().position(|&s| s == i) {
                            self.sel.remove(k);
                        } else {
                            self.sel.push(i);
                        }
                    }
                    Some(i) => {
                        self.sel = vec![i];
                        (cx.monitor)(tr.notes[i].pitch, tr.notes[i].vel);
                    }
                    None if self.tool == Tool::Pencil => {
                        // click on empty grid with the pencil: one note of the quantize length
                        self.snapshot(tr, "Insert event");
                        let raw = tick_of(pos.x);
                        let st = if step <= 1 { raw } else { raw / step * step };
                        let pitch = rpt(pitch_of(pos.y), st);
                        let dur = if self.note_len > 0 {
                            (ppqn * self.note_len / 12).max(1)
                        } else if is_drum {
                            (step.max(ppqn / 4) / 2).max(1)
                        } else {
                            step.max(ppqn / 4)
                        };
                        tr.notes.push(EditNote { tick: st, dur, pitch, vel: self.new_vel });
                        (cx.monitor)(pitch, self.new_vel);
                        self.sel = vec![tr.notes.len() - 1];
                        self.cursor = st;
                        changed = true;
                    }
                    None => {
                        self.sel.clear();
                        self.cursor = snap(tick_of(pos.x));
                    }
                }
            }
        }

        // drags
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = press.or(resp.interact_pointer_pos()) {
                let raw = tick_of(pos.x);
                let pi = pitch_of(pos.y); // virtual (row) pitch
                match (self.tool, hit(pos, &tr.notes)) {
                    (Tool::Eraser, _) => self.drag = Drag::Rubber { from: pos },
                    (_, Some(i)) => {
                        if !self.sel.contains(&i) {
                            self.sel = if shift || ctrl_m { let mut v = self.sel.clone(); v.push(i); v } else { vec![i] };
                        }
                        self.snapshot(tr, "Move event");
                        let n = &tr.notes[i];
                        self.drag = if near_end(pos, n) {
                            Drag::Resize { anchor: i, dlen: (n.tick + n.dur) as i64 - raw as i64 }
                        } else {
                            Drag::Move { dtick: n.tick as i64 - raw as i64, dpitch: vpt(n.pitch, n.tick) as i32 - pi as i32, anchor: i }
                        };
                    }
                    (Tool::Pencil, None) if is_drum => self.drag = Drag::Rubber { from: pos },
                    (Tool::Pencil, None) => {
                        let st = if step <= 1 { raw } else { raw / step * step };
                        let len = if self.note_len > 0 { (ppqn * self.note_len / 12).max(1) } else { step.max(ppqn / 4) };
                        self.drag = Drag::Create { pitch: rpt(pi, st), start: st, cur: st + len };
                    }
                    (Tool::Select, None) => self.drag = Drag::Rubber { from: pos },
                }
            }
        }
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                match self.drag {
                    Drag::Move { dtick, dpitch, anchor } if anchor < tr.notes.len() => {
                        let nt = snap(((tick_of(pos.x) as i64 + dtick).max(0)) as u32) as i64;
                        let np = (pitch_of(pos.y) as i32 + dpitch).clamp(0, 127);
                        let (dt, dp) = (nt - tr.notes[anchor].tick as i64, np - vpt(tr.notes[anchor].pitch, tr.notes[anchor].tick) as i32);
                        if dt != 0 || dp != 0 {
                            for &i in &self.sel {
                                if let Some(n) = tr.notes.get_mut(i) {
                                    // moved in time only: the pitch stays (accidentals too)
                                    let row = vpt(n.pitch, n.tick) as i32 + dp;
                                    n.tick = (n.tick as i64 + dt).max(0) as u32;
                                    if dp != 0 {
                                        n.pitch = rpt(row.clamp(0, 127) as u8, n.tick);
                                    }
                                }
                            }
                            if dp != 0 {
                                if let Some(n) = tr.notes.get(anchor) {
                                    (cx.monitor)(n.pitch, n.vel);
                                }
                            }
                            changed = true;
                        }
                    }
                    Drag::Resize { anchor, dlen } if anchor < tr.notes.len() => {
                        let end = snap(((tick_of(pos.x) as i64 + dlen).max(0)) as u32) as i64;
                        let d = end - (tr.notes[anchor].tick + tr.notes[anchor].dur) as i64;
                        if d != 0 {
                            for &i in &self.sel {
                                if let Some(n) = tr.notes.get_mut(i) {
                                    n.dur = (n.dur as i64 + d).max(step.max(1) as i64) as u32;
                                }
                            }
                            changed = true;
                        }
                    }
                    Drag::Create { pitch, start, .. } => {
                        let cur = snap(tick_of(pos.x)).max(start + step.max(1));
                        self.drag = Drag::Create { pitch, start, cur };
                    }
                    Drag::Rubber { from } => {
                        let r = Rect::from_two_pos(from, pos);
                        p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::BLACK));
                    }
                    _ => {}
                }
            }
        }
        if let Drag::Create { pitch, start, cur } = self.drag {
            let r = note_rect(&EditNote { tick: start, dur: cur - start, pitch, vel: self.new_vel });
            p.rect_stroke(r, 2.0, Stroke::new(1.5_f32, BLUE_NOTE));
        }
        if resp.drag_stopped() {
            match self.drag {
                Drag::Create { pitch, start, cur } => {
                    self.snapshot(tr, "Insert event");
                    tr.notes.push(EditNote { tick: start, dur: cur - start, pitch, vel: self.new_vel });
                    self.sel = vec![tr.notes.len() - 1];
                    changed = true;
                }
                Drag::Rubber { from } => {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let r = Rect::from_two_pos(from, pos);
                        let hits: Vec<usize> = (0..tr.notes.len()).filter(|&i| note_rect(&tr.notes[i]).intersects(r)).collect();
                        if self.tool == Tool::Eraser {
                            if !hits.is_empty() {
                                self.snapshot(tr, "Delete event");
                                let mut k = 0;
                                tr.notes.retain(|_| {
                                    k += 1;
                                    !hits.contains(&(k - 1))
                                });
                                changed = true;
                            }
                            self.sel.clear();
                        } else if shift || ctrl_m {
                            self.sel.extend(hits);
                        } else {
                            self.sel = hits;
                        }
                    }
                }
                Drag::Move { .. } | Drag::Resize { .. } => changed = true,
                _ => {}
            }
            self.drag = Drag::None;
            if changed {
                sort_notes(&mut tr.notes, &mut self.sel);
            }
        }

        // note palette keys (ShortCut.hlp): F2..F12 length, Ctrl = triplets, Shift = velocity
        if ui.ctx().input(|i| i.focused) && !ui.ctx().wants_keyboard_input() {
            for (_, len, key, ctrl) in PALETTE {
                if ui.input(|i| i.key_pressed(key) && i.modifiers.ctrl == ctrl && !i.modifiers.shift && !i.modifiers.alt) {
                    self.note_len = len;
                }
            }
            for (key, vel, _) in VEL_KEYS {
                if ui.input(|i| i.key_pressed(key) && i.modifiers.shift) {
                    self.new_vel = vel;
                    // and the selected notes, like the original (Caps Lock off)
                    if !self.sel.is_empty() {
                        self.snapshot(tr, "Change velocity");
                        for &i in &self.sel {
                            if let Some(n) = tr.notes.get_mut(i) {
                                n.vel = vel;
                            }
                        }
                        changed = true;
                    }
                }
            }
        }

        // keyboard: Del, Ctrl+A/C/X/V/Z/Y, arrows (only for the focused window)
        if ui.ctx().input(|i| i.focused) && !ui.ctx().wants_keyboard_input() && matches!(self.drag, Drag::None) {
            let ek = crate::clip::edit_keys(ui.ctx());
            let (up, down, left, right) = ui.input(|i| {
                let k = |key| i.key_pressed(key);
                (k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::ArrowLeft), k(egui::Key::ArrowRight))
            });
            let del = ek.del || ui.input(|i| i.key_pressed(egui::Key::Backspace));
            if ek.all {
                self.sel = (0..tr.notes.len()).collect();
                self.ctl_sel.clear();
            }
            // selected controller events: copy / cut / delete them
            if !self.ctl_sel.is_empty() && self.sel.is_empty() && (ek.copy || ek.cut || del) {
                let mut idx: Vec<usize> = self.ctl_sel.iter().copied().filter(|&i| i < tr.others.len()).collect();
                idx.sort();
                if ek.copy || ek.cut {
                    let t0 = idx.iter().map(|&i| tr.others[i].t()).min().unwrap_or(0);
                    self.ctl_clip = idx.iter().map(|&i| tr.others[i].shifted(0u32.wrapping_sub(t0))).collect();
                    self.paste_ctl = true;
                    crate::clip::announce(ui.ctx(), "events");
                }
                if ek.cut || del {
                    self.snapshot(tr, if ek.cut { "Cut event" } else { "Delete event" });
                    for &i in idx.iter().rev() {
                        tr.others.remove(i);
                    }
                    changed = true;
                }
            } else if (ek.copy || ek.cut) && !self.sel.is_empty() {
                *cx.clipboard.borrow_mut() = sel_notes(tr, &self.sel);
                self.paste_ctl = false;
                crate::clip::announce(ui.ctx(), "notes");
            }
            if ek.paste && self.paste_ctl && !self.ctl_clip.is_empty() {
                self.snapshot(tr, "Paste event");
                let len = self.ctl_clip.iter().map(|e| e.t()).max().unwrap_or(0) + 1;
                for e in self.ctl_clip.clone() {
                    tr.others.push(e.shifted(self.cursor));
                }
                tr.others.sort_by_key(|e| e.t());
                self.cursor += len;
                changed = true;
            }
            let ek = crate::clip::EditKeys { paste: ek.paste && !self.paste_ctl, ..ek };
            if (ek.cut || del) && !self.sel.is_empty() {
                self.snapshot(tr, if ek.cut { "Cut event" } else { "Delete event" });
                let sel = std::mem::take(&mut self.sel);
                let mut k = 0;
                tr.notes.retain(|_| {
                    k += 1;
                    !sel.contains(&(k - 1))
                });
                changed = true;
            }
            if ek.paste && !cx.clipboard.borrow().is_empty() {
                self.snapshot(tr, "Paste event");
                let base = tr.notes.len();
                let clip = cx.clipboard.borrow().clone();
                let len = clip.iter().map(|n| n.tick + n.dur).max().unwrap_or(0);
                for mut n in clip {
                    n.tick += self.cursor;
                    tr.notes.push(n);
                }
                self.sel = (base..tr.notes.len()).collect();
                self.cursor += len; // repeated paste lays copies end to end
                changed = true;
            }
            if ek.undo {
                self.undo_req = Some(true);
            }
            if ek.redo {
                self.undo_req = Some(false);
            }
            if !self.sel.is_empty() && (up || down || left || right) {
                self.snapshot(tr, "Move event");
                let dp: i32 = if up { 1 } else if down { -1 } else { 0 } * if shift { 12 } else { 1 };
                let dt: i64 = if right { step.max(1) as i64 } else if left { -(step.max(1) as i64) } else { 0 };
                for &i in &self.sel {
                    if let Some(n) = tr.notes.get_mut(i) {
                        let row = vpt(n.pitch, n.tick) as i32 + dp;
                        n.tick = (n.tick as i64 + dt).max(0) as u32;
                        if dp != 0 {
                            n.pitch = rpt(row.clamp(0, 127) as u8, n.tick);
                        }
                    }
                }
                changed = true;
            }
            if changed {
                sort_notes(&mut tr.notes, &mut self.sel);
            }
        }
        // Setup ▸ Split: Alt+F1 / Alt+F2 add / delete a control section;
        // Setup ▸ Solo / Mute: Alt+S / Alt+M (Menu.hlp "トラックソロ")
        if ui.ctx().input(|i| i.focused) && !ui.ctx().wants_keyboard_input() {
            let (f1, f2, so, mu, rec) = ui.input(|i| {
                let a = i.modifiers.alt && !i.modifiers.ctrl;
                (a && i.key_pressed(egui::Key::F1), a && i.key_pressed(egui::Key::F2), a && i.key_pressed(egui::Key::S), a && i.key_pressed(egui::Key::M), a && i.key_pressed(egui::Key::O))
            });
            // Setup ▸ Track record (Alt+O, XGworks' 46031)
            self.rec_req |= rec;
            if f1 {
                self.n_ctl = (self.n_ctl + 1).min(3);
            }
            if f2 {
                self.n_ctl = self.n_ctl.saturating_sub(1).max(1);
            }
            if so || mu {
                self.flag_req = Some(so);
            }
            if self.drum.is_none() && ui.input(|i| i.modifiers.alt && !i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                self.open_pb();
            }
        }
        changed |= self.pb_window(ui.ctx(), tr, cx);
        changed |= self.popups(ui.ctx(), tr, cx);
        // Repeat (Alt+R, Menu.hlp "リピート"): copies the events of a bar range
        // (only the selected notes when there is a selection) to a bar, n times
        if ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::R)) && self.repeat.is_none() {
            let (a, b) = if self.sel.is_empty() {
                let m = cx.tm.to_mbc(self.cursor).0;
                (m, m + 1)
            } else {
                let lo = self.sel.iter().filter_map(|&i| tr.notes.get(i)).map(|n| n.tick).min().unwrap_or(0);
                let hi = self.sel.iter().filter_map(|&i| tr.notes.get(i)).map(|n| n.tick + n.dur).max().unwrap_or(lo + 1);
                let (mh, bh, ch) = cx.tm.to_mbc(hi);
                (cx.tm.to_mbc(lo).0, if (bh, ch) == (1, 0) { mh } else { mh + 1 })
            };
            self.repeat = Some([a, b, b, 1]);
        }
        if let Some(mut r) = self.repeat {
            let mut act = 0;
            egui::Window::new("Repeat").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                egui::Grid::new("rep").num_columns(2).show(ui, |ui| {
                    for (k, label) in ["Copy from bar", "Copy to bar", "Insert at bar", "Times"].iter().enumerate() {
                        ui.label(*label);
                        ui.add(egui::DragValue::new(&mut r[k]).range(1..=9999));
                        ui.end_row();
                    }
                });
                ui.label(if self.sel.is_empty() { "All events of the range" } else { "Only the selected notes" });
                ui.horizontal(|ui| {
                    if ui.button(egui::RichText::new("OK").strong()).clicked() {
                        act = 1;
                    }
                    if ui.button("Cancel").clicked() {
                        act = 2;
                    }
                });
            });
            self.repeat = Some(r);
            if act == 1 && r[1] > r[0] {
                self.snapshot(tr, "Paste event");
                let bar_t = |m: u32| cx.tm.from_mbc(m, 1, 0);
                let (s0, s1, at) = (bar_t(r[0]), bar_t(r[1]), bar_t(r[2]));
                let len = s1 - s0;
                let src: Vec<EditNote> = if self.sel.is_empty() {
                    tr.notes.iter().filter(|n| n.tick >= s0 && n.tick < s1).cloned().collect()
                } else {
                    self.sel.iter().filter_map(|&i| tr.notes.get(i)).cloned().collect()
                };
                let others: Vec<Event> = if self.sel.is_empty() { tr.others.iter().filter(|e| e.t() >= s0 && e.t() < s1).cloned().collect() } else { Vec::new() };
                for k in 0..r[3] {
                    let off = at + k * len;
                    for n in &src {
                        tr.notes.push(EditNote { tick: n.tick - s0 + off, ..n.clone() });
                    }
                    for e in &others {
                        tr.others.push(e.shifted(off.wrapping_sub(s0)));
                    }
                }
                tr.others.sort_by_key(|e| e.t());
                self.sel.clear();
                sort_notes(&mut tr.notes, &mut self.sel);
                changed = true;
            }
            if act != 0 {
                self.repeat = None;
            }
        }

        // edit cursor
        let cx_x = x_of(self.cursor);
        if self.show_cursor && cx_x >= gx0 && cx_x <= notes.right() {
            p.line_segment([Pos2::new(cx_x, notes.top()), Pos2::new(cx_x, notes.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(0, 150, 0)));
        }
        if let Some(t) = cx.play_tick {
            let x = x_of(t as u32);
            if x >= gx0 && x <= notes.right() {
                p.line_segment([Pos2::new(x, notes.top()), Pos2::new(x, notes.bottom())], Stroke::new(1.5_f32, Color32::from_rgb(224, 114, 74)));
            }
        }

        // ---------------- controller pane
        for k in 0..n_ctl {
            let area = Rect::from_min_size(Pos2::new(ctrl.left(), ctrl.top() + CTRL_H * k as f32), Vec2::new(ctrl.width(), CTRL_H - if k + 1 < n_ctl { 2.0 } else { 0.0 }));
            changed |= self.controller_pane(ui, area, k, tr, trk_ch, gx0, step, &x_of, &tick_of, tm);
        }
        // ruler/notes/ctrl were painted directly; reserve their space
        ui.allocate_rect(Rect::from_min_max(avail.min, ctrl.max), Sense::hover());

        // ---------------- time scroll bar, zoom buttons at its end
        let sb_top = ctrl.bottom() + 2.0;
        let zw = 22.0;
        let sb = Rect::from_min_max(Pos2::new(gx0, sb_top), Pos2::new(avail.right() - 4.0 * zw, sb_top + SB_H));
        let page = grid_w / self.px_per_tick;
        let bar = tm.bar_len(cx.total_ticks).max(1);
        let total = (cx.total_ticks as f32 + 4.0 * bar as f32).max(self.t0 + page);
        icons::scroll_bar(ui, sb, false, &mut self.t0, page, total, bar as f32, "roll_hsb");
        for (k, (idx, tip)) in [
            (icons::ZOOM_H_OUT, "Horizontal Zoom Out"),
            (icons::ZOOM_H_IN, "Horizontal Zoom In"),
            (icons::ZOOM_V_OUT, "Vertical Zoom Out"),
            (icons::ZOOM_V_IN, "Vertical Zoom In"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(Pos2::new(sb.right() + k as f32 * zw, sb_top), Vec2::new(zw, SB_H));
            let en = match k {
                0 => self.px_per_tick > PPT_MIN,
                1 => self.px_per_tick < PPT_MAX,
                2 => self.key_h > KEY_H_MIN,
                _ => self.key_h < KEY_H_MAX,
            };
            if icons::icon_button_at(ui, r, icons::MAIN_BAR, idx, en, tip, ("roll_zoom", k)).clicked() {
                match k {
                    // the left edge stays
                    0 => self.px_per_tick = (self.px_per_tick / 2.0).max(PPT_MIN),
                    1 => self.px_per_tick = (self.px_per_tick * 2.0).min(PPT_MAX),
                    2 => self.key_h = (self.key_h - 2.0).max(KEY_H_MIN),
                    _ => self.key_h = (self.key_h + 2.0).min(KEY_H_MAX),
                }
            }
        }
        ui.allocate_rect(Rect::from_min_max(Pos2::new(avail.left(), sb_top), Pos2::new(avail.right(), sb_top + SB_H)), Sense::hover());

        // ---------------- bottom tool bar + status
        ui.horizontal(|ui| {
            // tools + line shapes, icons of the original's bottom bar (bitmap 7200)
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, (t, txt, tip)) in [(Tool::Select, "Select", "Select"), (Tool::Pencil, "Pencil", "Pencil"), (Tool::Eraser, "Eraser", "Eraser")].into_iter().enumerate() {
                if icons::tool_button(ui, icons::ROLL_TOOLS, k, self.tool == t, txt, tip).clicked() {
                    self.tool = t;
                }
            }
            ui.add_space(8.0);
            for (k, (sh, txt, tip)) in [
                (Shape::Line, "Line", "Insert/Edit in straight line"),
                (Shape::Free, "Free", "Insert/Edit freely"),
                (Shape::ParabolaA, "Par A", "Insert/Edit in parabolic motion"),
                (Shape::ParabolaB, "Par B", "Insert/Edit in parabolic motion"),
                (Shape::Sine, "Sine", "Insert/Edit in sine curve motion"),
            ].into_iter().enumerate() {
                if icons::tool_button(ui, icons::ROLL_TOOLS, 3 + k, self.shape == sh, txt, tip).clicked() {
                    self.shape = sh;
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.separator();
            ui.label("Interval");
            ui.add(egui::DragValue::new(&mut self.interval).range(1..=1920));
            ui.separator();
            ui.label("Vel");
            ui.add(egui::DragValue::new(&mut self.new_vel).range(1..=127));
        });
        ui.horizontal(|ui| {
            ui.monospace(&self.hover);
            if let Some(t) = cx.play_tick {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(pos_text(t as u32, cx.tm, self.time_fmt)));
            }
        });
        self.sel.retain(|&i| i < tr.notes.len());
        if let Some(t) = staff_switch {
            self.edit_staff(t);
        }
        if self.print_dlg {
            self.print_dialog(ui.ctx(), cx.track_names);
        }
        changed
    }

    /// Print / Export with other tracks: which staves to print (the list's
    /// right-click menu 5200: Print All / Print None).
    fn print_dialog(&mut self, ctx: &egui::Context, names: &[String]) {
        let mut rows: Vec<usize> = self.others.iter().map(|o| o.0).chain([self.track]).collect();
        rows.sort();
        let mut open = true;
        let mut act = 0;
        egui::Window::new("Print").id(egui::Id::new(("print_dlg", self as *const _ as usize))).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.label("Tracks to print:");
            let r = ui.vertical(|ui| {
                for &ti in &rows {
                    let mut on = !self.print_skip.contains(&ti);
                    if ui.checkbox(&mut on, names.get(ti).map_or("", |s| s.as_str())).changed() {
                        self.print_skip.retain(|&x| x != ti);
                        if !on {
                            self.print_skip.push(ti);
                        }
                    }
                }
            });
            r.response.context_menu(|ui| {
                if ui.button("Print All").clicked() {
                    self.print_skip.clear();
                    ui.close_menu();
                }
                if ui.button("Print None").clicked() {
                    self.print_skip = rows.clone();
                    ui.close_menu();
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("Print All").clicked() {
                    self.print_skip.clear();
                }
                if ui.small_button("Print None").clicked() {
                    self.print_skip = rows.clone();
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let any = rows.iter().any(|t| !self.print_skip.contains(t));
                if ui.add_enabled(any, egui::Button::new(egui::RichText::new("OK").strong())).clicked() {
                    act = 1;
                }
                if ui.button("Cancel").clicked() {
                    act = 2;
                }
            });
        });
        if act == 1 {
            self.export_req = true;
        }
        if act != 0 || !open {
            self.print_dlg = false;
        }
    }

    /// Setup ▸ Grid of the original: note values, Free, Dotted and the tuplets.
    /// Staff: Setup ▸ Display Quantize and Display size of notes.
    fn display_menu(&mut self, ui: &mut egui::Ui, names: &[String]) {
        ui.menu_button("Display", |ui| {
            ui.label(egui::RichText::new("Display Quantize").strong()).on_hover_text("The shortest note shown; notes are drawn on this grid");
            for (q, name) in [(4, "Quarter note"), (8, "8th note"), (16, "16th note"), (32, "32nd note")] {
                if ui.radio(self.disp_q == q, name).clicked() {
                    self.disp_q = q;
                    ui.close_menu();
                }
            }
            if ui.button("Key/Time Signature Settings…").on_hover_text("The key and time signature from the edit cursor's measure (master track)").clicked() {
                self.ks_req = Some(self.cursor);
                ui.close_menu();
            }
            ui.separator();
            // Setup ▸ Layout (Staff.hlp "楽譜の段設定"): the staff the track is written on
            ui.label(egui::RichText::new("Layout").strong()).on_hover_text("The staff the notes are written on (XGworks' Layout dialog)");
            use crate::staff::Clef;
            if self.others.is_empty() {
                for (c, name) in [(None, "Auto (by the notes)"), (Some(Clef::Treble), "Upper (treble)"), (Some(Clef::Bass), "Lower (bass)"),
                                  (Some(Clef::Grand), "Both (grand staff)"), (Some(Clef::Alto), "Alto"), (Some(Clef::Tenor), "Tenor")] {
                    if ui.radio(self.layout == c, name).clicked() {
                        self.layout = c;
                        self.fitted = false;
                        ui.close_menu();
                    }
                }
            } else {
                // the Layout dialog's list: No., track, staff (right click: menu 5210)
                let mut rows: Vec<(usize, Option<Clef>)> = self.others.clone();
                rows.push((self.track, self.layout));
                rows.sort_by_key(|r| r.0);
                let mut set: Option<(Option<usize>, Option<Clef>)> = None;
                let g = egui::Grid::new(("layout_list", self.track)).num_columns(3).striped(true).show(ui, |ui| {
                    for (k, &(ti, c)) in rows.iter().enumerate() {
                        ui.label(format!("{}", k + 1));
                        let name = names.get(ti).map_or("", |s| s.as_str());
                        ui.label(if ti == self.track { egui::RichText::new(name).color(Color32::RED) } else { egui::RichText::new(name) });
                        let label = LAYOUTS.iter().find(|l| l.0 == c).map_or("Auto", |l| l.1);
                        ui.menu_button(label, |ui| {
                            for (lc, ln) in LAYOUTS {
                                if ui.radio(lc == c, ln).clicked() {
                                    set = Some((Some(ti), lc));
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
                g.response.context_menu(|ui| {
                    for (lc, ln) in [(Some(Clef::Treble), "All Upper"), (Some(Clef::Bass), "All Lower"), (Some(Clef::Grand), "All Both"), (None, "All Auto")] {
                        if ui.button(ln).clicked() {
                            set = Some((None, lc));
                            ui.close_menu();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for (lc, ln) in [(Some(Clef::Treble), "All Upper"), (Some(Clef::Bass), "All Lower"), (Some(Clef::Grand), "All Both"), (None, "All Auto")] {
                        if ui.small_button(ln).clicked() {
                            set = Some((None, lc));
                        }
                    }
                });
                if let Some((which, c)) = set {
                    if which.is_none() || which == Some(self.track) {
                        self.layout = c;
                        self.fitted = false;
                    }
                    for o in self.others.iter_mut().filter(|o| which.is_none() || which == Some(o.0)) {
                        o.1 = c;
                    }
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("Display size of notes").strong());
            // half a staff space in pixels; Medium is the Staff's default
            for (h, name) in [(7.0, "Large"), (5.0, "Medium"), (4.0, "Small"), (3.0, "Smallest")] {
                if ui.radio((self.key_h - h).abs() < 0.01, name).clicked() {
                    self.set_key_h(h);
                    ui.close_menu();
                }
            }
        });
    }

    fn grid_menu(&mut self, ui: &mut egui::Ui) {
        let label = match (self.quant, self.dotted, self.tuplet) {
            (0, ..) => "Grid: Free".to_string(),
            (q, d, t) => format!("Grid: 1/{q}{}{}", if d { "." } else { "" }, if t >= 2 { format!(" {t}-tuplet") } else { String::new() }),
        };
        ui.menu_button(label, |ui| {
            ui.label(egui::RichText::new("Note").strong());
            for (q, name) in [(1, "Whole note"), (2, "Half note"), (4, "Quarter note"), (8, "8th note"), (16, "16th note"), (32, "32nd note"), (0, "Free")] {
                if ui.radio(self.quant == q, name).clicked() {
                    self.quant = q;
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.checkbox(&mut self.dotted, "Dotted").changed() && self.dotted {
                self.tuplet = 0;
            }
            ui.checkbox(&mut self.show_cursor, "Cursor Display").on_hover_text("Show the edit cursor (the green line)");
            ui.menu_button("Tuplet", |ui| {
                const NAMES: [&str; 13] = ["Triplets", "Quadruplets", "Quintuplets", "Sextuplets", "Septuplets", "Octuplets", "Noneplets",
                    "10-tuplets", "11-tuplets", "12-tuplets", "13-tuplets", "14-tuplets", "15-tuplets"];
                for (i, name) in NAMES.iter().enumerate() {
                    let n = i as u32 + 3;
                    if ui.radio(self.tuplet == n, *name).clicked() {
                        // the same item again turns it off (XGworks)
                        self.tuplet = if self.tuplet == n { 0 } else { n };
                        if self.tuplet != 0 {
                            self.dotted = false;
                        }
                        ui.close_menu();
                    }
                }
            });
        });
    }

    /// Edit ▸ Select All of the original: the notes or a control section's events.
    fn select_menu(&mut self, ui: &mut egui::Ui, tr: &EditTrack) {
        ui.menu_button("Select All", |ui| {
            if ui.add(egui::Button::new("Select note").shortcut_text("Ctrl+A")).clicked() {
                self.sel = (0..tr.notes.len()).collect();
                self.ctl_sel.clear();
                ui.close_menu();
            }
            for k in 0..self.n_ctl.clamp(1, 3) {
                if ui.button(format!("Select Control Section {} ({})", k + 1, CONTROLLERS[self.ctl[k]])).clicked() {
                    self.select_section(tr, k);
                    ui.close_menu();
                }
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, cx: &RollCtx, tr: &EditTrack) {
        ui.horizontal_wrapped(|ui| {
            let name = cx.track_names.get(self.track).cloned().unwrap_or_default();
            let num = cx.visible.iter().position(|&v| v == self.track).map_or(0, |k| k + 1);
            egui::ComboBox::from_id_source(("roll_trk", self as *const _ as usize))
                .width(220.0)
                .selected_text(format!("{num} {name}"))
                .show_ui(ui, |ui| {
                    for (k, &i) in cx.visible.iter().enumerate() {
                        let n = &cx.track_names[i];
                        let shown = if self.others.iter().any(|o| o.0 == i) { "  ♫" } else { "" };
                        if ui.selectable_label(i == self.track, format!("{} {}{shown}", k + 1, n)).clicked() {
                            self.edit_staff(i);
                        }
                    }
                });
            ui.separator();
            // icons of the original's top bar (XGworks.exe bitmap 6008)
            ui.spacing_mut().item_spacing.x = 0.0;
            // Piano.hlp toolbar 2 / 3: add / delete a control section (up to 3)
            ui.add_enabled_ui(self.n_ctl < 3, |ui| {
                if icons::tool_button(ui, icons::ROLL_TOP, 0, false, "+C", "Add Control Section (Alt+F1)").clicked() {
                    self.n_ctl += 1;
                }
            });
            ui.add_enabled_ui(self.n_ctl > 1, |ui| {
                if icons::tool_button(ui, icons::ROLL_TOP, 1, false, "-C", "Delete Control Section (Alt+F2)").clicked() {
                    self.n_ctl -= 1;
                }
            });
            ui.add_space(8.0);
            for (k, (q, txt, tip)) in [(0, "FREE", "No quantize"), (4, "1/4", "Quarter note"), (8, "1/8", "8th note"), (16, "1/16", "16th note")].into_iter().enumerate() {
                if icons::tool_button(ui, icons::ROLL_TOP, 2 + k, self.quant == q, txt, tip).clicked() {
                    self.quant = q;
                }
            }
            if icons::tool_button(ui, icons::ROLL_TOP, 6, self.dotted, " . ", "Dotted").clicked() {
                self.dotted = !self.dotted;
                if self.dotted {
                    self.tuplet = 0;
                }
            }
            if icons::tool_button(ui, icons::ROLL_TOP, 7, self.tuplet == 3, "3", "Triplet").clicked() {
                self.tuplet = if self.tuplet == 3 { 0 } else { 3 };
                if self.tuplet != 0 {
                    self.dotted = false;
                }
            }
            ui.add_space(4.0);
            self.select_menu(ui, tr);
            self.grid_menu(ui);
            if self.staff.is_some() {
                self.display_menu(ui, cx.track_names);
            }
            ui.add_space(4.0);
            if self.staff.is_none() && self.drum.is_none() && icons::tool_button(ui, icons::ROLL_TOP, 8, self.pb.is_some(), "PB", "Pitch Bend window: guitar techniques on the selected note (Alt+D)").clicked() {
                if self.pb.is_some() {
                    self.pb = None;
                } else {
                    self.open_pb();
                }
            }
            ui.add_space(8.0);
            // vertical zoom (Setup ▸ Zoom), the main bar's icons
            if icons::tool_button(ui, icons::MAIN_BAR, icons::ZOOM_V_IN, false, "V+", "Zoom In Vertically").clicked() {
                self.key_h = (self.key_h + 2.0).min(KEY_H_MAX);
            }
            if icons::tool_button(ui, icons::MAIN_BAR, icons::ZOOM_V_OUT, false, "V-", "Zoom Out Vertically").clicked() {
                self.key_h = (self.key_h - 2.0).max(KEY_H_MIN);
            }
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.end_row();
            ui.label(egui::RichText::new("Note").strong()).on_hover_text("Length of the notes the pencil enters (F2–F12, Ctrl = triplets); Grid = the quantize value");
            if ui.selectable_label(self.note_len == 0, "Grid").on_hover_text("Pencil notes as long as the quantize step").clicked() {
                self.note_len = 0;
            }
            for (label, len, key, ctrl) in PALETTE {
                let tip = format!("{}{:?}", if ctrl { "Ctrl+" } else { "" }, key);
                if ui.selectable_label(self.note_len == len, label).on_hover_text(tip).clicked() {
                    self.note_len = len;
                }
            }
            if self.staff.is_some() {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.separator();
                if ui.button(egui::RichText::new("Print / Export…").strong()).on_hover_text("The whole track as printable pages (SVG, opens in the browser / Preview: print or save as PDF there)").clicked() {
                    if self.others.is_empty() {
                        self.export_req = true;
                    } else {
                        self.print_dlg = true;
                    }
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn controller_pane(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        k: usize,
        tr: &mut EditTrack,
        ch: u8,
        gx0: f32,
        _step: u32,
        x_of: &dyn Fn(u32) -> f32,
        tick_of: &dyn Fn(f32) -> u32,
        tm: &TimeMap,
    ) -> bool {
        let mut changed = false;
        let ctl = ctl_of(self.ctl[k]);
        let (lo, hi, centre) = ctl.range();
        let left = Rect::from_min_max(area.min, Pos2::new(gx0, area.bottom()));
        let graph = Rect::from_min_max(Pos2::new(gx0, area.top()), area.max);
        let p = ui.painter_at(area);
        p.rect_filled(left, 0.0, ui.visuals().panel_fill);
        p.rect_filled(graph, 0.0, Color32::WHITE);
        let y_of = |v: i32| graph.bottom() - 2.0 - (v - lo) as f32 / (hi - lo) as f32 * (graph.height() - 4.0);
        let v_of = |y: f32| (lo as f32 + (graph.bottom() - 2.0 - y) / (graph.height() - 4.0) * (hi - lo) as f32).round() as i32;
        for (v, lbl) in [(hi, hi.to_string()), (centre.unwrap_or((lo + hi) / 2), centre.unwrap_or((lo + hi) / 2).to_string())] {
            p.text(Pos2::new(gx0 - 3.0, y_of(v)), egui::Align2::RIGHT_CENTER, lbl, egui::FontId::monospace(9.0), LABEL_RED);
            p.line_segment([Pos2::new(gx0, y_of(v)), Pos2::new(graph.right(), y_of(v))], Stroke::new(1.0_f32, Color32::from_gray(215)));
        }
        p.line_segment([Pos2::new(gx0, area.top()), Pos2::new(gx0, area.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(0, 200, 0)));
        // left panel widgets: selector + value box
        let mut child = ui.child_ui(left.shrink(4.0), egui::Layout::top_down(egui::Align::LEFT), None);
        egui::ComboBox::from_id_source(("roll_ctl", self as *const _ as usize, k))
            .width(KEY_W - 34.0)
            .selected_text(CONTROLLERS[self.ctl[k]])
            .show_ui(&mut child, |ui| {
                for (i, c) in CONTROLLERS.iter().enumerate() {
                    ui.selectable_value(&mut self.ctl[k], i, *c);
                }
            });
        child.add(egui::DragValue::new(&mut self.ctl_value[k]).range(lo..=hi));

        // events
        let (events, idx): (Vec<(u32, i32)>, Vec<usize>) = if ctl == Ctl::Velocity {
            tr.notes.iter().enumerate().map(|(i, n)| ((n.tick, n.vel as i32), i)).unzip()
        } else {
            tr.others.iter().enumerate().filter_map(|(i, e)| ctl.value(e, ch).map(|v| ((e.t(), v), i))).unzip()
        };
        let is_sel = |i: usize| if ctl == Ctl::Velocity { self.sel.contains(&idx[i]) } else { self.ctl_sel_k == k && self.ctl_sel.contains(&idx[i]) };
        let base = y_of(centre.filter(|_| ctl == Ctl::PitchBend).unwrap_or(lo));
        for (i, (t, v)) in events.iter().enumerate() {
            let x = x_of(*t);
            if x < gx0 || x > graph.right() {
                continue;
            }
            let y = y_of(*v);
            let col = if is_sel(i) { SEL_NOTE } else { CTRL_LINE };
            p.line_segment([Pos2::new(x, base), Pos2::new(x, y)], Stroke::new(if is_sel(i) { 2.0_f32 } else { 1.0 }, col));
            if ctl == Ctl::Velocity {
                let end = x_of(tr.notes[i].tick + tr.notes[i].dur).min(graph.right());
                p.line_segment([Pos2::new(x, y), Pos2::new(end, y)], Stroke::new(1.0_f32, CTRL_LINE));
            } else if let Some((nt, _)) = events.get(i + 1) {
                p.line_segment([Pos2::new(x, y), Pos2::new(x_of(*nt).min(graph.right()), y)], Stroke::new(1.0_f32, CTRL_LINE));
            }
        }

        // editing
        let resp = ui.interact(graph, ui.id().with(("roll_ctl_g", self.track, k)), Sense::click_and_drag());
        if let Some(pos) = resp.hover_pos() {
            self.hover = format!("{} = {}   {}", CONTROLLERS[self.ctl[k]], v_of(pos.y).clamp(lo, hi), pos_text(tick_of(pos.x), tm, self.time_fmt));
            match self.tool {
                Tool::Pencil => crate::cursors::show(ui.ctx(), crate::cursors::Cur::Pencil),
                Tool::Eraser => crate::cursors::show(ui.ctx(), crate::cursors::Cur::Eraser),
                Tool::Select => {}
            }
        }
        // the arrow: drag over a time range selects its events (click clears)
        if self.tool == Tool::Select {
            if resp.drag_started() {
                if let Some(pos) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                    self.drag = Drag::Ctrl { from: pos };
                    self.ctl_k = k;
                }
            }
            if let (Drag::Ctrl { from }, true) = (self.drag, self.ctl_k == k) {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let r = Rect::from_x_y_ranges(from.x.min(pos.x).max(gx0)..=from.x.max(pos.x), graph.y_range());
                    p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 0, 0, 40));
                    if resp.drag_stopped() {
                        let (a, b) = (tick_of(r.left()), tick_of(r.right()));
                        let hit: Vec<usize> = events.iter().enumerate().filter(|(_, (t, _))| *t >= a && *t <= b).map(|(i, _)| idx[i]).collect();
                        if ctl == Ctl::Velocity {
                            self.sel = hit;
                            self.ctl_sel.clear();
                        } else {
                            self.sel.clear();
                            self.ctl_sel = hit;
                            self.ctl_sel_k = k;
                        }
                        self.drag = Drag::None;
                    }
                }
            }
            if resp.clicked() {
                self.ctl_sel.clear();
            }
            return false;
        }
        if !ctl.editable() {
            return false;
        }
        if resp.drag_started() {
            // from where the button went down, not where the drag was recognised
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                self.drag = Drag::Ctrl { from: pos };
                self.ctl_k = k;
                self.free_path = vec![pos];
                self.curve_ctrl = ui.input(|i| i.modifiers.command);
            }
        }
        if let (Drag::Ctrl { from }, true) = (self.drag, self.ctl_k == k) {
            if let Some(pos) = resp.interact_pointer_pos() {
                if resp.dragged() {
                    if self.shape == Shape::Free {
                        if self.free_path.last().map_or(true, |l| (l.x - pos.x).abs() >= 1.0) {
                            self.free_path.push(pos);
                        }
                        p.add(egui::Shape::line(self.free_path.clone(), Stroke::new(1.0_f32, Color32::BLACK)));
                    } else {
                        // 96 segments from the press point, like the original's preview
                        let (sh, c) = (self.shape, self.curve_ctrl);
                        let d = pos - from;
                        let pts: Vec<Pos2> = (0..=96).map(|i| {
                            let x = i as f64 / 96.0;
                            from + egui::vec2(d.x * x as f32, d.y * sh.curve(x, c) as f32)
                        }).collect();
                        p.add(egui::Shape::line(pts, Stroke::new(1.0_f32, Color32::BLACK)));
                    }
                }
            }
        }
        let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
        let stopped = resp.drag_stopped();
        if stopped || click.is_some() {
            let (path, end) = match (self.drag, click) {
                (_, Some(c)) => (vec![c], c),
                (Drag::Ctrl { from }, None) => {
                    let end = resp.interact_pointer_pos().unwrap_or(from);
                    if self.shape == Shape::Free { (self.free_path.clone(), end) } else { (vec![from, end], end) }
                }
                _ => (Vec::new(), Pos2::ZERO),
            };
            self.drag = Drag::None;
            if path.is_empty() {
                return false;
            }
            // value along the path at tick t (linear between samples)
            let mut pts: Vec<(u32, i32)> = path.iter().map(|q| (tick_of(q.x.max(gx0)), v_of(q.y).clamp(lo, hi))).collect();
            pts.sort_by_key(|x| x.0);
            let (t_from, t_to) = (pts[0].0, pts[pts.len() - 1].0);
            // curves run from the press point (which may be the right end)
            let anchor = path.first().map(|q| (tick_of(q.x.max(gx0)), v_of(q.y).clamp(lo, hi)));
            let target = (tick_of(end.x.max(gx0)), v_of(end.y));
            let (shape, cctl) = (if path.len() == 2 { self.shape } else { Shape::Free }, self.curve_ctrl);
            let value_at = |t: u32| -> i32 {
                if let (Shape::ParabolaA | Shape::ParabolaB | Shape::Sine, Some((ta, va))) = (shape, anchor) {
                    let span = (target.0 as f64 - ta as f64).abs();
                    let x = if span > 0.0 { ((t as f64 - ta as f64).abs() / span).min(1.0) } else { 1.0 };
                    return (va as f64 + (target.1 - va) as f64 * shape.curve(x, cctl)).round().clamp(lo as f64, hi as f64) as i32;
                }
                match pts.iter().position(|q| q.0 >= t) {
                    Some(0) | None => pts.iter().min_by_key(|q| (q.0 as i64 - t as i64).abs()).unwrap().1,
                    Some(k) => {
                        let (a, b) = (pts[k - 1], pts[k]);
                        if b.0 == a.0 { b.1 } else { a.1 + ((b.1 - a.1) as f64 * (t - a.0) as f64 / (b.0 - a.0) as f64).round() as i32 }
                    }
                }
            };
            self.snapshot(tr, "Insert event");
            if ctl == Ctl::Velocity {
                for n in tr.notes.iter_mut() {
                    let hit = if t_from == t_to { (n.tick as i64 - t_from as i64).abs() <= (4.0 / 0.25) as i64 } else { n.tick >= t_from && n.tick <= t_to };
                    if hit {
                        n.vel = if self.tool == Tool::Eraser { n.vel } else { value_at(n.tick).clamp(1, 127) as u8 };
                        changed = true;
                    }
                }
            } else {
                // replace this controller's events in [from, to]
                tr.others.retain(|e| !(ctl.value(e, ch).is_some() && e.t() >= t_from && e.t() <= t_to));
                if self.tool != Tool::Eraser {
                    let mut t = t_from;
                    loop {
                        if let Some(e) = ctl.make(t, ch, value_at(t)) {
                            tr.others.push(e);
                        }
                        if t >= t_to {
                            break;
                        }
                        t = (t + self.interval.max(1)).min(t_to);
                    }
                    self.ctl_value[k] = value_at(t_to);
                }
                tr.others.sort_by_key(|e| e.t());
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod props_tests {
    use super::{note_of_props, props_of, RollState};
    use xgworks_core::listev::TimeMap;
    use xgworks_core::{EditNote, EditTrack, Event};

    #[test]
    fn edit_another_staff() {
        use crate::staff::Clef;
        let mut st = RollState::new_staff(2, crate::staff::StaffInfo::default());
        st.layout = Some(Clef::Grand);
        st.others = vec![(0, None), (5, Some(Clef::Bass))];
        st.sel = vec![1];
        st.edit_staff(5);
        assert_eq!((st.track, st.layout), (5, Some(Clef::Bass)));
        assert_eq!(st.others, vec![(0, None), (2, Some(Clef::Grand))]);
        assert!(st.sel.is_empty());
        // a track not shown: just edited, the shown ones stay
        st.edit_staff(7);
        assert_eq!((st.track, st.others.len()), (7, 2));
    }

    #[test]
    fn move_a_drum_row() {
        let mut o = [0u8; 128];
        for (i, v) in o.iter_mut().enumerate() {
            *v = i as u8;
        }
        super::move_row(&mut o, 5, 2);
        assert_eq!(&o[..7], &[0, 1, 5, 2, 3, 4, 6]);
        super::move_row(&mut o, 0, 3);
        assert_eq!(&o[..7], &[1, 5, 2, 0, 3, 4, 6]);
    }

    #[test]
    fn select_a_row() {
        let mut t = EditTrack::default();
        for (k, p) in [36u8, 38, 36, 42, 38].iter().enumerate() {
            t.notes.push(EditNote { tick: k as u32 * 120, dur: 60, pitch: *p, vel: 100 });
        }
        let mut st = RollState::new(0);
        st.sel = vec![3];
        st.select_row(&t, 36, false);
        assert_eq!(st.sel, vec![0, 2]);
        // Ctrl + double-click: added
        st.select_row(&t, 38, true);
        assert_eq!(st.sel, vec![0, 1, 2, 4]);
    }

    #[test]
    fn note_properties_round_trip() {
        // bar 3, beat 2, clock 120; a dotted quarter (1 beat 240 clocks); C3 = 60
        let n = EditNote { tick: 2 * 1920 + 480 + 120, dur: 720, pitch: 60, vel: 99 };
        let tm = TimeMap::new(&[], 480);
        let v = props_of(&n, &tm);
        assert_eq!(v, [3, 2, 120, 60, 1, 240, 99]);
        let b = note_of_props(&v, &tm);
        assert_eq!((b.tick, b.dur, b.pitch, b.vel), (n.tick, n.dur, n.pitch, n.vel));
        // nothing below the song start, a gate of at least one clock, a velocity of at least 1
        let b = note_of_props(&[1, 1, 0, 130, 0, 0, 0], &tm);
        assert_eq!((b.tick, b.dur, b.pitch, b.vel), (0, 1, 127, 1));
        // in 3/4 bar 3 starts at 2 × 1440
        let mut t = EditTrack::default();
        t.others.push(Event::Meta { t: 0, mtype: 0x58, data: vec![3, 2, 24, 8] });
        let tm = TimeMap::new(&[t], 480);
        let v = props_of(&EditNote { tick: 2 * 1440 + 480, dur: 480, pitch: 60, vel: 99 }, &tm);
        assert_eq!(&v[..3], &[3, 2, 0]);
        assert_eq!(note_of_props(&v, &tm).tick, 2 * 1440 + 480);
        assert_eq!(super::pos_text(1440, &tm, false), "0002: 01: 000");
    }
}

#[cfg(test)]
mod grid_tests {
    use super::grid_step;

    #[test]
    fn tuplet_grid() {
        assert_eq!(grid_step(480, 8, false, 0), 240);
        assert_eq!(grid_step(480, 8, true, 0), 360);
        assert_eq!(grid_step(480, 8, false, 3), 160);
        assert_eq!(grid_step(480, 8, false, 4), 240);
        assert_eq!(grid_step(480, 4, false, 5), 384);
        assert_eq!(grid_step(480, 8, false, 7), 137);
        assert_eq!(grid_step(480, 32, false, 9), 53);
        assert_eq!(grid_step(480, 16, false, 6), 80);
        assert_eq!(grid_step(480, 0, false, 3), 1);
    }
}
