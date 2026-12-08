# Midway Helper

Recipe viewer for Midway of Madness, the Dark Carnival event mode in Dota 2. The mode has
no classic shop, so antiques never show what they are built from. This app does: it is a
separate window laid out like Dota's in-game shop, with the full recipe of every item.

![Midway Helper: recipe panel on the left, shop on the right](docs/screenshot.png)

## Features

- **A shop like Dota's:** search box, the Basics and Upgrades tabs with Dota's own
  categories (only the items that exist in the mode), and an **Event** tab in place of
  Neutrals with the 27 antiques, the antiques that go into other antiques, and the event's
  hero items. The recipe tree of the selected item sits under the grid, as in the game.
- **Recipe panel** next to the shop, styled after Dota's item tooltip: the recipe unfolded
  down to basic items, every way to build it, and what it goes into.
- **My hero only:** each hero gets its own item pool in this mode. With this option the shop
  shows what your hero can get, plus the parts needed to build it. Game State Integration
  detects your hero in Dota and shows your carried items under the shop grid.
- **Spanish and English**, with Dota's official item names in each language.
- Uses Dota's font (Radiance), loaded from your Dota install; it is not shipped with the app.
- Shows your Dota shop key, read from your key bindings.

## Controls

| Control | What it does |
|---|---|
| « / » (left of the search box) | Hides or shows the recipe panel; the window shrinks to the shop alone |
| Layout button | Toggles between the grid and columns |
| Gear | All items or my hero only, items not out yet, language, shop side, scale, title bar, position lock, and overlay mode. Also on the connection screen |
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
the gear menu to move it, and turn it back on to keep it there. With the title bar
hidden, drag the empty part of the top row, the tabs or the recipe panel's header. The
scale, the recipe panel and the height rule above set the window's size, and the window
always stays inside its screen.

Settings are saved in `%APPDATA%\midway-helper\settings.json`.
The recipe panel starts collapsed by default.

### Detect your hero and inventory

1. On the compact connection screen, choose **Install GSI configuration**. The screen shows
   whether Dota is open and whether its launch options include GSI.
2. In Steam, open **Dota 2 → Properties → General → Launch Options**, add
   `-gamestateintegration`, and restart Dota.
3. Enter a match and pick your hero. The shop opens once Dota reports your hero.
   Enable **My hero only** in the gear menu to filter the shop. Click an inventory
   item to open its recipe if the shop has it.

The connection screen always says what is missing, such as Dota not running. **Browse
the shop** below it opens the shop without a hero, to look up any recipe. After a match
the shop also stays open. In both cases the line under the items shows Dota's state, and
**Connect** goes back to the connection screen.

For a manual install, copy [the GSI configuration](tools/gamestate_integration_midway_helper.cfg)
into `dota 2 beta/game/dota/cfg/gamestate_integration/`. The helper listens on
`127.0.0.1:47865` by default and keeps the live hero and inventory in memory. If
the port is occupied, choose **Use another port** on the connection screen and
restart Dota. With `--hero <name>`, the shop can open with a manually selected hero
while there is no live hero.

Midway Helper is available in the notification area while it runs and keeps receiving
updates when the window is closed to the tray. Click its icon or launch
the executable again to reopen the same window. Right-click the tray icon and choose
**Exit** to quit. The overlay hotkey resumes when you reopen the window if overlay
mode is enabled.

### Overlay mode

Overlay mode is enabled by default. Run Dota in borderless window mode.
Press your Dota shop key once to show Midway Helper and again to hide it. Dota keeps
keyboard focus while you click recipes. Switching away from Dota hides the panel.
To return to a normal window, open the gear menu while the overlay is visible and turn
it off.

If the setting is disabled, bind the shop to a supported key such as the key under Esc
or F4 in Dota, then restart Midway Helper.

**Items not out yet:** four Techies items (Demolitionist's Boots, Cluster Bomb, Explosive
Spring and Stasis Trap) are in the event files but have no image anywhere in the game, so
they don't seem to be out yet. They are hidden by default; the gear menu can show them.

## Is it safe to use with Dota running?

The app runs in a separate window. It uses built-in event data, Dota's font, and your saved
key bindings. In overlay mode, it checks which window is active and whether the shop key
is pressed through Windows. GSI data comes from Dota through a local-only connection.
The setup button creates a separate GSI configuration file. Until Dota reports a hero,
the app asks Windows every few seconds for the options Dota was started with, to tell
whether `-gamestateintegration` is set; it stops once a hero is known or the window is
in the tray. The helper does not read the game's memory or inject anything into it.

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

### GitHub releases

Run `./tools/build-release.ps1` from PowerShell to build the versioned Windows download.
Push the commit used for the build to GitHub before creating the release. Tag that commit
and use the version from `Cargo.toml` in the tag (`v0.5.0`), title (`Midway Helper 0.5.0`),
and asset name (`midway-helper-v0.5.0.exe`). Calculate the SHA-256 of the final asset
after signing, if you sign it before uploading to GitHub.

## Game data

The items, recipes, hero pools, names and icons in `data/` are generated from the Dota 2
game files by `tools/extract_data.py`. Run it again after a Dota patch to update them (for
example, once the Techies items get their images). The steps are in
[tools/README.md](tools/README.md).

## License

The code is licensed under the GNU General Public License v3.0 or later; see
[LICENSE](LICENSE).

Dota 2, Midway of Madness, item names and item images are the property of Valve
Corporation and are not covered by that license. This is a fan project, not affiliated
with or endorsed by Valve.
