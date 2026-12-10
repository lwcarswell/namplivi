# Namplivi

Namplivi is a guitar pedalboard built on Neural Amp Modeler. You control it entirely from the keyboard, with a screen reader. You use it on its own, or as a VST3 plugin in music software.

A NAM model is a `.nam` file that reproduces the sound of a real amp or pedal.

## What you need

- Windows 11 for now, 64-bit, on a processor that supports AVX2 instructions: almost all Intel processors released since 2013 and AMD processors since 2015 do, except some Celeron and Pentium models. Windows 10 should work, but has not been tried.
- An ASIO driver, usually the one that comes with your audio interface. Without an interface, FlexASIO or ASIO4ALL are possible, but not the first choice; they have not been tried with Namplivi.
- A screen reader.

The guitar comes in through the ASIO driver. By default, the sound also goes out through this driver. If your setup calls for it, you can try to send the sound out through a Windows device, headphones for example; this adds latency.

## On a Mac

Namplivi also runs on macOS 11 or later, on a Mac with an Apple Silicon processor, with VoiceOver; Macs with an Intel processor are not supported. No Mac version is published yet: [BUILDING.md](BUILDING.md) explains how to build it. On a Mac, the audio configuration has an input device and an output device, Command takes the place of Ctrl, and the function keys may need the Fn key: the manual's chapter "Namplivi on a Mac" describes it.

## Install

Download the installer: [namplivi_setup.exe](https://github.com/thyhellcat/namplivi/releases/latest/download/namplivi_setup.exe).

The first time you run it, Windows SmartScreen may block the installer. Choose "More info", then "Run anyway".

The installer sets up:

- the application, with a shortcut in the Start menu and, if you choose, on the desktop;
- the VST3 plugin;
- the Microsoft Visual C++ runtime, which it downloads from Microsoft if it is missing.

## Find models and impulse responses

An impulse response is a WAV file that gives the sound the color of a cabinet or a room.

TONE3000 is a free website of models and impulse responses. It requires an account, also free. Ctrl+T opens Namplivi's TONE3000 window: you sign in to your account once, then you search and download. Models go to your models folder, impulse responses to your impulse responses folder.

Any `.nam` or WAV file from elsewhere works too.

## The chain tree

The chain is a tree. The blocks are at the first level, and the sound goes through them from top to bottom. Each block has a check box: checked, the block plays; unchecked, it lets the sound through unchanged. Space checks or unchecks it. A parallel section splits the sound between several lanes: its lanes are at the second level, and their blocks at the third. Sections and lanes also have a check box.

The settings of the selected element are in the pane next to the tree. Tab or Enter on a block goes there, Escape goes back to the block.

Compact settings are another way to show them: a single row, where Left and Right move from one setting to the next, and Up and Down change the value. Ctrl+E, or the "Compact settings" check box in the Options menu, switches between the two views for the whole application. With compact settings, Tab goes to the row.

A block is a NAM model, a boost, a delay, a reverb, a compressor, a noise gate or a convolution, which plays an impulse response. A NAM block can also carry its own impulse response.

The manual describes the rest.

## F1, help on what has the focus

F1 works everywhere: in the main window and in every Namplivi dialog.

One press of F1 speaks the help for the element that has the focus. For a block, it gives its type and its shortcuts. For a setting, it gives its limits, its unit and the keys that change it. For a button, it says what it does.

Two quick presses open this help in a window. It is followed by the list of all commands: for each one, its shortcuts, whether it is available where you are, and what it does. Escape closes the window and puts the focus back where it was.

## The search palette

Ctrl+Shift+P opens the search palette. Type a few words: it finds the commands whose name or help contains them, each with its shortcut. All the words must be found; capital letters and accents do not matter. Down Arrow or Tab goes to the results, Enter runs the chosen command, F1 speaks the help for the selected result, Escape closes the palette. A command that is not available where you are is marked "Unavailable" and does not run.

A first character changes what it searches for:

- `@`: a block in the chain, which the palette selects in the tree;
- `?`: the help of a command, which the palette shows without running the command;
- `#`: a setting of the selected block, where the palette puts the focus.

With no first character, or with `>`, it searches for commands.

## The emergency mute

Feedback, or a model much louder than the previous one, can come out very loud in headphones or speakers. The emergency mute silences the sound with a single key, wherever you are.

Ctrl+Shift+Space cuts the sound at once, even when Namplivi does not have the focus. The mute applies to the local tab and to every plugin instance linked to the open application. Pressing it again brings the sound back.

For 1.5 seconds after the last press, a new press only cuts: key repeat or a hurried second press does not bring the sound back.

## First sound

1. Start Namplivi.
2. F4 opens the audio configuration. Choose the ASIO driver, the input channel of your guitar and the output device, then "Apply".
3. Ctrl+B opens the "Add a block" dialog. The NAM type is already chosen. Choose "OK".
4. Ctrl+M opens the NAM model browser. Choose a model, then "Load".
5. F5 starts the sound. Pressing F5 again stops it.

## In music software

The installer puts the plugin in the Windows VST3 folder. Add the Namplivi effect to a track.

The plugin window has an "Edit in Namplivi" button. It starts the application if it is not open, and opens a tab in it for this track. In this tab, you build the chain as in the local tab. Ctrl+Tab moves from one tab to the other.

The music software starts the audio and manages the devices: F4 and F5 are not used in this tab. The chain is saved with the music software's project.

The application and the plugin must be the same version. The installer sets up both together.

Namplivi has been tried with REAPER. Other software that accepts VST3 plugins should work, but has not been checked.

## Languages

Namplivi speaks seven languages: German, English, Spanish, French, Italian, Japanese and Brazilian Portuguese. It takes the language of Windows, or English if Windows uses another one. The Options, Language submenu changes it at once, and later starts keep it.

## Updates

At startup, Namplivi looks for a newer version and offers it to you if it finds one. Help, Check for updates does the same search at any time. If you accept, Namplivi downloads the version, checks its signature, closes, installs it and restarts.

## Report a problem

Report a problem in the [Issues](https://github.com/thyhellcat/namplivi/issues) of this repository. Attach the `namplivi.log` file: Help, Open the log folder opens its folder, with the file selected.

Do not report a security flaw in a public Issue: follow [SECURITY.md](SECURITY.md).

## License

Namplivi is licensed under AGPL-3.0-or-later: see [LICENSE](LICENSE). The licenses of third-party components are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

## Further reading

- Help, Manual opens the manual. It is also [online](https://thyhellcat.github.io/namplivi/en/).
- [BUILDING.md](BUILDING.md) explains how to build Namplivi.
- [CONTRIBUTING.md](CONTRIBUTING.md) explains how to propose a change.
