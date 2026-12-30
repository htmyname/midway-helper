"""Build data/builds.json: three builds for each hero of the event.

What each build holds (the souvenir it is made around, the items of each act, the augments
to look for) comes from the Run Advisor of https://midwaymadness.org: see
tools/README.md. Names, texts, numbers and icons come from Dota's own files.

Reads build/builds_capture.json, build/extracted and data/items.json (run
extract_data.py first); writes data/builds.json and the icons it needs to data/icons.

The capture is {hero: {"s": [[souvenir, tier, percent]], "b": [build]}} with the site's three
first souvenirs for each hero in its order (by use or, when it gives no percentages, by
tier), and each build as {"r": souvenir, "a": the items
of acts 1, 2, 3 and the full bag, "g": ["augment percent"], "w": other items, by name}. The
ids go without what they all start with: item_, item_dark_carnival_relic_ and
item_dark_carnival_affix_.

Usage:
  py tools/build_builds.py --date 2026-12-29 [--dota "C:/.../dota 2 beta"]
"""

import argparse
import json
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import extract_data as game  # noqa: E402
import kv  # noqa: E402
import vtex  # noqa: E402

ICON_SIZE = 64
BUILDS_PER_HERO = 3
# Values the game's tooltips show without a label of their own.
LABELS = {
    "abilitycooldown": ("Cooldown", "Tiempo de recarga", "%"),
    "abilitymanacost": ("Mana cost", "Costo de maná", "%"),
    "additional_levels": ("Extra levels", "Niveles adicionales", ""),
    "abilitycastrange": ("Cast range", "Alcance de lanzamiento", ""),
    "abilitychargerestoretime": ("Charge restore time", "Recuperación de cargas", "%"),
    "abilitydamage": ("Damage", "Daño", ""),
    "abilitycharges": ("Charges", "Cargas", ""),
    "abilityduration": ("Duration", "Duración", ""),
    "radius": ("Radius", "Radio", ""),
    "starfall_secondary_radius": ("Secondary radius", "Radio secundario", ""),
}


def percent(text):
    """"45%" as 45, "<5%" as 0, and None when the site gives none."""
    if not text:
        return None
    m = re.match(r"(\d+)%", text)
    return int(m.group(1)) if m else 0


