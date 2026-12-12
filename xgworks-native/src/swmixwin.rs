//! Plug-in ▸ SW1000XG Mixer (SwMixer.dll, SwMixer.hlp): the SW1000XG card's
//! 14 audio parts drawn with the plug-in's own bitmaps (SwMixer.dll 23005
//! panel 556 × 357, knobs 23009–23018, mute 23019–23022, fader caps
//! 23006 / 23007), loaded at run time; without SwMixer.dll a drawn panel.
//! Geometry from `FUN_10008b7c`: part pitch 37 px; Input box (4, 72);
//! Dry / Rev / Cho / Var knobs (2, 86 / 117 / 146 / 175); Mute (10, 207);
//! Pan (2, 227); fader (8, 264), Master fader (528, 264).
//!
//! Drag a knob or fader (Ctrl: all A/D or all Pci parts alike, Ctrl+Shift:
//! the other way, Ctrl+Alt: the stereo pair), wheel, Home / PgUp / End /
//! PgDn on the selected control, double-click = its initial value; click
//! Mute; double-click Input = Input Category. Every change goes out at once
//! (`F0 43 1n 4C 10 pp ll dd F7`). Toolbar: Open / Save .SWM, Setup, Audio
//! Preset, Send, Insert, Record.

use crate::peres;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};
use std::collections::HashMap;
use xgworks_core::swmix::{self, prm, AdPresets, SwMix, SwPart, PARTS};

pub const PANEL: [f32; 2] = [556.0, 357.0];
const TOOLBAR_H: f32 = 22.0;
pub const CLIENT: [f32; 2] = [556.0, 357.0 + TOOLBAR_H];
const PITCH: f32 = 37.0;
const KNOBS: [(u8, f32, u32); 4] = [(prm::DRY, 86.0, 23009), (prm::REV, 117.0, 23011), (prm::CHO, 146.0, 23013), (prm::VAR, 175.0, 23015)];
const PAN_Y: f32 = 227.0;
const MUTE: (f32, f32) = (10.0, 207.0);
const FADER: (f32, f32) = (8.0, 264.0);
const MASTER_X: f32 = 528.0;
const INPUT: (f32, f32, f32, f32) = (4.0, 72.0, 27.0, 11.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ctl {
    Knob(usize, u8),
    Fader(usize),
    Mute(usize),
    Input(usize),
    Master,
}

/// What the window asks the program to do.
pub enum SwAction {
    /// Send these messages to the mixer's port (and record them while Record is on).
    Send(Vec<Vec<u8>>),
    /// Insert the messages into track `track` (1-based) at Meas/Beat/Clock, `interval` apart.
    Insert { track: usize, pos: [u32; 3], interval: u32, msgs: Vec<Vec<u8>> },
    /// Record was switched on (start playing) / off.
    Record(bool),
    /// Toolbar Open / Save .SWM.
    Open,
    Save(String),
}

enum Dlg {
    Setup { port: u8, dev: u8, track: usize, monitor: bool },
    Insert { track: usize, pos: [u32; 3], interval: u32, offset: bool },
    Preset { pair: usize, monitor: bool },
    Input([u16; PARTS]),
}

pub struct SwMixer {
    pub mix: SwMix,
    /// Song port (0 = port 1) and device number (0 = 1).
    pub port: u8,
    pub dev: u8,
    /// Insert / record track (1-based track number).
    pub track: usize,
    pub play_monitor: bool,
    pub recording: bool,
    sel: Option<Ctl>,
    drag: Option<(Ctl, f32, SwMix)>,
    dlg: Option<Dlg>,
    ad: [AdPresets; 2],
    sprites: Option<HashMap<u32, egui::TextureHandle>>,
    tried: bool,
}

impl Default for SwMixer {
    fn default() -> Self {
        SwMixer {
            mix: SwMix::default(),
            port: 0,
            dev: 0,
            track: 17,
            play_monitor: true,
            recording: false,
            sel: None,
            drag: None,
            dlg: None,
            ad: Default::default(),
            sprites: None,
            tried: false,
        }
    }
}

fn knob_rect(p: usize, y: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(2.0 + PITCH * p as f32, y), vec2(32.0, h))
}

