"""Build the item and recipe data for the Midway of Madness helper.

Reads the event's item scripts straight from the Dota 2 install, merges them over
the base game items, attaches names and icons, and writes data/items.json plus
data/icons/*.png.

Before running, extract these from game/dota/pak01_dir.vpk into build/extracted
with Source2Viewer-CLI (see tools/README.md):
  scripts/npc/items.txt
  scripts/shops.txt
  scripts/dark_carnival_game_mode_item_pool.vdata_c   (decompiled, with -d)
  scripts/dark_carnival_game_mode.vdata_c             (decompiled, with -d)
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


TIP_PIECE = re.compile(
    r"%%|%(\w+)%|<br\s*/?>|<h1>|</h1>|<font\s+color\s*=\s*['\"]?(#[0-9a-fA-F]{6})['\"]?\s*>|</font>"
    r"|<span[^>]*>|</span>|<b>|</b>|<[^>]+>",
    re.I,
)
ACTIVE_TITLE = re.compile(r"^(Active|Toggle)\b", re.I)


def lookup(block, key):
    """A key of a KeyValues block, ignoring case as the game does."""
    if key in block:
        return block[key]
    key = key.lower()
    return next((v for k, v in block.items() if k.lower() == key), None)


def tip_value(item, key):
    """The value a tooltip shows for one of the item's variables, as Dota does: without
    a sign, and one level's number when the item is a level of a leveled item (Dagon)."""
    raw = lookup(item.get("AbilityValues") or {}, key)
    if raw is None:
        raw = lookup(item, key)
    if isinstance(raw, dict):
        raw = lookup(raw, "value")
    if not isinstance(raw, str) or not raw.strip():
        return None
    levels = raw.split()
    level = int(item.get("ItemBaseLevel", "0") or 0)
    if level and len(levels) > 1:
        levels = [levels[min(level, len(levels)) - 1]]

    def number(text):
        try:
            f = abs(float(text.rstrip("f")))
        except ValueError:
            return text
        return str(int(f)) if f == int(f) else f"{f:g}"

    return " / ".join(number(v) for v in levels)


def tip_spans(text, item):
    """A tooltip text as [text, style] pieces: style "" is plain text, "v" a value of the
    item (white in Dota) and "#rrggbb" a colour the text asks for. <br> become newlines."""
    spans, styles, pos, prev_end = [], [""], 0, -1

    def add(piece, style):
        if not piece:
            return
        if spans and spans[-1][1] == style:
            spans[-1][0] += piece
        else:
            spans.append([piece, style])

    for m in TIP_PIECE.finditer(text):
        add(text[pos : m.start()], styles[-1])
        pos = m.end()
        token = m.group(0).lower()
        if token == "%%":
            # "%value%%%" reads "25%": the percent sign belongs to the value.
            add("%", "v" if spans and spans[-1][1] == "v" and m.start() == prev_end else styles[-1])
        elif m.group(1):
            value = tip_value(item, m.group(1))
            add(value if value is not None else m.group(0), "v")
            prev_end = m.end()
        elif token.startswith("<br"):
            add("\n", styles[-1])
        elif m.group(2):
            styles.append(m.group(2).lower())
        elif token.startswith("<span") or token == "<b>":
            styles.append("v")
        elif token in ("</font>", "</span>", "</b>") and len(styles) > 1:
            styles.pop()
    add(text[pos:], styles[-1])
    # Tidy the spaces the game files leave around line breaks and at either end.
    for span in spans:
        span[0] = re.sub(r"[ \t]*\n[ \t]*", "\n", GENDER_MARK.sub("", span[0]).replace(" ", " "))
    while spans and not spans[0][0].strip():
        spans.pop(0)
    while spans and not spans[-1][0].strip():
        spans.pop()
    if spans:
        spans[0][0] = spans[0][0].lstrip()
        spans[-1][0] = spans[-1][0].rstrip()
    return spans


def plain(text):
    return re.sub(r"\s+", " ", GENDER_MARK.sub("", re.sub(r"<[^>]+>", "", text))).strip()


