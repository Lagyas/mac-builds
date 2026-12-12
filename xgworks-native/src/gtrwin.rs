//! Plug-in ▸ Guitar Arranger (GtrAr.dll, GtrAr.hlp): a guitar / bass group's
//! string tracks as tablature — each note a fret number on its string's line
//! ("?" when no fret 0–24 fits), bars in blue, the velocity below.
//!
//! Arrow: click a fret number = select (Ctrl adds) and hear it; drag = move it
//! along the grid and to another string (the pitch stays, the fret follows);
//! double-click = Fret dialog (another fret). Pencil: click a string = Fret
//! dialog (frets 0–24) → a new note of the set length and velocity. Eraser:
//! click = delete. Keys: Del, ↑ / ↓ move the selection a string, ← / → a
//! grid step. Velocity lane: drag a bar. Opening: Grouping dialog (a group's
//! tracks, channels, tuning) or, for a block of another track, the 6-string
//! Split dialog (`gtrtab::split`, the source track muted).

use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};
use xgworks_core::gtrtab::{self, Group};
use xgworks_core::{EditNote, EditTrack};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Pencil,
    Eraser,
}

/// Grid choices (ticks at 480 ppqn): 1/4, 1/8, 1/16, 1/32 and triplets.
const GRIDS: [(&str, u32); 6] = [("1/4", 480), ("1/8", 240), ("1/16", 120), ("1/32", 60), ("1/8 T", 160), ("1/16 T", 80)];

/// A note of the group: (string, note index in its track).
type Sel = (usize, usize);

pub struct GtrWin {
    pub group: Group,
    pub tool: Tool,
    grid: usize,
    /// New notes: length (ticks at 480 ppqn) and velocity.
    pub len: u32,
    pub vel: u8,
    ppt: f32,
    t0: f32,
    sel: Vec<Sel>,
    drag: Option<(Pos2, Vec<(Sel, u32, usize)>)>,
    fret_dlg: Option<FretDlg>,
    vel_drag: bool,
    /// The input position (a click on an empty place): where chords go.
    cursor: u32,
    chord: Option<ChordWin>,
    /// The staff section (display only): key / time / clef of the group, set
    /// by the program each frame; the notes written an octave up.
    pub staff: Option<crate::staff::StaffInfo>,
    /// The pitch bend window: technique and file (indices into `gtrtab::BENDS`).
    bend: Option<(usize, usize)>,
}

/// The chord window (GtrAr 460 × 416): a chord file (lo.chd, hi1.chd,
/// hi2.chd in XG4 — the original's low / high positions), root and XF chord
/// type, the fingering on a fretboard, Insert at the cursor.
struct ChordWin {
    file: usize,
    files: Vec<gtrtab::ChordFile>,
    root: usize,
    typ: usize,
    /// Strum: ticks between the strings (low to high), 0 = all together.
    strum: u32,
}

const CHD_FILES: [(&str, &str); 3] = [("Low position", "lo.chd"), ("High position 1", "hi1.chd"), ("High position 2", "hi2.chd")];
const ROOTS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

#[derive(Clone, Copy)]
struct FretDlg {
    string: usize,
    tick: u32,
    /// Some = change this note's fret.
    note: Option<Sel>,
}

/// What the window asks the program to do.
pub enum GtrAction {
    /// Hear a note of string track `track`.
    Monitor(usize, u8, u8),
    Edited,
    Grouping,
    Status(String),
}

impl GtrWin {
    pub fn new(group: Group) -> Self {
        GtrWin { group, tool: Tool::Arrow, grid: 2, len: 240, vel: 100, ppt: 0.12, t0: 0.0, sel: Vec::new(), drag: None, fret_dlg: None, vel_drag: false, cursor: 0, chord: None, staff: None, bend: None }
    }

    fn open(&self, s: usize) -> u8 {
        self.group.strings.get(s).map_or(0, |x| x.1)
    }

