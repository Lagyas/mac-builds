//! Plug-in ▸ Voice To Score R (XGworks' VtsR.dll, VtsR.hlp): the voice sung
//! into the microphone becomes MIDI notes while it is recorded — with the
//! metronome, from a chosen bar, into a block of the output track (shown in
//! the Staff window). The plug-in's own panel (VtsR.dll bitmap 26090 and its
//! button bitmaps, read at run time): the record / play section (Start,
//! "listen to the MIDI result", "check the input"), the fix section (velocity
//! fixed / detected, scale all / prefer the key / only the key, quantize
//! none / 8th / triplets / 16th, "Melody fix" = the last take again with the
//! new settings), the output section (track, bar, block name) and the tools:
//! Level check, Pitch check (the voice's range), Noise check, Tempo check
//! (tap the beat) and the Settings (recording time, octave shift, the voice
//! to listen with, mute the other tracks). Repeating a take replaces its
//! block. The conversion is `xgworks_core::vts` (not VtsR.dll's).

use super::{fixed_window, App};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::sync::Arc;
use crate::platform::Instant;
use xgworks_core::listev::note_name;
use xgworks_core::vts::{self, Grid, PitchTracker, Placement, Scale, SegOpts, Sung};
use xgworks_core::wave::{self, Pcm, WaveEvent};
use xgworks_core::{EditBlock, EditTrack, Event};

/// The voices to listen with (VtsR strings 26033..26040; the 4th one's
/// name is lost in VtsR.dll, a flute stands in for it).
pub const LISTEN: [(&str, Option<u8>); 8] =
    [("Piano", Some(0)), ("Organ", Some(16)), ("Guitar", Some(24)), ("Flute", Some(73)), ("Strings", Some(48)), ("Brass", Some(61)), ("Lead", Some(80)), ("Don't change", None)];

/// VtsR.ini [SETUP] as the plug-in keeps it.
#[derive(Clone, Debug)]
pub struct VtsrSettings {
    /// Recording time, 10..60 s.
    pub rec_secs: u32,
    /// -2..+2 octaves.
    pub octave: i8,
    /// Index into LISTEN.
    pub listen: usize,
    /// Mute all tracks except the recording track.
    pub mute_others: bool,
    /// The voice's range (Pitch check), 22..108.
    pub lo: u8,
    pub hi: u8,
    /// The room's noise (Noise check), 1..32767.
    pub noise: u32,
    /// Show the tips when the window opens.
    pub tips: bool,
    pub vel_detect: bool,
    /// 0 all notes, 1 prefer the key's scale, 2 only the key's scale.
    pub scale: usize,
    /// 0 no quantize, 1 8th, 2 triplets, 3 16th.
    pub quant: usize,
}

impl Default for VtsrSettings {
    fn default() -> Self {
        VtsrSettings { rec_secs: 10, octave: 0, listen: 7, mute_others: true, lo: 22, hi: 108, noise: 200, tips: true, vel_detect: true, scale: 1, quant: 1 }
    }
}

impl VtsrSettings {
    fn placement(&self) -> Placement {
        Placement {
            grid: match self.quant {
                1 => Grid::Quarter(2),
                2 => Grid::Quarter(3),
                3 => Grid::Quarter(4),
                _ => Grid::Free,
            },
            scale: [Scale::All, Scale::Prefer, Scale::Only][self.scale.min(2)],
            lo: self.lo,
            hi: self.hi,
            delay: 0,
            fixed_vel: if self.vel_detect { None } else { Some(127) },
            octave: self.octave,
        }
    }

    fn seg(&self) -> SegOpts {
        SegOpts { sensitivity: 50, qualification: 60, noise: self.noise }
    }
}

enum Dlg {
    Level,
    /// lo, hi being set, the pitch tracker on the input.
    Pitch(u8, u8, PitchTracker, usize),
    /// The noise value; measuring since.
    Noise(u32, Option<Instant>),
    /// Taps (ms), the tempo found.
    Tempo(Vec<f64>, Option<u32>),
    Setup(VtsrSettings),
}

pub struct VtsrState {
    tex: Option<HashMap<String, egui::TextureHandle>>,
    tried: bool,
    out_no: usize,
    bar: u32,
    block_name: String,
    /// The last take: its notes (ms from `from`), the bar's tick, the input.
    sung: Vec<Sung>,
    from: u32,
    input: Option<Arc<Pcm>>,
    /// The block the last take made: (track, start, end).
    made: Option<(usize, u32, u32)>,
    dlg: Option<Dlg>,
    /// The input for the Level / Pitch / Noise checks.
    mic: Option<crate::wavein::WaveRec>,
    noise_buf: Vec<f32>,
    tips: bool,
    staff_opened: bool,
}

/// The running take.
pub struct VtsrTake {
    rec: crate::wavein::WaveRec,
    tracker: Option<PitchTracker>,
    used: usize,
    last: Option<Instant>,
}

