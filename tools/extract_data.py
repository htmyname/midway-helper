"""Build the item and recipe data for the Midway of Madness helper.

Reads the event's item scripts straight from the Dota 2 install, merges them over
the base game items, attaches names and icons, and writes data/items.json plus
data/icons/*.png.

Before running, extract these from game/dota/pak01_dir.vpk into build/extracted
with Source2Viewer-CLI (see tools/README.md):
  scripts/npc/items.txt
  scripts/shops.txt
  resource/localization/{abilities,items,dark_carnival_game_mode,dota}_{english,latam}.txt
  panorama/images/items/   (decompiled to PNG, with -d)
  panorama/images/hud/reborn/gold_small_psd.vtex_c          (with -d)
  panorama/images/control_icons/icon_search_png.vtex_c      (with -d)
  panorama/images/control_icons/gear_png.vtex_c             (with -d)

Usage:
  py tools/extract_data.py [--dota "C:/.../dota 2 beta"]
"""

import argparse
import json
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import kv  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
EXTRACTED = ROOT / "build" / "extracted"
OUT = ROOT / "data"
DEFAULT_DOTA = Path("C:/Program Files (x86)/Steam/steamapps/common/dota 2 beta")


def load_tokens(*files):
    """Localization tokens, keyed in lower case (the game ignores case here)."""
    tokens = {}
    for f in files:
        if f.exists():
            block = kv.load(f).get("lang", {}).get("Tokens", {})
            tokens.update({k.lower(): v for k, v in block.items() if isinstance(v, str)})
    return tokens


GENDER_MARK = re.compile(r"#\|[a-z]+\|#")
LEVELED = re.compile(r"^item_(dagon|necronomicon)_(\d)$")


def item_name(tokens, item_id, level_word):
    key = f"dota_tooltip_ability_{item_id}".lower()
    name = (
        tokens.get(key)
        # Neutral items keep their name under a ":n" variant of the key...
        or tokens.get(key + ":n")
        # ...or under an older item key.
        or tokens.get(f"dota_item_{item_id[len('item_'):]}".lower())
    )
    if not name:
        return None
    # Spanish names carry grammatical gender marks such as "#|f|#", and some use a
    # no-break space, which would stop the name from wrapping between words.
    name = GENDER_MARK.sub("", name).replace(" ", " ").strip()
    # Dagon 2-5 and Necronomicon 2-3 share the level-1 name, so add the level.
    # Book of the Dead (necronomicon_4) has a name of its own and keeps it.
    m = LEVELED.match(item_id)
    if m and m.group(2) != "1":
        base = tokens.get(f"dota_tooltip_ability_item_{m.group(1)}") or tokens.get(
            f"dota_tooltip_ability_item_{m.group(1)}_1"
        )
        if base and GENDER_MARK.sub("", base).strip() == name:
            name = f"{name} ({level_word} {m.group(2)})"
    return name


def icon_path(item_id, item):
    tex = item.get("AbilityTextureName") or item_id
    if tex.startswith("item_"):
        tex = tex[len("item_"):]
    return EXTRACTED / "panorama" / "images" / "items" / f"{tex}_png.png"


def requirement_alternatives(recipe):
    reqs = recipe.get("ItemRequirements")
    if not isinstance(reqs, dict):
        return []
    alts = []
    for key in sorted(reqs):
        parts = [p.strip() for p in reqs[key].split(";") if p.strip()]
        # A trailing "*" in the game files marks a component that may be in any
        # state (charges, toggles); for building purposes it is the same item.
        alts.append([p.rstrip("*") for p in parts])
    return alts


# Dota's shop tabs and the shops.txt categories each one shows, in the game's order.
BASICS_CATEGORIES = ["consumables", "attributes", "weapons_armor", "misc", "secretshop"]
UPGRADES_CATEGORIES = ["basics", "support", "magics", "defense", "weapons", "artifacts"]
NUMBERED = re.compile(r"^(item_\w+?)_\d$")


def shop_categories(path):
    """Category name -> item ids, in the order the game lists them. shops.txt repeats
    the "item" key in every block, which kv.load would collapse to the last one."""
    text = re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8"))
    return {
        m.group(1): re.findall(r'"item"\s+"(item_\w+)"', m.group(2))
        for m in re.finditer(r'"(\w+)"\s*\{([^{}]*)\}', text)
    }


