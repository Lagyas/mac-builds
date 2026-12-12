# xgworks-native

**Milestones M3 + M4** — a native desktop **editor/player** for XGworks `.XWS` /
`.MID`, built on the same `xgworks-core` as the web build. UI via **egui/eframe**;
MIDI output via **midir** (CoreMIDI on macOS, WinMM on Windows, ALSA on Linux).
A dedicated player thread schedules each message against a monotonic clock.

Features:

- Open `.XWS` or `.MID`; pick a MIDI output; Play / Stop; track list with
  per-track mute/solo; a piano roll with a moving playhead.
- **Editing (M4):** select a track, then on the roll **drag on empty space to add
  a note**, **drag a note to move it**, **right-click a note to delete** it. New
  notes use the velocity in the status bar; positions snap to a 1/16 grid.
- **Save** the edited song back to `.XWS` or `.MID` (buttons in the toolbar).

Edits go through `xgworks-core`'s editable model (`edit_model` → `EditTrack`/
`EditNote` → `write_xws` / `write_mid`), which is covered by round-trip tests.

## Sound Canvas module (88emu) — optional

With the cargo feature `sc88` the emulated **Roland Sound Canvas** of The Usual
Suspects' **88emu** (GPLv3, github.com/dsp56300/gearmulator) is built in: the
original firmware on emulated chips (SC-55, SC-55mkII, SC-88, SC-88VL,
SC-88Pro, SC-8820, SC-8850, MT-32 …). Every device whose ROM images are found
is one more MIDI output, "88emu SC-88Pro"; the sound goes to the default audio
output. The ROMs are not included: choose their folder in **Preferences →
Sound Canvas module** (88emuPlayer's folder, `Documents/The Usual
Suspects/88emuPlayer`, and `roms` next to the app are searched too).

```
powershell -ExecutionPolicy Bypass -File build_sc88.ps1   # Windows (VS Build Tools, CMake, Ninja)
sh build_sc88.sh                                          # macOS / Linux
```

The scripts fetch gearmulator into `../_sc88`, build its `88lib` with CMake and
link it (`EMU88_LIB_DIR`). **A program built with `sc88` is GPLv3.** Without
the feature nothing changes.

## Run

```sh
cargo run --release          # from this folder
# or launch the built binary:
#   Windows:  target\release\xgworks-native.exe
#   macOS:    target/release/xgworks-native
```

On Windows the built-in **Microsoft GS Wavetable Synth** works with no hardware.
On macOS, enable the **IAC Driver** (Audio MIDI Setup) and route it to a soft
synth, or connect a hardware/USB MIDI device.

## macOS / Apple Silicon

No code changes — the crate is pure-portable over `xgworks-core` + egui + midir:

```sh
cargo build --release                       # on an arm64 Mac -> native arm64
cargo build --release --target aarch64-apple-darwin   # explicit, if cross-set up
```

egui gives the same UI on every platform; midir binds CoreMIDI automatically.

## Notes

- Mute/solo is applied when Play is pressed (messages for silent tracks are not
  scheduled). Toggling mid-playback updates the roll dimming but not the already
  scheduled stream — press Stop then Play to re-apply.
- Timing: the player thread sleeps until each event's time (≤8 ms granularity so
  Stop stays responsive). For tighter timing later, switch to a small lookahead
  ring buffer.

## Next (M4)

Editing: note add/move/delete on the roll, write back via `xgworks-core`'s
`import`/placement writer; then reimplement XGworks' plugin editors (mixer, XG
editor) as modules.
