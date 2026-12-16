//! XGworks' WAVE tracks.
//!
//! A WAVE track is an S4WT row of Type 2; its blocks hold WAVE events
//! (`CSmf::LoadS4wWave`): status 0x4n, the length in ticks (BE32) and the
//! WAV file's name (var-len length + text) — the file itself stays outside
//! the song. "XGworks Original File with Wave" (`CSmf::SaveS4wWave`) also
//! puts the files into the song: an `S4WV` chunk after the score chunks
//! (`CSmf::SaveWave`): `01 00`, count BE32, then per file its name (BE32
//! length + text) and its bytes (BE32 length + data, 0 when it was missing).
//! The Track header's WavVol (+12) is the track's level.

use crate::{be_u32, read_varlen, textenc, write_varlen, EditTrack, Event};

/// A WAV file the song carries (`S4WV`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveFile {
    pub name: String,
    pub data: Vec<u8>,
}

pub fn parse_s4wv(p: &[u8]) -> Vec<WaveFile> {
    let mut out = Vec::new();
    if p.len() < 6 {
        return out;
    }
    let n = be_u32(p, 2) as usize;
    let mut i = 6;
    for _ in 0..n {
        if i + 4 > p.len() {
            break;
        }
        let l = be_u32(p, i) as usize;
        i += 4;
        let name = textenc::decode(&p[i..(i + l).min(p.len())]);
        i += l;
        if i + 4 > p.len() {
            break;
        }
        let l = be_u32(p, i) as usize;
        i += 4;
        let data = p[i.min(p.len())..(i + l).min(p.len())].to_vec();
        i += l;
        out.push(WaveFile { name, data });
    }
    out
}

pub fn encode_s4wv(files: &[WaveFile]) -> Vec<u8> {
    let mut p = vec![1, 0];
    p.extend((files.len() as u32).to_be_bytes());
    for f in files {
        let name = textenc::encode(&f.name);
        p.extend((name.len() as u32).to_be_bytes());
        p.extend(name);
        p.extend((f.data.len() as u32).to_be_bytes());
        p.extend(&f.data);
    }
    p
}

/// A WAVE event: the wave out port (low nibble of the status), its length
/// in ticks and the file.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveEvent {
    pub port: u8,
    pub gate: u32,
    pub file: String,
}

pub fn wave_of(e: &Event) -> Option<WaveEvent> {
    match e {
        Event::Xg { status, data, .. } if status & 0xF0 == 0x40 && data.len() >= 4 => {
            let mut i = 4;
            let n = read_varlen(data, &mut i) as usize;
            let file = textenc::decode(&data[i.min(data.len())..(i + n).min(data.len())]);
            Some(WaveEvent { port: status & 0x0F, gate: be_u32(data, 0), file })
        }
        _ => None,
    }
}

pub fn wave_event(t: u32, w: &WaveEvent) -> Event {
    let mut data = w.gate.to_be_bytes().to_vec();
    let name = textenc::encode(&w.file);
    data.extend(write_varlen(name.len() as u32));
    data.extend(name);
    Event::Xg { t, status: 0x40 | (w.port & 0x0F), data }
}

/// The file name without its folder (XGworks stores full Windows paths).
pub fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The embedded file for a WAVE event's path (by name, case-insensitive).
pub fn embedded<'a>(files: &'a [WaveFile], path: &str) -> Option<&'a WaveFile> {
    let b = base_name(path);
    files.iter().find(|f| base_name(&f.name).eq_ignore_ascii_case(b))
}

/// The song's embedded WAV files (kept on the first track).
pub fn song_waves(tracks: &[EditTrack]) -> &[WaveFile] {
    tracks.iter().map(|t| &t.waves[..]).find(|w| !w.is_empty()).unwrap_or(&[])
}

// ---------------------------------------------------------------------------
// WAV decoding
// ---------------------------------------------------------------------------

/// Decoded audio: interleaved f32 samples.
#[derive(Clone, Debug, Default)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }
    pub fn len_ms(&self) -> f64 {
        self.frames() as f64 * 1000.0 / self.rate.max(1) as f64
    }
}

