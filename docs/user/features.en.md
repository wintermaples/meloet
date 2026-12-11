# What you can do with meloet

A list of what meloet can do, one line for each thing, grouped the way the screen is. How to install meloet, connect a keyboard, and what to do when something goes wrong are in [README.en.md](README.en.md). The Japanese list, [features.ja.md](features.ja.md), is the source; this one follows it.

- Words in quotes are the words on the screen (with the screen in English). ▸ means: go into that menu or list.
- The keys are the keys meloet starts with. On a Mac, Ctrl is Cmd and Alt is Option. You can change keys in "Key list".
- One-letter keys do not work while you are typing text.
- When the window is narrow, parts that do not fit go into the … ▾ button at the right end of their row.

## Song and files

| What you can do | Where on the screen | Key |
|---|---|---|
| Make a new song | "File" ▸ "New song" | Ctrl N |
| Open a song file | "File" ▸ "Open…". Typing `meloet <song file>` in a terminal opens it too | Ctrl O |
| Open one of the last 10 songs | "File" ▸ "Recent songs" ("Clear the list" empties it) | |
| Save | "File" ▸ "Save" | Ctrl S |
| Save under a new name | "File" ▸ "Save as…" | Ctrl Shift S |
| Keep a song as a template and start new songs from it | "File" ▸ "Keep as a template…", "New song from a template", "Delete a template" | |
| Get back changes not saved after meloet stopped suddenly | The notice at the next start: "Save", "Don't restore" | |
| Undo and redo one step at a time | "Edit" ▸ "Undo", "Redo" | Ctrl Z / Ctrl Shift Z |
| See the undo history and go back to any step | "View" ▸ "Undo history", "Go back to here" on a row | H (in the band: ↑ ↓, Home, Enter) |
| Hear only the mix of an earlier step | "Hear only the mix of this step" on a row of the undo history | |
| Make a group of steps into a macro, and later do it again on what you chose | "Edit" ▸ "Make a macro from the history…", "Run a macro", "Delete a macro" | |
| Quit meloet | "File" ▸ "Quit meloet" | Ctrl Q |

## Tracks and sounds

| What you can do | Where on the screen | Key |
|---|---|---|
| Add a keys track | "Track" ▸ "Add a keys track…", "+ Keys track" under the track heads | |
| Add a vocal (audio) track | "Track" ▸ "Add a vocal track", "+ Vocal track" | |
| Keep a track as a template and add tracks from it | Right-click a track head ▸ "Keep as a template…", "Track" ▸ "Add a track from a template" | |
| Rename, color, reorder or delete a track | "Track" ▸ "Rename", "Color", "Move up", "Move down", "Delete track". Dragging a head up or down moves it too | F2 (rename) |
| Duplicate a track with its sound, effects and clips | Right-click a track head ▸ "Duplicate track" | |
| Mute and solo | M and S on the track head, "Track" ▸ "Mute", "Solo" | Shift M / Shift S |
| Put tracks in a folder (up to 16 folders) | Shift-click track heads to choose them, right-click ▸ "Put in a folder". "Take apart the folder" undoes it | |
| Choose the sound of a new track (try it first, then add the track) | "View" ▸ "Shelf" | P (in the shelf: ↑ ↓, Enter) |
| Search the shelf by name, or show only favorites | "Search", "All", "Favorites" in the shelf | F (star, in the shelf) |
| Play a sound's sample | ▶ on a shelf row ("Hear the sample") | Space (in the shelf) |
| Use the 31 sounds that come with meloet (piano, organs, guitars, basses, 3 drum kits, strings, wind instruments, synths and more) | "Built in" in the shelf | |
| Change the sound of a built-in sound | "Brightness", "Attack", "Release", "Vibrato" in the "Parameters" panel | U |
| Replace the instrument | Right-click the sound's name on the track head ▸ "Replace instrument…" | |
| Use SF2 and SFZ files as sounds | "Add SF2…", "Add SFZ…" in the shelf, or drop the file on meloet's window | |
| Make a sound from an audio file | "Make from an audio file…" in the shelf, right-click an audio clip ▸ "Make a sound of it" | |
| Play a connected outside device (Ubuntu only) | "Outside devices" in the shelf. "Port", "Channel", "Send early" in the "Parameters" panel | |
| Choose which keyboard a track takes | The ▾ by the keyboard name on the track head, right-click the head ▸ "Keyboard to take" | |
| Turn a plugin track into audio and stop its plugins (freeze) | ❄ on the track head ("Freeze"). Press it again to undo | |
| Turn a keys track into an audio track | Right-click the track head ▸ "Turn this track into audio", right-click clips ▸ "Turn into audio clips" | |

