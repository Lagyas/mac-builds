//! WAVE tracks in the Track View (Track.hlp): the Type column switches a
//! track between MIDI and WAVE (only while it holds nothing of the other
//! kind); the tools menu's Insert Wave File… puts a WAV file at the bar
//! under the click as a WAVE block (its length = the file's), the file
//! carried in the song ("with Wave", chunk S4WV). Playing finds each file
//! in the song, at its path, or beside the song.

use super::App;
use std::sync::Arc;
use xgworks_core::wave::{self, Pcm, WaveEvent, WaveFile};
use xgworks_core::{EditBlock, EditTrack, Event};

impl App {
    /// A WAVE event's file: in the song, at its path, or beside the song.
    pub(super) fn wave_bytes(&self, tracks: &[EditTrack], path: &str) -> Option<Vec<u8>> {
        wave::embedded(wave::song_waves(tracks), path)
            .map(|f| f.data.clone())
            .or_else(|| crate::platform::read(std::path::Path::new(path)))
            .or_else(|| {
                let dir = self.file_path.as_ref()?.parent()?.to_path_buf();
                crate::platform::read(&dir.join(wave::base_name(path)))
            })
    }

    /// Decoded file for a WAVE event's path (cached).
    pub(super) fn wave_pcm(&mut self, tracks: &[EditTrack], path: &str) -> Option<Arc<Pcm>> {
        if let Some(p) = self.wave_cache.get(path) {
            return p.clone();
        }
        let bytes = self.wave_bytes(tracks, path);
        let pcm = bytes.and_then(|b| wave::decode_wav(&b)).map(Arc::new);
        self.wave_cache.insert(path.to_string(), pcm.clone());
        pcm
    }

    /// The WAVE events to play with their files (missing files are left out).
    pub(super) fn wave_sounds(&mut self, tracks: &[EditTrack], ppqn: u16) -> Vec<crate::waveout::Sound> {
        let cues = wave::wave_cues(tracks, ppqn);
        let mut out = Vec::new();
        let mut missing = Vec::new();
        for c in cues {
            match self.wave_pcm(tracks, &c.file) {
                Some(pcm) => out.push(crate::waveout::Sound { cue: c, pcm }),
                None => missing.push(wave::base_name(&c.file).to_string()),
            }
        }
        if !missing.is_empty() {
            missing.sort();
            missing.dedup();
            self.status = format!("WAVE file(s) not found: {}", missing.join(", "));
        }
        out
    }

    /// The Type cell: MIDI ↔ WAVE.
    pub(super) fn toggle_track_type(&mut self, ti: usize) {
        let t = &self.edit[ti];
        let to_wave = t.track_type() != 2;
        let has_wave = t.others.iter().any(|e| wave::wave_of(e).is_some());
        let has_midi = !t.notes.is_empty() || t.others.iter().any(|e| !matches!(e, Event::Meta { .. } | Event::Xg { .. }));
        if (to_wave && has_midi) || (!to_wave && has_wave) {
            self.status = format!("Track {} holds {} data: Type stays {}.", self.track_number(ti), if to_wave { "MIDI" } else { "WAVE" }, if to_wave { "MIDI" } else { "WAVE" });
            return;
        }
        self.tv_snapshot("Track Type");
        let t = &mut self.edit[ti];
        t.set_track_type(if to_wave { 2 } else { 1 });
        if to_wave && t.header.get(12).is_none_or(|&v| v == 0) {
            t.set_wav_vol(100);
        }
        self.song_edited();
    }

    /// Insert Wave File…: the picked files, one after another from the bar.
    pub(super) fn poll_wave_pick(&mut self) {
        let Some(files) = self.wave_pick.borrow_mut().take() else { return };
        let Some((ti, mut at)) = self.wave_pick_at.take() else { return };
        if ti >= self.edit.len() {
            return;
        }
        let t = &self.edit[ti];
        if t.track_type() != 2 && (!t.notes.is_empty() || t.others.iter().any(|e| !matches!(e, Event::Meta { .. }))) {
            self.status = "Insert Wave File: choose an empty track or a WAVE track.".into();
            return;
        }
        self.tv_snapshot("Insert Wave File");
        self.materialize_blocks(ti);
        let tm = self.time_map();
        let mut n = 0;
        for f in files {
            let Some(bytes) = f.read() else { continue };
            let Some(pcm) = wave::decode_wav(&bytes) else {
                self.status = format!("{}: not a WAV file this program reads (PCM / float).", f.name);
                continue;
            };
            let gate = tm.from_ms(tm.to_ms(at) + pcm.len_ms()).saturating_sub(at).max(1);
            let path = f.label().to_string();
            // the file goes into the song (S4WV), so the song carries its sound
            let host = 0;
            let waves = &mut self.edit[host].waves;
            if wave::embedded(waves, &path).is_none() {
                waves.push(WaveFile { name: path.clone(), data: bytes });
            }
            let t = &mut self.edit[ti];
            t.set_track_type(2);
            if t.header.get(12).is_none_or(|&v| v == 0) {
                t.set_wav_vol(100);
            }
            t.others.push(wave::wave_event(at, &WaveEvent { port: 0, gate, file: path.clone() }));
            t.blocks.push(EditBlock { name: wave::base_name(&path).to_string(), start: at, end: at + gate, raw: Vec::new(), uid: 0, link: None });
            t.blocks.sort_by_key(|b| b.start);
            self.wave_cache.insert(path, Some(Arc::new(pcm)));
            at += gate;
            n += 1;
        }
        self.song_edited();
        if n > 0 {
            self.status = format!("{n} WAVE file(s) inserted into track {}.", self.track_number(ti));
        }
    }
}

