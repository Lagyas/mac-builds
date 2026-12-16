//! Job ▸ Wave Editor TWE (XGworks' twecall.dll starting TWE.EXE, Twe.pdf):
//! the selected WAVE block's file in a wave editor. As TWE: the Standard,
//! Transport and View toolbars (TWE.EXE bitmaps 128 / 137 / 151, read at run
//! time), each file's Waveform Window with Play location, Sel. (with its
//! locks), Loop (Loop button, locks) and Zoom, the File Info / Device tabs,
//! the overview (red) and the waveform (blue; the selection black and
//! inverted, the play location green, the loop brown), the time and level
//! rulers and the status bar (N / S / E / D). Click = play location, drag =
//! selection (across both channels of a stereo file = both), Ctrl + left /
//! right click or drag = loop start / end. The menus: File (New, Open, Close,
//! Save, Save As, Revert, Resample, Convert Bit Size, Add / Delete / Swap
//! Channel(s), Format Conversion), Edit (Undo / Redo, Cut, Copy, Paste,
//! Insert, Clear, Select All, Trim, Mix, Reverse, Invert, Fade In / Out, Loop
//! Crossfade, EQ, Time Comp / Exp, Pitch Shift, Gain, Normalize, Silence,
//! DC Offset, Selection To New), View (Go to, Zoom, Selection, Auto Snap,
//! rulers, Scroll During Playback, Connect Dots), Options (File Backup) and
//! Window. Saving puts the file back where the block found it: into the
//! song (S4WV), else its file on disk. The sampler (SCSI) commands, the
//! working directory and the sound device choice are not ported.

use super::App;
use crate::platform::Instant;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use xgworks_core::twe::{self, Band, Clip, Curve, Initial, Mask, Peaks, Snap, Sound, BOTH, EQ_INIT};
use xgworks_core::wave::{self, WaveCue, WaveEvent, WaveFile};

/// Where a file came from (and goes back to on Save).
#[derive(Clone, Debug, PartialEq)]
pub enum Src {
    /// A WAVE block's file (its WAVE event path).
    Song(String),
    /// A file opened with File ▸ Open (natively its path).
    Disk(String),
    /// File ▸ New / Selection To New: Save asks for a name.
    New,
}

pub struct TweDoc {
    pub name: String,
    pub src: Src,
    pub snd: Sound,
    peaks: Peaks,
    /// Undo: the sound before the last edit (Undo again = Redo).
    undo: Option<(Sound, String)>,
    undone: bool,
    /// What Revert goes back to (copy mode).
    saved: Sound,
    dirty: bool,
    /// Edits a copy (File Backup when it was opened): Save / Revert.
    copy_mode: bool,
    pos: usize,
    sel: Option<(usize, usize)>,
    mask: Mask,
    sel_lock: bool,
    sel_len_lock: bool,
    loop_lock: bool,
    loop_len_lock: bool,
    /// Horizontal zoom 1..22 (frames per pixel = 2^(h-3)), vertical 1..10.
    hz: u8,
    vz: u8,
    prev_zoom: Option<(u8, u8, f64)>,
    /// First frame shown.
    scroll: f64,
    /// Vertical centre when zoomed in (-1..1).
    vcenter: f32,
    tab: u8,
    drag: Option<Drag>,
    mouse: Option<usize>,
    fit_pending: bool,
    /// The waveform's width (pixels) when last drawn.
    view_w: f32,
}

#[derive(Clone, Copy)]
enum Drag {
    Sel(usize, usize),
    LoopStart,
    LoopEnd,
    Scroll(f32, f64),
}

impl TweDoc {
    pub fn new(name: String, src: Src, snd: Sound, copy_mode: bool) -> TweDoc {
        let peaks = Peaks::of(&snd);
        TweDoc {
            name,
            src,
            saved: snd.clone(),
            snd,
            peaks,
            undo: None,
            undone: false,
            dirty: false,
            copy_mode,
            pos: 0,
            sel: None,
            mask: BOTH,
            sel_lock: false,
            sel_len_lock: false,
            loop_lock: false,
            loop_len_lock: false,
            hz: 12,
            vz: 1,
            prev_zoom: None,
            scroll: 0.0,
            vcenter: 0.0,
            tab: 0,
            drag: None,
            mouse: None,
            fit_pending: true,
            view_w: 700.0,
        }
    }

    fn spp(&self) -> f64 {
        2f64.powi(self.hz as i32 - 3)
    }

    fn rate(&self) -> u32 {
        self.snd.rate.max(1)
    }

    /// The selected channels that the file has.
    fn mask(&self) -> Mask {
        if self.snd.channels() == 1 {
            1
        } else {
            self.mask
        }
    }

    fn all_channels(&self) -> bool {
        self.snd.channels() == 1 || self.mask == BOTH
    }

    /// The edit's range: the selection.
    fn range(&self) -> Option<std::ops::Range<usize>> {
        self.sel.filter(|(a, b)| b > a).map(|(a, b)| a..b)
    }

    /// Before an edit: Undo keeps the sound.
    fn before(&mut self, what: &str) {
        self.undo = Some((self.snd.clone(), what.to_string()));
        self.undone = false;
    }

    /// After an edit: drawing data, ranges kept inside the file.
    fn after(&mut self) {
        self.peaks = Peaks::of(&self.snd);
        let n = self.snd.frames();
        self.pos = self.pos.min(n);
        self.sel = self.sel.map(|(a, b)| (a.min(n), b.min(n))).filter(|(a, b)| b > a);
        self.dirty = true;
    }

    fn undo(&mut self) {
        if let Some((s, w)) = self.undo.take() {
            let now = std::mem::replace(&mut self.snd, s);
            self.undo = Some((now, w));
            self.undone = !self.undone;
            self.after();
        }
    }

    /// Fit the whole file into `w` pixels.
    fn fit(&mut self, w: f32, from: usize, to: usize) {
        let n = (to.saturating_sub(from)).max(1) as f64;
        let mut h = 1u8;
        while h < 22 && n / 2f64.powi(h as i32 - 3) > w as f64 {
            h += 1;
        }
        self.hz = h;
        self.scroll = from as f64;
    }

    fn remember_zoom(&mut self) {
        self.prev_zoom = Some((self.hz, self.vz, self.scroll));
    }

    fn set_sel(&mut self, a: usize, b: usize) {
        let n = self.snd.frames();
        let (a, b) = (a.min(b).min(n), a.max(b).min(n));
        self.sel = (b > a).then_some((a, b));
    }
}

/// TWE's view settings.
#[derive(Clone, Debug)]
pub struct TweOpts {
    pub snap: Snap,
    pub hide_wave: bool,
    /// 0 hidden, 1 top, 2 bottom
    pub overview: u8,
    /// 0 hidden, 1 time, 2 samples
    pub time_ruler: u8,
    /// 0 hidden, 1 %, 2 dB, 3 value
    pub level_ruler: u8,
    pub scroll_play: bool,
    pub connect_dots: bool,
    /// File Backup: files open as a copy (Save / Revert), else every edit
    /// goes into the original (TWE's default).
    pub backup: bool,
    pub tb: [bool; 3],
    pub vol: u8,
}

impl Default for TweOpts {
    fn default() -> Self {
        TweOpts { snap: Snap::None, hide_wave: false, overview: 1, time_ruler: 1, level_ruler: 1, scroll_play: true, connect_dots: true, backup: false, tb: [true; 3], vol: 100 }
    }
}

enum Dlg {
    New { aiff: bool, stereo: bool, bits: u16, rate: u32, init: Initial, amp: f32, freq: f64, ms: u32 },
    Resample { order: usize, rej: u32, rate: u32 },
    Bits(u16),
    DeleteCh(usize),
    Format(bool),
    Xfade { release: bool, sus: f32, rel: f32, curve: Curve },
    Eq { bands: [Band; 3], band: usize },
    TimeComp { len: usize },
    Pitch { pct: f64 },
    Gain { pct: f32 },
    Normalize { pct: f32 },
    Dc { auto: bool, value: f64 },
    About,
    Keys,
    /// Close a copy with changes: Yes / No / Cancel (then: close all?)
    AskClose(usize, bool),
}

struct Play {
    _out: crate::waveout::WavePlay,
    start: Instant,
    doc: usize,
    from: usize,
    to: usize,
    lp: Option<(usize, usize)>,
    rate: u32,
    /// Frames of audio handed to the output.
    total: usize,
}

impl Play {
    /// The frame playing now; None when it has ended.
    fn now(&self) -> Option<usize> {
        let f = (self.start.elapsed().as_secs_f64() * self.rate as f64) as usize;
        if f >= self.total {
            return None;
        }
        match self.lp {
            Some((a, e)) if self.from + f >= e => Some(a + (self.from + f - e) % (e - a).max(1)),
            _ => (self.from + f < self.to).then_some(self.from + f),
        }
    }
}

struct Rec {
    rec: crate::wavein::WaveRec,
    doc: usize,
    at: usize,
    start: Instant,
}

pub struct TweState {
    pub docs: Vec<TweDoc>,
    cur: usize,
    clip: Option<Clip>,
    play: Option<Play>,
    rec: Option<Rec>,
    dlg: Option<Dlg>,
    tex: Option<HashMap<String, egui::TextureHandle>>,
    tried: bool,
    pick: crate::platform::PickedFiles,
}

impl TweState {
    fn new() -> TweState {
        TweState { docs: Vec::new(), cur: 0, clip: None, play: None, rec: None, dlg: None, tex: None, tried: false, pick: Default::default() }
    }

    fn load(&mut self, ctx: &egui::Context) {
        if self.tried {
            return;
        }
        self.tried = true;
        let Some(exe) = crate::platform::read(&crate::platform::xg4("TWE.EXE")) else { return };
        let keys = ["128", "137", "151", "SELLOCKU", "SELLOCKD", "LOOPPOSU", "LOOPPOSD", "LOOPLENU", "LOOPLEND", "ZOOM_PU", "ZOOM_MU", "138", "139", "140", "141", "142"];
        let mut m = HashMap::new();
        for (k, b) in crate::peres::load_bitmaps_by_key(&exe, |k| keys.contains(&k)) {
            let img = egui::ColorImage::from_rgba_unmultiplied([b.w, b.h], &b.rgba);
            m.insert(k.clone(), ctx.load_texture(format!("twe{k}"), img, egui::TextureOptions::NEAREST));
        }
        self.tex = (!m.is_empty()).then_some(m);
    }
}

/// What the window asks the App to do.
enum Act {
    /// Put doc's sound back where it came from (the song or its file).
    Store(usize),
    Status(String),
    /// Close doc (after Yes in the close question; then all: Close All).
    Close(usize, bool),
}