## Recording and takes

| What you can do | Where on the screen | Key |
|---|---|---|
| Play and stop | ▶ ■ in the top band, "Play" ▸ "Play", "Stop" | Space |
| Go back to the start | ⏮ in the top band, "Play" ▸ "To start" | Home |
| Record (after the count-in) | ● in the top band, "Play" ▸ "Record" | R |
| Choose the track to record to | ● on the track head ("Record arm"), "Track" ▸ "Record arm" | |
| Record on several keys tracks at once | Shift-press ● on a track head, right-click the head ▸ "Record together with other tracks" | |
| Record in a loop (one take each time round) | "Loop". Drag across the ruler to set the range | L |
| Add to the same take each time round the loop | "Overdub" in the top band | |
| Replace only the notes you play again | "Replay" in the top band, "Play" ▸ "Put in what was just played as a replay" | |
| Record only inside a range | "Punch" in the top band. Draw the "Recording range" by holding Alt and dragging in the lower half of the ruler | |
| Turn what you played without recording into a clip | "Keep last" in the top band, "Play" ▸ "Keep what was just played" | Shift R |
| Play with the letter keys of the PC (A to L are white keys, W to P black keys, Z and X the octave) | "PC keys" in the input meter, "Play" ▸ "Play with PC keys" | Ctrl K |
| Hold a chord and hear it as a phrase (arpeggio) | "Arpeggio" and its ▾ in the input meter, "Play" ▸ "Arpeggio" | |
| Hear the metronome; set its volume, sound and when it plays; tap the tempo | "Metronome" and its ▾ in the top band ("Volume", "Sound", "When", "Tap the tempo") | C |
| Set the length of the count-in | "Play" ▸ "Count-in" | |
| Play every key at the same velocity | "Fixed" in the input meter | |
| Switch takes | ◂ ▸ on the take tag above a clip, "Track" ▸ "Next take", "Previous take" | T / Shift T |
| Delete takes | "Track" ▸ "Delete take", "Delete all other takes" | |
| Move faders and parameters with a knob on your keyboard | Right-click a fader, pan, send or parameter ▸ "Move with a keyboard knob". The list is "Knobs: {count}" in the input meter | |
| Use the buttons and the fader of a keyboard that sends Mackie Control (play, stop, record, a bar back or on, loop, choose a track, the volume of the selected track) | Just connect the keyboard | |

## The piano roll

| What you can do | Where on the screen | Key |
|---|---|---|
| Open the piano roll | "View" ▸ "Piano roll", right-click a clip ▸ "Open in piano roll" | E |
| Choose a tool | "Select", "Draw", "Erase", "Notes" ▸ "Tools" | 1 / 2 / 3 |
| Move notes | Drag notes, or use the arrow keys | ← → / ↑ ↓ (an octave with Shift) |
| Copy while moving; move without the grid | Drag with Alt; drag with Shift | |
| Cut, copy, paste, duplicate, delete, select all | "Edit", right-click a note | Ctrl X / C / V / D, Delete, Ctrl A |
| Quantize, and put notes back where they were | "Notes" ▸ "Quantize", "Back to where they were", "Apply" in "Selected notes" | Q |
| Set the quantize "Strength", "Swing" and "Groove"; keep the player's "Timing habit" | "Quantize" in "Selected notes" | |
| Make the timing of a clip into a groove | "Take the groove" in "Selected notes", right-click a clip ▸ "Take the groove" | |
| Change the grid | "Grid", "Triplet", "Notes" ▸ "Grid", "Triplet" | |
| Zoom across and up and down | The − ＋ buttons, "View" ▸ "Zoom in", "Zoom out", "Zoom in rows", "Zoom out rows" | Ctrl + / Ctrl −, Ctrl Shift + wheel (rows) |
| Write only the notes of a scale (9 kinds) | "Scale lock" and its ▾, "Notes" ▸ "Scale lock" | |
| Play the chords of the key and write with them | The buttons of the "Chords of the key" row (with scale lock on) | |
| Hear a common chord progression (21 of them) and place it, one chord a bar | "From a progression ▾" ("Voicing": "Root position" or "Common tone") | |
| Write a chord in one go | The ▾ of "Draw" ("Chord shapes", 9 of them) | |
| Hear a drum pattern (49 of them) and place it | "Patterns ▾" on a drum track (▶ to hear, "Place") | |
| Write notes one at a time from the keyboard while stopped | "Step input" | ← → move the play line |
| See the notes of other tracks faintly | "Show other tracks" and its ▾ ("Tracks to show") | |
| Write velocity and CC | The "Velocity" band, "Sustain", "Pitch bend", "Modulation", "Other CC" | |
| Fix notes and CC points by typing numbers | "Note list" and "CC list" on the left | Enter / Tab |
| Fix the position, note, length and velocity of the selected notes by typing | "Selected notes" on the right | |
| Give notes the same length; stretch them to the next note | "Same length" in "Selected notes" | |
| Set velocity to one value, scale it, ramp it, or spread it | "Change velocity together" in "Selected notes" | |
| Strum chords, shake the timing, transpose, turn notes upside down, play them backwards | "Shape notes" in "Selected notes" ("Strum", "Shake", "Transpose", "Upside down", "Backwards") | |
| Compare with an earlier take and take its better notes | "Compare with take {take}" and its ▾, "Take these", "Take the middle…" | |
| Hear a reference or a vocal slowly, to copy it by ear | "Ear copy" ("Listen to", "Listen slowly", "All of it", "Low part only", "Middle only") | |
| Find and fix muddy sustain pedal | "Muddy {count}" in the CC row ("Clear muddy pedal") | |
| Light up the notes that sound while playing | "View" ▸ "Light up sounding notes" | |

