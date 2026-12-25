# KotOR Save Editor for Linux

A native Rust and GTK4 editor for PC saves from Knights of the Old Republic I and II. Based on the behavior of the supplied KSE 3.3.7 package and its bundled Perl code. Credits for the original editor include tk102 and Fair Strides. No Windows executable, game data or save files are bundled.

![Overview of a generated save slot](screenshots/overview.png)

## Run the AppImage

Download [KSE-Linux-x86_64.AppImage](artifacts/KSE-Linux-x86_64.AppImage) and its [SHA-256 checksum](artifacts/KSE-Linux-x86_64.AppImage.sha256) into the same directory. From a checkout, these are in `artifacts/`. In that directory, run the following commands.

```sh
sha256sum -c KSE-Linux-x86_64.AppImage.sha256
chmod +x KSE-Linux-x86_64.AppImage
./KSE-Linux-x86_64.AppImage
```

The image bundles GTK 4.8, icons, and supporting libraries. It targets x86-64 Linux with glibc 2.35 or newer, a system C++ runtime, fonts, and a graphical session. The tested host was Ubuntu 26.04. On systems without FUSE, use the built-in extraction mode.

```sh
./KSE-Linux-x86_64.AppImage --appimage-extract-and-run
```

An optional directory argument opens a save directly.

```sh
./KSE-Linux-x86_64.AppImage "/path/to/saves/000001 - My Save"
```

## Edit a save

1. Close the game and let Steam sync finish. Try a copy of a manual save first. The automated tests use generated slots. In-game loading of edited saves has yet to be verified.
2. Click **Open save folder…**. Choose a slot containing `SAVENFO.res`, a saves directory, a cloud account directory, or a game folder with `saves` or `cloudsaves`. Filenames are matched without regard to case. Common Steam and Aspyr locations are checked at startup.
3. If needed, select **Game data…** and choose the installation directory containing `chitin.key`, `dialog.tlk` and the data files. On Linux this can be the `steamassets` subfolder. The editor reads KEY/BIF data, binary 2DA tables, simple text 2DA tables, TLK strings, global.jrl and UTI templates. Loose files in Override take precedence. The chosen directory is remembered for each game. Basic editing and raw IDs are available without a game installation.
4. Edit fields and switch sections freely. Edits remain in memory until **Save changes**. The reload button reopens the current folder and asks before discarding pending edits. **Inventory → Import…** appends all inventory entries from another slot of the same game, including duplicates.
5. After saving, check the backup location in the status bar. Load the edited copy in the game before relying on it.

## Supported edits

- Save name, play time in seconds, cheats flag, credits, party XP, components and chemicals.
- Player and companion names, hit and Force points, experience, alignment, minimum health, appearance, portrait, gender, sound set and companion influence.
- Attributes, skills, classes, levels, feats, Force powers and replacement of equipped gear.
- Active companions, availability, journal entries, numeric and Boolean globals, inventory quantities, adding and removing items.

## Backups and recovery

The editor compares the loaded files with their current contents on disk. It verifies rebuilt GFF and ERF resources, stages writes alongside the originals, then replaces each changed file by rename. A normal replacement failure triggers an attempt to restore already replaced files. Several renames do not form a single crash-proof transaction.

Backups are under `$XDG_DATA_HOME/kse-linux/backups/` or by default `~/.local/share/kse-linux/backups/`. Each backup contains the original copies of the files the editor manages, when present. These are `SAVENFO.res`, `PARTYTABLE.res`, `GLOBALVARS.res` and `savegame.sav`, with their original filename casing. Screenshots and unrelated files stay in place. Backups are retained until you remove them.

To restore, close the game and the editor. Copy the files from the desired backup directory over the matching files in the original slot. Keep a separate full copy of the slot when experimenting with story or class changes.

## Limits

This Linux port targets unsigned PC slots. Signed console slots are refused. It omits the Windows path finder, updater, texture and portrait previews, and special handling for total conversions. Text editing uses Windows-1252. Names, quest options and equipment filtering depend on available game data. The editor cannot enforce all gameplay prerequisites or story dependencies. Invalid IDs, unsupported combinations of gear, changes to classes and story flags can make a save unplayable. The game may recalculate maximum HP and Force points.

## Build and test

Use Rust 1.88 or newer, Cargo, a C linker, pkg-config and GTK4 development files (GTK 4.8 or newer). On Ubuntu the native development packages include `build-essential`, `pkg-config` and `libgtk-4-dev`. Xvfb and xauth are needed for the optional headless GUI test.

```sh
cargo build --locked --release
./target/release/kse-linux
cargo test --locked --release
GSETTINGS_BACKEND=memory GTK_A11Y=none GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run -a cargo test --locked --release -- --ignored
```

The main tests cover binary formats, game data and overrides, nested archives, linked fields, mixed filename case, packed global bits, unchanged files, repeated writes, conflict detection and backups. The separate GTK test opens a temporary slot using the folder dialog, traverses the interface, edits a name and a Boolean, saves, reopens and verifies the result.

## Rebuild the AppImage

From the project root on an x86-64 Linux system with the Rust build dependencies above, install Bash, Python 3, curl, dpkg, glib-compile-schemas and squashfs-tools with Zstandard support. Run the packaging script.

```sh
./packaging/build.sh
(cd artifacts && sha256sum -c KSE-Linux-x86_64.AppImage.sha256)
./artifacts/KSE-Linux-x86_64.AppImage --appimage-extract-and-run --version
```

The script verifies downloads by SHA-256 and caches them in `target/appimage/cache`. The build uses [AppImage's type 2 runtime](https://github.com/AppImage/type2-runtime/commit/fedfad5) and Debian 12 packages listed in [packaging/debian.lock](packaging/debian.lock). The lock was generated from the signed Debian Bookworm amd64 package index. The image includes the package manifest and Debian copyright files under `usr/share/doc`. Rebuilding replaces the tracked AppImage and checksum. Review changes to both files before committing.
