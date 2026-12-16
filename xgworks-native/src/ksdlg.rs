//! Staff ▸ Key/Time Signature Settings (XGworks command 5009, the staff
//! header's pop-up menu 5008; XGworks.exe 0x558b60 / 0x558c27): a dialog for
//! the measure of the edit cursor with the key and time signature in force
//! there. OK writes what changed into the master track at the measure's
//! start - a key signature (FF 59), a time signature (FF 58, left out when
//! the measure before has the same one) - replacing those there; one undo
//! step.

use super::App;
use eframe::egui;
use xgworks_core::{EditTrack, Event};

/// Major keys by sharps (−7 … +7).
const KEYS: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
const MINOR: [&str; 15] = ["Abm", "Ebm", "Bbm", "Fm", "Cm", "Gm", "Dm", "Am", "Em", "Bm", "F#m", "C#m", "G#m", "D#m", "A#m"];

pub struct KsDlg {
    measure: u32,
    sf: i8,
    minor: bool,
    num: u32,
    den: u32,
}

/// Key (sharps, minor) in force at `tick`: the last key signature of the
/// master track at or before it (C major without one).
pub fn key_at(t: &EditTrack, tick: u32) -> (i8, bool) {
    t.others
        .iter()
        .filter_map(|e| match e {
            Event::Meta { t, mtype: 0x59, data } if *t <= tick && data.len() >= 2 => Some((*t, (data[0] as i8).clamp(-7, 7), data[1] != 0)),
            _ => None,
        })
        .max_by_key(|x| x.0)
        .map_or((0, false), |x| (x.1, x.2))
}

/// Write the dialog's key / time signature at `at` (a measure's start) into
/// the master track's events: what differs from the values in force there.
/// `prev_sig` = the time signature of the measure before (None for the
/// first). Returns whether anything changed.
pub fn apply_key_time(t: &mut EditTrack, at: u32, key: (i8, bool), old_key: (i8, bool), sig: (u32, u32), old_sig: (u32, u32), prev_sig: Option<(u32, u32)>) -> bool {
    let key_changed = key != old_key;
    let sig_changed = sig != old_sig;
    if !key_changed && !sig_changed {
        return false;
    }
    if key_changed {
        t.others.retain(|e| !matches!(e, Event::Meta { t, mtype: 0x59, .. } if *t == at));
        t.others.push(Event::Meta { t: at, mtype: 0x59, data: vec![key.0 as u8, key.1 as u8] });
    }
    if sig_changed {
        t.others.retain(|e| !matches!(e, Event::Meta { t, mtype: 0x58, .. } if *t == at));
        // the same as the measure before: the signature there is enough
        if prev_sig != Some(sig) {
            let d = sig.1.clamp(1, 64).trailing_zeros() as u8;
            t.others.push(Event::Meta { t: at, mtype: 0x58, data: vec![sig.0.clamp(1, 99) as u8, d, 24, 8] });
        }
    }
    t.others.sort_by_key(|e| e.t());
    true
}

impl App {
    /// The dialog for the measure of `tick` with the song's values there.
    pub(super) fn open_key_time(&mut self, tick: u32) {
        let tm = xgworks_core::listev::TimeMap::new(&self.edit, self.ppqn);
        let (m, _, _) = tm.to_mbc(tick);
        let at = tm.from_mbc(m, 1, 0);
        let key = self.master_track().and_then(|i| self.edit.get(i)).map_or((0, false), |t| key_at(t, at));
        let beat = tm.beat_len(at).max(1);
        let (num, den) = (tm.bar_len(at) / beat, self.ppqn as u32 * 4 / beat);
        self.ks_dlg = Some(KsDlg { measure: m, sf: key.0, minor: key.1, num, den });
    }

