//! Sound Canvas module: the 88emu engine of The Usual Suspects (GPLv3,
//! github.com/dsp56300/gearmulator, `source/ronaldo/88emu/88lib`), linked
//! through its C interface (`c_interface.h`). It runs the original firmware
//! of the Roland SC-55 / SC-88 / SC-88Pro / SC-8850 … on emulated chips; the
//! ROM images are the user's own and are found in a folder (by content).
//!
//! Each available device shows up as one more MIDI output ("88emu SC-88Pro");
//! the player and the editors send to it like to any port. The device boots
//! in a thread of its own (a few seconds), messages sent meanwhile wait, and
//! the sound goes out through the system's default audio output (cpal).
//!
//! Only built with the cargo feature `sc88` (then the program is GPLv3).

use std::ffi::{c_char, c_int, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, Once};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

#[allow(non_camel_case_types)]
type emu88_context = *mut std::ffi::c_void;

extern "C" {
    fn emu88_get_library_version_string() -> *const c_char;
    fn emu88_add_rom_path(path: *const c_char) -> c_int;
    fn emu88_rescan_roms();
    fn emu88_get_device_count() -> c_int;
    fn emu88_get_device_id(index: c_int) -> c_int;
    fn emu88_get_device_name(device: c_int) -> *const c_char;
    fn emu88_is_device_available(device: c_int) -> c_int;
    fn emu88_describe_device_roms(device: c_int, buffer: *mut c_char, size: usize) -> usize;
    fn emu88_create_context() -> emu88_context;
    fn emu88_free_context(ctx: emu88_context);
    fn emu88_select_device(ctx: emu88_context, device: c_int) -> c_int;
    fn emu88_set_stereo_output_samplerate(ctx: emu88_context, rate: f64);
    fn emu88_open_synth(ctx: emu88_context) -> c_int;
    fn emu88_play_sysex(ctx: emu88_context, sysex: *const u8, len: u32) -> c_int;
    fn emu88_parse_stream(ctx: emu88_context, stream: *const u8, len: u32) -> c_int;
    fn emu88_play_silence(ctx: emu88_context) -> c_int;
    fn emu88_render_float(ctx: emu88_context, stream: *mut f32, frames: u32);
}

/// The SC-88 Pro first: the module XGWorks songs for GS were mostly made on.
const ORDER: [c_int; 6] = [2, 0, 1, 3, 4, 5];

static PATHS: Once = Once::new();

fn rom_dir_file() -> Option<PathBuf> {
    crate::platform::settings_dir().map(|d| d.join("sc88_roms.txt"))
}

/// The folder chosen in Preferences, if any.
pub fn rom_dir() -> Option<PathBuf> {
    let t = std::fs::read_to_string(rom_dir_file()?).ok()?;
    let p = PathBuf::from(t.trim());
    p.is_dir().then_some(p)
}

/// Where ROMs are looked for: the chosen folder, `roms` / `SC88` next to the
/// app, and 88emuPlayer's own data folder (so its ROM set is shared).
pub fn rom_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    v.extend(rom_dir());
    if let Some(a) = crate::platform::app_dir() {
        v.push(a.join("roms"));
        v.push(a.join("SC88"));
    }
    let tus = PathBuf::from("The Usual Suspects").join("88emuPlayer");
    if cfg!(windows) {
        if let Some(h) = std::env::var_os("USERPROFILE") {
            v.push(PathBuf::from(h).join("Documents").join(&tus));
        }
    } else if cfg!(target_os = "macos") {
        if let Some(h) = std::env::var_os("HOME") {
            v.push(PathBuf::from(h).join("Documents").join(&tus));
        }
    } else if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        v.push(PathBuf::from(x).join(&tus));
    } else if let Some(h) = std::env::var_os("HOME") {
        v.push(PathBuf::from(h).join(".local/share").join(&tus));
    }
    v.into_iter().filter(|d| d.is_dir()).collect()
}

fn add_path(d: &std::path::Path) {
    if let Ok(c) = CString::new(d.to_string_lossy().as_bytes()) {
        unsafe { emu88_add_rom_path(c.as_ptr()) };
    }
}

fn ensure_paths() {
    PATHS.call_once(|| rom_dirs().iter().for_each(|d| add_path(d)));
}

/// Remember `d` as the ROM folder and search it at once.
pub fn set_rom_dir(d: &std::path::Path) {
    ensure_paths();
    if let Some(f) = rom_dir_file() {
        if let Some(p) = f.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(f, d.to_string_lossy().as_bytes());
    }
    add_path(d);
}

