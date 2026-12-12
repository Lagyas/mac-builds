//! File menu like the original (Menu.hlp "File"): New (Ctrl+N), Open
//! (Ctrl+O), Close, Save (Ctrl+S, overwrites the file it came from), Save
//! As (.XWS / .MID) — and the question "save the changes?" before a song is
//! replaced or the app quits.

use super::App;
use eframe::egui;
use xgworks_core::{write_mid, write_xws, EditTrack, Event};

use crate::platform;

/// What to do once the user answered the "save changes?" question.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After {
    New,
    Open,
    /// File ▸ Recent Files entry (index into `App::recent`).
    OpenRecent(usize),
    Close,
    Quit,
}

/// Entries of File ▸ Recent Files (XGworks: `LoadStdProfileSettings(10)`,
/// registry key "Recent File List" File1..File10).
pub const MAX_RECENT: usize = 10;

/// A path shortened for the menu like MFC's `AfxAbbreviateFileName` with
/// XGworks' 30 characters: the root, "...", then as many of the last parts
/// as fit — at least the file name ("F:\...\Songs\A Dream.XWS").
pub fn abbreviate(path: &str, max: usize) -> String {
    let len = |s: &str| s.chars().count();
    if len(path) <= max {
        return path.to_string();
    }
    let sep = if path.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = path.split(sep).collect();
    let name = parts.last().copied().unwrap_or(path);
    // the root: "F:" / "" (unix "/") / "\\server"
    let root = parts.first().copied().unwrap_or("");
    let mut tail: Vec<&str> = vec![name];
    for p in parts[1..parts.len().saturating_sub(1)].iter().rev() {
        let mut t = tail.clone();
        t.insert(0, p);
        let s = format!("{root}{sep}...{sep}{}", t.join(&sep.to_string()));
        if len(&s) > max {
            break;
        }
        tail = t;
    }
    let s = format!("{root}{sep}...{sep}{}", tail.join(&sep.to_string()));
    if len(&s) <= max {
        s
    } else {
        name.to_string()
    }
}

/// Same file? (case-insensitive on Windows, like the file system).
fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

fn hash(b: &[u8]) -> u64 {
    // FNV-1a
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3))
}

/// An empty song like XGworks' new one: the master track (tempo 120, 4/4)
/// and 16 tracks on channels 1–16.
pub fn new_song() -> Vec<EditTrack> {
    let master = EditTrack {
        conductor: true,
        others: vec![
            Event::Meta { t: 0, mtype: 0x51, data: vec![0x07, 0xA1, 0x20] },
            Event::Meta { t: 0, mtype: 0x58, data: vec![4, 2, 24, 8] },
        ],
        ..Default::default()
    };
    std::iter::once(master).chain((0..16u8).map(|ch| EditTrack { channel: ch, ..Default::default() })).collect()
}

impl App {
    fn song_hash(&self) -> u64 {
        hash(&write_xws(&self.edit, self.ppqn))
    }

    /// Remember the current song as saved (after load / save / new).
    pub(super) fn mark_saved(&mut self) {
        self.saved_hash = self.song_hash();
    }

    pub(super) fn has_changes(&self) -> bool {
        !self.edit.is_empty() && self.song_hash() != self.saved_hash
    }

    /// Run `after`, asking first when the song has unsaved changes.
    pub(super) fn file_command(&mut self, after: After, ctx: &egui::Context) {
        if self.has_changes() {
            self.ask_save = Some(after);
        } else {
            self.do_after(after, ctx);
        }
    }

