# vpxtool

Cross-platform utility for the vpinball ecosystem

Join [#vpxtool on "Virtual Pinball Chat" discord](https://discord.gg/ugFR9tCf2p) for support and questions.

## Install

Download the latest release for your operating system at https://github.com/francisdb/vpxtool/releases, extract it and
if wanted copy or symlink the binary to `$HOME/bin` to put in on your path

### macOS

After extracting the archive you will have to remove the quarantine flag through
`System Settings / Privacy & Security / Allow Anyway button` or on the command line as shown below.

```
xattr -d com.apple.quarantine vpxtool
```

### Homebrew

@gitfool set up a homebrew tap for vpxtool, with installation instructions in its repository:

https://github.com/gitfool/homebrew-vpinball

### Using cargo

If you have [cargo](https://doc.rust-lang.org/cargo/getting-started/installation.html) installed you can install
vpxtool with the following command:

```
cargo install vpxtool
```

## Usage

### Command Line Interface (CLI)

Show help

```shell
> vpxtool --help
```

```
Vpxtool v0.35.1

Terminal based frontend and utilities for Visual Pinball

Usage: vpxtool [OPTIONS] [COMMAND]

Commands:
  info         Vpx table info related commands
  table        Vpx table level commands
  diff         Prints out a diff between the vbs in the vpx and the sidecar vbs
  frontend     Text based frontend for launching vpx files
  index        Indexes a directory of vpx files
  capture      Capture a playfield screenshot using vpinball
  script       Vpx script code related commands
  ls           Show the vpx file contents
  extract      Extracts a vpx file
  extractvbs   Extracts the script from a vpx file
  importvbs    Imports the vbs next to it into a vpx file
  verify       Verify the structure of a vpx file
  audit        Reports consistency problems in a vpx file
  optimize     Shrinks and repairs a vpx file
  lock         Lock a vpx file, preventing edits in vpinball
  unlock       Unlock a vpx file
  lock-status  Show the lock state of a vpx file
  b2s          Handle DirectB2S/B2S-Pro backglass files (.directb2s/.b2spro)
  convert      Converts a vpx file to a table pack, or a table pack to a vpx file
  assemble     Assembles a vpx file
  patch        Applies a VPURemix System patch to a table
  new          Creates a minimal empty new vpx file
  config       Vpxtool related config file
  images       Vpx image related commands
  sounds       Vpx sound related commands
  collections  Vpx collection related commands
  materials    Vpx material related commands
  gameitems    Vpx gameitem (table element) related commands
  gamedata     Vpx gamedata related commands
  dipswitches  NVRAM file DIP switch related commands
  nvram        PinMAME NVRAM related commands
  scores       Table high-score related commands
  romname      Prints the PinMAME ROM name from a vpx file
  export       Export a vpx table to obj, gltf or glb, or to a vpxz mobile archive
  help         Print this message or the help of the given subcommand(s)

Options:
  -v, --verbose  Enable verbose logging
  -h, --help     Print help
  -V, --version  Print version
```

Show help for a specific command

```shell
> vpxtool frontend --help
Text based frontend for launching vpx files

Usage: vpxtool frontend [OPTIONS]

Options:
  -r, --recursive              Recursively index subdirectories
  -v, --verbose                Enable verbose logging
      --max-depth <MAX_DEPTH>  Maximum directory depth to scan when indexing tables
  -h, --help                   Print help
```

### Extracting part of a table

`extract` writes the whole table as a directory of JSON, script, image, sound and mesh files. To get only some
of them, filter on the paths that `ls` prints, relative to the output directory. A `*` does not cross a
directory separator, so `gameitems/*.json` is the game item files and `*.json` the top level index files.

```shell
# only the game data
vpxtool extract --only gamedata.json table.vpx
# the script and every game item, but no meshes
vpxtool extract --only script.vbs --only 'gameitems/*.json' table.vpx
# everything except the image and sound files; their index files are still written
vpxtool extract --no-media table.vpx
```

Files that are filtered out are not produced at all, so extracting only the JSON of a large table takes
milliseconds. A partial directory cannot be assembled back into a table.

### Table packs

vpinball can also store a table as a pack: JSON documents and the assets in their own formats, as a `.vpz` zip
archive or as a folder. `convert` turns a vpx file into a pack and back, the way vpinball saves them; the output is a
vpx file for a `.vpx` name, a zip archive for a `.vpz` name and a folder otherwise.

```shell
vpxtool convert table.vpx              # -> table.vpz
vpxtool convert table.vpz "Table 1.5"  # -> a pack folder
vpxtool convert "Table 1.5"            # -> Table 1.5.vpx
```

`audit` and `info show` also take a pack, and the frontend indexes and launches packs, see below.

### Verifying a table

`verify` checks the signature (MAC) vpinball stores in a table against its content. `--json` prints the stored and the
computed MAC of each file, for scripting:

```shell
vpxtool verify --json table.vpx
```

### Shrinking a table

`optimize` applies the lossless fixes from the `vpin` library and rewrites the table in one go, which also compacts the file: unused embedded fonts are dropped, and bitmap, png and tga images are re-encoded as lossless webp where that is smaller. Images the script hands to FlexDMD are left alone. Sounds with the legacy `* Backglass Output *` path, which vpinball 10.8.1 fails to load, get the sound name with `.wav` as path. It prints what changed with the bytes saved and what was left alone and why; `--dry-run` reports without writing.

`--mono` downmixes stereo playfield sounds to the mono vpinball 10.8.1 and later play them as, exactly as vpinball does it, and `--flac` re-encodes PCM WAV sounds as lossless FLAC. Both are opt-in: vpinball 10.8.0 plays stereo playfield sounds in stereo in its two speaker mode and does not decode FLAC.

`--opus` re-encodes lossless sounds (PCM WAV, and FLAC) as Ogg Opus instead of FLAC, at up to 64 kb/s for mono and 96 kb/s for stereo, less for 22 and 11 kHz sounds: lossy, but it sounds the same and is far smaller. Only vpinball builds made after [vpinball/vpinball#4315](https://github.com/vpinball/vpinball/pull/4315) play Opus; every earlier version, released ones included, plays the table without those sounds. Keep the original for other setups, `--backup` does that.

`--max-image-size` scales every image with a side over that many pixels down to fit, keeping the aspect ratio, for phones and other devices with a texture size limit; without a value it takes 1536, vpinball's mobile default. vpinball does the same on load for images over its "Maximum texture dimension" video setting (1536 by default on mobile), so the table stores what such a device shows anyway, resampled once with a better filter, and no longer carries the pixels the device throws away: the file is smaller, loads faster and needs less memory. It is lossy, a jpeg is re-encoded, so keep the original for other setups. Images FlexDMD draws, color grade LUTs and images whose smaller encoding would not be smaller are left alone and reported.

```shell
vpxtool optimize table.vpx
vpxtool optimize --dry-run table.vpx
vpxtool optimize --mono --flac table.vpx
vpxtool optimize --backup --mono --opus table.vpx
vpxtool optimize table.vpx --max-image-size
vpxtool optimize --max-image-size=768 table.vpx
```

`audit` reports the findings these fixes act on, next to everything else it checks.

### Backglass files (B2S)

`b2s` handles the backglass files of Visual Pinball: `.directb2s` (DirectB2S) and `.b2spro` (B2S-Pro). Both are XML with the images stored base64-encoded and a `<DMD>` element describing the DMD punch-out.

`b2s extract` writes the embedded images (backglass, DMD, thumbnail, ...) next to the file in a `<file>.extracted` folder, with the extension taken from the real format of the payload.

```shell
vpxtool b2s extract "table.directb2s"
vpxtool b2s extract -o images/ "table.b2spro"
vpxtool b2s extract backglass-folder/   # every .directb2s/.b2spro in the folder
```

Accepts files, folders (all `.directb2s`/`.b2spro` inside), or a mix; `b2s import` takes the same.

With `--markdmd` the DMD rectangle the file *already stores* is drawn onto the matching exported image - a bright box, the word `DMD`, and any fully transparent pixels inside it painted chroma-key green. `Target="Backglass"` marks the `BackglassImage`, `Target="ScoreView"` marks the `DMDImage`. The rectangle is read from the file's `<DMD Target=".." X=".." Y=".." W=".." H=".."/>` element (written by `b2s stampdmd`), never guessed - a native file that carries no such tag extracts untouched, so `--markdmd` is a way to eyeball the stamped position.

```shell
vpxtool b2s extract --markdmd "stamped-table.directb2s"   # backglass with the DMD box marked
```

`b2s stampdmd` writes the `<DMD Target=".." X=".." Y=".." W=".." H=".." GlassRoughness=".."/>` element into the backglass files, so B2S renders the rom's DMD in the right window. `Target` is `Backglass` when the file has a grill strip (the classic punch-out in the backglass) and `ScoreView` when it carries a `DMDImage` (the FullDMD canvas); a file with both gets both elements, in one `<Displays>` block. The rectangle is detected from the file itself by locating the DMD window of the grill strip in the embedded backglass image; when no window is found, the position configured for the table's rom (the `cGameName` from the table script, sidecar `.vbs` first) in `DmdDevice.ini` is mapped into the backglass image. The files are edited in place and the base64 payloads are copied through untouched, so only the DMD element changes; a `.bak` copy is kept unless `--no-backup`. Without `--write` this is a dry run. The path can be a folder tree, one `.vpx` or one `.directb2s`/`.b2spro`; the partner file of a matching name is found next to it. A file that already carries a `<DMD>` tag is the marker of a finished backglass - authored by a B2S editor or stamped by an earlier run - and is left alone; `--force` overwrites it.

```sh
vpxtool b2s import <FILE> [-d DIR]   # put the images of a `b2s extract` folder back into the file
```

`b2s import` is the counterpart of `b2s extract`: every image of the folder whose name is an element name (`backglassimage.png`, `dmdimage.png`, ...) replaces the base64 payload of that element, written back in the exact form the B2S editors use (base64, 76-char lines, `&#xD;&#xA;` line ends). Only the payload between the `Value=` quotes is rewritten, the rest of the file stays byte-identical, and a `.bak` copy is kept unless `--no-backup` - an extract followed by an import restores the file byte for byte.

```shell
vpxtool b2s stampdmd tables/            # dry run over a folder tree
vpxtool b2s stampdmd --write tables/    # write the files
vpxtool b2s stampdmd "table.directb2s"  # one backglass, table found next to it
vpxtool b2s stampdmd --method ini --ini DmdDevice.ini tables/
vpxtool b2s stampdmd --ini-target scoreview tables/   # the ini windows sit on the FullDMD screen
```

`--json out.json` writes the collected data of every table for analysis. Every
rectangle in it is one `"x,y,w,h"` string in the **same** space - backglass
image pixels - so the values can be compared directly: `hole_backglass`,
`ini_in_image`, `chosen`, `existing_tags`. The one foreign-space source, the raw
`DmdDevice.ini` window in desktop pixels, is written as `ini_px` with the
converted value in parentheses:
`"4463,2379,1311,408 (608,2042,1280,350)"` - the same window in the comparable
space, so the ini's answer can be put next to the detected one.

`b2s wizard <TABLES>` calibrates the ini method on your machine. Mapping the
desktop coordinates of `DmdDevice.ini` into the backglass image needs the
backglass monitor rectangle - where the backglass screen sits on the desktop.
No file knows that: it is Windows display placement, negative coordinates
included. The wizard starts from the default arrangement (backglass right of
the playfield, x0 = playfield width, y0 = 0), asks for the
**scaling of the backglass monitor** and then for the size and position **as
the Windows display settings show them**. The conversion into the space of
the ini coordinates, where the B2S server, vpinmame and DmdDevice.ini live,
is measured from 121 real tables on a mixed-scaling cabinet:
**the size goes in as it stands, the position gets multiplied by the
scaling** - a 2560x2880 backglass at 150%, right of a 2560 wide playfield,
is the monitor 2560x2880 at x 3840 in the ini's space. A 100% setup answers
what it sees, unchanged. The wizard shows the numbers you typed
(`2560,0,2560x2880`) and keeps the ini's space (`3840,0,2560x2880`) beside
it; the config stores the ini's space, because that is what the ini lives
in. Anything fishy with the answers is asked about:
values out of range, answers that disagree with `ScreenRes.txt`, an ini with
two sections, and - the strongest check - the ini's own DMD windows: with
the right monitor almost all of them fit inside it, with a wrong one almost
none do, and a majority falling outside is reported before the scan. When
the scan starts, all answers are saved to the config
(`b2s_dmddevice_ini`, `b2s_screenres`, `b2s_playfield_width`, `b2s_scaling`,
`b2s_ini_target`) and are the
defaults of the next run. Step 2 also asks which window the ini's DMD
rectangles sit on: `backglass` (the classic grill cut-out) or `scoreview` (the
FullDMD screen over the `DMDImage`). The wizard **guesses it from the
numbers**: the ScoreView window is the `ScreenRes.txt` DMD area, a small
rectangle on the backglass monitor - if (almost) all of the ini's DMD windows
fit inside that rectangle they can only sit on the FullDMD screen, if they
are scattered past it they sit on the backglass; the verdict is printed and
becomes the default of the question. A `scoreview` answer maps the ini windows
through the DMD area. Then
*verifies* the candidate against your own tables: on every table with both a
detected DMD window and an ini section, the median offset of the mapped ini
rect to the detected window says where the candidate is wrong, and the
wizard corrects it. A median of a few pixels over dozens of tables means the
geometry is right; the wizard shows the numbers, and writes the rectangle to
the config key `b2s_backglass_monitor`. `b2s_backglass_monitor` is in the coordinate space of `DmdDevice.ini`: the
size is the resolution the display settings show, the position is the
placement multiplied by the backglass scaling (x 2560 at 150% is x 3840).
Measured on a mixed cabinet: playfield 2560x1440 at 100%, backglass 2560x2880
at 150% at x 2560 -> `3840,0,2560,2880`, and the ini windows land within a
few px of the painted DMD windows on 121 tables. The wizard is the safe
route on a machine with scaling; `--monitor` takes the same numbers it
writes.

`--monitor` overrides it per run; `--yes` accepts
the findings without asking.

```shell
vpxtool b2s wizard tables/
```

See [src/b2s/DESIGN.md](src/b2s/DESIGN.md) for how the detection works.

### Logging

To get more information about what vpxtool is doing, you can set the `-v` flag to increase verbosity.

```shell
vpxtool -v extract test.vpx
```

You can also set the log level using the RUST_LOG environment variable. For example to get debug output:

```shell
RUST_LOG=debug vpxtool extract test.vpx
```

### High scores

Show the high-score entries stored for a table:

```shell
vpxtool scores show /path/to/table.vpx
```

Works with PinMAME tables (resolved through pinmame-nvram maps) as well as rom-less tables backed by `VPReg.ini`, GLF `<cGameName>_glf.ini` sidecars, or Black's-style `user/*.txt` EM hiscore files. Use `--format tsv` for scripting or `--format pinemhi` for a PINemHi-like layout.

### Text UI Frontend

Vpxtool can act as a frontend for launching vpx files. It will index a directory of vpx files and then present a menu to
launch them. Table packs, a `.vpz` file or a folder with a vpinball pack `manifest.json`, are indexed and launched too;
they need a vpinball version that loads packs, and the menu only offers the actions that do not read the vpx file
itself.

```
> vpxtool frontend
```

![Frontend](docs/frontend.png)

Every launch from the frontend is appended to a play log in the platform data directory
(`~/.local/share/vpxtool/play_log.jsonl` on Linux). The "Recently played" and "Most played" entries
in the main menu are built from it; runs shorter than 30 seconds are kept in the log but do not count
as a play.

Press `/` in the table lists or a table's menu to jump to a new search. Esc and `q` go back; going back from a table opened in the search, or quitting vpinball after launching it, returns to the search as you left it.

## Configuration

A configuration file will be written to store among others the Visual Pinball executable location. The config file is
using the [TOML](https://toml.io) format.

When launching the frontend for the first time, it will help you to set up the required settings.

The config file is stored in the default config location for your operating system:

* Linux: `$XDG_CONFIG_HOME/vpxtool/vpxtool.cfg` or `$HOME/.config/vpxtool/vpxtool.cfg`
* macOS: `$HOME/Library/Application Support/vpxtool/vpxtool.cfg`
* Windows: `C:\Users\<user>\AppData\Roaming\vpxtool\vpxtool.cfg`

To show the current config location, use the following command:

```
vpxtool config path
```

To edit the config file using your system default editor, do the following:

```
vpxtool config edit
```

### Configuring vpinball paths

```toml
vpx_executable = "/home/myuser/vpinball/VPinballX_BGFX"

# Optional settings below, only needed if the defaults don't work
tables_folder = "/home/myuser/vpinball/tables"
vpx_config = "/home/myuser/.local/share/VPinballX/10.8/VPinballX.ini"
# how deep the frontend looks for tables below the tables folder
tables_scan_max_depth = 3

# the backglass monitor in the coordinate space of DmdDevice.ini, written
# by `b2s wizard`: the Windows display settings divided by b2s_scaling, size
# and position alike (the classic apps see the desktop at that reduced
# size). A 4K playfield at 100% and a 2560x2880 backglass at 100% give;
# the same backglass at 150% on a 2560 wide playfield gives
# "1707,0,1707,1920":
b2s_backglass_monitor = "3840,0,2560,2880"

# the answers of `b2s wizard`: the ini, the ScreenRes.txt, the playfield
# width, the backglass scaling, and which window the ini describes
b2s_dmddevice_ini = "D:\vPinball\VisualPinball\DmdDevice.ini"
b2s_screenres = "D:\vPinball\VisualPinball\ScreenRes.txt"
b2s_playfield_width = 2560
b2s_scaling = 150
b2s_ini_target = "backglass"
```

Further settings will be picked up from the Visual Pinball config.

### Launch templates

Sometimes you want to use a different executables, extra arguments or environment variables. This can be done
by setting up launch templates. Each entry will show up on top of the frontend table menu.

A template with its own `vpinball_config` also gets an entry to edit that ini in the frontend table menu. A template
without one uses `vpx_config` when that points at a custom ini, otherwise vpinball picks its default ini.

To force fullscreen or windowed mode, point a template at a separate vpinball ini file (passed to vpinball as
`-Ini <path>`) with the relevant `FullScreen` / `PlayfieldFullScreen` keys overridden. The previous
`-EnableTrueFullscreen` / `-DisableTrueFullscreen` CLI flags are deprecated upstream and not present in
modern (BGFX) vpinball builds.

```toml
[[launch_templates]]
name = "Launch fullscreen"
executable = "/home/myuser/vpinball/VPinballX_BGFX"
vpinball_config = "/home/myuser/.local/share/VPinballX/10.8/VPinballX.fullscreen.ini"

[[launch_templates]]
name = "Launch GL"
executable = "/home/myuser/vpinball/VPinballX_GL"
[launch_templates.env]
SDL_VIDEODRIVER = "X11"
```

### Configuring a custom diff

When actions are invoked that run diff, the default diff configured for your system will be used. In case you
want to override this with a specific diff, optionally specifying the path, you can add the following line to the config file:

```toml
# use mydiff as default diff
diff = "/path/to/mydiff"
```

### Configuring a custom editor

When actions are invoked that open an editor, the default editor configured for your system will be used. In case you
want to override this with a specific editor, optionally specifying the path, you can add the following line to the config file:

```toml
# use Visual Studio Code as default editor
editor = "code"
```

### Excluding files from `export vpxz`

`vpxtool export vpxz` bundles the chosen vpx and its parent-folder contents into a `.vpxz` archive for the Visual Pinball mobile app. A few classes of files are dropped automatically:

* other `.vpx` files in the tree (the mobile importer rejects archives with more than one vpx) and their stem-keyed sidecars,
* `.directb2s` files whose stem doesn't match the chosen vpx,
* previously generated `.vpxz` archives.

Anything else is included by default. To skip additional patterns, set `vpxz_excludes` in the config file. Patterns are gitignore-ish globs matched against paths relative to the vpx's parent folder; a trailing `/` matches the directory both at the top level and nested anywhere:

```toml
vpxz_excludes = [
    "Downloads/",          # the table author's original archive / install docs
    "downloads/",
    "cache/",              # VPX runtime cache, regenerated on the device
    "**/Thumbs.db",        # Windows folder thumbnails
    "**/.DS_Store",        # macOS folder metadata
    "**/*.bak",            # editor / VPX backups
    "**/*~",               # Emacs-style backups

    # Add your own. Examples:
    # "user/",             # also drop desktop save state (high scores, options)
    # "**/*.pov",          # camera POV files (desktop only)
    # "**/*.res",          # legacy B2S Server resolution files (desktop only)
]
```

The list above is the built-in default; if you don't set `vpxz_excludes`, that's what gets applied. Setting it replaces the default in full, so copy the entries you still want.

### Configuring the frontend keys

The keys of the frontend menus can be set in the config file, which helps when a controller is mapped to keys with a tool like AntiMicroX. An action that is left out keeps its default keys, these are the defaults:

```toml
[frontend.keys]
up = ["up", "k", "backtab"]
down = ["down", "j", "tab"]
page_up = ["left", "h"]
page_down = ["right", "l"]
select = ["enter"]
toggle = ["space"]      # in a list of switches, elsewhere the same as select
toggle_all = ["a"]      # in a list of switches
back = ["esc", "q"]
search = ["/"]
```

A key is a single character or one of `up`, `down`, `left`, `right`, `enter`, `esc`, `backspace`, `tab`, `backtab`, `home`, `end`, `pageup`, `pagedown`, `del`, `insert` and `space`. A key can only be used for one action, so to use `q` for something else also remove it from `back`. Key names are not case sensitive, single characters are: `q` and `Q` are different keys.

Keys that are not in the defaults can be added, for example `back = ["esc", "q", "backspace"]`. An unknown action or key name, an action without keys, or a key used twice is an error when the config file is loaded.

The search prompt itself does not use these keys: letters and Backspace edit the search there and only Esc leaves it, so a `q` or Backspace bound to `back` does not go back while searching.

## Projects using vpxtool

* https://github.com/jsm174/vpx-editor
* https://github.com/syd711/vpin-studio
* https://github.com/jsm174/docker-vpxtool-resize
* https://github.com/mpcarr/aztec-quest
* https://github.com/francisdb/vpinball-example-table-extracted
* https://github.com/surtarso/vpx-gui-tools

## References / Research

Other related projects that read and/or assemble vpx files:

* https://github.com/vpinball/vpinball
* https://github.com/vpdb/vpx-js
* https://github.com/freezy/VisualPinball.Engine
* https://github.com/stojy/ClrVpin
* https://github.com/vbousquet/vpx_lightmapper

An example vpx managed in github with some imagemagick scripts to compose textures

https://github.com/vbousquet/flexdmd/tree/master/FlexDemo

## Building

The project uses the default [rust](https://www.rust-lang.org/) build tool `cargo`. To get going read the docs on
installation and first steps at https://doc.rust-lang.org/cargo/

Some dependencies require extra dependencies. Make sure you install developer tools:

* Fedora: `sudo dnf install @development-tools`
* Ubuntu: `sudo apt install build-essential`

```

cargo build --release

```
