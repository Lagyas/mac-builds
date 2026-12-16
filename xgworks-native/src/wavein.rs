//! WAVE recording input (XGworks.hlp "デジタルオーディオの録音"): the
//! system's default audio input (microphone / line in) recorded while the
//! song plays. Natively through cpal (feature "wave"), in the browser through
//! getUserMedia. The take starts when `start` is called (the browser's
//! permission delay is filled with silence so the take stays in time).

use xgworks_core::wave::Pcm;

#[cfg(all(not(target_arch = "wasm32"), feature = "wave"))]
mod imp {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    /// Windows refuses the input while its microphone privacy setting is off.
    fn hint(e: String) -> String {
        if e.contains("0x80070005") {
            e + " — allow microphone access for desktop apps (Windows Settings ▸ Privacy ▸ Microphone)."
        } else {
            e
        }
    }

    pub struct WaveRec {
        _stream: cpal::Stream,
        buf: Arc<Mutex<Vec<f32>>>,
        peak: Arc<AtomicU32>,
        rate: u32,
        channels: u16,
    }

    pub fn start(stereo: bool) -> Result<WaveRec, String> {
        let dev = cpal::default_host().default_input_device().ok_or("No audio input (microphone / line in) found.")?;
        let cfg = dev.default_input_config().map_err(|e| format!("Audio input: {e}"))?;
        let in_ch = cfg.channels().max(1) as usize;
        let out_ch: u16 = if stereo && in_ch >= 2 { 2 } else { 1 };
        let rate = cfg.sample_rate().0;
        let buf = Arc::new(Mutex::new(Vec::<f32>::with_capacity(rate as usize * 60)));
        let peak = Arc::new(AtomicU32::new(0));
        let (b2, p2) = (buf.clone(), peak.clone());
        let t0 = std::time::Instant::now();
        let mut first = true;
        let take = move |data: &mut dyn Iterator<Item = f32>| {
            let v: Vec<f32> = data.collect();
            let mut out = Vec::with_capacity(v.len());
            if first {
                // the input's start-up delay as silence: the take stays in time
                first = false;
                let frames = v.len() / in_ch;
                let pad = (t0.elapsed().as_secs_f64() * rate as f64) as usize;
                out.resize(pad.saturating_sub(frames) * out_ch as usize, 0.0);
            }
            let mut pk = 0f32;
            for f in v.chunks(in_ch) {
                if out_ch == 2 {
                    out.push(f[0]);
                    out.push(f[1]);
                    pk = pk.max(f[0].abs()).max(f[1].abs());
                } else {
                    let m = f.iter().sum::<f32>() / f.len() as f32;
                    out.push(m);
                    pk = pk.max(m.abs());
                }
            }
            if let Ok(mut b) = b2.lock() {
                b.extend(out);
            }
            p2.fetch_max(pk.to_bits(), Ordering::Relaxed);
        };
        let sc: cpal::StreamConfig = cfg.clone().into();
        let err = |e| eprintln!("WAVE input: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => {
                let mut t = take;
                dev.build_input_stream(&sc, move |d: &[f32], _| t(&mut d.iter().copied()), err, None)
            }
            cpal::SampleFormat::I16 => {
                let mut t = take;
                dev.build_input_stream(&sc, move |d: &[i16], _| t(&mut d.iter().map(|&x| x as f32 / 32768.0)), err, None)
            }
            cpal::SampleFormat::U16 => {
                let mut t = take;
                dev.build_input_stream(&sc, move |d: &[u16], _| t(&mut d.iter().map(|&x| (x as f32 - 32768.0) / 32768.0)), err, None)
            }
            f => return Err(format!("Audio input format {f:?} is not supported.")),
        }
        .map_err(|e| hint(format!("Audio input: {e}")))?;
        stream.play().map_err(|e| format!("Audio input: {e}"))?;
        Ok(WaveRec { _stream: stream, buf, peak, rate, channels: out_ch })
    }

    impl WaveRec {
        /// The loudest sample since the last call (0..1).
        pub fn peak(&self) -> f32 {
            f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
        }

        pub fn rate(&self) -> u32 {
            self.rate
        }

        pub fn channels(&self) -> u16 {
            self.channels
        }

        /// The samples (interleaved) recorded after the first `from`.
        pub fn since(&self, from: usize) -> Vec<f32> {
            self.buf.lock().map(|b| b.get(from..).map(|s| s.to_vec()).unwrap_or_default()).unwrap_or_default()
        }

        pub fn finish(self) -> Pcm {
            let samples = std::mem::take(&mut *self.buf.lock().unwrap());
            Pcm { rate: self.rate, channels: self.channels, samples }
        }
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "wave")))]
mod imp {
    use super::*;

    pub struct WaveRec;

    pub fn start(_stereo: bool) -> Result<WaveRec, String> {
        Err("This build has no audio (feature \"wave\" off).".into())
    }