fn ctl_rect(c: Ctl) -> Rect {
    match c {
        Ctl::Knob(p, prm::PAN) => knob_rect(p, PAN_Y, 32.0),
        Ctl::Knob(p, ll) => knob_rect(p, KNOBS.iter().find(|k| k.0 == ll).map_or(86.0, |k| k.1), 29.0),
        Ctl::Fader(p) => Rect::from_min_size(pos2(FADER.0 + PITCH * p as f32, FADER.1), vec2(18.0, 84.0)),
        Ctl::Mute(p) => Rect::from_min_size(pos2(MUTE.0 + PITCH * p as f32, MUTE.1), vec2(16.0, 17.0)),
        Ctl::Input(p) => Rect::from_min_size(pos2(INPUT.0 + PITCH * p as f32, INPUT.1), vec2(INPUT.2, INPUT.3)),
        Ctl::Master => Rect::from_min_size(pos2(MASTER_X, FADER.1), vec2(18.0, 84.0)),
    }
}

fn all_ctls() -> Vec<Ctl> {
    let mut v = Vec::new();
    for p in 0..PARTS {
        v.push(Ctl::Input(p));
        for k in KNOBS {
            v.push(Ctl::Knob(p, k.0));
        }
        v.push(Ctl::Mute(p));
        v.push(Ctl::Knob(p, prm::PAN));
        v.push(Ctl::Fader(p));
    }
    v.push(Ctl::Master);
    v
}

