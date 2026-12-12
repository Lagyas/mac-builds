//! The sound of WAVE tracks: the song's WAV files played with the MIDI.
//! Natively through the default audio output (cpal, feature "wave"), in the
//! browser through Web Audio. Each WAVE event plays its file from its start
//! for its length (the block), at the track's Vol; a track muted or not
//! soloed in the Track View is silent (natively also while playing).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use xgworks_core::wave::{Pcm, WaveCue};

/// A WAVE event to play and its decoded file.
#[derive(Clone)]
pub struct Sound {
    pub cue: WaveCue,
    pub pcm: Arc<Pcm>,
}

// the mixer is used natively (the browser mixes the scheduled files itself)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
/// The sample of `pcm` at fractional frame `pos`, channel `c` (mono files
/// feed both sides), linearly interpolated.
fn sample(pcm: &Pcm, pos: f64, c: usize) -> f32 {
    let ch = pcm.channels.max(1) as usize;
    let c = c.min(ch - 1);
    let i = pos as usize;
    let f = (pos - i as f64) as f32;
    let a = pcm.samples.get(i * ch + c).copied().unwrap_or(0.0);
    let b = pcm.samples.get((i + 1) * ch + c).copied().unwrap_or(a);
    a + (b - a) * f
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
/// The mixer: song time runs from `from_ms` with the output frames.
pub struct Mixer {
    sounds: Vec<Sound>,
    next: usize,
    voices: Vec<(usize, f64)>, // (sound, source frame)
    frame: u64,
    rate: f64,
    from_ms: f64,
    aud: Arc<Vec<AtomicBool>>,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
impl Mixer {
    pub fn new(mut sounds: Vec<Sound>, from_ms: f64, rate: f64, aud: Arc<Vec<AtomicBool>>) -> Self {
        sounds.sort_by(|a, b| a.cue.start_ms.total_cmp(&b.cue.start_ms));
        Mixer { sounds, next: 0, voices: Vec::new(), frame: 0, rate, from_ms, aud }
    }

    /// The next stereo frame.
    pub fn frame(&mut self) -> (f32, f32) {
        let now = self.from_ms + self.frame as f64 * 1000.0 / self.rate;
        self.frame += 1;
        while let Some(s) = self.sounds.get(self.next) {
            if s.cue.start_ms > now {
                break;
            }
            if s.cue.start_ms + s.cue.len_ms > now {
                // starting inside the event: into the file as far
                self.voices.push((self.next, (now - s.cue.start_ms) / 1000.0 * s.pcm.rate as f64));
            }
            self.next += 1;
        }
        let (mut l, mut r) = (0.0f32, 0.0f32);
        let sounds = &self.sounds;
        let aud = &self.aud;
        let rate = self.rate;
        self.voices.retain_mut(|(k, pos)| {
            let s = &sounds[*k];
            if now >= s.cue.start_ms + s.cue.len_ms || *pos as usize + 1 >= s.pcm.frames() {
                return false;
            }
            if aud.get(s.cue.track).map_or(true, |a| a.load(Ordering::Relaxed)) {
                l += sample(&s.pcm, *pos, 0) * s.cue.vol;
                r += sample(&s.pcm, *pos, 1) * s.cue.vol;
            }
            *pos += s.pcm.rate as f64 / rate;
            true
        });
        (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "wave"))]
mod imp {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    pub struct WavePlay(#[allow(dead_code)] cpal::Stream);

    pub fn start(sounds: Vec<Sound>, from_ms: f64, aud: Arc<Vec<AtomicBool>>) -> Option<WavePlay> {
        if sounds.is_empty() {
            return None;
        }
        let dev = cpal::default_host().default_output_device()?;
        let cfg = dev.default_output_config().ok()?;
        let chs = cfg.channels() as usize;
        let mut mx = Mixer::new(sounds, from_ms, cfg.sample_rate().0 as f64, aud);
        let sc: cpal::StreamConfig = cfg.clone().into();
        let err = |e| eprintln!("WAVE output: {e}");
        let mut fill = move |o: &mut [f32]| {
            for f in o.chunks_mut(chs.max(1)) {
                let (l, r) = mx.frame();
                for (c, s) in f.iter_mut().enumerate() {
                    *s = match c {
                        0 => l,
                        1 => r,
                        _ => 0.0,
                    };
                }
            }
        };
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&sc, move |o: &mut [f32], _| fill(o), err, None),
            cpal::SampleFormat::I16 => {
                let mut buf = Vec::new();
                dev.build_output_stream(
                    &sc,
                    move |o: &mut [i16], _| {
                        buf.resize(o.len(), 0.0);
                        fill(&mut buf);
                        for (d, s) in o.iter_mut().zip(&buf) {
                            *d = (s * 32767.0) as i16;
                        }
                    },
                    err,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let mut buf = Vec::new();
                dev.build_output_stream(
                    &sc,
                    move |o: &mut [u16], _| {
                        buf.resize(o.len(), 0.0);
                        fill(&mut buf);
                        for (d, s) in o.iter_mut().zip(&buf) {
                            *d = ((s * 32767.0) as i32 + 32768) as u16;
                        }
                    },
                    err,
                    None,
                )
            }
            _ => return None,
        }
        .ok()?;
        stream.play().ok()?;
        Some(WavePlay(stream))
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "wave")))]
mod imp {
    use super::*;

