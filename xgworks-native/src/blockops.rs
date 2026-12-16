//! Edit menu block commands (Menu.hlp "編集"): Create Block, Block Repeat,
//! Block Move, Create Link Block, Rename Block — dialogs laid out like the
//! original's (positions as measure / beat / clock), all undo-able.
//! A link block shares the data of its real block (`xgworks_core::links`).

use super::{App, ClipBlock};
use eframe::egui;

pub enum BlockDlg {
    Create { track: usize, start: [u32; 3], end: [u32; 3] },
    Repeat { from: [u32; 3], to: [u32; 3], at: [u32; 3], count: u32 },
    Move { absolute: bool, pos: [u32; 3], amount: i32 },
    Rename { ti: usize, bi: usize, name: String },
    /// Chord Repeat: the chords in from..to copied to `at`, `count` times.
    ChordRepeat { from: [u32; 3], to: [u32; 3], at: [u32; 3], count: u32 },
    /// Repeat Style Block: the style blocks starting in from..to copied to `at`, `count` times.
    StyleRepeat { from: [u32; 3], to: [u32; 3], at: [u32; 3], count: u32 },
    /// The block's Properties (block pop-up menu): name, start, end; its
    /// type and a link's parent block shown.
    Props { ti: usize, bi: usize, name: String, start: [u32; 3], end: [u32; 3] },
}

fn loc(ui: &mut egui::Ui, label: &str, v: &mut [u32; 3]) {
    ui.label(label);
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut v[0]).range(1..=9999));
        ui.label(":");
        ui.add(egui::DragValue::new(&mut v[1]).range(1..=32));
        ui.label(":");
        ui.add(egui::DragValue::new(&mut v[2]).range(0..=1919));
    });
}

impl App {
    pub(super) fn mbc(&self, t: u32) -> [u32; 3] {
        let (m, b, c) = self.time_map().to_mbc(t);
        [m, b, c]
    }

    fn tick_of(&self, v: [u32; 3]) -> u32 {
        self.time_map().from_mbc(v[0], v[1], v[2])
    }

    /// Edit menu entries (inside the Edit menu).
    pub(super) fn block_menu(&mut self, ui: &mut egui::Ui) {
        let has = !self.edit.is_empty();
        let sel = !self.blk_sel.is_empty();
        let bar = self.time_map().bar_len(0);
        if ui.add_enabled(has, egui::Button::new("Create Block…")).clicked() {
            let num = self.visible_tracks().iter().position(|&v| v == self.sel_track).map_or(1, |k| k + 1);
            let s = self.cur_tick();
            self.block_dlg = Some(BlockDlg::Create { track: num, start: self.mbc(s / bar * bar), end: self.mbc(s / bar * bar + bar * 4) });
            ui.close_menu();
        }
        if ui.add_enabled(has, egui::Button::new("Repeat Block…")).clicked() {
            let (s, e) = if self.loc_r > self.loc_l { (self.loc_l, self.loc_r) } else { (0, bar * 4) };
            self.block_dlg = Some(BlockDlg::Repeat { from: self.mbc(s), to: self.mbc(e), at: self.mbc(e), count: 1 });
            ui.close_menu();
        }
        if ui.add_enabled(sel, egui::Button::new("Move Block…")).clicked() {
            let first = self.blk_sel.iter().map(|&(ti, bi)| self.edit[ti].blocks[bi].start).min().unwrap_or(0);
            self.block_dlg = Some(BlockDlg::Move { absolute: true, pos: self.mbc(first), amount: 0 });
            ui.close_menu();
        }
        if ui.add_enabled(sel, egui::Button::new("Create Link Block")).on_hover_text("A link block of each selected block right after it: no data of its own, it always plays the real block").clicked() {
            self.link_blocks();
            ui.close_menu();
        }
        let links = self.blk_sel.iter().any(|&(ti, bi)| self.edit.get(ti).and_then(|t| t.blocks.get(bi)).is_some_and(|b| b.link.is_some()));
        if ui.add_enabled(links, egui::Button::new("Realize Block")).on_hover_text("The selected link block(s) become real blocks with their own data").clicked() {
            self.realize_blocks();
            ui.close_menu();
        }
        if ui.add_enabled(links && self.blk_sel.len() == 1, egui::Button::new("Select Link Source")).on_hover_text("Selects the real block the link plays (edit that one)").clicked() {
            let (ti, bi) = self.blk_sel[0];
            if let Some((rt, rb)) = self.edit[ti].blocks[bi].link.as_ref().and_then(|l| xgworks_core::links::find_real(&self.edit, l.src)) {
                self.blk_sel = vec![(rt, rb)];
                self.sel_track = rt;
                self.status = format!("Link source: \"{}\" on track {}.", self.edit[rt].blocks[rb].name, self.track_number(rt));
            }
            ui.close_menu();
        }
        if ui.add_enabled(self.blk_sel.len() == 1, egui::Button::new("Rename Block…")).clicked() {
            let (ti, bi) = self.blk_sel[0];
            self.block_dlg = Some(BlockDlg::Rename { ti, bi, name: self.edit[ti].blocks[bi].name.clone() });
            ui.close_menu();
        }
    }

