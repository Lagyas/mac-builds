//! The Piano Roll's Pitch Bend window (PitchBend.hlp, XGworks.exe dialog
//! 1501): guitar techniques from XG4\Pb as pitch bend on the selected note.
//!
//! - display (1502): the template as adjusted (green), the bends already
//!   there (grey), the notes in view (yellow, at their interval to the note),
//!   the blue / red lines = start / end of the horizontal rate (drag them)
//! - Display slider: scrolls the view; Offset / Rate under it = horizontal;
//!   Rate / Offset at the right = vertical
//! - File: technique and type lists; Connect (結合) joins the next note,
//!   Add (加算) adds to the bends there; Reset, Monitor, Insert

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use xgworks_core::gtrtab::{self, BendAdjust};
use xgworks_core::EditTrack;

use super::{RollCtx, RollState};

pub struct PbWin {
    tech: usize,
    file: usize,
    adj: BendAdjust,
    connect: bool,
    add: bool,
    /// Display slider: view start, clocks from one bar before the note.
    view: i32,
    /// The loaded template: (tech, file) → curve, range.
    tpl: Option<((usize, usize), Option<(Vec<(u32, i16)>, u8)>)>,
    /// Monitor: (time in s, MIDI bytes) still to send.
    preview: Vec<(f64, Vec<u8>)>,
    /// Dragging the blue (false) or red (true) line.
    drag: Option<bool>,
}

impl PbWin {
    pub fn new() -> Self {
        PbWin { tech: 0, file: 0, adj: BendAdjust::default(), connect: false, add: false, view: 0, tpl: None, preview: Vec::new(), drag: None }
    }

    fn template(&mut self, ppqn: u32) -> Option<(Vec<(u32, i16)>, u8)> {
        let key = (self.tech, self.file);
        if self.tpl.as_ref().map(|t| t.0) != Some(key) {
            let (dir, _, files) = gtrtab::BENDS[self.tech];
            let path = format!("Pb/{dir}/{}.mid", files[self.file.min(files.len() - 1)]);
            let t = crate::platform::read(&crate::platform::xg4(&path)).and_then(|b| gtrtab::bend_template(&b, ppqn as u16));
            // a new template: the rate lines around all of it (Reset)
            let len = t.as_ref().and_then(|t| t.0.last()).map_or(0, |x| x.0);
            self.adj = BendAdjust { b: len, ..BendAdjust::default() };
            self.tpl = Some((key, t));
        }
        self.tpl.as_ref().and_then(|t| t.1.clone())
    }
}

const GREEN: Color32 = Color32::from_rgb(0, 200, 0);
const GREY: Color32 = Color32::from_gray(150);
const YELLOW: Color32 = Color32::from_rgb(230, 210, 0);

impl RollState {
    /// Toolbar button 8 / Alt+D: open the window for the selected note.
    pub(super) fn open_pb(&mut self) {
        if self.sel.is_empty() {
            self.hover = "Pitch Bend: select the note to bend first.".into();
            return;
        }
        if self.pb.is_none() {
            self.pb = Some(PbWin::new());
        }
    }

