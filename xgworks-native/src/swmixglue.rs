//! The SW1000XG Mixer in the program: its window, the messages to the
//! mixer's port, Insert / Record into the song, Open / Save .SWM, Play Monitor.

use super::{fixed_window, App};
use crate::platform;
use crate::player::{open_device, send_dev};
use crate::swmixwin::{SwAction, CLIENT};
use eframe::egui;
use xgworks_core::swmix::SwMix;
use xgworks_core::Event;

impl App {
    pub(super) fn sw_window(&mut self, ctx: &egui::Context) {
        // an .SWM picked with Open: load it and send it
        let picked = self.sw_pick.borrow_mut().take();
        if let Some(b) = picked.and_then(|f| f.first().and_then(|f| f.read())) {
            self.sw.mix = SwMix::read_swm(&b.iter().map(|&c| c as char).collect::<String>());
            let m = self.sw.mix.all_msgs(self.sw.dev, false);
            self.sw_send(m);
            self.status = "SW1000XG Mixer file loaded and sent.".into();
        }
        if !self.show_sw {
            return;
        }
        // Play Monitor: the controls follow the song's mixer events
        if self.playing && self.sw.play_monitor && !self.sw.dragging() {
            if let Some(t) = self.play_tick() {
                let master = self.sw.mix.master;
                self.sw.mix = SwMix::at_tick(&self.edit, t as u32);
                self.sw.mix.master = master;
            }
            ctx.request_repaint();
        }
        // the song's ports, each with its device
        let n = self.port_map.len().max(1);
        let ports: Vec<String> = (0..n).map(|p| format!("{}: {}", p + 1, self.out_names.get(self.port_device(p as u8)).cloned().unwrap_or_default())).collect();
        let mut acts = Vec::new();
        let sw = &mut self.sw;
        self.show_sw = fixed_window(ctx, "swmixer", "SW1000XG Mixer", CLIENT, |ui| acts = sw.ui(ui, &ports, true));
        for a in acts {
            match a {
                SwAction::Send(m) => self.sw_send(m),
                SwAction::Insert { track, pos, interval, msgs } => self.sw_insert(track, pos, interval, msgs),
                SwAction::Record(on) => {
                    if on && !self.playing {
                        self.play();
                    }
                    self.status = if on { "SW1000XG Mixer: recording the controls into the song.".into() } else { "SW1000XG Mixer: recording stopped.".into() };
                }
                SwAction::Open => platform::pick_files(&self.sw_pick, ctx, "SW1000XG Mixer File (*.SWM)", &["swm", "SWM"]),
                SwAction::Save(text) => {
                    if let Some(name) = platform::save_song("Mixer.SWM", "SWM", "SW1000XG Mixer File (*.SWM)", text.as_bytes()) {
                        self.status = format!("Saved {name}.");
                    }
                }
            }
        }
    }

    /// To the mixer's port; while Record is on and the song plays, also into the song.
    fn sw_send(&mut self, msgs: Vec<Vec<u8>>) {
        if msgs.is_empty() {
            return;
        }
        let dev = self.port_device(self.sw.port);
        if open_device(&self.midi, dev) {
            for m in &msgs {
                send_dev(&self.midi, dev, m);
            }
        }
        if self.sw.recording && self.playing {
            if let Some(t) = self.play_tick() {
                if let Some(ti) = self.sw_track_index(self.sw.track) {
                    for m in msgs {
                        self.edit[ti].others.push(Event::Sysex { t: t as u32, status: 0xF0, data: m[1..].to_vec() });
                    }
                    self.song_edited();
                }
            }
        }
    }

    /// Track number (1-based, as the Track View counts) → index; a missing
    /// track is made (empty) up to it.
    fn sw_track_index(&mut self, n: usize) -> Option<usize> {
        let vis = self.visible_tracks();
        if let Some(&ti) = vis.get(n.saturating_sub(1)) {
            return Some(ti);
        }
        if n == 0 || n > 100 {
            return None;
        }
        let mut made = None;
        for k in vis.len()..n {
            self.edit.push(xgworks_core::EditTrack { channel: (k % 16) as u8, ..Default::default() });
            made = Some(self.edit.len() - 1);
        }
        made
    }

    fn sw_insert(&mut self, track: usize, pos: [u32; 3], interval: u32, msgs: Vec<Vec<u8>>) {
        self.tv_snapshot("Insert SW1000XG Mixer Parameters");
        let Some(ti) = self.sw_track_index(track) else {
            self.status = format!("Track {track} cannot take the events.");
            return;
        };
        let tick = self.time_map().from_mbc(pos[0], pos[1], pos[2]);
        let n = msgs.len();
        for (k, m) in msgs.into_iter().enumerate() {
            self.edit[ti].others.push(Event::Sysex { t: tick + k as u32 * interval, status: 0xF0, data: m[1..].to_vec() });
        }
        self.edit[ti].others.sort_by_key(|e| e.t());
        self.song_edited();
        self.status = format!("{n} SW1000XG Mixer event(s) inserted into track {track} at {:04}:{}:{:03}.", pos[0], pos[1], pos[2]);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn setup_saved_with_the_settings() {
        let mut app = super::App::new();
        (app.sw.port, app.sw.dev, app.sw.track, app.sw.play_monitor) = (2, 3, 20, false);
        let text = app.settings_text();
        let mut b = super::App::new();
        b.parse_settings(&text);
        assert_eq!((b.sw.port, b.sw.dev, b.sw.track, b.sw.play_monitor), (2, 3, 20, false));
    }

    /// The panel and controls come from the user's SwMixer.dll (when present).
    #[test]
    fn swmixer_bitmaps() {
        let Some(dll) = crate::platform::read(&crate::platform::xg4("SwMixer.dll")) else { return };
        let b = crate::peres::load_bitmaps(&dll, |id| (23001..=23235).contains(&id));
        let size = |id: u32| (b[&id].w, b[&id].h);
        assert_eq!(size(23005), (556, 357));
        assert_eq!((size(23009), size(23017), size(23019), size(23006)), ((32, 29), (32, 32), (16, 17), (18, 14)));
        assert_eq!(size(23001), (112, 14));
    }
}
