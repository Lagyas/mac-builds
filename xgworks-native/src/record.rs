//! Recording (XGworks.hlp "リアルタイムレコーディング", Menu.hlp "Record /
//! Play settings"): with REC on, Play records the MIDI input into the
//! selected track on its channel; Stop writes it in — overdubbed, replacing
//! the recorded stretch, or only between the punch-in / punch-out positions,
//! into the track's blocks or a new block. Step mode: with REC on and the song
//! stopped, every chord played goes in at the song position, which then moves
//! on by the note palette's length. MIDI Thru sends the input to the track's
//! port / channel. Metronome (Ctrl+M in the original) clicks on channel 10 —
//! accent on the bar — during playback and / or recording; recording starts
//! after the count-in bars (the song playing through them when asked).

use super::App;
use crate::platform::Instant;
use crate::player::{open_device, send_dev};
use crate::midiio;
use eframe::egui;
use std::sync::{Arc, Mutex};
use xgworks_core::listev::TimeMap;
use xgworks_core::{EditNote, Event};

/// The record track (the Track View's Rec column; Track record, Alt+O, in
/// the Piano Roll / Staff / Drum windows - XGworks.exe 0x42b98a: the
/// edited track becomes the only one to record, again = none).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum RecSel {
    /// The selected track (no track chosen yet).
    #[default]
    Follow,
    Track(usize),
    /// No track records (MIDI Thru off).
    Off,
}

impl RecSel {
    /// The track recording goes into (`sel` = the selected track, `n` tracks).
    pub(super) fn target(self, sel: usize, n: usize) -> Option<usize> {
        let t = match self {
            RecSel::Follow => sel,
            RecSel::Track(t) => t,
            RecSel::Off => return None,
        };
        (t < n).then_some(t)
    }
    /// Track record on track `t`: it records, or (already the one) none does.
    pub(super) fn toggled(self, t: usize, sel: usize, n: usize) -> RecSel {
        if self.target(sel, n) == Some(t) { RecSel::Off } else { RecSel::Track(t) }
    }
    /// After the tracks were moved: old index -> new index.
    pub(super) fn remap(self, map: impl Fn(usize) -> usize) -> RecSel {
        match self {
            RecSel::Track(t) => RecSel::Track(map(t)),
            o => o,
        }
    }
}

/// Messages from the MIDI input with their arrival time.
pub type InBuf = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;
/// Where MIDI Thru goes: (device, channel), None = off.
pub type ThruTarget = Arc<Mutex<Option<(usize, u8)>>>;

#[derive(Clone, Copy)]
pub struct Metronome {
    pub on_play: bool,
    pub on_rec: bool,
    pub count_in: u32,
    pub accent_note: u8,
    pub beat_note: u8,
    pub vel: u8,
}

impl Default for Metronome {
    fn default() -> Self {
        // GM Hi / Low Wood Block on channel 10
        Metronome { on_play: false, on_rec: true, count_in: 1, accent_note: 76, beat_note: 77, vel: 100 }
    }
}

/// Overdub / Replace / Punch In/Out (registry "Real Rec Mode" 0 / 1 / 2).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RecMode {
    Overdub,
    Replace,
    Punch,
}

/// Setup ▸ Record / Play settings (dialog 544), kept like the original's
/// registry key `System`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RecSettings {
    /// Record Mode: Step (else Realtime).
    pub step: bool,
    /// "Create a new block" ("Real Rec Block Mode").
    pub new_block: bool,
    pub mode: RecMode,
    /// Punch-in / punch-out positions (ticks).
    pub punch_in: u32,
    pub punch_out: u32,
    /// "Playback during count-in" ("Count In Play").
    pub count_in_play: bool,
    /// Playback ▸ Scroll ("View Chase"): the views follow the song position.
    pub view_chase: bool,
    /// "Play note when changing voice" ("MIDI Chase"): moving the song
    /// position sends the program / controller / pitch bend state there.
    pub midi_chase: bool,
}

impl Default for RecSettings {
    fn default() -> Self {
        RecSettings {
            step: false,
            new_block: true,
            mode: RecMode::Overdub,
            punch_in: 0,
            punch_out: 0,
            count_in_play: false,
            view_chase: true,
            midi_chase: false,
        }
    }
}

/// Write a take into track `t` (on channel `ch`): `mode` Replace / Punch
/// first removes the notes and channel events of [from, to) — Punch keeps
/// only the input inside it. Returns (notes, events) written.
pub fn write_take(t: &mut xgworks_core::EditTrack, mut notes: Vec<EditNote>, mut others: Vec<Event>, mode: RecMode, from: u32, to: u32) -> (usize, usize) {
    if mode == RecMode::Punch {
        notes.retain(|n| n.tick >= from && n.tick < to);
        for n in &mut notes {
            n.dur = n.dur.min(to - n.tick).max(1);
        }
        others.retain(|e| e.t() >= from && e.t() < to);
    }
    if mode != RecMode::Overdub && to > from {
        t.notes.retain(|n| n.tick < from || n.tick >= to);
        t.others.retain(|e| !matches!(e, Event::Chan { .. }) || e.t() < from || e.t() >= to);
    }
    let (n, o) = (notes.len(), others.len());
    t.notes.extend(notes);
    t.notes.sort_by_key(|x| (x.tick, x.pitch));
    t.others.extend(others);
    t.others.sort_by_key(|e| e.t());
    (n, o)
}

