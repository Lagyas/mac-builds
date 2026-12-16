//! The Arrow tool on blocks (Track.hlp "ブロックセクションでの操作"):
//! dragging the selected blocks moves them in bars, also to another track
//! of the same type; Ctrl + drag copies them, Alt + drag makes link blocks
//! there, Ctrl + Alt + drag onto another block merges the block's data into
//! it (sequence blocks; the longer of the two decides the length). A drag
//! on the empty block section selects the blocks in its frame. A right click
//! on a block opens its pop-up menu (List, Piano Roll, Staff, Drum, Copy,
//! Delete, Create Link, Realize, Rename, Properties); Properties shows the
//! block's name, start and end (to change), its type and a link's parent.

use super::{listwin, App, ClipBlock, TvGeo};
use eframe::egui::{self, Color32};
use xgworks_core::links;

#[derive(Clone, Copy)]
pub struct BlkDrag {
    from: egui::Pos2,
    cur: egui::Pos2,
    /// on the empty section: a selection frame
    frame: bool,
}

impl App {
    /// Arrow tool: block drags and the frame selection.
    pub(super) fn tv_arrow(&mut self, ui: &egui::Ui, vis: &[usize], g: TvGeo) {
        let ctx = ui.ctx().clone();
        let resp = ui.interact(g.lanes, ui.id().with("tv_arrow"), egui::Sense::drag());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                let on = vis.get(g.row_at(p.y)).copied().and_then(|ti| self.block_at(ti, p.x, &g).map(|bi| (ti, bi)));
                match on {
                    Some((ti, bi)) => {
                        self.materialize_blocks(ti);
                        if !self.blk_sel.contains(&(ti, bi)) {
                            self.blk_sel = vec![(ti, bi)];
                        }
                        self.sel_track = ti;
                        self.blk_drag = Some(BlkDrag { from: p, cur: p, frame: false });
                    }
                    None => self.blk_drag = Some(BlkDrag { from: p, cur: p, frame: true }),
                }
            }
        }
        if let (Some(d), Some(p)) = (&mut self.blk_drag, resp.interact_pointer_pos()) {
            d.cur = p;
        }
        let Some(d) = self.blk_drag else { return };
        let (ctrl, alt) = ctx.input(|i| (i.modifiers.command, i.modifiers.alt));
        let p = ui.painter_at(g.lanes);
        if d.frame {
            p.rect_stroke(egui::Rect::from_two_pos(d.from, d.cur), 0.0, egui::Stroke::new(1.0_f32, Color32::WHITE));
        } else {
            // the blocks where they would go
            let (dt, dr) = self.drag_delta(d, g);
            let col = if ctrl && alt { Color32::from_rgb(255, 160, 0) } else if alt { Color32::from_rgb(0, 220, 255) } else if ctrl { Color32::from_rgb(120, 255, 120) } else { Color32::WHITE };
            for &(ti, bi) in &self.blk_sel {
                let (Some(b), Some(row)) = (self.edit.get(ti).and_then(|t| t.blocks.get(bi)), vis.iter().position(|&v| v == ti)) else { continue };
                let row = row as i64 + dr;
                if row < 0 {
                    continue;
                }
                let s = (b.start as i64 + dt).max(0) as u32;
                let e = s + b.end.saturating_sub(b.start).max(1);
                let y = g.row_y(row as usize);
                p.rect_stroke(egui::Rect::from_min_max(egui::pos2(g.x_of(s), y + 3.0), egui::pos2(g.x_of(e).max(g.x_of(s) + 12.0), y + g.row_h - 3.0)), 0.0, egui::Stroke::new(2.0_f32, col));
            }
            ctx.set_cursor_icon(if ctrl || alt { egui::CursorIcon::Copy } else { egui::CursorIcon::Grabbing });
        }
        if resp.drag_stopped() {
            self.blk_drag = None;
            if d.frame {
                self.frame_select(vis, g, d);
            } else {
                self.drop_blocks(vis, g, d, ctrl, alt);
            }
        }
    }

    /// Ticks (whole bars) and rows the drag has gone.
    /// The drag in whole measures (as ticks, from the measure the drag started
    /// in; the time signature there) and in rows.
    fn drag_delta(&self, d: BlkDrag, g: TvGeo) -> (i64, i64) {
        let tm = self.time_map();
        let f = tm.bar_floor(g.tick_at(d.from.x));
        let bars = (((d.cur.x - d.from.x) / g.ppt) / tm.bar_len(f).max(1) as f32).round() as i64;
        let dt = tm.shift_bars(f, bars) as i64 - f as i64;
        let dr = g.row_at(d.cur.y) as i64 - g.row_at(d.from.y) as i64;
        (dt, dr)
    }

    fn frame_select(&mut self, vis: &[usize], g: TvGeo, d: BlkDrag) {
        let r = egui::Rect::from_two_pos(d.from, d.cur);
        let (r0, r1) = (g.row_at(r.top()), g.row_at(r.bottom()));
        let (t0, t1) = (g.tick_at(r.left()), g.tick_at(r.right()));
        self.blk_sel.clear();
        for row in r0..=r1 {
            let Some(&ti) = vis.get(row) else { continue };
            self.materialize_blocks(ti);
            for (bi, b) in self.edit[ti].blocks.iter().enumerate() {
                if b.start < t1 && b.end.max(b.start + 1) > t0 {
                    self.blk_sel.push((ti, bi));
                }
            }
        }
        if !self.blk_sel.is_empty() {
            self.status = format!("{} block(s) selected.", self.blk_sel.len());
        }
    }

    fn drop_blocks(&mut self, vis: &[usize], g: TvGeo, d: BlkDrag, ctrl: bool, alt: bool) {
        let (mut dt, dr) = self.drag_delta(d, g);
        if ctrl && alt {
            self.merge_drop(vis, g, d, dt);
            return;
        }
        if dt == 0 && dr == 0 {
            return;
        }
        let sel = self.blk_sel.clone();
        if sel.is_empty() {
            return;
        }
        // never before the song's start
        let first = sel.iter().filter_map(|&(ti, bi)| self.edit.get(ti).and_then(|t| t.blocks.get(bi)).map(|b| b.start as i64)).min().unwrap_or(0);
        dt = dt.max(-first);
        // each block's target track: as many rows down / up, of its type
        let mut plan = Vec::new();
        for &(ti, bi) in &sel {
            let Some(row) = vis.iter().position(|&v| v == ti) else { return };
            let Some(&to) = usize::try_from(row as i64 + dr).ok().and_then(|r| vis.get(r)) else {
                self.status = "There is no track there.".into();
                return;
            };
            let wave = self.edit[ti].track_type() == 2;
            let t = &self.edit[to];
            let empty = t.notes.is_empty() && t.others.is_empty() && t.blocks.is_empty();
            if to != ti && (t.track_type() == 2) != wave && !empty {
                self.status = "A block cannot go to a track of another type (MIDI / WAVE).".into();
                return;
            }
            plan.push((ti, bi, to));
        }
        let what = if alt { "Create Link Block" } else if ctrl { "Copy Block" } else { "Move Block" };
        self.tv_snapshot(what);
        // what goes: each block relative to its own start
        if alt {
            // links point at the real block: give it its identity first
            for &(ti, bi, _) in &plan {
                let b = &self.edit[ti].blocks[bi];
                if b.link.is_none() && b.uid == 0 {
                    let u = links::next_uid(&self.edit);
                    self.edit[ti].blocks[bi].uid = u;
                }
            }
        }
        let clips: Vec<(u32, usize, ClipBlock, bool)> = plan
            .iter()
            .map(|&(ti, bi, to)| {
                let b = &self.edit[ti].blocks[bi];
                let st = b.start;
                let c = ClipBlock::take(&self.edit[ti], bi, st, ti);
                let c = if alt {
                    let src = b.link.as_ref().map_or(b.uid, |l| l.src);
                    ClipBlock { uid: 0, link: Some(links::BlockLink { src, stars: 0, last: None }), ..c }
                } else if ctrl {
                    c.as_copy()
                } else {
                    c
                };
                (st, to, c, self.edit[ti].track_type() == 2)
            })
            .collect();
        if !ctrl && !alt {
            let mut gone: Vec<(usize, usize)> = plan.iter().map(|&(ti, bi, _)| (ti, bi)).collect();
            gone.sort_by(|a, b| b.cmp(a));
            for (ti, bi) in gone {
                ClipBlock::remove(&mut self.edit[ti], bi);
            }
        }
        let mut placed = Vec::new();
        for (st, to, c, wave) in clips {
            self.materialize_blocks(to);
            if wave && self.edit[to].track_type() != 2 {
                self.edit[to].set_track_type(2);
            }
            let at = (st as i64 + dt).max(0) as u32;
            c.paste(&mut self.edit[to], at);
            placed.push((to, at));
        }
        for &(_, _, to) in &plan {
            self.blocks_changed(to);
        }
        for &(ti, _, _) in &plan {
            self.blocks_changed(ti);
        }
        self.song_edited();
        // the pasted blocks, found again by where they went
        self.blk_sel = placed.into_iter().filter_map(|(t, at)| self.edit.get(t)?.blocks.iter().position(|b| b.start == at).map(|b| (t, b))).collect();
        self.status = format!(
            "{} block(s) {}.",
            plan.len(),
            if alt {
                "linked"
            } else if ctrl {
                "copied"
            } else {
                "moved"
            }
        );
    }

    /// Ctrl + Alt + drag onto a block: the dragged block's data is mixed
    /// into it (the dragged one stays).
    fn merge_drop(&mut self, vis: &[usize], g: TvGeo, d: BlkDrag, dt: i64) {
        let Some(&(ti, bi)) = self.blk_sel.first() else { return };
        let Some(&to) = vis.get(g.row_at(d.cur.y)) else { return };
        let Some(tb) = self.block_at(to, d.cur.x, &g) else {
            self.status = "Merge: drop the block onto another block.".into();
            return;
        };
        self.materialize_blocks(to);
        if (to, tb) == (ti, bi) {
            return;
        }
        if self.edit[ti].track_type() == 2 || self.edit[to].track_type() == 2 {
            self.status = "Merge works with sequence (MIDI) blocks only.".into();
            return;
        }
        if self.edit[to].blocks.get(tb).is_some_and(|b| b.link.is_some()) {
            self.status = "Unable on the Link Block.".into();
            return;
        }
        self.tv_snapshot("Merge Block");
        let b = self.edit[ti].blocks[bi].clone();
        let c = ClipBlock::take(&self.edit[ti], bi, b.start, ti);
        let at = (b.start as i64 + dt).max(0) as u32;
        let len = b.end.saturating_sub(b.start);
        let t = &mut self.edit[to];
        for n in &c.notes {
            t.notes.push(xgworks_core::EditNote { tick: n.tick + at, ..n.clone() });
        }
        for e in &c.others {
            t.others.push(e.shifted(at));
        }
        t.notes.sort_by_key(|n| (n.tick, n.pitch));
        t.others.sort_by_key(|e| e.t());
        let tblk = &mut t.blocks[tb];
        let tlen = tblk.end.saturating_sub(tblk.start);
        tblk.end = tblk.start + tlen.max(len);
        self.blocks_changed(to);
        self.song_edited();
        self.status = "Blocks merged.".into();
    }

    /// The block pop-up menu (right click on a block).
    pub(super) fn block_popup(&mut self, ctx: &egui::Context) {
        let Some((at, ti, bi)) = self.blk_menu else { return };
        let Some(b) = self.edit.get(ti).and_then(|t| t.blocks.get(bi)).cloned() else {
            self.blk_menu = None;
            return;
        };
        let wave = self.edit[ti].track_type() == 2;
        let mut close = false;
        let r = egui::Area::new(egui::Id::new("tv_block_menu")).fixed_pos(at).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(130.0);
                let item = |ui: &mut egui::Ui, en: bool, l: &str| ui.add_enabled(en, egui::Button::new(l).frame(false)).clicked();
                if item(ui, true, "List") {
                    self.open_list(vec![listwin::Span { track: ti, block: Some(bi) }]);
                    close = true;
                }
                if item(ui, !wave, "Piano Roll") {
                    self.open_roll(ti);
                    close = true;
                }
                if item(ui, !wave, "Staff") {
                    self.open_staff(ti);
                    close = true;
                }
                if item(ui, !wave, "Drum") {
                    self.open_drum(ti);
                    close = true;
                }
                ui.separator();
                if item(ui, true, "Copy") {
                    let t0 = self.blk_sel.iter().map(|&(t, k)| self.edit[t].blocks[k].start).min().unwrap_or(b.start);
                    self.blk_clip = self.blk_sel.iter().map(|&(t, k)| ClipBlock::take(&self.edit[t], k, t0, t).as_copy()).collect();
                    self.status = format!("{} block(s) copied.", self.blk_clip.len());
                    close = true;
                }
                if item(ui, true, "Delete") {
                    self.tv_snapshot("Delete Block");
                    let mut sel = std::mem::take(&mut self.blk_sel);
                    sel.sort_by(|a, b| b.cmp(a));
                    for (t, k) in sel {
                        ClipBlock::remove(&mut self.edit[t], k);
                    }
                    self.song_edited();
                    close = true;
                }
                if item(ui, true, "Create Link") {
                    self.link_blocks();
                    close = true;
                }
                if b.link.is_some() && item(ui, true, "Realize") {
                    self.realize_blocks();
                    close = true;
                }
                if item(ui, true, "Rename") {
                    self.block_dlg = Some(super::blockops::BlockDlg::Rename { ti, bi, name: b.name.clone() });
                    close = true;
                }
                ui.separator();
                if item(ui, true, "Properties") {
                    self.block_dlg = Some(super::blockops::BlockDlg::Props { ti, bi, name: b.name.clone(), start: self.mbc_of(b.start), end: self.mbc_of(b.end) });
                    close = true;
                }
            });
        });
        let away = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.response.rect.contains(p)));
        if close || away || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.blk_menu = None;
        }
    }

    pub(super) fn mbc_of(&self, t: u32) -> [u32; 3] {
        let (m, b, c) = self.time_map().to_mbc(t);
        [m, b, c]
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn drops_move_copy_and_link_blocks() {
        let Ok(bytes) = std::fs::read("../xgworks-core/tests/fixtures/dream.xws") else { return };
        let mut app = App::new();
        app.load(&bytes, "dream.xws");
        let vis = app.visible_tracks();
        let (row, ti) = vis.iter().enumerate().find(|(_, &t)| !app.edit[t].notes.is_empty()).map(|(r, &t)| (r, t)).unwrap();
        app.materialize_blocks(ti);
        let bar = app.ppqn as u32 * 4;
        let g = TvGeo { lanes: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(4000.0, 2000.0)), first: 0, t0: 0.0, ppt: 0.05, row_h: 20.0 };
        let y = g.row_y(row) + 10.0;
        let notes = |a: &App| a.edit.iter().map(|t| t.notes.len()).sum::<usize>();
        let n0 = notes(&app);
        let bi0 = (0..app.edit[ti].blocks.len()).max_by_key(|&k| links::content(&app.edit[ti], k).len()).unwrap();
        let b0 = app.edit[ti].blocks[bi0].clone();
        let blk_len = b0.end - b0.start;
        // move the first block two bars later (the song's end is free)
        let last_end = app.edit[ti].blocks.iter().map(|b| b.end).max().unwrap();
        let bars = (last_end - b0.start) / bar + 2;
        app.blk_sel = vec![(ti, bi0)];
        let d = BlkDrag { from: egui::pos2(10.0, y), cur: egui::pos2(10.0 + (bars * bar) as f32 * g.ppt, y), frame: false };
        app.drop_blocks(&vis, g, d, false, false);
        assert_eq!(notes(&app), n0);
        let moved = app.edit[ti].blocks.iter().find(|b| b.start == b0.start + bars * bar).cloned().expect("moved");
        assert_eq!(moved.end - moved.start, blk_len);
        // Alt: a link of it two bars after that, then Ctrl: a copy
        let (t, k) = app.blk_sel[0];
        app.blk_sel = vec![(t, k)];
        let d2 = BlkDrag { from: egui::pos2(10.0, y), cur: egui::pos2(10.0 + (2 * bar + blk_len.div_ceil(bar) * bar) as f32 * g.ppt, y), frame: false };
        app.drop_blocks(&vis, g, d2, false, true);
        let link = app.edit[ti].blocks.iter().find(|b| b.link.is_some()).cloned().expect("link");
        assert_eq!(link.link.as_ref().unwrap().stars, 1);
        let n_link = notes(&app);
        assert!(n_link > n0);
        app.drop_blocks(&vis, g, d2, true, false);
        // a copy of a real block is a real block
        assert!(notes(&app) > n_link);
        // undo goes back
        app.tv_undo_redo(true);
        app.tv_undo_redo(true);
        app.tv_undo_redo(true);
        assert_eq!(notes(&app), n0);
        assert!(app.edit[ti].blocks.iter().any(|b| b.start == b0.start && b.name == b0.name));
    }
}