    pub struct WavePlay;

    pub fn start(_sounds: Vec<Sound>, _from_ms: f64, _aud: Arc<Vec<AtomicBool>>) -> Option<WavePlay> {
        None
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
        let playing = [];
        function ctx() {
            if (!globalThis.xgwAudio) globalThis.xgwAudio = new (globalThis.AudioContext || globalThis.webkitAudioContext)();
            const c = globalThis.xgwAudio;
            if (c.state === 'suspended') c.resume();
            return c;
        }
        export function wav_play(samples, channels, rate, delay_ms, offset_s, dur_s, gain) {
            try {
                const c = ctx();
                const frames = Math.floor(samples.length / channels);
                if (frames < 1) return;
                const buf = c.createBuffer(Math.min(channels, 2), frames, rate);
                for (let ch = 0; ch < Math.min(channels, 2); ch++) {
                    const d = buf.getChannelData(ch);
                    for (let i = 0; i < frames; i++) d[i] = samples[i * channels + ch];
                }
                const src = c.createBufferSource();
                src.buffer = buf;
                const g = c.createGain();
                g.gain.value = gain;
                src.connect(g).connect(c.destination);
                src.start(c.currentTime + Math.max(0, delay_ms) / 1000, offset_s, dur_s);
                playing.push(src);
            } catch (e) { console.warn('WAVE', e); }
        }
        export function wav_stop() {
            for (const s of playing) { try { s.stop(); } catch (e) {} }
            playing = [];
        }
    "#)]
    extern "C" {
        fn wav_play(samples: &[f32], channels: u32, rate: f32, delay_ms: f64, offset_s: f64, dur_s: f64, gain: f32);
        fn wav_stop();
    }

    pub struct WavePlay;

    impl Drop for WavePlay {
        fn drop(&mut self) {
            wav_stop();
        }
    }

    /// Every event is scheduled at once (the browser keeps the timing);
    /// muting a track while playing does not reach them.
    pub fn start(sounds: Vec<Sound>, from_ms: f64, aud: Arc<Vec<AtomicBool>>) -> Option<WavePlay> {
        let mut any = false;
        for s in &sounds {
            let end = s.cue.start_ms + s.cue.len_ms;
            if end <= from_ms || !aud.get(s.cue.track).map_or(true, |a| a.load(Ordering::Relaxed)) {
                continue;
            }
            let into = (from_ms - s.cue.start_ms).max(0.0);
            let delay = (s.cue.start_ms - from_ms).max(0.0);
            let dur = (s.cue.len_ms - into).max(0.0).min(s.pcm.len_ms() - into);
            if dur <= 0.0 {
                continue;
            }
            wav_play(&s.pcm.samples, s.pcm.channels as u32, s.pcm.rate as f32, delay, into / 1000.0, dur / 1000.0, s.cue.vol);
            any = true;
        }
        any.then_some(WavePlay)
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_from_the_song_position() {
        // 1 kHz "file" of 1000 frames: value = frame / 1000
        let pcm = Arc::new(Pcm { rate: 1000, channels: 1, samples: (0..1000).map(|i| i as f32 / 1000.0).collect() });
        let cue = WaveCue { track: 0, start_ms: 100.0, len_ms: 500.0, file: "a.wav".into(), vol: 1.0 };
        let aud = Arc::new(vec![AtomicBool::new(true)]);
        // output at 1 kHz from song time 0: silent until 100 ms
        let mut m = Mixer::new(vec![Sound { cue: cue.clone(), pcm: pcm.clone() }], 0.0, 1000.0, aud.clone());
        let out: Vec<f32> = (0..700).map(|_| m.frame().0).collect();
        assert_eq!(out[99], 0.0);
        assert!((out[100] - 0.0).abs() < 1e-6 && (out[300] - 0.2).abs() < 1e-6);
        assert_eq!(out[650], 0.0); // past the event's length
        // starting at 300 ms: 200 ms into the file
        let mut m = Mixer::new(vec![Sound { cue, pcm }], 300.0, 1000.0, aud.clone());
        assert!((m.frame().1 - 0.2).abs() < 1e-6);
        aud[0].store(false, Ordering::Relaxed);
        assert_eq!(m.frame().0, 0.0); // muted track
    }
}
