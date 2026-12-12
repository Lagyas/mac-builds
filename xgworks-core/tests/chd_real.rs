//! The Guitar Arranger's chord files (F:\rea\XG4\*.chd) when present.
use xgworks_core::gtrtab::*;

#[test]
fn every_chord_is_playable_in_standard_tuning() {
    for f in ["lo.chd", "hi1.chd", "hi2.chd"] {
        let Ok(b) = std::fs::read(format!("F:/rea/XG4/{f}")) else { return };
        let c = parse_chd(&String::from_utf8_lossy(&b));
        for root in 0..12 {
            for typ in 0..34 {
                let n = chord_notes(&c[root][typ], TUNINGS[0].1);
                let played = n.iter().filter(|x| x.is_some()).count();
                assert!(played >= 2, "{f} root {root} type {typ}: {:?}", c[root][typ]);
                // (some voicings leave the root out, as jazz voicings do)
            }
        }
    }
}

#[test]
fn every_bend_technique_reads() {
    for (dir, name, files) in BENDS {
        for f in files {
            let Ok(b) = std::fs::read(format!("F:/rea/XG4/Pb/{dir}/{f}.mid")) else { return };
            let (curve, range) = bend_template(&b, 480).unwrap_or_else(|| panic!("{name} {f}: no bends"));
            assert!(curve.len() >= 3 && range == 12, "{name} {f}: {} bends, range {range}", curve.len());
        }
    }
}
