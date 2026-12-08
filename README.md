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
| Grid / columns | Switches between Dota's two shop layouts |
| Gear | All items or my hero only, GSI setup, items not out yet, language, shop side, scale, title bar, and overlay mode |
| Close window | Hides Midway Helper in the Windows notification area, where **Exit** quits it |
| Click an item | Shows its recipe |
| Mouse back button | Goes back to the previous item |
| Ctrl+F / Esc | Jump to the search box / clear the search |
| Ctrl + / Ctrl - / Ctrl 0 | Bigger / smaller / back to 100%; the window grows or shrinks with it |

With the title bar hidden, drag the empty part of the top row, the tabs or the recipe
panel's header to move the window, double-click there to maximize it, and drag its edges
to resize it. Minimize and close move to the end of the top row.

Settings are saved in `%APPDATA%\midway-helper\settings.json`.

### Detect your hero and inventory

1. In Midway Helper, open the gear menu and choose **Install GSI configuration**.
2. In Steam, open **Dota 2 → Properties → General → Launch Options**, add
   `-gamestateintegration`, and restart Dota.
3. Enable **My hero only** in the gear menu. When Dota reports your hero, the filter
   updates automatically. Click an inventory item to open its recipe if the shop has it.

For a manual install, copy [the GSI configuration](tools/gamestate_integration_midway_helper.cfg)
into `dota 2 beta/game/dota/cfg/gamestate_integration/`. The helper listens on
`127.0.0.1:47865` and keeps the live hero and inventory in memory. The
`--hero <name>` option supplies a fallback when there is no live hero.

The helper keeps receiving updates in the tray. Click the Midway Helper icon to reopen
the window, or right-click it and choose **Exit** to quit. Closing the window to the tray
turns off overlay mode.

### Overlay mode

Enable **Overlay mode** in the gear menu and switch to Dota in borderless window mode.
Press your Dota shop key once to show Midway Helper and again to hide it. Dota keeps
keyboard focus while you click recipes. Switching away from Dota hides the panel.
To return to a normal window, open the gear menu while the overlay is visible and turn
it off. Midway Helper starts in normal window mode each time.

If the setting is disabled, bind the shop to a supported key such as the key under Esc
or F4 in Dota, then restart Midway Helper.

**Items not out yet:** four Techies items (Demolitionist's Boots, Cluster Bomb, Explosive
Spring and Stasis Trap) are in the event files but have no image anywhere in the game, so
they don't seem to be out yet. They are hidden by default; the gear menu can show them.

## Is it safe to use with Dota running?

The app runs in a separate window. It uses built-in event data, Dota's font, and your saved
key bindings. In overlay mode, it checks which window is active and whether the shop key
is pressed through Windows. GSI data comes from Dota through a local-only connection.
The setup button creates a separate GSI configuration file. The helper does not read
the game's memory or inject anything into it.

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