    /// `before(name, tracks)` is called right before the song changes (undo step).
    pub fn ui(&mut self, ui: &mut egui::Ui, tracks: &mut [EditTrack], ppqn: u32, play_tick: Option<u32>, before: &mut dyn FnMut(&'static str, &[EditTrack])) -> Vec<GtrAction> {
        let mut out = Vec::new();
        let k = ppqn as f32 / 480.0;
        let grid = ((GRIDS[self.grid].1 as f32 * k) as u32).max(1);
        // ---- toolbar
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.group.name()).strong());
            ui.separator();
            for (t, name) in [(Tool::Arrow, "Arrow"), (Tool::Pencil, "Pencil"), (Tool::Eraser, "Eraser")] {
                if ui.selectable_label(self.tool == t, name).clicked() {
                    self.tool = t;
                }
            }
            ui.separator();
            ui.label("Grid");
            egui::ComboBox::from_id_source("gtr_grid").width(60.0).selected_text(GRIDS[self.grid].0).show_ui(ui, |ui| {
                for (i, g) in GRIDS.iter().enumerate() {
                    ui.selectable_value(&mut self.grid, i, g.0);
                }
            });
            ui.label("Length");
            ui.add(egui::DragValue::new(&mut self.len).range(10..=3840));
            ui.label("Velocity");
            ui.add(egui::DragValue::new(&mut self.vel).range(1..=127));
            ui.separator();
            if ui.button("−").on_hover_text("Zoom out").clicked() {
                self.ppt = (self.ppt / 1.5).max(0.01);
            }
            if ui.button("+").on_hover_text("Zoom in").clicked() {
                self.ppt = (self.ppt * 1.5).min(2.0);
            }
            if ui.button("Grouping…").clicked() {
                out.push(GtrAction::Grouping);
            }
            if ui.button("Pitch Bend…").on_hover_text("Guitar techniques (choking, slides, vibrato …) on the selected notes").clicked() && self.bend.is_none() {
                self.bend = Some((0, 4));
            }
            // the chord window is for guitars only (GtrAr.hlp)
            if ui.add_enabled(!self.group.bass, egui::Button::new("Chord Window…")).clicked() && self.chord.is_none() {
                let files = CHD_FILES.iter().map(|f| crate::platform::read(&crate::platform::xg4(f.1)).map(|b| gtrtab::parse_chd(&String::from_utf8_lossy(&b))).unwrap_or_default()).collect();
                self.chord = Some(ChordWin { file: 0, files, root: 0, typ: 0, strum: 0 });
            }
        });
        let n_str = self.group.strings.len();
        let avail = ui.available_size();
        let (resp, p) = ui.allocate_painter(avail, Sense::click_and_drag());
        let r = resp.rect;
        let head_w = 48.0;
        let ruler_h = 18.0;
        let line_gap = 16.0;
        // the staff section above the tablature (GtrAr.hlp: display only)
        let half = 4.0_f32;
        let lines = match self.staff.map(|i| i.clef) {
            Some(crate::staff::Clef::Bass) => crate::staff::BASS_LINES,
            _ => crate::staff::TREBLE_LINES,
        };
        let (hi_step, lo_step) = (lines[4] + 6, lines[0] - 6);
        let staff_top = r.top() + ruler_h + 4.0;
        let staff_h = if self.staff.is_some() { (hi_step - lo_step) as f32 * half } else { 0.0 };
        let tab_top = staff_top + staff_h + 18.0;
        let tab_h = line_gap * (n_str.max(1) - 1) as f32;
        let vel_top = tab_top + tab_h + 30.0;
        let vel_h = (r.bottom() - vel_top - 6.0).clamp(30.0, 90.0);
        let x0 = r.left() + head_w;
        // scroll / zoom
        if resp.hovered() {
            let (wheel, ctrl) = ui.input(|i| (i.raw_scroll_delta, i.modifiers.ctrl || i.modifiers.command));
            if ctrl && wheel.y != 0.0 {
                self.ppt = (self.ppt * if wheel.y > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(0.01, 2.0);
            } else if wheel.y != 0.0 || wheel.x != 0.0 {
                self.t0 = (self.t0 - (wheel.y + wheel.x) / self.ppt).max(0.0);
            }
        }
        let (ppt, t0v) = (self.ppt, self.t0);
        let x_of = move |t: u32| x0 + (t as f32 - t0v) * ppt;
        let t_of = move |x: f32| ((x - x0) / ppt + t0v).max(0.0) as u32;
        let y_of = |s: usize| tab_top + s as f32 * line_gap;
        p.rect_filled(r, 0.0, Color32::WHITE);
        // ruler, bars (blue) and grid (grey)
        let bar = ppqn * 4;
        let t_end = t_of(r.right());
        let mut b = (self.t0 as u32 / bar) * bar;
        while b <= t_end {
            let x = x_of(b);
            if x >= x0 {
                p.text(pos2(x + 2.0, r.top() + 2.0), egui::Align2::LEFT_TOP, format!("{}", b / bar + 1), egui::FontId::proportional(11.0), Color32::BLACK);
                p.vline(x, tab_top..=tab_top + tab_h, Stroke::new(1.0_f32, Color32::from_rgb(0, 0, 200)));
            }
            let mut g = b + grid;
            while g < b + bar && grid as f32 * self.ppt > 6.0 {
                let xg = x_of(g);
                if xg >= x0 {
                    p.vline(xg, tab_top..=tab_top + tab_h, Stroke::new(1.0_f32, Color32::from_gray(225)));
                }
                g += grid;
            }
            b += bar;
        }
        // the staff: every string's notes together, the selection red
        if let Some(info) = self.staff {
            let y_step = move |st: i32| staff_top + (hi_step - st) as f32 * half;
            let v = crate::staff::View { x_of: &x_of, y_step: &y_step, half, left: r.left(), right: r.right(), gx0: x0, ppqn };
            info.draw_staff(&p, &v);
            info.draw_bars(&p, &v, t0v as u32, t_end);
            let mut all: Vec<EditNote> = Vec::new();
            let mut red: Vec<bool> = Vec::new();
            for (s, &(ti, _)) in self.group.strings.iter().enumerate() {
                if let Some(t) = tracks.get(ti) {
                    for (i, n) in t.notes.iter().enumerate() {
                        all.push(n.clone());
                        red.push(self.sel.contains(&(s, i)));
                    }
                }
            }
            let mut order: Vec<usize> = (0..all.len()).collect();
            order.sort_by_key(|&k| (all[k].tick, all[k].pitch));
            let sorted: Vec<EditNote> = order.iter().map(|&k| all[k].clone()).collect();
            let red_sorted: Vec<bool> = order.iter().map(|&k| red[k]).collect();
            info.draw_notes(&p, &v, &sorted, &|i| red_sorted.get(i).copied().unwrap_or(false), t0v as u32, t_end);
        }
        // strings
        for s in 0..n_str {
            let y = y_of(s);
            p.hline(x0..=r.right(), y, Stroke::new(1.0_f32, Color32::from_gray(90)));
            p.text(pos2(r.left() + 4.0, y), egui::Align2::LEFT_CENTER, format!("{} {}", s + 1, gtrtab::note_name(self.open(s))), egui::FontId::proportional(10.0), Color32::from_gray(60));
        }
        p.text(pos2(r.left() + 4.0, tab_top - 12.0), egui::Align2::LEFT_CENTER, "TAB", egui::FontId::proportional(11.0), Color32::BLACK);
        // the notes as fret numbers
        let mut hits: Vec<(Sel, Rect)> = Vec::new();
        for (s, &(ti, open)) in self.group.strings.iter().enumerate() {
            let Some(t) = tracks.get(ti) else { continue };
            for (i, n) in t.notes.iter().enumerate() {
                let x = x_of(n.tick);
                if x < x0 - 20.0 || x > r.right() {
                    continue;
                }
                let txt = gtrtab::fret(n.pitch, open).map_or("?".to_string(), |f| f.to_string());
                let sel = self.sel.contains(&(s, i));
                let font = egui::FontId::proportional(12.0);
                let w = 7.0 * txt.len() as f32 + 4.0;
                let br = Rect::from_center_size(pos2(x + w / 2.0, y_of(s)), vec2(w, 13.0));
                // the note's length, faint, along the string
                p.hline(x..=x_of(n.tick + n.dur).max(x), y_of(s) + 5.0, Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(0, 0, 200, if sel { 140 } else { 50 })));
                p.rect_filled(br, 2.0, Color32::WHITE);
                p.text(br.center(), egui::Align2::CENTER_CENTER, txt, font, if sel { Color32::RED } else { Color32::BLACK });
                hits.push(((s, i), br));
                // velocity bar
                let vh = vel_h * n.vel as f32 / 127.0;
                p.rect_filled(Rect::from_min_max(pos2(x, vel_top + vel_h - vh), pos2(x + 3.0, vel_top + vel_h)), 0.0, if sel { Color32::RED } else { Color32::from_rgb(0, 0, 160) });
            }
        }
        p.rect_stroke(Rect::from_min_max(pos2(x0, vel_top), pos2(r.right(), vel_top + vel_h)), 0.0, Stroke::new(1.0_f32, Color32::from_gray(160)));
        p.text(pos2(r.left() + 4.0, vel_top + 2.0), egui::Align2::LEFT_TOP, "Vel", egui::FontId::proportional(10.0), Color32::from_gray(60));
        // the input cursor
        let cx = x_of(self.cursor);
        if cx >= x0 {
            p.vline(cx, tab_top - 6.0..=tab_top + tab_h + 6.0, Stroke::new(1.0_f32, Color32::from_rgb(0, 160, 0)));
        }
        if let Some(t) = play_tick {
            let x = x_of(t);
            if x >= x0 {
                p.vline(x, r.top()..=r.bottom(), Stroke::new(1.5_f32, Color32::from_rgb(224, 114, 74)));
            }
        }
        let hit = |pt: Pos2| hits.iter().rev().find(|h| h.1.contains(pt)).map(|h| h.0);
        let string_at = |y: f32| ((y - tab_top) / line_gap).round().clamp(0.0, (n_str.max(1) - 1) as f32) as usize;
        let snap = |t: u32| (t + grid / 2) / grid * grid;
        let mods = ui.input(|i| i.modifiers);

        // ---- velocity lane
        if let Some(pt) = resp.interact_pointer_pos() {
            if resp.drag_started() && pt.y >= vel_top {
                self.vel_drag = true;
                before("Change velocity", tracks);
            }
            if self.vel_drag && resp.dragged() {
                let v = (((vel_top + vel_h - pt.y) / vel_h) * 127.0).round().clamp(1.0, 127.0) as u8;
                let t = t_of(pt.x);
                for (s, &(ti, _)) in self.group.strings.iter().enumerate() {
                    if let Some(tr) = tracks.get_mut(ti) {
                        for (i, n) in tr.notes.iter_mut().enumerate() {
                            let near = (x_of(n.tick) - pt.x).abs() < 4.0 || (n.tick <= t && t < n.tick + (4.0 / self.ppt) as u32);
                            if near && (self.sel.is_empty() || self.sel.contains(&(s, i))) {
                                n.vel = v;
                            }
                        }
                    }
                }
                out.push(GtrAction::Edited);
            }
        }
        if resp.drag_stopped() && self.vel_drag {
            self.vel_drag = false;
        }
        let in_tab = |pt: Pos2| pt.y < vel_top && pt.x >= x0;

        // ---- tab mouse
        if resp.clicked() {
            if let Some(pt) = resp.interact_pointer_pos().filter(|&p| in_tab(p)) {
                match (self.tool, hit(pt)) {
                    (Tool::Eraser, Some((s, i))) => {
                        before("Delete Event", tracks);
                        let ti = self.group.strings[s].0;
                        if i < tracks[ti].notes.len() {
                            tracks[ti].notes.remove(i);
                        }
                        self.sel.clear();
                        out.push(GtrAction::Edited);
                    }
                    (Tool::Pencil, None) => {
                        self.fret_dlg = Some(FretDlg { string: string_at(pt.y), tick: snap(t_of(pt.x)), note: None });
                    }
                    (_, Some(h)) => {
                        if mods.ctrl || mods.command {
                            match self.sel.iter().position(|&x| x == h) {
                                Some(k) => {
                                    self.sel.remove(k);
                                }
                                None => self.sel.push(h),
                            }
                        } else {
                            self.sel = vec![h];
                        }
                        let (ti, _) = self.group.strings[h.0];
                        if let Some(n) = tracks.get(ti).and_then(|t| t.notes.get(h.1)) {
                            out.push(GtrAction::Monitor(ti, n.pitch, n.vel));
                        }
                    }
                    (_, None) => {
                        self.sel.clear();
                        self.cursor = snap(t_of(pt.x));
                    }
                }
            }
        }
        if resp.double_clicked() {
            if let Some(h) = resp.interact_pointer_pos().and_then(hit) {
                let ti = self.group.strings[h.0].0;
                if let Some(n) = tracks.get(ti).and_then(|t| t.notes.get(h.1)) {
                    self.fret_dlg = Some(FretDlg { string: h.0, tick: n.tick, note: Some(h) });
                }
            }
        }
        // drag = move (time on the grid, string up / down)
        if resp.drag_started() && self.tool == Tool::Arrow && !self.vel_drag {
            if let Some(pt) = ui.input(|i| i.pointer.press_origin()).filter(|&p| in_tab(p)) {
                if let Some(h) = hit(pt) {
                    if !self.sel.contains(&h) {
                        self.sel = vec![h];
                    }
                    before("Move Event", tracks);
                    let orig = self.sel.iter().filter_map(|&(s, i)| tracks.get(self.group.strings[s].0).and_then(|t| t.notes.get(i)).map(|n| ((s, i), n.tick, s))).collect();
                    self.drag = Some((pt, orig));
                }
            }
        }
        if let (Some((from, orig)), Some(pt)) = (self.drag.clone(), resp.interact_pointer_pos()) {
            if resp.dragged() {
                let dt = ((pt.x - from.x) / self.ppt) as i64;
                // time
                for &((s, i), t0, _) in &orig {
                    let ti = self.group.strings[s].0;
                    if let Some(n) = tracks.get_mut(ti).and_then(|t| t.notes.get_mut(i)) {
                        n.tick = snap((t0 as i64 + dt).max(0) as u32);
                    }
                }
                // string: on release (moving between tracks changes indices)
                self.drag = Some((from, orig));
                out.push(GtrAction::Edited);
            }
            if resp.drag_stopped() {
                let ds = ((pt.y - from.y) / line_gap).round() as i64;
                if ds != 0 {
                    self.move_strings(tracks, ds);
                }
                self.drag = None;
                out.push(GtrAction::Edited);
            }
        }
        // ---- keys
        if !ui.ctx().wants_keyboard_input() && !self.sel.is_empty() && resp.hovered() {
            let (del, up, dn, l, rt) = ui.input(|i| (i.key_pressed(egui::Key::Delete), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
            if del {
                before("Delete Event", tracks);
                let mut sel = std::mem::take(&mut self.sel);
                sel.sort_by(|a, b| b.cmp(a));
                for (s, i) in sel {
                    let ti = self.group.strings[s].0;
                    if i < tracks[ti].notes.len() {
                        tracks[ti].notes.remove(i);
                    }
                }
                out.push(GtrAction::Edited);
            } else if up || dn {
                before("Move Event", tracks);
                self.move_strings(tracks, if up { -1 } else { 1 });
                out.push(GtrAction::Edited);
            } else if l || rt {
                before("Move Event", tracks);
                for &(s, i) in &self.sel {
                    let ti = self.group.strings[s].0;
                    if let Some(n) = tracks.get_mut(ti).and_then(|t| t.notes.get_mut(i)) {
                        n.tick = if l { n.tick.saturating_sub(grid) } else { n.tick + grid };
                    }
                }
                out.push(GtrAction::Edited);
            }
        }
        self.fret_dialog(ui.ctx(), tracks, ppqn, &mut out, before);
        self.chord_window(ui.ctx(), tracks, ppqn, &mut out, before);
        self.bend_window(ui.ctx(), tracks, ppqn, &mut out, before);
        out
    }

    fn chord_window(&mut self, ctx: &egui::Context, tracks: &mut [EditTrack], ppqn: u32, out: &mut Vec<GtrAction>, before: &mut dyn FnMut(&'static str, &[EditTrack])) {
        let Some(mut c) = self.chord.take() else { return };
        let tuning = self.group.tuning();
        let mut open = true;
        let mut insert = false;
        egui::Window::new("Chord Window").id(egui::Id::new("gtr_chords")).open(&mut open).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (k, f) in CHD_FILES.iter().enumerate() {
                    ui.selectable_value(&mut c.file, k, f.0);
                }
            });
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Root").strong());
                    egui::Grid::new("chd_roots").spacing([2.0, 2.0]).show(ui, |ui| {
                        for (k, r) in ROOTS.iter().enumerate() {
                            ui.selectable_value(&mut c.root, k, *r);
                            if k % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Type").strong());
                    egui::ScrollArea::vertical().id_source("chd_types").max_height(170.0).show(ui, |ui| {
                        for (k, t) in crate::app::CHORD_TYPES.iter().enumerate().take(34) {
                            ui.selectable_value(&mut c.typ, k, if t.is_empty() { "(major)" } else { t });
                        }
                    });
                });
            });
            let notes = c.files.get(c.file).and_then(|f| f.get(c.root)).and_then(|r| r.get(c.typ)).copied();
            let shown = notes.map(|n| gtrtab::chord_notes(&n, &tuning)).unwrap_or_default();
            ui.label(egui::RichText::new(format!("{}{}", ROOTS[c.root], crate::app::CHORD_TYPES[c.typ])).size(20.0).strong());
            // the fretboard: strings top (1) to bottom, frets 0–12, a dot per note
            let (r, _) = ui.allocate_exact_size(vec2(420.0, 18.0 * tuning.len() as f32 + 10.0), Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, Color32::from_rgb(235, 220, 190));
            let fx = |f: f32| r.left() + 24.0 + f * 31.0;
            for f in 0..=12 {
                p.vline(fx(f as f32), r.top() + 5.0..=r.bottom() - 5.0, Stroke::new(if f == 0 { 3.0_f32 } else { 1.0 }, Color32::from_gray(90)));
            }
            for (s, &o) in tuning.iter().enumerate() {
                let y = r.top() + 9.0 + s as f32 * 18.0;
                p.hline(fx(0.0)..=fx(12.0), y, Stroke::new(1.0_f32, Color32::from_gray(60)));
                match shown.get(s).copied().flatten() {
                    Some(n) => {
                        let f = (n - o) as f32;
                        let x = if f == 0.0 { r.left() + 12.0 } else { (fx(f - 1.0) + fx(f)) / 2.0 };
                        p.circle_filled(pos2(x, y), 6.0, Color32::BLACK);
                        p.text(pos2(x, y), egui::Align2::CENTER_CENTER, (n - o).to_string(), egui::FontId::proportional(9.0), Color32::WHITE);
                    }
                    None => {
                        p.text(pos2(r.left() + 12.0, y), egui::Align2::CENTER_CENTER, "x", egui::FontId::proportional(11.0), Color32::from_gray(60));
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label("Strum");
                ui.add(egui::DragValue::new(&mut c.strum).range(0..=120).suffix(" ticks"));
                if ui.add_enabled(shown.iter().any(|x| x.is_some()), egui::Button::new(egui::RichText::new("Insert").strong())).clicked() {
                    insert = true;
                }
            });
            ui.label(egui::RichText::new("Insert puts the chord at the green cursor (click an empty place in the tablature) with the Length and Velocity above, then moves the cursor on by the length.").small());
            if insert {
                before("Insert Event", tracks);
                let len = ((self.len as f32 * ppqn as f32 / 480.0) as u32).max(1);
                // strummed from the lowest string up
                let n = shown.len();
                for (k, s) in (0..n).rev().enumerate() {
                    let Some(pitch) = shown[s] else { continue };
                    let ti = self.group.strings[s].0;
                    let t = self.cursor + c.strum * k as u32;
                    tracks[ti].notes.push(EditNote { tick: t, dur: len.saturating_sub(c.strum * k as u32).max(1), pitch, vel: self.vel });
                    tracks[ti].notes.sort_by_key(|x| x.tick);
                    out.push(GtrAction::Monitor(ti, pitch, self.vel));
                }
                self.cursor += len;
                out.push(GtrAction::Edited);
            }
        });
        if open {
            self.chord = Some(c);
        }
    }

    /// The pitch bend window: XGworks' guitar techniques (XG4\Pb) on the selected notes.
    fn bend_window(&mut self, ctx: &egui::Context, tracks: &mut [EditTrack], ppqn: u32, out: &mut Vec<GtrAction>, before: &mut dyn FnMut(&'static str, &[EditTrack])) {
        let Some((mut tech, mut file)) = self.bend else { return };
        let mut open = true;
        let mut apply = false;
        egui::Window::new("Pitch Bend").id(egui::Id::new("gtr_bend")).open(&mut open).resizable(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Technique").strong());
                    for (k, (_, name, _)) in gtrtab::BENDS.iter().enumerate() {
                        if ui.selectable_label(tech == k, *name).clicked() && tech != k {
                            tech = k;
                            file = 0;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Amount").strong());
                    let files = gtrtab::BENDS[tech].2;
                    file = file.min(files.len() - 1);
                    for (k, f) in files.iter().enumerate() {
                        ui.selectable_value(&mut file, k, gtrtab::bend_label(f));
                    }
                });
            });
            ui.separator();
            let n = self.sel.len();
            if ui.add_enabled(n > 0, egui::Button::new(egui::RichText::new(format!("Apply to {n} selected note(s)")).strong())).clicked() {
                apply = true;
            }
            ui.label(egui::RichText::new("The curve starts with each note and is cut at its end; the bend range is set to the template's (12 semitones) and the bend goes back to the centre after the note.").small());
        });
        if apply {
            let (dir, name, files) = gtrtab::BENDS[tech];
            let path = format!("Pb/{dir}/{}.mid", files[file]);
            match crate::platform::read(&crate::platform::xg4(&path)).and_then(|b| gtrtab::bend_template(&b, ppqn as u16)) {
                Some((curve, range)) => {
                    before(name, tracks);
                    let mut per: Vec<Vec<usize>> = vec![Vec::new(); self.group.strings.len()];
                    for &(s, i) in &self.sel {
                        per[s].push(i);
                    }
                    for (s, idx) in per.iter().enumerate() {
                        if !idx.is_empty() {
                            gtrtab::apply_bend(&mut tracks[self.group.strings[s].0], idx, &curve, range);
                        }
                    }
                    out.push(GtrAction::Edited);
                }
                None => out.push(GtrAction::Status(format!("XG4/{path} not found."))),
            }
        }
        self.bend = open.then_some((tech, file));
    }

    /// Move the selected notes `ds` strings (the pitch stays, the fret follows).
    fn move_strings(&mut self, tracks: &mut [EditTrack], ds: i64) {
        let n_str = self.group.strings.len() as i64;
        let mut sel = std::mem::take(&mut self.sel);
        sel.sort_by(|a, b| b.cmp(a));
        let mut moved = Vec::new();
        for (s, i) in sel {
            let ns = s as i64 + ds;
            if !(0..n_str).contains(&ns) {
                moved.push((s, None, i));
                continue;
            }
            let (from, to) = (self.group.strings[s].0, self.group.strings[ns as usize].0);
            if i >= tracks[from].notes.len() {
                continue;
            }
            let n = tracks[from].notes.remove(i);
            tracks[to].notes.push(n.clone());
            moved.push((ns as usize, Some(n), 0));
        }
        // select them again where they are now
        for (s, n, i) in moved {
            let ti = self.group.strings[s].0;
            tracks[ti].notes.sort_by_key(|x| x.tick);
            match n {
                Some(n) => {
                    if let Some(k) = tracks[ti].notes.iter().position(|x| (x.tick, x.pitch, x.dur, x.vel) == (n.tick, n.pitch, n.dur, n.vel)) {
                        self.sel.push((s, k));
                    }
                }
                None => self.sel.push((s, i)),
            }
        }
    }

    /// The Fret dialog (GtrAr 24356): buttons 0–24; a click plays and enters.
    fn fret_dialog(&mut self, ctx: &egui::Context, tracks: &mut [EditTrack], ppqn: u32, out: &mut Vec<GtrAction>, before: &mut dyn FnMut(&'static str, &[EditTrack])) {
        let Some(d) = self.fret_dlg else { return };
        let mut close = false;
        let open = self.open(d.string);
        egui::Window::new(format!("Fret — string {}", d.string + 1)).id(egui::Id::new("gtr_fret")).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("frets").spacing([3.0, 3.0]).show(ui, |ui| {
                for f in 0..=gtrtab::MAX_FRET {
                    let pitch = open + f;
                    if ui.add_sized([30.0, 22.0], egui::Button::new(f.to_string())).on_hover_text(gtrtab::note_name(pitch)).clicked() {
                        let ti = self.group.strings[d.string].0;
                        before("Insert Event", tracks);
                        match d.note {
                            Some((_, i)) => {
                                if let Some(n) = tracks.get_mut(ti).and_then(|t| t.notes.get_mut(i)) {
                                    n.pitch = pitch.min(127);
                                }
                            }
                            None => {
                                let len = (self.len as f32 * ppqn as f32 / 480.0) as u32;
                                tracks[ti].notes.push(EditNote { tick: d.tick, dur: len.max(1), pitch: pitch.min(127), vel: self.vel });
                                tracks[ti].notes.sort_by_key(|n| n.tick);
                            }
                        }
                        out.push(GtrAction::Monitor(ti, pitch.min(127), self.vel));
                        out.push(GtrAction::Edited);
                        close = true;
                    }
                    if f % 5 == 4 {
                        ui.end_row();
                    }
                }
            });
            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
        });
        if close {
            self.fret_dlg = None;
        }
    }
}