const W: f32 = 600.0;
const H: f32 = 200.0;
const KEYS: [&str; 19] = [
    "VTSREC", "MIDIPLAY", "WAVEPLAY", "NOTEFIX", "VELOCITYON", "VELOCITYOFF", "SCALEALL", "SCALENEAR", "SCALEONLY", "NOQUANTIZE", "BEATDEVIDE2", "BEATDEVIDE3", "BEATDEVIDE4", "LEVELCHECK", "PITCHCHECK", "NOISECHECK",
    "TEMPOCHECK", "VTSSETUP", "NOISEREC",
];

impl VtsrState {
    fn load(&mut self, ctx: &egui::Context) {
        if self.tried {
            return;
        }
        self.tried = true;
        let Some(dll) = crate::platform::read(&crate::platform::xg4("VtsR.dll")) else { return };
        let want = |k: &str| k == "26090" || k == "STOPBUTTONU" || k == "STOPBUTTOND" || k == "TEMPOBEATU" || k == "TEMPOBEATD" || KEYS.iter().any(|b| k.len() == b.len() + 1 && k.starts_with(b));
        let mut m = HashMap::new();
        for (k, b) in crate::peres::load_bitmaps_by_key(&dll, want) {
            let img = egui::ColorImage::from_rgba_unmultiplied([b.w, b.h], &b.rgba);
            m.insert(k.clone(), ctx.load_texture(format!("vtsr{k}"), img, egui::TextureOptions::NEAREST));
        }
        if m.contains_key("26090") {
            self.tex = Some(m);
        }
    }

    /// A bitmap button at panel pixel `at`: U = up, D = on / pressed, F = hovered.
    fn button(&self, ui: &mut egui::Ui, o: egui::Pos2, key: &str, at: (f32, f32), size: (f32, f32), on: bool, label: &str, tip: &str) -> bool {
        let r = Rect::from_min_size(o + vec2(at.0, at.1), vec2(size.0, size.1));
        let resp = ui.interact(r, ui.id().with(("vtsr", key)), Sense::click()).on_hover_text(tip);
        let p = ui.painter();
        let pressed = resp.is_pointer_button_down_on();
        let state = if on || pressed { "D" } else if resp.hovered() { "F" } else { "U" };
        let tex = self.tex.as_ref().and_then(|t| t.get(&format!("{key}{state}")).or_else(|| t.get(&format!("{key}U"))));
        match tex {
            Some(t) => {
                p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.rect_filled(r, 2.0, if on { Color32::from_rgb(0, 200, 220) } else { Color32::from_rgb(30, 40, 80) });
                p.text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.0), Color32::WHITE);
            }
        }
        resp.clicked()
    }
}

impl App {
    pub(super) fn open_voice_to_score_r(&mut self) {
        if self.vtsr.is_some() {
            return;
        }
        // the lowest empty track (MIDI or no type), the song position's bar
        let vis = self.visible_tracks();
        let empty = vis.iter().position(|&k| {
            let t = &self.edit[k];
            !t.conductor && t.track_type() != 2 && t.notes.is_empty() && !t.others.iter().any(|e| !matches!(e, Event::Meta { .. }))
        });
        let out_no = empty.map_or(vis.len() + 1, |k| k + 1);
        let bar = self.time_map().to_mbc(self.song_pos).0.max(1);
        let tips = self.vtsr_set.tips;
        self.vtsr = Some(VtsrState {
            tex: None,
            tried: false,
            out_no,
            bar,
            block_name: "VtsR".into(),
            sung: Vec::new(),
            from: 0,
            input: None,
            made: None,
            dlg: None,
            mic: None,
            noise_buf: Vec::new(),
            tips,
            staff_opened: false,
        });
    }

    /// The output track index (a new MIDI track past the end when `create`).
    fn vtsr_out(&mut self, no: usize, create: bool) -> Option<usize> {
        let vis = self.visible_tracks();
        if let Some(&k) = vis.get(no.saturating_sub(1)) {
            return Some(k);
        }
        if !create || no != vis.len() + 1 {
            return None;
        }
        let ch = (self.edit.len() % 16) as u8;
        self.edit.push(EditTrack { name: "Voice To Score R".into(), channel: ch, ..Default::default() });
        Some(self.edit.len() - 1)
    }

    /// The notes of `sung` into the output block (the take's block replaced).
    fn vtsr_write(&mut self, st: &mut VtsrState) -> usize {
        let Some(ti) = self.vtsr_out(st.out_no, true) else { return 0 };
        self.materialize_blocks(ti);
        let tm = self.time_map();
        let c = vts::place_with(&st.sung, st.from, &tm, &self.vtsr_set.placement());
        let t = &mut self.edit[ti];
        // the block this window made before, or a block at the same place
        let old = st.made.filter(|m| m.0 == ti).map(|m| (m.1, m.2)).or_else(|| t.blocks.iter().find(|b| b.start == st.from).map(|b| (b.start, b.end)));
        if let Some((a, b)) = old {
            t.notes.retain(|n| !(n.tick >= a && n.tick < b));
            t.blocks.retain(|x| x.start != a);
        }
        let bar = tm.bar_len(st.from);
        let end = c.notes.iter().map(|n| n.tick + n.dur).max().unwrap_or(st.from).max(st.from + bar);
        let end = st.from + (end - st.from).div_ceil(bar) * bar;
        let n = c.notes.len();
        t.notes.extend(c.notes);
        t.notes.sort_by_key(|x| (x.tick, x.pitch));
        t.blocks.push(EditBlock { name: st.block_name.clone(), start: st.from, end, raw: Vec::new(), uid: 0, link: None });
        t.blocks.sort_by_key(|x| x.start);
        st.made = Some((ti, st.from, end));
        n
    }

