//! Job ▸ Voice To Score (Vts.hlp, Vts.dll dialog 20600 "Voice-to-score"): the
//! melody sung into the selected WAVE block becomes MIDI notes in a block of
//! the output track. Laid out like the original — Output (track no., block
//! name, blocks within the interval, Replace all), Pre-Listen (Play / Stop,
//! Conversion result, Input waveform, Other MIDI tracks), Input (wave track,
//! format, Lch / Mix / Rch), Conversion parameters (notes per measure, scale,
//! key range + Set…, Fine adjustment sliders), Advice, Parameter help — and
//! the Key Range dialog (20660). The notes come from `xgworks_core::vts`.

use super::{fixed_window, App};
use eframe::egui;
use std::sync::Arc;
use xgworks_core::listev::note_name;
use xgworks_core::vts::{self, Params};
use xgworks_core::wave::{self, Pcm};
use xgworks_core::{EditBlock, EditTrack, Event};

/// The dialog's settings, kept between uses (the original's vts.ini).
#[derive(Clone, Debug)]
pub struct VtsSettings {
    pub params: Params,
    /// 0..5 = vts::RANGES, 6 = Custom.
    pub range: usize,
    pub custom: (u8, u8),
    /// Lch / Mix / Rch.
    pub stereo: usize,
    pub replace_all: bool,
    pub hear_result: bool,
    pub hear_input: bool,
    pub hear_others: bool,
}

impl Default for VtsSettings {
    fn default() -> Self {
        VtsSettings { params: Params::default(), range: 0, custom: (40, 84), stereo: 1, replace_all: true, hear_result: true, hear_input: true, hear_others: false }
    }
}

impl VtsSettings {
    pub fn range_of(&self) -> (u8, u8) {
        match vts::RANGES.get(self.range) {
            Some(r) => (r.1, r.2),
            None => self.custom,
        }
    }
}

pub struct VtsState {
    wave_track: usize,
    from: u32,
    to: u32,
    pcm: Arc<Pcm>,
    /// rate, bits, channels of the file.
    format: (u32, u16, u16),
    /// Output track number (as shown in the Track View, 1-based).
    out_no: usize,
    block_name: String,
    advice: bool,
    help: bool,
    /// The Key Range dialog: (choice, custom low / high being edited).
    range_dlg: Option<(usize, u8, u8)>,
}

fn label_note(n: u8) -> String {
    format!("{} [{n}]", note_name(n))
}

impl App {
    /// The selected WAVE block: (track, start, end, file).
    pub(super) fn vts_selected_wave(&self) -> Option<(usize, u32, u32, String)> {
        let tm = self.time_map();
        for &(ti, bi) in &self.blk_sel {
            let t = self.edit.get(ti)?;
            if t.track_type() != 2 {
                continue;
            }
            let b = super::track_blocks(t, &tm).get(bi)?.clone();
            let ev = t.others.iter().find(|e| e.t() >= b.start && e.t() < b.end.max(b.start + 1) && wave::wave_of(e).is_some());
            if let Some(w) = ev.and_then(wave::wave_of) {
                let at = ev.map(|e| e.t()).unwrap_or(b.start);
                return Some((ti, at, at + w.gate, w.file));
            }
        }
        None
    }

    pub(super) fn open_voice_to_score(&mut self) {
        let Some((ti, from, to, file)) = self.vts_selected_wave() else {
            self.status = "Voice To Score: select a WAVE block in the Track View first.".into();
            return;
        };
        let tracks = self.edit.clone();
        let Some(pcm) = self.wave_pcm(&tracks, &file) else {
            self.status = format!("Voice To Score: the WAVE file {} was not found.", wave::base_name(&file));
            return;
        };
        let format = self.wave_bytes(&tracks, &file).and_then(|b| vts::wav_format(&b)).unwrap_or((pcm.rate, 16, pcm.channels));
        // the output: the next empty MIDI track after the wave track, else a new one
        let vis = self.visible_tracks();
        let empty = |k: usize| {
            let t = &self.edit[k];
            t.track_type() != 2 && t.notes.is_empty() && !t.others.iter().any(|e| !matches!(e, Event::Meta { .. }))
        };
        let pos = vis.iter().position(|&v| v == ti).unwrap_or(0);
        let out = vis.iter().skip(pos + 1).find(|&&k| empty(k)).map(|&k| self.track_number(k)).unwrap_or(vis.len() + 1);
        self.vts = Some(VtsState { wave_track: ti, from, to, pcm, format, out_no: out, block_name: "Vts".into(), advice: false, help: false, range_dlg: None });
    }