/// "Create a new block": a block [s, e) for the take; the blocks it covers
/// are cut back around it (the original's blocks on a track do not overlap).
pub fn take_block(blocks: &mut Vec<xgworks_core::EditBlock>, name: &str, s: u32, e: u32) {
    let mut out = Vec::new();
    for b in blocks.drain(..) {
        if b.end <= s || b.start >= e {
            out.push(b);
            continue;
        }
        if b.start < s {
            out.push(xgworks_core::EditBlock { end: s, ..b.clone() });
        }
        if b.end > e {
            out.push(xgworks_core::EditBlock { start: e, raw: Vec::new(), ..b });
        }
    }
    out.push(xgworks_core::EditBlock { name: name.to_string(), start: s, end: e, raw: Vec::new(), uid: 0, link: None });
    out.sort_by_key(|b| b.start);
    *blocks = out;
}

/// The Record / Play settings dialog's values while it is open.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RecDlg {
    pub set: RecSettings,
    pub count_in: u32,
    pub punch_in: [u32; 3],
    pub punch_out: [u32; 3],
    pub loop_l: [u32; 3],
    pub loop_r: [u32; 3],
}

/// Measure : beat : clock spin boxes.
fn mbc_fields(ui: &mut egui::Ui, v: &mut [u32; 3], enabled: bool) {
    ui.add_enabled(enabled, egui::DragValue::new(&mut v[0]).range(1..=9999)).on_hover_text("Measure");
    ui.add_enabled(enabled, egui::DragValue::new(&mut v[1]).range(1..=16)).on_hover_text("Beat");
    ui.add_enabled(enabled, egui::DragValue::new(&mut v[2]).range(0..=1919)).on_hover_text("Clock");
}

/// Step recording: the keys held now and the chord gathered since the last
/// step (pitch, velocity).
#[derive(Default)]
pub struct StepRec {
    held: Vec<u8>,
    chord: Vec<(u8, u8)>,
}

impl StepRec {
    /// Feed input bytes; returns the chord when its last key is released.
    pub fn feed(&mut self, b: &[u8]) -> Option<Vec<(u8, u8)>> {
        match (b.first()? & 0xF0, b.len()) {
            (0x90, 3) if b[2] > 0 => {
                self.held.push(b[1]);
                if !self.chord.iter().any(|c| c.0 == b[1]) {
                    self.chord.push((b[1], b[2]));
                }
                None
            }
            (0x80, 3) | (0x90, 3) => {
                self.held.retain(|&p| p != b[1]);
                (self.held.is_empty() && !self.chord.is_empty()).then(|| std::mem::take(&mut self.chord))
            }
            _ => None,
        }
    }
}