    /// Start: the song from the bar with the metronome, the input recorded
    /// and converted as it comes.
    fn vtsr_start(&mut self, st: &mut VtsrState) {
        let Some(ti) = self.vtsr_out(st.out_no, false).or(if st.out_no == self.visible_tracks().len() + 1 { Some(usize::MAX) } else { None }) else {
            self.status = "Cannot create MIDI block on this track".into();
            return;
        };
        if ti != usize::MAX && self.edit[ti].track_type() == 2 {
            self.status = "TYPE of track is not set. Please make this a MIDI track.".into();
            return;
        }
        if !(1..=9999).contains(&st.bar) {
            self.status = "Please specify a bar from 1 to 9999.".into();
            return;
        }
        self.stop();
        self.tv_snapshot("Voice To Score R");
        let Some(ti) = self.vtsr_out(st.out_no, true) else { return };
        let tm = self.time_map();
        st.from = tm.from_mbc(st.bar, 0, 0);
        st.sung.clear();
        // an empty block at once (the Staff window shows it)
        self.vtsr_write(st);
        self.song_edited();
        if !st.staff_opened {
            self.open_staff(ti);
            st.staff_opened = true;
        }
        self.song_pos = st.from;
        self.vtsr_run = true;
        self.play_only = if self.vtsr_set.mute_others { Some(ti) } else { None };
        self.rec_track = ti;
        self.play_tracks(None);
        self.play_only = None;
        if !self.recording {
            self.vtsr_run = false;
        }
    }

