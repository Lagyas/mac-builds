//! XGworks editor/player (egui) on `xgworks-core`. The same code runs natively
//! (eframe + midir, separate OS windows) and in the browser (eframe web +
//! Web MIDI, sub-windows inside the page); `platform` / `midiio` hide the
//! differences.

mod app;
mod waveout;
mod wavein;
mod swmixwin;
mod gtrwin;
mod clip;
mod cursors;
mod helpwin;
mod history;
mod icons;
mod jobwin;
mod listwin;
mod winarr;
mod lyricwin;
mod chordwin;
mod markerwin;
mod midiio;
mod mixwin;
mod peres;
mod pianoroll;
mod pluginwin;
mod staff;
mod staff_svg;
pub mod platform;
mod player;
#[cfg(all(feature = "sc88", not(target_arch = "wasm32")))]
mod sc88;
mod xged;
mod xfwin;
pub mod version;

#[cfg(not(target_arch = "wasm32"))]
pub use app::native_main;
#[cfg(target_arch = "wasm32")]
pub use app::web_start;