    /// The track index for an output track number (a new track past the end).
    fn vts_out_index(&mut self, no: usize, create: bool) -> Option<usize> {
        let vis = self.visible_tracks();
        if let Some(&k) = vis.get(no.saturating_sub(1)) {
            return Some(k);
        }
        if !create {
            return None;
        }
        let ch = (self.edit.len() % 16) as u8;
        self.edit.push(EditTrack { name: "Voice To Score".into(), channel: ch, ..Default::default() });
        Some(self.edit.len() - 1)
    }

    /// Blocks of the output track that overlap the wave block.
    fn vts_blocks_within(&self, st: &VtsState) -> usize {
        let vis = self.visible_tracks();
        let Some(&k) = vis.get(st.out_no.saturating_sub(1)) else { return 0 };
        let t = &self.edit[k];
        if t.notes.is_empty() && t.others.is_empty() {
            return 0;
        }
        super::track_blocks(t, &self.time_map()).iter().filter(|b| b.start < st.to && b.end > st.from).count()
    }

    fn vts_convert(&mut self, st: &VtsState) {
        let set = self.vts_set.clone();
        let mut p = set.params.clone();
        (p.lo, p.hi) = set.range_of();
        let x = vts::channel(&st.pcm, set.stereo);
        let tm = self.time_map();
        let c = vts::convert(&x, st.pcm.rate, st.from, &tm, &p);
        if c.notes.is_empty() {
            self.status = "Voice To Score: no notes were found in the WAVE block.".into();
            return;
        }
        if self.vts_out_index(st.out_no, false) == Some(st.wave_track) {
            self.status = "Voice To Score: the output track is the WAVE track.".into();
            return;
        }
        self.tv_snapshot("Voice To Score");
        let Some(ti) = self.vts_out_index(st.out_no, true) else { return };
        if self.edit[ti].track_type() == 2 {
            self.status = format!("Voice To Score: track {} is a WAVE track.", st.out_no);
            return;
        }
        self.materialize_blocks(ti);
        let end = c.notes.iter().map(|n| n.tick + n.dur).max().unwrap_or(st.to).max(st.to);
        let t = &mut self.edit[ti];
        if set.replace_all {
            // the blocks in the interval go, with their data
            let gone: Vec<EditBlock> = t.blocks.iter().filter(|b| b.start < st.to && b.end > st.from).cloned().collect();
            let inside = |tick: u32| gone.iter().any(|b| tick >= b.start && tick < b.end);
            t.notes.retain(|n| !inside(n.tick));
            t.others.retain(|e| !inside(e.t()));
            t.blocks.retain(|b| !(b.start < st.to && b.end > st.from));
        }
        let n = c.notes.len();
        t.notes.extend(c.notes.iter().cloned());
        t.notes.sort_by_key(|n| (n.tick, n.pitch));
        t.blocks.push(EditBlock { name: st.block_name.clone(), start: st.from, end, raw: Vec::new(), uid: 0, link: None });
        t.blocks.sort_by_key(|b| b.start);
        self.song_edited();
        let key = c.key.map(|k| format!(", {}", k.name())).unwrap_or_default();
        self.status = format!("Voice To Score: {n} notes into track {}{key}.", self.track_number(ti));
    }

    /// Pre-Listen: the chosen tracks from the wave block's start.
    fn vts_listen(&mut self, st: &VtsState) {
        let set = self.vts_set.clone();
        let out = self.vts_out_index(st.out_no, false);
        let mut tracks = self.edit.clone();
        for (k, t) in tracks.iter_mut().enumerate() {
            let keep = if Some(k) == out {
                set.hear_result
            } else if k == st.wave_track {
                set.hear_input
            } else {
                t.conductor || set.hear_others
            };
            if !keep {
                t.notes.clear();
                t.others.retain(|e| matches!(e, Event::Meta { .. }));
            }
        }
        self.monitor_from = st.from;
        self.play_tracks(Some((tracks, self.ppqn)));
        self.monitor_from = 0;
    }