    /// From `add_clicks`: the take's input starts with the song.
    pub(super) fn vtsr_start_input(&mut self) -> bool {
        match crate::wavein::start(false) {
            Ok(rec) => {
                self.vtsr_take = Some(VtsrTake { rec, tracker: None, used: 0, last: None });
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// While the take runs: the new input converted, the time limit.
    fn vtsr_live(&mut self, st: &mut VtsrState, force: bool) {
        let count_in = self.count_in_ms;
        let Some(tk) = &mut self.vtsr_take else { return };
        let x = tk.rec.since(tk.used);
        if !x.is_empty() {
            tk.used += x.len();
            let ch = tk.rec.channels().max(1) as usize;
            let rate = tk.rec.rate();
            let tr = tk.tracker.get_or_insert_with(|| PitchTracker::new(rate));
            let mono: Vec<f32> = x.chunks(ch).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect();
            tr.push(&mono);
        }
        if !force && tk.last.is_some_and(|l| l.elapsed().as_millis() < 250) {
            return;
        }
        tk.last = Some(Instant::now());
        let Some(tr) = &tk.tracker else { return };
        let seg = vts::segment(&tr.track(), &self.vtsr_set.seg());
        st.sung = seg
            .into_iter()
            .filter(|s| s.off_ms > count_in)
            .map(|mut s| {
                s.on_ms = (s.on_ms - count_in).max(0.0);
                s.off_ms -= count_in;
                s
            })
            .collect();
        self.vtsr_write(st);
        self.song_edited();
    }

    /// Stop (from `finish_take`): the last conversion, the input kept for "check the input".
    pub(super) fn vtsr_finish(&mut self) {
        self.vtsr_run = false;
        let Some(mut st) = self.vtsr.take() else {
            if let Some(tk) = self.vtsr_take.take() {
                let _ = tk.rec.finish();
            }
            return;
        };
        self.vtsr_live(&mut st, true);
        if let Some(tk) = self.vtsr_take.take() {
            let pcm = crate::wavein::trim(tk.rec.finish(), self.count_in_ms, (self.vtsr_set.rec_secs as f64 + 1.0) * 1000.0);
            st.input = (pcm.frames() > 0).then(|| Arc::new(pcm));
        }
        let n = st.made.and_then(|(ti, a, b)| self.edit.get(ti).map(|t| t.notes.iter().filter(|x| x.tick >= a && x.tick < b).count())).unwrap_or(0);
        self.song_edited();
        self.status = format!("Voice To Score R: {n} notes.");
        self.vtsr = Some(st);
    }

    /// "Listen to the MIDI result": the take's block, in the chosen voice.
    fn vtsr_play_midi(&mut self, st: &VtsrState) {
        let Some((ti, a, _)) = st.made else {
            self.status = "There is no MIDI block to play.".into();
            return;
        };
        let mut tracks = self.edit.clone();
        for (k, t) in tracks.iter_mut().enumerate() {
            if k != ti && !t.conductor && self.vtsr_set.mute_others {
                t.notes.clear();
                t.others.retain(|e| matches!(e, Event::Meta { .. }));
            }
        }
        if let Some(pg) = LISTEN[self.vtsr_set.listen.min(7)].1 {
            let ch = tracks[ti].channel & 0x0F;
            tracks[ti].others.retain(|e| !(matches!(e, Event::Chan { data, .. } if data.first().is_some_and(|b| b & 0xF0 == 0xC0)) && e.t() <= a));
            tracks[ti].others.push(Event::Chan { t: a, data: vec![0xC0 | ch, pg] });
            tracks[ti].others.sort_by_key(|e| e.t());
        }
        self.monitor_from = a;
        self.play_tracks(Some((tracks, self.ppqn)));
        self.monitor_from = 0;
    }

    /// "Check the input": the last take's recording.
    fn vtsr_play_input(&mut self, st: &VtsrState) {
        let Some(pcm) = st.input.clone() else {
            self.status = "No wave data to play!".into();
            return;
        };
        const PATH: &str = "Voice To Score R input.wav";
        self.wave_cache.insert(PATH.into(), Some(pcm.clone()));
        let tm = self.time_map();
        let gate = tm.from_ms(tm.to_ms(st.from) + pcm.len_ms()).saturating_sub(st.from).max(1);
        let mut tracks: Vec<EditTrack> = self
            .edit
            .iter()
            .map(|t| EditTrack { others: t.others.iter().filter(|e| matches!(e, Event::Meta { .. })).cloned().collect(), notes: Vec::new(), ..t.clone() })
            .collect();
        let mut w = EditTrack { name: "input".into(), ..Default::default() };
        w.set_track_type(2);
        w.set_wav_vol(127);
        w.others.push(wave::wave_event(st.from, &WaveEvent { port: 0, gate, file: PATH.into() }));
        tracks.push(w);
        self.monitor_from = st.from;
        self.play_tracks(Some((tracks, self.ppqn)));
        self.monitor_from = 0;
    }

    pub(super) fn voice_to_score_r_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.vtsr.take() else { return };
        st.load(ctx);
        let running = self.vtsr_run && self.recording;
        if running {
            self.vtsr_live(&mut st, false);
            let el = self.take_start.map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0) - self.count_in_ms;
            if el >= self.vtsr_set.rec_secs as f64 * 1000.0 {
                // → finish_take → vtsr_finish works on the state in self.vtsr
                self.vtsr = Some(st);
                self.stop();
                let Some(back) = self.vtsr.take() else { return };
                st = back;
            }
            ctx.request_repaint();
        }
        let mut set = self.vtsr_set.clone();
        let (mut start, mut play_midi, mut play_wave, mut fix, mut stop) = (false, false, false, false, false);
        let n_tracks = self.visible_tracks().len();
        let tm = self.time_map();
        let made_len = st.made.map(|(_, a, b)| (b - a) as f32 / tm.bar_len(a).max(1) as f32).unwrap_or(0.0);
        let mut open = fixed_window(ctx, "voice_to_score_r", "Voice-to-Score R", [W + 16.0, H + 70.0], |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(W, H), Sense::hover());
            let o = r.min;
            match st.tex.as_ref().and_then(|t| t.get("26090")) {
                Some(t) => {
                    ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(190, 190, 200));
                    ui.painter().text(o + vec2(470.0, 18.0), egui::Align2::CENTER_CENTER, "Voice to Score R", egui::FontId::proportional(16.0), Color32::from_rgb(40, 40, 120));
                }
            }
            // ---- record / play
            start |= st.button(ui, o, "VTSREC", (21.0, 42.0), (42.0, 42.0), running, "REC", "Start Voice-to-Score");
            play_midi |= st.button(ui, o, "MIDIPLAY", (24.0, 102.0), (37.0, 37.0), false, "MIDI", "Listen to the MIDI result");
            play_wave |= st.button(ui, o, "WAVEPLAY", (24.0, 146.0), (37.0, 37.0), false, "WAVE", "Check the input sound");
            // ---- fix
            fix |= st.button(ui, o, "NOTEFIX", (177.0, 43.0), (37.0, 37.0), false, "FIX", "Fix the melody (the last take with these settings)");
            if st.button(ui, o, "VELOCITYOFF", (107.0, 47.0), (42.0, 15.0), !set.vel_detect, "127", "Fixed to maximum velocity") {
                set.vel_detect = false;
            }
            if st.button(ui, o, "VELOCITYON", (107.0, 67.0), (42.0, 15.0), set.vel_detect, "VEL", "Detect velocity") {
                set.vel_detect = true;
            }
            for (k, (key, tip)) in [("SCALEALL", "Pick the pitch from all 12 notes"), ("SCALENEAR", "Prefer the notes of the key's scale"), ("SCALEONLY", "Pick the pitch from the key's scale only")].iter().enumerate() {
                if st.button(ui, o, key, (106.0 + 39.0 * k as f32, 111.0), (28.0, 73.0), set.scale == k, ["12", "near", "key"][k], tip) {
                    set.scale = k;
                }
            }
            for (k, (key, tip)) in [("NOQUANTIZE", "No quantize"), ("BEATDEVIDE2", "8th notes (quarter ÷ 2)"), ("BEATDEVIDE3", "Triplets (quarter ÷ 3)"), ("BEATDEVIDE4", "16th notes (quarter ÷ 4)")].iter().enumerate() {
                if st.button(ui, o, key, (247.0, 43.0 + 37.0 * k as f32), (86.0, 15.0), set.quant == k, ["free", "8th", "3", "16th"][k], tip) {
                    set.quant = k;
                }
            }
            // ---- output: track / bar in the cells under "Trk", the block on the time line
            let cell = |y: f32| Rect::from_min_size(o + vec2(366.0, y), vec2(25.0, 19.0));
            let field = |ui: &mut egui::Ui, rc: Rect, v: &mut u32, lo: u32, hi: u32, tip: &str| {
                let resp = ui.put(rc, egui::DragValue::new(v).range(lo..=hi).speed(0.1)).on_hover_text(tip);
                resp.changed()
            };
            let mut out = st.out_no as u32;
            field(ui, cell(76.0), &mut out, 1, n_tracks as u32 + 1, "Track number (one past the last = a new track)");
            st.out_no = out as usize;
            field(ui, cell(96.0), &mut st.bar, 1, 9999, "First bar");
            let line = Rect::from_min_max(o + vec2(398.0, 52.0), o + vec2(578.0, 130.0));
            let p = ui.painter_at(line);
            let x0 = line.left() + 40.0;
            let px_bar = 40.0;
            if made_len > 0.0 {
                p.rect_filled(Rect::from_min_size(pos2(x0, line.top() + 50.0), vec2(px_bar * made_len, 5.0)), 0.0, Color32::from_rgb(190, 60, 220));
            }
            if running {
                if let Some(t) = self.play_tick() {
                    let x = x0 + (t as f32 - st.from as f32) / tm.bar_len(st.from).max(1) as f32 * px_bar;
                    p.vline(x, line.top() + 14.0..=line.bottom(), Stroke::new(1.0_f32, Color32::YELLOW));
                }
            }
            p.text(pos2(x0 + 2.0, line.top() + 30.0), egui::Align2::LEFT_CENTER, format!("Trk {}  Bar {}", st.out_no, st.bar), egui::FontId::proportional(10.0), Color32::from_gray(200));
            // ---- tools
            for (k, (key, tip)) in [("LEVELCHECK", "Check the recording level"), ("PITCHCHECK", "Set the pitch range"), ("NOISECHECK", "Detect the noise level"), ("TEMPOCHECK", "Check the tempo")].iter().enumerate() {
                if st.button(ui, o, key, (366.0 + 41.0 * k as f32, 159.0), (25.0, 25.0), false, &key[..3], tip) && !running {
                    st.dlg = Some(match k {
                        0 => Dlg::Level,
                        1 => Dlg::Pitch(set.lo, set.hi, PitchTracker::new(44100), 0),
                        2 => Dlg::Noise(set.noise, None),
                        _ => Dlg::Tempo(Vec::new(), None),
                    });
                }
            }
            if st.button(ui, o, "VTSSETUP", (549.0, 159.0), (25.0, 25.0), false, "SET", "Settings") && !running {
                st.dlg = Some(Dlg::Setup(set.clone()));
            }
            ui.horizontal(|ui| {
                ui.label("Block name");
                ui.add(egui::TextEdit::singleline(&mut st.block_name).desired_width(140.0));
                if ui.button("Tips").clicked() {
                    st.tips = true;
                }
            });
            ui.label(egui::RichText::new("The conversion is XGWorks NextGen's own; sing crisp \"ta ta ta\" with headphones.").small().weak());
        });
        // ---- the Stop dialog while recording
        if running {
            let el = (self.take_start.map_or(0.0, |s| s.elapsed().as_secs_f64()) - self.count_in_ms / 1000.0).max(0.0);
            fixed_window(ctx, "vtsr_stop", "Stop", [200.0, 120.0], |ui| {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::click());
                    match st.tex.as_ref().and_then(|t| t.get(if resp.is_pointer_button_down_on() { "STOPBUTTOND" } else { "STOPBUTTONU" })) {
                        Some(t) => {
                    ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                        None => {
                            ui.painter().rect_filled(r, 4.0, Color32::RED);
                        }
                    }
                    stop |= resp.on_hover_text("Stop").clicked();
                    ui.vertical(|ui| {
                        ui.add(egui::ProgressBar::new((el / set.rec_secs as f64) as f32).desired_width(110.0));
                        ui.label(format!("{:.0} s / {} s", el, set.rec_secs));
                    });
                });
            });
        }
        // ---- the tools' dialogs
        let mut close_dlg = false;
        let mut tempo_write: Option<u32> = None;
        let mic_needed = matches!(st.dlg, Some(Dlg::Level) | Some(Dlg::Pitch(..)) | Some(Dlg::Noise(_, Some(_))));
        if mic_needed && st.mic.is_none() {
            match crate::wavein::start(false) {
                Ok(r) => st.mic = Some(r),
                Err(e) => {
                    self.status = e;
                    st.dlg = None;
                }
            }
        }
        let mic_peak = st.mic.as_ref().map_or(0.0, |m| m.peak());
        let mic_new: Vec<f32> = st.mic.as_ref().map_or(Vec::new(), |m| {
            let v = m.since(st.noise_buf.len());
            v
        });
        let mic_rate = st.mic.as_ref().map_or(44100, |m| m.rate());
        if !mic_new.is_empty() {
            st.noise_buf.extend_from_slice(&mic_new);
        }
        let mut dlg = st.dlg.take();
        match &mut dlg {
            Some(Dlg::Level) => {
                fixed_window(ctx, "vtsr_level", "Level check", [260.0, 260.0], |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(30.0, 200.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 0.0, Color32::BLACK);
                        let db = 20.0 * mic_peak.max(1e-5).log10();
                        let f = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
                        let bar = Rect::from_min_max(pos2(r.left() + 4.0, r.bottom() - f * r.height()), pos2(r.right() - 4.0, r.bottom()));
                        p.rect_filled(bar, 0.0, if db > -3.0 { Color32::RED } else if db > -12.0 { Color32::YELLOW } else { Color32::GREEN });
                        // the good range: -18 .. -6 dB
                        for d in [-18.0f32, -6.0] {
                            let y = r.bottom() - (d + 60.0) / 60.0 * r.height();
                            p.text(pos2(r.right() + 4.0, y), egui::Align2::LEFT_CENTER, "◀", egui::FontId::proportional(12.0), Color32::from_rgb(0, 160, 220));
                        }
                        ui.vertical(|ui| {
                            ui.label("Sing as you will sing the take:");
                            ui.label("the level should stay between the arrows.");
                            ui.label(format!("{db:.0} dB"));
                        });
                    });
                    if ui.button("   OK   ").clicked() {
                        close_dlg = true;
                    }
                });
                ctx.request_repaint();
            }
            Some(Dlg::Pitch(lo, hi, tr, used)) => {
                if *used == 0 && tr.frames.is_empty() {
                    *tr = PitchTracker::new(mic_rate);
                }
                tr.push(&mic_new);
                *used += mic_new.len();
                let cur = tr.frames.last().filter(|f| f.1 > 0.01 && !f.0.is_nan()).map(|f| f.0.round() as i32);
                if let Some(c) = cur {
                    let c = c.clamp(22, 108) as u8;
                    if c < *lo {
                        *lo = c;
                    }
                    if c > *hi {
                        *hi = c;
                    }
                }
                let mut done = None;
                fixed_window(ctx, "vtsr_pitch", "Pitch check", [560.0, 200.0], |ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(87.0 * 6.0, 70.0), Sense::click_and_drag());
                    let p = ui.painter();
                    let kx = |n: u8| r.left() + (n as f32 - 22.0) * 6.0;
                    for n in 22..=108u8 {
                        let black = matches!(n % 12, 1 | 3 | 6 | 8 | 10);
                        let kr = Rect::from_min_size(pos2(kx(n), r.top() + 12.0), vec2(6.0, if black { 26.0 } else { 40.0 }));
                        p.rect_filled(kr, 0.0, if black { Color32::BLACK } else { Color32::WHITE });
                        p.rect_stroke(kr, 0.0, Stroke::new(0.5_f32, Color32::GRAY));
                    }
                    for (n, c) in [(*lo, Color32::BLUE), (*hi, Color32::RED)] {
                        p.text(pos2(kx(n) + 3.0, r.top() + 6.0), egui::Align2::CENTER_CENTER, "▼", egui::FontId::proportional(12.0), c);
                    }
                    if let Some(c) = cur {
                        p.text(pos2(kx(c.clamp(22, 108) as u8) + 3.0, r.top() + 60.0), egui::Align2::CENTER_CENTER, "↑", egui::FontId::proportional(14.0), Color32::DARK_GREEN);
                    }
                    if let Some(pt) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                        let n = (((pt.x - r.left()) / 6.0) as i32 + 22).clamp(22, 108) as u8;
                        if (n as i32 - *lo as i32).abs() <= (n as i32 - *hi as i32).abs() {
                            *lo = n.min(*hi);
                        } else {
                            *hi = n.max(*lo);
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label("Lowest");
                        egui::ComboBox::from_id_source("vtsr_lo").selected_text(format!("{} [{}]", note_name(*lo), lo)).show_ui(ui, |ui| {
                            for n in 22..=*hi {
                                ui.selectable_value(lo, n, format!("{} [{n}]", note_name(n)));
                            }
                        });
                        ui.label("Highest");
                        egui::ComboBox::from_id_source("vtsr_hi").selected_text(format!("{} [{}]", note_name(*hi), hi)).show_ui(ui, |ui| {
                            for n in *lo..=108 {
                                ui.selectable_value(hi, n, format!("{} [{n}]", note_name(n)));
                            }
                        });
                        if ui.button("OK").clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            done = Some(false);
                        }
                    });
                    ui.label(egui::RichText::new("Sing your lowest and highest notes; drag the ▼ marks. The ↑ pitch is an estimate.").small());
                });
                if done == Some(true) {
                    set.lo = *lo;
                    set.hi = *hi;
                }
                close_dlg = done.is_some();
                ctx.request_repaint();
            }
            Some(Dlg::Noise(v, since)) => {
                if let Some(s) = since {
                    if s.elapsed().as_secs_f64() >= 5.0 {
                        let n = st.noise_buf.len();
                        let tail = &st.noise_buf[n.saturating_sub(mic_rate as usize * 4)..];
                        *v = vts::noise_level(tail);
                        *since = None;
                        if let Some(m) = st.mic.take() {
                            let _ = m.finish();
                        }
                        st.noise_buf.clear();
                    }
                    ctx.request_repaint();
                }
                let mut done = None;
                let mut go = false;
                fixed_window(ctx, "vtsr_noise", "Noise check", [320.0, 170.0], |ui| {
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
                        match st.tex.as_ref().and_then(|t| t.get(if since.is_some() { "NOISERECD" } else { "NOISERECU" })) {
                            Some(t) => {
                    ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                            None => {
                                ui.painter().rect_filled(r, 4.0, Color32::DARK_RED);
                            }
                        }
                        go = resp.on_hover_text("Start noise level detection (5 s, keep the room as usual)").clicked();
                        ui.label("Noise");
                        let mut x = *v;
                        ui.add(egui::DragValue::new(&mut x).range(1..=32767));
                        *v = x;
                    });
                    if since.is_some() {
                        ui.add(egui::ProgressBar::new((since.map_or(0.0, |s| s.elapsed().as_secs_f32()) / 5.0).min(1.0)));
                    }
                    ui.label(egui::RichText::new("If the voice is not found although the level is right, try about 500.").small());
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            done = Some(false);
                        }
                    });
                });
                if go && since.is_none() {
                    *since = Some(Instant::now());
                    st.noise_buf.clear();
                }
                if done == Some(true) {
                    set.noise = *v;
                }
                close_dlg = done.is_some();
            }
            Some(Dlg::Tempo(taps, bpm)) => {
                let mut done = None;
                fixed_window(ctx, "vtsr_tempo", "Tempo check", [300.0, 170.0], |ui| {
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(79.0, 53.0), Sense::click());
                        match st.tex.as_ref().and_then(|t| t.get(if resp.is_pointer_button_down_on() { "TEMPOBEATD" } else { "TEMPOBEATU" })) {
                            Some(t) => {
                    ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                            None => {
                                ui.painter().rect_filled(r, 4.0, Color32::DARK_BLUE);
                                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "Click", egui::FontId::proportional(12.0), Color32::WHITE);
                            }
                        }
                        if resp.on_hover_text("Click to the beat").clicked() {
                            let now = ctx.input(|i| i.time) * 1000.0;
                            if taps.last().is_some_and(|l| now - l > 3000.0) {
                                taps.clear();
                            }
                            taps.push(now);
                            *bpm = vts::tap_tempo(taps);
                        }
                        ui.label(egui::RichText::new(bpm.map_or("---".into(), |b| b.to_string())).size(22.0).monospace());
                    });
                    ui.label(egui::RichText::new("OK writes the tempo into the master track (every tempo there becomes this one).").small());
                    ui.horizontal(|ui| {
                        if ui.add_enabled(bpm.is_some(), egui::Button::new("Write to master tempo")).clicked() {
                            done = Some(true);
                        }
                        if ui.button("Don't write").clicked() {
                            done = Some(false);
                        }
                    });
                });
                if done == Some(true) {
                    tempo_write = *bpm;
                }
                close_dlg = done.is_some();
            }
            Some(Dlg::Setup(s)) => {
                let mut done = None;
                fixed_window(ctx, "vtsr_setup", "Settings", [340.0, 220.0], |ui| {
                    egui::Grid::new("vtsr_set").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                        ui.label("Recording Time (sec.)");
                        egui::ComboBox::from_id_source("vtsr_time").selected_text(s.rec_secs.to_string()).show_ui(ui, |ui| {
                            for t in (10..=60).step_by(10) {
                                ui.selectable_value(&mut s.rec_secs, t, t.to_string());
                            }
                        });
                        ui.end_row();
                        ui.label("Octave Shift");
                        egui::ComboBox::from_id_source("vtsr_oct").selected_text(format!("{:+}", s.octave)).show_ui(ui, |ui| {
                            for o in [2i8, 1, 0, -1, -2] {
                                ui.selectable_value(&mut s.octave, o, format!("{o:+}"));
                            }
                        });
                        ui.end_row();
                        ui.label("Listen");
                        egui::ComboBox::from_id_source("vtsr_voice").selected_text(LISTEN[s.listen.min(7)].0).show_ui(ui, |ui| {
                            for (k, v) in LISTEN.iter().enumerate() {
                                ui.selectable_value(&mut s.listen, k, v.0);
                            }
                        });
                        ui.end_row();
                    });
                    ui.checkbox(&mut s.mute_others, "Mute all tracks except recording track");
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            done = Some(false);
                        }
                    });
                });
                if done == Some(true) {
                    let keep = set.clone();
                    set = VtsrSettings { rec_secs: s.rec_secs, octave: s.octave, listen: s.listen, mute_others: s.mute_others, ..keep };
                }
                close_dlg = done.is_some();
            }
            None => {}
        }
        if !close_dlg {
            st.dlg = dlg;
        }
        if st.dlg.is_none() || matches!(st.dlg, Some(Dlg::Noise(_, None)) | Some(Dlg::Tempo(..)) | Some(Dlg::Setup(_))) {
            if let Some(m) = st.mic.take() {
                let _ = m.finish();
            }
            if st.dlg.is_none() {
                st.noise_buf.clear();
            }
        }
        // ---- tips
        if st.tips {
            fixed_window(ctx, "vtsr_tips", "Tips", [560.0, 470.0], |ui| {
                for l in [
                    "◆ Voice-to-Score R is a tool to convert voice to notes in real time.",
                    "◆ The red button in the upper left corner starts the recording and conversion.",
                    "◆ Please sing with crisp \"ta ta ta\".",
                    "◆ Please use headphones so the microphone cannot pick up the metronome etc.",
                    "◆ If there's no sound detected…",
                    "      · Please try to sing more crisply.",
                    "      · Please check the recording level using the built-in tool.",
                    "◆ If notes appear even if you aren't singing…",
                    "      · Check the amount of noise using the built-in tool.",
                    "◆ If the pitch is fluctuating…",
                    "      · Please set the range of the voice using the pitch range settings.",
                    "◆ If you are starting a new song…",
                    "      · Please set the tempo of the song using the built-in function.",
                ] {
                    ui.label(l);
                }
                ui.checkbox(&mut set.tips, "Show this dialog at start-up.");
                if ui.button("   OK   ").clicked() {
                    st.tips = false;
                }
            });
        }
        let changed_fix = set.vel_detect != self.vtsr_set.vel_detect || set.scale != self.vtsr_set.scale || set.quant != self.vtsr_set.quant;
        self.vtsr_set = set;
        if let Some(bpm) = tempo_write {
            self.vtsr_write_tempo(bpm);
        }
        if changed_fix && running {
            self.vtsr_live(&mut st, true);
        }
        if start && !running {
            self.vtsr_start(&mut st);
        } else if start || stop {
            self.vtsr = Some(st);
            self.stop();
            let Some(back) = self.vtsr.take() else { return };
            st = back;
        }
        if play_midi && !self.vtsr_run {
            self.vtsr_play_midi(&st);
        }
        if play_wave && !self.vtsr_run {
            self.vtsr_play_input(&st);
        }
        if fix && !self.vtsr_run {
            if st.sung.is_empty() {
                self.status = "No data to modify!".into();
            } else {
                self.tv_snapshot("Voice To Score R: melody fix");
                let n = self.vtsr_write(&mut st);
                self.song_edited();
                self.status = format!("Voice To Score R: melody fixed, {n} notes.");
            }
        }
        if self.vtsr_run && !open {
            open = true; // closes after the take
        }
        if open {
            self.vtsr = Some(st);
        } else if let Some(m) = st.mic.take() {
            let _ = m.finish();
        }
    }

    /// Tempo check ▸ OK: every tempo of the master track becomes `bpm`.
    fn vtsr_write_tempo(&mut self, bpm: u32) {
        let Some(m) = self.master_track() else { return };
        self.tv_snapshot("Voice To Score R: tempo");
        let us = 60_000_000 / bpm.max(1);
        let data = vec![(us >> 16) as u8, (us >> 8) as u8, us as u8];
        let mut any = false;
        for t in self.edit.iter_mut() {
            for e in t.others.iter_mut() {
                if let Event::Meta { mtype: 0x51, data: d, .. } = e {
                    *d = data.clone();
                    any = true;
                }
            }
        }
        if !any {
            self.edit[m].others.insert(0, Event::Meta { t: 0, mtype: 0x51, data });
        }
        self.song_edited();
        self.status = format!("Tempo {bpm} written to the master track.");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn panel_bitmaps_from_vtsr_dll() {
        let Some(dll) = crate::platform::read(&crate::platform::xg4("VtsR.dll")) else { return };
        let m = crate::peres::load_bitmaps_by_key(&dll, |_| true);
        println!("{} bitmaps", m.len());
        assert_eq!(m.get("26090").map(|b| (b.w, b.h)), Some((600, 200)));
        for k in super::KEYS {
            assert!(m.contains_key(&format!("{k}U")), "{k}U");
        }
        assert_eq!(m.get("VTSRECD").map(|b| (b.w, b.h)), Some((42, 42)));
    }
}