impl SwMixer {
    fn load(&mut self, ctx: &egui::Context) {
        self.tried = true;
        let read_ini = |n: &str| crate::platform::read(&crate::platform::xg4(n)).map(|b| b.iter().map(|&c| c as char).collect::<String>()).unwrap_or_default();
        self.ad = [AdPresets::parse(&read_ini("SwAd1.ini")), AdPresets::parse(&read_ini("SwAd2.ini"))];
        let Some(dll) = crate::platform::read(&crate::platform::xg4("SwMixer.dll")) else { return };
        let bms = peres::load_bitmaps(&dll, |id| (23001..=23235).contains(&id));
        if !bms.contains_key(&23005) {
            return;
        }
        let mut m = HashMap::new();
        for (id, mut b) in bms {
            if id == 23001 {
                peres::face_to_alpha(&mut b);
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([b.w, b.h], &b.rgba);
            m.insert(id, ctx.load_texture(format!("swm{id}"), img, egui::TextureOptions::NEAREST));
        }
        self.sprites = Some(m);
    }

    fn spr(&self, p: &egui::Painter, o: Pos2, id: u32, at: Pos2) -> bool {
        let Some(t) = self.sprites.as_ref().and_then(|s| s.get(&id)) else { return false };
        let [w, h] = t.size();
        p.image(t.id(), Rect::from_min_size(o + at.to_vec2(), vec2(w as f32, h as f32)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        true
    }

    fn value(&self, c: Ctl) -> u8 {
        match c {
            Ctl::Knob(p, ll) => self.mix.parts[p].get(ll),
            Ctl::Fader(p) => self.mix.parts[p].vol,
            Ctl::Mute(p) => self.mix.parts[p].mute,
            Ctl::Input(_) => 0,
            Ctl::Master => self.mix.master,
        }
    }

    /// Set a control (and its linked parts); the messages for what changed.
    fn set(&mut self, c: Ctl, v: i32, mods: egui::Modifiers, from: &SwMix) -> Vec<Vec<u8>> {
        let (p0, ll) = match c {
            Ctl::Knob(p, ll) => (p, ll),
            Ctl::Fader(p) => (p, prm::VOL),
            Ctl::Mute(p) => (p, prm::MUTE),
            Ctl::Master => {
                self.mix.master = v.clamp(0, 127) as u8;
                return Vec::new(); // the card's own master (its driver), not a MIDI message
            }
            Ctl::Input(_) => return Vec::new(),
        };
        let (lo, hi) = match ll {
            prm::PAN => (1, 127),
            prm::MUTE => (0, 1),
            _ => (0, 127),
        };
        let v = v.clamp(lo, hi);
        let d = v - from.parts[p0].get(ll) as i32;
        let ctrl = mods.ctrl || mods.command;
        let targets: Vec<(usize, i32)> = if ctrl && mods.alt {
            vec![(p0, v), (p0 ^ 1, from.parts[p0 ^ 1].get(ll) as i32 + d)]
        } else if ctrl {
            let analog = from.parts[p0].analog();
            (0..PARTS)
                .filter(|&q| from.parts[q].analog() == analog)
                .map(|q| (q, from.parts[q].get(ll) as i32 + if q == p0 || !mods.shift { d } else { -d }))
                .collect()
        } else {
            vec![(p0, v)]
        };
        let mut out = Vec::new();
        for (q, nv) in targets {
            let nv = nv.clamp(lo, hi) as u8;
            if self.mix.parts[q].get(ll) != nv {
                self.mix.parts[q].set(ll, nv);
                out.push(swmix::param_msg(self.dev, q, ll, nv));
            }
        }
        out
    }

    fn initial(c: Ctl) -> i32 {
        match c {
            Ctl::Knob(p, ll) => SwPart::initial(p).get(ll) as i32,
            Ctl::Fader(p) => SwPart::initial(p).vol as i32,
            Ctl::Mute(_) => 1,
            Ctl::Master => 127,
            Ctl::Input(_) => 0,
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ports: &[String], dragging_ok: bool) -> Vec<SwAction> {
        let ctx = ui.ctx().clone();
        if !self.tried {
            self.load(&ctx);
        }
        let mut out = Vec::new();
        let (resp, p) = ui.allocate_painter(vec2(CLIENT[0], CLIENT[1]), Sense::click_and_drag());
        let o0 = resp.rect.min;
        p.rect_filled(Rect::from_min_size(o0, vec2(CLIENT[0], TOOLBAR_H)), 0.0, Color32::from_gray(192));
        self.toolbar(ui, &p, o0, &mut out);
        let o = o0 + vec2(0.0, TOOLBAR_H);
        if !self.spr(&p, o, 23005, Pos2::ZERO) {
            self.fallback(&p, o);
        }
        // ---- the parts
        for part in 0..PARTS {
            let x = PITCH * part as f32;
            let sel = |c: Ctl| self.sel == Some(c);
            let ir = ctl_rect(Ctl::Input(part)).translate(o.to_vec2());
            p.rect_filled(ir, 0.0, if sel(Ctl::Input(part)) { Color32::from_rgb(170, 230, 230) } else { Color32::from_gray(215) });
            p.text(ir.center(), egui::Align2::CENTER_CENTER, swmix::input_label(self.mix.parts[part].input), egui::FontId::proportional(9.0), Color32::BLACK);
            for (ll, y, bm) in KNOBS {
                self.knob(&p, o, bm, pos2(x + 2.0, y), vec2(16.0, 18.0), self.mix.parts[part].get(ll), sel(Ctl::Knob(part, ll)));
            }
            self.knob(&p, o, 23017, pos2(x + 2.0, PAN_Y), vec2(16.0, 20.0), self.mix.parts[part].pan, sel(Ctl::Knob(part, prm::PAN)));
            let muted = self.mix.parts[part].mute == 0;
            let bm = if muted { 23021 } else { 23019 } + sel(Ctl::Mute(part)) as u32;
            if !self.spr(&p, o, bm, pos2(x + MUTE.0, MUTE.1)) {
                let r = Rect::from_min_size(o + vec2(x + MUTE.0, MUTE.1), vec2(16.0, 17.0));
                p.rect_filled(r, 1.0, if muted { Color32::BLACK } else { Color32::from_gray(200) });
                p.text(r.center(), egui::Align2::CENTER_CENTER, "M", egui::FontId::proportional(9.0), if muted { Color32::WHITE } else { Color32::BLACK });
            }
            self.fader(&p, o, x + FADER.0, self.mix.parts[part].vol, sel(Ctl::Fader(part)));
        }
        self.fader(&p, o, MASTER_X, self.mix.master, self.sel == Some(Ctl::Master));

        // ---- mouse
        let hit = |pt: Pos2| all_ctls().into_iter().find(|&c| ctl_rect(c).translate(o.to_vec2()).contains(pt));
        let mods = ui.input(|i| i.modifiers);
        if resp.drag_started() {
            if let Some(c) = ui.input(|i| i.pointer.press_origin()).and_then(hit) {
                if !matches!(c, Ctl::Mute(_) | Ctl::Input(_)) && dragging_ok {
                    self.sel = Some(c);
                    self.drag = Some((c, ui.input(|i| i.pointer.press_origin()).map_or(0.0, |p| p.y), self.mix));
                }
            }
        }
        if let (Some((c, y0, from)), Some(pt)) = (self.drag, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let dy = y0 - pt.y;
                let v0 = match c {
                    Ctl::Knob(p, ll) => from.parts[p].get(ll),
                    Ctl::Fader(p) => from.parts[p].vol,
                    _ => from.master,
                };
                let v = match c {
                    Ctl::Fader(_) | Ctl::Master => v0 as i32 + (dy * 127.0 / 70.0).round() as i32,
                    _ => v0 as i32 + dy.round() as i32,
                };
                let m = self.set(c, v, mods, &from);
                if !m.is_empty() {
                    out.push(SwAction::Send(m));
                }
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if resp.clicked() || resp.double_clicked() {
            if let Some(c) = resp.interact_pointer_pos().and_then(hit) {
                self.sel = Some(c);
                let from = self.mix;
                match c {
                    Ctl::Mute(p) if resp.clicked() => {
                        let m = self.set(c, 1 - from.parts[p].mute as i32, mods, &from);
                        out.push(SwAction::Send(m));
                    }
                    Ctl::Input(_) if resp.double_clicked() => {
                        self.dlg = Some(Dlg::Input(std::array::from_fn(|k| self.mix.parts[k].input)));
                    }
                    Ctl::Mute(_) | Ctl::Input(_) => {}
                    _ if resp.double_clicked() => {
                        let m = self.set(c, Self::initial(c), mods, &from);
                        out.push(SwAction::Send(m));
                    }
                    _ => {}
                }
            }
        }
        // wheel / keys on the selected control
        if let Some(c) = self.sel.filter(|c| !matches!(c, Ctl::Input(_))) {
            let wheel = if resp.hovered() { ui.input(|i| i.raw_scroll_delta.y) } else { 0.0 };
            let keys = ui.input(|i| {
                let up = i.key_pressed(egui::Key::Home) || i.key_pressed(egui::Key::PageUp);
                let dn = i.key_pressed(egui::Key::End) || i.key_pressed(egui::Key::PageDown);
                up as i32 - dn as i32
            });
            let d = keys + if wheel > 0.0 { 1 } else if wheel < 0.0 { -1 } else { 0 };
            if d != 0 {
                let from = self.mix;
                let m = self.set(c, self.value(c) as i32 + d, mods, &from);
                if !m.is_empty() {
                    out.push(SwAction::Send(m));
                }
            }
        }
        self.dialogs(&ctx, ports, &mut out);
        out
    }

    fn knob(&self, p: &egui::Painter, o: Pos2, bm: u32, at: Pos2, c: egui::Vec2, v: u8, sel: bool) {
        if !self.spr(p, o, bm + sel as u32, at) {
            let ctr = o + at.to_vec2() + c;
            p.circle_filled(ctr, 7.0, Color32::BLACK);
            p.circle_stroke(ctr, 7.5, Stroke::new(1.5_f32, if sel { Color32::from_rgb(0, 230, 230) } else { Color32::WHITE }));
        }
        // the pointer, -135°..+135° over 0..127, as on XGworks' own mixer
        let a = (-135.0 + 270.0 * v as f32 / 127.0).to_radians();
        let ctr = o + at.to_vec2() + c;
        p.line_segment([ctr, ctr + vec2(7.0 * a.sin(), -7.0 * a.cos())], Stroke::new(1.5_f32, if sel { Color32::from_rgb(0, 255, 255) } else { Color32::WHITE }));
    }

    fn fader(&self, p: &egui::Painter, o: Pos2, x: f32, v: u8, sel: bool) {
        let y = FADER.1 + ((127 - v as u32) * 70 / 127) as f32;
        if !self.spr(p, o, if sel { 23007 } else { 23006 }, pos2(x, y)) {
            let r = Rect::from_min_size(o + vec2(x, y), vec2(18.0, 14.0));
            p.rect_filled(r, 1.0, if sel { Color32::from_rgb(120, 230, 230) } else { Color32::from_gray(200) });
            p.hline(r.x_range(), r.center().y, Stroke::new(2.0_f32, Color32::RED));
        }
    }

    fn fallback(&self, p: &egui::Painter, o: Pos2) {
        p.rect_filled(Rect::from_min_size(o, vec2(PANEL[0], PANEL[1])), 0.0, Color32::from_gray(80));
        for part in 0..PARTS {
            let x = o.x + PITCH * part as f32;
            p.vline(x + 36.0, o.y..=o.y + PANEL[1], Stroke::new(1.0_f32, Color32::from_gray(30)));
            for (t, y) in [("Input", 62.0), ("Dry", 84.0), ("Rev", 115.0), ("Cho", 144.0), ("Var", 173.0), ("Pan", 225.0)] {
                p.text(pos2(x + 3.0, o.y + y), egui::Align2::LEFT_BOTTOM, t, egui::FontId::proportional(8.0), Color32::from_rgb(200, 200, 255));
            }
            let r = Rect::from_min_size(pos2(x + FADER.0, o.y + FADER.1), vec2(18.0, 84.0));
            p.rect_filled(r, 0.0, Color32::from_rgb(153, 153, 204));
        }
        p.rect_filled(Rect::from_min_size(o + vec2(MASTER_X, FADER.1), vec2(18.0, 84.0)), 0.0, Color32::from_rgb(255, 153, 153));
        p.text(o + vec2(MASTER_X + 9.0, 240.0), egui::Align2::CENTER_CENTER, "Master", egui::FontId::proportional(9.0), Color32::WHITE);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, o: Pos2, out: &mut Vec<SwAction>) {
        // 23001: seven 16-px icons (Open, Save, Setup, Audio Preset, Send, Insert, Record)
        const TIPS: [&str; 7] = ["Open SW1000XG Mixer File (F2)", "Save SW1000XG Mixer File (F3)", "SW1000XG Mixer Setup (F4)", "Audio Preset (F5)", "Send (F6)", "Insert (F7)", "Record (F8)"];
        for (k, tip) in TIPS.iter().enumerate() {
            let r = Rect::from_min_size(o + vec2(4.0 + k as f32 * 23.0, 2.0), vec2(22.0, 18.0));
            let resp = ui.interact(r, ui.id().with(("swtool", k)), Sense::click()).on_hover_text(*tip);
            let down = resp.is_pointer_button_down_on() || (k == 6 && self.recording);
            p.rect_filled(r, 0.0, Color32::from_gray(if down { 160 } else { 192 }));
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_gray(if down { 90 } else { 240 })));
            let drawn = self.sprites.as_ref().and_then(|s| s.get(&23001)).map(|t| {
                let w = t.size()[0] as f32;
                let ir = Rect::from_center_size(r.center(), vec2(16.0, 14.0));
                p.image(t.id(), ir, Rect::from_min_max(pos2(k as f32 * 16.0 / w, 0.0), pos2((k + 1) as f32 * 16.0 / w, 1.0)), Color32::WHITE);
            });
            if drawn.is_none() {
                p.text(r.center(), egui::Align2::CENTER_CENTER, ["Op", "Sv", "Su", "Pr", "Tx", "In", "Rc"][k], egui::FontId::proportional(9.0), Color32::BLACK);
            }
            let key = [egui::Key::F2, egui::Key::F3, egui::Key::F4, egui::Key::F5, egui::Key::F6, egui::Key::F7, egui::Key::F8][k];
            if resp.clicked() || ui.input(|i| i.key_pressed(key)) {
                match k {
                    0 => out.push(SwAction::Open),
                    1 => out.push(SwAction::Save(self.mix.write_swm())),
                    2 => self.dlg = Some(Dlg::Setup { port: self.port, dev: self.dev, track: self.track, monitor: self.play_monitor }),
                    3 => self.dlg = Some(Dlg::Preset { pair: 0, monitor: true }),
                    4 => out.push(SwAction::Send(self.mix.all_msgs(self.dev, false))),
                    5 => self.dlg = Some(Dlg::Insert { track: self.track, pos: [1, 1, 0], interval: 0, offset: false }),
                    _ => {
                        self.recording = !self.recording;
                        out.push(SwAction::Record(self.recording));
                    }
                }
            }
        }
        p.text(o + vec2(CLIENT[0] - 6.0, TOOLBAR_H / 2.0), egui::Align2::RIGHT_CENTER, format!("Port {}  Dev {}", self.port + 1, self.dev + 1), egui::FontId::proportional(11.0), Color32::BLACK);
    }

    fn dialogs(&mut self, ctx: &egui::Context, ports: &[String], out: &mut Vec<SwAction>) {
        let Some(mut d) = self.dlg.take() else { return };
        let (mut ok, mut cancel) = (false, false);
        let title = match d {
            Dlg::Setup { .. } => "Setup",
            Dlg::Insert { .. } => "Insert",
            Dlg::Preset { .. } => "Audio Preset",
            Dlg::Input(_) => "Input Category",
        };
        let ad = self.ad.clone();
        egui::Window::new(title).id(egui::Id::new("sw_dlg")).collapsible(false).resizable(false).show(ctx, |ui| {
            match &mut d {
                Dlg::Setup { port, dev, track, monitor } => {
                    egui::Grid::new("sws").num_columns(2).show(ui, |ui| {
                        ui.label("Port");
                        let name = ports.get(*port as usize).cloned().unwrap_or_else(|| format!("Port {}", *port + 1));
                        egui::ComboBox::from_id_source("sws_port").width(200.0).selected_text(name).show_ui(ui, |ui| {
                            for (k, n) in ports.iter().enumerate() {
                                ui.selectable_value(port, k as u8, n);
                            }
                        });
                        ui.end_row();
                        ui.label("Device Number");
                        let mut n = *dev as u32 + 1;
                        ui.add(egui::DragValue::new(&mut n).range(1..=16));
                        *dev = (n - 1) as u8;
                        ui.end_row();
                        ui.label("Track");
                        ui.add(egui::DragValue::new(track).range(1..=100));
                        ui.end_row();
                    });
                    ui.checkbox(monitor, "Play Monitor");
                }
                Dlg::Insert { track, pos, interval, offset } => {
                    egui::Grid::new("swi").num_columns(2).show(ui, |ui| {
                        ui.label("Track");
                        ui.add(egui::DragValue::new(track).range(1..=100));
                        ui.end_row();
                        ui.label("Meas / Beat / Clock");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut pos[0]).range(1..=9999));
                            ui.add(egui::DragValue::new(&mut pos[1]).range(1..=32));
                            ui.add(egui::DragValue::new(&mut pos[2]).range(0..=1919));
                        });
                        ui.end_row();
                        ui.label("Interval Time");
                        ui.add(egui::DragValue::new(interval).range(0..=480));
                        ui.end_row();
                    });
                    ui.checkbox(offset, "Offset (only what differs from the initial settings)");
                }
                Dlg::Preset { pair, monitor } => {
                    egui::ComboBox::from_id_source("swp_pair").selected_text(format!("Part{}/{}", *pair * 2 + 1, *pair * 2 + 2)).show_ui(ui, |ui| {
                        for k in 0..PARTS / 2 {
                            ui.selectable_value(pair, k, format!("Part{}/{}", k * 2 + 1, k * 2 + 2));
                        }
                    });
                    ui.horizontal_top(|ui| {
                        for part in [*pair * 2, *pair * 2 + 1] {
                            ui.vertical(|ui| {
                                let s = self.mix.parts[part];
                                ui.label(egui::RichText::new(format!("Part{}  ({})", part + 1, swmix::input_label(s.input))).strong());
                                let lists = &ad[if s.analog() { 0 } else { 1 }];
                                let cat = lists.categories.iter().find(|c| c.0 == s.lsb).or(lists.categories.first());
                                egui::ScrollArea::vertical().id_source(("swp_cat", part)).max_height(90.0).show(ui, |ui| {
                                    for c in &lists.categories {
                                        if ui.selectable_label(Some(c.0) == cat.map(|x| x.0), &c.1).clicked() {
                                            self.mix.parts[part].lsb = c.0;
                                            self.mix.parts[part].pc = 0;
                                        }
                                    }
                                });
                                ui.separator();
                                egui::ScrollArea::vertical().id_source(("swp_fx", part)).max_height(200.0).show(ui, |ui| {
                                    if let Some(c) = cat {
                                        for (k, name) in &c.2 {
                                            if ui.selectable_label(s.lsb == c.0 && s.pc == *k, name).clicked() {
                                                self.mix.parts[part].lsb = c.0;
                                                self.mix.parts[part].pc = *k;
                                                if *monitor {
                                                    out.push(SwAction::Send(vec![swmix::param_msg(self.dev, part, prm::BANK_LSB, c.0), swmix::param_msg(self.dev, part, prm::PROGRAM, *k)]));
                                                }
                                            }
                                        }
                                    }
                                });
                            });
                        }
                    });
                    ui.checkbox(monitor, "Click Monitor");
                }
                Dlg::Input(v) => {
                    let choices = swmix::input_choices();
                    egui::Grid::new("swin").num_columns(2).show(ui, |ui| {
                        for (k, cur) in v.iter_mut().enumerate() {
                            ui.label(format!("Part{}", k + 1));
                            let name = choices.iter().find(|c| c.0 == *cur).map_or("--".to_string(), |c| c.1.clone());
                            egui::ComboBox::from_id_source(("swin", k)).width(110.0).selected_text(name).show_ui(ui, |ui| {
                                for (val, n) in &choices {
                                    ui.selectable_value(cur, *val, n);
                                }
                            });
                            ui.end_row();
                        }
                    });
                    if ui.button("Standard").clicked() {
                        *v = std::array::from_fn(swmix::standard_input);
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.button("OK").clicked();
                cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        if cancel {
            return;
        }
        if !ok {
            self.dlg = Some(d);
            return;
        }
        match d {
            Dlg::Setup { port, dev, track, monitor } => {
                (self.port, self.dev, self.track, self.play_monitor) = (port, dev, track, monitor);
            }
            Dlg::Insert { track, pos, interval, offset } => {
                self.track = track;
                let msgs = self.mix.all_msgs(self.dev, offset);
                if !msgs.is_empty() {
                    out.push(SwAction::Insert { track, pos, interval, msgs });
                }
            }
            Dlg::Preset { .. } => {
                let m: Vec<Vec<u8>> = (0..PARTS)
                    .filter(|&p| self.mix.parts[p].lsb < 0x80 && self.mix.parts[p].pc < 0x80)
                    .flat_map(|p| [swmix::param_msg(self.dev, p, prm::BANK_LSB, self.mix.parts[p].lsb), swmix::param_msg(self.dev, p, prm::PROGRAM, self.mix.parts[p].pc)])
                    .collect();
                out.push(SwAction::Send(m));
            }
            Dlg::Input(v) => {
                let mut m = Vec::new();
                for (k, val) in v.into_iter().enumerate() {
                    if self.mix.parts[k].input != val {
                        self.mix.parts[k].input = val;
                        m.push(swmix::input_msg(self.dev, k, val));
                    }
                }
                out.push(SwAction::Send(m));
            }
        }
    }
}

