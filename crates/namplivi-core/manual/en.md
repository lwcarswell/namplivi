# Namplivi manual

Namplivi is a guitar pedalboard built on Neural Amp Modeler. You control it entirely from the keyboard, with a screen reader. The last chapter gives all the shortcuts.

## Before you start

Namplivi requires 64-bit Windows 11, on a processor that supports AVX2 instructions, an ASIO driver and a screen reader. Windows 10 should work, but has not been tried. You can download the installer from the [releases page](https://github.com/thyhellcat/namplivi/releases/latest).

## The emergency mute

Feedback, or a model much louder than the previous one, can come out very loud in headphones or speakers.

Ctrl+Shift+Space cuts the sound at once, with no fade, even when Namplivi does not have the focus. The mute applies to the local tab and to every plugin instance linked to the application.

Pressing it again brings the sound back. For 1.5 seconds after the last press, a press only cuts: key repeat does not bring the sound back by mistake. F5 also brings the sound back.

## First sound

1. Start Namplivi.
2. F4 opens the audio configuration. Choose the ASIO driver, the input channel of your guitar and the output device, then “Apply”.
3. Ctrl+B opens the “Add a block” dialog. The NAM type is already chosen. Choose “OK”.
4. Ctrl+M opens the NAM model browser. Choose a model, then “Load”.
5. F5 starts the sound. Pressing F5 again stops it.

If nothing comes out, Ctrl+I shows the audio status.

## Finding your way

### The window

The main window holds the chain tree, the settings pane of the selected element, the “Keyboard help” button and the tabs. Tab and Shift+Tab move from one to the next. Enter on a block goes to its settings, Escape goes back to the block.

Alt opens the menu bar. The Applications key or Shift+F10 opens the context menu of the selected element, with three submenus: Block, Edit and Chain.

A command that cannot act where you are is grayed out in the menus. Its shortcut says why it refuses.

### The chain tree

The chain is a tree. The blocks are at the first level, and the sound goes through them from top to bottom. The arrow keys move through the chain; Right and Left expand and collapse a parallel section.

Each block has a check box: checked, the block plays; unchecked, it lets the sound through unchanged. Space checks or unchecks it. Sections and lanes also have a check box.

### F1

F1 works everywhere: in the main window and in every dialog.

One press speaks the help for the element that has the focus: for a block, its type and its shortcuts; for a setting, its limits, its unit and the keys that change it; for a button, what it does.

Two quick presses open this help in a window, followed by the list of all commands, with their shortcuts and whether they are available where you are. Escape closes the window.

### The search palette

Ctrl+Shift+P opens the search palette. Type a few words: it finds the commands whose name or help contains them. All the words must be found; capital letters and accents do not matter. Down or Tab goes to the results, Enter runs the chosen command, F1 speaks its help, Escape closes the palette.

A first character changes what it searches for:

- `@`: a block in the chain, which the palette selects;
- `#`: a setting of the selected block, where the palette puts the focus;
- `?`: the help of a command, without running it;
- `>`, or nothing: the commands.

### Announcements and the Journal

At the Minimal level, the starting one, Namplivi announces failures, audio incidents and the emergency mute. The Normal level also announces the chosen model or impulse response, opening and saving a chain, undo and redo, and starting and stopping the audio. The Options, Announcement level submenu chooses the level.

Ctrl+J opens the Journal: the list of the last 500 events since Namplivi started. Enter opens the text of an event. Escape takes you back to where you were.

## Building a chain

### Add a block

Ctrl+B opens the “Add a block” dialog. Choose the type, then the name, which follows the type as long as you do not change it. The block goes after the selected element, at the end of the selected lane, or at the end of the chain if nothing is selected.

Each effect also has its own direct shortcut, which opens the same dialog with the type already chosen: Ctrl+Shift+O for a boost, Ctrl+Shift+D for a delay, Ctrl+Shift+R for a reverb, Ctrl+Shift+C for a compressor, Ctrl+Shift+G for a noise gate. “Add a convolution…”, in the Chain menu, opens the impulse response browser directly.

### Rename and move

F2 renames the selected element. Two neighboring elements cannot have the same name. When a name is already taken, adding, pasting and duplicating add “(2)”, “(3)”.

Alt+Up and Alt+Down move the element before or after its neighbor.

### Delete, copy, paste

Delete deletes the selected element, without asking: Ctrl+Z brings it back. The focus goes to the next element, otherwise to the previous one, otherwise to the parent.

Ctrl+X cuts, Ctrl+C copies, Ctrl+V pastes, Ctrl+D duplicates. This clipboard belongs to the chain, not to Windows.

A lane cannot be moved, deleted or copied on its own. A section can only be pasted at the first level.

### Undo and redo

Ctrl+Z undoes, Ctrl+Y redoes. Each change to the chain and each change of a setting is one step. A key held down makes a single step. Each tab has its own history.

## NAM models

A NAM model is a `.nam` file that reproduces the sound of a real amp or pedal.

### Choose a model

Ctrl+M, on a NAM block, opens the NAM model browser. It shows the models of the folder and its subfolders. It opens in the last folder read, otherwise in the models folder.

The browser holds, in order:

- the folder, which you can type and then confirm with Enter, and the “Choose a folder…” and “Refresh” buttons;
- the search, which looks for all the typed words in the names of files and folders and in the details of the models, ignoring capital letters and accents;
- the list of models;
- the details of the selected model: its name, its author, its architecture, the expected sample rate, the levels it declares. What the file does not say is “Unknown”;
- the size to load, only for a model that offers several; the most powerful one is chosen in advance;
- the “Preview” and “Listen alone” check boxes;
- the “Open a file…”, “Load” and “Cancel” buttons.

Ctrl+L goes to the folder, Ctrl+F to the search, Ctrl+R reads the folder again. Down, from the search, goes to the list. The arrow keys move through the models without loading them. Enter or “Load” loads the selected model, Escape closes the browser without changing anything.

Ctrl+M on a Boost block turns it into a NAM block, which keeps its gain.

### Preview

“Preview” is checked at the start: the model selected in the list plays at once in place of the block's model. “Listen alone” plays the block without the rest of the chain. Namplivi remembers both choices. A preview goes neither into undo nor into the saved chain.

### A model's sample rate

The chain runs at 48 kHz. A model that declares another sample rate is refused.

A model that does not declare its sample rate asks for your consent before it is loaded at 48 kHz. Namplivi remembers your consent for that file. In the browser, the preview plays it without asking; loading it is what asks.

### Raw or Normalized

The “NAM output mode” setting of a NAM block has two values. Raw plays the model at the level it was recorded at. Normalized brings its perceived loudness to a common level, to compare models.

When you load a model, the block switches to Normalized if the model allows it, unless you chose Raw by hand on this block. Normalized is unavailable when the block has no model, when the model does not declare its perceived loudness, or when the correction would exceed 60 dB.

### A pedal before the amp

If you place a pedal model before an amp model, switch the pedal's block to Raw. In Normalized, its output level changes, and the amp is no longer driven as it would be by the real pedal.

## Impulse responses

An impulse response is a WAV file that gives the sound the color of a cabinet or a room.

Ctrl+R, on a NAM block, opens the impulse response browser. You move through it like the model browser. The chosen response plays after the block's model: it is usually a cabinet. “Listen alone” lets you hear the response behind the block's model, without the rest of the chain; it is grayed out when no model is loaded before the response.

Ctrl+R again on the same block replaces its response; Ctrl+Z brings back the old one. Ctrl+Shift+I removes the response from a NAM block.

A Convolution block plays only an impulse response, for example a room or a reverb. “Add a convolution…”, in the Chain menu, opens the browser, then adds the block under the file's name. Ctrl+R replaces its response; it always keeps one. Its Mix starts at 100 % for a cabinet and at 25 % for a room: Namplivi recognizes a cabinet by the fact that almost all its energy arrives within the first 100 milliseconds.

Namplivi accepts WAV files in 16, 24 or 32-bit PCM or 32-bit float, mono or stereo, from 8 to 192 kHz, of 32 MiB at most and of 20 seconds at most once the silence at the end is removed.

## Block settings

### Change a setting

The settings pane shows a field for each number, a check box for each switch and a list for each choice.

In a field, Up and Down change the value by a small step, Page Up and Page Down by a large step. You can also type a value, the unit optional, then Enter. Space checks a check box. Alt+Down opens a list. Escape takes you back to the block.

A setting that has no effect in the chosen mode is grayed out and keeps its value.

### Compact settings

Compact settings show the block's settings on a single row, in place of the pane. Ctrl+E, or the “Compact settings” check box in the Options menu, switches between the two views for the whole application.

Tab, from the chain, goes to the row. Left and Right choose the setting. Up and Down change the value by a small step, Page Up and Page Down by a large step, Home and End set it to its limits. On a number, Enter opens a field to type the value. Escape takes you back to the block.

### The NAM block

- Input gain: how hard the signal drives the model; more gain gives more saturation.
- Output volume: the block's level after the model and its impulse response, to match it to the other blocks.
- Bass, Middle, Treble: the block's equalizer, always active and with no check box. At 5, they leave the sound as it is.
- NAM output mode: Raw or Normalized.

### Boost

- Type: Clean only raises the level; Treble cuts the low end and Middle brings out the mids, both with a gentle saturation.
- Input gain: how much the boost raises the level, to push what follows it.

### Delay

- Mode: Normal leaves the sound where it is; Ping-pong sends the echoes from one side to the other; Offset delays one side a little more than the other.
- Time: the time between a note and its echo.
- Feedback: the part of each echo that comes back as a new echo; the larger it is, the longer the repeats last.
- Mix: the balance between the original sound and the echoes.
- Width, in Ping-pong and Offset: the separation of the echoes between the two sides.
- First echo on the right, in Ping-pong: the echoes start from the right.
- Spread, in Offset: how much later the echo on one side arrives than the echo on the other; a little widens the echo, more doubles it.
- Right side ahead, in Offset: the echo on the right arrives first.
- Preset: sets the mode, time, feedback and EQ at once for a known sound, such as Slapback or Tape echo; changing one of them makes it Custom settings again.
- Sync to tempo: the time becomes a note value, chosen in Note value. In music software the plugin follows the software's tempo; elsewhere the delay follows its own Tempo.
- Repeats low cut and Repeats high cut: remove the lows and the highs from the echoes, a little more at each repeat, as a tape or an analog delay does.
- Low shelf, Middle band and High shelf: raise or lower the echoes' lows, mids and highs, each with its frequency; the middle band also has its width (Q). At 0 dB a band is off.
- A NAM model on a delay: Ctrl+M, the same shortcut as for a NAM block, sets a model in the delay's loop. The first echo and every repeat pass through it, as through a tape machine or an analog circuit; the original sound never does, and a bypassed delay plays no model. “Remove the delay's loop model”, in the Block menu, takes it off.
- Loop model drive and Loop model level: how hard the echoes drive the model, then their level after it. The model is played back at the level of what goes into it, measured when it loads, so the echoes are never louder than your guitar.
- Delay presets of your own: “Save the delay as a preset…”, in the Block menu, keeps the delay's settings, its tempo sync and its loop model under a name; “Load a delay preset…” sets one on the selected delay, in one undo step.

Your presets are files in Documents/Namplivi/Delay presets: delete or share them from there. A preset's model is set again only if its file is found unchanged; otherwise the delay loads without it and says so. With a loop model, the shortest time is one audio block.

### Reverb

- Type: Digital, Room, Plate or Spring.
- Decay: the length of the reverb.
- High-frequency damping: the stronger it is, the darker the reverb sounds.
- Mix: the balance between the original sound and the reverb.
- Width: how far the reverb spreads to the left and right; the original sound does not move.

### Compressor

The Type chooses between a Pedal compressor, with a few simple settings, and a Studio compressor. Each type keeps its values when you switch to the other.

In Pedal:

- Sustain: how much the compressor evens out the level and holds the notes.
- Attack: Fast catches the start of each note; Slow lets the pick attack through.
- Mix: the balance between the original sound and the compressed sound.
- Level: the output level, to make up for what the compression takes away.

In Studio:

- Preset: Light, Sustain, Squash or Limiter set the threshold, the ratio, the attack, the release and the output gain in one go. Changing one of them by hand switches to Custom settings.
- Threshold: the level above which the compressor turns the sound down.
- Ratio: the strength of the reduction; at 4, 4 dB above the threshold come out as 1 dB.
- Attack: how fast the compressor reacts.
- Release: how fast it lets go.
- Output gain: the level after the compression.
- Mix: the balance between the original sound and the compressed sound.

### Noise gate

- Threshold: the level the signal must reach for the gate to open; below it, the gate closes and silences the noise.
- Release: how fast the gate closes.
- Hold: how long the gate stays open, so as not to cut the end of the notes.
- Range: how much the gate turns the sound down when it is closed.

### Convolution

- Level: the level of the impulse response alone.
- Mix: the balance between the original sound and the response.

## Playing in parallel

A parallel section splits the sound between several lanes, which play at the same time. Its lanes are at the second level of the tree, and their blocks at the third.

Ctrl+Shift+B opens the “Add a block in parallel” dialog. On a block at the first level, it creates a “Parallel” section with two lanes: the original block in the first, the new one in the second. On a lane or a block in a lane, it adds a lane after that one; on a section, a last lane. A section has eight lanes at most, and a lane does not contain a section.

Alt+Left and Alt+Right move a block to the end of the previous or next lane. A lane that is emptied disappears. A section left with one lane gives its blocks back to the chain, if neither the section nor that lane is bypassed or adjusted. All of this is undone in one step.

The settings of a lane:

- Lane volume: its level in the section's mix.
- Pan: at the center, both sides play at full volume; toward one side, the other goes down, until silence at 100 %. From the chain, Ctrl+Shift+Left and Ctrl+Shift+Right move it, Ctrl+Shift+Home puts it back at the center.
- Invert polarity: flips the lane's waveform.
- Mute this lane: silences it without removing it.
- Solo this lane: silences the other lanes of the section.
- Lane delay: shifts its sound in time against the other lanes.

The section's setting, “Compensate latency differences”, checked at the start, delays the fastest lanes so that all of them stay in time.

## Saving and opening a chain

Ctrl+S saves the chain; the first time, Namplivi asks where. Ctrl+Shift+S saves it to another file. Ctrl+O opens a saved chain. Ctrl+N empties the chain. Chain files have the `.namplivi` extension and go by default to `Documents\Namplivi\Projects`.

The file keeps the chain, its names and its settings, and the location of the models and impulse responses, relative to the file's folder when they are on the same drive. It does not contain these files: move the chain and its files together, otherwise it no longer finds them. It does not keep the audio configuration either, which belongs to the computer. At each save, the previous version becomes a `.bak` file.

A damaged file is refused, and the open chain does not change.

Before Ctrl+N, Ctrl+O or closing Namplivi, if the chain has unsaved changes, Namplivi asks whether to save them. In a track's tab, Ctrl+N and Ctrl+O ask nothing: Ctrl+Z undoes. During an update, Namplivi asks nothing: it sets the changes aside and gives them back at the next start.

## TONE3000

TONE3000 is a free website of models and impulse responses. It requires an account, also free. Ctrl+T opens Namplivi's TONE3000 window.

### Sign in

“Sign in to TONE3000” opens your browser; once you are signed in, it sends you back to Namplivi. If that does not work, “Sign in with a code” shows a code to type on TONE3000's sign-in page: “Copy the code” copies it, “Open the sign-in page” copies it and opens the page. Namplivi keeps the sign-in in the Windows Credential Manager. TONE3000, Sign out of TONE3000 forgets it.

### Search

- List: Search, Favorites, Trending, New or My downloads on TONE3000.
- Type: NAM models, Impulse responses or All.
- Gear: check boxes for Amp and cabinet, Amp head, Cabinet, Pedal, Outboard, Acoustic space, Experimental. Space checks, Enter reloads the list. No box checked counts as all.
- Architecture: A2, A1 or Custom.
- Filter, in Search, Favorites and My downloads: some words, then Enter.
- Sort by, in Search only: Relevance, Trending first, Newest or Most downloaded.

The “Tones” list gives the results, and “Tone details” the details of the selected tone: creator, license, number of models, description. Ctrl+D adds the tone to your favorites or removes it.

### Download

Enter opens a tone. Check the models you want with Space, then choose the download button, which says what it will take. A model already downloaded is marked “already downloaded”. Escape cancels a download in progress, then goes back, then closes the window.

Models go to your models folder, impulse responses to your impulse responses folder, each tone in its own folder named “Creator - Title”.

## The plugin in music software

The installer puts the VST3 plugin in the Windows VST3 folder. Add the Namplivi effect to a track in your music software.

The plugin window has an “Edit in Namplivi” button. It starts the application if it is not open, and opens a tab in it for this track. The tab bears the track's name, followed by the name of the music software if it gives one; if the software does not name the track, the tab is called “Instance 1”, “Instance 2”. In this tab, you build the chain as in the local tab.

Ctrl+Tab and Ctrl+Shift+Tab move from one tab to the other, Ctrl+1 to Ctrl+9 go to a tab by its position. Ctrl+F4 closes a track's tab; the local tab does not close.

A track's tab has an “Input mode” setting: Average of both channels, Left only, Right only or Dual mono.

The music software starts the audio and manages the devices: F4 and F5 are not used in this tab. It can automate two of the plugin's settings, Input gain and Output volume. The chain is saved with the music software's project; in this tab, Ctrl+S saves a copy of it to a file.

An instance that is linked to no application has no emergency mute: use the commands of your music software instead.

The application and the plugin must be the same version. The installer sets up both together.

## Application settings

### Audio

F4 opens the audio configuration:

- ASIO driver, and the “Driver control panel…” button, which opens the driver's settings;
- Sample rate in hertz; the chain always runs at 48 kHz and Namplivi converts the other sample rates;
- Requested period in samples;
- Input channel;
- Output device: the outputs of the ASIO driver, or a Windows device, which adds latency;
- Left output channel and Right output channel;
- the “Refresh devices”, “Apply” and “Cancel” buttons.

Namplivi keeps this configuration for the next starts. If the driver disappears, for example when the interface is unplugged, Namplivi reopens it by itself when it comes back.

Ctrl+I opens the “Audio and model status” window: the actual driver, sample rate and period, the total latency, the peak levels, the load, the errors and the model of the selected block. Escape closes it.

Ctrl+L opens the numeric meter of the selected NAM block. “Measure two seconds” measures the levels at Namplivi's input, at the model's input and at the block's output. The audio must be started.

### Language

Namplivi speaks German, English, Spanish, French, Italian, Japanese and Brazilian Portuguese. It takes the language of Windows, or English if Windows uses another one. The Options, Language submenu changes it at once, and Namplivi remembers your choice.

### Folders

Options, Folders… chooses the models folder and the impulse responses folder. By default, they are `Documents\Namplivi\Models` and `Documents\Namplivi\Impulse responses`. Changing folders moves no file.

### Updates

At startup, Namplivi looks for a newer version and offers it to you if it finds one. Help, Check for updates… does the same search at any time. If you accept, Namplivi downloads the version, checks its signature, closes, installs it and restarts.

### Report a problem

Report a problem in Namplivi's [Issues](https://github.com/thyhellcat/namplivi/issues). Attach the `namplivi.log` file: Help, Open the log folder opens its folder, with the file selected. Before you reproduce the problem, check Help, Detailed journal: the file will say more.

## Namplivi on a Mac

Namplivi also runs on macOS 11 or later, on a Mac with an Apple Silicon processor. Macs with an Intel processor are not supported. The sound goes through Core Audio, the speech through VoiceOver.

Elsewhere in this manual, the keys are those of Windows. On a Mac, Command replaces Ctrl and Option replaces Alt; where Command would take a macOS shortcut, Namplivi takes the Control key. The next chapter gives the Mac's keys.

### Audio configuration on a Mac

“Settings…”, in the Namplivi menu, opens the audio configuration, as do <!-- settings-chord-mac --> and F4:

- Input device: the one the guitar comes in on, for example your audio interface. The list shows only the devices that record;
- Output device: the one the sound goes to. Choosing the input sets it to the same device when that device plays; you can choose another one afterwards;
- Sample rate in hertz and Requested period in samples, as on Windows;
- Input channel, among the input device's channels;
- Left output channel and Right output channel, among the output device's channels;
- the “Refresh devices”, “Apply” and “Cancel” buttons.

An output device other than the input one adds latency; Namplivi keeps the two in step. A single interface for input and output gives the shortest latency.

The first time Namplivi opens an input device, macOS asks for access to the microphone. Allow it: without this access, the guitar's sound does not come in.

### Function keys

Namplivi uses the function keys: F1 for help, F2 to rename, F4 for the audio configuration, F5 to start the sound. On most Mac keyboards, these keys first set the brightness, the volume or the playback. Hold the Fn key, or globe, while pressing F1 to get F1.

To stop holding Fn, open System Settings, Keyboard, Keyboard Shortcuts…, Function Keys, and turn on “Use F1, F2, etc. keys as standard function keys”. Fn then gives the brightness and the volume.

## Shortcuts on a Mac

The Mac's keys, menu by menu:

<!-- shortcuts-mac -->

## Shortcuts

<!-- shortcuts -->