    fn do_after(&mut self, after: After, ctx: &egui::Context) {
        match after {
            After::New => {
                self.load_model(new_song(), 480, "Untitled.XWS");
                self.file_path = None;
                self.status = "New song.".into();
            }
            After::Open => platform::open_song(&self.picked, ctx),
            After::OpenRecent(i) => self.open_recent(i),
            After::Close => {
                self.stop();
                self.load_model(Vec::new(), 480, "");
                self.file_path = None;
                self.status = "Song closed.".into();
            }
            After::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Put `path` first in Recent Files (moved up when listed already).
    pub(super) fn add_recent(&mut self, path: &str) {
        self.recent.retain(|p| !same_path(p, path));
        self.recent.insert(0, path.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// Open Recent Files entry `i`; a file that cannot be read any more is
    /// taken off the list (as MFC does).
    fn open_recent(&mut self, i: usize) {
        let Some(path) = self.recent.get(i).cloned() else { return };
        #[cfg(not(target_arch = "wasm32"))]
        match std::fs::read(&path) {
            Ok(bytes) => {
                *self.picked.borrow_mut() = Some((path, bytes));
                return;
            }
            Err(e) => self.status = format!("Cannot open {path}: {e} — removed from Recent Files."),
        }
        #[cfg(target_arch = "wasm32")]
        let _ = path; // the browser has no paths: the list stays empty there
        self.recent.remove(i);
    }

    /// Save to the file the song came from (same format), else Save As.
    pub(super) fn save_current(&mut self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = self.file_path.clone() {
            let mid = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid"));
            let bytes = if mid { write_mid(&self.edit, self.ppqn) } else { write_xws(&self.edit, self.ppqn) };
            return match std::fs::write(&p, &bytes) {
                Ok(_) => {
                    self.mark_saved();
                    self.status = format!("Saved {}.", p.display());
                    true
                }
                Err(e) => {
                    self.status = format!("Save failed: {e}");
                    false
                }
            };
        }
        self.save_as(false)
    }

    /// Save As .XWS / .MID; returns true when written.
    pub(super) fn save_as(&mut self, as_mid: bool) -> bool {
        let (ext, filter) = if as_mid { ("mid", "MIDI") } else { ("xws", "XGworks") };
        let stem = std::path::Path::new(&self.file_name).file_stem().and_then(|s| s.to_str()).unwrap_or("song").to_string();
        let bytes = if as_mid { write_mid(&self.edit, self.ppqn) } else { write_xws(&self.edit, self.ppqn) };
        match platform::save_song_to(&format!("{stem}.{ext}"), ext, filter, &bytes) {
            Some((msg, path)) => {
                self.status = msg;
                if path.is_some() || cfg!(target_arch = "wasm32") {
                    self.mark_saved();
                    if let Some(p) = path {
                        self.file_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("song").to_string();
                        self.add_recent(&p.to_string_lossy());
                        self.file_path = Some(p);
                    }
                }
                true
            }
            None => false,
        }
    }

    /// Ctrl/Cmd + N / O / S, and the window's close button.
    pub(super) fn file_keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.has_changes() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask_save = Some(After::Quit);
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let cmd = |k: egui::Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
        if cmd(egui::Key::N) {
            self.file_command(After::New, ctx);
        }
        if cmd(egui::Key::O) {
            self.file_command(After::Open, ctx);
        }
        if cmd(egui::Key::S) && !self.edit.is_empty() {
            self.save_current();
        }
    }

    /// The File menu.
    pub(super) fn file_menu(&mut self, ui: &mut egui::Ui) {
        let has = !self.edit.is_empty();
        ui.menu_button("File", |ui| {
            let ctx = ui.ctx().clone();
            if ui.button("New                 Ctrl+N").clicked() {
                ui.close_menu();
                self.file_command(After::New, &ctx);
            }
            if ui.button("Open…               Ctrl+O").clicked() {
                ui.close_menu();
                self.file_command(After::Open, &ctx);
            }
            if ui.add_enabled(has, egui::Button::new("Close")).clicked() {
                ui.close_menu();
                self.file_command(After::Close, &ctx);
            }
            ui.separator();
            if ui.add_enabled(has, egui::Button::new("Save                Ctrl+S")).clicked() {
                ui.close_menu();
                self.save_current();
            }
            if ui.add_enabled(has, egui::Button::new("Save As .XWS…")).clicked() {
                ui.close_menu();
                self.save_as(false);
            }
            if ui.add_enabled(has, egui::Button::new("Save As .MID…")).clicked() {
                ui.close_menu();
                self.save_as(true);
            }
            ui.separator();
            // the original lists the files here, "Recent Files" greyed when none
            if self.recent.is_empty() {
                ui.add_enabled(false, egui::Button::new("Recent Files"));
            }
            let mut pick = None;
            for (k, p) in self.recent.iter().enumerate() {
                let label = format!("{}  {}", k + 1, abbreviate(p, 30));
                if ui.button(label).on_hover_text(p).clicked() {
                    pick = Some(k);
                }
            }
            if let Some(k) = pick {
                ui.close_menu();
                self.file_command(After::OpenRecent(k), &ctx);
            }
            ui.separator();
            if ui.button("Exit").clicked() {
                ui.close_menu();
                self.file_command(After::Quit, &ctx);
            }
        });
    }

    /// "Save changes to <song>?" — Yes / No / Cancel.
    pub(super) fn save_question(&mut self, ctx: &egui::Context) {
        let Some(after) = self.ask_save else { return };
        let mut answer = None;
        egui::Window::new("XGWorks NextGen").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("Save the changes to {}?", if self.file_name.is_empty() { "the song" } else { &self.file_name }));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("  Yes  ").clicked() {
                    answer = Some(1);
                }
                if ui.button("  No  ").clicked() {
                    answer = Some(2);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(0);
                }
            });
        });
        match answer {
            Some(1) => {
                self.ask_save = None;
                if self.save_current() {
                    self.do_after(after, ctx);
                }
            }
            Some(2) => {
                self.ask_save = None;
                self.do_after(after, ctx);
            }
            Some(_) => self.ask_save = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn new_song_round_trips() {
        let t = super::new_song();
        assert_eq!(t.iter().filter(|x| !x.conductor).count(), 16);
        let bytes = xgworks_core::write_xws(&t, 480);
        let (back, ppqn) = xgworks_core::edit_model(&bytes);
        assert_eq!(ppqn, 480);
        // after a save and a load: still the master track and 16 tracks on channels 1-16
        assert!(back[0].conductor && back[0].others.len() == 2);
        let chans: Vec<u8> = back.iter().filter(|x| !x.conductor).map(|x| x.channel).collect();
        assert_eq!(chans, (0..16).collect::<Vec<u8>>());
    }

    #[test]
    fn abbreviate_like_mfc() {
        use super::abbreviate;
        assert_eq!(abbreviate(r"F:\rea\A.XWS", 30), r"F:\rea\A.XWS");
        assert_eq!(abbreviate(r"F:\muze se L\XGworks_Vista\SONGS\A Dream.XWS", 30), r"F:\...\SONGS\A Dream.XWS");
        assert_eq!(abbreviate(r"C:\Users\x\Desktop\A very long song name of thirty.MID", 30), "A very long song name of thirty.MID");
        assert_eq!(abbreviate("/home/user/music/songs/xg/Song.XWS", 30), "/.../music/songs/xg/Song.XWS");
        assert!(abbreviate(r"F:\a\b\c\d\e\f\g\h\i\j\k\l\m\n\o\Song.XWS", 30).chars().count() <= 30);
    }

    #[test]
    fn recent_files_order_limit_and_settings() {
        let mut app = super::App::new();
        app.recent.clear();
        for k in 0..12 {
            app.add_recent(&format!(r"F:\songs\s{k}.XWS"));
        }
        app.add_recent(r"F:\SONGS\S5.XWS"); // the same file again: moved up, not doubled
        assert_eq!(app.recent.len(), super::MAX_RECENT);
        assert_eq!(app.recent[0], r"F:\SONGS\S5.XWS");
        assert_eq!(app.recent[1], r"F:\songs\s11.XWS");
        assert_eq!(app.recent.iter().filter(|p| p.to_lowercase().ends_with("s5.xws")).count(), 1);
        let text = app.settings_text();
        assert!(text.contains("[Recent File List]\r\nFile1=F:\\SONGS\\S5.XWS\r\n"));
        let want = app.recent.clone();
        app.recent.clear();
        app.parse_settings(&text);
        assert_eq!(app.recent, want);
        // a file that is gone is taken off the list
        app.recent.insert(0, r"F:\no\such\file.XWS".into());
        app.open_recent(0);
        assert_eq!(app.recent, want);
        assert!(app.status.contains("removed from Recent Files"));
    }

    /// Steps of the Track View (whole song) and of an editor window (one
    /// track's notes) are one history, undone in the order they were made.
    #[test]
    fn one_history_for_all_windows() {
        let mut app = super::App::new();
        let mid = std::fs::read("../xgworks-core/tests/fixtures/dream.mid").unwrap();
        app.load(&mid, "dream.mid");
        let (n_tracks, n_notes) = (app.edit.len(), app.edit[1].notes.len());
        app.tv_snapshot("Move track");
        app.edit.pop();
        app.hist.push(crate::history::Step::tracks("Delete event", &app.edit, [1]));
        app.edit[1].notes.clear();
        assert_eq!(app.hist.lines().0, vec!["Move track", "Delete event"]);
        app.tv_undo_redo(true);
        assert_eq!(app.edit[1].notes.len(), n_notes);
        assert_eq!(app.edit.len(), n_tracks - 1);
        app.tv_undo_redo(true);
        assert_eq!(app.edit.len(), n_tracks);
        assert_eq!(app.hist.lines().1, vec!["Move track", "Delete event"]);
        // History: OK on the last undone step redoes both
        let n = app.hist.go_to(false, 1, &mut app.edit);
        assert_eq!(n, 2);
        assert_eq!((app.edit.len(), app.edit[1].notes.len()), (n_tracks - 1, 0));
    }

    /// Edit ▸ Initialize Master Track: markers etc. go, the start's tempo /
    /// time signature and every note stay; one undo step brings all back.
    #[test]
    fn initialize_master_track() {
        use xgworks_core::Event;
        let mut app = super::App::new();
        let xws = std::fs::read("../xgworks-core/tests/fixtures/dream.xws").unwrap();
        app.load(&xws, "dream.xws");
        let m = app.master_track().unwrap();
        let marker = |a: &super::App| a.edit[m].others.iter().filter(|e| matches!(e, Event::Meta { mtype: 0x06, .. })).count();
        assert!(marker(&app) > 0);
        let before = app.edit.clone();
        let notes: usize = app.edit.iter().map(|t| t.notes.len()).sum();
        app.initialize_master();
        assert_eq!(marker(&app), 0);
        assert!(app.edit[m].others.iter().any(|e| matches!(e, Event::Meta { t: 0, mtype: 0x51, .. })));
        assert_eq!(app.edit.iter().map(|t| t.notes.len()).sum::<usize>(), notes);
        assert_eq!(app.hist.undo_name(), Some("Initialize Master Track"));
        app.tv_undo_redo(true);
        assert_eq!(app.edit[m].others, before[m].others);
    }

    /// Setup > Block Color Setup: one colour per channel, saved like XGworks'
    /// registry key "Block Color"; the drawn fallback colours are the
    /// original block bitmaps' own.
    #[test]
    fn block_colors() {
        let mut app = super::App::new();
        app.block_colors = [0, 1, 2, 3, 4, 5, 6, 7, 7, 6, 5, 4, 3, 2, 1, 0];
        app.style_colors = [3, 1, 4, 1, 5, 2];
        let text = app.settings_text();
        assert!(text.lines().any(|l| l == "BlockColor9=6"));
        let want = app.block_colors;
        app.block_colors = [0; 16];
        app.style_colors = [0; 6];
        app.parse_settings(&text);
        assert_eq!(app.block_colors, want);
        // the style blocks' own key, not mixed up with the channels'
        assert_eq!(app.style_colors, [3, 1, 4, 1, 5, 2]);
        assert_eq!((crate::app::style_group("Main B"), crate::app::style_group("Fill In AB"), crate::app::style_group("Ending A"), crate::app::style_group("x")), (1, 2, 3, 5));
        let Some(exe) = crate::platform::read(&crate::platform::xg4_exe()) else { return };
        let bmps = crate::peres::load_bitmaps(&exe, |i| (2111..=2118).contains(&i));
        for k in 0..8u32 {
            let b = &bmps[&(2111 + k)];
            let o = (5 * b.w + 40) * 4;
            let c = crate::icons::BLOCK_COLORS[k as usize];
            assert_eq!((b.rgba[o], b.rgba[o + 1], b.rgba[o + 2]), (c.r(), c.g(), c.b()), "colour {k}");
        }
        // style blocks: 70 × 22 per colour, the part marks 12 × 12
        let st = crate::peres::load_bitmaps(&exe, |i| (2160..=2173).contains(&i));
        for id in crate::icons::STYLE_BMPS.into_iter().chain([2171]) {
            assert_eq!((st[&id].w, st[&id].h), (70, 22), "style bitmap {id}");
        }
        for id in [2172, 2173] {
            assert_eq!((st[&id].w, st[&id].h), (12, 12), "mark {id}");
        }
    }
}
