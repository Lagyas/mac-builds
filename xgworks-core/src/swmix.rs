//! The SW1000XG Mixer (XGworks' plug-in SwMixer.dll, SwMixer.hlp): 14 audio
//! parts of the SW1000XG card — A1/A2 (its A/D inputs) and P1–P12 (WAVE
//! tracks played through it) — with Input, Dry, Rev, Cho, Var, Mute, Pan and
//! Volume, and the Master fader.
//!
//! Each control is an XG parameter of the card's A/D part (the address map
//! of `XGEditor\SW1000XG.tbl`), sent as `F0 43 1n 4C 10 pp ll dd F7`
//! (`FUN_10007943` / `FUN_10007a47`): pp = part 0–13, ll = Dry 11, Rev 13,
//! Cho 12, Var 14, Pan 0E, Vol 0B, Mute 35 (1 = sounding). The audio preset
//! (Audio Preset dialog) is the part's Bank Select LSB (category, SwAd*.ini
//! [Ad]) and Program (effect); the Input assignment is the 11 pp 01 block
//! (category 01 analog / 40 PCI, then the input's number).
//!
//! Settings files `.SWM` are INI files (`FUN_1000ce54`): [Master] 0, and per
//! part key "0".."13" in [Mute] [Type] [Lsb] [Pc] [Dry] [Rev] [Cho] [Var]
//! [Pan] [Vol]; Type = category << 7 | number.

use crate::{EditTrack, Event};

pub const PARTS: usize = 14;