def label(tokens, ability, key):
    """A value's label in the ability's tooltip ("%CONE DAMAGE:") as ("Cone damage", "%")."""
    for name in (ability, ability.removesuffix("_dc")):
        text = tokens.get(f"dota_tooltip_ability_{name}_{key}".lower())
        if text:
            unit = "%" if text.startswith("%") else ""
            text = game.plain(text).lstrip("%+-$ ").rstrip(": ")
            return text[:1].upper() + text[1:].lower(), unit
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dota", type=Path, default=game.DEFAULT_DOTA)
    ap.add_argument("--date", required=True, help="the day the builds were captured")
    args = ap.parse_args()

    capture = json.loads((game.ROOT / "build" / "builds_capture.json").read_text(encoding="utf-8"))
    data = json.loads((game.OUT / "items.json").read_text(encoding="utf-8"))
    items, heroes = data["items"], data["heroes"]
    by_name = {v["name_en"]: k for k, v in reversed(items.items())}

    event = args.dota / "game" / "dota_addons" / "dark_carnival"
    npc = event / "scripts" / "npc"
    relics = kv.load(npc / "npc_items_relics.txt")["DOTAAbilities"]
    affixes = {
        **kv.load(npc / "npc_items_affixes.txt")["DOTAAbilities"],
        **kv.load(npc / "npc_items_souvenir_affixes.txt")["DOTAAbilities"],
    }
    abilities = kv.load(npc / "npc_abilities_custom.txt")["DOTAAbilities"]
    loc = game.EXTRACTED / "resource" / "localization"
    files = ("abilities", "items", "dark_carnival_game_mode", "dota")
    en = game.load_tokens(*(loc / f"{f}_english.txt" for f in files), event / "resource" / "addon_english.txt")
    es = game.load_tokens(*(loc / f"{f}_latam.txt" for f in files), event / "resource" / "addon_latam.txt")

    problems = []

    def ability_name(tokens, ability):
        for name in (ability, ability.removesuffix("_dc")):
            text = tokens.get(f"dota_tooltip_ability_{name}".lower())
            if text:
                return game.plain(text)
        return None

    def souvenir_icon(relic):
        texture = relics[relic]["AbilityTextureName"]
        # A few souvenirs use an ability's square icon.
        if (m := re.search(r"/spellicons/(\w+)\.png$", texture)):
            spell_icon(m.group(1), relic)
            return
        source = game.EXTRACTED / "panorama" / "images" / "items" / (
            texture.removeprefix("item_") + "_png.png"
        )
        if not source.exists():
            problems.append(f"no icon: {relic}")
            return
        shutil.copyfile(source, game.OUT / "icons" / f"{relic}.png")

    def ability_icon(ability):
        spell_icon(abilities.get(ability, {}).get("AbilityTextureName") or ability.removesuffix("_dc"), f"ability_{ability}")

    def spell_icon(texture, name):
        source = game.EXTRACTED / "panorama" / "images" / "spellicons" / f"{texture}_png.vtex_c"
        png = vtex.to_png(source, ICON_SIZE) if source.exists() else None
        if png is None:
            problems.append(f"no icon: {name} ({texture})")
            return
        (game.OUT / "icons" / f"{name}.png").write_bytes(png)

    # Icons of builds that are gone would otherwise stay in the app.
    for old in [*(game.OUT / "icons").glob("item_dark_carnival_relic_*.png"), *(game.OUT / "icons").glob("ability_*.png")]:
        old.unlink()

    souvenirs, augments = {}, {}

    def add_souvenir(relic):
        if relic not in souvenirs:
            tip_en, active = game.tooltip(relic, relics[relic], en, {})
            tip_es, _ = game.tooltip(relic, relics[relic], es, en, active)
            name = ability_name(en, relic)
            souvenirs[relic] = {
                "name_en": name,
                "name_es": ability_name(es, relic) or name,
                "tip_en": tip_en,
                "tip_es": tip_es,
            }
            souvenir_icon(relic)
        return relic

    def add_augment(affix):
        if affix in augments:
            return affix
        # An augment changes values of one ability, or of one souvenir.
        ability, values = next((a, v) for a, v in affixes[affix]["AbilityValues"].items() if isinstance(v, dict))
        souvenir = ability.startswith("item_dark_carnival_relic_")
        rows = []
        for key, tiers in values.items():
            # Starbreaker's one "swipe/smash" bonus is two equal values in the files.
            if key == "smash_damage" and values.get("swipe_damage") == tiers:
                continue
            known = LABELS.get(key.lower())
            # Augments change a cooldown or a mana cost by a percentage, whatever the
            # ability's own tooltip says.
            found_en = None if known and known[2] else label(en, ability, key)
            found_es = label(es, ability, key)
            if not found_en:
                if not known:
                    problems.append(f"no label: {ability}.{key}")
                    known = (key.replace("_", " ").capitalize(), key.replace("_", " ").capitalize(), "")
                found_en, found_es = (known[0], known[2]), (known[1], known[2])
            rows.append({
                "name_en": found_en[0],
                "name_es": (found_es or found_en)[0],
                "unit": found_en[1],
                "tiers": tiers.split(),
            })
        name = ability_name(en, ability)
        augments[affix] = {
            "name_en": name,
            "name_es": ability_name(es, ability) or name,
            "souvenir": souvenir,
            "icon": ability if souvenir else f"ability_{ability}",
            "values": rows,
        }
        if souvenir:
            add_souvenir(ability)
        else:
            ability_icon(ability)
        return affix

    def item(found, where):
        if found not in items:
            problems.append(f"unknown item: {found} ({where})")
        return found

    out = {}
    for short, entry in capture.items():
        hero = f"npc_dota_hero_{short}"
        if hero not in heroes:
            problems.append(f"unknown hero: {short}")
        listed = {relic: (tier, used) for relic, tier, used in entry["s"]}
        builds = []
        for build in entry["b"]:
            where = f"{short}, {build['r']}"
            stages = [[item(f"item_{i}", where) for i in stage.split()] for stage in build["a"]]
            picks = [a.rsplit(" ", 1) for a in build["g"]]
            swaps = []
            for name in build["w"]:
                if name in by_name:
                    swaps.append(by_name[name])
                else:
                    problems.append(f"unknown item: {name} ({where})")
            builds.append({
                "souvenir": add_souvenir(f"item_dark_carnival_relic_{build['r']}"),
                "tier": listed[build["r"]][0],
                "percent": percent(listed[build["r"]][1]),
                "acts": stages[:3],
                "items": stages[3],
                "augments": [
                    {"id": add_augment(f"item_dark_carnival_affix_{a}"), "percent": percent(p)} for a, p in picks
                ],
                "swaps": swaps,
            })
        if len(builds) != BUILDS_PER_HERO or any(len(b["items"]) != 6 or not b["augments"] for b in builds):
            problems.append(f"incomplete: {short} {[(len(b['items']), len(b['augments'])) for b in builds]}")
        out[hero] = builds
    for hero in sorted(set(heroes) - set(out)):
        problems.append(f"no builds: {hero}")

    (game.OUT / "builds.json").write_text(
        json.dumps(
            {"date": args.date, "souvenirs": souvenirs, "augments": augments, "heroes": dict(sorted(out.items()))},
            ensure_ascii=False,
            indent=1,
        ),
        encoding="utf-8",
        newline="\n",
    )
    print(f"heroes: {len(out)}  souvenirs: {len(souvenirs)}  augments: {len(augments)}")
    print(*problems, sep="\n")


if __name__ == "__main__":
    main()