    /// Setup ▸ Block Color Setup… (dialog "Block Color Setup", Menu.hlp): the
    /// Track View's block colour for each MIDI channel, one of 8.
    pub(super) fn block_color_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut cols) = self.block_color_dlg else { return };
        let mut act = 0; // 1 OK, 2 Cancel
        // 228 x 169 dialog units
        let open = super::fixed_window(ctx, "block_colors", "Block Color Setup", [342.0, 275.0], |ui| {
            crate::pluginwin::dialog(ui, |ui| {
                ui.horizontal_top(|ui| {
                    for half in 0..2 {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 7.0;
                            for ch in half * 8..half * 8 + 8 {
                                ui.horizontal(|ui| {
                                    ui.add_sized([34.0, 20.0], egui::Label::new(format!("Ch{}:", ch + 1)));
                                    color_combo(ui, ch, &mut cols[ch]);
                                });
                            }
                        });
                        ui.add_space(10.0);
                    }
                    ui.vertical(|ui| {
                        let b = |t: &str| egui::Button::new(t).min_size(egui::vec2(75.0, 23.0));
                        if ui.add(b("OK")).clicked() {
                            act = 1;
                        }
                        if ui.add(b("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            act = 2;
                        }
                    });
                });
            });
        });
        match act {
            1 => {
                self.block_colors = cols;
                self.block_color_dlg = None;
            }
            2 => self.block_color_dlg = None,
            _ => self.block_color_dlg = open.then_some(cols),
        }
    }

    /// Setup ▸ Style Block Color Setup… (dialog "Style Block Color Setup",
    /// 174 × 155 dialog units, Menu.hlp): the style blocks' colour for each
    /// section group, one of the 8 block colours.
    pub(super) fn style_color_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut cols) = self.style_color_dlg else { return };
        let mut act = 0; // 1 OK, 2 Cancel
        let open = super::fixed_window(ctx, "style_colors", "Style Block Color Setup", [261.0, 252.0], |ui| {
            crate::pluginwin::dialog(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 17.0;
                        for (k, g) in super::STYLE_GROUPS.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_sized([50.0, 20.0], egui::Label::new(*g));
                                color_combo(ui, 100 + k, &mut cols[k]);
                            });
                        }
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        let b = |t: &str| egui::Button::new(t).min_size(egui::vec2(75.0, 23.0));
                        if ui.add(b("OK")).clicked() {
                            act = 1;
                        }
                        ui.add_space(6.0);
                        if ui.add(b("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            act = 2;
                        }
                    });
                });
            });
        });
        match act {
            1 => {
                self.style_colors = cols;
                self.style_color_dlg = None;
            }
            2 => self.style_color_dlg = None,
            _ => self.style_color_dlg = open.then_some(cols),
        }
    }

    /// Edit ▸ Repeat Chord… (after Insert Chord, as in the original).
    pub(super) fn repeat_chord_item(&mut self, ui: &mut egui::Ui) {
        let bar = self.time_map().bar_len(0);
        if ui.add_enabled(!self.edit.is_empty(), egui::Button::new("Repeat Chord…")).clicked() {
            let (s, e) = if self.loc_r > self.loc_l { (self.loc_l, self.loc_r) } else { (0, bar * 4) };
            self.block_dlg = Some(BlockDlg::ChordRepeat { from: self.mbc(s), to: self.mbc(e), at: self.mbc(e), count: 1 });
            ui.close_menu();
        }
    }

    /// Create Link Block: a link of each selected block right after it.
    pub(super) fn link_blocks(&mut self) {
        self.tv_snapshot("Create Link Block");
        let mut sel = self.blk_sel.clone();
        sel.sort_by(|a, b| b.cmp(a));
        let mut n = 0;
        let mut new_sel = Vec::new();
        for (ti, bi) in sel {
            let Some(b) = self.edit.get(ti).and_then(|t| t.blocks.get(bi)) else { continue };
            let at = b.end.max(b.start + 1);
            if let Some(k) = xgworks_core::links::make_link(&mut self.edit, ti, bi, ti, at) {
                new_sel.push((ti, k));
                n += 1;
            }
        }
        self.blk_sel = new_sel;
        self.song_edited();
        self.status = format!("{n} link block(s) created.");
    }

    /// Realize: the selected link blocks keep their data as real blocks.
    pub(super) fn realize_blocks(&mut self) {
        self.tv_snapshot("Realize Block");
        let mut n = 0;
        for &(ti, bi) in &self.blk_sel.clone() {
            if self.edit.get(ti).and_then(|t| t.blocks.get(bi)).is_some_and(|b| b.link.is_some()) {
                xgworks_core::links::realize(&mut self.edit[ti], bi);
                n += 1;
            }
        }
        self.song_edited();
        self.status = format!("{n} link block(s) realized.");
    }

    /// The open block dialog (own window).
    pub(super) fn block_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.block_dlg.take() else { return };
        let title = match d {
            BlockDlg::Create { .. } => "Create Block",
            // the original's captions (dialogs "Create Block", "Repeat", "Move Block")
            BlockDlg::Repeat { .. } => "Repeat",
            BlockDlg::Move { .. } => "Move Block",
            BlockDlg::Rename { .. } => "Rename Block",
            BlockDlg::ChordRepeat { .. } | BlockDlg::StyleRepeat { .. } => "Repeat",
            BlockDlg::Props { .. } => "Block Properties",
        };
        // the block's type and a link's parent (Track.hlp)
        let (btype, parent) = match &d {
            BlockDlg::Props { ti, bi, .. } => {
                let b = self.edit.get(*ti).and_then(|t| t.blocks.get(*bi));
                let wave = self.edit.get(*ti).is_some_and(|t| t.track_type() == 2);
                let parent = b.and_then(|b| b.link.as_ref()).and_then(|l| xgworks_core::links::find_real(&self.edit, l.src)).map(|(rt, rb)| {
                    let n = &self.edit[rt].blocks[rb].name;
                    format!("{} (track {})", if n.is_empty() { "-" } else { n }, self.track_number(rt))
                });
                let t = if b.is_some_and(|b| b.link.is_some()) { "Link Block" } else if wave { "Wave Block" } else { "Sequence Block" };
                (t.to_string(), parent.unwrap_or_else(|| "-".into()))
            }
            _ => (String::new(), String::new()),
        };
        let mut act = 0; // 1 ok, 2 apply (keep open), 3 cancel
        let ntracks = self.visible_tracks().len() as u32 + 30;
        let open = super::sub_window(ctx, ("block_dlg", title), title, [380.0, 260.0], |ui| {
            egui::Grid::new("blk").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                match &mut d {
                    BlockDlg::Create { track, start, end } => {
                        ui.label("Track");
                        ui.add(egui::DragValue::new(track).range(1..=ntracks));
                        ui.end_row();
                        ui.label("Type");
                        ui.label("MIDI");
                        ui.end_row();
                        loc(ui, "Start", start);
                        ui.end_row();
                        loc(ui, "End", end);
                        ui.end_row();
                    }
                    BlockDlg::Repeat { from, to, at, count } | BlockDlg::ChordRepeat { from, to, at, count } | BlockDlg::StyleRepeat { from, to, at, count } => {
                        loc(ui, "Copy from", from);
                        ui.end_row();
                        loc(ui, "Copy to", to);
                        ui.end_row();
                        loc(ui, "Insert at", at);
                        ui.end_row();
                        ui.label("Times");
                        ui.add(egui::DragValue::new(count).range(1..=999));
                        ui.end_row();
                    }
                    BlockDlg::Move { absolute, pos, amount } => {
                        ui.radio_value(absolute, true, "To position");
                        ui.horizontal(|ui| {
                            ui.add_enabled(*absolute, egui::DragValue::new(&mut pos[0]).range(1..=9999));
                            ui.add_enabled(*absolute, egui::DragValue::new(&mut pos[1]).range(1..=32));
                            ui.add_enabled(*absolute, egui::DragValue::new(&mut pos[2]).range(0..=1919));
                        });
                        ui.end_row();
                        ui.radio_value(absolute, false, "By (clocks)");
                        ui.add_enabled(!*absolute, egui::DragValue::new(amount).range(-999_999..=999_999));
                        ui.end_row();
                    }
                    BlockDlg::Props { name, start, end, .. } => {
                        ui.label("Block name");
                        ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                        ui.end_row();
                        loc(ui, "Start", start);
                        ui.end_row();
                        loc(ui, "End", end);
                        ui.end_row();
                        ui.label("Block type");
                        ui.label(&btype);
                        ui.end_row();
                        ui.label("Parent block");
                        ui.label(&parent);
                        ui.end_row();
                    }
                    BlockDlg::Rename { name, .. } => {
                        ui.label("Block name");
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(200.0));
                        r.request_focus();
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            act = 1;
                        }
                        ui.end_row();
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(egui::RichText::new("  OK  ").strong()).clicked() {
                    act = 1;
                }
                if matches!(d, BlockDlg::Move { .. } | BlockDlg::Props { .. }) && ui.button("Update").on_hover_text("Move and keep the dialog open").clicked() {
                    act = 2;
                }
                if ui.button("Cancel").clicked() {
                    act = 3;
                }
            });
        });
        if act == 1 || act == 2 {
            self.run_block_dlg(&d);
        }
        if open && (act == 0 || act == 2) {
            self.block_dlg = Some(d);
        }
    }

    fn run_block_dlg(&mut self, d: &BlockDlg) {
        match d {
            BlockDlg::Create { track, start, end } => {
                let (s, e) = (self.tick_of(*start), self.tick_of(*end));
                if e <= s {
                    self.status = "The end must be after the start.".into();
                    return;
                }
                self.tv_snapshot("New Block");
                let vis = self.visible_tracks();
                let ti = match vis.get(*track as usize - 1) {
                    Some(&ti) => ti,
                    None => {
                        // a pool row: new track on the row's channel
                        let ch = ((*track - 1) % 16) as u8;
                        self.edit.push(xgworks_core::EditTrack { channel: ch, ..Default::default() });
                        self.edit.len() - 1
                    }
                };
                self.materialize_blocks(ti);
                let t = &mut self.edit[ti];
                t.blocks.push(xgworks_core::EditBlock { name: String::new(), start: s, end: e, raw: Vec::new(), uid: 0, link: None });
                t.blocks.sort_by_key(|b| b.start);
                self.song_edited();
                self.status = format!("Block created on track {track}.");
            }
            BlockDlg::Repeat { from, to, at, count } => {
                let (s, e, a) = (self.tick_of(*from), self.tick_of(*to), self.tick_of(*at));
                if e <= s {
                    self.status = "Copy to must be after Copy from.".into();
                    return;
                }
                self.tv_snapshot("Repeat Block");
                let mut n = 0;
                for ti in self.visible_tracks() {
                    self.materialize_blocks(ti);
                    let clips: Vec<ClipBlock> = (0..self.edit[ti].blocks.len())
                        .filter(|&bi| {
                            let b = &self.edit[ti].blocks[bi];
                            b.start >= s && b.end.max(b.start) <= e
                        })
                        .map(|bi| ClipBlock::take(&self.edit[ti], bi, s, ti).as_copy())
                        .collect();
                    for k in 0..*count {
                        for c in &clips {
                            c.paste(&mut self.edit[ti], a + k * (e - s));
                            n += 1;
                        }
                    }
                }
                self.blk_sel.clear();
                self.song_edited();
                self.status = format!("{n} block copies made.");
            }
            BlockDlg::Move { absolute, pos, amount } => {
                if self.blk_sel.is_empty() {
                    return;
                }
                let first = self.blk_sel.iter().map(|&(ti, bi)| self.edit[ti].blocks[bi].start).min().unwrap_or(0) as i64;
                let delta = if *absolute { self.tick_of(*pos) as i64 - first } else { *amount as i64 };
                if delta == 0 {
                    return;
                }
                self.tv_snapshot("Move Block");
                let mut sel = std::mem::take(&mut self.blk_sel);
                sel.sort_by(|a, b| b.cmp(a));
                // each block relative to its own start, pasted at start + delta
                let clips: Vec<(u32, ClipBlock)> = sel
                    .iter()
                    .map(|&(ti, bi)| {
                        let st = self.edit[ti].blocks[bi].start;
                        (st, ClipBlock::take(&self.edit[ti], bi, st, ti))
                    })
                    .collect();
                for &(ti, bi) in &sel {
                    ClipBlock::remove(&mut self.edit[ti], bi);
                }
                for (st, c) in &clips {
                    let ti = c.track;
                    let to = (*st as i64 + delta).max(0) as u32;
                    let bi = c.paste(&mut self.edit[ti], to);
                    self.blk_sel.push((ti, bi));
                }
                self.song_edited();
                self.status = format!("{} block(s) moved.", clips.len());
            }
            BlockDlg::StyleRepeat { from, to, at, count } => {
                let (s, e, a) = (self.tick_of(*from), self.tick_of(*to), self.tick_of(*at));
                if e <= s {
                    return;
                }
                let n = self.style_repeat(s, e, a, *count);
                self.status = if n == 0 { "No style blocks start in that range.".into() } else { format!("{n} style block(s) copied {count}×.") };
            }
            BlockDlg::ChordRepeat { from, to, at, count } => {
                let (s, e, a) = (self.tick_of(*from), self.tick_of(*to), self.tick_of(*at));
                let Some(m) = self.master_track() else { return };
                if e <= s {
                    return;
                }
                let chords: Vec<(u32, Vec<u8>)> = self
                    .chord_list()
                    .iter()
                    .filter(|c| c.0 >= s && c.0 < e)
                    .filter_map(|c| match &self.edit[c.1].others[c.2] {
                        xgworks_core::Event::Meta { data, .. } => Some((c.0 - s, data.clone())),
                        _ => None,
                    })
                    .collect();
                if chords.is_empty() {
                    self.status = "No chords in that range.".into();
                    return;
                }
                self.tv_snapshot("Repeat Chord");
                for k in 0..*count {
                    for (rel, d) in &chords {
                        self.edit[m].others.push(xgworks_core::Event::Meta { t: a + k * (e - s) + rel, mtype: 0x7F, data: d.clone() });
                    }
                }
                self.song_edited();
                self.status = format!("{} chords copied {count}×.", chords.len());
            }
            BlockDlg::Props { ti, bi, name, start, end } => {
                let (ti, bi) = (*ti, *bi);
                if !self.edit.get(ti).is_some_and(|t| bi < t.blocks.len()) {
                    return;
                }
                let (s, e) = (self.tick_of(*start), self.tick_of(*end));
                let b = self.edit[ti].blocks[bi].clone();
                if e <= s {
                    self.status = "The end must be after the start.".into();
                    return;
                }
                if (b.name.as_str(), b.start, b.end) == (name.as_str(), s, e) {
                    return;
                }
                self.tv_snapshot("Block Properties");
                // a new start moves the block with its data; the end is its length
                if s != b.start {
                    let c = ClipBlock::take(&self.edit[ti], bi, b.start, ti);
                    ClipBlock::remove(&mut self.edit[ti], bi);
                    let k = c.paste(&mut self.edit[ti], s);
                    self.edit[ti].blocks[k].end = e;
                    self.edit[ti].blocks[k].name = name.clone();
                    if let Some(BlockDlg::Props { bi: dbi, .. }) = &mut self.block_dlg {
                        *dbi = k;
                    }
                    self.blk_sel = vec![(ti, k)];
                } else {
                    self.edit[ti].blocks[bi].end = e;
                    self.edit[ti].blocks[bi].name = name.clone();
                }
                self.song_edited();
            }
            BlockDlg::Rename { ti, bi, name } => {
                if self.edit.get(*ti).is_some_and(|t| *bi < t.blocks.len()) {
                    self.tv_snapshot("Rename block");
                    self.edit[*ti].blocks[*bi].name = name.clone();
                }
                self.song_edited();
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    #[ignore] // needs the sample song: cargo test -- --ignored block_commands
    fn block_commands() {
        let Ok(bytes) = std::fs::read(r"F:\rea\A Dream of a Dream.XWS") else { return };
        let mut app = App::new();
        app.load(&bytes, "dream.xws");
        let notes = |a: &App| a.edit.iter().map(|t| t.notes.len()).sum::<usize>();
        let n0 = notes(&app);
        // repeat the whole song (blocks fully inside the range) to bar 80, twice
        let d = BlockDlg::Repeat { from: [1, 1, 0], to: [76, 1, 0], at: [80, 1, 0], count: 2 };
        app.run_block_dlg(&d);
        let n1 = notes(&app);
        assert!(n1 > n0, "{n0} -> {n1}");
        // undo restores
        app.tv_undo_redo(true);
        assert_eq!(notes(&app), n0);
        // move the bass block by one beat, then rename it
        let ti = app.edit.iter().position(|t| t.name == "Bass").unwrap();
        app.materialize_blocks(ti);
        let bi = app.edit[ti].blocks.iter().position(|b| b.name == "Bass").unwrap();
        let st = app.edit[ti].blocks[bi].start;
        let blocks = app.edit[ti].blocks.clone();
        let first_note = app.edit[ti].notes.iter().filter(|n| super::super::block_owner(&blocks, n.tick) == bi).map(|n| n.tick).min().unwrap_or(st);
        app.blk_sel = vec![(ti, bi)];
        app.run_block_dlg(&BlockDlg::Move { absolute: false, pos: [1, 1, 0], amount: 480 });
        let (ti2, bi2) = app.blk_sel[0];
        assert_eq!(app.edit[ti2].blocks[bi2].start, st + 480);
        let ticks: Vec<u32> = app.edit[ti2].notes.iter().map(|n| n.tick).take(8).collect();
        let bl: Vec<(String, u32, u32)> = app.edit[ti2].blocks.iter().map(|b| (b.name.clone(), b.start, b.end)).collect();
        assert!(app.edit[ti2].notes.iter().any(|n| n.tick == first_note + 480), "bi {bi} st {st} first {first_note} ticks {ticks:?} blocks {bl:?} before {blocks:?}");
        app.run_block_dlg(&BlockDlg::Rename { ti: ti2, bi: bi2, name: "Bass A".into() });
        assert_eq!(app.edit[ti2].blocks[bi2].name, "Bass A");
    }
}

/// A drop-down of the 8 block colours, each shown as a swatch (the
/// original's owner-drawn combo boxes).
fn color_combo(ui: &mut egui::Ui, ch: usize, c: &mut u8) {
    let swatch = |ui: &egui::Ui, r: egui::Rect, k: u8| {
        ui.painter().rect_filled(r.shrink2(egui::vec2(4.0, 3.0)), 0.0, crate::icons::BLOCK_COLORS[k as usize & 7]);
        ui.painter().rect_stroke(r.shrink2(egui::vec2(4.0, 3.0)), 0.0, egui::Stroke::new(1.0_f32, egui::Color32::BLACK));
    };
    let resp = egui::ComboBox::from_id_source(("block_color", ch)).width(60.0).selected_text("").show_ui(ui, |ui| {
        for k in 0..8u8 {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(60.0, 18.0), egui::Sense::click());
            if *c == k {
                ui.painter().rect_filled(r, 0.0, egui::Color32::from_rgb(0, 0, 0x80));
            }
            swatch(ui, r, k);
            if resp.clicked() {
                *c = k;
                ui.close_menu();
            }
        }
    });
    let r = resp.response.rect;
    swatch(ui, egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 18.0, r.bottom())), *c);
}
