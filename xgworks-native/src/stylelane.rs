//! Style track (Track.hlp "スタイルブロックセクションでの操作"): the song's
//! style blocks in the S lane, edited as the original does it — with the
//! data the song (or the style clipboard) already holds, since new styles
//! would come from XGworks' encrypted .STX files, which are not read.
//!
//! Arrow: click = select (Ctrl toggles, Shift = the range), frame on an
//! empty place = select inside, drag = move by bars, double-click =
//! Properties, click on an empty place = the paste line (bar). Pencil:
//! drag a block = its end (bars); click / drag on an empty place = a menu
//! of the sections the song holds → a new block. Eraser = delete,
//! Scissors = split at the bar, Bond = click the first, then the last block
//! (Shift = all between) → one block of the first's style. Right-click a
//! block: Copy, Delete, Expand to MIDI Tracks, Replace Section, Properties;
//! an empty place: the tools, Paste, Properties of the Style track; the
//! "S" header: Copy, Paste, Clear, Select All, Properties (double-click =
//! Select All). Ctrl+X / C / V / A and Del work on the selected blocks.

use super::{App, TvTool};
use eframe::egui::{self, Color32};
use xgworks_core::listev::TimeMap;
use xgworks_core::style::{self, s4st, StyleBlock};

/// The part names of channels 9–16 (Track.hlp, Style track properties).
pub const PARTS: [&str; 8] = ["Rhythm1", "Rhythm2", "Bass", "Chord1", "Chord2", "Pad", "Phrase1", "Phrase2"];

#[derive(Clone)]
pub enum StyleDrag {
    /// Move the selection: (index, start, end) when the drag began.
    Move { orig: Vec<(usize, u32, u32)>, from: u32 },
    Resize { i: usize },
    Frame { from: egui::Pos2, cur: egui::Pos2 },
    /// Pencil on an empty place: the bars for a new block.
    Create { from: u32, cur: u32 },
}

/// The style block Properties dialog.
#[derive(Clone)]
pub struct StyleBlkDlg {
    pub i: usize,
    pub tempo_on: bool,
    pub start: [u32; 3],
    pub end: [u32; 3],
    pub mute: [bool; 16],
}

/// The Style track Properties dialog.
#[derive(Clone)]
pub struct StyleTrkDlg {
    pub name: String,
    pub port: [u8; 16],
    pub trans: [i8; 16],
    pub solo: [bool; 16],
    pub mute: [bool; 16],
    pub setup: bool,
    pub tempo: bool,
    pub ofs: i8,
}

/// What the lane's pop-up menu is for.
#[derive(Clone, Copy)]
pub enum StyleMenu {
    Block(usize),
    Empty(u32),
    Header,
    /// Pencil: the sections to make a block of, over these ticks.
    Create(u32, Option<u32>),
}

impl App {
    /// The track holding the song's style blocks (the master track).
    fn style_host(&self) -> Option<usize> {
        self.master_track()
    }

    pub(super) fn styles(&self) -> &[StyleBlock] {
        self.style_host().map_or(&[], |m| &self.edit[m].styles[..])
    }

    fn styles_mut(&mut self) -> Option<&mut Vec<StyleBlock>> {
        let m = self.style_host()?;
        Some(&mut self.edit[m].styles)
    }

    /// The block's end as it plays (up to the next block).
    fn style_stop(&self, i: usize) -> u32 {
        let v = self.styles();
        v.get(i).map_or(0, |s| v.get(i + 1).map_or(s.end, |n| n.start.min(s.end)).max(s.start))
    }

    /// Re-sort after an edit; the selection follows the blocks.
    fn style_sorted(&mut self, sel: Vec<usize>) {
        let Some(v) = self.styles_mut() else { return };
        let mut tagged: Vec<(StyleBlock, bool)> = v.drain(..).enumerate().map(|(k, s)| (s, sel.contains(&k))).collect();
        tagged.sort_by_key(|x| x.0.start);
        let new_sel = tagged.iter().enumerate().filter(|x| x.1 .1).map(|x| x.0).collect();
        *v = tagged.into_iter().map(|x| x.0).collect();
        self.style_sel = new_sel;
        self.song_edited();
    }

    /// Sections the song (and the style clipboard) hold: one block of each
    /// style / section, the template for new blocks and Replace Section.
    fn style_templates(&self) -> Vec<StyleBlock> {
        let mut out: Vec<StyleBlock> = Vec::new();
        for s in self.styles().iter().chain(self.style_clip.iter()) {
            if !out.iter().any(|o| o.style == s.style && o.section == s.section) {
                out.push(s.clone());
            }
        }
        out.sort_by(|a, b| (&a.style, &a.section).cmp(&(&b.style, &b.section)));
        out
    }

