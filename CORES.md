# Cores

How Emellie Slot chooses, sets up, builds and updates its emulator cores.

- **Playing:** [Which core runs what](#which-core-runs-what) ·
  [Choosing a game's core](#choosing-a-games-core) · [BIOS files](#bios-files) ·
  [Saves and states](#saves-and-states) · [Updating the cores](#updating-the-cores) ·
  [Troubleshooting](#troubleshooting)
- **Developing:** [Options](#options) · [The emulators that are not cores](#the-emulators-that-are-not-cores) ·
  [Where a core is loaded from](#where-a-core-is-loaded-from) · [Building](#building) ·
  [Changing a core](#changing-a-core) · [Publishing a core pack](#publishing-a-core-pack)

Paths are from the root of the card. On the Miyoo A30 they are inside `Emellie/`:
`Config/selected_core.ini` is `Emellie/Config/selected_core.ini`.

## Which core runs what

The first core of each system is its default.

| System | Games in | Cores |
|---|---|---|
| Game Boy Advance | `Games/GBA` | **mGBA**, gpSP, arqGBA |
| Game Boy, Game Boy Color | `Games/GB`, `Games/GBC` | **Gambatte**, mGBA |
| NES, Famicom | `Games/FC` | **FCEUmm**, Nestopia UE |
| SNES | `Games/SNES` | **Snes9x**, Supafaust |
| Mega Drive | `Games/MD` | **PicoDrive**, Genesis Plus GX |
| PlayStation | `Games/PS1` | **PCSX-ReARMed** |
| Nintendo DS | `Games/NDS` | **DSperate** (H700 only) |
| PICO-8 | `Games/PICO8` | **PICO-8**, the player's own copy (H700 only) |
| Ports | `Games/PORTS` | **PortMaster** (H700 only) |

Reasons to leave a default:

| To | Use |
|---|---|
| Link two GBA consoles by cable | mGBA |
| Link by Wireless Adapter (Pokémon FireRed, LeafGreen, Emerald and others) | gpSP |
| Link two Game Boys | mGBA; Gambatte has no link here |
| Change the sunlight in Boktai | mGBA or arqGBA; gpSP has no solar sensor |

arqGBA is single-player only. It was called armGBA, and still is in file names and settings.

Each core goes by three names:

| Core | In settings and states | File in `System/` | On its chip |
|---|---|---|---|
| mGBA | `mgba` | `mgba_libretro.so` | mGBA |
| gpSP | `gpsp` | `gpsp_libretro.so` | gpSP |
| arqGBA | `armgba` | `armgba_libretro.so` | arq |
| Gambatte | `gambatte` | `gambatte_libretro.so` | Gamb |
| FCEUmm | `fceumm` | `fceumm_libretro.so` | FCEUmm |
| Nestopia UE | `nestopia` | `nestopia_libretro.so` | Nesto |
| Snes9x | `snes9x` | `snes9x_libretro.so` | Snes9x |
| Supafaust | `supafaust` | `mednafen_supafaust_libretro.so` | Faust |
| PicoDrive | `picodrive` | `picodrive_libretro.so` | PicoDr |
| Genesis Plus GX | `genesis_plus_gx` | `genesis_plus_gx_libretro.so` | GPGX |
| PCSX-ReARMed | `pcsx_rearmed` | `pcsx_rearmed_libretro.so` | PCSX |
| DSperate | `dsperate` | `dsperate/dsperate` | |

## Choosing a game's core

**On the handheld:** press X on a game on the shelf. Its cart opens on a board with a socket for
each core; Left and Right move the chip, A keeps the choice and B leaves it as it was. X does
nothing on a system with one core. The choice is for that game alone.

**On the card:** the choices are in `Config/selected_core.ini`, one game a line, the file's name
without its extension on the left:

```ini
Pokemon Emerald (USA) = gpsp
Super Metroid (Japan, USA) = supafaust
```

- A game that is not listed, or whose line names a core that does not run its system, uses the
  default.
- Lines starting with `#`, `;` or `[` are ignored.
- The system is not part of the line, so two games with the same file name on two systems share it.
- There is no setting for a whole system. The defaults are in `Core::for_platform`
  (`crates/omega-store/src/core.rs`).

## BIOS files

All of them are optional except the Famicom Disk System's. They go in `BIOS/`, named exactly so:

| File | For | Without it |
|---|---|---|
| `gba_bios.bin` | GBA, all three cores | The core's built-in BIOS, with no Nintendo intro |
| `gb_bios.bin`, `gbc_bios.bin` | Gambatte | The game starts with no logo |
| `disksys.rom` | Famicom Disk System games (`.fds`), both NES cores | They do not start |
| `scph5501.bin` or another PlayStation BIOS | PCSX-ReARMed | Its built-in BIOS; some games need a real one |
| `nds/bios9.bin`, `nds/bios7.bin`, `nds/firmware.bin` | DSperate | A built-in BIOS and a made-up firmware |
| `pico8_64`, `pico8.dat` | PICO-8, from its Raspberry Pi build | PICO-8 games do not start |

`gba_bios.bin` has to be 16384 bytes and start with the byte `18`. gpSP and arqGBA are only told to
use a file that passes that check; mGBA looks for the file by itself.

Two consoles on a link need the same GBA BIOS: both with the file, or both without.

## Saves and states

| | Where | Shared between cores |
|---|---|---|
| The game's own save | `Saves/<system>/<game>.sav` | Yes |
| States, and where the game was left | `States/<system>/<core>/<game>/` | No |

- Changing a game's core keeps its save. Its states stay with the core that made them, and are
  there again if you change back.
- A save from another frontend, `<game>.srm`, is read when there is no `.sav`.
- A new version of a core may refuse a state made by the old one. The place the game was left at is
  then put aside as `resume-refused`, not deleted, and the game starts from its own save. **Save in
  the game before updating the cores.**
- DSperate, PICO-8 and ports keep their own: in `Saves/NDS` and `States/NDS`, `Saves/PICO8`, and
  `Games/PORTS` with `Saves/PORTS`.

## Updating the cores

The cores come with every release of Emellie Slot, and also by themselves between releases, as
numbered **core packs**.

1. Join a Wi-Fi network. Have 30% of battery or more, or the charger plugged in.
2. Settings → About, then A: UPDATE opens and looks for everything at once.
3. Down to the cores' row, under CORES and CORES LATEST.
4. A installs the pack. Emellie Slot restarts by itself when it is done.

| The panel says | Meaning |
|---|---|
| Core pack N is out. | A installs it. |
| These are the latest cores. | Nothing newer, or no pack has been published yet. |
| Core pack N needs es-x.y.z. | Update Emellie Slot first, with the row above. |
| CORES shows `-` | The card is from before there were packs. Any pack is newer. |
| GitHub could not be reached. | No internet, or a network that wants a sign-in page. |
| The download was damaged. | It did not match its SHA-256. Nothing was changed. |
| It would not unpack. | Usually a full card. A tries again. |

A pack replaces every core in `System/` and, on the H700, DSperate. Games, saves, states, choices
and DSperate's settings are not touched. While it installs it needs
about 130 MB free on the H700 and 220 MB on the A30.

Two consoles that link should have the same pack.

**Going back.** The cores a pack replaced are in `System/cores.old/`. To return to them, switch the
handheld off and copy what is in that folder over `System/`, `cores.ini` included, on a computer.
Copying a single `_libretro.so` back works too. Only the last set is kept, and it goes away with the
old `System/` when a release of Emellie Slot is installed.

A release brings the cores it was built with. If it was built before the pack you have, the cores
go back with it and UPDATE offers the pack again.

## Troubleshooting

| What happens | Why, and what to do |
|---|---|
| A moving test pattern instead of the game | The core's file is missing or will not load. The log says where it looked. Install the pack, or copy `System/` again. |
| A notice at start that a game took Emellie Slot down | The core crashed as it opened the game. The game is left on the shelf; try its other core with X. |
| A game no longer resumes after an update | The new core refused the old state. See [Saves and states](#saves-and-states). |
| "Please switch to gpSP" | The game links by Wireless Adapter, which only gpSP has. |
| "Please switch to mGBA" | The game has a solar sensor and gpSP does not. |

The log is `emellie-slot.log`, the run before it `emellie-slot.log.1`. A core that loaded is named in
it:

```
omega-zero: core /mnt/sdcard/System/mgba_libretro.so
```

On the H700, a crash also leaves its core dump in `crash/`. What is installed is in
`System/cores.ini`: the pack, and the commit each core was built from.

---

## Options

A core's options are set by Emellie Slot, in `crates/omega-zero/src/core.rs`. **There is no options
file on the card**: an option that is not below has the core's own default, and changing one means
changing the code.

### Always set

| Core | Option | Value | Why |
|---|---|---|---|
| mGBA | `mgba_frameskip` | `auto` | Lets fast forward skip frames |
| | `mgba_sgb_borders` | `OFF` | No Super Game Boy border |
| | `mgba_gb_colors_preset`, `mgba_gb_colors` | `1`, `GBC Dark Green →A` | Palette of a Game Boy game in `Games/GBC` |
| | `mgba_force_gbp` | `OFF` | No Game Boy Player: games play as on a handheld |
| gpSP | `gpsp_frameskip` | `auto` | Lets fast forward skip frames |
| | `gpsp_serial` | see [Link](#link) | What is plugged into the link port |
| | `gpsp_boot_mode` | `bios` | Only with a real `gba_bios.bin` |
| arqGBA | `arq_gba_link_mode` | `off` | Single-player only |
| | `arq_gba_bios` | `nintendo` or `open-source` | Whether there is a real `gba_bios.bin` |
| | `arq_gba_skip_bios` | `disabled` or `enabled` | Its intro plays only with the real one |
| | `arq_gba_restart_buttons` | `off` | L + R + START is no restart |
| Gambatte | `gambatte_gb_colorization` | `internal` | Uses the palette below |
| | `gambatte_gb_internal_palette` | `Special 4 (TI-83 Legacy)` | Palette of a game with no colours |
| | `gambatte_gbc_frontlight_position` | `above screen` | Lights a Game Boy Color game from above |
| | `gambatte_gbc_color_correction` | `GBC only` | A Game Boy Color game is always corrected |
| Snes9x | `snes9x_overscan` | `enabled` | Keeps the picture at 224 lines, twice that exactly on every screen |
| Supafaust | `supafaust_thread_affinity_emu`, `_ppu` | `0x0` | The system places its threads, away from the one that draws |
| PCSX-ReARMed | `pcsx_rearmed_frameskip_type` | `auto` | Lets fast forward skip frames |
| | `pcsx_rearmed_bios` | `auto` | A real BIOS if there is one |
| | `pcsx_rearmed_memcard1` | `libretro` | Memory card 1 is the game's save |
| | `pcsx_rearmed_memcard2` | `none` | No second card, which would be a loose file |
| | `pcsx_rearmed_spu_thread` | `disabled` | Sound stays on the thread it is taken from |
| PicoDrive | `picodrive_frameskip` | `auto` | Lets fast forward skip frames |
| Genesis Plus GX | `genesis_plus_gx_frameskip` | `auto` | Lets fast forward skip frames |

FCEUmm and Nestopia have none.

### Game Boy palettes

These replace the ones above for a game with no colours of its own:

| Screen | Gambatte | mGBA, games in `Games/GB` |
|---|---|---|
| 640x480 | `Perfect GBP` | `Perfect GBP` |
| Others | `Special 4 (TI-83 Legacy)` | `TI-83 Legacy` |

On mGBA a game in `Games/GB` also has `mgba_gb_model = Game Boy` and
`mgba_gb_colors_preset = 0`, so it never takes a Super Game Boy's colours. Both mGBA palettes are
added by `cores/mgba/ti83-legacy-palette.patch`, and `Perfect GBP`, the greys of the Perfect
DMG-EX overlays' Game Boy Pocket `default.pal`, to Gambatte by
`cores/gambatte/emellie-gb-palette.patch`.

### Changed while playing

| Setting | Core | Option | On | Off |
|---|---|---|---|---|
| Settings → Colour Correction (off at first) | mGBA | `mgba_color_correction` | `Auto` | `OFF` |
| | gpSP | `gpsp_color_correction` | `enabled` | `disabled` |
| | arqGBA | `arq_gba_color_correction` | `enabled` | `disabled` |

The switch is the GBA's alone. On mGBA a game in `Games/GB` or `Games/GBC` always has `Auto`, which
corrects only a Game Boy Color one.

SELECT + Right and Left change the sunlight, 0 to 10, in a game with a solar sensor:
`mgba_solar_sensor_level` on mGBA and `arq_gba_solar_sensor` on arqGBA.

Fast forward changes no option. It asks the core to skip frames by reporting that the sound is
running out, which is why `frameskip` is `auto` wherever there is one, and by telling it not to
draw, which is what Snes9x listens to. Supafaust, FCEUmm, Nestopia and arqGBA skip none.

### Link

mGBA is opened again with `mgba_link = on` and `mgba_link_player = 0` or `1` when a link starts.
Both come from `cores/mgba/link-mode.patch`; the core from libretro does not have them.

gpSP takes `gpsp_serial` from the game and the hardware chosen on the link screen
(`crates/omega-zero/src/link_kind.rs`):

| Value | When |
|---|---|
| `auto` | The hardware the game is known for |
| `rfu` | Wireless Adapter chosen for a cable game |
| `mul_poke` | Cable chosen for a Pokémon game that would use the adapter |
| `mul_aw1`, `mul_aw2` | Cable chosen for Advance Wars, Advance Wars 2 |

## The emulators that are not cores

DSperate, PICO-8 and ports are programs of their own. Emellie Slot leaves, a script in `System/` runs
the program, and Emellie Slot starts again when it ends. The A30 has none of them.

**DSperate** (`System/nds.sh`)

- Its settings are in `Config/dsperate/nds-<pad>.ini`, where `<pad>` is `nostick`, `1stick` or
  `2stick` by the handheld. They are made once, from `System/dsperate/nds.ini` and
  `pad-<pad>.ini`; from then on they are the player's, and DSperate's own menu (MENU + START) saves
  to them. Delete the file to start over.
- The sections `[hotkeys]` and `[padhotkeys]` are the exception: they are put back from
  `System/dsperate/nds.ini` at every start, so change them there.
- Every key it knows is in `configs/default.ini` of
  [its source](https://github.com/beebono/DSperate).

**PICO-8** (`System/pico8.sh`) keeps its settings in
`Saves/PICO8/.lexaloffle/pico-8/config.txt`. The script sets `transform_screen`, `button_keys`,
`use_wget` and the three folders again at every start; the rest are the player's.

**Ports** (`System/ports.sh`) run on PortMaster, laid out in `Tools/portmaster` the first time.
PortMaster updates itself and is not in a core pack.

## Where a core is loaded from

The first of these that exists and opens:

1. `OMEGA_CORE`, a path in the environment. It replaces all the others, for every system.
2. `System/<name>_libretro.so` on the card.
3. The folder of the program, then `vendor/` in it.
4. `vendor/` in the working directory, which is how a build on a computer finds them.

With none, a test pattern runs in its place. On a computer the files end in `.dylib` on a Mac.

A core gets `BIOS/` as its system folder and `Saves/` as its save folder, and its options before it
starts.

## Building

Each core is built from a pinned commit, with this repository's patches, by
`cores/<core>/build.sh`. The pins are the `*_COMMIT` variables at the top of `taskfile.yml`.

| Core | Pin | Patches, in `cores/<core>/` |
|---|---|---|
| mGBA | `MGBA_COMMIT` | `link-mode`, `zz-gb-link-mode`, `zz-link-peer-*`: GBA and Game Boy link. `ti83-legacy-palette`: the two palettes. `gb-audio-*`, `685023e05-*`: sound fixes |
| gpSP | `GPSP_COMMIT` | `aw-session-reset`: Advance Wars link. `jit-cache-check`: refuses a game rather than run it far too slowly. `no-gb-player`: no Game Boy Player |
| arqGBA | `ARMGBA_COMMIT` | `emellie-gba-colours`: colour correction like Nintendo Switch Online's (mGBA's `nso-gba-color` shader) |
| PCSX-ReARMed | `PCSX_COMMIT` | `emellie-pad-analog`: tells whether the game uses the sticks |
| Supafaust | `SUPAFAUST_COMMIT` | `macos-semaphores`: for Macs only |
| DSperate | `DSPERATE_COMMIT` | `emellie-hotkeys`, `emellie-blue-filter`, `emellie-single-bezel`; `sdl-2.0.14-*` to build on bullseye |
| Gambatte | `GAMBATTE_COMMIT` | `emellie-gb-palette`: the 640x480 palette |
| Snes9x | `SNES9X_COMMIT` | |
| PicoDrive | `PICODRIVE_COMMIT` | |
| Genesis Plus GX | `GPGX_COMMIT` | |
| FCEUmm | `FCEUMM_COMMIT` | |
| Nestopia UE | `NESTOPIA_COMMIT` | |

```sh
go-task cores:device      # every core for the H700, into vendor/
go-task core:snes9x       # one of them (mGBA's is core:device)
go-task cores:a30         # every core for the Miyoo A30, into vendor-a30/
go-task core:snes9x:a30   # one of them
```

- **H700:** aarch64, in an arm64 Debian bullseye container, so nothing asks for a newer glibc than
  BaseOS has. C++ goes into the core itself.
- **A30:** 32-bit ARM for a Cortex-A7 and glibc 2.17, with zig (`cores/a30/`).
  `cores/a30/check.sh` refuses a core that asks for anything newer.
- Beside each core is its stamp, `<name>_libretro.so.meta`: commit, flags and the SHA-256 of each
  patch. A core is built again only when its stamp would change. To force one for
  the H700, use its `:update` task, such as `go-task core:snes9x:update`.

## Changing a core

**To a newer version**

1. Change its `*_COMMIT` in `taskfile.yml`.
2. Build it for both handhelds. A patch that no longer applies stops the build; rebase it.
3. Check its options. `set_option` writes a line to the log for each one the core does not have, or
   has with other values:

   ```
   omega-retro: core declares no option "mgba_frameskip", setting it anyway
   omega-retro: core declares "gpsp_serial" as ["auto", ...], not "rfu"
   ```

   The test `every_option_omega_zero_sets_is_one_the_core_declares` checks them all, with cores
   built for the computer it runs on.
4. Try a game, a state made before the change and, for mGBA or gpSP, a link.

**An option:** add a `put("key", "value")` for the core in `core_options`
(`crates/omega-zero/src/core.rs`), spelt as the core declares it. One that changes while playing
goes beside `colour_option`. If a core *renamed* an option, the cores and the program have to change
together: raise `min_app` ([below](#publishing-a-core-pack)).

**A patch:** put a `.patch` in `cores/<core>/`. They are applied in alphabetical order with
`git apply -p1`, and ship in `System/licenses/`.

**A new core**

1. `cores/<core>/build.sh`, with `stamp` and `build` like the others'.
2. In `taskfile.yml`: its `*_COMMIT`, a `core:<core>` and a `core:<core>:a30` task, both added to
   `cores:device` and `cores:a30`, and its names in `DEVICE_CORES` and `SOURCE_CORES`.
3. In `crates/omega-store/src/core.rs`: the `Core` variant and its names, and its system in
   `for_platform`. The compiler points at the rest, `stand_in` and the options among them.
4. Its licence in `licenses/`, the credits in `README.md` and About, and its name in the checks of
   `.github/workflows/release.yml` and `cores.yml`.
5. If its library's name is not its folder's in `cores/`, the case in `folder` in `cores/pack.sh`.

## Publishing a core pack

A pack sends new cores to every handheld without a release of Emellie Slot. `cores/pack.ini` numbers
it:

```ini
pack = 1
min_app = 1.1.18
```

- **`pack`** goes up by one each time. A handheld offers any number higher than its own.
- **`min_app`** is the oldest Emellie Slot these cores work with. Raise it when they need an option,
  or a script in `card/System`, that older versions do not set. An older Emellie Slot then asks to be
  updated first.

To publish:

1. Change the cores, add one to `pack`, and merge to `main`. `release.yml` then builds the H700's
   and caches them for the next step; let it finish.
2. Push the tag, the same number:

   ```sh
   git tag cores-2 && git push origin cores-2
   ```

`.github/workflows/cores.yml` refuses a tag that is not `pack`'s number, builds both packs, checks
them and adds them to the release tagged `cores`:

| File | What it is |
|---|---|
| `cores-h700.ini`, `cores-a30.ini` | The newest pack: number, `min_app`, zip, size and SHA-256. Replaced each time, and last |
| `emellie-cores-N-h700.zip`, `emellie-cores-N-a30.zip` | The packs. Never replaced |
| `emellie-cores-N-sources.zip` | The cores' source, which their licences ask for |

> **Keep the `cores` release a pre-release.** Handhelds look for Emellie Slot in GitHub's *latest*
> release. If `cores` became the latest, none of them could find an update to Emellie Slot.

To try a pack without publishing it, run the workflow by hand, which only keeps the zips, or build
them into `dist-cores/`:

```sh
go-task dist:cores        # the H700's, and the source
go-task dist:cores:a30    # the A30's
```

To withdraw a bad pack, publish a good one with a higher number. Handhelds never go back to a lower
one by themselves.

How an install goes (`crates/omega-zero/src/core_update.rs`): the zip comes down to
`.cores-update/`, its SHA-256 and its number are checked, the cores in use are copied to
`System/cores.old/`, each new one is renamed over the old, and `System/cores.ini` is written last.
If the handheld goes off halfway, every core is still a whole file, old or new, and the pack is
offered again.

A fork publishes to its own repository: build Emellie Slot with `EMELLIE_UPDATE_REPO=owner/name`.
Both of its updates, the program's and the cores', then come from there.