## The arrange

| What you can do | Where on the screen | Key |
|---|---|---|
| Choose, move, and change the length of clips | Press, drag, or drag the edge of a clip (Shift: not on the grid; Alt: copy) | |
| Make a clip | Double-click an empty place of a keys track, right-click ▸ "Make a clip here" | |
| Split clips at the play line, or where you press | "Edit" ▸ "Split clip", right-click a clip ▸ "Split here" | S |
| Join clips | "Edit" ▸ "Join clips", right-click ▸ "Join" | Ctrl J |
| Repeat clips | Drag the ⟳ at the right end of the clip's name to the right, "Edit" ▸ "Repeat…" | Ctrl R |
| Rename a clip | Double-click its name, right-click ▸ "Rename" | F2 |
| Cut, copy, paste, duplicate, delete, select all | "Edit", right-click a clip | Ctrl X / C / V / D, Delete, Ctrl A |
| Zoom in and out across | − ＋ of "Arrange", Ctrl + wheel | Ctrl + / Ctrl − |
| Fold the other bands and show only the arrange | "View" ▸ "Go to arrange", the "Arrange" band tab | A, Esc |
| See where tracks clash at the same pitches | Right-click a track head ▸ "Show the clash map" ("Measure again") | |

## Audio clips, stretch and tuning

| What you can do | Where on the screen | Key |
|---|---|---|
| Bring in audio files (wav, mp3, flac, ogg, aiff) | "File" ▸ "Bring in audio files…", or drop files on meloet's window | |
| Try the sounds in your own folders and place them | "Loops {count}" in the shelf ("Add a folder…" under "Your folders") | Enter (place at the play line) |
| Choose the input of a vocal track; hear yourself while singing | The input ▾ on the track head, "Monitor" | |
| Add reverb and brightness only to what you hear while singing | "Effects ▾" right of "Monitor" | |
| See the pitch you sing | "Tuner" in the input meter | |
| Change fades, the clip volume and volume points | The □ at the top corners of a clip, drag the volume line, Alt-press the line to add a point | |
| Stretch to the song's tempo; change the pitch | "Selected clip" in the "Parameters" panel ("Follow the song's tempo", "Pitch") | |
| Put the onsets on the beat | "Warp" in "Selected clip" ("Show the onsets") | |
| Even out the level inside a clip | "Even out the level" in "Selected clip" | |
| Pull the pitch of a vocal toward the notes of the scale (0 to 100 %) | "Pull to scale" in "Selected clip" ("Use the current scale") | |
| Fix a sung pitch note by note | Open a vocal clip in the piano roll and drag the shapes of the voice up or down. "Flatten wobble", "Snap to scale", "Move onsets to the beat", "Align to the lead" | |
| Make a harmony from a vocal | "Make a harmony…" in the piano roll of a vocal clip | |
| Reverse or normalize an audio clip | Right-click a clip ▸ "Reverse", "Normalize" | |
| Join the best parts of several vocal takes | Right-click a clip ▸ "Comping". Drag sideways over a take | |
| Choose the take for each lyric line in a table | Right-click a clip ▸ "Take table" ("Fill with the best") | |
| See the lines that should be sung again, and record them again | "Record this again" in the "Lines to sing again" list shown after recording | |