/// "hh mm ss mmm" of a frame (TWE's time boxes).
fn hms(f: usize, rate: u32) -> String {
    let ms = (f as f64 * 1000.0 / rate.max(1) as f64).round() as u64;
    format!("{:02} {:02} {:02} {:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// "hh:mm:ss.mmm" (the status bar).
fn hms_dot(f: usize, rate: u32) -> String {
    let ms = (f as f64 * 1000.0 / rate.max(1) as f64).round() as u64;
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// A typed time ("h m s ms", "m:s.ms", seconds) as frames.
fn parse_time(s: &str, rate: u32) -> Option<f64> {
    let parts: Vec<f64> = s.split(|c: char| c == ' ' || c == ':' || c == '.').filter(|p| !p.is_empty()).map(|p| p.parse::<f64>().ok()).collect::<Option<_>>()?;
    let ms = match parts.len() {
        1 => parts[0] * 1000.0,
        2 => parts[0] * 1000.0 + parts[1],
        3 => parts[0] * 60_000.0 + parts[1] * 1000.0 + parts[2],
        4 => parts[0] * 3_600_000.0 + parts[1] * 60_000.0 + parts[2] * 1000.0 + parts[3],
        _ => return None,
    };
    Some(ms * rate as f64 / 1000.0)
}

/// A frame shown as samples and as time, both typed into.
fn frame_cells(ui: &mut egui::Ui, v: &mut usize, max: usize, rate: u32, enabled: bool) -> bool {
    let mut ch = false;
    ui.add_enabled_ui(enabled, |ui| {
        ch |= ui.add(egui::DragValue::new(v).range(0..=max).speed(1.0 + max as f64 / 2000.0)).changed();
        let mut t = *v as f64;
        let r = ui.add(
            egui::DragValue::new(&mut t)
                .range(0.0..=max as f64)
                .speed(rate as f64 / 100.0)
                .custom_formatter(move |x, _| hms(x as usize, rate))
                .custom_parser(move |s| parse_time(s, rate)),
        );
        if r.changed() {
            *v = t.round() as usize;
            ch = true;
        }
    });
    ch
}

/// A key pressed with exactly these modifiers (taken from the input).
fn key(ui: &egui::Ui, k: egui::Key, cmd: bool, alt: bool, shift: bool) -> bool {
    ui.input_mut(|i| {
        let at = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == k && modifiers.command == cmd && modifiers.alt == alt && modifiers.shift == shift));
        if let Some(p) = at {
            i.events.remove(p);
            true
        } else {
            false
        }
    })
}

const WAVE_BG: Color32 = Color32::WHITE;
const WAVE_FG: Color32 = Color32::from_rgb(0, 0, 255);
const WAVE_FAR: Color32 = Color32::from_rgb(0, 0, 128);
const SEL_BG: Color32 = Color32::BLACK;
const SEL_FG: Color32 = Color32::from_rgb(255, 255, 0);
const LOOP_C: Color32 = Color32::from_rgb(160, 90, 30);
const POS_C: Color32 = Color32::from_rgb(0, 170, 0);
const PLAY_C: Color32 = Color32::from_rgb(230, 0, 0);
const OVER_FG: Color32 = Color32::from_rgb(220, 0, 0);

impl App {
    /// Job ▸ Wave Editor TWE: the selected WAVE block's file.
    pub(super) fn open_wave_editor(&mut self) {
        let Some((_ti, _from, _to, file)) = self.vts_selected_wave() else {
            self.status = "Wave Editor TWE: select a WAVE block in the Track View first.".into();
            return;
        };
        let st = self.twe.get_or_insert_with(TweState::new);
        if let Some(i) = st.docs.iter().position(|d| d.src == Src::Song(file.clone())) {
            st.cur = i;
            return;
        }
        let tracks = self.edit.clone();
        let Some(snd) = self.wave_bytes(&tracks, &file).and_then(|b| Sound::decode(&b)) else {
            self.status = format!("Wave Editor TWE: the WAVE file {} was not found (or is not PCM).", wave::base_name(&file));
            if self.twe.as_ref().is_some_and(|s| s.docs.is_empty()) {
                self.twe = None;
            }
            return;
        };
        let backup = self.twe_opts.backup;
        let st = self.twe.get_or_insert_with(TweState::new);
        st.docs.push(TweDoc::new(wave::base_name(&file).to_string(), Src::Song(file), snd, backup));
        st.cur = st.docs.len() - 1;
    }

    /// Save: the doc's sound back into the song (its embedded file, else its
    /// file on disk, else embedded now); the blocks that played the whole
    /// file follow its new length.
    fn twe_store(&mut self, path: &str, snd: &Sound, old_ms: f64) -> String {
        let bytes = snd.encode();
        self.tv_snapshot("Wave Editor TWE");
        let base = wave::base_name(path).to_string();
        let mut done = None;
        for t in &mut self.edit {
            for w in &mut t.waves {
                if wave::base_name(&w.name).eq_ignore_ascii_case(&base) {
                    w.data = bytes.clone();
                    done = Some("in the song".to_string());
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if done.is_none() {
            let p = std::path::PathBuf::from(path);
            let disk = if p.exists() { Some(p) } else { self.file_path.as_ref().and_then(|f| f.parent()).map(|d| d.join(&base)).filter(|p| p.exists()) };
            if let Some(p) = disk {
                match std::fs::write(&p, &bytes) {
                    Ok(()) => done = Some(p.display().to_string()),
                    Err(e) => self.status = format!("Wave Editor TWE: {} could not be written ({e}); the file goes into the song.", p.display()),
                }
            }
        }
        if done.is_none() {
            self.edit[0].waves.push(WaveFile { name: path.to_string(), data: bytes });
            done = Some("in the song (save it as XWS with Wave)".into());
        }
        // the blocks as long as the old file follow its length
        let tm = self.time_map();
        let new_ms = snd.len_ms();
        for t in &mut self.edit {
            for k in 0..t.others.len() {
                let Some(mut w) = wave::wave_of(&t.others[k]) else { continue };
                if !wave::base_name(&w.file).eq_ignore_ascii_case(&base) {
                    continue;
                }
                let at = t.others[k].t();
                let old_gate = tm.from_ms(tm.to_ms(at) + old_ms).saturating_sub(at);
                if w.gate.abs_diff(old_gate) > 1 {
                    continue;
                }
                let gate = tm.from_ms(tm.to_ms(at) + new_ms).saturating_sub(at).max(1);
                for b in &mut t.blocks {
                    if b.start == at && b.end.abs_diff(at + w.gate) <= 1 {
                        b.end = at + gate;
                    }
                }
                w.gate = gate;
                t.others[k] = wave::wave_event(at, &WaveEvent { port: w.port, gate, file: w.file.clone() });
            }
        }
        self.wave_cache.remove(path);
        self.song_edited();
        done.unwrap_or_default()
    }

    pub(super) fn wave_editor_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.twe.take() else { return };
        st.load(ctx);
        let mut opts = self.twe_opts.clone();
        let mut acts: Vec<Act> = Vec::new();
        let title = match st.docs.get(st.cur) {
            Some(d) => format!("Wave Editor TWE - [{}{}]", d.name, if d.dirty && d.copy_mode { " *" } else { "" }),
            None => "Wave Editor TWE".into(),
        };
        let mut open = super::doc_window(ctx, "wave_editor_twe", &title, [960.0, 600.0], |ui| {
            twe_body(ui, &mut st, &mut opts, &mut acts);
        });
        // the input of a recording ends with Stop, the window's Close too
        if !open {
            let ask = st.docs.iter().position(|d| d.copy_mode && d.dirty);
            if let Some(i) = ask {
                st.cur = i;
                st.dlg = Some(Dlg::AskClose(i, true));
                open = true;
            }
        }
        // the original mode: a change goes into the file at once (a drag when it ends)
        for (i, d) in st.docs.iter().enumerate() {
            if !d.copy_mode && d.dirty && d.src != Src::New && d.drag.is_none() && !ctx.input(|inp| inp.pointer.any_down()) {
                acts.push(Act::Store(i));
            }
        }
        if st.play.as_ref().is_some_and(|p| p.now().is_none()) {
            st.play = None;
        }
        if st.play.is_some() || st.rec.is_some() {
            ctx.request_repaint();
        }
        for a in acts {
            match a {
                Act::Store(i) => {
                    let Some(d) = st.docs.get_mut(i) else { continue };
                    match d.src.clone() {
                        Src::Song(path) => {
                            let old_ms = d.saved.len_ms();
                            let snd = d.snd.clone();
                            d.saved = snd.clone();
                            d.dirty = false;
                            let at = self.twe_store(&path, &snd, old_ms);
                            self.status = format!("Wave Editor TWE: {} saved {at}.", wave::base_name(&path));
                        }
                        Src::Disk(path) => {
                            let bytes = d.snd.encode();
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                self.status = match std::fs::write(&path, &bytes) {
                                    Ok(()) => {
                                        d.saved = d.snd.clone();
                                        d.dirty = false;
                                        format!("Wave Editor TWE: saved {path}.")
                                    }
                                    Err(e) => {
                                        // not again every frame: the doc becomes a copy (Save / Save As)
                                        d.copy_mode = true;
                                        format!("Wave Editor TWE: {path} could not be written ({e}); edit it as a copy and use Save As.")
                                    }
                                };
                            }
                            #[cfg(target_arch = "wasm32")]
                            {
                                let ext = if d.snd.aiff { "aif" } else { "wav" };
                                if let Some(m) = crate::platform::save_song(wave::base_name(&path), ext, "Sound File", &bytes) {
                                    d.saved = d.snd.clone();
                                    d.dirty = false;
                                    self.status = m;
                                }
                            }
                        }
                        Src::New => {
                            let ext = if d.snd.aiff { "aif" } else { "wav" };
                            let name = format!("{}.{ext}", d.name.trim_end_matches(".wav").trim_end_matches(".aif"));
                            if let Some((m, p)) = crate::platform::save_song_to(&name, ext, if d.snd.aiff { "AIFF File (*.aif)" } else { "Wave File (*.wav)" }, &d.snd.encode()) {
                                if let Some(p) = p {
                                    d.name = wave::base_name(&p.to_string_lossy()).to_string();
                                    d.src = Src::Disk(p.to_string_lossy().into_owned());
                                }
                                d.saved = d.snd.clone();
                                d.dirty = false;
                                self.status = m;
                            }
                        }
                    }
                }
                Act::Status(s) => self.status = s,
                Act::Close(i, all) => {
                    close_doc(&mut st, i, true);
                    if all {
                        close_all(&mut st);
                    }
                }
            }
        }
        self.twe_opts = opts;
        if open && !st.docs.is_empty() {
            self.twe = Some(st);
        }
    }
}

/// Toolbar icon `i` of strip `key` (16 × 15 each); true when clicked.
fn tool(ui: &mut egui::Ui, tex: Option<&HashMap<String, egui::TextureHandle>>, key: &str, i: usize, label: &str, tip: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    let p = ui.painter();
    if on || resp.is_pointer_button_down_on() {
        p.rect_filled(r, 2.0, Color32::from_gray(200));
        p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_gray(90)));
    } else if resp.hovered() {
        p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::from_gray(140)));
    }
    match tex.and_then(|t| t.get(key)) {
        Some(t) => {
            let w = t.size()[0] as f32;
            let uv = Rect::from_min_max(pos2(i as f32 * 16.0 / w, 0.0), pos2((i as f32 + 1.0) * 16.0 / w, 1.0));
            p.image(t.id(), Rect::from_center_size(r.center(), vec2(16.0, 15.0)), uv, Color32::WHITE);
        }
        None => {
            p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(11.0), ui.visuals().text_color());
        }
    }
    resp.clicked()
}

/// A small bitmap toggle (the locks, Loop): `key`U / `key`D.
fn bmp_toggle(ui: &mut egui::Ui, tex: Option<&HashMap<String, egui::TextureHandle>>, key: &str, size: egui::Vec2, on: &mut bool, label: &str, tip: &str) {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_text(tip);
    if resp.clicked() {
        *on = !*on;
    }
    let p = ui.painter();
    match tex.and_then(|t| t.get(&format!("{key}{}", if *on { "D" } else { "U" }))) {
        Some(t) => {
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.rect_filled(r, 1.0, if *on { Color32::from_gray(150) } else { Color32::from_gray(210) });
            p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(9.0), Color32::BLACK);
        }
    }
}

fn twe_body(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    // a file picked with File ▸ Open
    if let Some(files) = st.pick.borrow_mut().take() {
        for f in files {
            match f.read().and_then(|b| Sound::decode(&b)) {
                Some(s) => {
                    // in the browser a file is saved by downloading it: always a copy
                    let copy = o.backup || cfg!(target_arch = "wasm32");
                    st.docs.push(TweDoc::new(f.name.clone(), Src::Disk(f.label().to_string()), s, copy));
                    st.cur = st.docs.len() - 1;
                }
                None => acts.push(Act::Status(format!("Wave Editor TWE: {} is not a WAV / AIFF file it reads.", f.name))),
            }
        }
    }
    st.cur = st.cur.min(st.docs.len().saturating_sub(1));
    menus(ui, st, o, acts);
    toolbars(ui, st, o, acts);
    if st.docs.len() > 1 {
        ui.horizontal(|ui| {
            for i in 0..st.docs.len() {
                let d = &st.docs[i];
                if ui.selectable_label(i == st.cur, format!("{}{}", d.name, if d.dirty && d.copy_mode { " *" } else { "" })).clicked() {
                    st.cur = i;
                }
            }
        });
    }
    if st.docs.is_empty() {
        return;
    }
    keys(ui, st, o, acts);
    dialogs(&ctx, st, o, acts);
    if st.docs.is_empty() {
        return;
    }
    let playing = st.play.as_ref().filter(|p| p.doc == st.cur).and_then(|p| p.now());
    let recording = st.rec.as_ref().filter(|r| r.doc == st.cur).map(|r| (r.start.elapsed().as_secs_f64(), r.rec.peak()));
    let tex = st.tex.as_ref();
    let d = &mut st.docs[st.cur];
    info_strip(ui, d, tex);
    ui.separator();
    // status bar at the bottom, File Info / Device on the left, the waves
    let avail = ui.available_rect_before_wrap();
    let status_r = Rect::from_min_max(pos2(avail.left(), avail.bottom() - 18.0), avail.max);
    let left_r = Rect::from_min_max(avail.min, pos2(avail.left() + 150.0, status_r.top() - 2.0));
    let wave_r = Rect::from_min_max(pos2(left_r.right() + 4.0, avail.top()), pos2(avail.right(), status_r.top() - 2.0));
    ui.allocate_rect(avail, Sense::hover());
    let mut left = ui.child_ui(left_r, egui::Layout::top_down(egui::Align::Min), None);
    info_tabs(&mut left, d, o, recording);
    waves(ui, wave_r, d, o, playing);
    // status bar
    let p = ui.painter();
    p.rect_filled(status_r, 0.0, ui.visuals().faint_bg_color);
    let r = d.rate();
    let f = |x: usize| format!("{}({x})", hms_dot(x, r));
    let (s, e) = d.sel.unwrap_or((d.pos, d.pos));
    let text = format!("N {}     S {}     E {}     D {}", d.mouse.map(f).unwrap_or_else(|| "--:--:--.---".into()), f(s), f(e), f(e - s));
    p.text(status_r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, text, FontId::monospace(11.0), ui.visuals().text_color());
}

