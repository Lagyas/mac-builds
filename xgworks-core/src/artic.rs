//! Score articulations as MIDI data, after XGworks' Art.dll (the "Score
//! Articulation" of its Staff window), applied to notes directly — what the
//! original's "expand to MIDI data" leaves in the song.
//!
//! Defaults from Art.dll: gate rates (`CArt::GetDfltHGateRate`): staccato
//! 30 %, tenuto 100 %, staccatissimo 15 %, mezzo-staccato 60 %; the new gate
//! = value × rate / 100 (`GetNewGateTime`). Accents add to the velocity
//! (`GetDfltHDynSValue`, `GetNewVelocity` clamps 0..127): sfz / fz / rfz /
//! sf / sff +30, accent 1 +20, accents 2 / 3 +10; sfp and fp drop the
//! expression 96 → 48, pf raises it 48 → 96 (`GetDfltHDynEValue`).
//!
//! Ornaments play recorded templates (`XG4\ArtData\<kind>\*.MID`, read at
//! run time; `CArt::GetNoteDirName`, default files `GetDfltHNoteFileNum`):
//! Turn turn01, TenkaiTurn (inverted) turn03, PrallTriller mord01,
//! FukuPrallTriller mord03, Mordent mord05, FukuMordent mord06, Trill
//! tril05, Trml (tremolo) trml01. A template is played around middle C:
//! its C notes become the note, higher ones its upper neighbour, lower ones
//! its lower neighbour in the key at that place (or with the accidental
//! chosen). The first note keeps the note's velocity, the others keep the
//! template's differences. A note at least as long as the template's notes
//! plays it in its own timing, its last note held to the note's end;
//! a shorter one squeezes it into the note (`FUN_10044810`, `FUN_10040f20`,
//! `FUN_10040c70`, `FUN_10044730`).

use crate::jobs::Scope;
use crate::{EditNote, EditTrack, Event};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Artic {
    Staccato,
    Tenuto,
    Staccatissimo,
    MezzoStaccato,
    Accent1,
    Accent2,
    Accent3,
    Sfz,
    Fz,
    Rfz,
    Sf,
    Sff,
    Sfp,
    Fp,
    Pf,
    Turn,
    InvertedTurn,
    PrallTriller,
    DoublePrallTriller,
    Mordent,
    DoubleMordent,
    Trill,
    Tremolo8,
    Tremolo16,
    Tremolo32,
    Crescendo,
    Decrescendo,
    Pedal,
}

pub const ALL: [(Artic, &str); 28] = [
    (Artic::Staccato, "Staccato"),
    (Artic::Tenuto, "Tenuto"),
    (Artic::Staccatissimo, "Staccatissimo"),
    (Artic::MezzoStaccato, "Mezzo-staccato"),
    (Artic::Accent1, "Accent 1"),
    (Artic::Accent2, "Accent 2"),
    (Artic::Accent3, "Accent 3"),
    (Artic::Sfz, "sfz (sforzando)"),
    (Artic::Fz, "fz (forzando)"),
    (Artic::Rfz, "rfz (rinforzando)"),
    (Artic::Sf, "sf (sforzando forte)"),
    (Artic::Sff, "sff (sforzatissimo)"),
    (Artic::Sfp, "sfp (sforzando piano)"),
    (Artic::Fp, "fp (forte piano)"),
    (Artic::Pf, "pf (piano forte)"),
    (Artic::Turn, "Turn"),
    (Artic::InvertedTurn, "Inverted turn"),
    (Artic::PrallTriller, "Pralltriller"),
    (Artic::DoublePrallTriller, "Double pralltriller"),
    (Artic::Mordent, "Mordent"),
    (Artic::DoubleMordent, "Double mordent"),
    (Artic::Trill, "Trill"),
    (Artic::Tremolo8, "Tremolo (8th)"),
    (Artic::Tremolo16, "Tremolo (16th)"),
    (Artic::Tremolo32, "Tremolo (32nd)"),
    (Artic::Crescendo, "Crescendo (expression)"),
    (Artic::Decrescendo, "Decrescendo (expression)"),
    (Artic::Pedal, "Con pedale (sustain)"),
];

