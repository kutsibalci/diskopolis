<div align="center">

# Diskopolis

**Fly through your disk as a 3D city.**
Folders are districts, files are buildings, and the tallest tower is the file that fills your disk the most.

[Features](#features) · [Download](#download) · [Controls](#controls) · [Privacy](#privacy) · [License](#license) · [Türkçe](README.tr.md)

[![CI](../../actions/workflows/ci.yml/badge.svg)](../../actions/workflows/ci.yml)

![A flight around the demo city at night](docs/flight.gif)

</div>

A list of folder sizes gives you numbers. A city gives you the shape: the lone skyscraper that is a forgotten virtual machine, the endless low suburb of phone photos, the green sprawl of `node_modules`. You notice things, click them, and tidy up.

Written in Rust. One small program for Windows, macOS and Linux, in English and Turkish.

## Features

### See where the space went

- **A building's volume is its size.** A file twice as large is a building twice as big.
- **Colour is type.** Video, photos, music, documents, archives, code, games, disk images, data. Click a type to light up only those files.
- **Walk in.** Double-click a district to make that folder the whole city. Street signs tell you where you are.
- **Tallest towers.** The ten largest files, one click away. The camera flies there and finds an angle with a clear view.
- **Night, dusk and day**, with lit windows, traffic, and the skyline mirrored in the water.

![Diskopolis with a virtual machine selected](docs/app.png)

### What grew?

"I had 80 GB free last month. Where did it go?" Diskopolis remembers every scan and shows the difference:

- **Green with a crane:** new since then
- **Amber storeys:** what was added on top of a file that grew
- **Blue:** smaller than before
- **Fenced red plots:** something stood here and is gone

Compare with any earlier scan, not just the last one.

![New buildings in green, grown ones in amber, everything else dark](docs/changes.png)

### Find anything

Press `Ctrl+F` and type. Matching buildings light up, the rest of the city goes dark.

| Type | Finds |
|---|---|
| `holiday` | names with that word, whatever the case or accents (`odev` finds `Ödev`) |
| `.mp4 >1gb` | videos over 1 GB |
| `>500mb <2gb` | files between two sizes |

### Tidy up without regret

- Put buildings on the **demolition list**, see how much they add up to, and send them all off with one confirmation.
- Files only ever go to the **recycle bin**. You can bring them back until you empty it.
- System folders, installed programs and your main personal folders are **off limits**.

![Two towers marked in red on the demolition list](docs/demolition.png)

### Disk report

A poster of your city to share: its nickname, how much it grew, your busiest year, what is gathering dust, and how many documents claim to be "final". File names stay off the poster unless you tick the box.

<img src="docs/report.png" width="380" alt="A disk report poster titled Arcade Metropolis">

## Download

From [Releases](../../releases):

| System | File |
|---|---|
| **Windows** | `diskopolis-setup.exe` installs it with shortcuts in the Start menu and on the desktop, and adds *Explore in Diskopolis* to the right-click menu of folders and drives. No administrator rights needed; every extra can be unticked. |
| Windows, portable | `diskopolis-windows-x64.zip`: unpack and run |
| macOS | `diskopolis-macos-arm64.tar.gz` for Apple silicon, `diskopolis-macos-x64.tar.gz` for Intel |
| Linux | `diskopolis-linux-x64.tar.gz` |

The programs are not code-signed, so Windows SmartScreen and macOS Gatekeeper ask before the first start.

No disk handy? The welcome screen has a **demo city** where nothing is real and everything may be demolished.

### Build it yourself

With [Rust](https://rustup.rs) 1.95 or newer:

```sh
cargo run --release              # choose a folder in the window
cargo run --release -- --demo    # the demo city
cargo run --release -- D:\Games  # scan this folder right away
```

It needs OpenGL 3.3. On Linux, moving files to the trash uses `gio`, which is part of GLib.

## Controls

| | |
|---|---|
| Drag | rotate |
| Right-drag, or `W` `A` `S` `D` | move |
| Wheel, or `+` `-` | zoom towards the pointer |
| Click | what is this building? |
| Double-click | enter a district, or fly to a file |
| `Ctrl+F` | search |
| `X` | put on the demolition list, or take off again |
| `Del` | move to the recycle bin (asks first) |
| `Backspace` | parent folder |
| `F5` | scan again |
| `N` | night, day, dusk |
| `T` | traffic on or off |
| `Home` | overview |
| `F1` | this list, inside the program |

`diskopolis --help` lists the options for making pictures from the command line.

## Privacy

No account, no telemetry, no network access. The scanner reads names, sizes and dates. It never opens your files.

For *What grew?*, a small summary of each scan stays on your computer: names and sizes of everything from 1 MB up. You can delete it from the same panel. It lives in

- Windows: `%LOCALAPPDATA%\Diskopolis\history`
- macOS: `~/Library/Application Support/Diskopolis/history`
- Linux: `~/.local/share/diskopolis/history`

Your language, time of day and window size are kept in `settings.txt` next to it.

## Good to know

- Links and junctions are not followed. Files that OneDrive and similar services keep only in the cloud count as zero.
- On Windows, a file with several hard links is counted once per link, so `C:\Windows` looks larger than it is. Linux and macOS count it once.
- "Last opened" is what the file system reports. Many systems update it lazily.
- In a folder with more than 300 files, the smallest ones share one building, and search does not look inside it.

## How it works

| File | Job |
|---|---|
| `src/scan.rs`, `src/tree.rs` | parallel scan with rayon, stored as one flat array |
| `src/layout.rs` | squarified treemap with streets; decides which folders to open |
| `src/history.rs` | scan summaries and the comparison between two of them |
| `src/find.rs` | search |
| `src/town.rs` | the folder on screen and what you did to it |
| `src/scene.rs` | camera, picking, time of day, buildings, cranes, cars |
| `src/render.rs`, `src/shaders/` | OpenGL: shadows, reflections, bloom |
| `src/app.rs`, `src/theme.rs` | the window, built with egui |
| `src/report.rs` | the poster |
| `src/settings.rs` | what is remembered between two starts |
| `src/os.rs` | drives, file manager, recycle bin and its safety rules |
| `installer/` | the Windows installer and its test |

## Contributing

Ideas and pull requests are welcome. On the wish list:

- walk through the streets at eye level
- link duplicate files with a skybridge
- fade buildings nobody has opened for years
- record the flight as a video
- more languages (`src/i18n.rs`; every text sits next to its translation)

Please run `cargo fmt`, `cargo clippy --all-targets` and `cargo test` first. Contributions are accepted under the license below.

## License

Copyright © 2026 Hüseyin Kutsi Balcı and contributors. Free software under the [GNU General Public License v3.0 or later](LICENSE).

In short: use it, study it, change it and share it. If you pass on a copy or a changed version, you must keep the copyright notices, say what you changed, and make your source code available under the same license. It cannot be turned into a closed-source product. The full license text is what counts.

If you publish your own version, please give it its own name and icon so people can tell the two apart.

The bundled [Barlow](https://github.com/jpt/barlow) typeface is under the [SIL Open Font License](assets/fonts/OFL.txt).