// ---------------------------------------------------------------------------
// WAVE recording (XGworks.hlp: REC on, a WAVE track selected, Play records the
// audio input; Stop makes a WAVE block of the take at the start position, the
// .WAV saved in the Record / Play settings' wave folder)
// ---------------------------------------------------------------------------

impl App {
    /// The take starts (from `add_clicks`, with the MIDI take's clock).
    pub(super) fn start_wave_take(&mut self) -> bool {
        match crate::wavein::start(self.wave_stereo) {
            Ok(r) => {
                self.wave_rec = Some(r);
                true
            }
            Err(e) => {
                self.status = e;
                false
            }
        }
    }

    /// While recording: the input level in the status line.
    pub(super) fn wave_rec_tick(&mut self) {
        let Some(r) = &self.wave_rec else { return };
        #[cfg(target_arch = "wasm32")]
        {
            let e = r.error();
            if !e.is_empty() {
                self.status = e;
                return;
            }
        }
        let pk = r.peak();
        let db = 20.0 * pk.max(1e-5).log10();
        let bars = ((db + 60.0) / 3.0).clamp(0.0, 20.0) as usize;
        self.status = format!("Recording WAVE into track {}…  {}{} {:>4.0} dB{}", self.track_number(self.rec_track), "▮".repeat(bars), "▯".repeat(20 - bars), db, if pk >= 0.99 { "  CLIP" } else { "" });
    }

    /// Where recorded .WAV files go: the settings' folder, else the song's
    /// folder, else "Wave" in the settings folder.
    #[cfg(not(target_arch = "wasm32"))]
    fn wave_folder(&self) -> Option<std::path::PathBuf> {
        if !self.wave_dir.trim().is_empty() {
            return Some(std::path::PathBuf::from(self.wave_dir.trim()));
        }
        self.file_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).or_else(|| crate::platform::settings_dir().map(|d| d.join("Wave")))
    }

    /// Stop: the take becomes a WAVE block at the start position.
    pub(super) fn finish_wave_take(&mut self, r: crate::wavein::WaveRec, end_ms: f64, tm: &xgworks_core::listev::TimeMap) {
        let ti = self.rec_track;
        let pcm = crate::wavein::trim(r.finish(), self.count_in_ms, end_ms);
        if ti >= self.edit.len() || pcm.frames() < (pcm.rate as usize / 10).max(1) {
            self.status = "Nothing was recorded (no audio input).".into();
            return;
        }
        let from = self.play_from;
        let gate = tm.from_ms(tm.to_ms(from) + pcm.len_ms()).saturating_sub(from).max(1);
        // a free name: <song>_T<track>_<n>.wav
        let stem = std::path::Path::new(&self.file_name).file_stem().and_then(|s| s.to_str()).filter(|s| !s.is_empty()).unwrap_or("Song").to_string();
        let tn = self.track_number(ti);
        let used = |n: &str| wave::embedded(wave::song_waves(&self.edit), n).is_some() || self.edit.iter().flat_map(|t| &t.others).filter_map(wave::wave_of).any(|w| wave::base_name(&w.file).eq_ignore_ascii_case(n));
        let name = (1..).map(|k| format!("{stem}_T{tn:02}_{k:02}.wav")).find(|n| !used(n)).unwrap_or_default();
        let bytes = wave::encode_wav(&pcm);
        #[allow(unused_mut)]
        let mut path = name.clone();
        #[allow(unused_mut)]
        let mut saved = String::from(" (kept in the song: save it as XWS with Wave)");
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = self.wave_folder() {
            let p = dir.join(&name);
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&p, &bytes)) {
                Ok(()) => {
                    path = p.to_string_lossy().into_owned();
                    saved = format!(", saved as {path}");
                }
                Err(e) => saved = format!(" (could not save in {}: {e}; kept in the song)", dir.display()),
            }
        }
        self.tv_snapshot("Record WAVE");
        self.materialize_blocks(ti);
        if self.rec_set.mode == super::record::RecMode::Replace {
            let to = from + gate;
            let t = &mut self.edit[ti];
            t.others.retain(|e| !(wave::wave_of(e).is_some() && e.t() >= from && e.t() < to));
            t.blocks.retain(|b| !(b.start >= from && b.start < to));
        }
        self.edit[0].waves.push(WaveFile { name: path.clone(), data: bytes });
        let t = &mut self.edit[ti];
        t.set_track_type(2);
        if t.header.get(12).is_none_or(|&v| v == 0) {
            t.set_wav_vol(100);
        }
        t.others.push(wave::wave_event(from, &WaveEvent { port: 0, gate, file: path.clone() }));
        t.others.sort_by_key(|e| e.t());
        t.blocks.push(EditBlock { name: name.trim_end_matches(".wav").to_string(), start: from, end: from + gate, raw: Vec::new(), uid: 0, link: None });
        t.blocks.sort_by_key(|b| b.start);
        self.wave_cache.insert(path, Some(Arc::new(pcm.clone())));
        self.song_edited();
        self.status = format!("Recorded {:.1} s of audio ({} Hz, {}) into track {tn}{saved}.", pcm.len_ms() / 1000.0, pcm.rate, if pcm.channels == 2 { "stereo" } else { "mono" });
    }
}