impl Artic {
    /// The ArtData folder, its template files and the default one.
    pub fn templates(self) -> Option<(&'static str, &'static [&'static str], usize)> {
        Some(match self {
            Artic::Turn => ("Turn", &["turn01", "turn02", "turn04", "turn05", "turn06", "turn08", "turn10"], 0),
            Artic::InvertedTurn => ("TenkaiTurn", &["turn03", "turn07", "turn09", "turn11", "turn27"], 0),
            Artic::PrallTriller => ("PrallTriller", &["mord01", "mord02", "mord11", "mord13"], 0),
            Artic::DoublePrallTriller => ("FukuPrallTriller", &["mord03", "mord04", "mord07", "mord08", "mord09", "mord10", "mord17", "mord20"], 0),
            Artic::Mordent => ("Mordent", &["mord05", "mord23", "mord24"], 0),
            Artic::DoubleMordent => ("FukuMordent", &["mord06", "mord25", "mord28"], 0),
            Artic::Trill => ("Trill", &["tril01", "tril02", "tril03", "tril04", "tril05", "tril06", "tril07"], 4),
            Artic::Tremolo8 | Artic::Tremolo16 | Artic::Tremolo32 => ("Trml", &["trml01", "trml03"], 0),
            _ => return None,
        })
    }
    fn gate_rate(self) -> Option<u32> {
        Some(match self {
            Artic::Staccato => 30,
            Artic::Tenuto => 100,
            Artic::Staccatissimo => 15,
            Artic::MezzoStaccato => 60,
            _ => return None,
        })
    }
    fn vel_add(self) -> Option<i32> {
        Some(match self {
            Artic::Sfz | Artic::Fz | Artic::Rfz | Artic::Sf | Artic::Sff => 30,
            Artic::Accent1 => 20,
            Artic::Accent2 | Artic::Accent3 => 10,
            _ => return None,
        })
    }
    fn expr(self) -> Option<(u8, u8)> {
        Some(match self {
            Artic::Sfp | Artic::Fp => (96, 48),
            Artic::Pf => (48, 96),
            _ => return None,
        })
    }
}

/// A template: its notes (tick, pitch, velocity, gate) in the song's ticks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub notes: Vec<(u32, u8, u8, u32)>,
}

impl Template {
    /// From an ArtData MIDI file, scaled to `ppqn`.
    pub fn from_mid(bytes: &[u8], ppqn: u16) -> Option<Template> {
        let (tracks, tp) = crate::edit_model(bytes);
        let k = ppqn as f64 / tp.max(1) as f64;
        let mut notes: Vec<(u32, u8, u8, u32)> = tracks
            .iter()
            .flat_map(|t| &t.notes)
            .map(|n| ((n.tick as f64 * k).round() as u32, n.pitch, n.vel, ((n.dur as f64 * k).round() as u32).max(1)))
            .collect();
        notes.sort();
        (!notes.is_empty()).then_some(Template { notes })
    }
    fn gate_sum(&self) -> u32 {
        self.notes.iter().map(|n| n.3).sum()
    }
    fn span(&self) -> u32 {
        self.notes.iter().map(|n| n.0 + n.3).max().unwrap_or(1).max(1)
    }
}

/// The key at a tick: (sharps / flats, minor) from the song's key signatures.
pub fn key_at(tracks: &[EditTrack], tick: u32) -> (i8, bool) {
    let mut best: Option<(u32, i8, bool)> = None;
    for e in tracks.iter().flat_map(|t| &t.others) {
        if let Event::Meta { t, mtype: 0x59, data } = e {
            if *t <= tick && data.len() >= 2 && best.is_none_or(|b| *t >= b.0) {
                best = Some((*t, data[0] as i8, data[1] != 0));
            }
        }
    }
    best.map_or((0, false), |b| (b.1, b.2))
}

