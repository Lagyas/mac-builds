# Getting started

## About XGWorks NextGen
XGWorks NextGen is a MIDI sequencer for XG / GM / GS sound modules, made after Yamaha XGworks 4.0. It opens and saves XGworks songs (.XWS) and Standard MIDI Files (.MID), plays them on your MIDI outputs and edits them in the original's windows: Track View, Piano Roll, Staff, Drum, Event List, Master Track, Mixer and XG Editor, plus a few of its own (XGM Editor, Lyrics, Chords, Vocal Harmony).

The same program runs on Windows, macOS, Linux and in a web browser. The title bar and Help ▸ About show the version, the commit and the build date; please include them in every bug report (Help ▸ Copy version info).

XGWorks NextGen contains no Yamaha data. The XGworks data it uses - bitmaps, voice lists, XG Editor tables, the notation font - are read at run time from your own XGworks installation (the XG4 folder).

## Folders and XGworks data
The program's folder holds:
- **XG4/** - the files of your XGworks 4.0 installation (XGworks.exe, XGEditor.dll, the .ini voice lists, XGEditor tables, XGmusic.ttf). Found automatically.
- **Songs/** - Open and Save start here.
- **Settings/** - the settings (settings.ini), so the program is portable.
- **Fonts/** - optional fonts for the Event List (e.g. msgothic.ttc).

Without XG4 the program still opens, plays and edits songs; windows that need XGworks' data (the original's bitmaps, voice and parameter names, the XG Editor panel) show plain drawings or lists instead. Setup ▸ Preferences shows the folders; Choose… picks another XGworks data folder, Default goes back to the XG4 folder next to the program.

On macOS the XGworks data is also looked for in ~/XG4, ~/Documents/XG4 and the folder named by the XGWORKS_DIR variable.

## Opening and saving songs
File ▸ Open (Ctrl+O) opens an .XWS or .MID. File ▸ Save (Ctrl+S) writes back to the file the song came from, in its format; Save As .XWS / Save As .MID choose a new file. New (Ctrl+N) starts an empty song with 16 tracks on channels 1-16, tempo 120 and 4/4. Before a song is replaced or the program closes you are asked whether to save the changes.

.XWS files are written the way XGworks writes them: they open in the original XGworks 4.0. A MIDI file saved as .XWS gets a master track with its tempo, time and key signatures, markers, title and copyright, as XGworks' own import makes it.

File ▸ Recent Files lists the last 10 songs opened or saved with Save As.

## Playing a song
Choose the MIDI output in the tool bar (MIDI Out); Space or the Play button plays from the song position, Space again stops. Port 1 is the tool bar's output; Setup ▸ MIDI Devices… gives every port 1-16 its own output, and the Port column of the Track View puts each track on a port. A port without a device plays on port 1.

When playback starts in the middle of a song, the program changes, controllers, pitch bend and SysEx before that point are sent first, so the song sounds right from there.

# Menus

## File menu
- **New** (Ctrl+N), **Open…** (Ctrl+O), **Close**
- **Save** (Ctrl+S), **Save As .XWS…**, **Save As .MID…**
- **Recent Files** - the last 10 songs (1-10), greyed while there are none
- **Exit**

## Edit menu
- **Undo** (Ctrl+Z), **Redo** (Ctrl+Y), **History…** - see Undo and History
- **Initialize Master Track** - deletes the master track's data (markers, texts, key signature, later tempo and time signature changes, XF information) except the tempo and time signature at its start; XF chords, notes and channel events stay
- **Add Marker / Marker List…**
- **Create Block…**, **Repeat Block…**, **Move Block…**, **Create Link Block**, **Realize Block**, **Select Link Source**, **Rename Block…** - see Blocks
- **Insert Chord…**, **Repeat Chord…** - see Chord and Style lanes
- **Create Style Block** (a section of a style the song or the style clipboard holds, at the song position's measure), **Repeat Style Block…** (the style blocks starting in a range copied to a position, n times; the range is the L / R locators when set), **Expand to MIDI Track** (the selected style blocks), **Replace Style** (another section of the selected block's style) - as in XGworks' Edit menu; new styles would come from the encrypted .STX files, which are not read
- **Remove Diacritics (Lyrics)** - every lyric and text event without č ř ů …

## Setup menu
- **MIDI Devices…** - the output of every port, the MIDI input and MIDI Thru
- **Record / Play settings…** (Ctrl+R) - see Record / Play settings
- **Block Color Setup…** - the Track View's block colour for each MIDI channel, one of 8; **Style Block Color Setup…** - the style blocks' colour for each section group
- **Zoom** - Horizontal / Vertical Zoom In / Out
- **MIDI input**, **MIDI Thru**, **Metronome** settings
- **XG System On**, **GM System On**, **Panic (all notes off)** - sent to the MIDI output
- **Preferences…** - folders, the editor a double-click opens, text size, rewind bars, the XGM Editor's sound set

## Job menu
The jobs work on the blocks selected in the Track View, else on the track and bar range chosen in the dialog; all are undo-able.
- **Transpose**, **Velocity Modify**, **Gate Time Modify**, **Shift Clock**
- **Sort Chord**, **Separate Chord** (strum), **Thin Out**, **Quantize** (strength, sensitivity, swing)
- **Create Measure**, **Delete Measure**, **Transpose Chord**, **Modify Control Data**, **Stretch Time**
- **Demix by Channel** - a track with several MIDI channels becomes one track per channel
- **Demix by Note** - chosen channels split into one track per note (drum instruments named from the kit)
- **Voice To Score…** - a melody sung into a WAVE block becomes MIDI notes (Vts.hlp). Select the WAVE block in the Track View first. **Output**: the track number (the next empty MIDI track is proposed; one past the last makes a new track), the block's name, how many blocks of that track lie in the interval, and **Replace all** (those blocks go, else the new block overlaps them). **Input**: the wave track and the file's format; for a stereo file **Lch / Mix / Rch**. **Conversion parameters**: **Notes per measure** 6 / 8 / 12 / 16 = the grid the notes start on; **Scale** Chromatic (all notes) or Diatonic (the key is guessed from the melody, the notes go on its scale); **Key range** - **Set** chooses Full range, Bass, Baritone, Tenor, Alto, Soprano or a Custom range (40 … 84): notes outside it are moved by octaves into it when they fit. **Fine adjustment**: **Sensitivity** (High = smaller pitch changes start new notes), **Qualification** (Short = shorter notes are kept), **Note-on delay comp.** (notes moved earlier, up to one measure, before they go on the grid). **Convert** writes the notes (undo-able); **Pre-Listen ▸ Play** plays the conversion result, the input wave and / or the other MIDI tracks from the WAVE block. Each note lasts until the next one, unless the voice is silent for a beat or more. The pitch tracking is this program's own (XGworks' VtsCore.dll is not ported); the settings are kept with the program's settings. Sing one note at a time, "aah" or "ooh", with headphones and at the song's tempo.
- **Wave Editor TWE** - the selected WAVE block's file in the wave editor (Twe.pdf). Select the WAVE block in the Track View first; more files can be opened (File ▸ Open, New), each in its own tab (Window menu). The toolbars: **Standard** (New, Open, Save, Cut, Copy, Paste, About), **Transport** (Rewind = play location to the top, Stop, Play from the play location — with **Loop** on the loop repeats until Stop —, Record from the play location from the default audio input, Region Play = the selection) and **View** (overview, waveform, level and time rulers). Above the waves: **Play location**, **Sel.** (start / end / length, in samples and time; type into them; the lock keeps the selection, the length lock keeps its length), **Loop** (the Loop button; start / end / length, locks) and **Zoom** (↔ 1–22, ↕ 1–10). On the left **File Info** (type, bit size, rate, channels, length, samples, data size) and **Device** (the playback Vol). The **overview** (red) shows the whole file, the part shown below framed (click or drag it to move there); the **waveform** (blue; dark blue from zoom 11, where it does not scroll while playing): click = play location (green), drag = selection (black, the wave inverted); in a stereo file drag across both channels to select both, else only the one is selected; **Ctrl + left / right click or drag** = loop start / end (brown; also dragged on the time ruler); Ctrl + wheel zooms, the wheel scrolls; with ↕ zoom drag the level ruler. The status bar: N = the mouse, S / E / D = the selection's start, end, length. **File**: New… (WAVE / AIFF, mono / stereo, 8 / 16 / 24 / 32 bit, rate, initial data silence / noise / square / sawtooth / triangle / sine with amplitude and frequency, length), Open…, Close, Save, Save As…, Revert, Resample… (FIR order, rejection dB, new rate 11025–48000), Convert Bit Size…, Add Channel (mono → stereo), Delete Channel…, Swap Channels, Format Conversion… (WAVE ↔ AIFF). **Edit**: Undo (again = Redo), Cut / Clear / Trim / Insert / Time Comp/Exp need both channels of a stereo file selected; Paste overwrites from the play location (or the selection's start) and grows the file when needed, Insert pushes the rest back, Mix adds; Reverse, Invert, Fade In, Fade Out, Loop Crossfade… (Sustain: the end of the loop fades into the frames before its start; Sustain + Release: also leaving the loop; Linear / +Exp (fuller) / −Exp), EQ… (Low / Mid / High: gain, frequency, Q; Low or High with Q 0 = shelving; drag the band's point on the curve), Time Comp/Exp… (new length in % or samples, the pitch stays), Pitch Shift… (Rate % or cents, the length stays), Gain… (% or dB), Normalize… (the peak to Rate %), Silence, DC Offset… (auto or a value, the whole file), Selection To New. **View**: Go to (top, end, selection top / end, loop top / end, play location), Zoom (vertical / horizontal full zoom in / out, fit to selection / loop, previous), Selection (select loop, selection to loop), Auto Snap (none / zero cross / level: new range ends move to a zero crossing or to the other end's level), show the waveform, the overview hidden / top / bottom, the time ruler (time / samples), the level ruler (% / dB / value), Scroll During Playback, Connect Dots. **Options ▸ File Backup**: files opened from then on are edited as a copy (Save writes it, Revert goes back, closing asks); without it every edit goes into the original at once (TWE's default). Options ▸ Preferences lists the shortcut keys (Ctrl+N/O/S/R, Ctrl+Z/X/C/V/I/Del/A/T/M, ←/→ top / end, Ctrl+←/→ selection, Alt+Ctrl+←/→ loop, Ctrl+Y/J/H/G/F/L zoom, Z previous zoom, ↑/↓ the channel, Shift+←/→ and Alt+→/← the selection's ends, Shift+[ / ] and Ctrl+] / [ the loop's ends, T / L ruler units). Saving puts the file back where the WAVE block found it: into the song (then save the song as XWS with Wave), else its file on disk; a block that played the whole file follows its new length, and Edit ▸ Undo in the song takes it back. A WAV file keeps the loop (smpl chunk) only while Loop is on; an AIFF keeps it in MARK / INST. The processing is this program's own; the sampler commands (SCSI), the working directory and the device choice are not ported, the shortcut keys cannot be changed.
- **XF Information Editor…** - the song's XF header: date, country, category, beat, vocal, composer, lyricist …
- **Articulation…** - plays a score mark into the notes in range, as XGworks' Score Articulation (Art.dll) does: staccato (30 % of the note's value), tenuto (100 %), staccatissimo (15 %), mezzo-staccato (60 %); accents and sfz / fz / rfz / sf / sff (velocity +10 … +30); sfp / fp / pf (expression 96↔48); turn, inverted turn, (double) pralltriller, (double) mordent, trill and tremolo (8th / 16th / 32nd) from the recorded templates in XG4\ArtData — the upper / lower note from the key signature or with the accidental chosen; crescendo / decrescendo (expression from → to) and con pedale (sustain on / off)

## Plug-in menu
- **Auto Play** - plays a list of songs (.ATP) in order or at random, with the XF lyrics shown karaoke-style
- **Importer** - inserts the parts of other songs (.IMP list) between their markers as new tracks; Monitor plays the chosen part first
- **Voice To Score R** - sing into the microphone and the voice becomes notes while it is recorded (VtsR.hlp). The plug-in's own panel (from XG4\VtsR.dll): the red **Start** button plays the song from the chosen **bar** with the metronome (the count-in of the Metronome settings) and records the default audio input for the **recording time**; the notes appear in a block of the output **track** (shown in the Staff window) and a **Stop** dialog shows the time left. **MIDI result** plays the block (in the voice of the settings), **Input** plays the recording. The fix section: velocity **fixed** (127) or **detected**, pitch from **all 12 notes**, **preferring the key's scale** (a note sung clearly off the scale stays) or **only the key's scale**, quantize **none / 8th / triplets / 16th**, and **Melody fix** = the last take again with these settings. A new take at the same place replaces its block. The tools: **Level check** (sing between the arrows), **Pitch check** (sing your lowest / highest notes or drag the ▼ marks; the range folds octaves), **Noise check** (5 s of the room; notes need to be louder than it), **Tempo check** (click to the beat; written as the master track's tempo) and **Settings** (recording time 10–60 s, octave shift ±2, the voice to listen with, mute the other tracks while singing). Sing crisp "ta ta ta" with headphones. The conversion is this program's own (VtsR.dll's is not ported); the settings are kept with the program's settings
- **Auto Arranger** - chords for a melody (AA.hlp). Select the melody block(s) in the Track View (more can be added with **Add Selected Blocks**; chords in a block become one voice, notes shorter than a 32nd are left out), choose a **Mood** (Standard, Bright, Simple, Dark, Thrilling, Jazzy, Novel, Mellow — as the original's 曲調) and click **Start**: the key is detected from the melody (or taken from the master track's Key Signature, **Settings…**) and the chords go on the chord track from the melody's first bar to its end (Settings: or only the candidates are shown). The rows: **Chord** = the chord track in the range, **4 bars / 2 bars / 1 bar / 1/2 bar** = the recommended chords per span — click one to put it on the chord track (purple = assigned), right-click for the other candidates — and **Original** = the chords before. The chords are this program's own choice (XGworks decides with a rule system that is not ported); no style blocks are made (the style files are encrypted), style blocks already in the song follow the new chords
- **Guitar Arranger** - guitar / bass parts as tablature, one track per string (a group, GuitarA–H / BassA–H; Track View Ins "Gtr Tab A-1"…). With a block of a group selected it opens that group (Grouping dialog first); with a block of another track the **6-string Split** dialog splits that track onto the string tracks as XGworks does (chords to a hand position, melodies to the lowest position that fits; the source track is muted); with nothing selected the **Grouping** dialog makes a new group (tracks, channels, tuning: Standard, Open D/E/G/A/B, Drop D, DADGAD, Bass 4 / high C / high B / low B / 6)
- In the window: each note a fret number on its string ("?" = no fret 0–24 fits), bars in blue, velocity below. Arrow: click = select and hear (Ctrl adds), drag = move along the grid and to another string (the pitch stays), double-click = another fret; Pencil: click a string = Fret dialog (0–24) → a new note of the set Length and Velocity; Eraser: delete; **Bond**: click a fret number = it and the next one of the same fret on that string become one note (a gap between them is filled), drag a frame = each fret's notes in it joined (other frets between are skipped); Del, ↑/↓ (string), ←/→ (grid); drag in the velocity lane. A click on an empty place sets the green input cursor (the paste line)
- **Ctrl+drag** copies the fret numbers (the originals stay), **Ctrl+Alt+drag** copies them to another string (the pitch stays, the fret follows); **Ctrl+C / Ctrl+X / Ctrl+V**: copy / cut, paste at the green cursor on the strings they came from
- **Right-click a fret number**: Copy. **Right-click an empty place**: the tools (Arrow, Pencil, Eraser, Bond), **Key/Time Signature Settings…**, **Paste** (at the green cursor), **Properties…** (the block of that string's track)
- **Chord Window…** (guitars): a chord from the original's chord files (Low position lo.chd, High position 1 / 2 hi1 / hi2.chd) — root, chord type, the fingering shown on a fretboard — Insert puts it at the cursor (Strum: ticks between the strings, lowest first) and moves the cursor on
- Above the tablature the **staff** shows the same notes (written an octave up, bass clef for a bass group; display only)
- **Pitch Bend…**: a guitar technique on the selected notes — choking up / down / up and down, hammering on, pulling off, slides, trill, vibrato, bottleneck slide and vibrato, arm up / down — each in the amounts of the original (¼ tone … 6 tones, vibrato depth), from the recorded curves in XG4\Pb

## Window menu
Opens the editors for the track selected in the Track View: Event List (F2), Piano Roll (F3), Staff (F4), Drum (F5), Mixer (F6), XG Editor (F7), Transport (Alt+F7), Master Track (F8), Lyrics / Karaoke (F9), Chords, XGM Editor, Vocal Harmony. Double-clicking a track opens the editor chosen in Preferences.
- **Cascade** puts the open editor windows one behind the other, each a little lower and to the right
- **Tile Horizontally** puts them one above the other; **Tile Vertically** side by side. With four or more windows they form a grid
- the windows are arranged over the main window. The Mixer keeps its size and is only moved
- **Close All** closes every editor window. The Track View stays open
- **Toolbar** / **Status Bar** show or hide the icon bar and the status line. The choice is remembered

## Help menu
- **Contents** (F1) - this help
- **Search Topic…** - this help with the search field ready
- the version, and **Copy version info** for bug reports

# Track View

## Track columns
One row per track: **Trk** (drag to move the track), **Port**, **Ch**, **Rec** (the record track: a click makes the track the one to record into, again = none; until one is chosen the selected track records), **Name**, **S** (solo), **M** (mute), **Trns** (transpose in semitones, Off for drum tracks), **Type** (MIDI) and **Ins** (instrument type). Empty rows down to 100 are ready for new tracks.

- **Port**: click shows a drop-down in the cell; drag over several Port cells to set them all at once.
- **Trns**: type a value, use the arrows or the mouse wheel.
- Right-click a row's block area for the tools menu and every editor for that track.
- **Right-click the track number** (Track.hlp): **Copy** (all the track's blocks), **Paste** (them into this track at the same locations), **Erase** (all its data), **Select All** (its blocks), **Select Voice** (a voice from the XG voice list sent to the track's channel to try it — not written into the song) and **Properties** — the Track Information dialog: name, port, channel, transpose (WAVE: volume), solo, mute; OK / Update / Cancel.
- **Right-click a column button**: **S** All Off, **M** All Off / All On, **Trns/Vol** Default Settings (transpose 0, the drum channel Off, WAVE volume 100).
- **Right-click the ruler**: the locators and the **master track**'s menu — Open (Master Track window), Copy / Paste (its data, also into another song), Initialize, Add Marker…, the first nine markers (a click moves the song position there), Marker List…

## Blocks
A track's data lies in blocks. Click a block to select it (Ctrl adds or removes), Ctrl+A selects all; Ctrl+C / Ctrl+X copy and cut, Del deletes. Click an empty place to set the white paste line at that bar, then Ctrl+V pastes there (into an empty row it makes a new track).

Edit menu commands:
- **Create Block** - an empty block on a track between two positions
- **Repeat Block** - copies a bar range to a position, n times
- **Move Block** - moves the selected blocks to a position or by clocks
- **Create Link Block** - a link block of each selected block right after it (Track.hlp "Link block"): a block without data of its own that always plays its real block — change the real block and every link of it changes with it (MIDI and WAVE blocks). A link shows an arrow and a star for each link made (→\* Name, →\*\* Name …). Links can be moved, copied (a pasted copy is another link of the same real block) and linked again (still to the real block); they cannot be edited, split or joined ("Unable to edit Link Block": an edit made to one is undone); deleting the real block deletes its links. The song file keeps them as XGworks does (placement type 2 sharing the real block's data).
- **Realize Block** - the selected link block(s) become real blocks with their own copy of the data
- **Select Link Source** - selects the real block the selected link plays
- **Rename Block**

Blocks are coloured by their track's MIDI channel (Setup ▸ Block Color Setup); the selected ones are red; blocks of a muted track are dimmed. A block grows by whole bars when an event is moved past its end. Bars are the song's measures (its time signatures): the ruler, the grid, new blocks (pencil), splitting (scissors), a block's end, dragged blocks and the paste line all go by them.

## Edit tools
The tool bar and the right-click menu choose the Track View's tool:
- **Arrow** - click = select (Ctrl adds), click on an empty place = the paste line, drag on an empty place = select the blocks in the frame. **Drag the selected blocks** = move them by bars, also to another track of the same type (MIDI / WAVE; an empty track takes it); **Ctrl + drag** = copy them there, **Alt + drag** = link blocks of them there, **Ctrl + Alt + drag** onto another block = merge (the block's data mixed into the other, which gets the longer length; sequence blocks only, the dragged block stays)
- **Right click on a block** - the block pop-up menu: List, Piano Roll, Staff, Drum, Copy, Delete, Create Link, Realize (a link block), Rename, **Properties** (name, start and end to change — a new start moves the block with its data —, the block type: Sequence / Wave / Link Block, and a link's parent block; OK / Update / Cancel). A right click elsewhere opens the tools pop-up menu
- **Pencil** - drag on empty bars = new empty block; drag a block's end = make it longer or shorter
- **Eraser** - click a block to delete it
- **Scissors** - split a block at the nearest bar
- **Glue** - click one block, then another: they become one (Shift = all blocks between)

## WAVE tracks
A track's **Type** cell switches it between MIDI and WAVE (only while it holds nothing of the other kind). A WAVE track plays WAV files with the song.
- Right-click the track's lane ▸ **Insert Wave File…** - the WAV file(s) go in at that bar, each as a WAVE block as long as the file; the file itself is put into the song, so the .XWS carries its sound (as XGworks' "XGworks Original File with Wave")
- **Recording WAVE**: select a WAVE track, switch **REC** on and click Play — the system's audio input (microphone / line in; in the browser after it asks for the microphone) is recorded, with the metronome and the count-in as for MIDI; the status line shows the input level (CLIP = too loud). Stop puts the take in as a WAVE block at the position Play started from (Replace mode first removes the WAVE events there); the .WAV (16 bit, the input's rate, mono or stereo) is saved in the wave file folder of **Setup ▸ Record / Play settings** (empty = the song's folder) and also kept in the song, so XWS with Wave carries it; in the browser it is only kept in the song. Undo removes the take. On Windows the input needs microphone access for desktop apps (Settings ▸ Privacy ▸ Microphone)
- **Trns/Vol** of a WAVE track is its volume (0–127): click it and type, or use the arrows / wheel
- Playing: each WAVE block plays its file from its start for the block's length; Mute / Solo work as for MIDI tracks. The sound goes to the computer's audio output (in the browser through Web Audio)
- Songs from XGworks: a WAVE block's file is taken from the song (if saved "with Wave"), else from its path, else from the song's folder; a missing one is named in the status line
- WAV files: PCM 8/16/24/32-bit or 32-bit float, any rate, mono or stereo

## Chord and Style lanes
Under the tracks, the **C** lane shows the song's XF chords and the **S** lane the style track.
- Pencil click on the C lane - the Chord Insert dialog: root (# / b), one of the 34 XF chord types, an on-bass note, the position; Insert keeps it open and moves one bar on
- Arrow - select (Ctrl adds) and drag along the beat grid; double-click = edit
- Eraser or Del - delete; right-click "C" - Insert, Select All, Clear
- Edit ▸ Insert Chord puts a chord at the song position; Edit ▸ Repeat Chord copies a range of chords
- The **S** lane shows the song's **style blocks** (made in XGworks with Create Style Block or the Auto Arranger), named by section (Main A, Fill In AB …); on each block a **speaker** mark (quiet when a part of Ch9–16 is muted in the block's Properties) and a **T** box when the block plays at the style's own tempo; hover one for the style and its file
- **Setup ▸ Style Block Color Setup…** - the style blocks' colour for each section group (Intro, Main, Fill, Ending, Solo, Break; the group is the section name's first letter, as in XGworks), one of the 8 block colours
- Style blocks **play**: each section repeats over its block, its parts on channels 9–16 follow the C lane's chords with the style's own transposition rules (XGworks' tables, read from XGworks.exe), muted parts stay silent, setup data goes out when the Style track's Setup switch is on. The patterns are stored in the song itself, the .STX style files are not needed
- **Editing style blocks** (S lane): Arrow click = select (Ctrl toggles, Shift = range, frame on an empty place = all inside), drag = move by bars, double-click = Properties, click on an empty place = the paste line; Pencil drag on a block = its length, Pencil on an empty place = a menu of the sections the song holds → a new block; Eraser = delete; Scissors = split at the bar; Glue = click the first, then the last block (Shift = all between)
- Right-click a block: Copy, Delete, **Expand to MIDI Tracks** (the parts as new tracks on channels 9–16, chords applied), **Replace Section**, Properties (start / end, Style Tempo SW, mute of the parts Ch9–16). Right-click an empty place: the tools, Paste, Style track Properties. Right-click "S": Copy, Paste (at the end), Clear, Select All, Properties; double-click "S" = Select All. Ctrl+X / C / V / A and Del work on the selected style blocks
- **Style track Properties**: name, port, transpose, solo and mute of each part (Rhythm1 … Phrase2), the Setup switch, Style Tempo SW (with it, blocks marked T play at the style's tempo) and Trns, which moves the chords the style follows
- New sections and styles come only from the song itself or the style clipboard (it stays when you open another song, so blocks can be copied between songs); XGworks' .STX style files are encrypted and not read, so Create Style Block / Select Style are not available

## Zoom and scrolling
Horizontal Zoom In / Out step through the original's levels (5 to 320 pixels per bar); Vertical Zoom changes the row height. Ctrl+wheel zooms, the wheel scrolls the rows, Shift+wheel scrolls in time. With Record / Play settings ▸ Scroll on, the view turns the page with the playhead.

# Editors

## Piano Roll
Notes as bars on a keyboard grid, with the controller pane below (velocity, controllers, pitch bend …) and the quantize bar above.
- **The ruler** (also in the Staff and Drum windows) shows the song's measures as the time signature makes them (the grid, the status line, Note Properties and Repeat count the same measures and beats), the beat numbers too when zoomed in. **Right-click it ▸ Display Format**: **Measure No.** or **Time** (min: sec on the ruler, min: sec: msec in the status line)
- **Select** (arrow) - click / drag a rubber band; drag notes to move, their end to resize
- **Pencil** - click or drag to enter notes of the quantize length or the note palette's length
- **Eraser** - click or drag over notes
- **Right-click a note** - its pop-up menu: Copy, Delete, **Properties…** (Note Properties: location, note, gate time, velocity; OK / Update / Cancel); in the Staff also **Semitone Up / Down** (dragging keeps to the key's scale). **Right-click an empty place** - the tools: Arrow, Pencil, Eraser
- **Line / Free** and the curves in the controller pane draw controller data
- Ctrl+C / X / V at the edit cursor, Del, Ctrl+A, arrows move the selection (Shift = octave)
- **Note palette**: F2-F12 choose the note length (Ctrl = triplets), Shift+F-key the velocity ppp-fff, also for the selected notes
- **Repeat** (Alt+R) - a bar range or the selected notes copied to a bar n times
- clicking a key plays it; **double-clicking a key** (the Drum window: an instrument button) selects all its notes, with Ctrl added to the selection; **right-click a key / an instrument button**: **Select All** (the same); in the Drum window also **Properties…** (Instrument's Information: the **Drum Kit** whose names the buttons show - only the display, the song's program change stays -, the **Instrument** this button shows - the two rows swap -, and the **Color** of its drum marks; OK / Update / Cancel; kept while the window is open). **Dragging an instrument button** up or down moves its row there
- the scroll bar under the controller pane and its zoom buttons move and zoom the view
- **Control sections**: the first two toolbar buttons (or Alt+F1 / Alt+F2) add / delete a control section, up to three, each with its own controller (Velocity, Pitch Bend, Modulation …)
- **Selecting controller events**: with the arrow, drag over a time range of a control section (its events turn red; in the Velocity section the notes are selected), or **Select All ▸ Control Section 1–3** (Select note = Ctrl+A). Del deletes them, Ctrl+C / X copy / cut them, Ctrl+V pastes them at the edit cursor. The pencil draws, the eraser erases as before
- **Cursor Display** (in the Grid menu) shows or hides the edit cursor
- **Grid**: FREE / 1/4 / 1/8 / 1/16, dotted and triplet on the toolbar; the **Grid** menu beside them adds whole, half and 32nd notes and the tuplets of XGworks (Setup ▸ Grid): triplets … 15-tuplets, n notes in the time of the largest power of two ≤ n (quintuplets = 4/5, septuplets = 4/7, nonuplets = 8/9); choosing the checked tuplet again turns it off. Also in the Staff and Drum windows
- **Pitch Bend window** (the toolbar's PB button after the Grid menu, or Alt+D; PitchBend.hlp) - guitar techniques from XG4\Pb on the selected note: choose the technique (Arm, Bottle…, Cho…, HOn, POff, Slide…, Tril, Vib) and its type (W = whole tone, H = half, Q = quarter; 1 / 4 / 8 / 16 = note length). The display shows the bend to insert (green), the bends there (grey) and the notes (yellow, at their interval); **Display** scrolls it. **Offset** / **Rate** under it move and stretch the bend in time — the rate between the blue and the red line, which you drag —, **Rate** / **Offset** at the right scale and shift its depth. **Connect** joins the next note to this one first (one note bending to the next pitch), **Add** adds the bend to the bends there (else they are replaced), **Reset** goes back to the template, **Monitor** plays the note with the bend, **Insert** writes it (with the template's bend range, RPN 0, and the centre at the note's end)
- **Track Solo** (Alt+S) / **Track Mute** (Alt+M) - the edited track, without going to the Track View (also in the List window); **Track record** (Alt+O) - the edited track becomes the record track (MIDI recording and Thru go to it), again = none; V+ / V- zoom the rows

## Staff
The track as notation on the Piano Roll's time axis: treble, bass or grand staff chosen by the notes, key and time signature from the master track (changes later in the song drawn where they happen: a double bar line, the new key with naturals for what it cancels, the new time signature, with room after them so they do not cover the bar's first notes (the time axis is longer there, also in Print / Export); the bars follow the time signature, notes are spelled in the key in force at them; the head shows the key and time at the left edge), accidentals, ties, beams, rests; guitar and bass written an octave up. Notes are edited with the Piano Roll's tools. **Print / Export…** writes the whole track as A4 pages in an SVG file, which the browser or Preview prints or saves as PDF.
- **Display ▸ Key/Time Signature Settings…** (or right-click the clef / key area, which also has Layout): the key and time signature from the edit cursor's measure on, written into the master track (one undo step)
- **Several tracks in one Staff window** (Staff.hlp): select blocks on several tracks in the Track View (Ctrl+click; Ctrl+double-click the last one when the Staff is the default editor) and open the Staff (F4) - the other tracks' staves are shown below the edited one, each with its name; the edited track's name is red. Click another staff (or choose its track in the tool bar's track list, ♫ = shown) to edit that track instead; the wheel scrolls the staves below
- **Display ▸ Layout** (XGworks' Layout dialog): the staff the notes are written on - Auto (by the notes), Upper (treble), Lower (bass), Both (grand staff), Alto or Tenor (C clef); also used by Print / Export. With several tracks: a list of them, each with its staff, and **All Upper / All Lower / All Both / All Auto** (also its right-click menu)
- **Print / Export…** with several tracks: tick the tracks to print (**Print All / Print None**, also the list's right-click menu); each system has a staff per track, its name above it on the first system
- **Display ▸ Display Quantize**: Quarter / 8th / 16th (default, as in XGworks) / 32nd note
  - the shortest value shown; notes start and end on that grid in the notation
  - the song data is not changed
- **Display ▸ Display size of notes**: Large / Medium (default) / Small / Smallest

## Drum
The track's notes as drum marks on rows named from the drum kit (inst.ini order and colours), marks by velocity; click a row's name to hear it.

## Event List
One row per event of the blocks chosen in the Track View (F2): location (measure:beat:clock or time), Type, Value 1-3. Rows of other blocks are grey.
- click or arrows move the cursor; typing + Enter sets a value or location; PgUp / PgDn ±1, Home / End ±10
- Ctrl / Shift + click or drag select (green); Del deletes; Insert copies the event (Shift = at the same place)
- Ctrl+C / X / V with a location dialog; dragging the selection moves it (onto another List window: copies it)
- right-click: the edit menu with Insert Event; Ctrl+F / Ctrl+B jump a measure
- Select Same Event (Alt+F1), Select Similar Event (Alt+F2), Invert Selection (Alt+F3), Make Edit Target (Alt+F5: the block of the event at the cursor becomes the one to edit)
- **Track Solo** (Alt+S), **Track Mute** (Alt+M) of the edited block's track; **Move Location** (Ctrl+L) moves the song position to the event at the cursor
- **Realize Block** / **Show Link Source** (right-click menu, when the edit target is a link block): the link becomes a real block to edit here, or a List window of its real block opens
- the header's right-click: Measure / Time and the Display Filter; "Display XG…" names XG SysEx, notes, controllers and programs
- the **A** button chooses the font; the mono / poly buttons play the events
- right-click ▸ **Note Monitor** Mono / Poly (like the buttons) and **Cursor Monitor**: *Monitor Before Moving Cursor* sounds the note the ↓ key leaves, *Monitor After Moving Cursor* (default) the note it reaches

## Master Track
Window ▸ Master Track (F8): the master track's tempo, time signature, key signature, markers and texts as a list, edited like the Event List. Edit ▸ Initialize Master Track empties it except the tempo and time signature at the start.

## Lyrics / Karaoke
Window ▸ Lyrics (F9): the song's lyrics as a list with a karaoke preview that follows the song position.
- insert, edit, move and delete lyrics; assign syllables to notes
- **Fill Lyrics** / **Delete Fill Lyrics** - beat marks on every beat, like PSRUTI
- **Export / Import** in the Midimusic Chord and Lyrics Protocol (Windows-1250 or UTF-8), Replace or Add
- **Read as UTF-8**, **Convert to Windows-1250**, **Remove Diacritics**, text size A− / A+

## Chords
Window ▸ Chords: the song's XF chords as a list with a big preview of the chord now and the next four.
- type a chord (Am7, G/B, N.C.) and Insert at the song position, Apply, Move, Delete, Clear all
- Transpose all −1 / +1
- type chords onto bars or beats ("C G Am7 F/A", "-" = empty step)
- Export / Import as Midimusic Chord and Lyrics Protocol

## Markers
Edit ▸ Add Marker / Marker List: add a marker at a position, rename, move, delete, or go to it. Markers show in the Track View's ruler.

# Sound

## Mixer
Window ▸ Mixer (F6), XGworks' own mixer: one strip per channel of the chosen port - voice, EQ, Reverb / Chorus / Variation send, pan, the fader (Volume or the controller chosen in Setup) - and the master volume. Moving a control sends it at once. **Insert** (F4 in the mixer) writes the current settings into the song, **Record** writes your moves while the song plays. Play Monitor shows the levels; right-click a strip for Initialize and Properties.

## SW1000XG Mixer
Plug-in ▸ **SW1000XG Mixer** - the mixer of the Yamaha SW1000XG card's 14 audio parts: A1/A2 (its A/D inputs) and P1–P12 (WAVE tracks played through the card), drawn as XGworks' plug-in draws it (from SwMixer.dll).
- Each part: **Input** (double-click: Input Category - Analog1/2, Pci1–12, Standard), **Dry / Rev / Cho / Var** knobs, **Mute**, **Pan**, **Volume** fader; the **Master** fader
- Drag a knob or fader; Ctrl moves all A/D or all Pci parts alike, Ctrl+Shift the other way, Ctrl+Alt the stereo pair; wheel or Home / PgUp / End / PgDn change the selected control; double-click = its initial value
- Every change goes to the card at once as XG parameters (F0 43 1n 4C 10 pp ll dd F7) on the port chosen in **Setup** (also Device Number, Track and Play Monitor)
- Toolbar: **Open / Save** a .SWM settings file, **Setup**, **Audio Preset** (each part's category and effect, two parts at a time), **Send** (everything), **Insert** (the settings as SysEx events into a track at Meas/Beat/Clock, Interval apart; Offset = only what differs from the initial settings), **Record** (the song plays and every move goes into the Track)
- Play Monitor: while the song plays, the controls follow its SW1000XG events
- The Master fader is the card's own level (its driver); it is kept in .SWM files but sends no MIDI

## XG Editor
Window ▸ XG Editor (F7), the original's XG Editor panel: Multi Part (voice, part settings), the assignable sliders, Insertion 1-4, Variation, Chorus and Reverb effects, System, Drum setup and EQ. The model (MU128, MU2000 …) is chosen in Device Setup.

The tool bar opens and saves XG parameter files (.SYX), sends XG System On, transmits everything, receives an XG bulk dump from the module (needs a MIDI input), loads the parameters from a range of the song and inserts or records them into a track.

## XGM Editor
Window ▸ XGM Editor: the song's parts for a GM, GM2, GS (SC-55 / SC-88 / SC-88Pro), Yamaha PSR-SX900 or any XG model - sound, bank / program, volume, pan, sends, filter and envelope per channel, with a sound picker by category, Solo, and the effects (XG, GS, GM2). The Drum Editor changes each drum instrument's velocity, level, pitch, pan and sends. Changes go to the MIDI output and into the song.

## Vocal Harmony
Window ▸ Vocal Harmony, for Yamaha PSR-SX900 / SX700 songs: checks and fixes the harmony channel, computes harmony notes from the chords (from XF chords, chord names in texts or markers, or found in the notes), and reads and writes the keyboard's Vocal Harmony settings (type, parts, levels, effects). "Harmony aloud" lets you hear the harmony channel while playing.

# Recording and transport

## Transport and locators
- **Space** - play / stop (in every window)
- **numpad 0** - song start; **1** - left locator; **3** - right locator; **2** - back 2-4 bars (Preferences)
- **numpad −** - loop on / off between the locators; **numpad +** - REC on / off
- click the ruler - song position; right-click - Set L / R locator, move the song position

Window ▸ Transport (Alt+F7) is the original's Control Panel: location, time, tempo and signature, Top, −1 / +1 bar, Stop, Play, Rec, Loop, Click, and the locators.

## Recording
Choose the MIDI input in Setup ▸ MIDI Devices (or Setup ▸ MIDI input) and select a track (or choose the record track: its **Rec** cell in the Track View, or **Track record**, Alt+O, in its Piano Roll / Staff / Drum window). With **REC** on (numpad +), Play records the input on the record track's channel after the count-in; Stop writes it in. With MIDI Thru on, what you play goes to the record track's port and channel; with no record track (Alt+O again) nothing records.

How the take is written - overdubbed, replacing, punch in / out, into a new block - and the count-in are set in Setup ▸ Record / Play settings. Every take is one undo step.

**Step recording**: choose Step in Record / Play settings, turn REC on and leave the song stopped. Every chord you play goes in at the song position on the selected track, as long as the Piano Roll's note palette says (a quarter note without a Piano Roll); then the song position moves on.

## Record / Play settings
Setup ▸ Record / Play settings (Ctrl+R):
- **Record Mode** - Realtime or Step; **Create a new block** - the take gets its own block (whole bars), the blocks under it are cut back
- **Count-in** - bars before recording starts (0-8, clicked when the metronome is on for recording); **Playback during count-in** - the song plays from that many bars earlier
- **Overdubbing** - added to what is there; **Replace** - the notes and controllers of the recorded stretch are replaced; **Punch In / Out** - only what you play between the two positions is recorded, replacing what is there
- **Scroll** - the views follow the playhead; **Loop start / end** - the locators
- **Play note when changing voice** - moving the song position while stopped sends the program changes, controllers and pitch bend in force there

## Metronome
Setup ▸ Metronome: click while playing and / or while recording, the count-in bars, and the notes and velocity of the click on channel 10 (accent on the first beat). The ♩ button in the tool bar switches the click while playing.

# Reference

## Undo and History
Every edit in any window is one step in the song's history: Ctrl+Z / Ctrl+Y (in the Track View, Piano Roll, Staff, Drum or Event List) undo / redo the song's last step, wherever it was made. The step's name shows in the status line and in the Undo / Redo menu tooltips.

Edit ▸ History… lists the steps since the song was opened: above the "---" line the steps done, below it the steps undone. Select a step done and OK: it and all after it are undone; select a step undone and OK: all up to it are redone (double-click = OK). Delete All empties the history. The last 200 steps are kept.

## Keyboard shortcuts
- **Ctrl+N / O / S** - New, Open, Save; **Ctrl+R** - Record / Play settings; **F1** - Help
- **Ctrl+Z / Y** - Undo, Redo; **Ctrl+C / X / V**, **Del**, **Ctrl+A** - copy, cut, paste, delete, select all
- **F2** Event List, **F3** Piano Roll, **F4** Staff, **F5** Drum, **F6** Mixer, **F7** XG Editor, **Alt+F7** Transport, **F8** Master Track, **F9** Lyrics
- **Space** play / stop; numpad **0 1 2 3** locate, **−** loop, **+** REC
- Piano Roll / Staff / Drum: **F2-F12** note length (Ctrl = triplets), **Shift+F-key** velocity, **Alt+R** Repeat, arrows move the selection
- Event List: **PgUp / PgDn**, **Home / End**, **Insert**, **Ctrl+F / Ctrl+B**

## Settings
The settings are kept in Settings/settings.ini next to the program (else in the user's application data folder); in the browser, in the browser's storage. They use the names of XGworks' own registry settings where it has them: the ports and MIDI devices, Record / Play settings, Block Color, Recent File List, Event List font and XG display, zoom, the XG Editor's model and setup, Preferences.

## Web version
The browser version is the same program. It reads the XGworks data from the xg4/ folder next to the page, else from a folder you pick once (kept in the browser). MIDI output and input use Web MIDI (Chrome, Edge; allow MIDI access with SysEx when the browser asks): playing, recording, step recording, MIDI Thru and receiving XG bulk dumps work as in the desktop version. Opened songs are read from your disk; Save downloads the file. File paths are not known to the browser, so Recent Files stays empty.

## Differences from XGworks 4.0
Not in XGWorks NextGen (yet): creating style blocks from XGworks' style files (the .STX files are encrypted; blocks a song holds can be edited, copied and expanded) and the Auto Arranger's style blocks, score marks in the Staff window (Job ▸ Articulation plays them into the notes).

Added: XGM Editor, Lyrics and Chords windows, Vocal Harmony, Demix, Remove Diacritics, Cubase-style zoom buttons, the Transport window, Linux / macOS / web versions, Czech text in Windows-1250 or UTF-8.