def tooltip(item_id, item, tokens, fallback, active_sections=None):
    """What Dota's item tooltip shows: the stat bonuses, each ability (Active: ...,
    Passive: ...) with its text, the notes and the lore. `fallback` fills in the
    tokens a translation lacks. `active_sections` names the abilities that take the
    cooldown and mana cost; it is worked out from the English titles."""

    def token(suffix):
        key = f"dota_tooltip_ability_{item_id}{suffix}".lower()
        return tokens.get(key) if key in tokens else fallback.get(key)

    stats = []
    for key in item.get("AbilityValues") or {}:
        line = token(f"_{key}")
        m = re.match(r"^(%?)([+-])\s*(.+)$", line or "")
        value = tip_value(item, key)
        if not m or value in (None, "0"):
            continue
        percent, sign, label = m.groups()
        if label.startswith("$"):
            var = f"dota_ability_variable_{label[1:]}"
            label = tokens.get(var) or fallback.get(var) or label[1:]
        stats.append({"value": f"{sign}{value}{'%' if percent else ''}", "label": plain(label)})

    description = token("_description") or ""
    # The Latin American texts open a few descriptions with the item's English name, as
    # they do every lore; the tooltip already starts with the item's name.
    description = re.sub(r"^\s*En inglés:.*?\.(\s*<br\s*/?>)*", "", description, flags=re.I | re.S)
    parts = re.split(r"<h1>(.*?)</h1>", description, flags=re.I | re.S)
    sections = [("", parts[0])] + list(zip(parts[1::2], parts[2::2]))
    abilities = []
    for title, body in sections:
        text = tip_spans(body, item)
        if title.strip() or text:
            abilities.append({"title": plain(title), "text": text, "cooldown": "", "mana": ""})
    # Counted among the titled sections, which the translations keep in the same order.
    titled = [a for a in abilities if a["title"]]
    if active_sections is None:
        active_sections = [i for i, a in enumerate(titled) if ACTIVE_TITLE.match(a["title"])]
    for i in active_sections:
        if i < len(titled):
            for field, key in (("cooldown", "AbilityCooldown"), ("mana", "AbilityManaCost")):
                value = tip_value(item, key)
                if value and value != "0":
                    titled[i][field] = value

    notes = []
    for n in range(10):
        note = token(f"_note{n}")
        if note:
            notes.append(tip_spans(note, item))
    lore = plain(token("_lore") or "")
    return {"stats": stats, "abilities": abilities, "notes": [n for n in notes if n], "lore": lore}, active_sections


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


def hero_pools(path):
    """Each hero's item pool in the event: the Dota items and the antiques the mode
    offers that hero. Read from scripts/dark_carnival_game_mode_item_pool.vdata, a KV3
    file; its souvenir lists are left out, as souvenirs are not shop items."""
    text = path.read_text(encoding="utf-8")
    pools = {}
    for block in re.split(r"m_sHeroName\s*=\s*", text)[1:]:
        hero = re.match(r'"([^"]+)"', block).group(1)
        names = set()
        for m in re.finditer(r"\b(?:m_Items|m_Antiques)\s*=\s*\{\s*m_vecItemNames\s*=\s*\[(.*?)\]", block, re.S):
            names.update(re.findall(r'"([^"]+)"', m.group(1)))
        pools[hero] = names
    return pools


def offer_upgrades(path):
    """The items a hero can only build after a limited time offer, as {hero: {ids}}.

    The shop's limited time offers sell some items to heroes that do not have them in their
    pool, and m_mapLimitedTimeOfferUpgrades in scripts/dark_carnival_game_mode.vdata names
    what that hero can then make of it: Axe gets Force Boots once it owns a Force Staff.
    No hero named there has the upgrade in its own pool."""
    text = path.read_text(encoding="utf-8")
    start = text.index("m_mapLimitedTimeOfferUpgrades")
    upgrades = {}
    # The map runs up to the next key at its own depth (two tabs).
    for hero, item in re.findall(r'(npc_dota_hero_\w+)\s*=\s*"(item_\w+)"', re.split(r"\n\t\t}", text[start:], maxsplit=1)[0]):
        upgrades.setdefault(hero, set()).add(item)
    return upgrades