    pub(super) fn voice_to_score_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.vts.take() else { return };
        let mut set = self.vts_set.clone();
        let (mut convert, mut play, mut stop, mut close) = (false, false, false, false);
        let within = self.vts_blocks_within(&st);
        let wave_no = self.track_number(st.wave_track);
        let n_tracks = self.visible_tracks().len();
        let open = fixed_window(ctx, "voice_to_score", "Voice-to-score", [640.0, 560.0], |ui| {
            ui.horizontal_top(|ui| {
                // ---- Output
                ui.group(|ui| {
                    ui.set_width(250.0);
                    ui.strong("Output");
                    egui::Grid::new("vts_out").num_columns(2).show(ui, |ui| {
                        ui.label("Track no.");
                        ui.add(egui::DragValue::new(&mut st.out_no).range(1..=n_tracks + 1));
                        ui.end_row();
                        ui.label("Block name");
                        ui.add(egui::TextEdit::singleline(&mut st.block_name).desired_width(120.0));
                        ui.end_row();
                        ui.label("No. of block within interval");
                        ui.label(within.to_string());
                        ui.end_row();
                    });
                    ui.checkbox(&mut set.replace_all, "Replace all");
                });
                // ---- Pre-Listen
                ui.group(|ui| {
                    ui.set_width(200.0);
                    ui.strong("Pre-Listen");
                    ui.horizontal(|ui| {
                        play = ui.button("  Play  ").clicked();
                        stop = ui.button("  Stop  ").clicked();
                    });
                    ui.checkbox(&mut set.hear_result, "Conversion result");
                    ui.checkbox(&mut set.hear_input, "Input waveform");
                    ui.checkbox(&mut set.hear_others, "Other MIDI tracks");
                });
                ui.vertical(|ui| {
                    convert = ui.add_sized([110.0, 36.0], egui::Button::new(egui::RichText::new("Convert").strong())).clicked();
                    close = ui.add_sized([110.0, 24.0], egui::Button::new("Close")).clicked();
                    ui.add_space(8.0);
                    if ui.add_sized([110.0, 22.0], egui::Button::new("Advice")).clicked() {
                        st.advice = true;
                    }
                    if ui.add_sized([110.0, 22.0], egui::Button::new("Parameter help")).clicked() {
                        st.help = true;
                    }
                });
            });
            ui.horizontal_top(|ui| {
                // ---- Input
                ui.group(|ui| {
                    ui.set_width(130.0);
                    ui.strong("Input");
                    ui.label("Wave track");
                    ui.label(egui::RichText::new(format!("  {wave_no}")).monospace());
                    ui.label("Format");
                    ui.label(egui::RichText::new(format!("  {} Hz", st.format.0)).monospace());
                    ui.label(egui::RichText::new(format!("  {} bit", st.format.1)).monospace());
                    ui.label(egui::RichText::new(format!("  {}", if st.format.2 >= 2 { "STEREO" } else { "MONO" })).monospace());
                    ui.add_enabled_ui(st.format.2 >= 2, |ui| {
                        ui.label("STEREO");
                        for (k, l) in ["Lch", "Mix", "Rch"].iter().enumerate() {
                            ui.radio_value(&mut set.stereo, k, *l);
                        }
                    });
                });
                // ---- Conversion parameters
                ui.group(|ui| {
                    ui.set_width(440.0);
                    ui.strong("Conversion parameters");
                    egui::Grid::new("vts_par").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Notes per measure");
                        ui.horizontal(|ui| {
                            for g in vts::GRIDS {
                                ui.radio_value(&mut set.params.grid, g, g.to_string());
                            }
                        });
                        ui.end_row();
                        ui.label("Scale");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut set.params.diatonic, false, "Chromatic").on_hover_text("All 12 notes, whatever the key (全音階)");
                            ui.radio_value(&mut set.params.diatonic, true, "Diatonic").on_hover_text("The key is guessed from the melody and the notes are put on its scale (調の音階)");
                        });
                        ui.end_row();
                        ui.label("Key range");
                        ui.horizontal(|ui| {
                            let (lo, hi) = set.range_of();
                            ui.label(egui::RichText::new(format!("{} ～ {}", label_note(lo), label_note(hi))).monospace());
                            if ui.button("Set").clicked() {
                                st.range_dlg = Some((set.range, set.custom.0, set.custom.1));
                            }
                        });
                        ui.end_row();
                    });
                    ui.separator();
                    ui.label(egui::RichText::new("Fine adjustment").strong());
                    let slider = |ui: &mut egui::Ui, name: &str, v: &mut u8, l: &str, r: &str| {
                        ui.horizontal(|ui| {
                            ui.add_sized([130.0, 18.0], egui::Label::new(name));
                            ui.label(l);
                            ui.add(egui::Slider::new(v, 0..=100).show_value(false));
                            ui.label(r);
                        });
                    };
                    slider(ui, "Sensitivity", &mut set.params.sensitivity, "Low", "High");
                    slider(ui, "Qualification", &mut set.params.qualification, "Long", "Short");
                    slider(ui, "Note-on delay comp.", &mut set.params.delay, "Zero", "1 meas.");
                });
            });
            ui.label(egui::RichText::new("The conversion is XGWorks NextGen's own (pitch tracking of the sung line); XGworks' VtsCore.dll is not used.").small().weak());
        });
        // ---- Key Range dialog
        if let Some((mut k, mut lo, mut hi)) = st.range_dlg {
            let mut done: Option<bool> = None;
            fixed_window(ctx, "vts_range", "Voice-to-score: Key range", [420.0, 340.0], |ui| {
                ui.label(egui::RichText::new("＊ The ranges are an estimate.").small());
                egui::Grid::new("vts_rng").num_columns(2).show(ui, |ui| {
                    for (i, r) in vts::RANGES.iter().enumerate() {
                        ui.radio_value(&mut k, i, r.0);
                        ui.label(egui::RichText::new(format!("{} - {}", label_note(r.1), label_note(r.2))).monospace());
                        ui.end_row();
                    }
                    ui.radio_value(&mut k, 6, "Custom");
                    ui.label(egui::RichText::new(format!("{} - {}", label_note(set.custom.0), label_note(set.custom.1))).monospace());
                    ui.end_row();
                });
                ui.add_enabled_ui(k == 6, |ui| {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut lo).range(vts::CUSTOM_MIN..=hi.saturating_sub(1)));
                            ui.label(note_name(lo));
                            ui.label("～");
                            ui.add(egui::DragValue::new(&mut hi).range(lo + 1..=vts::CUSTOM_MAX));
                            ui.label(note_name(hi));
                            if ui.button("↑ Enable").clicked() {
                                set.custom = (lo, hi);
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("   OK   ").clicked() {
                        done = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                });
            });
            st.range_dlg = match done {
                Some(true) => {
                    set.range = k;
                    None
                }
                Some(false) => None,
                None => Some((k, lo, hi)),
            };
        }
        if st.advice {
            let mut ok = false;
            fixed_window(ctx, "vts_advice", "Voice-to-score advice", [560.0, 380.0], |ui| {
                ui.strong("◆ How to sing");
                for l in [
                    "・ Please record according to the metronome and MIDI performance of other parts.",
                    "・ Singing lyrics is possible, but singing \"Eeh\" or \"Oh\" improves accuracy.",
                    "・ Sing loudly to suppress unclear intonation.",
                    "・ Sing alone and straight. Tremolo or choirs are not supported.",
                ] {
                    ui.label(l);
                }
                ui.strong("◆ Recording noise");
                for l in ["・ Loud noise decreases conversion accuracy.", "・ Use headphones to suppress the metronome and other MIDI performance."] {
                    ui.label(l);
                }
                ui.strong("◆ Other");
                for l in [
                    "・ Recording and song have to be the same tempo.",
                    "・ Changing the tempo after the recording affects MIDI and WAVE data.",
                    "・ Each note will last until the next one, except for the last.",
                ] {
                    ui.label(l);
                }
                ok = ui.button("   OK   ").clicked();
            });
            st.advice = !ok;
        }
        if st.help {
            let mut ok = false;
            fixed_window(ctx, "vts_help", "Voice-to-score: parameter description", [600.0, 400.0], |ui| {
                egui::Grid::new("vts_hlp").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    for (a, b) in [
                        ("◆ Notes per measure", "→ Determines the grid for note positions."),
                        ("◆ Scale", "→ Chromatic: every note; Diatonic: the notes of the key guessed from the melody."),
                        ("◆ Key range", "→ The range of keys the conversion shall pay attention to."),
                        ("◆ Sensitivity", "→ High: small pitch changes start new notes (more, shorter notes)."),
                        ("◆ Qualification", "→ The shortest note detected (Short: more notes)."),
                        ("◆ Note-on delay", "→ Moves each note earlier (0 … 1 measure) before it goes on the grid."),
                        ("◆ Replace output", "→ The blocks of the output track in the interval are replaced."),
                        ("◆ Pre-Listen", "→ Plays the chosen tracks from the WAVE block."),
                    ] {
                        ui.label(egui::RichText::new(a).strong());
                        ui.label(b);
                        ui.end_row();
                    }
                });
                ok = ui.button("   OK   ").clicked();
            });
            st.help = !ok;
        }
        self.vts_set = set;
        if convert {
            self.stop();
            self.vts_convert(&st);
        }
        if play {
            self.vts_listen(&st);
        }
        if stop || close {
            self.stop();
        }
        if open && !close {
            self.vts = Some(st);
        }
    }
}