fn menus(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    let has = !st.docs.is_empty();
    let ctx = ui.ctx().clone();
    egui::menu::bar(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("New...\tCtrl+N").clicked() {
                st.dlg = Some(Dlg::New { aiff: false, stereo: false, bits: 16, rate: 44100, init: Initial::Silence, amp: 1.0, freq: 440.0, ms: 1000 });
                ui.close_menu();
            }
            if ui.button("Open...\tCtrl+O").clicked() {
                crate::platform::pick_files(&st.pick, &ctx, "Sound File (*.wav;*.aif)", &["wav", "WAV", "aif", "AIF", "aiff", "AIFF"]);
                ui.close_menu();
            }
            if ui.add_enabled(has, egui::Button::new("Close")).clicked() {
                close_doc(st, st.cur, false);
                ui.close_menu();
            }
            ui.separator();
            let d = st.docs.get(st.cur);
            let save_ok = d.is_some_and(|d| d.copy_mode || d.src == Src::New);
            let can_revert = d.is_some_and(|d| d.copy_mode && d.dirty);
            let stereo = d.is_some_and(|d| d.snd.channels() == 2);
            let rate = d.map_or(44100, |d| d.rate());
            let bits16 = d.is_some_and(|d| d.snd.bits == 16);
            let aiff = d.is_some_and(|d| d.snd.aiff);
            if ui.add_enabled(save_ok, egui::Button::new("Save\tCtrl+S")).on_hover_text("Copy mode (Options ▸ File Backup): the edits go into the file; the original mode writes every edit at once").clicked() {
                acts.push(Act::Store(st.cur));
                ui.close_menu();
            }
            if ui.add_enabled(has, egui::Button::new("Save As...")).clicked() {
                save_as(st, acts);
                ui.close_menu();
            }
            if ui.add_enabled(can_revert, egui::Button::new("Revert\tCtrl+R")).clicked() {
                revert(st);
                ui.close_menu();
            }
            ui.separator();
            if ui.add_enabled(has, egui::Button::new("Resample...")).clicked() {
                st.dlg = Some(Dlg::Resample { order: 64, rej: 80, rate });
                ui.close_menu();
            }
            if ui.add_enabled(has, egui::Button::new("Convert Bit Size...")).clicked() {
                st.dlg = Some(Dlg::Bits(if bits16 { 8 } else { 16 }));
                ui.close_menu();
            }
            if ui.add_enabled(has && !stereo, egui::Button::new("Add Channel")).clicked() {
                edit(st, o, acts, "Add Channel", |d| {
                    d.snd.add_channel();
                    d.mask = BOTH;
                });
                ui.close_menu();
            }
            if ui.add_enabled(stereo, egui::Button::new("Delete Channel...")).clicked() {
                st.dlg = Some(Dlg::DeleteCh(1));
                ui.close_menu();
            }
            if ui.add_enabled(stereo, egui::Button::new("Swap Channels")).clicked() {
                edit(st, o, acts, "Swap Channels", |d| d.snd.swap_channels());
                ui.close_menu();
            }
            if ui.add_enabled(has, egui::Button::new("Format Conversion...")).clicked() {
                st.dlg = Some(Dlg::Format(!aiff));
                ui.close_menu();
            }
            ui.separator();
            ui.add_enabled(false, egui::Button::new("Import From Sampler...")).on_disabled_hover_text("A3000 / A4000 / A5000 / EX5 over SCSI: not in XGWorks NextGen");
            ui.add_enabled(false, egui::Button::new("Export To Sampler...")).on_disabled_hover_text("A3000 / A4000 / A5000 / EX5 over SCSI: not in XGWorks NextGen");
            ui.separator();
            if ui.button("Quit").clicked() {
                close_all(st);
                ui.close_menu();
            }
        });
        ui.add_enabled_ui(has, |ui| {
            ui.menu_button("Edit", |ui| edit_menu(ui, st, o, acts));
            ui.menu_button("View", |ui| view_menu(ui, st, o));
        });
        ui.menu_button("Options", |ui| {
            ui.add_enabled(false, egui::Button::new("Rescan SCSI"));
            ui.add_enabled(false, egui::Button::new("Windows Sound Device Configuration...")).on_disabled_hover_text("The default audio input and output are used");
            ui.add_enabled(false, egui::Button::new("Select Working Dir...")).on_disabled_hover_text("The files are edited in memory");
            if ui.checkbox(&mut o.backup, "File Backup").on_hover_text("Files opened from now on are edited as a copy: Save writes them, Revert goes back (else every edit goes into the original at once)").clicked() {
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Preferences...").clicked() {
                st.dlg = Some(Dlg::Keys);
                ui.close_menu();
            }
        });
        ui.menu_button("Window", |ui| {
            ui.menu_button("Toolbar", |ui| {
                ui.checkbox(&mut o.tb[0], "Transport");
                ui.checkbox(&mut o.tb[1], "Standard");
                ui.checkbox(&mut o.tb[2], "View");
            });
            ui.separator();
            if ui.add_enabled(has, egui::Button::new("Close All")).clicked() {
                close_all(st);
                ui.close_menu();
            }
            if ui.add_enabled(st.docs.len() > 1, egui::Button::new("Next Window")).clicked() {
                st.cur = (st.cur + 1) % st.docs.len();
                ui.close_menu();
            }
            ui.separator();
            for i in 0..st.docs.len() {
                if ui.radio(i == st.cur, format!("{} {}", i + 1, st.docs[i].name)).clicked() {
                    st.cur = i;
                    ui.close_menu();
                }
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("About TWE...").clicked() {
                st.dlg = Some(Dlg::About);
                ui.close_menu();
            }
        });
    });
}

fn edit_menu(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    let d = &st.docs[st.cur];
    let sel = d.range().is_some();
    let all = d.all_channels();
    let clip = st.clip.is_some();
    let undo = match &d.undo {
        Some((_, w)) => format!("{} {w}\tCtrl+Z", if d.undone { "Redo" } else { "Undo" }),
        None => "Undo\tCtrl+Z".into(),
    };
    let both = "A stereo file: select both channels";
    if ui.add_enabled(d.undo.is_some(), egui::Button::new(undo)).clicked() {
        cmd(st, o, acts, Cmd::Undo);
        ui.close_menu();
    }
    ui.separator();
    let items: [(&str, Cmd, bool, &str); 9] = [
        ("Cut\tCtrl+X", Cmd::Cut, sel && all, both),
        ("Copy\tCtrl+C", Cmd::Copy, sel, ""),
        ("Paste\tCtrl+V", Cmd::Paste, clip, "At the play location or the selection's start; overwrites"),
        ("Insert\tCtrl+I", Cmd::Insert, clip && all, "At the play location (or instead of the selection); the rest moves back"),
        ("Clear\tCtrl+Del", Cmd::Clear, sel && all, both),
        ("Select All\tCtrl+A", Cmd::SelectAll, true, ""),
        ("Trim\tCtrl+T", Cmd::Trim, sel && all, both),
        ("Mix\tCtrl+M", Cmd::Mix, clip, "Mixed into the sound from the play location or the selection's start"),
        ("", Cmd::SelectAll, false, ""),
    ];
    for (label, c, en, tip) in items {
        if label.is_empty() {
            continue;
        }
        let r = ui.add_enabled(en, egui::Button::new(label));
        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
        if r.clicked() {
            cmd(st, o, acts, c);
            ui.close_menu();
        }
    }
    ui.separator();
    let d = &st.docs[st.cur];
    let lp = d.snd.lp.is_some();
    let n = d.range().map_or(0, |r| r.len());
    for (label, c) in [("Reverse", Cmd::Reverse), ("Invert", Cmd::Invert), ("Fade In", Cmd::FadeIn), ("Fade Out", Cmd::FadeOut)] {
        if ui.add_enabled(sel, egui::Button::new(label)).clicked() {
            cmd(st, o, acts, c);
            ui.close_menu();
        }
    }
    if ui.add_enabled(lp, egui::Button::new("Loop Crossfade...")).clicked() {
        st.dlg = Some(Dlg::Xfade { release: false, sus: 10.0, rel: 10.0, curve: Curve::Linear });
        ui.close_menu();
    }
    if ui.add_enabled(sel, egui::Button::new("EQ...")).clicked() {
        st.dlg = Some(Dlg::Eq { bands: EQ_INIT, band: 1 });
        ui.close_menu();
    }
    if ui.add_enabled(sel && all, egui::Button::new("Time Comp/Exp...")).clicked() {
        st.dlg = Some(Dlg::TimeComp { len: n });
        ui.close_menu();
    }
    if ui.add_enabled(sel, egui::Button::new("Pitch Shift...")).clicked() {
        st.dlg = Some(Dlg::Pitch { pct: 100.0 });
        ui.close_menu();
    }
    if ui.add_enabled(sel, egui::Button::new("Gain...")).clicked() {
        st.dlg = Some(Dlg::Gain { pct: 100.0 });
        ui.close_menu();
    }
    if ui.add_enabled(sel, egui::Button::new("Normalize...")).clicked() {
        st.dlg = Some(Dlg::Normalize { pct: 100.0 });
        ui.close_menu();
    }
    if ui.add_enabled(sel, egui::Button::new("Silence")).clicked() {
        cmd(st, o, acts, Cmd::Silence);
        ui.close_menu();
    }
    if ui.button("DC Offset...").clicked() {
        let v = st.docs[st.cur].snd.dc_value(0);
        st.dlg = Some(Dlg::Dc { auto: true, value: v.round() });
        ui.close_menu();
    }
    ui.separator();
    if ui.add_enabled(sel, egui::Button::new("Selection to New")).clicked() {
        cmd(st, o, acts, Cmd::ToNew);
        ui.close_menu();
    }
}

fn view_menu(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts) {
    ui.menu_button("Go to", |ui| {
        for (l, g) in [("Top\tLeft", Go::Top), ("End\tRight", Go::End), ("Selection Top\tCtrl+Left", Go::SelTop), ("Selection End\tCtrl+Right", Go::SelEnd), ("Loop Top\tAlt+Ctrl+Left", Go::LoopTop), ("Loop End\tAlt+Ctrl+Right", Go::LoopEnd), ("Play location", Go::Pos)] {
            if ui.button(l).clicked() {
                let d = &mut st.docs[st.cur];
                let w = d.view_w;
                go(d, g, w);
                ui.close_menu();
            }
        }
    });
    ui.menu_button("Zoom", |ui| {
        for (l, z) in [("Vertical Full Zoom In\tCtrl+Y", Zoom::VIn), ("Vertical Full Zoom Out\tCtrl+J", Zoom::VOut), ("Horizontal Full Zoom In\tCtrl+H", Zoom::HIn), ("Horizontal Full Zoom Out\tCtrl+G", Zoom::HOut), ("Fit To Selection\tCtrl+F", Zoom::Sel), ("Fit To Loop\tCtrl+L", Zoom::Loop), ("Previous Zoom\tZ", Zoom::Prev)] {
            if ui.button(l).clicked() {
                zoom(&mut st.docs[st.cur], z);
                ui.close_menu();
            }
        }
    });
    ui.menu_button("Selection", |ui| {
        let d = &mut st.docs[st.cur];
        if ui.add_enabled(d.snd.lp.is_some(), egui::Button::new("Select Loop")).clicked() {
            if let Some((a, e)) = d.snd.lp {
                d.set_sel(a, e);
            }
            ui.close_menu();
        }
        if ui.add_enabled(d.range().is_some(), egui::Button::new("Selection to Loop")).clicked() {
            d.snd.lp = d.sel;
            d.dirty = true;
            ui.close_menu();
        }
    });
    ui.menu_button("Auto Snap", |ui| {
        ui.radio_value(&mut o.snap, Snap::None, "None");
        ui.radio_value(&mut o.snap, Snap::ZeroCross, "Zero Cross");
        ui.radio_value(&mut o.snap, Snap::Level, "Level");
    });
    ui.separator();
    let mut show = !o.hide_wave;
    ui.checkbox(&mut show, "Show Waveform");
    o.hide_wave = !show;
    ui.menu_button("Overview", |ui| {
        ui.radio_value(&mut o.overview, 0, "Hide");
        ui.radio_value(&mut o.overview, 1, "Top");
        ui.radio_value(&mut o.overview, 2, "Bottom");
    });
    ui.menu_button("Time Ruler", |ui| {
        ui.radio_value(&mut o.time_ruler, 0, "Hide");
        ui.radio_value(&mut o.time_ruler, 1, "Time");
        ui.radio_value(&mut o.time_ruler, 2, "Sample");
    });
    ui.menu_button("Level Ruler", |ui| {
        ui.radio_value(&mut o.level_ruler, 0, "Hide");
        ui.radio_value(&mut o.level_ruler, 1, "%");
        ui.radio_value(&mut o.level_ruler, 2, "dB");
        ui.radio_value(&mut o.level_ruler, 3, "Value");
    });
    ui.separator();
    ui.checkbox(&mut o.scroll_play, "Scroll During Playback");
    ui.checkbox(&mut o.connect_dots, "Connect dots");
}

