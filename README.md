# Midway Helper

Recipe viewer for Midway of Madness, the Dark Carnival event mode in Dota 2. The mode has
no classic shop, so antiques never show what they are built from. This app does: it is a
separate window laid out like Dota's in-game shop, with the full recipe of every item.

![Midway Helper: the recipe panel on the left, the shop with the event's antiques on the right](docs/screenshot.png)

## Download

Get `MidwayHelper-Setup-vX.Y.Z.exe` from the [latest release](https://github.com/htmyname/midway-helper/releases/latest)
and open it. It installs for your user only, without administrator rights, and adds Midway
Helper to the Start menu; uninstall it from Windows' settings. It needs Windows 10 or 11; Dota 2 is optional.
Releases are not signed yet, so Windows SmartScreen may warn about them: choose
**More info**, then **Run anyway**.

**For the overlay, run Dota in Borderless Window mode** (Options › Video). Nothing can be
drawn over Dota's exclusive fullscreen; the app warns when Dota is set to it.

**Updates:** the app checks GitHub for new versions when it opens and every 12 hours, and
shows an **Update** link when one is out. Click it and the app downloads the new installer
from GitHub, checks that it is the published file, and runs it: the open copy closes, the
new version is installed and opens. **Check now** in the gear menu checks at once, and
**Notify me of new versions** turns the checks off. Your settings carry over. Coming from
0.7.1 or earlier, which were a loose `.exe`, download the installer once by hand; it closes
the old copy, and you can then delete that file. You can also follow
new versions on GitHub with **Watch › Custom › Releases**.

## Features

- **A shop like Dota's:** search box, the Basics and Upgrades tabs with Dota's own
  categories (only the items that exist in the mode), and an **Event** tab in place of
  Neutrals with the 36 antiques and the antiques that go into other antiques. The recipe
  tree of the selected item sits under the grid, as in the game.
- **Item tooltips** like Dota's: hover an item to see its stat bonuses, what its abilities
  do with their cooldown and mana cost, its notes and its lore, in the game's own words
  and numbers.
- **Recipe panel** next to the shop, styled after Dota's item tooltip: what the item does,
  then its full recipe tree down to basic items (or a list with prices, with **Show as a
  list**), every way to build it, and what it goes into.
- **Three builds for your hero:** the **Builds** tab shows the best one and two
  alternatives, each around a different souvenir, for when the one you want does not drop.
  Each has its six final items, what to have in each act, the souvenir and ability augments
  to look for, and other items that suit it. Hover a souvenir or an augment to see what it
  does, and click an item for its recipe. The builds come from the
  [Run Advisor of Midway of Madness](https://midwaymadness.org); the percentages are how
  many of the winning runs it has collected had each thing. They ship with each version of
  the app, which does not contact that site.
- **Your hero's antiques:** each hero gets its own antiques in this mode, and by default the
  Event tab shows only your hero's, plus the antiques needed to build them. Dota's own
  items always show, since every hero can buy and build them. Game State Integration
  detects your hero in Dota; without a hero, every antique shows. The gear menu switches
  to all antiques. Force Boots and Telescope also show for the heroes that can build them
  only after buying a Force Staff or an Aether Lens from the shop's limited time offers.
- **Overlay over Dota:** your Dota shop key shows and hides the shop over the game, and a
  click outside it or Esc hides it, as with Dota's shop. Or keep it as a normal window, on a
  second screen for example.
- **Only in the event:** in turbo, normal, ranked and custom games the helper does not
  detect your hero and your shop key does not open it; the connection screen says the
  match is not the event. You can still browse the shop there.
- **Works without Dota:** browse the shop and every recipe while Dota is closed.
- **Spanish and English**, with Dota's official item names in each language.
- Uses Dota's font (Radiance), loaded from your Dota install; it is not shipped with the app.
- Shows your Dota shop key, read from your key bindings.

## Controls

| Control | What it does |
|---|---|
| « / » (left of the search box) | Hides or shows the recipe panel; the window shrinks to the shop alone |
| Layout button | Toggles between the grid and columns |
| Gear | All antiques or my hero's only, unconfirmed event items, language, shop side, scale, title bar, position lock, and overlay mode. Also on the connection screen. A click outside closes it |
| Close window | Hides Midway Helper in the Windows notification area, where **Exit** quits it |
| Click an item | Shows its recipe |
| Mouse back button | Goes back to the previous item |
| Ctrl+F / Esc | Jump to the search box / clear the search |
| Ctrl + / Ctrl - / Ctrl 0 | Bigger / smaller / back to 100%; the window grows or shrinks with it |

**Scale:** at 100% the shop's icons are the size Dota draws its own shop icons, worked out
from the height of Dota's window (or of the screen, when Dota is closed). 90% to 150% are
relative to that. **Height:** the window is tall enough to show every tab without
scrolling, but never taller than Dota's own shop, so it does not cover the minimap, the
hero portrait or the stash; at larger scales the tallest tabs scroll instead.

The first time, the window opens against the right edge, just below the top of Dota's
game area. After that it opens where you left it, on any monitor, so it can live on a
second screen. Its position is locked by default: turn off **Lock window position** in
the gear menu to move it, and turn it back on to keep it there. Windows' title bar is
hidden by default, with minimize and close in the shop's top row; turn off **Hide the
title bar** in the gear menu to bring it back. Without it, drag the empty part of the
top row, the tabs or the recipe panel's header. The
scale, the recipe panel and the height rule above set the window's size, and the window
always stays inside its screen.

Settings are saved in `%APPDATA%\midway-helper\settings.json`.
The recipe panel starts collapsed by default.

### Detect your hero

![The connection screen, with Browse the shop at the bottom](docs/connection.png)

1. On the compact connection screen, choose **Install GSI configuration**. The screen shows
   whether Dota is open and whether its launch options include GSI.
2. In Steam, open **Dota 2 → Properties → General → Launch Options**, add
   `-gamestateintegration`, and restart Dota.
3. Enter a Midway of Madness match and pick your hero. The shop opens once Dota reports
   your hero. Dota names the mode it is running; only the event's (its `dark_carnival`
   folder) counts.
   **My hero's only** in the gear menu (on by default) then filters the antiques.

The connection screen always says what is missing, such as Dota not running. **Browse
the shop** below it opens the shop without a hero, to look up any recipe. After a match
the shop also stays open. In both cases the line under the items shows Dota's state, and
**Connect** goes back to the connection screen.

For a manual install, copy [the GSI configuration](tools/gamestate_integration_midway_helper.cfg)
into `dota 2 beta/game/dota/cfg/gamestate_integration/`. The helper listens on
`127.0.0.1:47865` by default and keeps only the live hero, in memory. If
the port is occupied, choose **Use another port** on the connection screen and
restart Dota. With `--hero <name>`, the shop can open with a manually selected hero
while there is no live hero.

Midway Helper is available in the notification area while it runs and keeps receiving
updates when the window is closed to the tray. Click its icon or launch
the executable again to reopen the same window. Right-click the tray icon and choose
**Exit** to quit. The overlay hotkey resumes when you reopen the window if overlay
mode is enabled.

### Overlay mode

Overlay mode is enabled by default. Run Dota in **Borderless Window** mode (Options ›
Video): in exclusive fullscreen nothing can show over the game, and the app says so on the
connection screen, under the items and in the gear menu.
Press your Dota shop key once to show Midway Helper and again to hide it. As with Dota's
shop, a left click anywhere outside the panel or Esc also hides it. Dota keeps keyboard focus
while you click recipes. Switching away from Dota hides the panel.
To return to a normal window, open the gear menu while the overlay is visible and turn
it off.

If the setting is disabled, bind the shop to a supported key such as the key under Esc
or F4 in Dota, then restart Midway Helper.

**Unconfirmed event items:** the event's files also define 16 items of their own besides
the antiques: hero items (such as Bandit's Arbalest for Hoodwink), event versions of
Tranquil Boots and Boots of Bearing, and a few more. Four Techies items among them have no
image anywhere in the game. None has been seen in matches yet, so they are hidden by
default; **Show unconfirmed event items** in the gear menu shows them.

## Is it safe to use with Dota running?

The app runs in a separate window. It uses built-in event data, Dota's font, and your saved
key bindings. In overlay mode, it checks which window is active and whether the shop key
is pressed through Windows. GSI data comes from Dota through a local-only connection.
The setup button creates a separate GSI configuration file. To tell fullscreen from
borderless, it reads Dota's `video.txt`. Unless you turn it off, it asks GitHub for the
latest version at startup and every 12 hours; see the
[privacy policy](CODE_SIGNING.md#privacy-policy). Until Dota reports a hero,
the app asks Windows every few seconds for the options Dota was started with, to tell
whether `-gamestateintegration` is set; it stops once a hero is known or the window is
in the tray. The helper does not read the game's memory or inject anything into it.

## Uninstall

Close it from the tray icon (**Exit**) and delete the executable. To remove everything it
created, also delete the `%APPDATA%\midway-helper` folder (its settings) and, if you
installed Game State Integration, `gamestate_integration_midway_helper.cfg` from
`dota 2 beta/game/dota/cfg/gamestate_integration/`.

## Code signing policy

Releases are built from this repository's source by GitHub Actions and are being set up
for free code signing through SignPath Foundation. See the
[code signing policy](CODE_SIGNING.md), including the team roles and the privacy policy.

## Building

You need [Rust](https://rustup.rs). With the default Windows toolchain (MSVC, which needs the
Visual Studio Build Tools) nothing else is required:

```bash
cargo build --release        # target/release/midway-helper.exe, a single file
cargo run --release -- --select item_dc_trident   # opens with an item shown
cargo run --release -- --hero hoodwink            # fallback when GSI has no live hero
cargo test --release
```

With the `x86_64-pc-windows-gnu` toolchain you need a full MinGW-w64 (WinLibs, for
example): copy `.cargo/config.example.toml` to `.cargo/config.toml` and set your paths.

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) as well. It goes to
`target/installer`:

```powershell
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" /DAppVersion=0.8.0 installer\midway-helper.iss
```

### GitHub releases

Releases are built by the [release workflow](.github/workflows/release.yml), not on a
developer's PC. Set the version in `Cargo.toml`, write the notes in
`docs/release-notes/vX.Y.Z.md`, push, and push a tag `vX.Y.Z` on that commit. The workflow
tests, builds the program with the MSVC toolchain and then its installer, tries installing,
updating and uninstalling, signs both files through SignPath once that is set up (see the
[code signing policy](CODE_SIGNING.md)), attests the build's provenance, and publishes the
release with `MidwayHelper-Setup-vX.Y.Z.exe` and its SHA-256. The updater inside the app
looks for that name. Running the workflow by hand
builds and signs without publishing.

`./tools/build-release.ps1` still builds the program locally, for testing.

## Game data

The items, recipes, hero pools, names and icons in `data/` are generated from the Dota 2
game files by `tools/extract_data.py`. Run it again after a Dota patch to update them (for
example, once the Techies items get their images). The steps are in
[tools/README.md](tools/README.md).

## Builds data

The builds come from the **Run Advisor** of [Midway of Madness](https://midwaymadness.org),
an independent fan site that works them out from the winning runs its community uploads.
Thanks to its team. Names, texts and icons are the game's. The steps to update them are in [tools/README.md](tools/README.md).

## License

The code is licensed under the GNU General Public License v3.0 or later; see
[LICENSE](LICENSE).

Dota 2, Midway of Madness, item names and item images are the property of Valve
Corporation and are not covered by that license. This is a fan project, not affiliated
with or endorsed by Valve.