def build_shop(out_items, cats, text):
    """The shop as the app shows it: Dota's Basics and Upgrades tabs limited to the
    items of the mode, and in place of Dota's Neutrals tab, the event's own items."""

    def by_cost(ids):
        return sorted(ids, key=lambda i: (out_items[i]["cost"], i))

    placed = set()

    def tab_categories(names):
        result = []
        for c in names:
            ids = list(dict.fromkeys(i for i in cats.get(c, []) if i in out_items))
            key = "DOTA_SHOP_NAME_SECRET" if c == "secretshop" else f"DOTA_SUBSHOP_{c.upper()}"
            result.append({**text(key, c), "items": ids})
            placed.update(ids)
        return result

    basics = tab_categories(BASICS_CATEGORIES)
    upgrades = tab_categories(UPGRADES_CATEGORIES)

    antiques = [i for i, v in out_items.items() if v["antique"]]
    # Antiques that are also a part of another item.
    upgradable = [i for i in antiques if out_items[i]["used_in"]]
    final = [i for i in antiques if i not in upgradable]
    event = [i for i, v in out_items.items() if v["event_item"] and not v["antique"]]
    placed.update(antiques, event)

    # Items of the mode that Dota's shop does not list. Higher levels (Dagon 2-5)
    # go right after their first level; the rest to an "Others" category.
    other_basics, other_upgrades = [], []
    for i in sorted(i for i in out_items if i not in placed):
        m = NUMBERED.match(i)
        home = m and next((c for c in upgrades + basics if m.group(1) in c["items"]), None)
        if home:
            items = home["items"]
            last = max(k for k, x in enumerate(items) if x == m.group(1) or NUMBERED.match(x) and x.startswith(m.group(1) + "_"))
            items.insert(last + 1, i)
        elif out_items[i]["recipes"]:
            other_upgrades.append(i)
        else:
            other_basics.append(i)
    others = {"name_en": "Others", "name_es": "Otros"}
    if other_basics:
        basics.append({**others, "items": by_cost(other_basics)})
    if other_upgrades:
        upgrades.append({**others, "items": by_cost(other_upgrades)})

    tabs = [
        {"id": "basics", **text("DOTA_Shop_Category_Basics", "Basics"), "categories": basics},
        {"id": "upgrades", **text("DOTA_Shop_Category_Upgrades", "Upgrades"), "categories": upgrades},
        {
            "id": "antiques",
            # Named for the whole tab, which also holds the event items; "Antigüedades"
            # did not fit beside the other two.
            "name_en": "Event",
            "name_es": "Evento",
            "categories": [
                {"name_en": "Antiques", "name_es": "Antigüedades", "items": by_cost(final)},
                {"name_en": "Upgradable", "name_es": "Mejorables", "items": by_cost(upgradable)},
                {"name_en": "Event items", "name_es": "Objetos del evento", "items": by_cost(event)},
            ],
        },
    ]
    for tab in tabs:
        tab["categories"] = [c for c in tab["categories"] if c["items"]]
    return tabs


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dota", type=Path, default=DEFAULT_DOTA)
    args = ap.parse_args()

    event_npc = args.dota / "game" / "dota_addons" / "dark_carnival" / "scripts" / "npc"
    base = kv.load(EXTRACTED / "scripts" / "npc" / "items.txt")["DOTAAbilities"]
    event = kv.load(event_npc / "npc_items_custom.txt")["DOTAAbilities"]
    in_mode = set(kv.load(event_npc / "npc_items_levels_override.txt")["DOTAAbilities"])

    # The event's definition of an item replaces the base one key by key.
    items = {}
    for src in (base, event):
        for item_id, block in src.items():
            if isinstance(block, dict):
                merged = dict(items.get(item_id, {}))
                merged.update(block)
                items[item_id] = merged

    loc = EXTRACTED / "resource" / "localization"
    names_en = load_tokens(*(loc / f"{f}_english.txt" for f in ("abilities", "items", "dark_carnival_game_mode")))
    names_es = load_tokens(*(loc / f"{f}_latam.txt" for f in ("abilities", "items", "dark_carnival_game_mode")))
    ui_en = load_tokens(loc / "dota_english.txt", loc / "dark_carnival_game_mode_english.txt")
    ui_es = load_tokens(loc / "dota_latam.txt", loc / "dark_carnival_game_mode_latam.txt")

    def text(key, fallback):
        """A string of the game's own interface, in both languages."""
        en = ui_en.get(key.lower(), fallback)
        return {"name_en": en, "name_es": ui_es.get(key.lower(), en)}

    # Recipes, grouped by the item they produce.
    recipes = {}
    for rid, r in items.items():
        if r.get("ItemRecipe") != "1" or r.get("IsObsolete") == "1" or not r.get("ItemResult"):
            continue
        own_cost = int(float(r.get("ItemCost", "0") or 0))
        for parts in requirement_alternatives(r):
            # Some recipes name another recipe scroll as a part (Dagon levels).
            scrolls = [p for p in parts if p.startswith("item_recipe_")]
            components = [p for p in parts if not p.startswith("item_recipe_")]
            scroll_cost = own_cost + sum(int(float(items.get(s, {}).get("ItemCost", "0") or 0)) for s in scrolls)
            recipes.setdefault(r["ItemResult"], []).append(
                {"components": components, "scroll_cost": scroll_cost}
            )

    # The levels file lists every item the mode scales, which is the mode's item
    # pool. Take those plus every part needed to build them. Augments, souvenirs
    # and pickups live in the event files too, but they are not shop items.
    wanted = set(in_mode)
    stack = list(wanted)
    while stack:
        for alt in recipes.get(stack.pop(), []):
            for c in alt["components"]:
                if c not in wanted:
                    wanted.add(c)
                    stack.append(c)

    def listed_cost(item_id):
        return int(float(items.get(item_id, {}).get("ItemCost", "0") or 0))

    # The real price of a built item is its parts plus the scroll, worked out
    # all the way down. The ItemCost in the files is sometimes stale or missing
    # for built items (Vampire Fangs, Broom Handle), so it is only a fallback.
    total = {}

    def total_cost(item_id, seen=()):
        if item_id in total:
            return total[item_id]
        alts = recipes.get(item_id)
        if not alts or item_id in seen:
            value = listed_cost(item_id)
        else:
            alt = alts[0]
            value = alt["scroll_cost"] + sum(total_cost(c, seen + (item_id,)) for c in alt["components"])
        total[item_id] = value
        return value

    for alts in recipes.values():
        for alt in alts:
            alt["build_cost"] = alt["scroll_cost"] + sum(total_cost(c) for c in alt["components"])

    used_in = {}
    for result, alts in recipes.items():
        for alt in alts:
            for c in alt["components"]:
                used_in.setdefault(c, set()).add(result)

    (OUT / "icons").mkdir(parents=True, exist_ok=True)
    # Shared UI icons: the recipe scroll, and the empty slot used for items
    # that have no icon of their own.
    images = EXTRACTED / "panorama" / "images"
    for src, dst in (
        ("items/recipe_png.png", "_recipe.png"),
        ("items/emptyitembg_png.png", "_empty.png"),
        ("hud/reborn/gold_small_psd.png", "_gold.png"),
        ("control_icons/icon_search_png.png", "_search.png"),
        ("control_icons/gear_png.png", "_gear.png"),
    ):
        shutil.copyfile(images / src, OUT / "icons" / dst)
    out_items, missing_icons, missing_names = {}, [], []
    for item_id in sorted(wanted):
        it = items.get(item_id)
        if not it or it.get("ItemRecipe") == "1":
            continue
        if it.get("IsObsolete") == "1" and item_id not in recipes and item_id not in used_in:
            continue
        name_en = item_name(names_en, item_id, "level")
        name_es = item_name(names_es, item_id, "nivel") or name_en
        if not name_en:
            missing_names.append(item_id)
        src_icon = icon_path(item_id, it)
        icon = None
        if src_icon.exists():
            icon = f"icons/{item_id}.png"
            shutil.copyfile(src_icon, OUT / icon)
        else:
            missing_icons.append(item_id)
        has_recipe = item_id in recipes
        out_items[item_id] = {
            "name_en": name_en or item_id,
            "name_es": name_es or item_id,
            "cost": total_cost(item_id),
            "listed_cost": listed_cost(item_id),
            "icon": icon,
            "antique": it.get("IsAntique") == "1" and has_recipe and item_id in in_mode,
            "antique_flag": it.get("IsAntique") == "1",
            "in_mode": item_id in in_mode,
            "event_item": item_id in event,
            # The event's hero items that are live all have an image. A few (Techies'
            # four) have none assigned anywhere in the game files: content that is not
            # out yet. The app hides them unless the player asks to see them.
            "unreleased": item_id in event and icon is None,
            "recipes": recipes.get(item_id, []),
            "used_in": sorted(used_in.get(item_id, [])),
        }

    ui = {
        key: text(token, fallback)
        for key, token, fallback in (
            ("search", "DOTA_Shop_Search_Field_Default", "Search Items"),
            ("search_results", "DOTA_Shop_Search_Results_Title", "Search Results"),
            ("no_results", "DOTA_Shop_Search_No_Results", "No matches were found."),
            ("recipe", "DOTA_Shop_Recipe", "Recipe"),
            ("antique", "DarkCarnival_Tooltip_Antique", "Antique"),
        )
    }
    data = {
        "source": "Dota 2 game files (dark_carnival addon + pak01)",
        "ui": ui,
        "shop": build_shop(out_items, shop_categories(EXTRACTED / "scripts" / "shops.txt"), text),
        "items": out_items,
    }
    (OUT / "items.json").write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")

    antiques = [k for k, v in out_items.items() if v["antique"]]
    print(f"items: {len(out_items)}  with recipe: {sum(1 for v in out_items.values() if v['recipes'])}  antiques: {len(antiques)}")
    print(f"missing icons ({len(missing_icons)}): {missing_icons}")
    print(f"missing names ({len(missing_names)}): {missing_names}")
    for tab in data["shop"]:
        cats = ", ".join(f"{c['name_en']} {len(c['items'])}" for c in tab["categories"])
        print(f"tab {tab['name_en']}: {cats}")
    print("ui:", {k: v["name_es"] for k, v in ui.items()})


if __name__ == "__main__":
    main()