    /// Input on the S lane and its header; draws the blocks.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn style_lane(&mut self, ui: &egui::Ui, lane: egui::Rect, hdr: egui::Rect, area: egui::Rect, x_of: &dyn Fn(u32) -> f32, tick_of: &dyn Fn(f32) -> u32) {
        let tm = self.time_map();
        let ctx = ui.ctx().clone();
        // ---- draw
        let sp = ui.painter_at(lane);
        let n = self.styles().len();
        let rects: Vec<egui::Rect> = (0..n)
            .map(|i| {
                let (x0, x1) = (x_of(self.styles()[i].start), x_of(self.style_stop(i)));
                egui::Rect::from_min_max(egui::pos2(x0, lane.top() + 1.0), egui::pos2(x1.max(x0 + 2.0), lane.bottom() - 1.0))
            })
            .collect();
        for (i, r) in rects.iter().enumerate() {
            if r.right() < lane.left() || r.left() > lane.right() {
                continue;
            }
            let s = &self.styles()[i];
            // the mark shows a muted part of Ch9–16 (`FUN_0041fb89`)
            let muted = s.mute[8..16].iter().any(|&m| m != 0);
            let color = self.style_colors[super::style_group(&s.section)] as usize;
            crate::icons::draw_style_block(&sp, &ctx, lane, r.left(), r.right(), color, self.style_sel.contains(&i), s.tempo_on, muted, &s.label());
        }
        if let Some(t) = self.style_paste {
            let x = x_of(t);
            sp.line_segment([egui::pos2(x, lane.top()), egui::pos2(x, lane.bottom())], egui::Stroke::new(1.0_f32, Color32::BLACK));
        }
        let hit = |p: egui::Pos2| rects.iter().rposition(|r| r.contains(p));

        // a press elsewhere in the Track View ends the style selection
        if let Some(p) = ctx.input(|i| if i.pointer.primary_pressed() { i.pointer.interact_pos() } else { None }) {
            if area.contains(p) && !lane.contains(p) && !hdr.contains(p) && self.style_menu.is_none() {
                self.style_sel.clear();
                self.style_paste = None;
                self.style_bond = None;
            }
        }

