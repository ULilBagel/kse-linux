# KotOR Save Editor for Linux

This independent Rust and GTK4 rewrite for Linux is based on **[KotOR Savegame Editor (KSE) 3.3.7a](https://www.nexusmods.com/kotor/mods/103)** for Knights of the Old Republic I and II. **tk102** created the original editor and its libraries. **Fair Strides** continued its development and maintenance.

Thank you to **Darth333**, **Chev Chelios**, and **Pazuzu156** for their contributions to KSE and its companion tools. See [the original KSE credits](CREDITS.md) or select **Credits** in the editor.

The Linux build includes no Windows executables, game data, or save files.

![Overview of a generated save slot](screenshots/overview_2.png)

## Run the AppImage

Download [KSE-Linux-x86_64.AppImage](https://github.com/ULilBagel/kse-linux/releases/latest/download/KSE-Linux-x86_64.AppImage) and its [SHA-256 checksum](https://github.com/ULilBagel/kse-linux/releases/latest/download/KSE-Linux-x86_64.AppImage.sha256) into the same directory. In that directory, run the following commands.

```sh
sha256sum -c KSE-Linux-x86_64.AppImage.sha256
chmod +x KSE-Linux-x86_64.AppImage
./KSE-Linux-x86_64.AppImage
```

The image bundles GTK 4.8, icons, and supporting libraries. It targets x86-64 Linux with glibc 2.36 or newer, a system C++ runtime, fonts, and a graphical session. Debian 12 and Ubuntu 24.04 and later meet this. Ubuntu 22.04 is too old. The tested host was Ubuntu 26.04. On systems without FUSE, use the built-in extraction mode.

```sh
./KSE-Linux-x86_64.AppImage --appimage-extract-and-run
```

An optional directory argument opens a save directly.

```sh
./KSE-Linux-x86_64.AppImage "/path/to/saves/000001 - My Save"
```

## Updates

**Upgrading from v0.1.0 requires one manual download.** Starting with v0.4.1, the editor checks [the latest stable GitHub release](https://github.com/ULilBagel/kse-linux/releases/latest) in the background when opened and notifies you if a newer version is available, without downloading or installing anything automatically. Click the update button in the header bar to install an available update (or to check again). Save files and game paths stay on your computer.

When you choose to update, the editor checks the asset name, size, AppImage marker and GitHub-reported SHA-256 digest before replacing the executable by rename. It trusts this repository and GitHub’s release metadata. A successful update takes effect the next time you open the editor. Offline or failed checks leave the current version usable. Builds launched directly from Cargo do not update themselves.

```sh
./KSE-Linux-x86_64.AppImage --check-update
./KSE-Linux-x86_64.AppImage --update
KSE_NO_UPDATE=1 ./KSE-Linux-x86_64.AppImage
```

The last command skips the startup update check for that launch. To roll back, close the editor and rename the adjacent `.AppImage.previous` file back to its original name. The backup contains the previous executable only. Save backups are separate.

The AppImage also includes [GitHub Releases update metadata](https://github.com/AppImage/AppImageSpec/blob/master/draft.md#github-releases) and a matching `.zsync` release asset for external update tools. If you prefer an external manager, set `KSE_NO_UPDATE=1` in your launcher.

## Edit a save

1. Close the game and let Steam sync finish. Try a copy of a manual save first. The automated tests use generated slots. In-game loading of edited saves has yet to be verified.
2. Click **Open save folder…**. Choose a slot containing `SAVENFO.res`, a saves directory, a cloud account directory, or a game folder with `saves` or `cloudsaves`. Filenames are matched without regard to case. Common Steam and Aspyr locations are checked at startup.
3. If needed, select **Game data…** and choose the installation directory containing `chitin.key`, `dialog.tlk` and the data files. On Linux this can be the `steamassets` subfolder. The editor reads KEY/BIF data, binary 2DA tables, simple text 2DA tables, TLK strings, global.jrl and UTI templates. Loose files in Override take precedence. The chosen directory is remembered for each game. Basic editing and raw IDs are available without a game installation.
4. Edit fields and switch sections freely. Edits remain in memory until **Save changes**. The reload button reopens the current folder and asks before discarding pending edits. **Inventory → Import…** appends all inventory entries from another slot of the same game, including duplicates.
5. After saving, check the backup location in the status bar. Load the edited copy in the game before relying on it.

## Supported edits

- Save name, play time in seconds, cheats flag, credits, party XP, components and chemicals, plus savegame screenshot preview (`Screen.tga`) and Nintendo Switch (Aspyr zlib) format conversion.
- Current area player coordinates (`X`, `Y`, `Z`), door properties (`Locked`, `KeyRequired`, `OpenLockDC`, `Conversation`), and placeable, store, and creature inventories (including creature `Dropable` flags).
- Player and companion names, hit and Force points, experience, alignment, minimum health, appearance, portrait, gender, sound set and companion influence.
- Attributes, skills, classes, levels, feats, Force powers and replacement of equipped gear.
- Active companions, availability, journal entries, numeric and Boolean globals, inventory quantities, adding and removing items.
- **Experimental `kjk` (`.kjkv`) saves:** basic editing for [kjk-engine](https://github.com/kjk-engine/kjk) saves (overview, party, quests, inventory, globals, character stats/skills/feats/powers). **Largely untested — use with caution and keep your own backups.**

## Backups and recovery

The editor compares the loaded files with their current contents on disk. It verifies rebuilt GFF and ERF resources, stages writes alongside the originals, then replaces each changed file by rename. A normal replacement failure triggers an attempt to restore already replaced files. Several renames do not form a single crash-proof transaction.

Backups are under `$XDG_DATA_HOME/kse-linux/backups/` or by default `~/.local/share/kse-linux/backups/`. Each backup contains the original copies of the files the editor manages, when present. These are `SAVENFO.res`, `PARTYTABLE.res`, `GLOBALVARS.res` and `savegame.sav`, with their original filename casing. Screenshots and unrelated files stay in place. Backups are retained until you remove them.

To restore, close the game and the editor. Copy the files from the desired backup directory over the matching files in the original slot. Keep a separate full copy of the slot when experimenting with story or class changes.

## Limits

This Linux port targets unsigned PC, Brotor, and Aspyr/Nintendo Switch (zlib-compressed) slots, plus experimental support for `kjk` (`.kjkv`) saves (largely untested; use with caution and keep backups, as `kjk`'s save schema changes frequently). Signed console slots are refused. It omits the Windows path finder, portrait previews, and special handling for total conversions. Text editing uses Windows-1252. Names, quest options and equipment filtering depend on available game data. The editor cannot enforce all gameplay prerequisites or story dependencies. Invalid IDs, unsupported combinations of gear, changes to classes and story flags can make a save unplayable. The game may recalculate maximum HP and Force points.


## Disclaimer

This software is provided "as is", without warranty of any kind, express or implied. Use it at your own risk. The author (ULilBagel) is not responsible or liable for any loss of data (including corrupted or lost save files), damage to hardware, or any other damages resulting from the use or inability to use this software. Always keep your own backups of important save files before editing them.

## License

Copyright (C) 2026 ULilBagel

KotOR Save Editor for Linux is free software. You can redistribute it and modify it under the terms of the [GNU General Public License, version 3](LICENSE), as published by the Free Software Foundation. It is distributed without any warranty, including the implied warranties of merchantability and fitness for a particular purpose.

The original [KotOR Savegame Editor](https://github.com/Fair-Strides/KotOR-Save-Editor) that this rewrite is based on is also published under version 3 of that license. The AppImage contains a copy at `usr/share/doc/kse-linux/LICENSE`, next to the copyright files of the bundled Debian libraries. The Rust crates it links are under MIT, Apache 2.0, ISC, BSD and similar permissive terms.