/// A RIFF WAVE file: PCM 8 / 16 / 24 / 32 bit or 32-bit float, any channels.
pub fn decode_wav(b: &[u8]) -> Option<Pcm> {
    // an AIFF (Wave Editor TWE's Format Conversion) plays too
    if b.len() >= 12 && &b[0..4] == b"FORM" {
        return crate::twe::Sound::from_aiff(b).map(|s| s.to_pcm());
    }
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let le16 = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let le32 = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut fmt, mut data) = (None, None);
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = le32(i + 4) as usize;
        let body = i + 8;
        let end = (body + len).min(b.len());
        match &b[i..i + 4] {
            b"fmt " if len >= 16 => fmt = Some((le16(body), le16(body + 2), le32(body + 4), le16(body + 14))),
            b"data" => data = Some(&b[body..end]),
            _ => {}
        }
        i = body + len + (len & 1);
    }
    let (tag, channels, rate, bits) = fmt?;
    let d = data?;
    let tag = if tag == 0xFFFE { if bits == 32 && d.len() % 4 == 0 { 0 } else { 1 } } else { tag };
    let samples: Vec<f32> = match (tag, bits) {
        (1, 8) => d.iter().map(|&x| (x as f32 - 128.0) / 128.0).collect(),
        (1, 16) => d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
        (1, 24) => d.chunks_exact(3).map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0).collect(),
        (1, 32) => d.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0).collect(),
        (3, 32) | (0, 32) => d.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
        _ => return None,
    };
    Some(Pcm { rate, channels: channels.max(1), samples })
}

