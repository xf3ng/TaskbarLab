<p align="center"><img src="docs/logo.svg" width="112" alt="TaskbarLab"></p>

<h1 align="center">TaskbarLab</h1>

<p align="center"><b>NextGen Taskbar for Windows 11</b></p>

<p align="center">English · <a href="README.zh-Hans.md">简体中文</a> · <a href="README.zh-Hant.md">繁體中文</a></p>

<p align="center"><a href="https://github.com/xf3ng/TaskbarLab/releases/latest"><b>Download the latest version</b></a> · portable, nothing to install</p>

The native Windows 11 taskbar, a generation on: three layouts (native, split and focus), frosted and liquid glass, 3D icons, and festive themes for Christmas and the Lunar New Year. Its context menus, Start and the tray are still those of Windows, and when the program ends everything is as it was.

About 25 MB of memory at rest. It injects nothing into system processes, changes no system files, needs no administrator rights and never goes online.

![Five looks: native, split with frosted glass, focus with liquid glass, Christmas, Goat Year](docs/looks.en.svg)

The pictures on this page are drawings. Only the settings window is a screenshot.

## Features

There are two halves: the **taskbar** is the ground, and the **icons** stand on it. Their settings do not depend on each other and can be combined freely.

### Taskbar

- Which edge the taskbar is at, and whether icons are centred, is up to the settings of Windows. The program follows
- **Layout: Native / Split / Focus**: native is the whole bar. Split cuts it into the widgets, the apps and the tray and keeps only what is used. Focus is the same without the frames beside the apps: the weather and the tray lie on the wallpaper itself, and their glass only comes with the pointer. With all three materials, and it goes along when the wallpaper becomes another picture, a plain colour, a slide show or Spotlight
- **Material: Native / Frosted / Liquid**
  - Liquid glass shows the wallpaper, bent and lit at the edges, with a trace of white in the light mode of Windows and of smoke in the dark one. The text and signs of the widgets and the tray are those of Windows, in black or white depending on how light the glass is there
  - Frosted glass keeps only the colours of the wallpaper. Widgets, apps and tray lie in a capsule each. Text follows the light or dark mode of Windows and can be read over any wallpaper
- **Festive themes**
  - Christmas: snow along the upper edge, frost in the glass, a hat on the Start button. Snow lies on the icons of apps that are not in use. It shakes under the pointer, falls off when the app is opened, and gathers again later. Task View is three firs under the snow, whose lights blink under the pointer
  - Goat Year (Lunar New Year): a fine line of gold that ends in clouds, warm glass, and a lantern beside the widgets that is lit after dark, sways as the weather there has it, and flares up when you click it. A string of firecrackers, another one for every app, hangs on the icons of apps that run but are not in front. It sways with the wind and the pointer, its fuse burns while the pointer rests on it, and when you switch to the app it goes off from below, one by one and without a sound, and leaves scraps of paper at the foot of the icon for a moment
- **Falling**: snowflakes, or petals and leaf gold

### Icons

- **Icons: Flat / 3D**: 3D takes the icon of every app, gives it thickness and light, and tilts it towards the pointer. Badges stay

  ![Icons: flat, with thickness, jumping under the pointer, giving way when pressed](docs/icons.en.svg)

- **Motion**: icons jump under the pointer and give way when pressed. Pace and height need no setting: they follow the pointer. Move slowly and an icon jumps all the way, rush past and it stays still
- **Search and Task View**: a magnifying glass goes with the pointer along the text of the search box and makes it larger; the windows of Task View fan out under the pointer and lie side by side while it is open
- **Drag to snap**: pull an icon from the taskbar to a side or a corner of the screen, and its window snaps there. An app that is not running is started and put there. Drop it on the taskbar or press Esc to cancel. Windows that run as administrator cannot be moved
- **Quick tiles**: once switched on in the settings, a click on the six dots beside the apps, or Ctrl+Alt+Q, lets six tiles grow out of the taskbar: the IP address (a click copies it), the space left on the drive of Windows, the program that takes the most memory, AppData, temp files and startup apps. With the keyboard use 1 to 6, or the arrows and Enter; Esc closes them. While they are closed nothing is looked up, and nothing is ever sent. Only on the main screen with a taskbar that lies; the dots are there in the split layout, in the long one use the keys or the tray menu
- **App in use: Native / Merged**
  - Native: the marks of Windows as they are
  - Merged: the icon of the app in front stands on a tab that comes down from its window. Other running apps have a grey dot. Under the pointer a tab slides out, with a second one behind it when the app has more than one window
  - Messages and the progress of a copy light up in either case

  ![App in use: native on the left, merged on the right](docs/states.en.svg)