def merge_override(item, override):
    """Lay an item's block of npc_abilities_override.txt over its definition, the way the
    game does: values merge one by one, and a value whose override only adds flags
    ("apply_stat_bonus") keeps its number."""
    merged = dict(item)
    for key, value in override.items():
        old = merged.get(key)
        if isinstance(value, dict):
            if old is not None and not isinstance(old, dict):
                old = {"value": old}
            merged[key] = merge_override(old or {}, value)
        elif isinstance(old, dict):
            merged[key] = {**old, "value": value}
        else:
            merged[key] = value
    return merged


def hero_items(items, event, recipes, used_in, out_items, heroes, tokens_en):
    """The event's hero items, which are in no pool: each one builds on a "tome", an
    item tied to one of a hero's abilities (DarkCarnivalTomeLinkedAbility).

    An item is that hero's when it takes the tome as a part, carries all of the tome's
    values, or its tooltip names the tome's ability or the hero. Items built from a hero
    item belong to that hero too. Returns {item id: {hero ids}}.
    """

    def hero_of(ability):
        found = [h for h in heroes if ability.startswith(h.removeprefix("npc_dota_hero_") + "_")]
        return max(found, key=len) if found else None

    def ability_name(ability):
        return tokens_en.get(f"dota_tooltip_ability_{ability}") or tokens_en.get(
            f"dota_tooltip_ability_{ability.removesuffix('_dc')}"
        )

    def values(item):
        v = item.get("AbilityValues")
        return set(v) if isinstance(v, dict) else set()

    def names(text, phrase):
        return bool(phrase) and re.search(rf"(?<!\w){re.escape(phrase)}(?!\w)", text) is not None

    tomes = {}
    for tome_id, tome in items.items():
        hero = hero_of(tome.get("DarkCarnivalTomeLinkedAbility", ""))
        if tome.get("DarkCarnivalTome") == "1" and hero:
            tomes[tome_id] = (hero, ability_name(tome["DarkCarnivalTomeLinkedAbility"]), values(tome))

    owners = {}
    for item_id in out_items:
        if item_id not in event:
            continue
        item = items[item_id]
        tooltip = " ".join(
            tokens_en.get(f"dota_tooltip_ability_{item_id}_{part}", "")
            for part in ("description", "note0", "note1", "note2", "note3")
        )
        parts = {c for alt in recipes.get(item_id, []) for c in alt["components"]}
        found = set()
        for tome_id, (hero, ability, tome_values) in tomes.items():
            if (
                item_id == tome_id
                or tome_id in parts
                or (tome_values and tome_values <= values(item))
                or names(tooltip, ability)
            ):
                found.add(hero)
        found.update(h for h in heroes if names(tooltip, tokens_en.get(f"{h}:n")))
        if found:
            owners[item_id] = found

    # What is built from a hero item is that hero's as well.
    stack = list(owners)
    while stack:
        item_id = stack.pop()
        for parent in used_in.get(item_id, ()):
            if parent in out_items and not owners[item_id] <= owners.get(parent, set()):
                owners.setdefault(parent, set()).update(owners[item_id])
                stack.append(parent)
    return owners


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

    # The event changes some of Dota's items in a file of its own: it brings back the
    # Necronomicon, turns Vampire Fangs and Broom Handle into antiques, and gives Rod of
    # Atos and Gleipnir their damage and a shorter cooldown.
    for item_id, block in kv.load(event_npc / "npc_abilities_override.txt")["DOTAAbilities"].items():
        if item_id in items and isinstance(block, dict):
            items[item_id] = merge_override(items[item_id], block)

    loc = EXTRACTED / "resource" / "localization"
    # Since the December 9 2026 update, the event's own strings (its item names, tooltips
    # and lore) live in the event's folder, read in place like its scripts.
    event_loc = args.dota / "game" / "dota_addons" / "dark_carnival" / "resource"
    names_en = load_tokens(*(loc / f"{f}_english.txt" for f in ("abilities", "items", "dark_carnival_game_mode")),
                           event_loc / "addon_english.txt")
    names_es = load_tokens(*(loc / f"{f}_latam.txt" for f in ("abilities", "items", "dark_carnival_game_mode")),
                           event_loc / "addon_latam.txt")
    ui_en = load_tokens(loc / "dota_english.txt", loc / "dark_carnival_game_mode_english.txt", event_loc / "addon_english.txt")
    ui_es = load_tokens(loc / "dota_latam.txt", loc / "dark_carnival_game_mode_latam.txt", event_loc / "addon_latam.txt")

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
    # pool. The heroes' pools add a few the mode does not scale (Starforge, since the
    # December 9 2026 update); Aghanim's Shard is not built from anything, and stays
    # out as before. Take those plus every part needed to build them. Augments,
    # souvenirs and pickups live in the event files too, but they are not shop items.
    pools = hero_pools(EXTRACTED / "scripts" / "dark_carnival_game_mode_item_pool.vdata")
    for hero, upgrades in offer_upgrades(EXTRACTED / "scripts" / "dark_carnival_game_mode.vdata").items():
        pools.setdefault(hero, set()).update(upgrades)
    pooled = set().union(*pools.values())

    def with_parts(ids):
        found, stack = set(ids), list(ids)
        while stack:
            for alt in recipes.get(stack.pop(), []):
                for c in alt["components"]:
                    if c not in found:
                        found.add(c)
                        stack.append(c)
        return found

    # An antique no hero can get is left out: Wraith Pact and Imp Claw are flagged as
    # antiques and the mode scales them, but they are in no pool and in no recipe.
    reachable = with_parts(i for i in pooled if i in items and i != "item_aghanims_shard")
    wanted = with_parts(
        {i for i in in_mode if items.get(i, {}).get("IsAntique") != "1" or i in reachable} | reachable
    )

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
        tip_en, active = tooltip(item_id, it, names_en, {})
        tip_es, _ = tooltip(item_id, it, names_es, names_en, active)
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
            "tip_en": tip_en,
            "tip_es": tip_es,
        }

    # What each hero can get: its pool, its own hero items, the event's finished items
    # that no pool names, and every part needed to build those. Parts that no pool
    # names (the antiques that go into other antiques) come only with what needs them.
    hero_list = kv.load(event_npc / "herolist.txt")["CustomHeroList"]
    owners = hero_items(items, event, recipes, used_in, out_items, list(hero_list), names_en)
    shared = {
        i
        for i in out_items
        if i in event and i not in pooled and i not in owners and not out_items[i]["used_in"]
    }
    heroes = {}
    for hero in sorted(hero_list):
        roots = (pools.get(hero, set()) | {i for i, h in owners.items() if hero in h} | shared) & set(out_items)
        allowed, stack = set(roots), list(roots)
        while stack:
            for alt in recipes.get(stack.pop(), []):
                for c in alt["components"]:
                    if c in out_items and c not in allowed:
                        allowed.add(c)
                        stack.append(c)
        name_en = GENDER_MARK.sub("", names_en.get(f"{hero}:n", hero))
        name_es = GENDER_MARK.sub("", names_es.get(f"{hero}:n", name_en))
        heroes[hero] = {"name_en": name_en, "name_es": name_es, "items": sorted(allowed)}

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
        "heroes": heroes,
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
    print("hero items:", {i: sorted(h.removeprefix("npc_dota_hero_") for h in hs) for i, hs in sorted(owners.items())})
    print("event items in no pool, shown to every hero:", sorted(shared))
    print("pool items not in the data:", sorted(pooled - set(out_items)))
    print("heroes:", {h.removeprefix("npc_dota_hero_"): len(v["items"]) for h, v in heroes.items()})


if __name__ == "__main__":
    main()