    /// The window; returns true when it inserted.
    pub(super) fn pb_window(&mut self, ctx: &egui::Context, tr: &mut EditTrack, cx: &RollCtx) -> bool {
        let Some(mut w) = self.pb.take() else { return false };
        let ppqn = cx.ppqn.max(1);
        // Monitor: send what is due
        let now = ctx.input(|i| i.time);
        if !w.preview.is_empty() {
            w.preview.retain(|(t, b)| {
                if *t <= now {
                    (cx.send)(b);
                    false
                } else {
                    true
                }
            });
            ctx.request_repaint();
        }
        let note_i = self.sel.iter().copied().filter(|&i| i < tr.notes.len()).min();
        let tpl = w.template(ppqn);
        let curve = tpl.as_ref().map(|(c, _)| gtrtab::adjust_bend(c, &w.adj)).unwrap_or_default();
        let range = tpl.as_ref().map_or(2, |t| t.1).max(1);
        let tpl_len = tpl.as_ref().and_then(|t| t.0.last()).map_or(ppqn, |x| x.0.max(1));
        let mut open = true;
        let (mut insert, mut monitor, mut reset) = (false, false, false);
        let ch = tr.channel & 0x0F;
        egui::Window::new("Pitch Bend").id(egui::Id::new(("roll_pb", self.track))).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // ---- left: display, Display, horizontal Offset / Rate
                ui.vertical(|ui| {
                    let (resp, p) = ui.allocate_painter(Vec2::new(330.0, 220.0), Sense::click_and_drag());
                    let r = resp.rect;
                    p.rect_filled(r, 0.0, Color32::BLACK);
                    let bar = ppqn * 4;
                    let Some(n) = note_i.and_then(|i| tr.notes.get(i)) else {
                        p.text(r.center(), egui::Align2::CENTER_CENTER, "Select a note in the Piano Roll", egui::FontId::proportional(12.0), Color32::WHITE);
                        return;
                    };
                    let span = (n.dur + bar).max(tpl_len + bar / 2).max(bar * 2) as f32;
                    let t0 = n.tick as i64 - (bar / 2) as i64 + w.view as i64;
                    let x_of = |t: i64| r.left() + (t - t0) as f32 / span * r.width();
                    let t_of = |x: f32| t0 + ((x - r.left()) / r.width() * span) as i64;
                    let y_of = |v: f32| r.center().y - v / 8192.0 * (r.height() / 2.0 - 6.0);
                    // semitone lines of the range, centre axis
                    for s in -(range as i32)..=(range as i32) {
                        let y = y_of(s as f32 * 8192.0 / range as f32);
                        p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], Stroke::new(1.0_f32, if s == 0 { Color32::from_gray(110) } else { Color32::from_gray(40) }));
                    }
                    // notes in view (yellow, at their interval)
                    for m in &tr.notes {
                        let (a, b) = (x_of(m.tick as i64), x_of((m.tick + m.dur) as i64));
                        if b < r.left() || a > r.right() {
                            continue;
                        }
                        let y = y_of((m.pitch as f32 - n.pitch as f32) * 8192.0 / range as f32);
                        if y < r.top() || y > r.bottom() {
                            continue;
                        }
                        p.rect_filled(Rect::from_min_max(Pos2::new(a.max(r.left()), y - 2.0), Pos2::new(b.min(r.right()), y + 2.0)), 0.0, YELLOW);
                    }
                    // the bends already there (grey step graph)
                    let mut last: Option<Pos2> = None;
                    for e in &tr.others {
                        if let xgworks_core::Event::Chan { t, data } = e {
                            if data.len() == 3 && data[0] == 0xE0 | ch {
                                let v = ((data[1] as i32 | (data[2] as i32) << 7) - 8192) as f32;
                                let q = Pos2::new(x_of(*t as i64).clamp(r.left(), r.right()), y_of(v));
                                if let Some(l) = last {
                                    p.line_segment([l, Pos2::new(q.x, l.y)], Stroke::new(1.0_f32, GREY));
                                    p.line_segment([Pos2::new(q.x, l.y), q], Stroke::new(1.0_f32, GREY));
                                }
                                last = Some(q);
                            }
                        }
                    }
                    if let Some(l) = last {
                        p.line_segment([l, Pos2::new(r.right(), l.y)], Stroke::new(1.0_f32, GREY));
                    }
                    // the template as adjusted (green)
                    let pts: Vec<Pos2> = curve.iter().map(|&(dt, v)| Pos2::new(x_of(n.tick as i64 + dt), y_of(v as f32))).collect();
                    if pts.len() > 1 {
                        let mut steps = Vec::new();
                        for k in 0..pts.len() {
                            if k > 0 {
                                steps.push(Pos2::new(pts[k].x, pts[k - 1].y));
                            }
                            steps.push(pts[k]);
                        }
                        p.add(egui::Shape::line(steps, Stroke::new(1.5_f32, GREEN)));
                    }
                    // the rate lines: blue = start, red = end (template clocks)
                    let line_x = |c: u32| x_of(n.tick as i64 + w.adj.off_t as i64 + c as i64);
                    let (bx, rx) = (line_x(w.adj.a), line_x(w.adj.b));
                    p.line_segment([Pos2::new(bx, r.top()), Pos2::new(bx, r.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 255)));
                    p.line_segment([Pos2::new(rx, r.top()), Pos2::new(rx, r.bottom())], Stroke::new(1.0_f32, Color32::RED));
                    if let Some(pos) = resp.interact_pointer_pos() {
                        if resp.drag_started() || resp.clicked() {
                            w.drag = Some((pos.x - rx).abs() < (pos.x - bx).abs());
                        }
                        if let Some(red) = w.drag {
                            let c = (t_of(pos.x) - n.tick as i64 - w.adj.off_t as i64).clamp(0, tpl_len as i64 * 4) as u32;
                            if red {
                                w.adj.b = c.max(w.adj.a);
                            } else {
                                w.adj.a = c.min(w.adj.b);
                            }
                        }
                    }
                    if resp.drag_stopped() || resp.clicked() {
                        w.drag = None;
                    }
                    resp.on_hover_text("Green: the bend to insert; grey: the bends there; yellow: the notes. Drag the blue / red line: where the horizontal rate starts / ends.");
                    ui.add_space(4.0);
                    ui.label("Display");
                    ui.add(egui::Slider::new(&mut w.view, -(bar as i32)..=(span as i32)).show_value(false));
                    ui.label("Offset");
                    ui.add(egui::Slider::new(&mut w.adj.off_t, -(ppqn as i32 * 2)..=(ppqn as i32 * 2)).suffix(" clk"));
                    ui.label("Rate");
                    ui.add(egui::Slider::new(&mut w.adj.scale_t, 10..=400).suffix(" %"));
                });
                // ---- vertical Rate / Offset, Connect, Add, Reset
                ui.vertical(|ui| {
                    ui.label("Rate");
                    ui.add(egui::Slider::new(&mut w.adj.scale_v, 0..=200).vertical().suffix(" %"));
                    ui.label("Offset");
                    ui.add(egui::Slider::new(&mut w.adj.off_v, -8192..=8191).vertical());
                    ui.add_space(6.0);
                    ui.toggle_value(&mut w.connect, "Connect").on_hover_text("Join the next note to this one (one note, the bend leads to the next one's pitch)");
                    ui.toggle_value(&mut w.add, "Add").on_hover_text("Add to the bends already there (else they are replaced)");
                    reset = ui.button("Reset").on_hover_text("Back to the template as it is").clicked();
                });
                // ---- File: technique and type
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("File").strong());
                    ui.horizontal_top(|ui| {
                        egui::ScrollArea::vertical().id_source("pb_tech").max_height(230.0).show(ui, |ui| {
                            ui.vertical(|ui| {
                                for (k, (dir, name, _)) in gtrtab::BENDS.iter().enumerate() {
                                    if ui.selectable_label(w.tech == k, *dir).on_hover_text(*name).clicked() && w.tech != k {
                                        w.tech = k;
                                        w.file = 0;
                                    }
                                }
                            });
                        });
                        egui::ScrollArea::vertical().id_source("pb_file").max_height(230.0).show(ui, |ui| {
                            ui.vertical(|ui| {
                                for (k, f) in gtrtab::BENDS[w.tech].2.iter().enumerate() {
                                    ui.selectable_value(&mut w.file, k, *f).on_hover_text(gtrtab::bend_label(f));
                                }
                            });
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        monitor = ui.add_enabled(note_i.is_some() && tpl.is_some(), egui::Button::new("Monitor")).clicked();
                        insert = ui.add_enabled(note_i.is_some() && tpl.is_some(), egui::Button::new(egui::RichText::new("Insert").strong())).clicked();
                    });
                    if tpl.is_none() {
                        let (dir, _, files) = gtrtab::BENDS[w.tech];
                        ui.colored_label(Color32::RED, format!("XG4/Pb/{dir}/{}.mid not found", files[w.file.min(files.len() - 1)]));
                    }
                });
            });
        });
        if reset {
            w.adj = BendAdjust { b: tpl_len, ..BendAdjust::default() };
            w.view = 0;
        }
        let mut changed = false;
        if let (Some(i), true) = (note_i, insert || monitor) {
            if insert {
                self.snapshot(tr, "Insert Pitch Bend");
                if let Some(k) = gtrtab::insert_bend(tr, i, &curve, range, w.add, w.connect) {
                    self.sel = vec![k];
                    changed = true;
                }
            } else {
                // Monitor: the note with the bend, on a copy of the track
                let mut t = tr.clone();
                if let Some(k) = gtrtab::insert_bend(&mut t, i, &curve, range, w.add, w.connect) {
                    let n = t.notes[k].clone();
                    let (a, b) = (n.tick.saturating_sub(3), n.tick + n.dur);
                    let at = |tick: u32| now + ((cx.tick_ms)(tick) - (cx.tick_ms)(a)).max(0.0) / 1000.0;
                    let mut q: Vec<(f64, Vec<u8>)> = Vec::new();
                    for e in &t.others {
                        if let xgworks_core::Event::Chan { t: et, data } = e {
                            if *et >= a && *et <= b && data[0] & 0x0F == ch && matches!(data[0] & 0xF0, 0xB0 | 0xE0) {
                                q.push((at(*et), data.clone()));
                            }
                        }
                    }
                    q.push((at(n.tick), vec![0x90 | ch, n.pitch, n.vel.max(1)]));
                    q.push((at(b), vec![0x90 | ch, n.pitch, 0]));
                    q.push((at(b) + 0.01, vec![0xE0 | ch, 0, 64]));
                    q.sort_by(|x, y| x.0.total_cmp(&y.0));
                    w.preview = q;
                    ctx.request_repaint();
                }
            }
        }
        if open {
            self.pb = Some(w);
        } else {
            // closed while monitoring: the note off and the centre now
            for (_, b) in &w.preview {
                if (b[0] & 0xF0 == 0x90 && b[2] == 0) || b[0] & 0xF0 == 0xE0 {
                    (cx.send)(b);
                }
            }
        }
        changed
    }
}