fn toolbars(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    let mut c = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let tex = st.tex.as_ref();
        if o.tb[1] {
            if tool(ui, tex, "128", 0, "N", "New", false) {
                st.dlg = Some(Dlg::New { aiff: false, stereo: false, bits: 16, rate: 44100, init: Initial::Silence, amp: 1.0, freq: 440.0, ms: 1000 });
            }
            if tool(ui, tex, "128", 1, "O", "Open", false) {
                crate::platform::pick_files(&st.pick, &ctx, "Sound File (*.wav;*.aif)", &["wav", "WAV", "aif", "AIF", "aiff", "AIFF"]);
            }
            if tool(ui, tex, "128", 2, "S", "Save", false) {
                c = Some(Cmd::Save);
            }
            ui.add_space(6.0);
            if tool(ui, tex, "128", 3, "X", "Cut", false) {
                c = Some(Cmd::Cut);
            }
            if tool(ui, tex, "128", 4, "C", "Copy", false) {
                c = Some(Cmd::Copy);
            }
            if tool(ui, tex, "128", 5, "V", "Paste", false) {
                c = Some(Cmd::Paste);
            }
            ui.add_space(6.0);
            if tool(ui, tex, "128", 6, "?", "About", false) {
                st.dlg = Some(Dlg::About);
            }
            ui.add_space(14.0);
        }
        if o.tb[0] {
            let playing = st.play.is_some();
            let rec = st.rec.is_some();
            if tool(ui, tex, "137", 0, "|◀", "Rewind: the play location to the top", false) {
                c = Some(Cmd::Rewind);
            }
            if tool(ui, tex, "137", 1, "■", "Stop", false) {
                c = Some(Cmd::Stop);
            }
            if tool(ui, tex, "137", 2, "▶", "Play from the play location (the loop repeats when Loop is on)", playing && !rec) {
                c = Some(Cmd::Play);
            }
            if tool(ui, tex, "137", 3, "●", "Record from the play location (the default audio input)", rec) {
                c = Some(Cmd::Record);
            }
            if tool(ui, tex, "137", 4, "◀▶", "Region Play: the selection", false) {
                c = Some(Cmd::Region);
            }
            ui.add_space(14.0);
        }
        if o.tb[2] {
            if tool(ui, tex, "151", 0, "Ov", "Overview: show / hide", o.overview != 0) {
                o.overview = if o.overview == 0 { 1 } else { 0 };
            }
            if tool(ui, tex, "151", 1, "Wv", "Waveform: show / hide", !o.hide_wave) {
                o.hide_wave = !o.hide_wave;
            }
            if tool(ui, tex, "151", 2, "Lv", "Level Ruler: show / hide", o.level_ruler != 0) {
                o.level_ruler = if o.level_ruler == 0 { 1 } else { 0 };
            }
            if tool(ui, tex, "151", 3, "Tm", "Time Ruler: show / hide", o.time_ruler != 0) {
                o.time_ruler = if o.time_ruler == 0 { 1 } else { 0 };
            }
        }
    });
    if let Some(c) = c {
        if !st.docs.is_empty() || matches!(c, Cmd::Stop) {
            cmd(st, o, acts, c);
        }
    }
}

/// The strip above the waves: Play location, Sel., Loop, Zoom.
fn info_strip(ui: &mut egui::Ui, d: &mut TweDoc, tex: Option<&HashMap<String, egui::TextureHandle>>) {
    let n = d.snd.frames();
    let r = d.rate();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label("Play location");
            let mut p = d.pos;
            if frame_cells(ui, &mut p, n, r, true) {
                d.pos = p;
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label("Sel.");
                bmp_toggle(ui, tex, "SELLOCK", vec2(12.0, 36.0), &mut d.sel_lock, "L", "Selection lock: the selection does not change");
                ui.vertical(|ui| {
                    let (mut a, mut b) = d.sel.unwrap_or((d.pos, d.pos));
                    let mut len = b - a;
                    let free = !d.sel_lock;
                    ui.horizontal(|ui| {
                        ui.label("⇤");
                        if frame_cells(ui, &mut a, n, r, free) {
                            if d.sel_len_lock {
                                b = (a + len).min(n);
                            }
                            d.set_sel(a, b.max(a));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("⇥");
                        if frame_cells(ui, &mut b, n, r, free) {
                            if d.sel_len_lock {
                                a = b.saturating_sub(len);
                            }
                            d.set_sel(a.min(b), b);
                        }
                    });
                    ui.horizontal(|ui| {
                        bmp_toggle(ui, tex, "LOOPLEN", vec2(12.0, 12.0), &mut d.sel_len_lock, "=", "Length lock: changing the start or end keeps the length");
                        if frame_cells(ui, &mut len, n, r, free) {
                            d.set_sel(a, (a + len).min(n));
                        }
                    });
                });
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.toggle_value(&mut d.snd.loop_on, "Loop").on_hover_text("Loop on: Play repeats the loop; WAV files keep the loop only while it is on");
                bmp_toggle(ui, tex, "LOOPPOS", vec2(12.0, 24.0), &mut d.loop_lock, "L", "Loop lock: the loop does not change");
                ui.vertical(|ui| {
                    let (mut a, mut b) = d.snd.lp.unwrap_or((0, 0));
                    let mut len = b - a;
                    let free = !d.loop_lock;
                    let mut ch = false;
                    ui.horizontal(|ui| {
                        ui.label("⇤");
                        if frame_cells(ui, &mut a, n, r, free) {
                            if d.loop_len_lock {
                                b = (a + len).min(n);
                            }
                            ch = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("⇥");
                        if frame_cells(ui, &mut b, n, r, free) {
                            if d.loop_len_lock {
                                a = b.saturating_sub(len);
                            }
                            ch = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        bmp_toggle(ui, tex, "LOOPLEN", vec2(12.0, 12.0), &mut d.loop_len_lock, "=", "Loop length lock");
                        if frame_cells(ui, &mut len, n, r, free) {
                            b = (a + len).min(n);
                            ch = true;
                        }
                    });
                    if ch {
                        d.snd.lp = (b > a).then_some((a, b));
                        d.dirty = true;
                    }
                });
            });
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.label("Zoom");
            ui.horizontal(|ui| {
                ui.label("↔");
                if ui.small_button("−").on_hover_text("Horizontal zoom out").clicked() && d.hz < 22 {
                    d.remember_zoom();
                    d.hz += 1;
                }
                ui.label(format!("{:>2}", d.hz));
                if ui.small_button("+").on_hover_text("Horizontal zoom in").clicked() && d.hz > 1 {
                    d.remember_zoom();
                    d.hz -= 1;
                }
            });
            ui.horizontal(|ui| {
                ui.label("↕");
                if ui.small_button("−").on_hover_text("Vertical zoom out").clicked() && d.vz > 1 {
                    d.remember_zoom();
                    d.vz -= 1;
                }
                ui.label(format!("{:>2}", d.vz));
                if ui.small_button("+").on_hover_text("Vertical zoom in").clicked() && d.vz < 10 {
                    d.remember_zoom();
                    d.vz += 1;
                }
            });
        });
    });
}

/// File Info / Device.
fn info_tabs(ui: &mut egui::Ui, d: &mut TweDoc, o: &mut TweOpts, rec: Option<(f64, f32)>) {
    ui.label(format!("Editing: {}", if d.copy_mode { "Copy" } else { "Original" }));
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, 0, "File Info");
        ui.selectable_value(&mut d.tab, 1, "Device");
    });
    let s = &d.snd;
    if d.tab == 0 {
        egui::Grid::new("twe_info").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            let mut row = |k: &str, v: String| {
                ui.label(k);
                ui.label(v);
                ui.end_row();
            };
            row("File type:", if s.aiff { "AIFF" } else { "WAV" }.into());
            row("Size:", format!("{} bit", s.bits));
            row("Rate:", format!("{} Hz", s.rate));
            row("Channels:", if s.channels() == 2 { "2 (stereo)".into() } else { "1 (mono)".into() });
            row("Length:", hms_dot(s.frames(), s.rate));
            row("Samples:", s.frames().to_string());
            row("Data size:", format!("{} bytes", s.data_size()));
            row("Source:", match &d.src {
                Src::Song(_) => "the song's WAVE block".into(),
                Src::Disk(p) => wave::base_name(p).into(),
                Src::New => "new".into(),
            });
        });
    } else {
        ui.horizontal(|ui| {
            ui.label("Vol:");
            ui.add(egui::DragValue::new(&mut o.vol).range(0..=127));
        });
        ui.label("Working Volume: memory");
        ui.label("Input Audio Device:");
        ui.small("the default input");
        ui.label("Output Audio Device:");
        ui.small("the default output");
    }
    if let Some((t, pk)) = rec {
        ui.separator();
        ui.colored_label(Color32::from_rgb(220, 0, 160), format!("● Recording {t:.1} s"));
        let db = 20.0 * pk.max(1e-5).log10();
        ui.add(egui::ProgressBar::new(((db + 60.0) / 60.0).clamp(0.0, 1.0)).text(format!("{db:.0} dB")));
    }
}