    pub(super) fn key_time_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.ks_dlg.take() else { return };
        let mut act = 0;
        egui::Window::new("Key/Time Signature Settings").collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("kts").num_columns(2).show(ui, |ui| {
                ui.label("Measure");
                ui.add(egui::DragValue::new(&mut d.measure).range(1..=9999));
                ui.end_row();
                ui.label("Key");
                ui.horizontal(|ui| {
                    let names = if d.minor { &MINOR } else { &KEYS };
                    egui::ComboBox::from_id_source("kts_key").selected_text(names[(d.sf + 7) as usize]).show_ui(ui, |ui| {
                        for (k, n) in names.iter().enumerate() {
                            let sf = k as i8 - 7;
                            let acc = if sf == 0 { String::new() } else { format!("  ({}{})", sf.unsigned_abs(), if sf > 0 { "#" } else { "b" }) };
                            ui.selectable_value(&mut d.sf, sf, format!("{n}{acc}"));
                        }
                    });
                    ui.checkbox(&mut d.minor, "Minor");
                });
                ui.end_row();
                ui.label("Time signature");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut d.num).range(1..=32));
                    ui.label("/");
                    egui::ComboBox::from_id_source("kts_den").selected_text(d.den.to_string()).width(48.0).show_ui(ui, |ui| {
                        for v in [1u32, 2, 4, 8, 16, 32] {
                            ui.selectable_value(&mut d.den, v, v.to_string());
                        }
                    });
                });
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(egui::RichText::new("OK").strong()).clicked() {
                    act = 1;
                }
                if ui.button("Cancel").clicked() {
                    act = 2;
                }
            });
        });
        match act {
            1 => self.apply_key_time_dlg(&d),
            2 => {}
            _ => self.ks_dlg = Some(d),
        }
    }

    fn apply_key_time_dlg(&mut self, d: &KsDlg) {
        let Some(mi) = self.master_track() else { return };
        let tm = xgworks_core::listev::TimeMap::new(&self.edit, self.ppqn);
        let at = tm.from_mbc(d.measure, 1, 0);
        let old_key = key_at(&self.edit[mi], at);
        let sig_of = |t: u32| {
            let beat = tm.beat_len(t).max(1);
            (tm.bar_len(t) / beat, self.ppqn as u32 * 4 / beat)
        };
        let old_sig = sig_of(at);
        let prev = (d.measure > 1).then(|| sig_of(tm.from_mbc(d.measure - 1, 1, 0)));
        let mut t = self.edit[mi].clone();
        if apply_key_time(&mut t, at, (d.sf, d.minor), old_key, (d.num, d.den), old_sig, prev) {
            self.tv_snapshot("Key/Time Signature");
            self.edit[mi] = t;
            self.song_edited();
            self.status = format!("Measure {}: {} {}/{}.", d.measure, if d.minor { MINOR[(d.sf + 7) as usize] } else { KEYS[(d.sf + 7) as usize] }, d.num, d.den);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_time_written_at_the_measure() {
        let mut t = EditTrack::default();
        t.others.push(Event::Meta { t: 0, mtype: 0x58, data: vec![4, 2, 24, 8] });
        // measure 3 (tick 3840): D major, 3/4
        assert!(apply_key_time(&mut t, 3840, (2, false), (0, false), (3, 4), (4, 4), Some((4, 4))));
        assert_eq!(key_at(&t, 3840), (2, false));
        assert_eq!(key_at(&t, 3839), (0, false));
        assert!(t.others.iter().any(|e| matches!(e, Event::Meta { t: 3840, mtype: 0x58, data } if data[0] == 3 && data[1] == 2)));
        // nothing changed: nothing written
        let n = t.others.len();
        assert!(!apply_key_time(&mut t, 3840, (2, false), (2, false), (3, 4), (3, 4), Some((4, 4))));
        assert_eq!(t.others.len(), n);
        // back to the measure before's 4/4: its signature goes, none is added
        assert!(apply_key_time(&mut t, 3840, (2, false), (2, false), (4, 4), (3, 4), Some((4, 4))));
        assert!(!t.others.iter().any(|e| matches!(e, Event::Meta { t: 3840, mtype: 0x58, .. })));
        // a new key replaces the one there
        apply_key_time(&mut t, 3840, (-3, true), (2, false), (4, 4), (4, 4), Some((4, 4)));
        assert_eq!(t.others.iter().filter(|e| matches!(e, Event::Meta { mtype: 0x59, .. })).count(), 1);
        assert_eq!(key_at(&t, 5000), (-3, true));
    }
}
