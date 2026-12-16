//! Plug-in ▸ Guitar Arranger in the program: how it opens (a group's block
//! selected → Grouping dialog of that group; another track's block → the
//! 6-string Split dialog; nothing → Grouping for a new group), the window,
//! hearing notes, undo.

use super::{sub_window, App};
use crate::gtrwin::{GroupDlg, GtrAction, GtrWin};
use crate::player::{open_device, send_dev};
use eframe::egui;
use xgworks_core::gtrtab;
use xgworks_core::EditTrack;

impl App {
    /// Enough empty tracks for a group's strings (new rows like the pool's).
    fn ensure_empty_tracks(&mut self, n: usize) {
        while gtrtab::empty_tracks(&self.edit).len() < n {
            let ch = (self.visible_tracks().len() % 16) as u8;
            self.edit.push(EditTrack { channel: ch, ..Default::default() });
        }
        self.song_edited();
    }

    pub(super) fn open_guitar_arranger(&mut self) {
        let sel = self.blk_sel.first().map(|b| b.0).or_else(|| self.blk_sel_track());
        match sel {
            Some(ti) => match gtrtab::group_of(&self.edit, ti) {
                Some(g) => self.gtr_dlg = Some(GroupDlg::edit(&self.edit, &g)),
                None => {
                    self.ensure_empty_tracks(6);
                    self.gtr_dlg = Some(GroupDlg::new_group(&self.edit, Some(ti)));
                }
            },
            None => {
                self.ensure_empty_tracks(6);
                self.gtr_dlg = Some(GroupDlg::new_group(&self.edit, None));
            }
        }
    }

    /// The track of the Track View selection when no block is selected.
    fn blk_sel_track(&self) -> Option<usize> {
        None
    }

    pub(super) fn guitar_windows(&mut self, ctx: &egui::Context) {
        // ---- Grouping / 6-string Split
        if let Some(mut d) = self.gtr_dlg.take() {
            let labels: Vec<String> = (0..self.edit.len()).map(|k| format!("{:>3} {}", self.track_number(k), self.edit[k].name)).collect();
            match d.ui(ctx, &self.edit, &|k| labels.get(k).cloned().unwrap_or_default()) {
                None => self.gtr_dlg = Some(d),
                Some(false) => {}
                Some(true) => {
                    let bass = d.bass();
                    let letter = match d.existing {
                        Some((_, l)) => Some(l),
                        None => gtrtab::free_letter(&self.edit, bass),
                    };
                    let Some(letter) = letter else {
                        self.status = "All eight groups (A–H) are in use.".into();
                        return;
                    };
                    let name = if d.split_from.is_some() { "6-string Split" } else { "Grouping" };
                    self.tv_snapshot(name);
                    match d.split_from {
                        Some(src) => {
                            let n = gtrtab::split_track(&mut self.edit, src, &d.strings, bass, letter);
                            self.flags.resize(self.edit.len(), (false, false));
                            if let Some(f) = self.flags.get_mut(src) {
                                f.0 = true; // the source is muted, as in XGworks
                            }
                            self.status = format!("{n} note(s) split onto {} strings.", d.strings.len());
                        }
                        None => gtrtab::set_group(&mut self.edit, &d.strings, bass, letter),
                    }
                    self.song_edited();
                    let ti = d.strings[0].0;
                    if let Some(g) = gtrtab::group_of(&self.edit, ti) {
                        self.gtr = Some(GtrWin::new(g));
                    }
                }
            }
        }
        // ---- the window
        let Some(mut w) = self.gtr.take() else { return };
        // the group as the song now has it (tracks may have moved)
        match gtrtab::groups(&self.edit).into_iter().find(|g| g.bass == w.group.bass && g.letter == w.group.letter) {
            Some(g) => w.group = g,
            None => return,
        }
        // the staff section: key / time of the song, guitar treble / bass clef, an octave up
        if let Some(&(ti, _)) = w.group.strings.first() {
            let mut info = self.staff_info(ti);
            info.written = 12;
            info.clef = if w.group.bass { crate::staff::Clef::Bass } else { crate::staff::Clef::Treble };
            w.staff = Some(info);
        }
        let title = format!("Guitar Arranger: {}", w.group.name());
        let play_tick = self.play_tick().map(|t| t as u32);
        let ppqn = self.ppqn as u32;
        let mut acts = Vec::new();
        let hist = &mut self.hist;
        let edit = &mut self.edit;
        let mut snap = |name: &'static str, t: &[EditTrack]| hist.push(crate::history::Step::song(name, t));
        let open = sub_window(ctx, "guitar_arranger", &title, [1000.0, 420.0], |ui| acts = w.ui(ui, edit, ppqn, play_tick, &mut snap));
        let mut edited = false;
        for a in acts {
            match a {
                GtrAction::Monitor(ti, pitch, vel) => {
                    let Some(t) = self.edit.get(ti) else { continue };
                    let (dev, ch) = (self.port_device(t.port()), t.channel & 0x0F);
                    if open_device(&self.midi, dev) {
                        send_dev(&self.midi, dev, &[0x90 | ch, pitch & 0x7F, vel.clamp(1, 127)]);
                        send_dev(&self.midi, dev, &[0x90 | ch, pitch & 0x7F, 0]);
                    }
                }
                GtrAction::Edited => edited = true,
                GtrAction::Grouping => self.gtr_dlg = Some(GroupDlg::edit(&self.edit, &w.group)),
                GtrAction::Status(m) => self.status = m,
                GtrAction::KeyTime(t) => self.open_key_time(t),
                GtrAction::Properties(ti, t) => {
                    // the string track's block at the click (GtrAr.hlp: the block's Properties)
                    if ti < self.edit.len() {
                        self.materialize_blocks(ti);
                        let blocks = &self.edit[ti].blocks;
                        if !blocks.is_empty() {
                            let bi = super::block_owner(blocks, t);
                            let b = blocks[bi].clone();
                            self.block_dlg = Some(super::blockops::BlockDlg::Props { ti, bi, name: b.name.clone(), start: self.mbc_of(b.start), end: self.mbc_of(b.end) });
                        }
                    }
                }
            }
        }
        if edited {
            for &(ti, _) in &w.group.strings {
                self.extend_blocks(ti);
            }
            self.song_edited();
        }
        if open {
            self.gtr = Some(w);
        }
        if self.playing {
            ctx.request_repaint();
        }
    }
}
