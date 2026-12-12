//! Plug-in ▸ Auto Arranger (AA.hlp): chords for the melody of the selected
//! blocks. The window as in XGworks — melody blocks, mood, Start, the
//! "Chord" row (the song's chord track in the range), the recommended chords
//! per 4 / 2 / 1 / ½ bar (click = assign, purple = assigned, right-click =
//! the other candidates), the original chords — and its settings dialog.
//! The chords are chosen by `xgworks_core::autoarr` (not XGworks' rules).

use super::{fixed_window, sub_window, xf_chord, App};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Stroke};
use xgworks_core::autoarr::{self, Arrangement, Chord, Key};

pub(super) struct AaState {
    /// The melody blocks: (track, start, end, label).
    blocks: Vec<(usize, u32, u32, String)>,
    mood: usize,
    /// Settings ▸ Chord events: true = update to the recommended chords,
    /// false = only extract the candidates.
    update: bool,
    /// Settings ▸ Key: the master track's Key Signature instead of the detected key.
    use_keysig: bool,
    settings: bool,
    result: Option<Arrangement>,
    /// The song's chords when the Auto Arranger opened.
    original: Vec<(u32, Chord)>,
    ppt: f32,
    x0: f32,
}

const PURPLE: Color32 = Color32::from_rgb(150, 60, 190);

impl App {
    fn aa_selected_blocks(&self) -> Vec<(usize, u32, u32, String)> {
        let bar = self.ppqn as u32 * 4;
        self.blk_sel
            .iter()
            .filter_map(|&(ti, bi)| {
                let t = self.edit.get(ti)?;
                let b = super::track_blocks(t, bar).get(bi)?.clone();
                let name = if b.name.is_empty() { t.name.clone() } else { b.name.clone() };
                Some((ti, b.start, b.end, format!("{} {} [{}]", self.track_number(ti), name, self.time_map().to_mbc(b.start).0)))
            })
            .collect()
    }

    pub(super) fn open_auto_arranger(&mut self) {
        let blocks = self.aa_selected_blocks();
        if blocks.is_empty() {
            self.status = "Auto Arranger: select the melody block(s) in the Track View first.".into();
            return;
        }
        let original = autoarr::song_chords(&self.edit, 0, u32::MAX);
        self.aa = Some(AaState { blocks, mood: 0, update: true, use_keysig: false, settings: false, result: None, original, ppt: 0.05, x0: 0.0 });
    }

    fn aa_key(&self, st: &AaState, mel: &[xgworks_core::EditNote]) -> Key {
        match (st.use_keysig, autoarr::key_signature(&self.edit)) {
            (true, Some(k)) => k,
            _ => autoarr::detect_key(mel),
        }
    }

    fn aa_run(&mut self, st: &mut AaState) {
        let notes: Vec<xgworks_core::EditNote> = st
            .blocks
            .iter()
            .flat_map(|&(ti, b, e, _)| self.edit.get(ti).into_iter().flat_map(move |t| t.notes.iter().filter(move |n| n.tick >= b && n.tick < e)).cloned())
            .collect();
        let mel = autoarr::melody(notes.iter(), self.ppqn as u32);
        if mel.is_empty() {
            self.status = "Auto Arranger: the blocks have no melody notes (32nd notes and longer).".into();
            return;
        }
        let key = self.aa_key(st, &mel);
        let Some(a) = autoarr::arrange(&mel, &self.time_map(), st.mood, key) else { return };
        if st.update {
            if let Some(m) = self.master_track() {
                self.tv_snapshot("Auto Arranger");
                let n = autoarr::write_chords(&mut self.edit, m, a.from, a.to, &a.chords, &key);
                self.song_edited();
                self.status = format!("Auto Arranger: {n} chord(s) in {}.", key.name());
            }
        } else {
            self.status = format!("Auto Arranger: candidates extracted ({}).", key.name());
        }
        st.result = Some(a);
    }

    /// The span [from, to) gets one chord on the chord track.
    fn aa_assign(&mut self, from: u32, to: u32, c: Chord, key: &Key) {
        let Some(m) = self.master_track() else { return };
        self.tv_snapshot("Auto Arranger: chord");
        autoarr::write_chords(&mut self.edit, m, from, to, &[(from, c)], key);
        self.song_edited();
    }

