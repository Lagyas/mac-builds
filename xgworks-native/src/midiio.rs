//! MIDI output: `midir` natively, the Web MIDI API in the browser (the page
//! requests access, with SysEx, before the app starts and keeps it in
//! `globalThis.xgwMidi`). Devices are addressed by their index in
//! `output_names()`.

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use midir::{MidiOutput, MidiOutputConnection};

    fn port_names() -> Vec<String> {
        let Ok(out) = MidiOutput::new("xgworks-list") else { return Vec::new() };
        out.ports().iter().map(|p| out.port_name(p).unwrap_or_else(|_| "?".into())).collect()
    }

    /// The MIDI ports, then (with the `sc88` feature) the emulated Sound
    /// Canvas modules whose ROMs were found.
    pub fn output_names() -> Vec<String> {
        #[allow(unused_mut)]
        let mut v = port_names();
        #[cfg(feature = "sc88")]
        v.extend(crate::sc88::outputs().into_iter().map(|o| o.1));
        v
    }

    pub enum Conn {
        Midi(MidiOutputConnection),
        #[cfg(feature = "sc88")]
        Emu(crate::sc88::Emu),
    }

    pub fn connect(dev: usize) -> Option<Conn> {
        let out = MidiOutput::new("xgworks").ok()?;
        let ports = out.ports();
        match ports.get(dev) {
            Some(port) => out.connect(port, "xgworks").ok().map(Conn::Midi),
            #[cfg(feature = "sc88")]
            None => {
                let (id, name) = crate::sc88::outputs().into_iter().nth(dev - ports.len())?;
                Some(Conn::Emu(crate::sc88::Emu::open(id, name)))
            }
            #[cfg(not(feature = "sc88"))]
            None => None,
        }
    }

    impl Conn {
        pub fn send(&mut self, bytes: &[u8]) {
            match self {
                Conn::Midi(c) => {
                    let _ = c.send(bytes);
                }
                #[cfg(feature = "sc88")]
                Conn::Emu(e) => e.send(bytes),
            }
        }

        /// Send at `_at_ms` (the player's clock); natively the player thread
        /// already waits for the right moment, so this sends now.
        pub fn send_at(&mut self, bytes: &[u8], _at_ms: f64) {
            self.send(bytes);
        }

        /// Drop messages queued for later (nothing is queued natively).
        #[allow(dead_code)]
        pub fn clear(&mut self) {}
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
        function outs() { const a = globalThis.xgwMidi; return a ? [...a.outputs.values()] : []; }
        export function midi_names() { return outs().map(o => o.name); }
        export function midi_send(i, bytes, at) {
            const o = outs()[i];
            if (!o) return;
            try { if (at > 0) o.send(bytes.slice(), at); else o.send(bytes.slice()); } catch (e) { console.warn('MIDI send', e); }
        }
        export function midi_clear(i) { const o = outs()[i]; if (o && o.clear) try { o.clear(); } catch (e) {} }
        export function perf_now() { return performance.now(); }
    "#)]
    extern "C" {
        fn midi_names() -> Vec<String>;
        fn midi_send(i: usize, bytes: &[u8], at: f64);
        fn midi_clear(i: usize);
        fn perf_now() -> f64;
    }

    pub fn output_names() -> Vec<String> {
        midi_names()
    }

    pub struct Conn(usize);

    pub fn connect(dev: usize) -> Option<Conn> {
        (dev < midi_names().len()).then_some(Conn(dev))
    }

    impl Conn {
        pub fn send(&mut self, bytes: &[u8]) {
            midi_send(self.0, bytes, 0.0);
        }

        /// Send at `at_ms` on the page clock (`performance.now()`); the browser
        /// keeps the timing, so the player can schedule a little ahead.
        pub fn send_at(&mut self, bytes: &[u8], at_ms: f64) {
            midi_send(self.0, bytes, if at_ms > perf_now() { at_ms } else { 0.0 });
        }

        /// Drop messages scheduled for later (where the browser supports it).
        pub fn clear(&mut self) {
            midi_clear(self.0);
        }
    }

    pub fn now_ms() -> f64 {
        perf_now()
    }
}

pub use imp::*;

/// MIDI input (recording, MIDI thru, XG bulk dumps): natively through midir,
/// in the browser through Web MIDI.
#[cfg(not(target_arch = "wasm32"))]
mod input {
    use midir::{MidiInput, MidiInputConnection};

    pub fn input_names() -> Vec<String> {
        let Ok(inp) = MidiInput::new("xgworks-in-list") else { return Vec::new() };
        inp.ports().iter().map(|p| inp.port_name(p).unwrap_or_else(|_| "?".into())).collect()
    }

    pub struct InConn(#[allow(dead_code)] MidiInputConnection<()>);

    /// Open input `dev`; `f` gets every message (except clock / active sensing).
    pub fn connect_input(dev: usize, mut f: impl FnMut(&[u8]) + Send + 'static) -> Option<InConn> {
        let mut inp = MidiInput::new("xgworks-in").ok()?;
        inp.ignore(midir::Ignore::TimeAndActiveSense);
        let ports = inp.ports();
        let port = ports.get(dev)?;
        inp.connect(port, "xgworks-in", move |_, msg, _| f(msg), ()).ok().map(InConn)
    }
}

/// MIDI input in the browser: the Web MIDI inputs of the access the page
/// asked for (with SysEx, so XG bulk dumps arrive whole); a message goes to
/// the callback as it comes (`onmidimessage`), clock and active sensing left out.
#[cfg(target_arch = "wasm32")]
mod input {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
        function ins() { const a = globalThis.xgwMidi; return a ? [...a.inputs.values()] : []; }
        export function midi_in_names() { return ins().map(i => i.name); }
        export function midi_in_open(i, cb) {
            const p = ins()[i];
            if (!p) return false;
            p.onmidimessage = e => {
                const d = e.data;
                if (!d || !d.length || d[0] === 0xF8 || d[0] === 0xFE) return;
                try { cb(d); } catch (err) { console.warn('MIDI in', err); }
            };
            if (p.open) p.open().catch(() => {});
            return true;
        }
        export function midi_in_close(i) { const p = ins()[i]; if (p) p.onmidimessage = null; }
    "#)]
    extern "C" {
        fn midi_in_names() -> Vec<String>;
        fn midi_in_open(i: usize, cb: &Closure<dyn FnMut(Vec<u8>)>) -> bool;
        fn midi_in_close(i: usize);
    }

    pub fn input_names() -> Vec<String> {
        midi_in_names()
    }

    /// An open input; dropping it stops the messages.
    pub struct InConn {
        dev: usize,
        _cb: Closure<dyn FnMut(Vec<u8>)>,
    }

    impl Drop for InConn {
        fn drop(&mut self) {
            midi_in_close(self.dev);
        }
    }

    /// Open input `dev`; `f` gets every message.
    pub fn connect_input(dev: usize, mut f: impl FnMut(&[u8]) + Send + 'static) -> Option<InConn> {
        let cb = Closure::wrap(Box::new(move |d: Vec<u8>| f(&d)) as Box<dyn FnMut(Vec<u8>)>);
        midi_in_open(dev, &cb).then_some(InConn { dev, _cb: cb })
    }
}

pub use input::*;
