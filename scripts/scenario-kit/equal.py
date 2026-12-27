#!/usr/bin/env python3
"""Two games that must be equal, because a card takes the text of a permanent away.

    equal.py --adapter BINARY --pack PACK.vzc --cards PACK.jsonl --form FORM --out OUT.jsonl

    moon, moon-hand, humility, humility-hand        the land or creature loses its text
    splendor, splendor-hand, dress                  the same with Overwhelming Splendor and Dress Down
    hour, lattice, lens, guildpact, nexus           plain creatures get the same color or type

Beside Blood Moon every nonbasic land is a Mountain without its text, and beside Humility every creature is a 1/1 without its text.
So the facts of a landed case do not hold there, but another thing must: the game is the same when a plain card stands in the place
of the land or creature. Each case runs twice beside the enchantment, with the real card and with the plain one, and the whole
reports of the engine are compared, without the name, the types and the like of this one object. Each game is compared at its start
(one pass) and at its end. The enchantment is once the first and once the last object of the state (613.7, 613.8).
With "-hand" the land or creature is in the hand at the start, so it enters beside the enchantment (614.12).
Overwhelming Splendor is cast by A at the start on the player who has the creature, because no state can attach an Aura to a player.
Beside Dress Down a creature keeps its numbers, so the plain one has the same power and toughness; the enchantment stays until the end step.
Beside Darkest Hour every creature is black, beside Mycosynth Lattice everything is a colorless artifact, and so on. There a creature without
text takes the place of another one with the same numbers and another color or type (guildpact, nexus: under the same player as the enchantment).
A difference is only a candidate: a card may do something in another zone, where it has its text, and an effect that begins in a layer
before the sixth goes on although its ability is gone (613.6)."""
import argparse
import json
from pathlib import Path
import re
import sys
import time

import changed
from changed import CARD, Case, Pack, Unfit, engine, need, text_of

BASE = Path(__file__).resolve().parents[2]
OBJECT = r'card (?:oracle )?"([^"]*)" as (\$\w+) \{\s*owner = (\w);\s*controller = (\w);\s*zone = battlefield;'
IN_HAND = r'card (?:oracle )?"([^"]*)" as (\$\w+) \{\s*owner = (\w);\s*zone = hand;'
MOVES = re.compile(r"graveyard|dies|leaves the battlefield|commander|hand:|Cycling|Encore|Unearth|Embalm|Eternalize|Escape", re.I)


def kinds(row):
    return sorted(set(row["type_line"].split(" \u2014 ")[0].split()) - {"Legendary", "Snow", "Basic"})


def plain_land(pack, row):
    return next((r for r in pack.rows.values() if kinds(r) == kinds(row) and re.fullmatch(r"(\(.*\)\n)?\{T\}: Add [^\n]*", text_of(r)) and "Basic" not in r["type_line"]), None)


def plain_creature(pack, row):
    """A creature without text, with the same card types and colors, and a mana value as near as possible."""
    alike = [r for r in pack.rows.values() if not text_of(r) and kinds(r) == kinds(row) and sorted(r.get("colors") or []) == sorted(row.get("colors") or [])]
    return min(alike, key=lambda r: (abs(mana_value(r) - mana_value(row)), r["name"]), default=None)


def mana_value(row):
    return sum(int(part) if part.isdigit() else part != "X" for part in re.findall(r"\{([^}]*)\}", row.get("mana_cost") or ""))


def subtypes(row):
    return sorted(row["type_line"].split(" \u2014 ")[1].split()) if " \u2014 " in row["type_line"] else []


def exchange(better):
    """Another creature without text with the same numbers; better(card, other) says how well the other one fits, 0 not at all."""
    def find(pack, row):
        alike = [r for r in pack.rows.values() if not text_of(r) and "Creature" in r["type_line"] and not r.get("card_faces") and "Legendary" not in r["type_line"]
                 and (r["power"], r["toughness"], mana_value(r)) == (row["power"], row["toughness"], mana_value(row)) and better(row, r)]
        return max(alike, key=lambda r: (better(row, r), r["name"]), default=None)
    return find


def colors(row):
    return set(row.get("colors") or [])