/// Click messages `(ms, track = usize::MAX, bytes)` for every beat from
/// `from` to `to` (ticks), `offset` ms added; `count_in` bars of clicks
/// before `from` are placed in 0..offset.
pub fn clicks(tm: &TimeMap, from: u32, to: u32, offset: f64, count_in: u32, m: &Metronome) -> Vec<(f64, usize, Vec<u8>)> {
    let mut out = Vec::new();
    let base = tm.to_ms(from);
    let mut push = |ms: f64, accent: bool| {
        let n = if accent { m.accent_note } else { m.beat_note };
        let v = if accent { m.vel } else { (m.vel as u32 * 3 / 4) as u8 };
        out.push((ms, usize::MAX, vec![0x99, n, v.max(1)]));
        out.push((ms + 60.0, usize::MAX, vec![0x99, n, 0]));
    };
    if count_in > 0 && offset > 0.0 {
        let beats = tm.bar_len(from) / tm.beat_len(from).max(1);
        let total = beats * count_in;
        for k in 0..total {
            push(offset * k as f64 / total as f64, k % beats == 0);
        }
    }
    // first beat at / after `from`
    let (m0, b0, c0) = tm.to_mbc(from);
    let mut t = if c0 == 0 { from } else { tm.from_mbc(m0, b0 + 1, 0) };
    while t < to {
        let (_, b, _) = tm.to_mbc(t);
        push(offset + tm.to_ms(t) - base, b == 1);
        t += tm.beat_len(t).max(1);
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Turn timed input messages into notes and channel events at ticks.
/// `to_tick(ms since the take started)`; messages before 0 ms (count-in) are dropped.
pub fn take_to_events(msgs: &[(f64, Vec<u8>)], ch: u8, to_tick: impl Fn(f64) -> u32) -> (Vec<EditNote>, Vec<Event>) {
    let mut notes = Vec::new();
    let mut others = Vec::new();
    let mut open: Vec<(u8, u32, u8)> = Vec::new(); // (pitch, tick, vel)
    let mut last_tick = 0;
    for (ms, b) in msgs {
        if *ms < 0.0 || b.is_empty() {
            continue;
        }
        let t = to_tick(*ms);
        last_tick = last_tick.max(t);
        match (b[0] & 0xF0, b.len()) {
            (0x90, 3) if b[2] > 0 => open.push((b[1], t, b[2])),
            (0x80, 3) | (0x90, 3) => {
                if let Some(i) = open.iter().position(|o| o.0 == b[1]) {
                    let (p, st, v) = open.remove(i);
                    notes.push(EditNote { tick: st, dur: (t - st).max(1), pitch: p, vel: v });
                }
            }
            (0xA0..=0xE0, _) if b[0] < 0xF0 => {
                let mut d = b.clone();
                d[0] = (d[0] & 0xF0) | (ch & 0x0F);
                others.push(Event::Chan { t, data: d });
            }
            _ => {}
        }
    }
    for (p, st, v) in open {
        notes.push(EditNote { tick: st, dur: (last_tick.max(st + 1) - st).max(1), pitch: p, vel: v });
    }
    (notes, others)
}

impl App {
    /// One "key=value" of the settings for Record / Play settings (the
    /// original's registry names in `System`); true when it was one.
    pub(super) fn parse_rec_setting(&mut self, k: &str, v: &str) -> bool {
        let on = v != "0";
        let r = &mut self.rec_set;
        match k {
            "Real Rec Block Mode" => r.new_block = on,
            "Real Rec Mode" => r.mode = match v { "1" => RecMode::Replace, "2" => RecMode::Punch, _ => RecMode::Overdub },
            "Real Rec Punch In Time" => r.punch_in = v.parse().unwrap_or(0),
            "Real Rec Punch Out Time" => r.punch_out = v.parse().unwrap_or(0),
            "Count In Meas" => self.metro.count_in = v.parse::<u32>().unwrap_or(1).min(8),
            "Count In Play" => r.count_in_play = on,
            "View Chase" => r.view_chase = on,
            "MIDI Chase" => r.midi_chase = on,
            "Rec Mode" => r.step = v == "1",
            "Wave Stereo" => self.wave_stereo = on,
            "Wave Dir" => self.wave_dir = v.to_string(),
            _ => return false,
        }
        true
    }

    pub(super) fn rec_settings_text(&self) -> String {
        let r = &self.rec_set;
        let b = |x: bool| u8::from(x);
        let mode = match r.mode {
            RecMode::Overdub => 0,
            RecMode::Replace => 1,
            RecMode::Punch => 2,
        };
        format!(
            "Rec Mode={}\r\nReal Rec Block Mode={}\r\nReal Rec Mode={mode}\r\nReal Rec Punch In Time={}\r\nReal Rec Punch Out Time={}\r\n\
             Count In Meas={}\r\nCount In Play={}\r\nView Chase={}\r\nMIDI Chase={}\r\nWave Stereo={}\r\nWave Dir={}\r\n",
            b(r.step), b(r.new_block), r.punch_in, r.punch_out, self.metro.count_in, b(r.count_in_play), b(r.view_chase), b(r.midi_chase), b(self.wave_stereo), self.wave_dir
        )
    }

    /// Setup > Record / Play settings... (Ctrl+R): open the dialog.
    pub(super) fn open_rec_settings(&mut self) {
        let tm = self.time_map();
        let mbc = |t: u32| {
            let (m, b, c) = tm.to_mbc(t);
            [m, b, c]
        };
        self.rec_dlg_wave = (self.wave_stereo, self.wave_dir.clone());
        self.rec_dlg = Some(RecDlg {
            set: self.rec_set,
            count_in: self.metro.count_in,
            punch_in: mbc(self.rec_set.punch_in),
            punch_out: mbc(self.rec_set.punch_out),
            loop_l: mbc(self.loc_l),
            loop_r: mbc(self.loc_r),
        });
    }

    /// The Record / Play settings dialog (dialog 544, 366 x 227 dialog units):
    /// Record Mode, Count-in, Overdub / Replace, Playback, Play position.
    pub(super) fn rec_settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.rec_dlg else { return };
        let mut act = 0; // 1 OK, 2 Cancel
        let mut d_stereo = self.rec_dlg_wave.0;
        let mut d_dir = self.rec_dlg_wave.1.clone();
        let group = |ui: &mut egui::Ui, title: &str, body: &mut dyn FnMut(&mut egui::Ui)| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(250.0);
                ui.label(egui::RichText::new(title).strong());
                body(ui);
            });
        };
        let open = super::fixed_window(ctx, "rec_settings", "Record / Play settings", [560.0, 400.0], |ui| {
            crate::pluginwin::dialog(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        group(ui, "Record Mode", &mut |ui| {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut d.set.step, false, "Realtime");
                                ui.radio_value(&mut d.set.step, true, "Step");
                            });
                            ui.checkbox(&mut d.set.new_block, "Create a new block");
                        });
                        group(ui, "Count-in", &mut |ui| {
                            ui.horizontal(|ui| {
                                ui.label("No. of measures");
                                ui.add(egui::DragValue::new(&mut d.count_in).range(0..=8));
                            });
                            ui.checkbox(&mut d.set.count_in_play, "Playback during count-in");
                        });
                        group(ui, "Overdub / Replace", &mut |ui| {
                            ui.radio_value(&mut d.set.mode, RecMode::Overdub, "Overdubbing");
                            ui.radio_value(&mut d.set.mode, RecMode::Replace, "Replace");
                            ui.radio_value(&mut d.set.mode, RecMode::Punch, "Punch In / Out");
                            let p = d.set.mode == RecMode::Punch;
                            ui.horizontal(|ui| {
                                ui.label("Punch In ");
                                mbc_fields(ui, &mut d.punch_in, p);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Punch Out");
                                mbc_fields(ui, &mut d.punch_out, p);
                            });
                        });
                    });
                    ui.vertical(|ui| {
                        group(ui, "Playback", &mut |ui| {
                            ui.checkbox(&mut d.set.view_chase, "Scroll");
                            ui.horizontal(|ui| {
                                ui.label("Loop start");
                                mbc_fields(ui, &mut d.loop_l, true);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Loop end  ");
                                mbc_fields(ui, &mut d.loop_r, true);
                            });
                        });
                        group(ui, "Wave recording", &mut |ui| {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut d_stereo, false, "Mono");
                                ui.radio_value(&mut d_stereo, true, "Stereo");
                                ui.label("16 bit, the input's rate");
                            });
                            if cfg!(not(target_arch = "wasm32")) {
                                ui.label("Wave file folder (empty = the song's folder)");
                                ui.add(egui::TextEdit::singleline(&mut d_dir).desired_width(240.0));
                            }
                        });
                        group(ui, "Play position", &mut |ui| {
                            ui.checkbox(&mut d.set.midi_chase, "Play note when changing voice")
                                .on_hover_text("Moving the song position sends the program changes, controllers and pitch bend in force there");
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new("OK").min_size(egui::vec2(75.0, 23.0))).clicked() {
                                act = 1;
                            }
                            if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(75.0, 23.0))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                act = 2;
                            }
                        });
                    });
                });
            });
        });
        self.rec_dlg_wave = (d_stereo, d_dir.clone());
        match act {
            1 => {
                let tm = self.time_map();
                let tick = |v: [u32; 3]| tm.from_mbc(v[0].max(1), v[1].max(1), v[2]);
                let mut set = d.set;
                set.punch_in = tick(d.punch_in);
                set.punch_out = tick(d.punch_out);
                if set.mode == RecMode::Punch && set.punch_out <= set.punch_in {
                    self.status = "Punch Out must be after Punch In.".into();
                    self.rec_dlg = Some(d);
                    return;
                }
                self.rec_set = set;
                self.metro.count_in = d.count_in;
                self.wave_stereo = d_stereo;
                self.wave_dir = d_dir.trim().to_string();
                let (l, r) = (tick(d.loop_l), tick(d.loop_r));
                if r > l {
                    self.loc_l = l;
                    self.loc_r = r;
                }
                self.step = StepRec::default();
                self.rec_dlg = None;
                self.status = "Record / Play settings changed.".into();
            }
            2 => self.rec_dlg = None,
            _ => self.rec_dlg = open.then_some(d),
        }
    }

    /// Open / switch the MIDI input (None = off).
    pub(super) fn set_input(&mut self, dev: Option<usize>) {
        self.midi_in = None;
        self.in_dev = dev;
        self.in_cfg = dev.and_then(|d| self.in_names.get(d).cloned());
        let Some(d) = dev else { return };
        let (buf, thru, midi) = (self.in_buf.clone(), self.thru_target.clone(), self.midi.clone());
        self.midi_in = midiio::connect_input(d, move |msg| {
            if let Ok(mut b) = buf.lock() {
                if b.len() < 200_000 {
                    b.push((Instant::now(), msg.to_vec()));
                }
            }
            // MIDI Thru: channel messages to the record track's port / channel
            if let Some((dev, ch)) = *thru.lock().unwrap() {
                if !msg.is_empty() && msg[0] >= 0x80 && msg[0] < 0xF0 {
                    let mut m = msg.to_vec();
                    m[0] = (m[0] & 0xF0) | ch;
                    if open_device(&midi, dev) {
                        send_dev(&midi, dev, &m);
                    }
                }
            }
        });
        if self.midi_in.is_none() {
            self.status = "Could not open the MIDI input.".into();
        }
    }

    /// The track recording and MIDI Thru go to (None: Track record off).
    pub(super) fn rec_target(&self) -> Option<usize> {
        self.rec_sel.target(self.sel_track, self.edit.len())
    }

    /// Track record (Alt+O, XGworks' command 46031): track `ti` becomes the
    /// record track, or - it was - no track records.
    pub(super) fn toggle_rec_track(&mut self, ti: usize) {
        if ti >= self.edit.len() || self.recording {
            return;
        }
        self.rec_sel = self.rec_sel.toggled(ti, self.sel_track, self.edit.len());
        let name = self.edit[ti].name.clone();
        self.status = match self.rec_sel {
            RecSel::Track(_) => format!("Track {} \"{}\": record track (MIDI Thru to its channel).", ti + 1, name),
            _ => "Track record off: no track records.".into(),
        };
    }

    /// Keep MIDI Thru pointed at the record track; drop input while idle.
    pub(super) fn record_tick(&mut self) {
        let target = self.rec_target().filter(|_| self.thru).map(|ti| {
            let t = &self.edit[ti];
            (self.port_device(t.port()), t.channel & 0x0F)
        });
        *self.thru_target.lock().unwrap() = target;
        if self.recording && self.wave_rec.is_some() {
            self.wave_rec_tick();
        }
        if self.rec_armed && self.rec_set.step && !self.playing {
            self.step_record();
        } else if !self.recording {
            self.in_buf.lock().unwrap().clear();
        }
    }

    /// Step recording: each chord played goes in at the song position on the
    /// selected track, as long as the note palette's length (the last Piano
    /// Roll's; a quarter note without one); then the position moves on.
    fn step_record(&mut self) {
        let msgs = std::mem::take(&mut *self.in_buf.lock().unwrap());
        let Some(ti) = self.rec_target() else { return };
        let len = self.open_rolls.iter().rev().map(|(_, st)| st.pencil_len(self.ppqn as u32)).next().unwrap_or(self.ppqn as u32).max(1);
        for (_, b) in msgs {
            let Some(chord) = self.step.feed(&b) else { continue };
            self.tv_snapshot("Step Record");
            let at = self.song_pos;
            let tr = &mut self.edit[ti];
            for (pitch, vel) in &chord {
                tr.notes.push(EditNote { tick: at, dur: len, pitch: *pitch, vel: *vel });
            }
            tr.notes.sort_by_key(|x| (x.tick, x.pitch));
            self.extend_blocks(ti);
            self.song_edited();
            self.song_pos = at + len;
            self.status = format!("Step: {} note(s) at {}, next {}.", chord.len(), self.loc_label(at), self.loc_label(self.song_pos));
        }
    }

    /// Stop of a take: write the recorded input into the record track.
    pub(super) fn finish_take(&mut self) {
        if !self.recording {
            return;
        }
        self.recording = false;
        if self.vtsr_run {
            self.vtsr_finish();
            return;
        }
        let (Some(st), Some(tm)) = (self.take_start, self.play_tm.clone()) else { return };
        let ti = self.rec_track;
        if let Some(r) = self.wave_rec.take() {
            let end_ms = st.elapsed().as_secs_f64() * 1000.0 - self.count_in_ms;
            self.finish_wave_take(r, end_ms, &tm);
            return;
        }
        let msgs: Vec<(f64, Vec<u8>)> = std::mem::take(&mut *self.in_buf.lock().unwrap())
            .into_iter()
            .map(|(at, b)| ((at.duration_since(st).as_secs_f64() * 1000.0) - self.count_in_ms, b))
            .collect();
        if ti >= self.edit.len() {
            return;
        }
        let ch = self.edit[ti].channel & 0x0F;
        let from_ms = tm.to_ms(self.play_from);
        let end_ms = st.elapsed().as_secs_f64() * 1000.0 - self.count_in_ms;
        let end_tick = tm.from_ms(from_ms + end_ms.max(0.0)).max(self.play_from);
        let (notes, others) = take_to_events(&msgs, ch, |ms| tm.from_ms(from_ms + ms));
        let set = self.rec_set;
        let (from, to) = match set.mode {
            RecMode::Punch => (set.punch_in, set.punch_out),
            _ => (self.play_from, end_tick),
        };
        if set.mode == RecMode::Punch && to <= from {
            self.status = "Punch Out must be after Punch In (Setup ▸ Record / Play settings).".into();
            return;
        }
        let empty = |n: &[EditNote], o: &[Event]| match set.mode {
            RecMode::Punch => !n.iter().any(|x| x.tick >= from && x.tick < to) && !o.iter().any(|e| e.t() >= from && e.t() < to),
            _ => n.is_empty() && o.is_empty(),
        };
        if empty(&notes, &others) {
            self.status = "Nothing was recorded.".into();
            return;
        }
        self.tv_snapshot("Record");
        let bar = tm.bar_len(from).max(1);
        let last = notes.iter().map(|n| n.tick + n.dur).chain(others.iter().map(|e| e.t() + 1)).max().unwrap_or(from).min(if set.mode == RecMode::Punch { to } else { u32::MAX });
        let (n, o) = write_take(&mut self.edit[ti], notes, others, set.mode, from, to);
        if set.new_block {
            self.materialize_blocks(ti);
            let (s, e) = (from / bar * bar, last.max(from + 1).div_ceil(bar) * bar);
            let name = self.edit[ti].name.clone();
            take_block(&mut self.edit[ti].blocks, &name, s, e);
            self.blocks_changed(ti);
        }
        self.extend_blocks(ti);
        self.song_edited();
        let how = match set.mode {
            RecMode::Overdub => "",
            RecMode::Replace => " (replaced)",
            RecMode::Punch => " (punch in / out)",
        };
        self.status = format!("Recorded {n} notes and {o} other events into track {}{how}.", self.track_number(ti));
    }

    pub(super) fn track_number(&self, ti: usize) -> usize {
        self.visible_tracks().iter().position(|&v| v == ti).map_or(ti + 1, |k| k + 1)
    }

    /// Open the input saved in the settings, when it is present.
    pub(super) fn open_saved_input(&mut self) {
        let Some(name) = self.in_cfg.clone() else { return };
        if let Some(i) = self.in_names.iter().position(|n| *n == name) {
            self.set_input(Some(i));
        }
    }

    /// Setup > MIDI Devices… (XGworks' "MIDI Device" setup): the output of
    /// every port, the MIDI input and Thru in one window. Port 1 is the
    /// toolbar's MIDI Out; a port without its own device plays on port 1.
    pub(super) fn midi_setup_window(&mut self, ctx: &egui::Context) {
        if !self.show_midi_setup {
            return;
        }
        let mut refresh = false;
        let mut input: Option<Option<usize>> = None;
        let open = super::sub_window(ctx, "midi_setup", "MIDI Devices", [520.0, 560.0], |ui| {
            ui.horizontal(|ui| {
                ui.strong("MIDI Out");
                if ui.button("⟳ Refresh").on_hover_text("Look for MIDI devices again").clicked() {
                    refresh = true;
                }
            });
            if self.out_names.is_empty() {
                ui.label(egui::RichText::new(if cfg!(target_arch = "wasm32") { "No MIDI output - allow MIDI access in the browser." } else { "No MIDI output found." }).weak());
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("midi_ports").num_columns(2).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
                    let names = self.out_names.clone();
                    ui.label("Port 1");
                    egui::ComboBox::from_id_source("mds_p0")
                        .width(320.0)
                        .selected_text(names.get(self.sel_out).cloned().unwrap_or_else(|| "— none —".into()))
                        .show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(&mut self.sel_out, i, n);
                            }
                        });
                    ui.end_row();
                    for p in 1..self.port_map.len() {
                        ui.label(format!("Port {}", p + 1));
                        let cur = self.port_map[p].filter(|&d| d < names.len());
                        let text = cur.map_or_else(|| "(as port 1)".to_string(), |d| names[d].clone());
                        egui::ComboBox::from_id_source(("mds_p", p)).width(320.0).selected_text(text).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.port_map[p], None, "(as port 1)");
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(&mut self.port_map[p], Some(i), n);
                            }
                        });
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.strong("MIDI In (recording, Thru)");
            ui.horizontal(|ui| {
                let text = self.in_dev.and_then(|i| self.in_names.get(i).cloned()).unwrap_or_else(|| "Off".into());
                egui::ComboBox::from_id_source("mds_in").width(320.0).selected_text(text).show_ui(ui, |ui| {
                    if ui.selectable_label(self.in_dev.is_none(), "Off").clicked() {
                        input = Some(None);
                    }
                    for (i, n) in self.in_names.iter().enumerate() {
                        if ui.selectable_label(self.in_dev == Some(i), n).clicked() {
                            input = Some(Some(i));
                        }
                    }
                });
            });
            if self.in_names.is_empty() {
                ui.label(egui::RichText::new(if cfg!(target_arch = "wasm32") { "(no MIDI input - allow MIDI access in the browser)" } else { "(no MIDI input found)" }).small());
            }
            ui.checkbox(&mut self.thru, "MIDI Thru to the selected track");
            ui.separator();
            ui.label(egui::RichText::new("A song's track plays on its port (Track View, Port column); the Mixer has its own port. The choices are saved and found again by the device's name.").small());
        });
        if let Some(i) = input {
            self.set_input(i);
        }
        if refresh {
            self.refresh_outputs();
            self.open_saved_input();
        }
        self.show_midi_setup = open;
    }

    /// Setup menu: MIDI input, Thru, metronome.
    pub(super) fn setup_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Setup", |ui| {
            if ui.button("MIDI Devices…").clicked() {
                self.show_midi_setup = true;
                ui.close_menu();
            }
            if ui.button("Record / Play settings…   Ctrl+R").clicked() {
                self.open_rec_settings();
                ui.close_menu();
            }
            if ui.button("Block Color Setup…").clicked() {
                self.block_color_dlg = Some(self.block_colors);
                ui.close_menu();
            }
            if ui.button("Style Block Color Setup…").clicked() {
                self.style_color_dlg = Some(self.style_colors);
                ui.close_menu();
            }
            ui.separator();
            self.zoom_menu(ui);
            ui.separator();
            ui.label(egui::RichText::new("MIDI input (recording)").strong());
            let names = midiio::input_names();
            let cur = self.in_dev;
            if ui.radio(cur.is_none(), "Off").clicked() {
                self.set_input(None);
            }
            for (i, n) in names.iter().enumerate() {
                if ui.radio(cur == Some(i), n).clicked() {
                    self.set_input(Some(i));
                }
            }
            if names.is_empty() {
                ui.label(egui::RichText::new(if cfg!(target_arch = "wasm32") { "(no MIDI input - allow MIDI access in the browser)" } else { "(no MIDI input found)" }).small());
            }
            ui.checkbox(&mut self.thru, "MIDI Thru to the selected track");
            ui.separator();
            ui.label(egui::RichText::new("Metronome").strong());
            ui.checkbox(&mut self.metro.on_play, "Click while playing");
            ui.checkbox(&mut self.metro.on_rec, "Click while recording");
            ui.horizontal(|ui| {
                ui.label("Count-in");
                ui.add(egui::Slider::new(&mut self.metro.count_in, 0..=8).suffix(" bars"));
            });
            ui.horizontal(|ui| {
                ui.label("Notes (ch 10)");
                ui.add(egui::DragValue::new(&mut self.metro.accent_note).range(0..=127)).on_hover_text("Bar (accent)");
                ui.add(egui::DragValue::new(&mut self.metro.beat_note).range(0..=127)).on_hover_text("Beat");
                ui.label("Vel");
                ui.add(egui::DragValue::new(&mut self.metro.vel).range(1..=127));
            });
            ui.separator();
            ui.label(egui::RichText::new("Send to the MIDI output").strong());
            let sends: [(&str, Vec<Vec<u8>>); 3] = [
                ("XG System On", vec![vec![0xF0, 0x43, 0x10, 0x4C, 0x00, 0x00, 0x7E, 0x00, 0xF7]]),
                ("GM System On", vec![vec![0xF0, 0x7E, 0x7F, 0x09, 0x01, 0xF7]]),
                ("Panic (all notes off)", (0..16u8).flat_map(|c| [vec![0xB0 | c, 120, 0], vec![0xB0 | c, 123, 0], vec![0xB0 | c, 121, 0]]).collect()),
            ];
            for (label, msgs) in sends {
                if ui.button(label).clicked() {
                    let dev = self.sel_out;
                    if open_device(&self.midi, dev) {
                        for m in &msgs {
                            send_dev(&self.midi, dev, m);
                        }
                        self.status = format!("{label} sent.");
                    }
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Preferences…").clicked() {
                self.show_prefs = true;
                ui.close_menu();
            }
        });
    }

    /// Transport: REC toggle (numpad + like the original) and the metronome.
    #[allow(dead_code)]
    pub(super) fn record_buttons(&mut self, ui: &mut egui::Ui) {
        let rec = egui::Button::new(egui::RichText::new("REC").color(if self.rec_armed { egui::Color32::WHITE } else { egui::Color32::from_rgb(200, 30, 30) }))
            .fill(if self.rec_armed { egui::Color32::from_rgb(200, 30, 30) } else { ui.visuals().widgets.inactive.weak_bg_fill });
        let tip = match (self.in_dev.is_some(), self.rec_set.step) {
            (false, _) => "Choose the MIDI input in Setup first (numpad +)",
            _ if self.rec_target().and_then(|t| self.edit.get(t)).is_some_and(|t| t.track_type() == 2) => "Record the audio input into the record WAVE track on Play (numpad +)",
            (true, false) => "Record the MIDI input into the record track (Rec column) on Play (numpad +)",
            (true, true) => "Step recording: chords played go in at the song position (numpad +)",
        };
        if ui.add_enabled(!self.edit.is_empty() && !self.recording, rec).on_hover_text(tip).clicked() {
            self.rec_armed = !self.rec_armed;
            if self.rec_armed && self.in_dev.is_none() && !self.rec_target().and_then(|t| self.edit.get(t)).is_some_and(|t| t.track_type() == 2) {
                self.status = "Choose a MIDI input in Setup ▸ MIDI input.".into();
            }
        }
        let mut on = self.metro.on_play;
        if ui.toggle_value(&mut on, "♩").on_hover_text("Metronome while playing (Setup ▸ Metronome)").changed() {
            self.metro.on_play = on;
        }
    }

    /// The play plan additions: clicks and the count-in shift.
    /// Realtime recording starts with this Play.
    fn rec_take(&self) -> bool {
        self.rec_armed && !self.monitoring && !self.rec_set.step
    }

    /// Where the song starts sounding: the song position, or — recording with
    /// "Playback during count-in" — the count-in bars before it.
    pub(super) fn sound_from(&self, tm: &TimeMap, from: u32) -> u32 {
        let n = self.metro.count_in;
        if !(self.rec_take() && self.rec_set.count_in_play && n > 0) {
            return from;
        }
        let (m, b, c) = tm.to_mbc(from);
        if m > n {
            tm.from_mbc(m - n, b, c)
        } else {
            0
        }
    }

    /// The play plan (song from `pre`, see `sound_from`) with the clicks and
    /// the count-in: recording starts after `count_in` bars, with or
    /// without clicks.
    pub(super) fn add_clicks(&mut self, msgs: Vec<(f64, usize, Vec<u8>)>, tm: &TimeMap, from: u32, pre: u32) -> Vec<(f64, usize, Vec<u8>)> {
        let rec = self.rec_take() || (self.vtsr_run && !self.monitoring);
        // Voice To Score R: the metronome is always on
        let click = !self.monitoring && (self.vtsr_run || if rec { self.metro.on_rec } else { self.metro.on_play });
        let count_in = if rec { self.metro.count_in } else { 0 };
        self.count_in_ms = if count_in > 0 {
            let bar = tm.bar_len(from) * count_in;
            tm.to_ms(from + bar) - tm.to_ms(from)
        } else {
            0.0
        };
        // the song from `pre` sounds during the count-in's last part
        let shift = (self.count_in_ms - (tm.to_ms(from) - tm.to_ms(pre))).max(0.0);
        let mut out: Vec<(f64, usize, Vec<u8>)> = msgs.into_iter().map(|(t, k, b)| (t + shift, k, b)).collect();
        if click || count_in > 0 {
            let end = if rec { self.total_ticks + tm.bar_len(self.total_ticks) * 64 } else { self.total_ticks };
            let mut c = clicks(tm, from, end, self.count_in_ms, count_in, &self.metro);
            if !click {
                c.clear(); // a silent count-in
            }
            out.extend(c);
            out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        if rec && self.vtsr_run {
            self.recording = self.vtsr_start_input();
            if self.recording {
                self.take_start = Some(Instant::now());
                self.status = format!("Voice To Score R: sing! (track {})", self.track_number(self.rec_track));
            }
            return out;
        }
        if rec {
            let Some(ti) = self.rec_target() else {
                self.status = "No record track: Track record (Alt+O) in an editor, or click a track's Rec cell.".into();
                return out;
            };
            self.recording = true;
            self.rec_track = ti;
            if self.edit.get(ti).is_some_and(|t| t.track_type() == 2) && !self.start_wave_take() {
                self.recording = false;
                return out;
            }
            self.in_buf.lock().unwrap().clear();
            self.take_start = Some(Instant::now());
            self.status = format!("Recording into track {}…", self.track_number(ti));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_record_toggles() {
        // the selected track until one is chosen; Alt+O on it = none; on another = that one
        let r = RecSel::Follow;
        assert_eq!(r.target(2, 5), Some(2));
        let r = r.toggled(2, 2, 5);
        assert_eq!((r, r.target(2, 5)), (RecSel::Off, None));
        let r = r.toggled(4, 2, 5);
        assert_eq!(r.target(0, 5), Some(4));
        assert_eq!(r.toggled(1, 0, 5).target(0, 5), Some(1));
        assert_eq!(RecSel::Track(9).target(0, 5), None);
        assert_eq!(RecSel::Track(1).remap(|i| i + 2), RecSel::Track(3));
    }
    use xgworks_core::{EditBlock, EditTrack};

    fn n(tick: u32, pitch: u8) -> EditNote {
        EditNote { tick, dur: 100, pitch, vel: 90 }
    }

    fn cc(t: u32) -> Event {
        Event::Chan { t, data: vec![0xB0, 7, 100] }
    }

    fn track() -> EditTrack {
        EditTrack {
            notes: vec![n(0, 60), n(500, 62), n(1000, 64)],
            others: vec![cc(500), Event::Meta { t: 500, mtype: 0x06, data: b"m".to_vec() }],
            ..Default::default()
        }
    }

    #[test]
    fn overdub_replace_punch() {
        let mut t = track();
        write_take(&mut t, vec![n(500, 70)], vec![], RecMode::Overdub, 400, 900);
        assert_eq!(t.notes.len(), 4);
        // replace: the recorded stretch's notes and channel events go, meta stays
        let mut t = track();
        write_take(&mut t, vec![n(500, 70)], vec![cc(600)], RecMode::Replace, 400, 900);
        let p: Vec<u8> = t.notes.iter().map(|x| x.pitch).collect();
        assert_eq!(p, vec![60, 70, 64]);
        assert!(t.others.iter().any(|e| matches!(e, Event::Meta { .. })));
        assert_eq!(t.others.iter().filter(|e| matches!(e, Event::Chan { .. })).count(), 1);
        // punch: only the input between punch in and out, cut at punch out
        let mut t = track();
        let (k, _) = write_take(&mut t, vec![n(100, 71), n(450, 72), n(850, 73)], vec![], RecMode::Punch, 400, 900);
        assert_eq!(k, 2);
        let p: Vec<(u8, u32)> = t.notes.iter().map(|x| (x.pitch, x.dur)).collect();
        assert_eq!(p, vec![(60, 100), (72, 100), (73, 50), (64, 100)]);
    }

    #[test]
    fn new_block_cuts_the_blocks_around_it() {
        let b = |s, e| EditBlock { name: "A".into(), start: s, end: e, raw: Vec::new(), uid: 0, link: None };
        let mut bl = vec![b(0, 3840), b(3840, 7680)];
        take_block(&mut bl, "Rec", 1920, 5760);
        let r: Vec<(&str, u32, u32)> = bl.iter().map(|x| (x.name.as_str(), x.start, x.end)).collect();
        assert_eq!(r, vec![("A", 0, 1920), ("Rec", 1920, 5760), ("A", 5760, 7680)]);
    }

    #[test]
    fn step_chords() {
        let mut s = StepRec::default();
        assert_eq!(s.feed(&[0x90, 60, 100]), None);
        assert_eq!(s.feed(&[0x90, 64, 90]), None);
        assert_eq!(s.feed(&[0x80, 60, 0]), None);
        assert_eq!(s.feed(&[0x90, 64, 0]), Some(vec![(60, 100), (64, 90)]));
        assert_eq!(s.feed(&[0xB0, 64, 127]), None);
        assert_eq!(s.feed(&[0x90, 67, 80]), None);
        assert_eq!(s.feed(&[0x80, 67, 0]), Some(vec![(67, 80)]));
    }

    #[test]
    fn settings_round_trip_and_count_in() {
        let mut app = App::new();
        app.rec_set = RecSettings { step: true, new_block: false, mode: RecMode::Punch, punch_in: 1920, punch_out: 3840, count_in_play: true, view_chase: false, midi_chase: true };
        app.metro.count_in = 2;
        let text = app.rec_settings_text();
        assert!(text.lines().any(|l| l == "Real Rec Mode=2"));
        let want = app.rec_set;
        app.rec_set = RecSettings::default();
        app.metro.count_in = 0;
        for line in text.lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(app.parse_rec_setting(k, v));
        }
        assert_eq!(app.rec_set, want);
        assert_eq!(app.metro.count_in, 2);
        // recording from bar 5 with "playback during count-in": the song sounds from bar 3,
        // so it lines up with the end of the 2 count-in bars
        let mid = std::fs::read("../xgworks-core/tests/fixtures/dream.mid").unwrap();
        app.load(&mid, "dream.mid");
        app.rec_set.step = false;
        app.rec_armed = true;
        let tm = app.time_map();
        let from = tm.from_mbc(5, 1, 0);
        let pre = app.sound_from(&tm, from);
        assert_eq!(tm.to_mbc(pre), (3, 1, 0));
        let msgs = vec![(0.0, 0usize, vec![0xC0, 1])];
        let out = app.add_clicks(msgs, &tm, from, pre);
        app.recording = false;
        let song: Vec<f64> = out.iter().filter(|m| m.1 == 0).map(|m| m.0).collect();
        assert_eq!(song, vec![0.0]); // whole count-in = the 2 bars before
        assert!((app.count_in_ms - (tm.to_ms(from) - tm.to_ms(pre))).abs() < 1e-6);
        // without it the song waits for the count-in
        app.rec_set.count_in_play = false;
        let out = app.add_clicks(vec![(0.0, 0usize, vec![0xC0, 1])], &tm, from, from);
        app.recording = false;
        assert!(out.iter().any(|m| m.1 == 0 && (m.0 - app.count_in_ms).abs() < 1e-6));
    }

    #[test]
    fn take_becomes_notes_and_events() {
        let msgs = vec![
            (-10.0, vec![0x90, 1, 1]),
            (0.0, vec![0x90, 60, 100]),
            (100.0, vec![0xB3, 64, 127]),
            (500.0, vec![0x80, 60, 0]),
            (600.0, vec![0x90, 62, 90]),
        ];
        let (n, o) = take_to_events(&msgs, 2, |ms| (ms * 0.96) as u32);
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].tick, n[0].dur, n[0].pitch), (0, 480, 60));
        assert_eq!(o.len(), 1);
        assert!(matches!(&o[0], Event::Chan { data, .. } if data[0] == 0xB2));
    }

    #[test]
    fn clicks_accent_bars() {
        let tm = TimeMap::new(&[], 480);
        let c = clicks(&tm, 0, 1920 * 2, 0.0, 0, &Metronome::default());
        let ons: Vec<&Vec<u8>> = c.iter().filter(|x| x.2[2] > 0).map(|x| &x.2).collect();
        assert_eq!(ons.len(), 8);
        assert_eq!(ons[0][1], 76);
        assert_eq!(ons[1][1], 77);
        assert_eq!(ons[4][1], 76);
    }
}

/// Needs a loopback MIDI port (loopMIDI): `cargo test -- --ignored loopback`.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod loopback {
    use crate::midiio;
    use std::sync::{Arc, Mutex};

    #[test]
    #[ignore]
    fn loopback_input_receives_output() {
        let ins = midiio::input_names();
        let outs = midiio::output_names();
        let Some(i) = ins.iter().position(|n| n.to_lowercase().contains("loopmidi")) else { panic!("no loopMIDI input in {ins:?}") };
        let o = outs.iter().position(|n| n == &ins[i]).or_else(|| outs.iter().position(|n| n.to_lowercase().contains("loopmidi"))).unwrap();
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        let _inp = midiio::connect_input(i, move |m| g.lock().unwrap().push(m.to_vec())).expect("input");
        let mut out = midiio::connect(o).expect("output");
        out.send(&[0x90, 60, 100]);
        out.send(&[0x80, 60, 0]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let v = got.lock().unwrap().clone();
        assert!(v.contains(&vec![0x90, 60, 100]), "{v:?}");
    }
}