    pub(super) fn auto_arranger_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.aa.take() else { return };
        let mut run = false;
        let mut add_sel = false;
        let mut assign: Option<(u32, u32, Chord)> = None;
        let mut locate: Option<u32> = None;
        let has_keysig = autoarr::key_signature(&self.edit).is_some();
        let tm = self.time_map();
        let play = self.play_tick().map(|t| t as u32);
        let song = self.edit.clone();
        let open = sub_window(ctx, "auto_arranger", "Auto Arranger", [960.0, 330.0], |ui| {
            ui.horizontal(|ui| {
                let first = st.blocks.first().map(|b| b.3.clone()).unwrap_or_default();
                egui::ComboBox::from_id_source("aa_blocks").width(220.0).selected_text(if st.blocks.len() > 1 { format!("{first} (+{})", st.blocks.len() - 1) } else { first }).show_ui(ui, |ui| {
                    for b in &st.blocks {
                        ui.label(&b.3);
                    }
                });
                if ui.button("Add Selected Blocks").on_hover_text("Add the blocks selected in the Track View to the melody").clicked() {
                    add_sel = true;
                }
                ui.separator();
                ui.label("Mood");
                egui::ComboBox::from_id_source("aa_mood").width(200.0).selected_text(autoarr::MOODS[st.mood]).show_ui(ui, |ui| {
                    for (k, m) in autoarr::MOODS.iter().enumerate() {
                        ui.selectable_value(&mut st.mood, k, *m);
                    }
                });
                if ui.button(egui::RichText::new("Start").strong()).clicked() {
                    run = true;
                }
                if ui.button("Settings…").clicked() {
                    st.settings = true;
                }
                if let Some(a) = &st.result {
                    ui.separator();
                    ui.label(format!("Key: {}", a.key.name()));
                }
            });
            ui.label(egui::RichText::new("Accompaniment style: not made (XGworks' style files are encrypted); style blocks already in the song follow the chords.").small().weak());
            let Some(a) = st.result.clone() else {
                ui.add_space(20.0);
                ui.label("Choose a mood and click Start.");
                return;
            };
            // ---- the rows
            let head = 70.0;
            let row_h = 24.0;
            let rows = ["Chord", autoarr::LEVELS[0], autoarr::LEVELS[1], autoarr::LEVELS[2], autoarr::LEVELS[3], "Original"];
            let avail = ui.available_size();
            let (r, resp) = ui.allocate_exact_size(vec2(avail.x, 18.0 + row_h * rows.len() as f32 + 16.0), Sense::click_and_drag());
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, Color32::WHITE);
            let lx = r.left() + head;
            if resp.hovered() {
                let (wheel, ctrl) = ui.input(|i| (i.raw_scroll_delta, i.modifiers.ctrl || i.modifiers.command));
                if ctrl && wheel.y != 0.0 {
                    st.ppt = (st.ppt * if wheel.y > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(0.005, 0.5);
                } else {
                    st.x0 = (st.x0 - (wheel.y + wheel.x) / st.ppt).max(0.0);
                }
            }
            let (ppt, x0) = (st.ppt, st.x0);
            let x_of = move |t: u32| lx + ((t.saturating_sub(a.from)) as f32 - x0) * ppt;
            let ruler = Rect::from_min_size(pos2(lx, r.top()), vec2(r.width() - head, 18.0));
            p.rect_filled(ruler, 0.0, Color32::from_gray(225));
            // bars
            let mut b = a.from;
            while b < a.to {
                let x = x_of(b);
                if x > r.right() {
                    break;
                }
                if x >= lx {
                    p.vline(x, ruler.top()..=r.bottom() - 16.0, Stroke::new(1.0_f32, Color32::from_gray(200)));
                    p.text(pos2(x + 2.0, ruler.center().y), egui::Align2::LEFT_CENTER, tm.to_mbc(b).0.to_string(), egui::FontId::proportional(11.0), Color32::BLACK);
                }
                b += tm.bar_len(b).max(1);
            }
            if resp.clicked() {
                if let Some(pt) = resp.interact_pointer_pos().filter(|pt| ruler.contains(*pt)) {
                    locate = Some(a.from + ((pt.x - lx) / ppt + x0).max(0.0) as u32);
                }
            }
            let song_ch = autoarr::song_chords(&song, a.from, a.to);
            let at_from = autoarr::chord_at(&song, a.from);
            // the chord row: the song's chords in the range
            let mut chord_row: Vec<(u32, u32, Chord)> = Vec::new();
            let mut cur: Vec<(u32, Chord)> = Vec::new();
            if let (Some(c), false) = (at_from, song_ch.first().is_some_and(|x| x.0 == a.from)) {
                cur.push((a.from, c));
            }
            cur.extend(song_ch.iter().copied());
            for (k, &(t, c)) in cur.iter().enumerate() {
                chord_row.push((t, cur.get(k + 1).map_or(a.to, |n| n.0), c));
            }
            let assigned = |from: u32, to: u32, c: Chord| -> bool {
                let inside: Vec<&(u32, Chord)> = cur.iter().filter(|x| x.0 >= from && x.0 < to).collect();
                let before = cur.iter().rev().find(|x| x.0 <= from).map(|x| x.1);
                before == Some(c) && inside.iter().all(|x| x.1 == c)
            };
            let name = |c: &Chord| xf_chord(&c.xf_data(&a.key)).unwrap_or_default();
            let mut block = |ui: &mut egui::Ui, row: usize, from: u32, to: u32, c: Chord, fill: Color32, others: &[(Chord, f32)], id: (usize, u32)| {
                let y = ruler.bottom() + row as f32 * row_h;
                let (x1, x2) = (x_of(from).max(lx), x_of(to).min(r.right()));
                if x2 <= x1 + 1.0 {
                    return;
                }
                let br = Rect::from_min_max(pos2(x1 + 1.0, y + 2.0), pos2(x2 - 1.0, y + row_h - 2.0));
                p.rect_filled(br, 3.0, fill);
                p.rect_stroke(br, 3.0, Stroke::new(1.0_f32, Color32::from_gray(90)));
                let txt = if fill == PURPLE { Color32::WHITE } else { Color32::BLACK };
                p.text(pos2(br.left() + 4.0, br.center().y), egui::Align2::LEFT_CENTER, name(&c), egui::FontId::proportional(12.0), txt);
                if row == 0 {
                    return;
                }
                let resp = ui.interact(br, ui.id().with(("aa_blk", id)), Sense::click()).on_hover_text(name(&c));
                if resp.clicked() {
                    assign = Some((from, to, c));
                }
                if others.len() > 1 {
                    resp.context_menu(|ui| {
                        for (o, s) in others {
                            if ui.button(format!("{}   ({:+.2})", name(o), s)).clicked() {
                                assign = Some((from, to, *o));
                                ui.close_menu();
                            }
                        }
                    });
                }
            };
            for (k, l) in rows.iter().enumerate() {
                let y = ruler.bottom() + k as f32 * row_h;
                p.hline(r.left()..=r.right(), y + row_h, Stroke::new(1.0_f32, Color32::from_gray(215)));
                p.text(pos2(r.left() + 4.0, y + row_h / 2.0), egui::Align2::LEFT_CENTER, *l, egui::FontId::proportional(12.0), Color32::BLACK);
            }
            for &(f, t, c) in &chord_row {
                block(ui, 0, f, t, c, Color32::from_rgb(255, 230, 160), &[], (0, f));
            }
            for (li, spans) in a.levels.iter().enumerate() {
                for s in spans {
                    let shown = s.chords.iter().find(|x| assigned(s.from, s.to, x.0)).map(|x| x.0).unwrap_or(s.chords[0].0);
                    let fill = if assigned(s.from, s.to, shown) { PURPLE } else { Color32::from_rgb(190, 215, 250) };
                    block(ui, li + 1, s.from, s.to, shown, fill, &s.chords, (li + 1, s.from));
                }
            }
            let orig: Vec<(u32, Chord)> = st.original.iter().copied().filter(|x| x.0 < a.to).collect();
            for (k, &(t, c)) in orig.iter().enumerate() {
                let end = orig.get(k + 1).map_or(a.to, |n| n.0);
                if end <= a.from {
                    continue;
                }
                block(ui, 5, t.max(a.from), end, c, Color32::from_gray(230), &[], (5, t));
            }
            if let Some(t) = play {
                let x = x_of(t);
                if x >= lx && x <= r.right() {
                    p.vline(x, ruler.top()..=r.bottom() - 16.0, Stroke::new(1.5_f32, Color32::RED));
                }
            }
            ui.label(egui::RichText::new("Click a block = its chord on the chord track (purple = assigned); right-click = other candidates; click the bar numbers = song position; wheel = scroll, Ctrl+wheel = zoom.").small());
        });
        // ---- settings
        if st.settings {
            let mut close = false;
            fixed_window(ctx, "aa_settings", "Auto Arranger Settings", [380.0, 250.0], |ui| {
                ui.label(egui::RichText::new("Chord events").strong());
                ui.radio_value(&mut st.update, true, "Update to the recommended chords");
                ui.radio_value(&mut st.update, false, "Only extract chord candidates");
                ui.label(egui::RichText::new("Key for the chords").strong());
                ui.radio_value(&mut st.use_keysig, false, "Follow the detected key");
                ui.add_enabled_ui(has_keysig, |ui| {
                    ui.radio_value(&mut st.use_keysig, true, "Follow the Key Signature in the master track");
                });
                ui.label(egui::RichText::new("Style blocks, start tempo and intro / ending: not available (no style files).").small().weak());
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        close = true;
                    }
                });
            });
            if close {
                st.settings = false;
            }
            if !has_keysig {
                st.use_keysig = false;
            }
        }
        if add_sel {
            for b in self.aa_selected_blocks() {
                if !st.blocks.iter().any(|x| x.0 == b.0 && x.1 == b.1) {
                    st.blocks.push(b);
                }
            }
        }
        if run {
            self.aa_run(&mut st);
        }
        if let (Some((f, t, c)), Some(a)) = (assign, st.result.clone()) {
            self.aa_assign(f, t, c, &a.key);
        }
        if let Some(t) = locate {
            self.locate(t);
        }
        if open {
            self.aa = Some(st);
        }
        if self.playing {
            ctx.request_repaint();
        }
    }
}
