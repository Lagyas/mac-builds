//! The real Art.dll templates (F:\rea\XG4\ArtData) when present.
use xgworks_core::artic::*;
use xgworks_core::jobs::Scope;
use xgworks_core::{EditNote, EditTrack};

const DIR: &str = "F:/rea/XG4/ArtData";

fn load(d: &str, f: &str) -> Option<Vec<u8>> {
    std::fs::read(format!("{DIR}/{d}/{f}")).ok()
}

#[test]
fn every_default_template_plays() {
    if load("Mordent", "mord05.MID").is_none() {
        return;
    }
    for (kind, name) in ALL {
        let Some((_, files, dflt)) = kind.templates() else { continue };
        for (k, f) in files.iter().enumerate() {
            let mut tr = vec![EditTrack { notes: vec![EditNote { tick: 1920, dur: 960, pitch: 67, vel: 90 }], ..Default::default() }];
            let o = Opts { kind, file: k, acc_up: None, acc_dn: None, expr_from: 64, expr_to: 127 };
            let n = apply(&mut tr, &Scope::track(0, 0, 100_000), &o, 480, &load).unwrap_or_else(|e| panic!("{name} {f}: {e}"));
            assert_eq!(n, 1);
            let notes = &tr[0].notes;
            assert!(notes.len() >= 2, "{name} {f}: {} note(s)", notes.len());
            // inside the note, first one on time with the note's velocity
            assert!(notes.iter().all(|x| x.tick >= 1920 && x.tick + x.dur <= 2880), "{name} {f}");
            assert_eq!((notes[0].tick, notes[0].vel), (1920, 90), "{name} {f}");
            // only the note and its neighbours (F / A around G in C major)
            assert!(notes.iter().all(|x| [65, 67, 69].contains(&x.pitch)), "{name} {f}: {:?}", notes.iter().map(|x| x.pitch).collect::<Vec<_>>());
            if k == dflt && matches!(kind, Artic::Mordent) {
                assert_eq!(notes.iter().map(|x| x.pitch).collect::<Vec<_>>(), vec![67, 65, 67]);
            }
        }
    }
}