    impl WaveRec {
        pub fn peak(&self) -> f32 {
            0.0
        }
        pub fn rate(&self) -> u32 {
            44100
        }
        pub fn channels(&self) -> u16 {
            1
        }
        pub fn since(&self, _from: usize) -> Vec<f32> {
            Vec::new()
        }
        pub fn finish(self) -> Pcm {
            Pcm::default()
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
        let rec = null;
        export function rec_start(stereo) {
            const r = { chunks: [], channels: stereo ? 2 : 1, rate: 44100, peak: 0, t0: performance.now(), started: false, error: '', stop: null };
            rec = r;
            if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) { r.error = 'This browser has no audio input.'; return; }
            navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: r.channels } }).then(stream => {
                if (rec !== r) { stream.getTracks().forEach(t => t.stop()); return; }
                const c = new (globalThis.AudioContext || globalThis.webkitAudioContext)();
                r.rate = c.sampleRate;
                const src = c.createMediaStreamSource(stream);
                const node = c.createScriptProcessor(4096, r.channels, r.channels);
                node.onaudioprocess = ev => {
                    const ib = ev.inputBuffer, n = ib.length, ch = r.channels;
                    if (!r.started) {
                        // the permission / start delay as silence: the take stays in time
                        r.started = true;
                        const pad = Math.round((performance.now() - r.t0) / 1000 * r.rate - n);
                        if (pad > 0) r.chunks.push(new Float32Array(pad * ch));
                    }
                    const out = new Float32Array(n * ch);
                    for (let k = 0; k < ch; k++) {
                        const d = ib.getChannelData(Math.min(k, ib.numberOfChannels - 1));
                        for (let i = 0; i < n; i++) { out[i * ch + k] = d[i]; r.peak = Math.max(r.peak, Math.abs(d[i])); }
                    }
                    r.chunks.push(out);
                };
                src.connect(node);
                node.connect(c.destination);
                r.stop = () => { node.disconnect(); src.disconnect(); stream.getTracks().forEach(t => t.stop()); c.close(); };
            }).catch(e => { r.error = 'Audio input: ' + e.message; });
        }
        export function rec_error() { return rec ? rec.error : ''; }
        export function rec_peak() { if (!rec) return 0; const p = rec.peak; rec.peak = 0; return p; }
        export function rec_rate() { return rec ? rec.rate : 44100; }
        export function rec_channels() { return rec ? rec.channels : 1; }
        export function rec_stop() {
            const r = rec; rec = null;
            if (!r) return new Float32Array(0);
            if (r.stop) r.stop();
            let n = 0; for (const c of r.chunks) n += c.length;
            const all = new Float32Array(n); let o = 0;
            for (const c of r.chunks) { all.set(c, o); o += c.length; }
            globalThis.xgwRecLast = { rate: r.rate, channels: r.channels };
            return all;
        }
        export function rec_since(n) {
            const r = rec; if (!r) return new Float32Array(0);
            let tot = 0; for (const c of r.chunks) tot += c.length;
            if (tot <= n) return new Float32Array(0);
            const out = new Float32Array(tot - n); let o = 0, pos = 0;
            for (const c of r.chunks) {
                const a = Math.max(0, n - pos);
                if (a < c.length) { out.set(c.subarray(a), o); o += c.length - a; }
                pos += c.length;
            }
            return out;
        }
        export function rec_last_rate() { return globalThis.xgwRecLast ? globalThis.xgwRecLast.rate : 44100; }
        export function rec_last_channels() { return globalThis.xgwRecLast ? globalThis.xgwRecLast.channels : 1; }
    "#)]
    extern "C" {
        fn rec_start(stereo: bool);
        fn rec_error() -> String;
        fn rec_peak() -> f32;
        fn rec_stop() -> Vec<f32>;
        fn rec_last_rate() -> f32;
        fn rec_since(n: usize) -> Vec<f32>;
        fn rec_rate() -> f32;
        fn rec_channels() -> u32;
        fn rec_last_channels() -> u32;
    }

    pub struct WaveRec;

    pub fn start(stereo: bool) -> Result<WaveRec, String> {
        rec_start(stereo);
        let e = rec_error();
        if e.is_empty() {
            Ok(WaveRec)
        } else {
            Err(e)
        }
    }

    impl WaveRec {
        pub fn peak(&self) -> f32 {
            rec_peak()
        }
        /// A failure after start (permission refused) shows here.
        pub fn error(&self) -> String {
            rec_error()
        }
        pub fn rate(&self) -> u32 {
            rec_rate() as u32
        }
        pub fn channels(&self) -> u16 {
            rec_channels().max(1) as u16
        }
        /// The samples (interleaved) recorded after the first `from`.
        pub fn since(&self, from: usize) -> Vec<f32> {
            rec_since(from)
        }
        pub fn finish(self) -> Pcm {
            let samples = rec_stop();
            Pcm { rate: rec_last_rate() as u32, channels: rec_last_channels().max(1) as u16, samples }
        }
    }
}

pub use imp::*;

/// The take from `skip_ms` (the count-in) for `len_ms`.
pub fn trim(p: Pcm, skip_ms: f64, len_ms: f64) -> Pcm {
    let ch = p.channels.max(1) as usize;
    let fr = |ms: f64| (ms.max(0.0) * p.rate as f64 / 1000.0).round() as usize * ch;
    let a = fr(skip_ms).min(p.samples.len());
    let b = (a + fr(len_ms)).min(p.samples.len());
    Pcm { rate: p.rate, channels: p.channels, samples: p.samples[a..b].to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_the_count_in() {
        let p = Pcm { rate: 1000, channels: 2, samples: (0..4000).map(|i| i as f32).collect() };
        let t = trim(p, 500.0, 1000.0);
        assert_eq!(t.frames(), 1000);
        assert_eq!(t.samples[0], 1000.0);
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "wave"))]
mod device_test {
    #[test]
    #[ignore]
    fn default_input_exists() {
        use cpal::traits::{DeviceTrait, HostTrait};
        let d = cpal::default_host().default_input_device();
        println!("input: {:?}", d.as_ref().and_then(|d| d.name().ok()));
        println!("config: {:?}", d.and_then(|d| d.default_input_config().ok()));
        let r = match super::start(true) {
            Ok(r) => r,
            Err(e) => return println!("start: {e}"),
        };
        std::thread::sleep(std::time::Duration::from_millis(600));
        let p = r.finish();
        println!("took {} frames at {} Hz, {} ch ({:.0} ms)", p.frames(), p.rate, p.channels, p.len_ms());
        assert!(p.len_ms() > 450.0 && p.len_ms() < 900.0);
    }
}