### More

- **Other screens**: taskbars on other screens look the same. Which apps, widgets and clock they show is up to Windows
- **Settings**: click the icon in the tray. Changes work at once
- **Simple settings**: a little picture shows the taskbar with all that is chosen, and the real one changes with every click. Layout and material come first, the rest is a line each, and what is seldom wanted is behind **More**. Drag an edge of the window to make it larger or smaller
- **Effects as set in Windows**: with **Animation effects** off everything is in its place at once and only fades, nothing swings or falls. With **Transparency effects** off the material is that of Windows. What you chose is kept and comes back with the switch
- **Defaults**: at the first start everything looks as Windows has it. What you change lasts until the program ends. To have it at every start, click **Keep** at the foot of the settings; **Undo** goes back to what was kept. **Restore** behind **More** brings back the look of Windows
- **Language**: simplified Chinese, traditional Chinese and English. By default that of Windows

  <img src="docs/settings.en.png" width="340" alt="The settings window">

## Requirements

| | |
|---|---|
| System | Windows 11, 64 bit (x64). Only tested on 26H2 (26300.10251) |
| Graphics | Direct3D 11, integrated graphics are enough |
| Rights | An ordinary user |
| Dependencies | None |

The program is not signed. SmartScreen may warn at the first start, and security software may block it. On a computer of your company, ask IT first.

## Start and remove

There is nothing to install.

