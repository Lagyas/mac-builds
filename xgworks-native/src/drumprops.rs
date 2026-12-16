//! Drum window ▸ right-click an instrument button ▸ Properties (XGworks menu
//! 6010, command 46100 → XGworks.exe 0x5f171f; dialog 6301 "Instrument's
//! Information"; Drum.hlp "ドラムのプロパティダイアログ"): the button's drum
//! kit, instrument and drum mark colour. Another kit renames every button
//! from that kit (only the display - the song's program change stays), another
//! instrument shows that one on this button (the two rows swap), the colour
//! is the one of the instrument's drum marks. OK / Update / Cancel; the
//! window keeps it while it is open.
//!
//! Kits and their instruments come from XGworks' inst.ini ([Drum Kit] and a
//! section per kit, Standard Kit for the notes a kit does not list), read at
//! run time from XG4.

use super::{ini_section, App};
use crate::pianoroll::{kind_colour, DrumMap, RollState};
use eframe::egui;

/// The colours of the drum marks (inst.ini InstColor 0 … 5).
const KINDS: [&str; 6] = ["Snare / brush", "Percussion", "Kick", "Hi-hat", "Cymbal", "Tom"];

pub struct DrumDlg {
    /// The Drum window (its id in open_rolls).
    roll: u64,
    /// The note the button shows now.
    note: u8,
    kit: String,
    inst: u8,
    kind: u8,
}