def is_plain(row):
    return "Creature" in row["type_line"] and not text_of(row) and not row.get("card_faces") and "Legendary" not in row["type_line"]


def same_cost(pack, row):
    """A creature without text for the same mana, so that the same payment casts it."""
    alike = [r for r in pack.rows.values() if not text_of(r) and kinds(r) == kinds(row) and r.get("mana_cost") == row.get("mana_cost")]
    return min(alike, key=lambda r: r["name"], default=None)


def same_size(pack, row):
    """A creature without text with the same power and toughness, types and colors, and a mana value as near as possible."""
    alike = [r for r in pack.rows.values() if not text_of(r) and kinds(r) == kinds(row) and colors(r) == colors(row) and (r.get("power"), r.get("toughness")) == (row.get("power"), row.get("toughness"))]
    return min(alike, key=lambda r: (abs(mana_value(r) - mana_value(row)), r["name"]), default=None)


FORMS = {"moon": ("Blood Moon", plain_land, lambda r: "Land" in r["type_line"] and "Basic" not in r["type_line"] and not r.get("card_faces")),
         "humility": ("Humility", plain_creature, lambda r: "Creature" in r["type_line"] and not r.get("card_faces"))}


FORMS |= {"hour": ("Darkest Hour", exchange(lambda a, b: (kinds(a) == kinds(b)) * (("B" in colors(a)) != ("B" in colors(b)))), is_plain),
          "lattice": ("Mycosynth Lattice", exchange(lambda a, b: colors(a) != colors(b) and 1 + (kinds(a) != kinds(b))), is_plain),
          "lens": ("Thran Lens", exchange(lambda a, b: kinds(a) == kinds(b) and colors(a) != colors(b)), is_plain),
          "guildpact": ("Leyline of the Guildpact", exchange(lambda a, b: kinds(a) == kinds(b) and colors(a) != colors(b)), is_plain),
          "nexus": ("Maskwood Nexus", exchange(lambda a, b: kinds(a) == kinds(b) and colors(a) == colors(b) and subtypes(a) != subtypes(b)), is_plain)}
FORMS["moon-hand"] = FORMS["moon"]
FORMS["humility-hand"] = ("Humility", same_cost, FORMS["humility"][2])
FORMS["splendor"] = ("Overwhelming Splendor", plain_creature, FORMS["humility"][2])
FORMS["splendor-hand"] = ("Overwhelming Splendor", same_cost, FORMS["humility"][2])
FORMS["dress"] = ("Dress Down", same_size, FORMS["humility"][2])


def has_static(row):
    """Whether the card has a line that is no activated ability of its own."""
    lines = [re.sub(r"\([^)]*\)", "", line).strip() for line in text_of(row).split("\n")]
    return any(line and not re.match(r"[^\"]*?[}\w]: ", line) for line in lines)


def games(form, pack, path):
    """[(name of the card, its variable, real script, plain script)] for each permanent of the case that the form takes."""
    card, plain, fits = FORMS[form]
    place = IN_HAND if form.endswith("-hand") else OBJECT
    text = path.read_text()
    first = Case(pack, path.stem, text, "")
    need(first.pack.get(card) and all(first.cards()) and "variant" not in first.state)
    need(card not in [r["name"] for r in first.cards()])
    for match in re.finditer(place, first.state):
        row = pack.get(match[1])
        if not row or not fits(row) or plain in (plain_land, plain_creature, same_cost, same_size) and not has_static(row) or re.search(re.escape(match[2]) + r"(?!\w) (ability|printed)", first.actions):
            continue
        other = plain(pack, row)
        if not other:
            continue
        for order in ("last",) if form.startswith("splendor") else ("last", "first"):
            real = first.copy()
            owner = match[4] if form in ("guildpact", "nexus") else "B"
            line = f'card oracle "{pack.names[card]}" as $xtext {{ owner = {owner}; controller = {owner}; zone = battlefield; controlled_since = before_current_turn; }}'
            if form.startswith("splendor"):
                need("active = A;" in real.state and "phase = precombat_main;" in real.state and "priority {" not in real.state and "opening_hand" not in real.state)
                real.add(f'card oracle "{pack.names[card]}" as $xtext {{ owner = A; zone = hand; }}')
                real.add_mana("A", white=2, colorless=6)
                real.actions = f"\n  A cast $xtext choosing {{ target_group 1 = [{match[4] if form == 'splendor' else match[3]}]; }};" + real.actions
            elif order == "last":
                real.add(line)
            else:
                at = re.search(r'(?m)^\s*card (?:oracle )?"', real.state).start()
                real.state = real.state[:at] + "\n  " + line + real.state[at:]
            span = re.search(place, real.state[real.state.index(match[0]):])
            start = real.state.index(match[0])
            stand = real.copy()
            stand.state = real.state[:start] + span[0].replace(match[1], other["oracle_id"], 1).replace('card "', 'card oracle "', 1) + real.state[start + len(span[0]):]
            yield row, match[2], other, order, real, stand