/// The scale's pitch classes of a key signature (the major key's notes).
fn scale(sf: i8) -> [u8; 7] {
    let tonic = (sf as i32 * 7).rem_euclid(12);
    [0, 2, 4, 5, 7, 9, 11].map(|s| ((tonic + s) % 12) as u8)
}

/// The note's upper / lower neighbour: the next note of the key's scale, or
/// with an accidental chosen (−2 … +2), the next letter name altered so.
pub fn neighbour(note: u8, up: bool, sf: i8, acc: Option<i8>) -> u8 {
    let sc = match acc {
        Some(_) => scale(0),
        None => scale(sf),
    };
    let step = |n: i32| if up { n + 1 } else { n - 1 };
    let mut n = step(note as i32);
    // the letter of the note itself: skip to the next letter when the note
    // is altered (C# goes to D / B, not to the D of C)
    while (0..128).contains(&n) && !sc.contains(&((n.rem_euclid(12)) as u8)) {
        n = step(n);
    }
    let n = n + acc.unwrap_or(0) as i32;
    n.clamp(0, 127) as u8
}

/// The notes a template makes of `n` (`FUN_10044810`).
pub fn ornament(n: &EditNote, t: &Template, sf: i8, acc_up: Option<i8>, acc_dn: Option<i8>, tile: bool) -> Vec<EditNote> {
    let mut src = t.notes.clone();
    // tremolo / trill: the pattern repeats over a long note
    if tile && n.dur > t.span() {
        let period = t.span();
        let mut k = 1;
        while period * k < n.dur {
            src.extend(t.notes.iter().map(|x| (x.0 + period * k, x.1, x.2, x.3)));
            k += 1;
        }
        src.retain(|x| x.0 < n.dur);
    }
    let v0 = src.first().map_or(n.vel, |x| x.2) as i32 - n.vel as i32;
    let whole = n.dur >= t.gate_sum() || tile;
    let span = src.iter().map(|x| x.0 + x.3).max().unwrap_or(1).max(1) as u64;
    let mut out: Vec<EditNote> = src
        .iter()
        .enumerate()
        .map(|(i, &(tk, p, v, g))| {
            let pitch = if p % 12 == 0 {
                n.pitch
            } else {
                neighbour(n.pitch, p > 60, sf, if p > 60 { acc_up } else { acc_dn })
            };
            let vel = if i == 0 { n.vel } else { (v as i32 - v0).clamp(1, 127) as u8 };
            let (tick, dur) = if whole {
                (n.tick + tk, g)
            } else {
                (n.tick + (n.dur as u64 * tk as u64 / span) as u32, ((n.dur as u64 * g as u64 / span) as u32).max(1))
            };
            EditNote { tick, dur, pitch, vel }
        })
        .collect();
    // nothing starts after the note; the last note holds to its end
    // (FUN_10044730)
    let end = n.tick + n.dur;
    out.retain(|x| x.tick < end);
    if let Some(last) = out.last_mut() {
        if last.tick < end {
            last.dur = end - last.tick;
        }
    }
    for x in &mut out {
        if x.tick + x.dur > end {
            x.dur = end.saturating_sub(x.tick).max(1);
        }
    }
    out
}

/// Options of the Articulation job.
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    pub kind: Artic,
    /// Template file (index into `Artic::templates`).
    pub file: usize,
    pub acc_up: Option<i8>,
    pub acc_dn: Option<i8>,
    /// Crescendo / decrescendo: expression from → to.
    pub expr_from: u8,
    pub expr_to: u8,
}

