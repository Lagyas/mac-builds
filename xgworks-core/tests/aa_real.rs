//! Auto Arranger on a real song's melody (prints; F:\rea songs when present).
use xgworks_core::autoarr::*;
use xgworks_core::listev::TimeMap;

#[test]
fn real_song_melody() {
    let Ok(b) = std::fs::read("F:/rea/A dream of a dream.MID") else { return };
    let (tracks, ppqn) = xgworks_core::edit_model(&b);
    // the melody: the track with the most notes above middle C
    let ti = (0..tracks.len()).max_by_key(|&i| tracks[i].notes.iter().filter(|n| n.pitch >= 64 && tracks[i].channel != 9).count()).unwrap();
    let mel = melody(tracks[ti].notes.iter(), ppqn as u32);
    let key = detect_key(&mel);
    let tm = TimeMap::new(&tracks, ppqn);
    let a = arrange(&mel, &tm, 0, key).unwrap();
    let pc = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    let line: Vec<String> = a.chords.iter().take(24).map(|(t, c)| format!("{}:{}/{}", tm.to_mbc(*t).0, pc[c.root as usize], c.typ)).collect();
    println!("track {ti} '{}' key {} — {}", tracks[ti].name, key.name(), line.join(" "));
    let orig = song_chords(&tracks, 0, u32::MAX);
    println!("original XF chords: {}", orig.iter().take(16).map(|(t, c)| format!("{}:{}/{}", tm.to_mbc(*t).0, pc[c.root as usize], c.typ)).collect::<Vec<_>>().join(" "));
    assert!(!a.chords.is_empty());
}