## The mixer and effects

| What you can do | Where on the screen | Key |
|---|---|---|
| Open the mixer | "View" ▸ "Mixer", the "Mixer" band tab | M |
| Change volume, pan, sends, mute, solo | The mixer strips | ↑ ↓ / ← → (finer with Shift), Home for the first value, Enter to type a number |
| Use the 11 built-in effects (4-band EQ, compressor, reverb, delay, chorus, limiter, gate, de-esser, saturation, multiband compressor, dynamic EQ) | Press the + of an "Empty" insert of a strip and choose in the shelf | |
| Replace, reorder, bypass or remove effects | Right-click an insert, drag it up or down | B (bypass), Delete (remove) |
| Keep a chain of effects and put it on another strip | Right-click an insert ▸ "Keep the effect chain…", "Put in a kept chain" | |
| Compare the sound with an effect on and off | Right-click an insert ▸ "Compare…" | |
| Change the parameters of an effect | The "Parameters" panel | U, ↑ ↓ ← →, Enter |
| Choose a preset of a built-in effect; keep your own settings | "Presets ▾" ("Keep the current settings…") | |
| Bring a compressor or gate down with another track's sound (sidechain) | "Brought down by" in the "Parameters" panel | |
| Add EQ bands and shape the curve while you see it | "+ Band" of the EQ, drag the points, "Spectrum" | |
| Add and delete send returns (up to 8) | The + in the mixer ("Add a return"), right-click a return ▸ "Delete this return" | |
| Send a track's sound to a folder | "To · {name}" on the strip | |
| Put a ready set of effects on a vocal | "Voice" on the strip of a vocal track ("Clear", "Gentle", "Radio", "Big hall", "Rap", "Amount") | |
| See the loudness and the true peak of the song; listen in mono | "Finishing meters" right of the master, "Listen in mono" | |
| Lower every track at once when the song is too loud | "Lower all tracks by {db} dB" in the status line | |
| Compare with a song you like | "Reference" and its ▾ in the top band ("Choose a reference…") | |
| Keep a mix under a name, compare it, and go back to it | "Kept mixes ▾", "Track" ▸ "Kept mixes" | |
| Keep a set of mutes and call it up again | "Mute sets ▾", "Track" ▸ "Mute sets" | |
| See the master's sound in 24 bars | "View" ▸ "Show the sound moving" | |

## Automation

| What you can do | Where on the screen | Key |
|---|---|---|
| Add an automation lane | "Ln" on the track head, "+ Add lane ▾", "Write automation" on a parameter | |
| Add, move and delete points | Press the lane, drag a point, double-click a point | Delete |
| Change the shape of a line; insert a shape | Right-click a line ▸ "Line shape"; draw a box, then right-click ▸ "Insert a shape", "Shape rate" | |
| Write by moving a control while playing; go back to the line | "● Write", "Restore" on the lane | |
| Delete a lane | Right-click a lane ▸ "Delete lane" | |
| Fade out the end of the song | "Edit" ▸ "Fade out the end of the song…" | |

## Tempo, time signature, markers, sections, chords and lyrics

| What you can do | Where on the screen | Key |
|---|---|---|
| Type the tempo and the time signature | "Tempo" and "Time sig." in the top band | ↑ ↓ (10 at a time with Shift) |
| Change the tempo or the time signature inside the song | Open "Tempo and time changes" in the arrange and double-click. Right-click ▸ "Ramp to the next point", "Type the time signature…" | |
| Add, move, rename and delete markers | Double-click the "Markers" row, right-click ▸ "Add a marker here" | K, Alt ← →, F2, Delete |
| Loop from a marker to the next | Right-click a marker ▸ "Loop from here to the next marker" | |
| Duplicate a section, delete it and close the gap, or put empty bars before it | Right-click a marker ▸ "Duplicate this section right after it", "Delete this section and close the gap", "Insert space before this…" | |
| Drag sections to move them; give them colors | The "Sections" lane (Alt to copy), right-click ▸ "Color" | |
| Try the song with its sections in another order | "Reorder" ("Try another order", "Use this order") | |
| Write chords, put key changes, read chords from notes | "View" ▸ "Chord lane", right-click the lane ▸ "Write a chord…", "Put a key change…", "Read from notes" | |
| Make a track follow the chords | Right-click a track head ▸ "Follow the chords" | |
| Write lyrics bar by bar; paste many lines at once | "View" ▸ "Lyrics lane", double-click the lane, right-click ▸ "Paste lyrics…" | |
| Show the line being sung large while playing | "View" ▸ "Show the lyrics large while playing" | |