        let resp = ui.interact(lane, ui.id().with("style_lane"), egui::Sense::click_and_drag());
        if let Some(p) = resp.hover_pos() {
            use crate::cursors::{show, Cur};
            match self.tv_tool {
                TvTool::Pencil => show(&ctx, Cur::Pencil),
                TvTool::Eraser => show(&ctx, Cur::Eraser),
                TvTool::Scissors => show(&ctx, Cur::Scissors),
                TvTool::Bond => show(&ctx, Cur::Glue),
                TvTool::Arrow => {}
            }
            if let Some(i) = hit(p) {
                let s = &self.styles()[i];
                let tip = format!("{} — {}  ({} bars)\n{}", s.style, s.section, s.bars(), s.file);
                resp.clone().on_hover_text(tip);
            }
        }
        let mods = ui.input(|i| i.modifiers);
        if resp.secondary_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.style_menu_at = p;
                self.style_menu_new = true;
                self.style_menu = Some(match hit(p) {
                    Some(i) => {
                        if !self.style_sel.contains(&i) {
                            self.style_sel = vec![i];
                        }
                        StyleMenu::Block(i)
                    }
                    None => StyleMenu::Empty(tm.bar_floor(tick_of(p.x))),
                });
            }
        }
        if resp.double_clicked() && self.tv_tool == TvTool::Arrow {
            if let Some(i) = resp.interact_pointer_pos().and_then(hit) {
                self.open_style_props(i);
            }
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let at = hit(p);
                match (self.tv_tool, at) {
                    (TvTool::Eraser, Some(i)) => self.style_delete(vec![i], "Delete Style Block"),
                    (TvTool::Scissors, Some(i)) => {
                        let cut = tm.bar_round(tick_of(p.x));
                        self.tv_snapshot("Divide Style Block");
                        if let Some(b) = self.styles_mut().and_then(|v| v[i].split(cut)) {
                            if let Some(v) = self.styles_mut() {
                                v.push(b);
                            }
                            self.style_sorted(vec![i]);
                        }
                    }
                    (TvTool::Bond, Some(i)) => match self.style_bond.take() {
                        None => {
                            self.style_bond = Some(i);
                            self.style_sel = vec![i];
                            self.status = "Glue: now click the last block (Shift = all between).".into();
                        }
                        Some(f) if f != i => {
                            let (a, b) = (f.min(i), f.max(i));
                            let idx: Vec<usize> = if mods.shift { (a..=b).collect() } else { vec![a, b] };
                            self.tv_snapshot("Glue Style Block");
                            let first = self.styles_mut().and_then(|v| style::glue(v, &idx));
                            self.style_sorted(first.into_iter().collect());
                        }
                        Some(_) => {}
                    },
                    (TvTool::Pencil, None) => {
                        let t = tm.bar_floor(tick_of(p.x));
                        self.style_menu_at = p;
                        self.style_menu_new = true;
                self.style_menu = Some(StyleMenu::Create(t, None));
                    }
                    (_, Some(i)) => {
                        if mods.shift && !self.style_sel.is_empty() {
                            let a = *self.style_sel.iter().min().unwrap();
                            let (lo, hi) = (a.min(i), a.max(i));
                            self.style_sel = (lo..=hi).collect();
                        } else if mods.ctrl || mods.command {
                            match self.style_sel.iter().position(|&s| s == i) {
                                Some(k) => {
                                    self.style_sel.remove(k);
                                }
                                None => self.style_sel.push(i),
                            }
                        } else {
                            self.style_sel = vec![i];
                        }
                        self.style_paste = None;
                    }
                    (_, None) => {
                        self.style_sel.clear();
                        self.style_paste = Some(tm.bar_floor(tick_of(p.x)));
                        // one paste line at a time
                        self.paste_line = None;
                        self.blk_sel.clear();
                    }
                }
            }
        }
        // ---- drags
        if resp.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                let t = tick_of(p.x);
                self.style_drag = match (self.tv_tool, hit(p)) {
                    (TvTool::Arrow, Some(i)) => {
                        if !self.style_sel.contains(&i) {
                            self.style_sel = vec![i];
                        }
                        self.tv_snapshot("Move Style Block");
                        let orig = self.style_sel.iter().map(|&k| (k, self.styles()[k].start, self.styles()[k].end)).collect();
                        Some(StyleDrag::Move { orig, from: t })
                    }
                    (TvTool::Arrow, None) => Some(StyleDrag::Frame { from: p, cur: p }),
                    (TvTool::Pencil, Some(i)) => {
                        self.tv_snapshot("Change Style Block Length");
                        Some(StyleDrag::Resize { i })
                    }
                    (TvTool::Pencil, None) => Some(StyleDrag::Create { from: t, cur: t }),
                    _ => None,
                };
            }
        }
        if let (Some(d), Some(p)) = (self.style_drag.clone(), resp.interact_pointer_pos()) {
            if resp.dragged() {
                let t = tick_of(p.x);
                match d {
                    StyleDrag::Move { orig, from } => {
                        let bars = tm.to_mbc(t).0 as i64 - tm.to_mbc(from).0 as i64;
                        let first = orig.iter().map(|o| o.1).min().unwrap_or(0);
                        let bars = bars.max(1 - tm.to_mbc(first).0 as i64);
                        let moved: Vec<(usize, u32, u32)> = orig.iter().map(|&(k, s, e)| (k, tm.shift_bars(s, bars), tm.shift_bars(e, bars))).collect();
                        if let Some(v) = self.styles_mut() {
                            for (k, s, e) in moved {
                                v[k].start = s;
                                v[k].end = e;
                            }
                        }
                    }
                    StyleDrag::Resize { i, .. } => {
                        let start = self.styles()[i].start;
                        let end = tm.next_bar(t).max(tm.next_bar(start));
                        if let Some(v) = self.styles_mut() {
                            v[i].end = end;
                        }
                    }
                    StyleDrag::Frame { from, .. } => self.style_drag = Some(StyleDrag::Frame { from, cur: p }),
                    StyleDrag::Create { from, .. } => self.style_drag = Some(StyleDrag::Create { from, cur: t }),
                }
            }
        }
        match &self.style_drag {
            Some(StyleDrag::Frame { from, cur }) => {
                let r = egui::Rect::from_two_pos(*from, *cur);
                sp.rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::WHITE));
            }
            Some(StyleDrag::Create { from, cur }) => {
                let (a, b) = (tm.bar_floor(*from.min(cur)), tm.next_bar(*from.max(cur)));
                let r = egui::Rect::from_min_max(egui::pos2(x_of(a), lane.top() + 2.0), egui::pos2(x_of(b), lane.bottom() - 2.0));
                sp.rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::WHITE));
            }
            _ => {}
        }
        if resp.drag_stopped() {
            match self.style_drag.take() {
                Some(StyleDrag::Move { .. }) | Some(StyleDrag::Resize { .. }) => {
                    let sel = self.style_sel.clone();
                    self.style_sorted(sel);
                }
                Some(StyleDrag::Frame { from, cur }) => {
                    let r = egui::Rect::from_two_pos(from, cur);
                    self.style_sel = rects.iter().enumerate().filter(|(_, b)| b.intersects(r)).map(|(k, _)| k).collect();
                }
                Some(StyleDrag::Create { from, cur }) => {
                    let (a, b) = (tm.bar_floor(from.min(cur)), tm.next_bar(from.max(cur)));
                    self.style_menu_at = ui.input(|i| i.pointer.interact_pos()).unwrap_or(lane.center());
                    self.style_menu_new = true;
                self.style_menu = Some(StyleMenu::Create(a, Some(b)));
                }
                None => {}
            }
        }
        // ---- the "S" header
        let hr = ui.interact(hdr, ui.id().with("style_hdr"), egui::Sense::click());
        if hr.double_clicked() {
            self.style_sel = (0..self.styles().len()).collect();
        }
        if hr.secondary_clicked() {
            self.style_menu_at = hr.interact_pointer_pos().unwrap_or(hdr.center());
            self.style_menu_new = true;
                self.style_menu = Some(StyleMenu::Header);
        }
        self.style_popup(&ctx, &tm);
    }

    fn style_delete(&mut self, mut sel: Vec<usize>, what: &str) {
        if sel.is_empty() {
            return;
        }
        self.tv_snapshot(what);
        sel.sort_by(|a, b| b.cmp(a));
        sel.dedup();
        if let Some(v) = self.styles_mut() {
            for i in sel {
                if i < v.len() {
                    v.remove(i);
                }
            }
        }
        self.style_sorted(Vec::new());
    }

    fn style_copy(&mut self, sel: &[usize]) {
        let v = self.styles();
        let t0 = sel.iter().filter_map(|&i| v.get(i)).map(|s| s.start).min().unwrap_or(0);
        self.style_clip = sel
            .iter()
            .filter_map(|&i| v.get(i))
            .map(|s| {
                let mut c = s.clone();
                c.start -= t0;
                c.end -= t0;
                c
            })
            .collect();
        self.status = format!("{} style block(s) copied.", self.style_clip.len());
    }

    fn style_paste_at(&mut self, at: u32) {
        if self.style_clip.is_empty() {
            return;
        }
        self.tv_snapshot("Paste Style Block");
        if self.edit.is_empty() {
            self.edit.push(xgworks_core::EditTrack { conductor: true, ..Default::default() });
        }
        let clip = self.style_clip.clone();
        let len = clip.iter().map(|c| c.end).max().unwrap_or(0);
        let Some(v) = self.styles_mut() else { return };
        let base = v.len();
        for mut c in clip {
            c.start += at;
            c.end += at;
            v.push(c);
        }
        let n = v.len();
        self.style_sorted((base..n).collect());
        self.style_paste = Some(at + len); // the next paste follows on
    }

    /// Ctrl+A / C / X / V and Del for the style blocks; true = they were
    /// meant for the S lane (a style block selected or its paste line set).
    pub(super) fn style_keys(&mut self, ctx: &egui::Context, k: &crate::clip::EditKeys, menu_paste: bool) -> bool {
        if self.style_sel.is_empty() && self.style_paste.is_none() {
            return false;
        }
        if k.all && !self.style_sel.is_empty() {
            self.style_sel = (0..self.styles().len()).collect();
        }
        if (k.copy || k.cut) && !self.style_sel.is_empty() {
            let sel = self.style_sel.clone();
            self.style_copy(&sel);
            crate::clip::announce(ctx, "style blocks");
        }
        if (k.cut || k.del) && !self.style_sel.is_empty() {
            let sel = std::mem::take(&mut self.style_sel);
            self.style_delete(sel, if k.cut { "Cut Style Block" } else { "Delete Style Block" });
        }
        if k.paste || menu_paste {
            match self.style_paste {
                Some(at) if !self.style_clip.is_empty() => self.style_paste_at(at),
                Some(_) => self.status = "The style clipboard is empty.".into(),
                None => self.status = "Click an empty place in the S lane to set the paste line first.".into(),
            }
        }
        true
    }

    /// Repeat Style Block: the blocks starting in [s, e) copied to `a`,
    /// `count` times one after another (each keeps its length within e − s).
    pub(super) fn style_repeat(&mut self, s: u32, e: u32, a: u32, count: u32) -> usize {
        let src: Vec<StyleBlock> = self.styles().iter().filter(|b| b.start >= s && b.start < e).cloned().collect();
        if src.is_empty() {
            return 0;
        }
        self.tv_snapshot("Repeat Style Block");
        let Some(v) = self.styles_mut() else { return 0 };
        let base = v.len();
        for k in 0..count {
            let at = a + k * (e - s);
            for b in &src {
                let start = at + (b.start - s);
                let end = at + (b.end.min(e).max(b.start + 1) - s);
                v.push(StyleBlock { start, end, ..b.clone() });
            }
        }
        let n = v.len();
        self.style_sorted((base..n).collect());
        src.len()
    }

    /// Edit ▸ Create Style Block / Repeat Style Block… / Expand to MIDI Track /
    /// Replace Style (XGworks menu 2003, Menu.hlp "スタイルブロック作成" …).
    pub(super) fn style_edit_items(&mut self, ui: &mut egui::Ui) {
        let tpls = self.style_templates();
        ui.add_enabled_ui(!tpls.is_empty(), |ui| {
            ui.menu_button("Create Style Block", |ui| {
                // at the song position's measure
                let tm = self.time_map();
                let at = tm.bar_floor(self.cur_tick());
                let mut last = String::new();
                for t in &tpls {
                    if t.style != last {
                        ui.label(egui::RichText::new(&t.style).strong());
                        last = t.style.clone();
                    }
                    if ui.button(format!("   {}", t.section)).clicked() {
                        self.style_new(t, at, None);
                        ui.close_menu();
                    }
                }
                ui.separator();
                ui.add_enabled(false, egui::Button::new("Select Style… (needs the .STX files)"));
            });
        })
        .response
        .on_disabled_hover_text("No style in this song or the style clipboard (new styles come from the encrypted .STX files)");
        let has = !self.styles().is_empty();
        if ui.add_enabled(has, egui::Button::new("Repeat Style Block…")).clicked() {
            let bar = self.time_map().bar_len(0);
            let (s, e) = if self.loc_r > self.loc_l { (self.loc_l, self.loc_r) } else { (0, bar * 4) };
            self.block_dlg = Some(super::blockops::BlockDlg::StyleRepeat { from: self.mbc(s), to: self.mbc(e), at: self.mbc(e), count: 1 });
            ui.close_menu();
        }
        let sel: Vec<usize> = self.style_sel.iter().copied().filter(|&i| i < self.styles().len()).collect();
        if ui.add_enabled(!sel.is_empty(), egui::Button::new("Expand to MIDI Track")).on_hover_text("The selected style blocks").clicked() {
            for &i in &sel {
                self.style_expand(i);
            }
            ui.close_menu();
        }
        let one = (sel.len() == 1).then(|| sel[0]);
        ui.add_enabled_ui(one.is_some(), |ui| {
            ui.menu_button("Replace Style", |ui| {
                ui.add_enabled(false, egui::Button::new("Select Style… (needs the .STX files)"));
                ui.separator();
                if let Some(i) = one {
                    let style = self.styles().get(i).map(|s| s.style.clone()).unwrap_or_default();
                    for t in tpls.iter().filter(|t| t.style == style) {
                        if ui.button(&t.section).clicked() {
                            self.style_replace(i, t);
                            ui.close_menu();
                        }
                    }
                }
            });
        });
    }

    fn style_expand(&mut self, i: usize) {
        let new = style::expand(&self.edit, i);
        if new.is_empty() {
            self.status = "Nothing to expand (all parts muted).".into();
            return;
        }
        self.tv_snapshot("Expand Style Block");
        let n = new.len();
        self.edit.extend(new);
        self.song_edited();
        self.status = format!("Style block expanded to {n} MIDI track(s) (channels 9–16); mute the block or the Style track to hear them alone.");
    }

    fn style_replace(&mut self, i: usize, tpl: &StyleBlock) {
        self.tv_snapshot("Replace Style");
        if let Some(v) = self.styles_mut() {
            let (start, end) = (v[i].start, v[i].end);
            v[i] = StyleBlock { start, end, ..tpl.clone() };
        }
        self.style_sorted(vec![i]);
    }

    fn style_new(&mut self, tpl: &StyleBlock, from: u32, to: Option<u32>) {
        self.tv_snapshot("Create Style Block");
        if self.edit.is_empty() {
            self.edit.push(xgworks_core::EditTrack { conductor: true, ..Default::default() });
        }
        let end = to.unwrap_or(from + tpl.section_clock.max(tpl.meas_clock).max(1));
        let Some(v) = self.styles_mut() else { return };
        v.push(StyleBlock { start: from, end, ..tpl.clone() });
        let n = v.len();
        self.style_sorted(vec![n - 1]);
    }

    fn open_style_props(&mut self, i: usize) {
        let Some(s) = self.styles().get(i) else { return };
        let tm = self.time_map();
        let mbc = |t: u32| {
            let (m, b, c) = tm.to_mbc(t);
            [m, b, c]
        };
        let mut mute = [false; 16];
        for (k, m) in mute.iter_mut().enumerate() {
            *m = s.mute[k] != 0;
        }
        self.style_dlg = Some(StyleBlkDlg { i, tempo_on: s.tempo_on, start: mbc(s.start), end: mbc(s.end), mute });
    }

    fn open_style_trk_props(&mut self) {
        let st = style::style_trk(&self.edit);
        let arr = |o: usize| -> [u8; 16] { std::array::from_fn(|k| st.get(o + k).copied().unwrap_or(0)) };
        self.style_trk_dlg = Some(StyleTrkDlg {
            name: style::track_name(&st),
            port: arr(s4st::PORT),
            trans: arr(s4st::TRANS).map(|b| b as i8),
            solo: arr(s4st::SOLO).map(|b| b != 0),
            mute: arr(s4st::MUTE).map(|b| b != 0),
            setup: st[s4st::SETUP] != 0,
            tempo: st[s4st::TEMPO] != 0,
            ofs: st[s4st::TRANS_OFS] as i8,
        });
    }

    fn style_popup(&mut self, ctx: &egui::Context, tm: &TimeMap) {
        let Some(menu) = self.style_menu else { return };
        let mut close = false;
        // the click that opened it does not close it
        let fresh = std::mem::replace(&mut self.style_menu_new, false);
        let at = self.style_menu_at;
        let r = egui::Area::new(egui::Id::new("style_menu")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(150.0);
                let item = |ui: &mut egui::Ui, on: bool, s: &str| ui.add_enabled(on, egui::Button::new(s).frame(false)).clicked();
                match menu {
                    StyleMenu::Block(i) => {
                        if item(ui, true, "Copy") {
                            let sel = self.style_sel.clone();
                            self.style_copy(&sel);
                            close = true;
                        }
                        if item(ui, true, "Delete") {
                            let sel = std::mem::take(&mut self.style_sel);
                            self.style_delete(sel, "Delete Style Block");
                            close = true;
                        }
                        if item(ui, true, "Expand to MIDI Tracks") {
                            self.style_expand(i);
                            close = true;
                        }
                        let style = self.styles().get(i).map(|s| s.style.clone()).unwrap_or_default();
                        let tpls: Vec<StyleBlock> = self.style_templates().into_iter().filter(|t| t.style == style).collect();
                        ui.menu_button("Replace Section", |ui| {
                            for t in &tpls {
                                if ui.button(&t.section).clicked() {
                                    self.style_replace(i, t);
                                    close = true;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.add_enabled(false, egui::Button::new("Select Style… (needs the .STX files)"));
                        });
                        ui.separator();
                        if item(ui, true, "Properties…") {
                            self.open_style_props(i);
                            close = true;
                        }
                    }
                    StyleMenu::Empty(t) => {
                        for (tool, name, _) in super::TV_TOOLS {
                            if ui.selectable_label(self.tv_tool == tool, name).clicked() {
                                self.tv_tool = tool;
                                self.style_bond = None;
                                close = true;
                            }
                        }
                        ui.separator();
                        if item(ui, !self.style_clip.is_empty(), "Paste") {
                            self.style_paste_at(t);
                            close = true;
                        }
                        if item(ui, true, "Properties…") {
                            self.open_style_trk_props();
                            close = true;
                        }
                    }
                    StyleMenu::Header => {
                        let all: Vec<usize> = (0..self.styles().len()).collect();
                        if item(ui, !all.is_empty(), "Copy") {
                            self.style_copy(&all);
                            close = true;
                        }
                        if item(ui, !self.style_clip.is_empty(), "Paste") {
                            // at the end of the track (Track.hlp)
                            let end = self.styles().iter().map(|s| s.end).max().map_or(0, |e| tm.next_bar(e.saturating_sub(1)));
                            self.style_paste_at(end);
                            close = true;
                        }
                        if item(ui, !all.is_empty(), "Clear") {
                            self.style_delete(all.clone(), "Clear Style Track");
                            close = true;
                        }
                        if item(ui, !all.is_empty(), "Select All") {
                            self.style_sel = all;
                            close = true;
                        }
                        ui.separator();
                        if item(ui, true, "Properties…") {
                            self.open_style_trk_props();
                            close = true;
                        }
                    }
                    StyleMenu::Create(from, to) => {
                        let tpls = self.style_templates();
                        if tpls.is_empty() {
                            ui.label("No style in this song or the style clipboard.");
                            ui.label(egui::RichText::new("New styles come from XGworks' .STX files, which are not read;\ncopy style blocks from a song that has them.").small());
                        }
                        let mut last = String::new();
                        for t in &tpls {
                            if t.style != last {
                                ui.label(egui::RichText::new(&t.style).strong());
                                last = t.style.clone();
                            }
                            if ui.button(format!("   {}", t.section)).clicked() {
                                self.style_new(t, from, to);
                                close = true;
                            }
                        }
                        ui.separator();
                        ui.add_enabled(false, egui::Button::new("Select Style… (needs the .STX files)").frame(false));
                    }
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (!fresh && ctx.input(|i| i.pointer.primary_clicked()) && !r.response.contains_pointer() && !ctx.is_pointer_over_area()) {
            close = true;
        }
        if close {
            self.style_menu = None;
        }
    }

    /// "1: device" for each song port (the Port column's choices).
    fn port_names_short(&self) -> Vec<String> {
        (0..self.port_map.len().max(1))
            .map(|p| format!("{}: {}", p + 1, self.out_names.get(self.port_device(p as u8)).cloned().unwrap_or_default()))
            .collect()
    }

    /// The style block and Style track Properties dialogs.
    pub(super) fn style_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut d) = self.style_dlg.take() {
            let mut action = 0; // 1 OK, 2 Apply, 3 Cancel
            let Some(s) = self.styles().get(d.i).cloned() else { return };
            let open = super::sub_window(ctx, "style_blk_dlg", "Style Block Properties", [420.0, 430.0], |ui| {
                egui::Grid::new("sbp").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.label("Track");
                    ui.label("Style track");
                    ui.end_row();
                    ui.label("Style file");
                    ui.label(&s.file);
                    ui.end_row();
                    ui.label("Style name");
                    ui.label(&s.style);
                    ui.end_row();
                    ui.label("Section");
                    ui.label(&s.section);
                    ui.end_row();
                    ui.label("Time signature");
                    ui.label(format!("{}/{}", s.numerator, 1u32 << s.denominator.min(6)));
                    ui.end_row();
                    ui.label("Bars");
                    ui.label(s.bars().to_string());
                    ui.end_row();
                    ui.label("Style tempo");
                    ui.label(format!("{:.0}", s.bpm()));
                    ui.end_row();
                    ui.label("Style Tempo SW");
                    ui.checkbox(&mut d.tempo_on, "On");
                    ui.end_row();
                    for (lbl, v) in [("Start", &mut d.start), ("End", &mut d.end)] {
                        ui.label(lbl);
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut v[0]).range(1..=9999));
                            ui.add(egui::DragValue::new(&mut v[1]).range(1..=32));
                            ui.add(egui::DragValue::new(&mut v[2]).range(0..=1919));
                        });
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.label(egui::RichText::new("Mute").strong());
                egui::Grid::new("sbp_mute").num_columns(4).show(ui, |ui| {
                    for k in 0..8 {
                        ui.checkbox(&mut d.mute[8 + k], format!("Ch{} {}", 9 + k, PARTS[k]));
                        if k % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    for (k, l) in ["OK", "Apply", "Cancel"].into_iter().enumerate() {
                        if ui.button(l).clicked() {
                            action = k + 1;
                        }
                    }
                });
            });
            if action == 1 || action == 2 {
                let tm = self.time_map();
                let (a, b) = (tm.from_mbc(d.start[0], d.start[1], d.start[2]), tm.from_mbc(d.end[0], d.end[1], d.end[2]));
                self.tv_snapshot("Style Block Properties");
                let i = d.i;
                if let Some(v) = self.styles_mut() {
                    v[i].tempo_on = d.tempo_on;
                    v[i].start = a;
                    v[i].end = b.max(a + 1);
                    for k in 0..16 {
                        v[i].mute[k] = d.mute[k] as u8;
                    }
                }
                self.style_sorted(vec![i]);
                if let Some(&ni) = self.style_sel.first() {
                    d.i = ni;
                }
            }
            if open && action != 1 && action != 3 {
                self.style_dlg = Some(d);
            }
        }
        if let Some(mut d) = self.style_trk_dlg.take() {
            let mut action = 0;
            let ports = self.port_names_short();
            let open = super::sub_window(ctx, "style_trk_dlg", "Style Track Properties", [520.0, 420.0], |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut d.name);
                });
                ui.separator();
                egui::Grid::new("stp").num_columns(6).striped(true).show(ui, |ui| {
                    for h in ["Part", "Port", "Ch", "Trans", "Solo", "Mute"] {
                        ui.label(egui::RichText::new(h).strong());
                    }
                    ui.end_row();
                    for k in 0..8 {
                        let c = 8 + k;
                        ui.label(PARTS[k]);
                        let cur = ports.get(d.port[c] as usize).cloned().unwrap_or_else(|| format!("Port {}", d.port[c] + 1));
                        egui::ComboBox::from_id_source(("stp_port", c)).width(110.0).selected_text(cur).show_ui(ui, |ui| {
                            for (p, n) in ports.iter().enumerate() {
                                ui.selectable_value(&mut d.port[c], p as u8, n);
                            }
                        });
                        ui.label(format!("{}", c + 1));
                        ui.add(egui::DragValue::new(&mut d.trans[c]).range(-36..=36));
                        ui.checkbox(&mut d.solo[c], "");
                        ui.checkbox(&mut d.mute[c], "");
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.setup, "Setup");
                    ui.checkbox(&mut d.tempo, "Style Tempo SW");
                    ui.label("Trns (chords)");
                    ui.add(egui::DragValue::new(&mut d.ofs).range(-12..=12));
                });
                ui.label(egui::RichText::new("Setup: the styles' effect / drum setup SysEx goes out as they play. Style Tempo SW: blocks with T play at the style's tempo.").small());
                ui.separator();
                ui.horizontal(|ui| {
                    for (k, l) in ["OK", "Apply", "Cancel"].into_iter().enumerate() {
                        if ui.button(l).clicked() {
                            action = k + 1;
                        }
                    }
                });
            });
            if action == 1 || action == 2 {
                self.tv_snapshot("Style Track Properties");
                let mut st = style::style_trk(&self.edit);
                for c in 0..16 {
                    st[s4st::PORT + c] = d.port[c];
                    st[s4st::TRANS + c] = d.trans[c] as u8;
                    st[s4st::SOLO + c] = d.solo[c] as u8;
                    st[s4st::MUTE + c] = d.mute[c] as u8;
                }
                st[s4st::SETUP] = d.setup as u8;
                st[s4st::TEMPO] = d.tempo as u8;
                st[s4st::TRANS_OFS] = d.ofs as u8;
                style::set_track_name(&mut st, &d.name);
                if self.edit.is_empty() {
                    self.edit.push(xgworks_core::EditTrack { conductor: true, ..Default::default() });
                }
                // the Style track rides on the first track (written as S4ST)
                for t in self.edit.iter_mut() {
                    t.style_trk.clear();
                }
                self.edit[0].style_trk = st;
                self.song_edited();
            }
            if open && action != 1 && action != 3 {
                self.style_trk_dlg = Some(d);
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn repeat_style_blocks() {
        let mut app = App::new();
        app.edit = vec![xgworks_core::EditTrack { conductor: true, ..Default::default() }];
        let blk = |start: u32, end: u32, section: &str| StyleBlock { start, end, section: section.into(), ..Default::default() };
        // bars 1–2 Main A, 3 Fill In, 5 Ending (outside the range)
        app.edit[0].styles = vec![blk(0, 3840, "Main A"), blk(3840, 5760, "Fill In AA"), blk(7680, 9600, "Ending A")];
        // bars 1–3 twice from bar 9
        let n = app.style_repeat(0, 5760, 15360, 2);
        assert_eq!(n, 2);
        let v: Vec<(u32, u32, &str)> = app.styles().iter().map(|s| (s.start, s.end, s.section.as_str())).collect();
        assert_eq!(v.len(), 7);
        assert_eq!(&v[3..], &[(15360, 19200, "Main A"), (19200, 21120, "Fill In AA"), (21120, 24960, "Main A"), (24960, 26880, "Fill In AA")]);
        assert_eq!(app.style_repeat(10000, 12000, 0, 1), 0);
    }
}
