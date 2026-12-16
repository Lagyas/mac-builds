//! Voice To Score on XGworks' own demo take (XG4\VtsDemo.wav, read at run time).
use xgworks_core::{listev::TimeMap, vts, wave};

#[test]
#[ignore]
fn vts_demo() {
    let Ok(b) = std::fs::read("F:/rea/XG4/VtsDemo.wav") else { return };
    println!("format {:?}", vts::wav_format(&b));
    let p = wave::decode_wav(&b).unwrap();
    let x = vts::channel(&p, 1);
    let t = std::time::Instant::now();
    let c = vts::convert(&x, p.rate, 0, &TimeMap::new(&[], 480), &vts::Params { diatonic: true, ..Default::default() });
    println!("{:.1} s audio in {:?}, key {:?}", p.len_ms() / 1000.0, t.elapsed(), c.key.map(|k| k.name()));
    for n in &c.notes {
        println!("{:6} {:5} {} v{}", n.tick, n.dur, xgworks_core::listev::note_name(n.pitch), n.vel);
    }
}