/// A 16-bit PCM RIFF WAVE file of the audio (what a WAVE recording saves).
pub fn encode_wav(p: &Pcm) -> Vec<u8> {
    let ch = p.channels.max(1);
    let data_len = p.samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(ch.to_le_bytes());
    b.extend(p.rate.to_le_bytes());
    b.extend((p.rate * ch as u32 * 2).to_le_bytes());
    b.extend((ch * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for &x in &p.samples {
        b.extend(((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    b
}

// ---------------------------------------------------------------------------
// playing
// ---------------------------------------------------------------------------

/// One WAVE event to play: its track, song time and length (ms), the file,
/// the level (WavVol / 127).
#[derive(Clone, Debug, PartialEq)]
pub struct WaveCue {
    pub track: usize,
    pub start_ms: f64,
    pub len_ms: f64,
    pub file: String,
    pub vol: f32,
}

/// The song's WAVE events in time order (only WAVE tracks play them).
pub fn wave_cues(tracks: &[EditTrack], ppqn: u16) -> Vec<WaveCue> {
    let tm = crate::listev::TimeMap::new(tracks, ppqn);
    let mut out = Vec::new();
    for (k, t) in tracks.iter().enumerate() {
        if t.track_type() != 2 {
            continue;
        }
        let vol = t.wav_vol().min(127) as f32 / 127.0;
        for e in &t.others {
            if let Some(w) = wave_of(e) {
                let s = tm.to_ms(e.t());
                let len = tm.to_ms(e.t() + w.gate) - s;
                out.push(WaveCue { track: k, start_ms: s, len_ms: len, file: w.file, vol });
            }
        }
    }
    out.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip() {
        let p = Pcm { rate: 44100, channels: 2, samples: vec![0.0, 0.5, -0.5, 1.0, -1.0, 0.25] };
        let b = encode_wav(&p);
        assert_eq!(b.len(), 44 + 12);
        let q = decode_wav(&b).unwrap();
        assert_eq!((q.rate, q.channels, q.frames()), (44100, 2, 3));
        assert!(q.samples.iter().zip(&p.samples).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    fn wav16(rate: u32, ch: u16, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(ch.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * ch as u32 * 2).to_le_bytes());
        b.extend((ch * 2).to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    #[test]
    fn s4wv_and_events() {
        let files = vec![WaveFile { name: "C:\\WAVE\\kick.wav".into(), data: wav16(22050, 1, &[0, 16384, -16384]) }];
        let p = encode_s4wv(&files);
        assert_eq!(&p[..6], &[1, 0, 0, 0, 0, 1]);
        assert_eq!(parse_s4wv(&p), files);
        let w = WaveEvent { port: 0, gate: 960, file: "C:\\WAVE\\kick.wav".into() };
        let e = wave_event(480, &w);
        assert_eq!(wave_of(&e), Some(w.clone()));
        // through an S4WB block and back
        let blk = crate::encode_s4wb(&[e.clone()]);
        assert_eq!(blk[2], 0x40); // after the 2-byte delta
        assert_eq!(crate::parse_s4wb(&blk), vec![e]);
        assert_eq!(embedded(&files, "D:\\other\\KICK.WAV").map(|f| f.data.len()), Some(files[0].data.len()));
        let pcm = decode_wav(&files[0].data).unwrap();
        assert_eq!((pcm.rate, pcm.channels, pcm.frames()), (22050, 1, 3));
        assert!((pcm.samples[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn cues_follow_tempo_and_track_type() {
        let mut t = EditTrack { channel: 0, ..Default::default() };
        t.others.push(wave_event(480, &WaveEvent { port: 0, gate: 480, file: "a.wav".into() }));
        let mut tracks = vec![t];
        assert!(wave_cues(&tracks, 480).is_empty()); // a MIDI track
        tracks[0].header = vec![0; 0x20];
        tracks[0].header[0] = 2;
        tracks[0].header[12] = 127;
        let c = wave_cues(&tracks, 480);
        assert_eq!(c.len(), 1);
        assert!((c[0].start_ms - 500.0).abs() < 1e-6 && (c[0].len_ms - 500.0).abs() < 1e-6 && c[0].vol == 1.0);
    }

    #[test]
    fn wave_track_round_trip() {
        let mut t = EditTrack { name: "Voice".into(), channel: 0, ..Default::default() };
        t.set_track_type(2);
        t.set_wav_vol(90);
        t.others.push(wave_event(1920, &WaveEvent { port: 0, gate: 960, file: "C:\\WAVE\\hey.wav".into() }));
        t.blocks.push(crate::EditBlock { name: "hey.wav".into(), start: 1920, end: 2880, raw: Vec::new(), uid: 0, link: None });
        let master = EditTrack { conductor: true, waves: vec![WaveFile { name: "C:\\WAVE\\hey.wav".into(), data: vec![1, 2, 3] }], ..Default::default() };
        let xws = crate::write_xws(&[master, t], 480);
        assert!(crate::iter_chunks(&xws).iter().any(|c| &c.tag == b"S4WV"));
        let (back, _) = crate::edit_model(&xws);
        assert_eq!(back[0].waves.len(), 1);
        let w = &back[1];
        assert_eq!((w.track_type(), w.wav_vol(), w.blocks.len()), (2, 90, 1));
        let e = w.others.iter().find_map(wave_of).unwrap();
        assert_eq!((e.gate, e.file.as_str()), (960, "C:\\WAVE\\hey.wav"));
        assert_eq!(w.others.iter().find(|e| wave_of(e).is_some()).unwrap().t(), 1920);
    }

    #[test]
    fn other_xg_events_survive() {
        // MCI (file + command), a 0x3n and a Syng event
        let mut mci = vec![5];
        mci.extend(b"a.avi");
        mci.push(4);
        mci.extend(b"play");
        let evs = vec![
            Event::Xg { t: 0, status: 0x50, data: mci },
            Event::Xg { t: 10, status: 0x30, data: vec![1, 2, 3] },
            Event::Xg { t: 20, status: 0x60, data: vec![1, 2, 0, 0, 0, 9, 2, 7, 7] },
            Event::Note { t: 30, ch: 0, note: 60, vel: 100, gate: 10 },
        ];
        assert_eq!(crate::parse_s4wb(&crate::encode_s4wb(&evs)), evs);
    }
}