/// The overview and the waveform with its rulers.
fn waves(ui: &mut egui::Ui, area: Rect, d: &mut TweDoc, o: &TweOpts, playing: Option<usize>) {
    let n = d.snd.frames();
    let nch = d.snd.channels();
    let ov_h = if o.overview != 0 { 44.0 } else { 0.0 };
    let sb_h = 12.0;
    let (ov_r, main) = match o.overview {
        1 => (Rect::from_min_size(area.min, vec2(area.width(), ov_h)), Rect::from_min_max(pos2(area.left(), area.top() + ov_h + 4.0), area.max)),
        2 => (Rect::from_min_max(pos2(area.left(), area.bottom() - ov_h), area.max), Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - ov_h - 4.0))),
        _ => (Rect::NOTHING, area),
    };
    let tr_h = if o.time_ruler != 0 { 16.0 } else { 0.0 };
    let lr_w = if o.level_ruler != 0 { 40.0 } else { 0.0 };
    let wave_r = Rect::from_min_max(pos2(main.left() + lr_w, main.top() + tr_h), pos2(main.right(), main.bottom() - sb_h));
    let ruler_r = Rect::from_min_max(pos2(wave_r.left(), main.top()), pos2(wave_r.right(), wave_r.top()));
    let sb_r = Rect::from_min_max(pos2(wave_r.left(), wave_r.bottom()), pos2(wave_r.right(), main.bottom()));
    let w = wave_r.width().max(10.0);
    d.view_w = w;
    if d.fit_pending {
        d.fit_pending = false;
        d.fit(w, 0, n);
    }
    let spp = d.spp();
    // during playback the view follows (not at zoom 11 and above)
    if let (Some(p), true) = (playing, o.scroll_play && d.hz < 11) {
        let x = (p as f64 - d.scroll) / spp;
        if x < 0.0 || x > w as f64 * 0.95 {
            d.scroll = p as f64 - w as f64 * 0.05 * spp;
        }
    }
    let span = w as f64 * spp;
    d.scroll = d.scroll.clamp(0.0, (n as f64 - span).max(0.0));
    let scroll = d.scroll;
    let x_of = |f: f64| wave_r.left() + ((f - scroll) / spp) as f32;
    let f_of = |x: f32, scroll: f64| (scroll + (x - wave_r.left()) as f64 * spp).clamp(0.0, n as f64).round() as usize;
    let p = ui.painter_at(area);
    let gain = 2f32.powi(d.vz as i32 - 1);
    let lane_h = wave_r.height() / nch as f32;
    let y_of = |c: usize, v: f32, vc: f32| {
        let top = wave_r.top() + c as f32 * lane_h;
        top + lane_h / 2.0 - ((v - vc) * gain).clamp(-1.0, 1.0) * lane_h / 2.0
    };
    let sel = d.sel.filter(|(a, b)| b > a);
    let mask = d.mask();
    // ---- the waveform
    p.rect_filled(wave_r, 0.0, WAVE_BG);
    for c in 0..nch {
        let top = wave_r.top() + c as f32 * lane_h;
        if let Some((a, b)) = sel.filter(|_| mask & (1 << c) != 0) {
            let (x0, x1) = (x_of(a as f64).max(wave_r.left()), x_of(b as f64).min(wave_r.right()));
            if x1 > x0 {
                p.rect_filled(Rect::from_min_max(pos2(x0, top), pos2(x1, top + lane_h)), 0.0, SEL_BG);
            }
        }
        p.line_segment([pos2(wave_r.left(), top + lane_h / 2.0), pos2(wave_r.right(), top + lane_h / 2.0)], Stroke::new(1.0_f32, Color32::from_gray(170)));
        if c > 0 {
            p.line_segment([pos2(wave_r.left(), top), pos2(wave_r.right(), top)], Stroke::new(1.0_f32, Color32::from_gray(90)));
        }
        if o.hide_wave {
            continue;
        }
        let fg = if d.hz >= 11 { WAVE_FAR } else { WAVE_FG };
        let in_sel = |f: usize| sel.is_some_and(|(a, b)| f >= a && f < b && mask & (1 << c) != 0);
        if spp >= 1.0 {
            let mut x = 0.0f32;
            while x < w {
                let a = (scroll + x as f64 * spp) as usize;
                let b = ((scroll + (x + 1.0) as f64 * spp) as usize).max(a + 1);
                if a >= n {
                    break;
                }
                let (lo, hi) = d.peaks.range(&d.snd, c, a, b);
                let col = if in_sel(a) { SEL_FG } else { fg };
                let (y0, y1) = (y_of(c, hi, d.vcenter), y_of(c, lo, d.vcenter));
                p.line_segment([pos2(wave_r.left() + x + 0.5, y0), pos2(wave_r.left() + x + 0.5, y1.max(y0 + 1.0))], Stroke::new(1.0_f32, col));
                x += 1.0;
            }
        } else {
            // zoomed in: the samples as dots (connected)
            let first = d.scroll.floor() as usize;
            let last = ((d.scroll + w as f64 * spp).ceil() as usize + 1).min(n);
            let mut prev: Option<egui::Pos2> = None;
            for f in first..last {
                let pt = pos2(x_of(f as f64), y_of(c, d.snd.ch[c][f], d.vcenter));
                let col = if in_sel(f) { SEL_FG } else { fg };
                if o.connect_dots {
                    if let Some(q) = prev {
                        p.line_segment([q, pt], Stroke::new(1.0_f32, col));
                    }
                } else {
                    p.line_segment([pos2(pt.x, y_of(c, 0.0, d.vcenter)), pt], Stroke::new(1.0_f32, col));
                }
                if spp < 0.3 {
                    p.circle_filled(pt, 1.5, col);
                }
                prev = Some(pt);
            }
        }
    }
    // loop (brown), play location (green), playing (red)
    if let Some((a, e)) = d.snd.lp {
        for f in [a, e] {
            let x = x_of(f as f64);
            if x >= wave_r.left() && x <= wave_r.right() {
                p.line_segment([pos2(x, ruler_r.top()), pos2(x, wave_r.bottom())], Stroke::new(1.0_f32, LOOP_C));
            }
        }
    }
    let px = x_of(d.pos as f64);
    if px >= wave_r.left() && px <= wave_r.right() {
        p.line_segment([pos2(px, wave_r.top()), pos2(px, wave_r.bottom())], Stroke::new(1.0_f32, POS_C));
    }
    if let Some(f) = playing {
        let x = x_of(f as f64);
        if x >= wave_r.left() && x <= wave_r.right() {
            p.line_segment([pos2(x, wave_r.top()), pos2(x, wave_r.bottom())], Stroke::new(1.0_f32, PLAY_C));
        }
    }
    p.rect_stroke(wave_r, 0.0, Stroke::new(1.0_f32, Color32::from_gray(100)));
    // ---- time ruler
    let text_c = ui.visuals().text_color();
    if o.time_ruler != 0 {
        p.rect_filled(ruler_r, 0.0, ui.visuals().faint_bg_color);
        // a tick every 80 px or so, at a round number of ms / samples
        let raw = 80.0 * spp;
        let step = if o.time_ruler == 1 {
            let ms = raw * 1000.0 / d.rate() as f64;
            let nice = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 30000.0, 60000.0, 120000.0, 300000.0];
            nice.iter().copied().find(|&s| s >= ms).unwrap_or(600000.0) * d.rate() as f64 / 1000.0
        } else {
            10f64.powf(raw.max(1.0).log10().ceil())
        };
        let mut f = (d.scroll / step).floor() * step;
        while f <= d.scroll + w as f64 * spp {
            let x = x_of(f);
            if x >= ruler_r.left() {
                p.line_segment([pos2(x, ruler_r.bottom() - 5.0), pos2(x, ruler_r.bottom())], Stroke::new(1.0_f32, text_c));
                let label = if o.time_ruler == 1 { hms_dot(f as usize, d.rate()).trim_start_matches("00:").to_string() } else { (f as usize).to_string() };
                p.text(pos2(x + 2.0, ruler_r.top() + 1.0), Align2::LEFT_TOP, label, FontId::proportional(9.0), text_c);
            }
            f += step;
        }
    }
    // ---- level ruler
    if o.level_ruler != 0 {
        let lr = Rect::from_min_max(pos2(main.left(), wave_r.top()), pos2(wave_r.left() - 2.0, wave_r.bottom()));
        p.rect_filled(lr, 0.0, ui.visuals().faint_bg_color);
        let full = (1u64 << (d.snd.bits.clamp(8, 32) - 1)) as f64;
        for c in 0..nch {
            for v in [1.0f32, 0.5, 0.0, -0.5, -1.0] {
                let lv = v / gain + d.vcenter;
                let y = y_of(c, lv, d.vcenter);
                let label = match o.level_ruler {
                    1 => format!("{:.0}", lv * 100.0),
                    2 => {
                        if lv == 0.0 {
                            "-∞".into()
                        } else {
                            format!("{:.0}", 20.0 * lv.abs().log10())
                        }
                    }
                    _ => format!("{:X}", (lv as f64 * full).round() as i64 & ((full as i64 * 2) - 1)),
                };
                p.text(pos2(lr.right() - 2.0, y.clamp(lr.top() + 5.0, lr.bottom() - 5.0)), Align2::RIGHT_CENTER, label, FontId::proportional(9.0), text_c);
            }
        }
    }
    // ---- overview: the whole file in red, the shown part framed
    if o.overview != 0 {
        p.rect_filled(ov_r, 0.0, WAVE_BG);
        let ow = ov_r.width().max(1.0);
        let ospp = n.max(1) as f64 / ow as f64;
        let ox = |f: f64| ov_r.left() + (f / ospp) as f32;
        if let Some((a, b)) = sel {
            p.rect_filled(Rect::from_min_max(pos2(ox(a as f64), ov_r.top()), pos2(ox(b as f64).max(ox(a as f64) + 1.0), ov_r.bottom())), 0.0, SEL_BG);
        }
        let oh = ov_r.height() / nch as f32;
        for c in 0..nch {
            let mid = ov_r.top() + oh * (c as f32 + 0.5);
            let mut x = 0.0;
            while x < ow {
                let a = (x as f64 * ospp) as usize;
                let b = (((x + 1.0) as f64 * ospp) as usize).max(a + 1);
                if a >= n {
                    break;
                }
                let (lo, hi) = d.peaks.range(&d.snd, c, a, b);
                let col = if sel.is_some_and(|(s, e)| a >= s && a < e) { SEL_FG } else { OVER_FG };
                p.line_segment([pos2(ov_r.left() + x + 0.5, mid - hi * oh / 2.0), pos2(ov_r.left() + x + 0.5, (mid - lo * oh / 2.0).max(mid - hi * oh / 2.0 + 1.0))], Stroke::new(1.0_f32, col));
                x += 1.0;
            }
        }
        if let Some((a, e)) = d.snd.lp {
            for f in [a, e] {
                p.line_segment([pos2(ox(f as f64), ov_r.top()), pos2(ox(f as f64), ov_r.bottom())], Stroke::new(1.0_f32, LOOP_C));
            }
        }
        let fr = Rect::from_min_max(pos2(ox(d.scroll), ov_r.top()), pos2(ox(d.scroll + span).min(ov_r.right()).max(ox(d.scroll) + 2.0), ov_r.bottom()));
        p.rect_stroke(fr, 0.0, Stroke::new(2.0_f32, Color32::from_gray(128)));
        p.rect_stroke(ov_r, 0.0, Stroke::new(1.0_f32, Color32::from_gray(100)));
        let r = ui.interact(ov_r, ui.id().with("twe_ov"), Sense::click_and_drag());
        if let Some(pp) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
            d.scroll = ((pp.x - ov_r.left()) as f64 * ospp - span / 2.0).max(0.0);
        }
    }
    // ---- scroll bar
    {
        p.rect_filled(sb_r, 0.0, ui.visuals().extreme_bg_color);
        let frac = |f: f64| sb_r.left() + (f / n.max(1) as f64) as f32 * sb_r.width();
        let thumb = Rect::from_min_max(pos2(frac(d.scroll), sb_r.top() + 1.0), pos2(frac(d.scroll + span).max(frac(d.scroll) + 8.0).min(sb_r.right()), sb_r.bottom() - 1.0));
        p.rect_filled(thumb, 2.0, ui.visuals().widgets.inactive.bg_fill);
        let r = ui.interact(sb_r, ui.id().with("twe_sb"), Sense::click_and_drag());
        if r.drag_started() {
            if let Some(pp) = r.interact_pointer_pos() {
                d.drag = Some(Drag::Scroll(pp.x, d.scroll));
            }
        }
        if let (Some(Drag::Scroll(x0, s0)), Some(pp)) = (d.drag, r.interact_pointer_pos()) {
            if r.dragged() {
                d.scroll = s0 + (pp.x - x0) as f64 / sb_r.width() as f64 * n as f64;
            }
        }
        if r.clicked() {
            if let Some(pp) = r.interact_pointer_pos() {
                d.scroll += if pp.x < thumb.left() { -span } else { span };
            }
        }
    }
    // ---- vertical position when zoomed in: drag the level ruler
    if o.level_ruler != 0 && d.vz > 1 {
        let lr = Rect::from_min_max(pos2(main.left(), wave_r.top()), pos2(wave_r.left() - 2.0, wave_r.bottom()));
        let r = ui.interact(lr, ui.id().with("twe_lr"), Sense::drag()).on_hover_text("Drag: the shown level range");
        if r.dragged() {
            let lim = 1.0 - 1.0 / gain;
            d.vcenter = (d.vcenter + r.drag_delta().y / lane_h * 2.0 / gain).clamp(-lim, lim);
        }
    } else if d.vz == 1 {
        d.vcenter = 0.0;
    }
    // ---- the mouse on the waveform and the time ruler
    let r = ui.interact(Rect::from_min_max(ruler_r.min, wave_r.max), ui.id().with("twe_wave"), Sense::click_and_drag());
    d.mouse = r.hover_pos().filter(|pp| wave_r.contains(*pp)).map(|pp| f_of(pp.x, scroll));
    let (ctrl, sec_down, prim_down) = ui.input(|i| (i.modifiers.command, i.pointer.secondary_down(), i.pointer.primary_down()));
    let lane_at = |y: f32| (((y - wave_r.top()) / lane_h).max(0.0) as usize).min(nch - 1);
    let snap = o.snap;
    if r.drag_started() || (r.clicked() || r.secondary_clicked()) {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let Some(pp) = origin.filter(|p| r.rect.contains(*p)).or(r.interact_pointer_pos()) {
            let f = f_of(pp.x, scroll);
            let near = |m: usize| (x_of(m as f64) - pp.x).abs() < 4.0;
            let on_ruler = pp.y < wave_r.top();
            if ctrl && prim_down || (on_ruler && d.snd.lp.is_some_and(|(a, _)| near(a))) {
                d.drag = Some(Drag::LoopStart);
            } else if ctrl && sec_down || (on_ruler && d.snd.lp.is_some_and(|(_, e)| near(e))) {
                d.drag = Some(Drag::LoopEnd);
            } else if ctrl && r.clicked() {
                d.drag = Some(Drag::LoopStart);
            } else if ctrl && r.secondary_clicked() {
                d.drag = Some(Drag::LoopEnd);
            } else if !on_ruler || r.clicked() {
                d.pos = f;
                if !d.sel_lock {
                    d.sel = None;
                    d.mask = if nch == 2 { 1 << lane_at(pp.y) } else { 1 };
                }
                d.drag = Some(Drag::Sel(f, lane_at(pp.y)));
            }
        }
    }
    if let (Some(dr), Some(pp)) = (d.drag, r.interact_pointer_pos()) {
        let f = f_of(pp.x, scroll);
        let nlen = d.snd.lp.map_or(0, |(a, e)| e - a);
        match dr {
            Drag::Sel(a0, l0) if !d.sel_lock && (r.dragged() || r.drag_stopped()) => {
                let (s, e) = (a0.min(f), a0.max(f));
                let other = d.sel.map(|(s0, e0)| if f < a0 { e0 } else { s0 });
                let (s, e) = if f < a0 { (d.snd.snap(s, true, snap, other, d.mask()), e) } else { (s, d.snd.snap(e, false, snap, other, d.mask())) };
                d.set_sel(s, e);
                let l1 = lane_at(pp.y);
                d.mask = if nch == 2 && l1 == l0 { 1 << l0 } else { BOTH };
            }
            Drag::LoopStart if !d.loop_lock => {
                let a = d.snd.snap(f, true, snap, d.snd.lp.map(|l| l.1), d.mask());
                let e = if d.loop_len_lock && nlen > 0 { (a + nlen).min(n) } else { d.snd.lp.map_or(n, |l| l.1) };
                if e > a {
                    d.snd.lp = Some((a, e));
                    d.dirty = true;
                }
            }
            Drag::LoopEnd if !d.loop_lock => {
                let e = d.snd.snap(f, false, snap, d.snd.lp.map(|l| l.0), d.mask());
                let a = if d.loop_len_lock && nlen > 0 { e.saturating_sub(nlen) } else { d.snd.lp.map_or(0, |l| l.0) };
                if e > a {
                    d.snd.lp = Some((a, e));
                    d.dirty = true;
                }
            }
            _ => {}
        }
    }
    if r.drag_stopped() || (!r.dragged() && !ui.input(|i| i.pointer.any_down())) {
        if !matches!(d.drag, Some(Drag::Scroll(..))) || !ui.input(|i| i.pointer.any_down()) {
            d.drag = None;
        }
    }
    // wheel: scroll; Ctrl + wheel: zoom
    if r.hovered() {
        let (dy, dx) = ui.input(|i| (i.raw_scroll_delta.y, i.raw_scroll_delta.x));
        if ctrl && dy != 0.0 {
            let at = d.mouse.unwrap_or(d.pos) as f64;
            let rel = (at - d.scroll) / spp;
            d.hz = if dy > 0.0 { d.hz.saturating_sub(1).max(1) } else { (d.hz + 1).min(22) };
            d.scroll = (at - rel * d.spp()).max(0.0);
        } else if dy != 0.0 || dx != 0.0 {
            d.scroll -= (dx + dy) as f64 * spp;
        }
    }
}

