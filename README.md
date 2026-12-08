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
  only shows what your hero can get, plus the parts needed to build it. The pools are read
  from the game files.
- **Spanish and English**, with Dota's official item names in each language.
- Uses Dota's font (Radiance), loaded from your Dota install; it is not shipped with the app.
- Shows your Dota shop key, read from your key bindings.

## Controls

| Control | What it does |
|---|---|
| « / » (left of the search box) | Hides or shows the recipe panel; the window shrinks to the shop alone |
| Grid / columns | Switches between Dota's two shop layouts |
| Gear | All items or my hero only, items not out yet, language, shop side, scale, title bar, and overlay mode |
| Click an item | Shows its recipe |
| Mouse back button | Goes back to the previous item |
| Ctrl+F / Esc | Jump to the search box / clear the search |
| Ctrl + / Ctrl - / Ctrl 0 | Bigger / smaller / back to 100%; the window grows or shrinks with it |

With the title bar hidden, drag the empty part of the top row, the tabs or the recipe
panel's header to move the window, double-click there to maximize it, and drag its edges
to resize it. Minimize and close move to the end of the top row.

Settings are saved in `%APPDATA%\midway-helper\settings.json`.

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
is pressed through Windows. It does not read the game's memory, inject anything into it,
use the network, or change any Dota file.

## Planned

- Detect the hero you are playing and the items you have, through Dota's Game State
  Integration. Until then, `--hero <name>` sets the hero for the "my hero only" filter.

## Building

You need [Rust](https://rustup.rs). With the default Windows toolchain (MSVC, which needs the
Visual Studio Build Tools) nothing else is required:

```bash
cargo build --release        # target/release/midway-helper.exe, a single file
cargo run --release -- --select item_dc_trident   # opens with an item shown
cargo run --release -- --hero hoodwink            # sets the hero for "my hero only"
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