/// Kit names of inst.ini [Drum Kit] (1 = … nKit), trimmed.
pub fn kit_names(inst: &str) -> Vec<String> {
    let mut v = ini_section(inst, "Drum Kit");
    v.sort_by_key(|k| k.0);
    v.into_iter().filter(|k| k.0 > 0).map(|k| k.1.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// A kit's instrument names per note (the Standard Kit's where the kit has
/// none); 128 entries, "" = no instrument.
pub fn kit_instruments(inst: &str, kit: &str) -> Vec<String> {
    let mut names = vec![String::new(); 128];
    let usable = |s: &str| !s.trim().is_empty() && !s.starts_with('*');
    for sec in ["Standard Kit", kit] {
        for (n, s) in ini_section(inst, sec) {
            if (n as usize) < 128 && usable(&s) {
                names[n as usize] = s.trim().to_string();
            }
        }
    }
    names
}

/// The Drum window's map with its own settings: kit, row order, colours.
pub fn apply_drum_props(mut m: DrumMap, st: &RollState, inst: &str) -> DrumMap {
    if let Some(kit) = &st.drum_kit {
        m.names = kit_instruments(inst, kit).into_iter().map(|s| if s.is_empty() { "************".to_string() } else { s }).collect();
    }
    if let Some(o) = st.drum_order {
        m.order = o;
    }
    for &(n, k) in &st.drum_kinds {
        m.kinds[n as usize & 127] = k;
    }
    m
}

/// `note` shown on `row_note`'s button: the two rows swap.
pub fn swap_rows(order: &mut [u8; 128], a: u8, b: u8) {
    let (Some(i), Some(j)) = (order.iter().position(|&n| n == a), order.iter().position(|&n| n == b)) else { return };
    order.swap(i, j);
}

impl App {
    /// The dialog for `note`'s button of Drum window `roll`.
    pub(super) fn open_drum_props(&mut self, roll: u64, note: u8) {
        let Some((_, st)) = self.open_rolls.iter().find(|(id, _)| *id == roll) else { return };
        let kit = st.drum_kit.clone().unwrap_or_else(|| self.track_kit(st.track));
        let kind = st.drum.as_ref().map_or(1, |d| d.kinds[note as usize & 127]);
        self.drum_dlg = Some(DrumDlg { roll, note, kit, inst: note, kind });
    }

    /// The track's kit by its bank / program (inst.ini name), else Standard Kit.
    fn track_kit(&self, ti: usize) -> String {
        let (msb, prog) = self.mix.get(ti).map_or((0, 0), |m| (m.bank_msb, m.program));
        let msb = if msb == 0 && self.edit.get(ti).is_some_and(|t| t.channel & 0x0F == 9) { 127 } else { msb };
        let kits = kit_names(&self.inst_ini);
        self.list_names
            .voice(msb, 0, prog)
            .map(|v| v.trim().to_string())
            .filter(|v| kits.iter().any(|k| k == v))
            .unwrap_or_else(|| "Standard Kit".to_string())
    }

    pub(super) fn drum_props_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.drum_dlg.take() else { return };
        if !self.open_rolls.iter().any(|(id, _)| *id == d.roll) {
            return;
        }
        let kits = kit_names(&self.inst_ini);
        let names = kit_instruments(&self.inst_ini, &d.kit);
        let mut act = 0;
        egui::Window::new("Instrument's Information").collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("drum_props").num_columns(2).show(ui, |ui| {
                ui.label("Drum Kit");
                egui::ComboBox::from_id_source("dp_kit").selected_text(d.kit.as_str()).width(180.0).show_ui(ui, |ui| {
                    for k in &kits {
                        ui.selectable_value(&mut d.kit, k.clone(), k.as_str());
                    }
                });
                ui.end_row();
                ui.label("Instrument");
                let shown = |n: u8| format!("{:3}  {}", n, if names[n as usize].is_empty() { "************" } else { names[n as usize].as_str() });
                egui::ComboBox::from_id_source("dp_inst").selected_text(shown(d.inst)).width(180.0).show_ui(ui, |ui| {
                    for n in 0..128u8 {
                        if !names[n as usize].is_empty() || n == d.inst {
                            ui.selectable_value(&mut d.inst, n, shown(n));
                        }
                    }
                });
                ui.end_row();
                ui.label("Color");
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 6.0, kind_colour(d.kind));
                    egui::ComboBox::from_id_source("dp_kind").selected_text(KINDS[d.kind as usize % 6]).width(150.0).show_ui(ui, |ui| {
                        for (k, name) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut d.kind, k as u8, *name);
                        }
                    });
                });
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(egui::RichText::new("OK").strong()).clicked() {
                    act = 1;
                }
                if ui.button("Update").clicked() {
                    act = 2;
                }
                if ui.button("Cancel").clicked() {
                    act = 3;
                }
            });
        });
        if act == 1 || act == 2 {
            self.apply_drum_dlg(&mut d);
        }
        if act == 0 || act == 2 {
            self.drum_dlg = Some(d);
        }
    }

    fn apply_drum_dlg(&mut self, d: &mut DrumDlg) {
        let Some((_, st)) = self.open_rolls.iter_mut().find(|(id, _)| *id == d.roll) else { return };
        st.drum_kit = Some(d.kit.clone());
        if d.inst != d.note {
            let mut order = st.drum_order.or_else(|| st.drum.as_ref().map(|m| m.order)).unwrap_or_else(|| {
                let mut o = [0u8; 128];
                for (i, v) in o.iter_mut().enumerate() {
                    *v = 127 - i as u8;
                }
                o
            });
            swap_rows(&mut order, d.note, d.inst);
            st.drum_order = Some(order);
            d.note = d.inst;
        }
        st.drum_kinds.retain(|x| x.0 != d.note);
        st.drum_kinds.push((d.note, d.kind));
        self.status = format!("Drum: {} - {}.", d.kit, kit_instruments(&self.inst_ini, &d.kit)[d.note as usize & 127]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[Drum Kit]\nnKit=2\n1=Standard Kit\n2=Room Kit \n[Standard Kit]\n36=BD Std\n38=SD Std\n40=************\n[Room Kit]\n38=SD Room\n[User]\n";

    #[test]
    fn kits_and_instruments() {
        assert_eq!(kit_names(INI), vec!["Standard Kit", "Room Kit"]);
        let n = kit_instruments(INI, "Room Kit");
        assert_eq!((n[36].as_str(), n[38].as_str(), n[40].as_str()), ("BD Std", "SD Room", ""));
        let mut o = [0u8; 128];
        for (i, v) in o.iter_mut().enumerate() {
            *v = i as u8;
        }
        swap_rows(&mut o, 36, 38);
        assert_eq!((o[36], o[38]), (38, 36));
    }
}