/// Apply an articulation to the notes in scope; `template(dir, file)` reads
/// `ArtData\dir\file.MID`. Returns how many notes it touched.
pub fn apply(tracks: &mut [EditTrack], sc: &Scope, o: &Opts, ppqn: u16, template: &dyn Fn(&str, &str) -> Option<Vec<u8>>) -> Result<usize, String> {
    let tpl = match o.kind.templates() {
        Some((dir, files, _)) => {
            let f = files.get(o.file).copied().unwrap_or(files[0]);
            let b = template(dir, &format!("{f}.MID")).ok_or_else(|| format!("XG4\\ArtData\\{dir}\\{f}.MID not found."))?;
            Some(Template::from_mid(&b, ppqn).ok_or_else(|| format!("{f}.MID holds no notes."))?)
        }
        None => None,
    };
    let keys: Vec<(u32, i8)> = {
        let all: &[EditTrack] = tracks;
        let mut v: Vec<(u32, i8)> = all
            .iter()
            .flat_map(|t| &t.others)
            .filter_map(|e| match e {
                Event::Meta { t, mtype: 0x59, data } if data.len() >= 2 => Some((*t, data[0] as i8)),
                _ => None,
            })
            .collect();
        v.sort();
        v
    };
    let sf_at = |tick: u32| keys.iter().rev().find(|k| k.0 <= tick).map_or(0, |k| k.1);
    let mut count = 0;
    let mut tis: Vec<usize> = sc.spans.iter().map(|s| s.0).collect();
    tis.sort();
    tis.dedup();
    for ti in tis {
        let t = &mut tracks[ti];
        let ch = t.channel & 0x0F;
        let idx: Vec<usize> = (0..t.notes.len()).filter(|&i| sc.note_in(ti, &t.notes[i])).collect();
        if idx.is_empty() {
            continue;
        }
        count += idx.len();
        let onsets: Vec<u32> = {
            let mut v: Vec<u32> = t.notes.iter().map(|n| n.tick).collect();
            v.sort();
            v.dedup();
            v
        };
        let cc = |tick: u32, c: u8, v: u8| Event::Chan { t: tick, data: vec![0xB0 | ch, c, v] };
        match o.kind {
            k if k.gate_rate().is_some() => {
                let rate = k.gate_rate().unwrap();
                for &i in &idx {
                    let n = t.notes[i].clone();
                    // the note's value: up to the next note, else its gate
                    let next = onsets.iter().find(|&&x| x > n.tick).copied();
                    let value = next.map_or(n.dur, |x| (x - n.tick).min(n.dur.max(1) * 2));
                    t.notes[i].dur = (value * rate / 100).max(1);
                }
            }
            k if k.vel_add().is_some() => {
                let add = k.vel_add().unwrap();
                for &i in &idx {
                    t.notes[i].vel = (t.notes[i].vel as i32 + add).clamp(1, 127) as u8;
                }
            }
            k if k.expr().is_some() => {
                let (s, e) = k.expr().unwrap();
                for &i in &idx {
                    let n = t.notes[i].clone();
                    t.others.push(cc(n.tick, 11, s));
                    t.others.push(cc(n.tick + (n.dur / 4).max(1), 11, e));
                }
            }
            Artic::Crescendo | Artic::Decrescendo => {
                let a = t.notes[idx[0]].tick;
                let b = idx.iter().map(|&i| t.notes[i].tick + t.notes[i].dur).max().unwrap_or(a + 1);
                let step = (ppqn as u32 / 4).max(1);
                let n = ((b - a) / step).max(1);
                let (f, to) = (o.expr_from as i32, o.expr_to as i32);
                let mut last = -1;
                for s in 0..=n {
                    let v = f + (to - f) * s as i32 / n as i32;
                    if v != last {
                        t.others.push(cc(a + s * step.min(b - a), 11, v as u8));
                        last = v;
                    }
                }
            }
            Artic::Pedal => {
                let a = t.notes[idx[0]].tick;
                let b = idx.iter().map(|&i| t.notes[i].tick + t.notes[i].dur).max().unwrap_or(a + 1);
                t.others.push(cc(a, 64, 127));
                t.others.push(cc(b, 64, 0));
            }
            k => {
                let Some(tp) = &tpl else { continue };
                let tile = matches!(k, Artic::Trill | Artic::Tremolo8 | Artic::Tremolo16 | Artic::Tremolo32);
                let tp = match k {
                    // the tremolo's note value: the template's notes at 8th / 16th / 32nd steps
                    Artic::Tremolo8 | Artic::Tremolo16 | Artic::Tremolo32 => {
                        let step = ppqn as u32 * 4 / match k { Artic::Tremolo8 => 8, Artic::Tremolo16 => 16, _ => 32 };
                        Template { notes: tp.notes.iter().enumerate().map(|(i, x)| (i as u32 * step, x.1, x.2, (step * 4 / 5).max(1))).collect() }
                    }
                    _ => tp.clone(),
                };
                let mut add = Vec::new();
                for &i in idx.iter().rev() {
                    let n = t.notes.remove(i);
                    add.extend(ornament(&n, &tp, sf_at(n.tick), o.acc_up, o.acc_dn, tile));
                }
                t.notes.extend(add);
                t.notes.sort_by_key(|n| n.tick);
            }
        }
        t.others.sort_by_key(|e| e.t());
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mid(notes: &[(u32, u8, u8, u32)]) -> Vec<u8> {
        let mut t = EditTrack { name: "t".into(), ..Default::default() };
        t.notes = notes.iter().map(|&(tick, pitch, vel, dur)| EditNote { tick, dur, pitch, vel }).collect();
        crate::write_mid(&[t], 480)
    }

    #[test]
    fn neighbours_follow_the_key() {
        assert_eq!((neighbour(60, true, 0, None), neighbour(60, false, 0, None)), (62, 59));
        assert_eq!(neighbour(64, true, 0, None), 65); // E → F
        assert_eq!(neighbour(65, true, 2, None), 66); // F# in D major (F has F#)
        assert_eq!(neighbour(64, true, 0, Some(1)), 66); // E with a sharp above: F#
        assert_eq!(neighbour(62, false, 0, Some(-1)), 59); // D, flat below: C♭ = B
    }

    #[test]
    fn mordent_like_the_template() {
        // mord05: C 0..68, B 80..146, C 142.. (held)
        let tp = Template::from_mid(&mid(&[(0, 60, 72, 68), (80, 59, 63, 66), (142, 60, 65, 340)]), 480).unwrap();
        let n = EditNote { tick: 960, dur: 960, pitch: 67, vel: 100 };
        let out = ornament(&n, &tp, 0, None, None, false);
        let p: Vec<(u32, u8, u8, u32)> = out.iter().map(|x| (x.tick, x.pitch, x.vel, x.dur)).collect();
        assert_eq!(p, vec![(960, 67, 100, 68), (1040, 65, 91, 66), (1102, 67, 93, 818)]);
        // a short note squeezes it
        let short = ornament(&EditNote { tick: 0, dur: 120, pitch: 67, vel: 100 }, &tp, 0, None, None, false);
        assert!(short.iter().all(|x| x.tick + x.dur <= 120) && short.len() == 3);
    }

    #[test]
    fn gates_velocities_and_controls() {
        let mut tr = vec![EditTrack { channel: 2, notes: vec![EditNote { tick: 0, dur: 480, pitch: 60, vel: 80 }, EditNote { tick: 480, dur: 480, pitch: 62, vel: 80 }], ..Default::default() }];
        let sc = Scope::track(0, 0, 10_000);
        let o = |kind| Opts { kind, file: 0, acc_up: None, acc_dn: None, expr_from: 64, expr_to: 127 };
        let none = |_: &str, _: &str| None;
        apply(&mut tr, &sc, &o(Artic::Staccato), 480, &none).unwrap();
        assert_eq!(tr[0].notes[0].dur, 144);
        apply(&mut tr, &sc, &o(Artic::Sfz), 480, &none).unwrap();
        assert_eq!(tr[0].notes[1].vel, 110);
        apply(&mut tr, &sc, &o(Artic::Pedal), 480, &none).unwrap();
        assert!(tr[0].others.iter().any(|e| matches!(e, Event::Chan { t: 0, data } if data == &vec![0xB2, 64, 127])));
        apply(&mut tr, &sc, &o(Artic::Crescendo), 480, &none).unwrap();
        assert!(tr[0].others.iter().filter(|e| matches!(e, Event::Chan { data, .. } if data[1] == 11)).count() > 2);
        assert!(apply(&mut tr, &sc, &o(Artic::Trill), 480, &none).is_err()); // no ArtData
    }
}
