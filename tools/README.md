# Data tools

`extract_data.py` builds `data/items.json` and `data/icons/` from the Dota 2 install.
Run it again after every Dota patch.

## Sources

- **Recipes and costs** come from the event's own scripts, read in place:
  `game/dota_addons/dark_carnival/scripts/npc/npc_items_custom.txt` (plus its `#base` files).
  Antiques carry `"IsAntique" "1"`.
- **The event's changes to Dota's items** are in `npc_abilities_override.txt` in the same
  folder, laid over the base items value by value: it makes Vampire Fangs, Broom Handle and
  the Necronomicon antiques, brings back the Necronomicon's recipes, and changes numbers
  (Rod of Atos and Gleipnir deal damage and have a 10 second cooldown).
- **The mode's item pool** is `npc_items_levels_override.txt` in the same folder: it lists
  every item the mode scales. An antique counts only if it is in this list, has a recipe and
  some hero can get it, which gives 36 since the December 23 2026 update. The game's
  achievement counts 26 of them (the finished ones and Vambrace) and asks for 22. The other
  items flagged `IsAntique` are old neutral items with no recipe, plus Imp Claw (obsolete),
  Grove Bow and Wraith Pact (each has a recipe but is in no hero's pool).
- **Each hero's item pool** is `scripts/dark_carnival_game_mode_item_pool.vdata_c` in the
  base VPK: per hero, the Dota items and the antiques the mode offers it. The event's hero
  items (Bandit's Arbalest and the like) are in no pool; each builds on a "tome" tied to one
  of a hero's abilities (`DarkCarnivalTomeLinkedAbility` in the event's item scripts), and is
  given to that hero when it takes the tome as a part, carries all of the tome's values, or
  its tooltip names the tome's ability or the hero.
- **Limited time offers** are in `scripts/dark_carnival_game_mode.vdata_c` in the base VPK.
  `m_mapLimitedTimeOfferUpgrades` names, per hero, an antique outside its pool that it can
  build once an offer sells it the base item: Force Boots from Force Staff, Telescope from
  Aether Lens. They count as that hero's.
- **The event's own strings** (its item names, tooltips and lore) are in the event's
  folder too, in `resource/addon_{english,latam}.txt`, since the December 9 2026 update.
  Items the heroes' pools name but the mode does not scale (Starforge) are taken from the
  pools.
- **Base items, names and icons** are packed in `game/dota/pak01_dir.vpk` and must be
  extracted first, as below.
- **The shop's tabs and categories** come from `scripts/shops.txt` in the same VPK, with
  their names and the shop's own interface strings ("Buscar objetos", "Receta"…) from
  `dota_{english,latam}.txt`. The gold coins and the magnifier are the shop's own images.

## Extracting from the VPK

Get `cli-windows-x64.zip` from the ValveResourceFormat releases on GitHub
(https://github.com/ValveResourceFormat/ValveResourceFormat/releases) and unzip it.
Then, from the project root:

```bash
S=path/to/Source2Viewer-CLI.exe
V="C:/Program Files (x86)/Steam/steamapps/common/dota 2 beta/game/dota/pak01_dir.vpk"
L=resource/localization
"$S" -i "$V" -o build/extracted -q -f "scripts/npc/items.txt,scripts/shops.txt,$L/abilities_english.txt,$L/abilities_latam.txt,$L/items_english.txt,$L/items_latam.txt,$L/dark_carnival_game_mode_english.txt,$L/dark_carnival_game_mode_latam.txt,$L/dota_english.txt,$L/dota_latam.txt"
"$S" -i "$V" -o build/extracted -q -d --threads 4 -f "panorama/images/items/"
"$S" -i "$V" -o build/extracted -q -d -f "scripts/dark_carnival_game_mode_item_pool.vdata_c,scripts/dark_carnival_game_mode.vdata_c"
"$S" -i "$V" -o build/extracted -q -d -f "panorama/images/hud/reborn/gold_small_psd.vtex_c,panorama/images/control_icons/icon_search_png.vtex_c,panorama/images/control_icons/gear_png.vtex_c"
py tools/extract_data.py
```

## Builds

`build_builds.py` writes `data/builds.json`: three builds for each hero, around the first
three souvenirs the Run Advisor of https://midwaymadness.org lists for it. Without builds in
the file, the app hides the tab.

The app, README.md and the release notes credit Run Advisor with a link to the site.

1. **Capture the builds** from the Run Advisor page, in a browser: for each hero, pick each
   of the first three souvenirs in its list and note the items of each act, the augments
   and the swap options. Go slowly, about one request every 20 seconds, and stop if the
   site answers 429. Save them as `build/builds_capture.json`, in the format at the top of
   the script.
2. **Extract the ability icons** from the VPK, without `-d` (the script decodes them):
   `"$S" -i "$V" -o build/extracted -f panorama/images/spellicons/ -e vtex_c`
3. Run `py tools/build_builds.py --date YYYY-MM-DD` after `extract_data.py`. It prints
   whatever it could not match.

The game's files give everything else: souvenirs in `npc_items_relics.txt`, augments in
`npc_items_affixes.txt` and `npc_items_souvenir_affixes.txt` (the ability each one changes
and by how much at each rarity), and the labels of those values in the ability's tooltip.

## Output: `data/items.json`

Each item, keyed by its game id (`item_dc_trident`):

| field | meaning |
|---|---|
| `name_en`, `name_es` | English and Latin American Spanish names |
| `cost` | total price, from the parts and scrolls all the way down |
| `listed_cost` | the `ItemCost` in the files; for six antiques it differs from `cost` |
| `icon` | path under `data/`, or `null` (four Techies items have no icon in the game files) |
| `antique` | one of the 36 craftable antiques |
| `unreleased` | an event item with no image anywhere in the game files (Techies' four): not out yet |
| `recipes` | each way to build it: `components`, `scroll_cost` (0 means it combines on its own), `build_cost` |
| `used_in` | items this one is a part of |

Besides the items, the file holds:

- `shop`: the tabs in order (`basics`, `upgrades`, `antiques`), each with its categories
  and their item ids in the game's order. Basics and Upgrades are Dota's own categories
  limited to the mode's items; Dagon 2-5 sit after Dagon, and the few items Dota's shop does
  not list go to "Others". The third tab, shown as "Event" ("Evento"), splits into the 25
  final antiques, the 11 that are parts of other items, and the event's other items.
- `heroes`: keyed by the game's hero name (`npc_dota_hero_hoodwink`), each hero's name in
  both languages and the items it can get: its pool, its limited time offer upgrades, its hero items, the event items that no
  pool names (Divine Regalia, Stygian Desolator, Unwavering Condition), and every part needed
  to build them. The script prints the hero items it found, so a wrong match shows up.
- `ui`: interface strings from the game, in both languages.