/// Grouping / 6-string Split dialog state.
pub struct GroupDlg {
    /// Some = split this track into the string tracks.
    pub split_from: Option<usize>,
    /// Some(existing group letter) when editing a group.
    pub existing: Option<(bool, u8)>,
    pub tuning: usize,
    /// Per string: (track index, channel, open note).
    pub strings: Vec<(usize, u8, u8)>,
}

impl GroupDlg {
    pub fn new_group(tracks: &[EditTrack], split_from: Option<usize>) -> GroupDlg {
        let free = gtrtab::empty_tracks(tracks);
        let ch = split_from.and_then(|t| tracks.get(t)).map_or(0, |t| t.channel & 0x0F);
        let tun = gtrtab::TUNINGS[0].1;
        let strings = tun.iter().enumerate().map(|(s, &o)| (free.get(s).copied().unwrap_or(usize::MAX), ch, o)).collect();
        GroupDlg { split_from, existing: None, tuning: 0, strings }
    }

    pub fn edit(tracks: &[EditTrack], g: &Group) -> GroupDlg {
        let strings = g.strings.iter().map(|&(ti, o)| (ti, tracks.get(ti).map_or(0, |t| t.channel & 0x0F), o)).collect();
        let tuning = gtrtab::TUNINGS.iter().position(|t| t.1 == g.tuning().as_slice()).unwrap_or(usize::MAX);
        GroupDlg { split_from: None, existing: Some((g.bass, g.letter)), tuning, strings }
    }