1. Download `TaskbarLab-…-portable.zip` from [Releases](https://github.com/xf3ng/TaskbarLab/releases) and unpack it to a folder where it can stay, for example `%USERPROFILE%\TaskbarLab`
2. Run `taskbar-lab.exe`. At the first start the settings open. Later, click the icon in the tray; Windows keeps new icons behind “^” at first, and you can drag it out
3. To have it at every sign-in, switch on **Start with Windows** in the settings. When you move the folder, switch it on again
4. To update, quit the program and put the new files over the old ones. Your settings stay
5. To remove it, switch **Start with Windows** off, choose **Quit** and delete the folder. The settings and the log are in it, and nothing else is left

If you used the `install.cmd` of an older version, run `%USERPROFILE%\TaskbarLab\uninstall.cmd` first.

If a part of the taskbar is missing after the program ended unexpectedly, run `taskbar-lab.exe restore`, or restart Windows Explorer in the Task Manager.

## Build from source

You need Rust 1.88 or newer.

**With the Visual Studio C++ build tools** (not tested yet):

```powershell
cargo build --release
```

**Without Visual Studio**, with the GNU toolchain and Git Bash:

```bash
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
rustup default stable-x86_64-pc-windows-gnu
bash build.sh
```

`build.sh` first compiles `tools/dlltool.rs`: the dlltool that comes with the GNU toolchain of Rust lacks an assembler, and this small program makes the import libraries with `lld-link` instead.

## Command line

| Command | |
|---|---|
| `taskbar-lab` | Start, or open the settings when it runs already |
| `taskbar-lab stop` | End and give the taskbar back |
| `taskbar-lab restore` | Only give the taskbar its shape back |
| `taskbar-lab read` | List the buttons of the taskbar |
| `taskbar-lab windows` | List which window belongs to which button |
| `taskbar-lab place <app> <0-5>` | For tests: put an app on a half (0, 1) or a corner (2 to 5) |
| `taskbar-lab both 20` | For tests: end by itself after 20 seconds |

The defaults are in `settings.ini` next to the program. `session.ini` holds what was changed since the start and is only used after a crash.

## How it works

- The places of the native buttons are read with UI Automation. `SetWindowRgn` cuts away the empty parts
- Everything is drawn on a click-through window owned by the taskbar, with Windows Composition. Every click goes to the native taskbar below. An icon you drag is moved by Windows; ours goes along at once and takes the order of Windows when it is let go
- While the pointer is near a taskbar, Windows tells the program where the button of the mouse goes down and up (raw input, of the mouse only). Nothing is held back or changed, and no keys are read
- While glass covers all of it, the native taskbar is made invisible, but keeps its place and takes the clicks. A small second process waits for the first one to end and then restores the taskbar, whatever the reason, “End process tree” in the Task Manager included. A program that hangs is ended after about 20 seconds
- No screenshots in a loop: notifications of Windows tell when something has changed
- One process looks after the taskbars of all screens, with a thread for each

| Part | Files in `src/` |
|---|---|
| The bar: layout, glass, what lies on it | `taskbar/` |
| The icons: pictures, motion, state, snow and firecrackers | `icons/` |
| What Windows itself puts there: search, Task View, widgets | `items/` |
| The quick tiles: what they say, how they look | `tiles/` |
| Themes and what falls | `theme/` |
| Reading the native taskbar, one file for each thing on it: `row.rs`, `badge.rs`, `tray.rs`; cutting and restoring it: `shape.rs` | `system/` |
| The settings window, the tray menu, languages (`words.rs`) | `settings/` |
| The main loop, the pointer, other screens, the guard | `session/` |
| The window and the drawing tools | `overlay.rs`, `canvas.rs` |

**A new theme** is an entry in `THEMES` in `src/theme/mod.rs`; what the magnifying glass and the windows of Task View wear is in `src/theme/gear.rs`. **A new language** is another field of `T` in `src/settings/words.rs`; the compiler then shows every text that is missing. The drawings on this page are made by `node tools/pictures.js docs`.

## Memory and graphics load

About 25 MB of memory at rest with one screen, and about 10 MB more while the settings are open. Pictures are handed to Windows without loading the driver of the graphics card, which alone would take more than the whole program.

The program itself needs next to nothing. What falls makes Windows draw the desktop again at every step, which counts for the “Desktop Window Manager”. It is limited to about 10 steps a second and stops in full screen, on the lock screen and after a minute without input. Set **Falling** to **Off** to save that.

## Log

`taskbar-lab.log` next to the program tells when it started and ended and why, changes of the taskbar and the settings, and errors. The menu in the tray opens it. It is at most 256 KB, and only the last two are kept. There are no window titles, file names or names of programs you opened in it. Please attach it when you report a problem.

After a crash the taskbar is restored first, and then the program starts again, at most three times in a row.

## Privacy

The program looks at the taskbar itself, for colours and badges, and not at your windows. For glass it also takes a picture of the desktop, wallpaper and icons, and keeps only the strip behind the taskbar. Of the mouse it only uses where the pointer is and whether its left button is down. None of it is written to disk or sent anywhere.

## Known limits

- Glass shows the wallpaper, not a window behind the taskbar, and does not follow a live wallpaper
- With everything native, icons and marks are drawn by Windows and the program changes nothing
- When a window does not touch the taskbar, a merged tab has nothing to join. Windows with colourful frames can differ a little from their tab
- After a change of the size or place of the taskbar or of the display scaling it takes 1.5 to 3 seconds until everything is back
- With a taskbar that hides itself, the look comes when it is first shown
- At the left or right edge themes have no snow or gold along the bar, and nothing falls
- Badges, flashing and progress are recognized in the picture of the taskbar. A few apps may be read wrong
- With the native material the taskbar may flash once when Task View opens or closes
- Not tested yet: ARM64, running for days, recovery from a hang, the search box with small taskbar buttons, themes at the top or the sides
- It relies on how the taskbar of Windows 11 is built. A new version of Windows may need changes

## License

[MIT](LICENSE). Third-party components are listed in [THIRD-PARTY.txt](THIRD-PARTY.txt). The icons of apps belong to their owners. The program reads them from your computer and does not come with any.