pub fn rescan() {
    ensure_paths();
    unsafe { emu88_rescan_roms() };
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

pub fn version() -> String {
    cstr(unsafe { emu88_get_library_version_string() })
}

/// Every device the engine knows: (id, name, ROMs found).
pub fn all_devices() -> Vec<(c_int, String, bool)> {
    ensure_paths();
    let n = unsafe { emu88_get_device_count() };
    let mut ids: Vec<c_int> = (0..n).map(|i| unsafe { emu88_get_device_id(i) }).collect();
    ids.sort_by_key(|id| ORDER.iter().position(|o| o == id).unwrap_or(ORDER.len()));
    ids.into_iter()
        .map(|id| (id, cstr(unsafe { emu88_get_device_name(id) }), unsafe { emu88_is_device_available(id) } != 0))
        .collect()
}

/// The devices whose ROMs were found, as (id, output name).
pub fn outputs() -> Vec<(c_int, String)> {
    all_devices().into_iter().filter(|d| d.2).map(|(id, name, _)| (id, format!("88emu {name}"))).collect()
}

/// What the device needs, as text for the user.
pub fn describe_roms(id: c_int) -> String {
    ensure_paths();
    let mut buf = vec![0u8; 4096];
    let n = unsafe { emu88_describe_device_roms(id, buf.as_mut_ptr() as *mut c_char, buf.len()) };
    buf.truncate(n.min(buf.len() - 1));
    String::from_utf8_lossy(&buf).into_owned()
}

/// The engine's context; used under the mutex only (it is not thread-safe).
struct Ctx(emu88_context);
unsafe impl Send for Ctx {}
impl Drop for Ctx {
    fn drop(&mut self) {
        unsafe { emu88_free_context(self.0) };
    }
}

struct Shared {
    ctx: Mutex<Option<Ctx>>,
    queue: Mutex<Vec<Vec<u8>>>,
    #[allow(dead_code)]
    ready: AtomicBool,
    error: Mutex<Option<String>>,
}

/// Status of the open modules, for the status line / Preferences.
static STATUS: Mutex<String> = Mutex::new(String::new());

pub fn status() -> String {
    STATUS.lock().unwrap().clone()
}

fn set_status(s: String) {
    *STATUS.lock().unwrap() = s;
}

/// One running module (an output connection).
pub struct Emu {
    shared: Arc<Shared>,
    _stop: mpsc::Sender<()>,
}

impl Emu {
    pub fn open(id: c_int, name: String) -> Self {
        ensure_paths();
        let shared = Arc::new(Shared {
            ctx: Mutex::new(None),
            queue: Mutex::new(Vec::new()),
            ready: AtomicBool::new(false),
            error: Mutex::new(None),
        });
        let (tx, rx) = mpsc::channel::<()>();
        let sh = shared.clone();
        std::thread::spawn(move || {
            set_status(format!("{name}: booting…"));
            match run(id, &sh) {
                Ok(stream) => {
                    set_status(format!("{name}: ready"));
                    let _ = rx.recv(); // until the connection is dropped
                    drop(stream);
                }
                Err(e) => {
                    set_status(format!("{name}: {e}"));
                    *sh.error.lock().unwrap() = Some(e);
                }
            }
            *sh.ctx.lock().unwrap() = None;
        });
        Emu { shared, _stop: tx }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.shared.error.lock().unwrap().is_some() {
            return;
        }
        let mut q = self.shared.queue.lock().unwrap();
        if q.len() < 65536 {
            q.push(bytes.to_vec());
        }
    }

    /// All Sound Off on every channel, the device's own way.
    #[allow(dead_code)]
    pub fn silence(&mut self) {
        self.shared.queue.lock().unwrap().clear();
        if let Some(c) = self.shared.ctx.lock().unwrap().as_ref() {
            unsafe { emu88_play_silence(c.0) };
        }
    }
}

/// Boot the device, then start the audio stream that renders it.
fn run(id: c_int, sh: &Arc<Shared>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let dev = host.default_output_device().ok_or("no audio output")?;
    let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
    let rate = cfg.sample_rate().0;
    let chans = cfg.channels() as usize;

    let ctx = unsafe { emu88_create_context() };
    if ctx.is_null() {
        return Err("engine failed".into());
    }
    let ctx = Ctx(ctx);
    unsafe {
        if emu88_select_device(ctx.0, id) != 0 {
            return Err("unknown device".into());
        }
        emu88_set_stereo_output_samplerate(ctx.0, rate as f64);
        match emu88_open_synth(ctx.0) {
            0 => {}
            -4 => return Err(format!("ROMs missing\n{}", describe_roms(id))),
            rc => return Err(format!("boot failed ({rc})")),
        }
    }
    *sh.ctx.lock().unwrap() = Some(ctx);
    sh.ready.store(true, Ordering::Relaxed);

    let s2 = sh.clone();
    let mut buf: Vec<f32> = Vec::new();
    let mut fill = move |out: &mut [f32]| {
        let frames = out.len() / chans.max(1);
        buf.resize(frames * 2, 0.0);
        let msgs = std::mem::take(&mut *s2.queue.lock().unwrap());
        let g = s2.ctx.lock().unwrap();
        if let Some(c) = g.as_ref() {
            unsafe {
                for m in &msgs {
                    if m[0] == 0xF0 {
                        emu88_play_sysex(c.0, m.as_ptr(), m.len() as u32);
                    } else {
                        emu88_parse_stream(c.0, m.as_ptr(), m.len() as u32);
                    }
                }
                emu88_render_float(c.0, buf.as_mut_ptr(), frames as u32);
            }
        } else {
            buf.iter_mut().for_each(|x| *x = 0.0);
        }
        drop(g);
        for (f, o) in out.chunks_mut(chans.max(1)).enumerate() {
            for (k, s) in o.iter_mut().enumerate() {
                *s = if k < 2 { buf[f * 2 + k] } else { 0.0 };
            }
            if chans == 1 {
                o[0] = 0.5 * (buf[f * 2] + buf[f * 2 + 1]);
            }
        }
    };
    let err = |e| eprintln!("88emu audio: {e}");
    let sc: cpal::StreamConfig = cfg.clone().into();
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream(&sc, move |o: &mut [f32], _| fill(o), err, None),
        cpal::SampleFormat::I16 => {
            let mut tmp: Vec<f32> = Vec::new();
            dev.build_output_stream(
                &sc,
                move |o: &mut [i16], _| {
                    tmp.resize(o.len(), 0.0);
                    fill(&mut tmp);
                    for (d, s) in o.iter_mut().zip(&tmp) {
                        *d = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err,
                None,
            )
        }
        f => return Err(format!("audio format {f:?} not supported")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}