    /// Show it; Some(true) = OK, Some(false) = Cancel.
    pub fn ui(&mut self, ctx: &egui::Context, tracks: &[EditTrack], track_label: &dyn Fn(usize) -> String) -> Option<bool> {
        let mut res = None;
        let title = if self.split_from.is_some() { "6-string Split" } else { "Grouping" };
        egui::Window::new(title).id(egui::Id::new("gtr_group")).collapsible(false).resizable(false).show(ctx, |ui| {
            if let Some(src) = self.split_from {
                ui.label(format!("Split track {} into one track per string (the track is muted then).", track_label(src)));
            } else if let Some((bass, l)) = self.existing {
                ui.label(egui::RichText::new(format!("{}{}", if bass { "Bass" } else { "Guitar" }, (b'A' + l) as char)).strong());
            }
            ui.horizontal(|ui| {
                ui.label("Tuning");
                let name = gtrtab::TUNINGS.get(self.tuning).map_or("Default", |t| t.0);
                egui::ComboBox::from_id_source("gtr_tuning").width(140.0).selected_text(name).show_ui(ui, |ui| {
                    for (k, (n, notes)) in gtrtab::TUNINGS.iter().enumerate() {
                        if ui.selectable_label(self.tuning == k, *n).clicked() {
                            self.tuning = k;
                            let ch = self.strings.first().map_or(0, |s| s.1);
                            let free = gtrtab::empty_tracks(tracks);
                            let mut used: Vec<usize> = Vec::new();
                            self.strings = notes
                                .iter()
                                .enumerate()
                                .map(|(s, &o)| {
                                    let ti = self.strings.get(s).map(|x| x.0).filter(|&t| t != usize::MAX).or_else(|| free.iter().copied().find(|f| !used.contains(f))).unwrap_or(usize::MAX);
                                    used.push(ti);
                                    (ti, self.strings.get(s).map_or(ch, |x| x.1), o)
                                })
                                .collect();
                        }
                    }
                });
            });
            let editable = self.existing.is_none();
            egui::Grid::new("gtr_strings").num_columns(4).striped(true).show(ui, |ui| {
                for h in ["String", "Track", "Channel", "Tuning"] {
                    ui.label(egui::RichText::new(h).strong());
                }
                ui.end_row();
                let n = tracks.len();
                for (s, (ti, ch, open)) in self.strings.iter_mut().enumerate() {
                    ui.label(format!("{}", s + 1));
                    let cur = if *ti == usize::MAX { "—".to_string() } else { track_label(*ti) };
                    ui.add_enabled_ui(editable, |ui| {
                        egui::ComboBox::from_id_source(("gtr_tr", s)).width(170.0).selected_text(cur).show_ui(ui, |ui| {
                            for k in 0..n {
                                if tracks[k].conductor {
                                    continue;
                                }
                                ui.selectable_value(ti, k, track_label(k));
                            }
                        });
                    });
                    let mut c = *ch as u32 + 1;
                    ui.add(egui::DragValue::new(&mut c).range(1..=16));
                    *ch = (c - 1) as u8;
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(open).range(0..=127));
                        ui.label(gtrtab::note_name(*open));
                    });
                    ui.end_row();
                }
            });
            let mut seen = Vec::new();
            let dup = self.strings.iter().any(|s| s.0 == usize::MAX || seen.contains(&s.0) || {
                seen.push(s.0);
                Some(s.0) == self.split_from
            });
            if dup {
                ui.colored_label(Color32::RED, "Each string needs its own track (not the split one).");
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!dup, egui::Button::new("OK")).clicked() {
                    res = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    res = Some(false);
                }
            });
        });
        res
    }

    pub fn bass(&self) -> bool {
        match self.existing {
            Some((b, _)) => b,
            None => self.tuning >= gtrtab::FIRST_BASS && self.tuning < gtrtab::TUNINGS.len(),
        }
    }
}