#[derive(Clone, Copy)]
enum Go {
    Top,
    End,
    SelTop,
    SelEnd,
    LoopTop,
    LoopEnd,
    Pos,
}

fn go(d: &mut TweDoc, g: Go, w: f32) {
    let span = w as f64 * d.spp();
    let n = d.snd.frames() as f64;
    d.scroll = match g {
        Go::Top => 0.0,
        Go::End => n - span,
        Go::SelTop => d.sel.map_or(d.scroll, |s| s.0 as f64),
        Go::SelEnd => d.sel.map_or(d.scroll, |s| s.1 as f64 - span),
        Go::LoopTop => d.snd.lp.map_or(d.scroll, |l| l.0 as f64),
        Go::LoopEnd => d.snd.lp.map_or(d.scroll, |l| l.1 as f64 - span),
        Go::Pos => d.pos as f64,
    }
    .max(0.0);
}

#[derive(Clone, Copy)]
enum Zoom {
    VIn,
    VOut,
    HIn,
    HOut,
    Sel,
    Loop,
    Prev,
}

fn zoom(d: &mut TweDoc, z: Zoom) {
    let w = d.view_w;
    let keep = (d.hz, d.vz, d.scroll);
    match z {
        Zoom::VIn => d.vz = 10,
        Zoom::VOut => d.vz = 1,
        Zoom::HIn => {
            d.hz = 1;
            d.scroll = d.pos as f64;
        }
        Zoom::HOut => d.fit(w, 0, d.snd.frames()),
        Zoom::Sel => {
            if let Some((a, b)) = d.sel {
                d.fit(w, a, b);
            }
        }
        Zoom::Loop => {
            if let Some((a, b)) = d.snd.lp {
                d.fit(w, a, b);
            }
        }
        Zoom::Prev => {
            if let Some((h, v, s)) = d.prev_zoom {
                d.hz = h;
                d.vz = v;
                d.scroll = s;
            }
        }
    }
    d.prev_zoom = Some(keep);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cmd {
    Undo,
    Cut,
    Copy,
    Paste,
    Insert,
    Clear,
    SelectAll,
    Trim,
    Mix,
    Reverse,
    Invert,
    FadeIn,
    FadeOut,
    Silence,
    ToNew,
    Save,
    Rewind,
    Stop,
    Play,
    Region,
    Record,
}

/// An edit of the current doc: Undo keeps the sound before it; in the
/// original mode the file is written at once.
fn edit(st: &mut TweState, o: &TweOpts, acts: &mut Vec<Act>, what: &str, f: impl FnOnce(&mut TweDoc)) {
    let _ = o;
    st.play = None;
    let i = st.cur;
    let d = &mut st.docs[i];
    d.before(what);
    f(d);
    d.after();
    let _ = acts;
}

fn cmd(st: &mut TweState, o: &TweOpts, acts: &mut Vec<Act>, c: Cmd) {
    if st.docs.is_empty() && !matches!(c, Cmd::Stop) {
        return;
    }
    let i = st.cur;
    let both_msg = || Act::Status("Wave Editor TWE: select both channels of the stereo file for this.".into());
    match c {
        Cmd::Undo => {
            st.play = None;
            let d = &mut st.docs[i];
            if d.undo.is_some() {
                d.undo();
            }
        }
        Cmd::Copy => {
            let d = &st.docs[i];
            if let Some(r) = d.range() {
                st.clip = Some(d.snd.copy(r, d.mask()));
            }
        }
        Cmd::Cut | Cmd::Clear | Cmd::Trim => {
            let d = &st.docs[i];
            let Some(r) = d.range() else { return };
            if !d.all_channels() {
                acts.push(both_msg());
                return;
            }
            if c == Cmd::Cut {
                st.clip = Some(d.snd.copy(r.clone(), BOTH));
            }
            let name = match c {
                Cmd::Cut => "Cut",
                Cmd::Clear => "Clear",
                _ => "Trim",
            };
            edit(st, o, acts, name, |d| {
                if c == Cmd::Trim {
                    d.snd.trim(r.clone());
                    d.pos = 0;
                    d.set_sel(0, r.len());
                } else {
                    d.snd.remove(r.clone());
                    d.pos = r.start;
                    d.sel = None;
                }
            });
        }
        Cmd::Paste | Cmd::Mix | Cmd::Insert => {
            let Some(clip) = st.clip.clone() else { return };
            let d = &st.docs[i];
            if c == Cmd::Insert && !d.all_channels() {
                acts.push(both_msg());
                return;
            }
            let clip = if clip.rate != d.rate() && clip.rate > 0 {
                acts.push(Act::Status(format!("Wave Editor TWE: the clipboard ({} Hz) is resampled to {} Hz.", clip.rate, d.rate())));
                let mut s = Sound { rate: clip.rate, bits: 16, aiff: false, ch: clip.ch.clone(), lp: None, loop_on: false };
                s.resample(d.rate(), 64, 80.0);
                Clip { rate: s.rate, ch: s.ch }
            } else {
                clip
            };
            let at = d.sel.map_or(d.pos, |s| s.0);
            let name = match c {
                Cmd::Paste => "Paste",
                Cmd::Mix => "Mix",
                _ => "Insert",
            };
            edit(st, o, acts, name, |d| {
                let m = d.mask();
                match c {
                    Cmd::Paste => d.snd.paste(at, &clip, m),
                    Cmd::Mix => d.snd.mix(at, &clip, m),
                    _ => {
                        if let Some(r) = d.range() {
                            d.snd.remove(r);
                        }
                        d.snd.insert(at, &clip);
                    }
                }
                d.set_sel(at, at + clip.frames());
            });
        }
        Cmd::SelectAll => {
            let d = &mut st.docs[i];
            if !d.sel_lock {
                let n = d.snd.frames();
                d.set_sel(0, n);
            }
        }
        Cmd::Reverse | Cmd::Invert | Cmd::FadeIn | Cmd::FadeOut | Cmd::Silence => {
            let Some(r) = st.docs[i].range() else { return };
            let name = match c {
                Cmd::Reverse => "Reverse",
                Cmd::Invert => "Invert",
                Cmd::FadeIn => "Fade In",
                Cmd::FadeOut => "Fade Out",
                _ => "Silence",
            };
            edit(st, o, acts, name, |d| {
                let m = d.mask();
                match c {
                    Cmd::Reverse => d.snd.reverse(r, m),
                    Cmd::Invert => d.snd.invert(r, m),
                    Cmd::FadeIn => d.snd.fade_in(r, m),
                    Cmd::FadeOut => d.snd.fade_out(r, m),
                    _ => d.snd.silence(r, m),
                }
            });
        }
        Cmd::ToNew => {
            let d = &st.docs[i];
            let Some(r) = d.range() else { return };
            let s = d.snd.selection_to_new(r, d.mask());
            let name = format!("{} (sel)", d.name.trim_end_matches(".wav").trim_end_matches(".WAV"));
            let mut nd = TweDoc::new(name, Src::New, s, true);
            nd.dirty = true;
            st.docs.push(nd);
            st.cur = st.docs.len() - 1;
        }
        Cmd::Save => {
            let d = &st.docs[i];
            if d.copy_mode || d.src == Src::New {
                acts.push(Act::Store(i));
            } else {
                acts.push(Act::Status("Wave Editor TWE: the original mode writes every edit at once (Options ▸ File Backup = edit a copy and Save).".into()));
            }
        }
        Cmd::Rewind => {
            let d = &mut st.docs[i];
            d.pos = 0;
            d.scroll = 0.0;
            if !d.sel_lock {
                d.sel = None;
            }
        }
        Cmd::Stop => {
            st.play = None;
            if let Some(r) = st.rec.take() {
                finish_rec(st, o, acts, r);
            }
        }
        Cmd::Play | Cmd::Region => {
            if st.rec.is_some() {
                return;
            }
            let d = &mut st.docs[i];
            let n = d.snd.frames();
            let (from, to, lp) = if c == Cmd::Region {
                let Some((a, b)) = d.sel.filter(|(a, b)| b > a) else { return };
                (a, b, None)
            } else {
                if !d.sel_lock && d.sel.is_some() {
                    d.sel = None;
                }
                let lp = d.snd.lp.filter(|&(_, e)| d.snd.loop_on && d.pos < e);
                (d.pos.min(n), n, lp)
            };
            // with the loop: up to its end, then the loop again (a minute's worth)
            let mut pcm = d.snd.pcm_range(from..lp.map_or(to, |l| l.1));
            if let Some((a, e)) = lp {
                let one = d.snd.pcm_range(a..e);
                while pcm.frames() < d.rate() as usize * 60 && !one.samples.is_empty() {
                    pcm.samples.extend_from_slice(&one.samples);
                }
            }
            if pcm.samples.is_empty() {
                return;
            }
            let total = pcm.frames();
            let vol = o.vol as f32 / 127.0;
            let cue = WaveCue { track: 0, start_ms: 0.0, len_ms: pcm.len_ms(), file: "twe".into(), vol };
            let out = crate::waveout::start(vec![crate::waveout::Sound { cue, pcm: Arc::new(pcm) }], 0.0, Arc::new(vec![AtomicBool::new(true)]));
            match out {
                Some(out) => st.play = Some(Play { _out: out, start: Instant::now(), doc: i, from, to, lp, rate: d.rate(), total }),
                None => acts.push(Act::Status("Wave Editor TWE: no audio output.".into())),
            }
        }
        Cmd::Record => {
            if st.rec.is_some() {
                return;
            }
            st.play = None;
            let d = &st.docs[i];
            match crate::wavein::start(d.snd.channels() == 2) {
                Ok(rec) => st.rec = Some(Rec { rec, doc: i, at: d.pos, start: Instant::now() }),
                Err(e) => acts.push(Act::Status(format!("Wave Editor TWE: {e}"))),
            }
        }
    }
}

/// Stop after Record: the take goes over the file from the play location.
fn finish_rec(st: &mut TweState, o: &TweOpts, acts: &mut Vec<Act>, r: Rec) {
    let pcm = r.rec.finish();
    if r.doc >= st.docs.len() || pcm.frames() == 0 {
        acts.push(Act::Status("Wave Editor TWE: nothing was recorded.".into()));
        return;
    }
    let d = &st.docs[r.doc];
    let mut take = Sound::from_pcm(&pcm, d.snd.bits);
    if take.rate != d.rate() {
        take.resample(d.rate(), 64, 80.0);
    }
    if take.channels() != d.snd.channels() {
        if d.snd.channels() == 2 {
            take.ch.push(take.ch[0].clone());
        } else {
            let mono: Vec<f32> = (0..take.frames()).map(|k| (take.ch[0][k] + take.ch[1][k]) / 2.0).collect();
            take.ch = vec![mono];
        }
    }
    let clip = Clip { rate: take.rate, ch: take.ch };
    let at = r.at;
    st.cur = r.doc;
    edit(st, o, acts, "Record", |d| {
        d.snd.paste(at, &clip, BOTH);
        d.set_sel(at, at + clip.frames());
    });
    acts.push(Act::Status(format!("Wave Editor TWE: {:.1} s recorded.", clip.frames() as f64 / st.docs[r.doc].rate() as f64)));
}

fn save_as(st: &mut TweState, acts: &mut Vec<Act>) {
    let d = &mut st.docs[st.cur];
    let ext = if d.snd.aiff { "aif" } else { "wav" };
    let stem = d.name.rsplit_once('.').map_or(d.name.as_str(), |s| s.0).to_string();
    if let Some((m, p)) = crate::platform::save_song_to(&format!("{stem}.{ext}"), ext, if d.snd.aiff { "AIFF File (*.aif)" } else { "Wave File (*.wav)" }, &d.snd.encode()) {
        if let Some(p) = p {
            d.name = wave::base_name(&p.to_string_lossy()).to_string();
            d.src = Src::Disk(p.to_string_lossy().into_owned());
            d.saved = d.snd.clone();
            d.dirty = false;
        }
        acts.push(Act::Status(m));
    }
}

fn revert(st: &mut TweState) {
    let d = &mut st.docs[st.cur];
    d.snd = d.saved.clone();
    d.undo = None;
    d.after();
    d.dirty = false;
}

/// Close a doc (a changed copy asks first unless `force`).
fn close_doc(st: &mut TweState, i: usize, force: bool) {
    if i >= st.docs.len() {
        return;
    }
    if !force && st.docs[i].copy_mode && st.docs[i].dirty {
        st.dlg = Some(Dlg::AskClose(i, false));
        return;
    }
    if st.play.as_ref().is_some_and(|p| p.doc == i) {
        st.play = None;
    }
    st.docs.remove(i);
    if let Some(p) = &mut st.play {
        if p.doc > i {
            p.doc -= 1;
        }
    }
    st.cur = st.cur.min(st.docs.len().saturating_sub(1));
}

fn close_all(st: &mut TweState) {
    while let Some(i) = st.docs.iter().position(|d| !(d.copy_mode && d.dirty)) {
        close_doc(st, i, true);
    }
    if let Some(i) = st.docs.iter().position(|d| d.copy_mode && d.dirty) {
        st.cur = i;
        st.dlg = Some(Dlg::AskClose(i, true));
    }
}

/// TWE's shortcut keys (Twe.pdf 11).
fn keys(ui: &mut egui::Ui, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    if st.dlg.is_some() || ui.ctx().wants_keyboard_input() {
        return;
    }
    use egui::Key as K;
    let ctx = ui.ctx().clone();
    if key(ui, K::N, true, false, false) {
        st.dlg = Some(Dlg::New { aiff: false, stereo: false, bits: 16, rate: 44100, init: Initial::Silence, amp: 1.0, freq: 440.0, ms: 1000 });
    }
    if key(ui, K::O, true, false, false) {
        crate::platform::pick_files(&st.pick, &ctx, "Sound File (*.wav;*.aif)", &["wav", "WAV", "aif", "AIF", "aiff", "AIFF"]);
    }
    if key(ui, K::S, true, false, false) {
        cmd(st, o, acts, Cmd::Save);
    }
    if key(ui, K::R, true, false, false) && st.docs[st.cur].copy_mode {
        revert(st);
    }
    for (k, c) in [(K::Z, Cmd::Undo), (K::X, Cmd::Cut), (K::C, Cmd::Copy), (K::V, Cmd::Paste), (K::I, Cmd::Insert), (K::Delete, Cmd::Clear), (K::A, Cmd::SelectAll), (K::T, Cmd::Trim), (K::M, Cmd::Mix)] {
        if key(ui, k, true, false, false) {
            cmd(st, o, acts, c);
        }
    }
    // egui turns Ctrl+C / X / V into clipboard events
    let clip_ev = ui.input_mut(|i| {
        let at = i.events.iter().position(|e| matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
        at.map(|p| i.events.remove(p))
    });
    match clip_ev {
        Some(egui::Event::Copy) => cmd(st, o, acts, Cmd::Copy),
        Some(egui::Event::Cut) => cmd(st, o, acts, Cmd::Cut),
        Some(egui::Event::Paste(_)) => cmd(st, o, acts, Cmd::Paste),
        _ => {}
    }
    let d = &mut st.docs[st.cur];
    let w = d.view_w;
    for (k, cmdk, alt, g) in [(K::ArrowLeft, true, true, Go::LoopTop), (K::ArrowRight, true, true, Go::LoopEnd), (K::ArrowLeft, true, false, Go::SelTop), (K::ArrowRight, true, false, Go::SelEnd), (K::ArrowLeft, false, false, Go::Top), (K::ArrowRight, false, false, Go::End)] {
        if key(ui, k, cmdk, alt, false) {
            go(d, g, w);
        }
    }
    for (k, z) in [(K::Y, Zoom::VIn), (K::J, Zoom::VOut), (K::H, Zoom::HIn), (K::G, Zoom::HOut), (K::F, Zoom::Sel), (K::L, Zoom::Loop)] {
        if key(ui, k, true, false, false) {
            zoom(d, z);
        }
    }
    if key(ui, K::Z, false, false, false) {
        zoom(d, Zoom::Prev);
    }
    if d.snd.channels() == 2 && d.sel.is_some() && !d.sel_lock {
        if key(ui, K::ArrowUp, false, false, false) {
            d.mask = 1;
        }
        if key(ui, K::ArrowDown, false, false, false) {
            d.mask = 2;
        }
        if key(ui, K::ArrowUp, false, false, true) || key(ui, K::ArrowDown, false, false, true) {
            d.mask = BOTH;
        }
    }
    let step = d.spp().max(1.0) as usize;
    let n = d.snd.frames();
    if let (Some((a, b)), false) = (d.sel, d.sel_lock) {
        if key(ui, K::ArrowLeft, false, false, true) {
            d.set_sel(a.saturating_sub(step), b);
        }
        if key(ui, K::ArrowRight, false, false, true) {
            d.set_sel((a + step).min(b.saturating_sub(1)), b);
        }
        if key(ui, K::ArrowRight, false, true, false) {
            d.set_sel(a, (b + step).min(n));
        }
        if key(ui, K::ArrowLeft, false, true, false) {
            d.set_sel(a, b.saturating_sub(step).max(a + 1));
        }
    }
    if let (Some((a, e)), false) = (d.snd.lp, d.loop_lock) {
        let mut lp = (a, e);
        if key(ui, K::OpenBracket, false, false, true) {
            lp.0 = a.saturating_sub(step);
        }
        if key(ui, K::CloseBracket, false, false, true) {
            lp.0 = (a + step).min(e - 1);
        }
        if key(ui, K::CloseBracket, true, false, false) {
            lp.1 = (e + step).min(n);
        }
        if key(ui, K::OpenBracket, true, false, false) {
            lp.1 = e.saturating_sub(step).max(lp.0 + 1);
        }
        if lp != (a, e) {
            d.snd.lp = Some(lp);
            d.dirty = true;
        }
    }
    if key(ui, K::T, false, false, false) {
        o.time_ruler = (o.time_ruler + 1) % 3;
    }
    if key(ui, K::L, false, false, false) {
        o.level_ruler = (o.level_ruler + 1) % 4;
    }
}

fn dialogs(ctx: &egui::Context, st: &mut TweState, o: &mut TweOpts, acts: &mut Vec<Act>) {
    let Some(mut dlg) = st.dlg.take() else { return };
    let mut ok = false;
    let mut cancel = false;
    let rate = st.docs.get(st.cur).map_or(44100, |d| d.rate());
    let sel_len = st.docs.get(st.cur).and_then(|d| d.range()).map_or(0, |r| r.len());
    let title = match &dlg {
        Dlg::New { .. } => "New",
        Dlg::Resample { .. } => "Resample",
        Dlg::Bits(_) => "Convert Bit Size",
        Dlg::DeleteCh(_) => "Delete Channel",
        Dlg::Format(_) => "Format Conversion",
        Dlg::Xfade { .. } => "Loop Crossfade",
        Dlg::Eq { .. } => "EQ",
        Dlg::TimeComp { .. } => "Time Compression/Expansion",
        Dlg::Pitch { .. } => "Pitch Shift",
        Dlg::Gain { .. } => "Gain",
        Dlg::Normalize { .. } => "Normalize",
        Dlg::Dc { .. } => "DC Offset",
        Dlg::About => "About TWE",
        Dlg::Keys => "Shortcuts",
        Dlg::AskClose(..) => "Wave Editor TWE",
    };
    let mut answer: Option<u8> = None;
    egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        match &mut dlg {
            Dlg::New { aiff, stereo, bits, rate, init, amp, freq, ms } => {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.group(|ui| {
                            ui.label("File type");
                            ui.radio_value(aiff, false, "WAVE");
                            ui.radio_value(aiff, true, "AIFF");
                        });
                        ui.group(|ui| {
                            ui.label("Channels");
                            ui.radio_value(stereo, false, "mono");
                            ui.radio_value(stereo, true, "stereo");
                        });
                    });
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Sample Size");
                            for b in [8u16, 16, 24, 32] {
                                ui.radio_value(bits, b, format!("{b}bit"));
                            }
                        });
                    });
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Sample Rate");
                            for r in [48000u32, 44100, 32000, 22050] {
                                ui.radio_value(rate, r, format!("{r}Hz"));
                            }
                            ui.horizontal(|ui| {
                                ui.label("Others");
                                ui.add(egui::DragValue::new(rate).range(4000..=96000).suffix(" Hz"));
                            });
                        });
                    });
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Initial Data");
                            for (v, l) in [(Initial::Silence, "Silence"), (Initial::Garbage, "Disk Garbage (noise)"), (Initial::Square, "Square"), (Initial::Sawtooth, "Sawtooth"), (Initial::Triangle, "Triangle"), (Initial::Sine, "Sine")] {
                                ui.radio_value(init, v, l);
                            }
                            ui.add_enabled_ui(!matches!(init, Initial::Silence), |ui| {
                                ui.label("Amplitude");
                                ui.horizontal(|ui| {
                                    for (v, l) in [(1.0f32, "Full"), (0.99, "Just Under Full"), (0.75, "3/4"), (0.5, "Half")] {
                                        ui.radio_value(amp, v, l);
                                    }
                                });
                                ui.add(egui::Slider::new(amp, 0.0..=1.0).text("Others"));
                                ui.horizontal(|ui| {
                                    ui.label("Frequency");
                                    ui.add(egui::DragValue::new(freq).range(1.0..=20000.0).suffix(" Hz"));
                                });
                            });
                        });
                    });
                });
                ui.group(|ui| {
                    ui.label("Length");
                    let mut f = (*ms as u64 * *rate as u64 / 1000) as usize;
                    if frame_cells(ui, &mut f, *rate as usize * 600, *rate, true) {
                        *ms = (f as u64 * 1000 / (*rate).max(1) as u64) as u32;
                    }
                    let size = (*ms as u64 * *rate as u64 / 1000) * (*bits as u64 / 8) * if *stereo { 2 } else { 1 };
                    ui.label(format!("Data size {size} bytes"));
                });
                if *init != Initial::Silence {
                    ui.colored_label(Color32::from_rgb(200, 120, 0), "Loud full-scale tones and very low frequencies can harm speakers and ears.");
                }
            }
            Dlg::Resample { order, rej, rate: r } => {
                ui.label("Sampling Rate Conversion");
                egui::Grid::new("twe_rs").num_columns(2).show(ui, |ui| {
                    ui.label("FIR Order");
                    ui.horizontal(|ui| {
                        if ui.small_button("−").clicked() && *order > 8 {
                            *order /= 2;
                        }
                        ui.label(order.to_string());
                        if ui.small_button("+").clicked() && *order < 1024 {
                            *order *= 2;
                        }
                    });
                    ui.end_row();
                    ui.label("Rejection(dB)");
                    ui.horizontal(|ui| {
                        if ui.small_button("−").clicked() && *rej > 30 {
                            *rej -= 10;
                        }
                        ui.label(rej.to_string());
                        if ui.small_button("+").clicked() && *rej < 150 {
                            *rej += 10;
                        }
                    });
                    ui.end_row();
                    ui.label("Sampling Rate");
                    ui.add(egui::DragValue::new(r).range(11025..=48000).suffix(" Hz"));
                    ui.end_row();
                });
                ui.small(format!("now {rate} Hz; a higher order and rejection: better, slower"));
            }
            Dlg::Bits(b) => {
                ui.label("Convert Bit Size");
                for v in [8u16, 16, 24] {
                    ui.radio_value(b, v, format!("{v} bit"));
                }
            }
            Dlg::DeleteCh(c) => {
                ui.radio_value(c, 0, "Delete Ch1");
                ui.radio_value(c, 1, "Delete Ch2");
            }
            Dlg::Format(to_aiff) => {
                ui.label("Format Conversion");
                ui.radio_value(to_aiff, true, "WAVE -> AIFF");
                ui.radio_value(to_aiff, false, "AIFF -> WAVE");
            }
            Dlg::Xfade { release, sus, rel, curve } => {
                ui.horizontal_top(|ui| {
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Crossfade type");
                            ui.radio_value(release, false, "Sustain");
                            ui.radio_value(release, true, "Sustain + Release");
                        });
                    });
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Curve");
                            ui.radio_value(curve, Curve::Linear, "Linear");
                            ui.radio_value(curve, Curve::PlusExp, "+Exp");
                            ui.radio_value(curve, Curve::MinusExp, "-Exp");
                        });
                    });
                });
                ui.add(egui::Slider::new(sus, 1.0..=100.0).text("Sustain %"));
                ui.add_enabled(*release, egui::Slider::new(rel, 1.0..=100.0).text("Release %"));
            }
            Dlg::Eq { bands, band } => {
                ui.label("Parametric Equalizer");
                // the curve: drag the chosen band (x = Freq, y = Gain)
                let (r, resp) = ui.allocate_exact_size(vec2(360.0, 160.0), Sense::click_and_drag());
                let p = ui.painter_at(r);
                p.rect_filled(r, 0.0, Color32::from_rgb(16, 24, 40));
                let fx = |f: f64| r.left() + ((f / 20.0).log10() / 3.0) as f32 * r.width();
                let gy = |g: f64| r.center().y - (g / 18.0) as f32 * r.height() / 2.0;
                for f in [100.0, 1000.0, 10000.0] {
                    p.line_segment([pos2(fx(f), r.top()), pos2(fx(f), r.bottom())], Stroke::new(1.0_f32, Color32::from_gray(60)));
                    p.text(pos2(fx(f) + 2.0, r.bottom() - 2.0), Align2::LEFT_BOTTOM, format!("{}", f as u32), FontId::proportional(9.0), Color32::GRAY);
                }
                for g in [-12.0, 0.0, 12.0] {
                    p.line_segment([pos2(r.left(), gy(g)), pos2(r.right(), gy(g))], Stroke::new(1.0_f32, Color32::from_gray(if g == 0.0 { 90 } else { 50 })));
                }
                let pts: Vec<egui::Pos2> = (0..=180).map(|k| 20.0 * 10f64.powf(k as f64 / 60.0)).map(|f| pos2(fx(f), gy(twe::eq_response(bands, rate, f).clamp(-18.0, 18.0)))).collect();
                p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, Color32::from_rgb(0, 220, 120))));
                for (k, b) in bands.iter().enumerate() {
                    p.circle_filled(pos2(fx(b.freq), gy(b.gain)), if k == *band { 5.0 } else { 3.0 }, Color32::from_rgb(255, 200, 0));
                }
                if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                    let b = &mut bands[*band];
                    b.freq = (20.0 * 10f64.powf(((pp.x - r.left()) / r.width()) as f64 * 3.0)).clamp(20.0, rate as f64 * 0.45).round();
                    b.gain = (((r.center().y - pp.y) / (r.height() / 2.0)) as f64 * 18.0).clamp(-18.0, 18.0);
                    b.gain = (b.gain * 10.0).round() / 10.0;
                }
                ui.horizontal(|ui| {
                    ui.add_space(70.0);
                    for (k, l) in ["Low", "Mid", "High"].iter().enumerate() {
                        ui.selectable_value(band, k, *l);
                    }
                });
                egui::Grid::new("twe_eq").num_columns(4).show(ui, |ui| {
                    ui.label("Gain (dB)");
                    for b in bands.iter_mut() {
                        ui.add(egui::DragValue::new(&mut b.gain).range(-18.0..=18.0).speed(0.1));
                    }
                    ui.end_row();
                    ui.label("Freq (Hz)");
                    for b in bands.iter_mut() {
                        ui.add(egui::DragValue::new(&mut b.freq).range(20.0..=20000.0).speed(5.0));
                    }
                    ui.end_row();
                    ui.label("Q");
                    for b in bands.iter_mut() {
                        ui.add(egui::DragValue::new(&mut b.q).range(0.0..=20.0).speed(0.05));
                    }
                    ui.end_row();
                });
                ui.small("Low / High with Q = 0: shelving filters (LSF / HSF)");
                if ui.button("Reset").clicked() {
                    *bands = EQ_INIT;
                }
            }
            Dlg::TimeComp { len } => {
                let mut pct = *len as f64 / sel_len.max(1) as f64 * 100.0;
                if ui.add(egui::Slider::new(&mut pct, 25.0..=400.0).suffix(" %")).changed() {
                    *len = (sel_len as f64 * pct / 100.0).round() as usize;
                }
                egui::Grid::new("twe_tc").num_columns(2).show(ui, |ui| {
                    ui.label("Original");
                    ui.label(format!("{sel_len} [samples]"));
                    ui.end_row();
                    ui.label("Modified");
                    ui.add(egui::DragValue::new(len).range(1..=sel_len * 4).suffix(" [samples]"));
                    ui.end_row();
                });
            }
            Dlg::Pitch { pct } => {
                ui.add(egui::Slider::new(pct, 50.0..=200.0).logarithmic(true));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(pct).range(50.0..=200.0).speed(0.1).max_decimals(2));
                    ui.label("Rate[%]");
                });
                ui.horizontal(|ui| {
                    let mut c = twe::cents(*pct / 100.0);
                    if ui.add(egui::DragValue::new(&mut c).range(-1200.0..=1200.0).speed(1.0).max_decimals(0)).changed() {
                        *pct = 100.0 * 2f64.powf(c / 1200.0);
                    }
                    ui.label("Cent");
                });
            }
            Dlg::Gain { pct } => {
                ui.add(egui::Slider::new(pct, 0.0..=400.0));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(pct).range(0.0..=400.0).speed(0.5));
                    ui.label("Rate[%]");
                });
                ui.horizontal(|ui| {
                    let mut db = 20.0 * (*pct / 100.0).max(1e-5).log10();
                    if ui.add(egui::DragValue::new(&mut db).range(-100.0..=12.0).speed(0.1).max_decimals(1)).changed() {
                        *pct = 100.0 * 10f32.powf(db / 20.0);
                    }
                    ui.label("dB");
                });
            }
            Dlg::Normalize { pct } => {
                ui.add(egui::Slider::new(pct, 1.0..=100.0));
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(pct).range(1.0..=100.0));
                    ui.label("Rate[%]");
                });
            }
            Dlg::Dc { auto, value } => {
                ui.radio_value(auto, true, "Auto Elimination");
                ui.horizontal(|ui| {
                    ui.radio_value(auto, false, "Specify Offset Value");
                    ui.add_enabled(!*auto, egui::DragValue::new(value));
                });
                ui.small("The whole file (all channels)");
            }
            Dlg::About => {
                ui.label("Wave Editor TWE");
                ui.small("XGWorks NextGen's wave editor after Yamaha's TWE Version 2.2.0 (1998-1999).");
            }
            Dlg::Keys => {
                ui.label("Shortcut keys (Twe.pdf 11; they cannot be changed here)");
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    egui::Grid::new("twe_keys").striped(true).show(ui, |ui| {
                        for (k, v) in [
                            ("Ctrl+N / O / S / R", "New / Open / Save / Revert"),
                            ("Ctrl+Z", "Undo (Redo)"),
                            ("Ctrl+X / C / V", "Cut / Copy / Paste"),
                            ("Ctrl+I / Ctrl+Del", "Insert / Clear"),
                            ("Ctrl+A / T / M", "Select All / Trim / Mix"),
                            ("Left / Right", "Go to Top / End"),
                            ("Ctrl+Left / Right", "Go to Selection Top / End"),
                            ("Alt+Ctrl+Left / Right", "Go to Loop Top / End"),
                            ("Ctrl+Y / J", "Vertical Full Zoom In / Out"),
                            ("Ctrl+H / G", "Horizontal Full Zoom In / Out"),
                            ("Ctrl+F / L", "Fit To Selection / Loop"),
                            ("Z", "Previous Zoom"),
                            ("Up / Down", "Selection: upper / lower channel"),
                            ("Shift+Up / Down", "Selection: both channels"),
                            ("Shift+Left / Right", "Selection start earlier / later"),
                            ("Alt+Right / Left", "Selection end later / earlier"),
                            ("Shift+[ / ]", "Loop start earlier / later"),
                            ("Ctrl+] / [", "Loop end later / earlier"),
                            ("T / L", "Time Ruler / Level Ruler units"),
                        ] {
                            ui.label(k);
                            ui.label(v);
                            ui.end_row();
                        }
                    });
                });
            }
            Dlg::AskClose(i, _) => {
                let name = st.docs.get(*i).map_or("", |d| d.name.as_str());
                ui.label(format!("Save the changes to {name}?"));
                ui.horizontal(|ui| {
                    if ui.button("Yes").clicked() {
                        answer = Some(0);
                    }
                    if ui.button("No").clicked() {
                        answer = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(2);
                    }
                });
                return;
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            let ok_label = match &dlg {
                Dlg::New { .. } => "New",
                Dlg::Eq { .. } => "EQ",
                _ => "OK",
            };
            if ui.button(ok_label).clicked() {
                ok = true;
            }
            if !matches!(dlg, Dlg::About | Dlg::Keys) && ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    if let Dlg::AskClose(i, all) = dlg {
        match answer {
            Some(0) => {
                acts.push(Act::Store(i));
                acts.push(Act::Close(i, all));
            }
            Some(1) => {
                close_doc(st, i, true);
                if all {
                    close_all(st);
                }
            }
            Some(_) => {}
            None => st.dlg = Some(Dlg::AskClose(i, all)),
        }
        return;
    }
    if cancel || st.docs.is_empty() && !matches!(dlg, Dlg::New { .. }) {
        return;
    }
    if !ok {
        st.dlg = Some(dlg);
        return;
    }
    let i = st.cur;
    match dlg {
        Dlg::New { aiff, stereo, bits, rate, init, amp, freq, ms } => {
            let frames = (ms as u64 * rate as u64 / 1000) as usize;
            let mut s = twe::generate(init, rate, bits, if stereo { 2 } else { 1 }, frames, amp, freq);
            s.aiff = aiff;
            let k = st.docs.iter().filter(|d| d.src == Src::New).count() + 1;
            let mut d = TweDoc::new(format!("Untitled{k}"), Src::New, s, true);
            d.dirty = true;
            st.docs.push(d);
            st.cur = st.docs.len() - 1;
        }
        Dlg::Resample { order, rej, rate: r } => edit(st, o, acts, "Resample", |d| d.snd.resample(r, order, rej as f64)),
        Dlg::Bits(b) => edit(st, o, acts, "Convert Bit Size", |d| d.snd.convert_bits(b)),
        Dlg::DeleteCh(c) => edit(st, o, acts, "Delete Channel", |d| {
            d.snd.delete_channel(c);
            d.mask = 1;
        }),
        Dlg::Format(to_aiff) => {
            if st.docs[i].snd.aiff != to_aiff {
                edit(st, o, acts, "Format Conversion", |d| d.snd.aiff = to_aiff);
            }
        }
        Dlg::Xfade { release, sus, rel, curve } => edit(st, o, acts, "Loop Crossfade", |d| {
            d.snd.loop_crossfade(sus, release.then_some(rel), curve);
        }),
        Dlg::Eq { bands, .. } => {
            if let Some(r) = st.docs[i].range() {
                edit(st, o, acts, "EQ", |d| {
                    let m = d.mask();
                    d.snd.equalize(r, m, &bands);
                });
            }
        }
        Dlg::TimeComp { len } => {
            if let Some(r) = st.docs[i].range() {
                let a = r.start;
                edit(st, o, acts, "Time Comp/Exp", |d| {
                    d.snd.time_comp(r, len);
                    d.set_sel(a, a + len);
                });
            }
        }
        Dlg::Pitch { pct } => {
            if let Some(r) = st.docs[i].range() {
                edit(st, o, acts, "Pitch Shift", |d| {
                    let m = d.mask();
                    d.snd.pitch_shift(r, m, pct / 100.0);
                });
            }
        }
        Dlg::Gain { pct } => {
            if let Some(r) = st.docs[i].range() {
                edit(st, o, acts, "Gain", |d| {
                    let m = d.mask();
                    d.snd.gain(r, m, pct / 100.0);
                });
            }
        }
        Dlg::Normalize { pct } => {
            if let Some(r) = st.docs[i].range() {
                edit(st, o, acts, "Normalize", |d| {
                    let m = d.mask();
                    d.snd.normalize(r, m, pct);
                });
            }
        }
        Dlg::Dc { auto, value } => edit(st, o, acts, "DC Offset", |d| d.snd.dc_offset(if auto { None } else { Some(value) })),
        Dlg::About | Dlg::Keys | Dlg::AskClose(..) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_boxes() {
        assert_eq!(hms(129408, 44100), "00 00 02 934");
        assert_eq!(hms_dot(50880, 22050), "00:00:02.307");
        assert_eq!(parse_time("00 00 02 934", 44100).unwrap().round(), 129389.0);
        assert_eq!(parse_time("1.5", 1000), Some(1005.0));
        assert_eq!(parse_time("2", 1000), Some(2000.0));
    }

    #[test]
    fn toolbar_bitmaps_from_twe_exe() {
        let Some(exe) = crate::platform::read(&crate::platform::xg4("TWE.EXE")) else { return };
        let m = crate::peres::load_bitmaps_by_key(&exe, |k| ["128", "137", "151", "SELLOCKU", "LOOPPOSU", "LOOPLENU"].contains(&k));
        assert_eq!(m.len(), 6);
        assert_eq!((m["128"].w, m["137"].w, m["151"].w), (112, 80, 64));
    }
}