def report(adapter, script, variable, boundary):
    code, payload = adapter.run(script, boundary)
    if code:
        return code, engine.diagnostic(payload)[:120]
    own = re.compile(re.escape(variable) + r"\.(definition|name|supertypes|subtypes|face|mana_value|mana_cost|components|text|rarity|unlimited_copies|can_be_commander|color_identity)\b")
    lines = [line for line in payload.decode().split("\n") if not own.match(line)]
    if "$xtext.zone = battlefield;" not in lines:
        return 9, "the enchantment is gone"
    if f"{variable}.zone = battlefield;" not in lines:  # elsewhere the object has its own numbers and its text
        lines = [line for line in lines if not re.match(re.escape(variable) + r"\.(power|toughness|card_types|colors|loyalty)\b", line)]
    return 0, lines


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--adapter", type=Path, required=True)
    parser.add_argument("--pack", type=Path, required=True)
    parser.add_argument("--cards", type=Path, required=True)
    parser.add_argument("--form", choices=FORMS, required=True)
    parser.add_argument("--cases", type=Path, default=BASE / "compliance/cases/sets")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--only", help="part of the path of the cases")
    args = parser.parse_args()
    pack, seen, ran, found, begun = Pack([args.cards]), set(), 0, 0, time.time()
    adapter = engine.Adapter(args.adapter, args.pack, paired=True)
    with open(args.out, "w") as out:
        for path in sorted(args.cases.rglob("*.mtg")):
            if args.only and args.only not in str(path):
                continue
            text = path.read_text()
            if not all(pack.get(key) for key in CARD.findall(text)):
                continue
            try:
                rows = list(games(args.form, pack, path))
            except (Unfit, AttributeError, ValueError):
                continue
            for row, variable, other, order, real, stand in rows:
                active = re.search(r"active = (\w)", real.state)
                start = f"\n  {active[1] if active else 'A'} pass priority;\n}}\n"
                if args.form.startswith("splendor"):
                    start = real.actions[:real.actions.index("};") + 2] + start
                for part, actions in (("start", start), ("end", real.actions)):
                    key = (row["name"], order, real.state.replace(variable, "$"), actions)
                    if key in seen:
                        continue
                    seen.add(key)
                    for boundary in engine.BOUNDARIES if part == "end" else engine.BOUNDARIES[:1]:
                        a = report(adapter, real.state + "actions {" + actions, variable, boundary)
                        b = report(adapter, stand.state + "actions {" + actions, variable, boundary)
                        if a[0] and b[0] or 9 in (a[0], b[0]):
                            continue                    # the case does not work beside the enchantment, with neither of them
                        ran += 1
                        if a == b or b[0] == 2:
                            continue
                        lines = [sorted(set(x[1]) - set(y[1]))[:12] if not x[0] and not y[0] else (x if x[0] else "runs") for x, y in ((a, b), (b, a))]
                        found += 1
                        out.write(json.dumps({"card": row["name"], "case": f"{path.parent.name}/{path.stem}", "part": part, "order": order, "boundary": boundary,
                                              "plain": other["name"], "real": lines[0], "stand": lines[1], "elsewhere": bool(MOVES.search(text_of(row))),
                                              "text": text_of(row)[:300], "script": real.state + "actions {" + actions}, ensure_ascii=False) + "\n")
                        break
    adapter.close()
    print(f"done: {args.form}, {ran} pairs of games, {found} differences, {round(time.time() - begun)} s", flush=True)


if __name__ == "__main__":
    main()
