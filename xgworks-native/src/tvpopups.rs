//! Track View pop-up menus of XGworks (Track.hlp, menus 2010 / 2013 / 2014 /
//! 2017 / 2019): the track number's menu (Copy, Paste, Erase, Select All,
//! Select Voice, Properties → "Track Information", dialog 2302), the column
//! buttons' menus (S: All Off, M: All Off / All On, Trns/Vol: Default
//! Settings) and the master track's items in the ruler's menu (Open, Copy,
//! Paste, Initialize, Add Marker, the markers, Marker List).

use eframe::egui;
use xgworks_core::{EditTrack, Event};

use super::{App, ClipBlock};

/// The Track Information dialog (XGworks.exe dialog 2302).
#[derive(Clone)]
pub struct TrackInfo {
    ti: usize,
    name: String,
    ch: u8,
    port: u8,
    /// Transpose (None = Off) of a MIDI track, the volume of a WAVE track.
    trns: Option<i8>,
    vol: u8,
    solo: bool,
    mute: bool,
}

/// The Select Voice dialog: a voice for the track's channel, sent to the
/// device only (Track.hlp: not written into the song).
#[derive(Clone)]
pub struct VoicePick {
    ti: usize,
    cat: String,
    sel: Option<usize>,
}

impl App {
    /// Right click on a track number.
    pub(super) fn trk_popup(&mut self, ctx: &egui::Context) {
        let Some((pos, ti)) = self.trk_menu else { return };
        if ti >= self.edit.len() {
            self.trk_menu = None;
            return;
        }
        let mut close = false;
        let area = egui::Area::new(egui::Id::new("trk_popup")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(130.0);
                let item = |ui: &mut egui::Ui, on: bool, s: &str| ui.add_enabled(on, egui::Button::new(s).frame(false)).clicked();
                if item(ui, true, "Copy") {
                    self.materialize_blocks(ti);
                    let t = &self.edit[ti];
                    self.trk_clip = (0..t.blocks.len()).map(|bi| ClipBlock::take(t, bi, 0, ti).as_copy()).collect();
                    self.status = format!("Track {}: {} block(s) copied.", self.track_number(ti), self.trk_clip.len());
                    close = true;
                }
                if item(ui, !self.trk_clip.is_empty(), "Paste") {
                    // at the same locations as the copied blocks (Track.hlp)
                    self.tv_snapshot("Paste Track");
                    self.materialize_blocks(ti);
                    let clip = self.trk_clip.clone();
                    let mut sel = Vec::new();
                    for c in clip {
                        let bi = c.paste(&mut self.edit[ti], 0);
                        sel.push((ti, bi));
                    }
                    self.blk_sel = sel;
                    self.song_edited();
                    close = true;
                }
                if item(ui, true, "Erase") {
                    self.tv_snapshot("Erase Track");
                    let t = &mut self.edit[ti];
                    t.blocks.clear();
                    t.notes.clear();
                    t.others.retain(|e| matches!(e, Event::Meta { mtype: 0x03, .. }));
                    self.blk_sel.retain(|&(t, _)| t != ti);
                    self.song_edited();
                    self.status = format!("Track {} erased.", self.track_number(ti));
                    close = true;
                }
                if item(ui, true, "Select All") {
                    self.materialize_blocks(ti);
                    self.blk_sel = (0..self.edit[ti].blocks.len()).map(|bi| (ti, bi)).collect();
                    self.sel_track = ti;
                    close = true;
                }
                ui.separator();
                if item(ui, !self.xg.voices().is_empty(), "Select Voice") {
                    self.voice_pick = Some(VoicePick { ti, cat: String::new(), sel: None });
                    close = true;
                }
                ui.separator();
                if item(ui, true, "Properties") {
                    let t = &self.edit[ti];
                    let (mute, solo) = self.flags.get(ti).copied().unwrap_or_default();
                    self.trk_info = Some(TrackInfo { ti, name: t.name.clone(), ch: t.channel & 0x0F, port: t.port(), trns: t.transpose(), vol: t.wav_vol(), solo, mute });
                    close = true;
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.hovered() && !area.response.contains_pointer();
        if close || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.trk_menu = None;
        }
    }

    /// Right click on a column button of the header row.
    pub(super) fn hdr_popup(&mut self, ctx: &egui::Context) {
        let Some((pos, col)) = self.hdr_menu else { return };
        let mut close = false;
        let area = egui::Area::new(egui::Id::new("hdr_popup")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(120.0);
                let item = |ui: &mut egui::Ui, s: &str| ui.add(egui::Button::new(s).frame(false)).clicked();
                match col {
                    // S: menu 2014
                    5 => {
                        if item(ui, "All Off") {
                            self.flags.iter_mut().for_each(|f| f.1 = false);
                            close = true;
                        }
                    }
                    // M: menu 2019
                    6 => {
                        if item(ui, "All Off") {
                            self.flags.iter_mut().for_each(|f| f.0 = false);
                            close = true;
                        }
                        if item(ui, "All On") {
                            let vis = self.visible_tracks();
                            for ti in vis {
                                self.flags[ti].0 = true;
                            }
                            close = true;
                        }
                    }
                    // Trns/Vol: Default Settings — every transpose back to 0
                    // (the drum channel Off), WAVE volume 100
                    7 => {
                        if item(ui, "Default Settings") {
                            self.tv_snapshot("Trns/Vol Default Settings");
                            for t in self.edit.iter_mut().filter(|t| !t.conductor) {
                                if t.track_type() == 2 {
                                    t.set_wav_vol(100);
                                } else {
                                    t.set_transpose(if t.channel & 0x0F == 9 { None } else { Some(0) });
                                }
                            }
                            self.song_edited();
                            close = true;
                        }
                    }
                    _ => close = true,
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.hovered() && !area.response.contains_pointer();
        if close || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.hdr_menu = None;
        }
    }

    /// The master track's items (menu 2010), in the ruler's pop-up menu.
    pub(super) fn master_menu_items(&mut self, ui: &mut egui::Ui) {
        let has = self.master_track().is_some();
        if ui.add_enabled(has, egui::Button::new("Open")).on_hover_text("The Master Track window").clicked() {
            self.open_master();
            ui.close_menu();
        }
        ui.separator();
        if ui.add_enabled(has, egui::Button::new("Copy")).clicked() {
            if let Some(m) = self.master_track() {
                self.master_clip = Some(self.edit[m].others.clone());
                self.status = "Master track copied.".into();
            }
            ui.close_menu();
        }
        if ui.add_enabled(has && self.master_clip.is_some(), egui::Button::new("Paste")).on_hover_text("The copied master track data into this song's").clicked() {
            if let (Some(m), Some(c)) = (self.master_track(), self.master_clip.clone()) {
                self.tv_snapshot("Paste Master Track");
                let t: &mut EditTrack = &mut self.edit[m];
                for e in c {
                    if !t.others.contains(&e) {
                        t.others.push(e);
                    }
                }
                t.others.sort_by_key(|e| e.t());
                self.song_edited();
            }
            ui.close_menu();
        }
        if ui.add_enabled(has, egui::Button::new("Initialize")).on_hover_text("Delete the master track's data except the tempo and time signature at its start").clicked() {
            self.initialize_master();
            ui.close_menu();
        }
        ui.separator();
        if ui.add_enabled(has, egui::Button::new("Add Marker...")).clicked() {
            self.markers_win.get_or_insert_with(super::markerwin::MarkerState::new);
            ui.close_menu();
        }
        // the first nine markers: a click moves the song position there
        for (k, (t, name)) in self.markers().into_iter().take(9).enumerate() {
            if ui.button(format!("{} {}", k + 1, name)).clicked() {
                self.locate(t);
                ui.close_menu();
            }
        }
        if ui.add_enabled(has, egui::Button::new("Marker List...")).clicked() {
            self.markers_win.get_or_insert_with(super::markerwin::MarkerState::new);
            ui.close_menu();
        }
    }

    /// The Track Information and Select Voice dialogs.
    pub(super) fn trk_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut d) = self.trk_info.take() {
            let mut keep = true;
            let (mut apply, mut close) = (false, false);
            let wave = self.edit.get(d.ti).is_some_and(|t| t.track_type() == 2);
            let num = self.track_number(d.ti);
            let ports = self.out_names.clone();
            egui::Window::new("Track Information").collapsible(false).resizable(false).open(&mut keep).show(ctx, |ui| {
                egui::Grid::new("trk_info").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Track No.:");
                    ui.label(num.to_string());
                    ui.end_row();
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut d.name);
                    ui.end_row();
                    ui.label("Port:");
                    let dev = self.port_device(d.port);
                    egui::ComboBox::from_id_source("ti_port").selected_text(ports.get(dev).cloned().unwrap_or_else(|| format!("Port {}", d.port + 1))).show_ui(ui, |ui| {
                        for p in 0..ports.len().max(1) as u8 {
                            let name = ports.get(self.port_device(p)).cloned().unwrap_or_default();
                            ui.selectable_value(&mut d.port, p, format!("{} {}", p + 1, name));
                        }
                    });
                    ui.end_row();
                    ui.label("Channel:");
                    let mut ch = d.ch as u32 + 1;
                    ui.add(egui::DragValue::new(&mut ch).range(1..=16u32));
                    d.ch = (ch - 1) as u8;
                    ui.end_row();
                    if wave {
                        ui.label("Volume:");
                        ui.add(egui::DragValue::new(&mut d.vol).range(0..=127u8));
                    } else {
                        ui.label("Transpose:");
                        ui.horizontal(|ui| {
                            let mut off = d.trns.is_none();
                            if ui.checkbox(&mut off, "Off").changed() {
                                d.trns = if off { None } else { Some(0) };
                            }
                            if let Some(v) = &mut d.trns {
                                ui.add(egui::DragValue::new(v).range(-99..=99i8));
                            }
                        });
                    }
                    ui.end_row();
                    ui.label("Type:");
                    ui.label(if wave { "WAVE" } else { "MIDI" });
                    ui.end_row();
                    ui.label("Solo:");
                    ui.checkbox(&mut d.solo, "");
                    ui.end_row();
                    ui.label("Mute:");
                    ui.checkbox(&mut d.mute, "");
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("   OK   ").clicked() {
                        apply = true;
                        close = true;
                    }
                    if ui.button("Update").on_hover_text("Apply and keep the dialog open").clicked() {
                        apply = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
            if apply && d.ti < self.edit.len() {
                self.tv_snapshot("Track Properties");
                let t = &mut self.edit[d.ti];
                t.name = d.name.clone();
                t.channel = (t.channel & 0xF0) | d.ch;
                t.set_port(d.port);
                if wave {
                    t.set_wav_vol(d.vol);
                } else {
                    t.set_transpose(d.trns);
                }
                if let Some(f) = self.flags.get_mut(d.ti) {
                    *f = (d.mute, d.solo);
                }
                self.song_edited();
            }
            if keep && !close {
                self.trk_info = Some(d);
            }
        }
        if let Some(mut v) = self.voice_pick.take() {
            let mut keep = true;
            let mut send: Option<(u8, u8, u8)> = None;
            let voices = self.xg.voices().to_vec();
            let mut cats: Vec<String> = Vec::new();
            for x in &voices {
                if !cats.contains(&x.category) {
                    cats.push(x.category.clone());
                }
            }
            if v.cat.is_empty() {
                v.cat = cats.first().cloned().unwrap_or_default();
            }
            let title = format!("Select Voice — track {}", self.track_number(v.ti));
            egui::Window::new(title).id(egui::Id::new("trk_voice")).collapsible(false).resizable(false).open(&mut keep).show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    egui::ScrollArea::vertical().id_source("tv_cat").max_height(300.0).show(ui, |ui| {
                        ui.set_min_width(130.0);
                        for c in &cats {
                            if ui.selectable_label(&v.cat == c, c).clicked() {
                                v.cat = c.clone();
                                v.sel = None;
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_source("tv_vce").max_height(300.0).show(ui, |ui| {
                        ui.set_min_width(220.0);
                        for (k, x) in voices.iter().enumerate().filter(|(_, x)| x.category == v.cat) {
                            if ui.selectable_label(v.sel == Some(k), format!("{:3} {:3} {:3}  {}", x.msb, x.lsb, x.program + 1, x.name)).clicked() {
                                v.sel = Some(k);
                                send = Some((x.msb, x.lsb, x.program));
                            }
                        }
                    });
                });
                ui.label(egui::RichText::new("The voice goes to the sound module only; the song gets no program change (Track.hlp).").small());
            });
            if let (Some((msb, lsb, prg)), Some(t)) = (send, self.edit.get(v.ti)) {
                let ch = t.channel & 0x0F;
                let dev = self.port_device(t.port());
                if super::open_device(&self.midi, dev) {
                    for m in [vec![0xB0 | ch, 0, msb], vec![0xB0 | ch, 32, lsb], vec![0xC0 | ch, prg]] {
                        super::send_dev(&self.midi, dev, &m);
                    }
                }
                if let Some(x) = v.sel.and_then(|k| voices.get(k)) {
                    self.status = format!("Track {}: {} (sent, not written).", self.track_number(v.ti), x.name);
                }
            }
            if keep {
                self.voice_pick = Some(v);
            }
        }
    }
}