## Plugins

| What you can do | Where on the screen | Key |
|---|---|---|
| Use VST3 and LV2 plugins (LV2 on Ubuntu only) | "Added later" in the shelf | |
| Add places to look for plugins; look again | "Plugin places" in "Sound settings…" ▸ "Advanced settings" ("Add a place…", "Scan again") | |
| Open a plugin's window | "Open window" in the "Parameters" panel, "Windows {count}" in the status line | |
| Keep a plugin with its settings as a favorite | Right-click a plugin ▸ "Keep as a favorite with its settings…" | |
| Load a plugin that stopped again | "Load again" in the shelf | |
| See the plugins that stopped in the scan | "See the {count} that stopped" in the status line | |

## Export and import

| What you can do | Where on the screen | Key |
|---|---|---|
| Export the song to a wav, flac, mp3 or MIDI file | "File" ▸ "Export…" ("Range", "Format") | Ctrl Shift E |
| Export only the loop; export each track to its own file | The loop in "Range", "Each track" ("Master": "Leave out" or "Go through") | |
| Bring the song's loudness to −14 LUFS | "Match for release" in "Loudness" | |
| Write the title, the artist and a picture into the file | "Song info" | |
| Listen to the exported file right away | "Play in the PC's player", "Open folder" in "Exported" | |
| Export each track's audio, the MIDI, the tempo and the lyrics together, for another music app | "File" ▸ "Hand off to another app…" | |
| Pack the song and the audio files it uses into one folder | "File" ▸ "Pack the song…" | |
| Import a MIDI file | "File" ▸ "Import a MIDI file…", or drop a .mid file on the arrange ("Tempo and time signature": "Take them" or "Keep the song's") | |

## The AI link

How to connect an AI app, and what to know before you do, is in "Link to AI" of [README.en.md](README.en.md).

| What you can do | Where on the screen | Key |
|---|---|---|
| Let AI apps use meloet | "Link to AI" in "Sound settings…" ▸ "Advanced settings" | |
| Show the AI what you chose | "Edit" ▸ "Show to the AI…", "Stop showing to the AI" | |
| See how much of the song the AI wrote and how much you did | "File" ▸ "AI help record…" | |
| Hear what the AI proposes and choose what to take | "Take", "Leave" in "An AI's proposals have arrived" | |
| Write a note on how AI was used into the exported files | "Also write the note on the use of AI" in the export | |

## Settings, keys and finding actions by name

| What you can do | Where on the screen | Key |
|---|---|---|
| Choose the output, the inputs and the keyboard | "File" ▸ "Sound settings…" ("Output", "Vocal input", "Keyboard") | Ctrl , |
| Set the buffer, the sample rate and the record format; send MIDI clock (Ubuntu only) | "Sound settings…" ▸ "Advanced settings" | |
| Measure the recording latency and correct it | "Measure latency…" in "Advanced settings" | |
| Export the settings to a file; import them | "Export settings…", "Import settings…" | |
| Look for new versions (on or off) | "Check for updates" in "Advanced settings" | |
| Make the screen 100 % or 125 % | "View" ▸ "Scale", the right end of the status line | Ctrl Alt 1 / Ctrl Alt 2 |
| Change the color theme (6 of them) | "View" ▸ "Theme" | |
| Show the screen in Japanese or English | "View" ▸ "ことば / Language" | |
| Find an action, a track or a marker by name, and run it | "View" ▸ "Find and run by name…" | Ctrl Shift P |
| Set your own keys | In "Help" ▸ "Key list", press a row, then press the new key ("Back to default", "All back to defaults") | |
| Change the size of bands and of the right panel | Drag the border between them. Double-click it to go back | |
| Go back one step, or close | | Esc |
| Go to the menu bar; go to the next button or field | | F10, Tab / Shift Tab |

## Help

| What you can do | Where on the screen | Key |
|---|---|---|
| See and search the list of keys | "Help" ▸ "Key list" ("Search…") | |
| Open this guide in your browser | "Help" ▸ "Open the user guide" | |
| See meloet's version, the licenses and the credits of the sounds | "Help" ▸ "About meloet" | |
| Open the page of a new version | "Open the page" in the status line when a new version is out | |