/// XG parameter numbers of the A/D part (address 10 pp ll).
pub mod prm {
    pub const BANK_LSB: u8 = 0x02;
    pub const PROGRAM: u8 = 0x03;
    pub const VOL: u8 = 0x0B;
    pub const PAN: u8 = 0x0E;
    pub const DRY: u8 = 0x11;
    pub const CHO: u8 = 0x12;
    pub const REV: u8 = 0x13;
    pub const VAR: u8 = 0x14;
    pub const MUTE: u8 = 0x35;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwPart {
    /// Input assignment: category << 7 | number (category 1 = Analog, 0x40 = Pci).
    pub input: u16,
    /// Audio preset: Bank LSB (category) and Program (effect); 0x80 = not set.
    pub lsb: u8,
    pub pc: u8,
    pub dry: u8,
    pub rev: u8,
    pub cho: u8,
    pub var: u8,
    pub pan: u8,
    pub vol: u8,
    /// 1 = sounding, 0 = muted (the Mute button lit).
    pub mute: u8,
}

/// The standard input of part `p`: Part1 = Analog1, Part2 = Analog2, Part3 =
/// Pci1 … Part14 = Pci12 (Input Category dialog, "Standard").
pub fn standard_input(p: usize) -> u16 {
    if p < 2 { (1 << 7) | p as u16 } else { (0x40 << 7) | (p as u16 - 2) }
}

/// "A1" / "P3" as the Input box shows it.
pub fn input_label(v: u16) -> String {
    let (cat, n) = (v >> 7, v & 0x7F);
    match cat {
        1 => format!("A{}", n + 1),
        0x40 => format!("P{}", n + 1),
        _ => "--".into(),
    }
}

/// The Input Category dialog's choices: Analog1, Analog2, Pci1 … Pci12.
pub fn input_choices() -> Vec<(u16, String)> {
    (0..2u16).map(|n| ((1 << 7) | n, format!("Analog{}", n + 1))).chain((0..12u16).map(|n| ((0x40 << 7) | n, format!("Pci{}", n + 1)))).collect()
}

impl SwPart {
    pub fn initial(p: usize) -> SwPart {
        SwPart { input: standard_input(p), lsb: 0x80, pc: 0x80, dry: 127, rev: 0, cho: 0, var: 0, pan: 64, vol: 100, mute: 1 }
    }
    pub fn get(&self, ll: u8) -> u8 {
        match ll {
            prm::DRY => self.dry,
            prm::REV => self.rev,
            prm::CHO => self.cho,
            prm::VAR => self.var,
            prm::PAN => self.pan,
            prm::VOL => self.vol,
            prm::MUTE => self.mute,
            _ => 0,
        }
    }
    pub fn set(&mut self, ll: u8, v: u8) {
        let v = v & 0x7F;
        match ll {
            prm::DRY => self.dry = v,
            prm::REV => self.rev = v,
            prm::CHO => self.cho = v,
            prm::VAR => self.var = v,
            prm::PAN => self.pan = v.max(1),
            prm::VOL => self.vol = v,
            prm::MUTE => self.mute = v.min(1),
            prm::BANK_LSB => self.lsb = v,
            prm::PROGRAM => self.pc = v,
            _ => {}
        }
    }
    /// Part of the A/D inputs (true) or of the WAVE (Pci) inputs.
    pub fn analog(&self) -> bool {
        self.input >> 7 == 1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwMix {
    pub parts: [SwPart; PARTS],
    pub master: u8,
}

impl Default for SwMix {
    fn default() -> Self {
        SwMix { parts: std::array::from_fn(SwPart::initial), master: 127 }
    }
}

/// One parameter change: `F0 43 1n 4C 10 pp ll dd F7` (n = device number 0–15).
pub fn param_msg(dev: u8, part: usize, ll: u8, v: u8) -> Vec<u8> {
    vec![0xF0, 0x43, 0x10 | (dev & 0x0F), 0x4C, 0x10, part as u8 & 0x0F, ll, v & 0x7F, 0xF7]
}

/// The Input assignment of a part: 11 pp 01 = category, 0, number.
pub fn input_msg(dev: u8, part: usize, input: u16) -> Vec<u8> {
    vec![0xF0, 0x43, 0x10 | (dev & 0x0F), 0x4C, 0x11, part as u8 & 0x0F, 0x01, (input >> 7) as u8 & 0x7F, 0, input as u8 & 0x7F, 0xF7]
}

/// The order the knobs and buttons are sent / inserted in.
pub const CONTROLS: [u8; 7] = [prm::DRY, prm::REV, prm::CHO, prm::VAR, prm::MUTE, prm::PAN, prm::VOL];

impl SwMix {
    /// Everything of one part (Send / Insert), or only what differs from the
    /// initial settings (Insert ▸ Offset).
    pub fn part_msgs(&self, dev: u8, p: usize, only_changed: bool) -> Vec<Vec<u8>> {
        let (s, d) = (&self.parts[p], SwPart::initial(p));
        let mut v = Vec::new();
        if !only_changed || s.input != d.input {
            v.push(input_msg(dev, p, s.input));
        }
        if s.lsb < 0x80 && s.pc < 0x80 && (!only_changed || (s.lsb, s.pc) != (d.lsb, d.pc)) {
            v.push(param_msg(dev, p, prm::BANK_LSB, s.lsb));
            v.push(param_msg(dev, p, prm::PROGRAM, s.pc));
        }
        for ll in CONTROLS {
            if !only_changed || s.get(ll) != d.get(ll) {
                v.push(param_msg(dev, p, ll, s.get(ll)));
            }
        }
        v
    }

    pub fn all_msgs(&self, dev: u8, only_changed: bool) -> Vec<Vec<u8>> {
        (0..PARTS).flat_map(|p| self.part_msgs(dev, p, only_changed)).collect()
    }

    /// Follow one SysEx of the song (Play Monitor); true if it was one of ours.
    pub fn apply(&mut self, m: &[u8]) -> bool {
        let m = m.strip_prefix(&[0xF0]).unwrap_or(m);
        if m.len() < 7 || m[0] != 0x43 || m[1] & 0xF0 != 0x10 || m[2] != 0x4C {
            return false;
        }
        let p = m[4] as usize;
        if p >= PARTS {
            return false;
        }
        match m[3] {
            0x10 => self.parts[p].set(m[5], m[6]),
            0x11 if m[5] == 0x01 && m.len() >= 9 => self.parts[p].input = (m[6] as u16) << 7 | m[8] as u16 & 0x7F,
            _ => return false,
        }
        true
    }

    /// The mixer as the song sets it at `tick` (its SysEx up to there).
    pub fn at_tick(tracks: &[EditTrack], tick: u32) -> SwMix {
        let mut evs: Vec<(u32, &[u8])> = tracks
            .iter()
            .flat_map(|t| &t.others)
            .filter_map(|e| match e {
                Event::Sysex { t, data, .. } if *t <= tick => Some((*t, &data[..])),
                _ => None,
            })
            .collect();
        evs.sort_by_key(|x| x.0);
        let mut m = SwMix::default();
        for (_, d) in evs {
            m.apply(d);
        }
        m
    }

    // ---- .SWM files ----

    pub fn read_swm(text: &str) -> SwMix {
        let mut m = SwMix::default();
        let mut sec = String::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                sec = s.to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (Ok(k), Ok(v)) = (k.trim().parse::<usize>(), v.trim().parse::<u32>()) else { continue };
            if sec.eq_ignore_ascii_case("Master") {
                m.master = v.min(127) as u8;
                continue;
            }
            if k >= PARTS {
                continue;
            }
            let p = &mut m.parts[k];
            match sec.as_str() {
                "Mute" => p.mute = v.min(1) as u8,
                "Type" => p.input = v as u16,
                "Lsb" => p.lsb = v.min(0x80) as u8,
                "Pc" => p.pc = v.min(0x80) as u8,
                "Dry" => p.dry = v.min(127) as u8,
                "Rev" => p.rev = v.min(127) as u8,
                "Cho" => p.cho = v.min(127) as u8,
                "Var" => p.var = v.min(127) as u8,
                "Pan" => p.pan = v.clamp(1, 127) as u8,
                "Vol" => p.vol = v.min(127) as u8,
                _ => {}
            }
        }
        m
    }

    pub fn write_swm(&self) -> String {
        let mut t = format!("[Master]\r\n0={}\r\n", self.master);
        let secs: [(&str, fn(&SwPart) -> u32); 10] = [
            ("Mute", |p| p.mute as u32),
            ("Type", |p| p.input as u32),
            ("Lsb", |p| p.lsb as u32),
            ("Pc", |p| p.pc as u32),
            ("Dry", |p| p.dry as u32),
            ("Rev", |p| p.rev as u32),
            ("Cho", |p| p.cho as u32),
            ("Var", |p| p.var as u32),
            ("Pan", |p| p.pan as u32),
            ("Vol", |p| p.vol as u32),
        ];
        for (name, f) in secs {
            t += &format!("[{name}]\r\n");
            for (k, p) in self.parts.iter().enumerate() {
                t += &format!("{k}={}\r\n", f(p));
            }
        }
        t
    }
}

/// The audio preset lists (SwAd1.ini for the A/D parts, SwAd2.ini for the
/// Pci parts): [Ad] category number → name, then each category's effects.
#[derive(Clone, Debug, Default)]
pub struct AdPresets {
    pub categories: Vec<(u8, String, Vec<(u8, String)>)>,
}

impl AdPresets {
    pub fn parse(text: &str) -> AdPresets {
        let mut secs: Vec<(String, Vec<(u8, String)>)> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                secs.push((s.to_string(), Vec::new()));
            } else if let (Some((k, v)), Some(last)) = (line.split_once('='), secs.last_mut()) {
                if let Ok(k) = k.trim().parse::<u8>() {
                    last.1.push((k, v.trim().to_string()));
                }
            }
        }
        let find = |n: &str| secs.iter().find(|s| s.0.eq_ignore_ascii_case(n)).map(|s| s.1.clone()).unwrap_or_default();
        let categories = find("Ad").into_iter().map(|(k, name)| (k, name.clone(), find(&name))).collect();
        AdPresets { categories }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_and_monitor() {
        let mut m = SwMix::default();
        assert_eq!(param_msg(0, 3, prm::DRY, 100), vec![0xF0, 0x43, 0x10, 0x4C, 0x10, 0x03, 0x11, 100, 0xF7]);
        assert_eq!((input_label(m.parts[0].input), input_label(m.parts[13].input)), ("A1".to_string(), "P12".to_string()));
        // initial settings: Offset inserts nothing
        assert!(m.all_msgs(0, true).is_empty());
        assert_eq!(m.all_msgs(0, false).len(), PARTS * 8);
        m.parts[2].pan = 20;
        m.parts[5].input = standard_input(0);
        let ch = m.all_msgs(1, true);
        assert_eq!(ch.len(), 2);
        // the song's events set the mixer back
        let mut n = SwMix::default();
        for msg in &ch {
            assert!(n.apply(msg));
        }
        assert_eq!(n, m);
        assert!(!n.apply(&[0xF0, 0x43, 0x10, 0x4C, 0x08, 0x00, 0x07, 1, 0xF7])); // an XG part, not ours
    }

    #[test]
    fn swm_files_and_presets() {
        let mut m = SwMix::default();
        m.master = 90;
        m.parts[1] = SwPart { lsb: 0, pc: 5, dry: 1, rev: 2, cho: 3, var: 4, pan: 5, vol: 6, mute: 0, ..m.parts[1] };
        let t = m.write_swm();
        assert!(t.contains("[Type]\r\n0=128\r\n1=129\r\n2=8192"));
        assert_eq!(SwMix::read_swm(&t), m);
        let ad = AdPresets::parse("[Ad]\n0=Mic\n18=Stereo Keyboard\n[Mic]\n0=Off\n1=Mic\n[Stereo Keyboard]\n0=Off\n");
        assert_eq!(ad.categories.len(), 2);
        assert_eq!((ad.categories[1].0, ad.categories[0].2[1].1.as_str()), (18, "Mic"));
    }
}
