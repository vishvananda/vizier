#!/usr/bin/env python3
"""A sweep without facts: each permanent goes through the same short treatments, and only crashes are kept.

    sweep.py --adapter FILE --pack PACK --cards CARDS.jsonl --out OUT.jsonl [--part K/N] [--name REGEX] [--only KEY,KEY]
    sweep.py --kit KIT --out OUT.jsonl ...

PACK is a pack of the adapter (fixtures/cardpacks/supported-playtest), CARDS.jsonl its card list
(fixtures/cards/supported-playtest.jsonl): one card in each line, with oracle_id, name, type_line, mana_cost and oracle_text.
A kit has both. The adapter is `vizier-compliance-adapter` of the release profile.

A treatment is a small scenario without a .check file: the card is cast, copied, stolen, flickered, countered, equipped, or it
attacks beside another creature. Nobody says what the result must be, so the sweep finds no wrong result. It finds the engine
faults, the stops of the player view, and the cases that never end. Each line of OUT.jsonl that has "card" is one of them, with
the script that shows it. The other lines ("at") say how far the run is: a second start with the same arguments goes on there.
A refused action is no finding: many cards cannot do what a treatment asks. The sweep asks the player view, which drives the
same engine; only when that stops, it asks the engine alone too, to say where the fault is.

Left out: cards without rules text, Auras, Sagas, battles, and cards that are no permanents. Of several cards whose texts differ
only in the name, the numbers and the colors, one is taken. One process needs about two seconds for a card. `--part 1/4` takes
each fourth card, so four processes share the work; each needs its own OUT.jsonl.

The pack must be made by the same compiler as the adapter. Where the published pack is older, make one with
`cardpack build-packs --oracle-grammar --published-faces ARCHIVE CARDS.jsonl OUT.evidence OUT.vzc`. A pack holds at most 8 MiB,
about 8,000 cards; each needs the cards that the treatments name.
"""
import argparse
import json
from pathlib import Path
import re
import sys
import time

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
RUNNER = HERE.parents[1] / "compliance/runner"
if RUNNER.is_dir():                                     # in the repository; a kit has its own copy, which engine.py finds
    sys.path.insert(0, str(RUNNER))
import engine  # noqa: E402

HEAD = """compliance = 5;
id = "sweep.x";
case = "x";
rules = "{rules}";
oracle = "{oracle}";
defaults = isolated_action_v3;
tags = ["sweep"];
covers = ["100.1"];

"""
MANA = "white: 9, blue: 9, black: 9, red: 9, green: 9, colorless: 20"
A2, B2 = "A pass priority; B pass priority;", "B pass priority; A pass priority;"
FAULT = re.compile(r"engine fault|IncompleteKnowledge|InvalidObservation|PlayerView export|PlayerView decode|overflow|panick|adapter stopped|invalid_in_flight"
                   r"|invalid_resolution|InconsistentState|zone_change", re.I)
PERMANENT, NOT_SWEPT = re.compile(r"Creature|Artifact|Enchantment|Land|Planeswalker"), re.compile(r"Aura|Saga|Battle|Plane\b|Phenomenon|Scheme|Vanguard|Dungeon|Conspiracy")

def creature(types):
    return "Creature" in types


def any_(types):
    return True


def nonland(types):
    return "Land" not in types


# key, for which types, where the card is, the other cards ("A hand NAME $x", "A battlefield NAME $x"), the actions, the active player, how many players
TREATMENTS = [
    ("alone", any_, "battlefield", [], "A attack [] at B;", "A", 2),
    ("turn", any_, "battlefield", [], f"A attack [] at B; {A2} {A2} {B2} {B2}", "A", 2),
    ("their-turn", any_, "battlefield", [], f"B attack [] at A; {B2} {B2}", "B", 2),
    ("confiscate", any_, "battlefield", ["B hand Confiscate $s"], "B cast $s targeting $x;", "B", 2),
    ("treason", creature, "battlefield", ["B hand Act of Treason $s"], "B cast $s targeting $x; B attack [$x] at A hold;", "B", 2),
    ("donate", any_, "battlefield", ["A hand Donate $s"], "A cast $s choosing { target_group 1 = [B]; target_group 2 = [$x]; };", "A", 2),
    ("clone", creature, "battlefield", ["A hand Clone $s"], "A cast $s; A choose for $s choice 0 = $x;", "A", 2),
    ("clone-them", creature, "battlefield", ["B hand Clone $s"], "B cast $s; B choose for $s choice 0 = $x;", "B", 2),
    ("token", creature, "battlefield", ["A hand Cackling Counterpart $s"], "A cast $s targeting $x;", "A", 2),
    ("mirrorweave", creature, "battlefield", ["A hand Mirrorweave $s"], "A cast $s targeting $x;", "A", 2),
    ("metamorph", any_, "battlefield", ["A hand Phyrexian Metamorph $s"], "A cast $s;", "A", 2),
    ("flicker", creature, "battlefield", ["A hand Cloudshift $s"], "A cast $s targeting $x;", "A", 2),
    ("phase", creature, "battlefield", ["A hand Slip Out the Back $s"], "A cast $s targeting $x;", "A", 2),
    ("die", creature, "battlefield", ["A hand Murder $s"], "A cast $s targeting $x;", "A", 2),
    ("destroy", any_, "battlefield", ["A hand Vindicate $s"], "A cast $s targeting $x;", "A", 2),
    ("rest", any_, "battlefield", ["A battlefield Rest in Peace $q", "A hand Vindicate $s"], "A cast $s targeting $x;", "A", 2),
    ("ring", nonland, "battlefield", ["B hand Oblivion Ring $s"], "B cast $s; B choose for $s choice 0 = $x;", "B", 2),
    ("humility", any_, "battlefield", ["A hand Humility $s"], "A cast $s;", "A", 2),
    ("opalescence", any_, "battlefield", ["A battlefield Mycosynth Lattice $l", "A hand Opalescence $s"], "A cast $s;", "A", 2),
    ("moon", any_, "battlefield", ["A hand Blood Moon $s"], "A cast $s;", "A", 2),
    ("lignify", creature, "battlefield", ["A hand Lignify $s"], "A cast $s targeting $x;", "A", 2),
    ("dryads", any_, "battlefield", ["A hand Song of the Dryads $s"], "A cast $s targeting $x;", "A", 2),
    ("sheep", creature, "battlefield", ["A hand Ovinize $s"], "A cast $s targeting $x;", "A", 2),
    ("nexus", creature, "battlefield", ["A battlefield Maskwood Nexus $q"], "A attack [] at B;", "A", 2),
    ("attack", creature, "battlefield", [], f"A attack [$x] at B hold; {A2} B block [];", "A", 2),
    ("attack-blocked", creature, "battlefield", [], f"A attack [$x] at B hold; {A2} B block [$them -> $x];", "A", 2),
    ("attack-together", creature, "battlefield", [], f"A attack [$x, $own] at B hold; {A2} B block [];", "A", 2),
    ("attack-with-counter", creature, 'battlefield counters = {"+1/+1": 1};', [], f"A attack [$x] at B hold; {A2} B block [];", "A", 2),
    ("attack-equipped", creature, "battlefield", ["A battlefield Bonesplitter $e"], f"A activate $e ability printed 2 targeting $x; A attack [$x] at B hold; {A2} B block [];", "A", 2),
    ("block", creature, "battlefield", [], f"B attack [$them] at A hold; {B2} A block [$x -> $them];", "B", 2),
    ("two", any_, "battlefield twice", [], "A attack [] at B;", "A", 2),
    ("two-doubled", any_, "battlefield", ["A battlefield Doubling Season $d", "A battlefield Panharmonicon $e"], "A attack [] at B;", "A", 2),
    ("cast", nonland, "hand", [], "A cast $x;", "A", 2),
    ("cast-x-zero", nonland, "hand", [], "A cast $x choosing { variable x = 0; };", "A", 2),
    ("cast-x-two", nonland, "hand", [], "A cast $x choosing { variable x = 2; };", "A", 2),
    ("cast-doubled", nonland, "hand", ["A battlefield Doubling Season $d", "A battlefield Panharmonicon $e"], "A cast $x;", "A", 2),
    ("cast-solemnity", nonland, "hand", ["A battlefield Solemnity $d"], "A cast $x;", "A", 2),
    ("cast-copied", creature, "hand", ["A hand Double Major $s"], "A cast $x hold; A cast $s targeting $x;", "A", 2),
    ("cast-countered", nonland, "hand", ["B hand Counterspell $s"], "A cast $x hold; A pass priority; B cast $s targeting $x;", "A", 2),
    ("cast-returned", nonland, "hand", ["B hand Remand $s"], "A cast $x hold; A pass priority; B cast $s targeting $x;", "A", 2),
    ("reanimated", creature, "graveyard", ["A hand Zombify $s"], "A cast $s targeting $x;", "A", 2),
    ("reanimated-doubled", creature, "graveyard", ["A battlefield Doubling Season $d", "A battlefield Panharmonicon $e", "A hand Zombify $s"], "A cast $s targeting $x;", "A", 2),
    ("concede", any_, "battlefield", [], "A concede;", "A", 2),
    ("concede-of-three", any_, "battlefield", [], "A concede;", "A", 3),
    ("attack-of-three", creature, "battlefield", [], "A attack [$x -> C] at B hold;", "A", 3),
    ("stolen-thief-concedes", any_, "battlefield", ["B hand Confiscate $s"], "B cast $s targeting $x; B concede;", "B", 3),
    ("stolen-owner-concedes", any_, "battlefield", ["B hand Confiscate $s"], "B cast $s targeting $x; A concede;", "B", 3),
]


def card(oracle, name, player, zone, rest=""):
    there = f" controller = {player}; zone = battlefield; controlled_since = before_current_turn;" if zone == "battlefield" else f" zone = {zone};"
    return f'  card oracle "{oracle}" as {name} {{ owner = {player};{there}{rest} }}\n'


def script(head, ids, row, treatment):
    """The text of one treatment of one card, or None when it does not fit the card or a helper is not in the pack."""
    key, kinds, place, helpers, actions, active, players = treatment
    types, cost, oracle = row["type_line"].split(" // ")[0], row.get("mana_cost") or "", row["oracle_id"]
    if not kinds(types) or place == "hand" and ("{X}" in cost) != key.startswith("cast-x"):
        return None
    others = ["A battlefield Grizzly Bears $own", "B battlefield Grizzly Bears $them", *helpers]
    if key == "two" and "Legendary" in types:
        others.append("A battlefield Clone $y")
    body = ""
    for line in others:
        player, zone, rest = line.split(" ", 2)
        name, variable = rest.rsplit(" ", 1)
        if name not in ids:
            return None
        body += card(ids[name], variable, player, zone)
    zone, _, rest = place.partition(" ")
    twice, rest = rest == "twice", "" if rest == "twice" else rest
    loyalty = ' counters = {"loyalty": 4};' if zone == "battlefield" and "Planeswalker" in types else ""
    body += card(oracle, "$x", "A", zone, f" {rest}" if rest else loyalty)
    if twice and "Legendary" not in types:
        body += card(oracle, "$y", "A", zone, loyalty)
    names = "ABC"[:players]
    order = names[names.index(active) + 1:] + names[:names.index(active) + 1]
    lives = "".join(f"  player {p} {{ life = 20; }}\n" for p in names) if players > 2 else ""
    libraries = "".join(f"  zone {p}.library bottom_to_top {{\n" + "".join(f'    card oracle "{ids["Forest"]}" as ${p.lower()}{i};\n' for i in range(8)) + "  }\n" for p in names)
    mana = "".join(f"  mana {p} = {{{MANA}}};\n" for p in "AB") + ("  mana C = {};\n" if players > 2 else "")
    lines = re.sub(r";\s+(?=[ABC] )", ";\n  ", actions)
    return (f"{head}state {{\n  turn {{ number = 3; active = {active}; phase = precombat_main; step = none; upcoming = [{', '.join(order)}]; }}\n"
            f"{lives}{mana}{body}{libraries}}}\n\nactions {{\n  {lines}\n}}\n")


def rules_text(row):
    return row.get("oracle_text") or "\n".join(face.get("oracle_text") or "" for face in row.get("card_faces") or [])


def shape(row):
    """The text without the name, the reminders, the numbers and the colors. Two cards with one shape run through the same code."""
    text = rules_text(row)
    for name in sorted({row["name"], *row["name"].split(" // "), row["name"].split(",")[0]}, key=len, reverse=True):
        text = text.replace(name, "~")
    text = re.sub(r"\d+", "N", re.sub(r"\{[WUBRG]\}", "{C}", re.sub(r"\([^)]*\)", "", text)))
    text = re.sub(r"\b(white|blue|black|red|green)\b", "COLOR", text)
    return text.strip(), tuple(re.findall(r"Legendary|Creature|Artifact|Enchantment|Land|Planeswalker|Vehicle|Equipment", row["type_line"]))


def releases(folder):
    """The names of the two releases, from the settings of the corpus."""
    text = next(p for p in (folder / "root/compliance/corpus.conf", folder.parents[1] / "compliance/corpus.conf") if p.is_file()).read_text()
    return {k: re.search(rf'{k}_release\s*=\s*"([^"]+)"', text)[1] for k in ("rules", "oracle")}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--kit", type=Path)
    parser.add_argument("--adapter", type=Path)
    parser.add_argument("--pack", type=Path)
    parser.add_argument("--cards", type=Path, nargs="+")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--part", default="1/1")
    parser.add_argument("--name", default="")
    parser.add_argument("--only", default="")
    parser.add_argument("--print", action="store_true", help="print the scripts and run nothing")
    args = parser.parse_args()
    if args.kit:
        args.adapter = args.adapter or args.kit / "bin/vizier-compliance-adapter"
        args.pack = args.pack or args.kit / "wave.vzc"
        args.cards = args.cards or [args.kit / "wave.jsonl"]
    if not (args.adapter and args.pack and args.cards):
        parser.error("give --kit, or --adapter, --pack and --cards")
    rows = {}
    for path in args.cards:
        for row in map(json.loads, open(path)):
            rows.setdefault(row["oracle_id"], row)
    ids = {}
    for oracle, row in rows.items():
        ids.setdefault(row["name"], oracle)
    known = {name for _, _, _, helpers, *_ in TREATMENTS for name in (h.split(" ", 2)[2].rsplit(" ", 1)[0] for h in helpers)}
    missing = sorted(n for n in known | {"Forest", "Grizzly Bears", "Clone"} if n not in ids)
    if missing:
        print("not in the pack, their treatments are left out:", ", ".join(missing), flush=True)
    part, parts = map(int, args.part.split("/"))
    only = set(filter(None, args.only.split(",")))
    if unknown := only - {t[0] for t in TREATMENTS}:
        parser.error(f"no treatment {', '.join(sorted(unknown))}; there are {', '.join(t[0] for t in TREATMENTS)}")

    def swept(row):
        types = (row.get("type_line") or "").split(" // ")[0]
        return PERMANENT.search(types) and not NOT_SWEPT.search(types) and rules_text(row) and re.search(args.name, row["name"])

    shapes = {}
    for _, row in sorted(rows.items()):
        if swept(row):
            shapes.setdefault(shape(row), row)
    todo = [row for i, row in enumerate(shapes.values()) if i % parts == part - 1]
    done = max((json.loads(line)["at"] for line in open(args.out) if '"at"' in line), default=0) if args.out.exists() else 0
    head = HEAD.format(**releases(args.kit or HERE))
    if args.print:
        for row in todo:
            for treatment in TREATMENTS:
                if (not only or treatment[0] in only) and (text := script(head, ids, row, treatment)):
                    print(f"// {row['name']}, {treatment[0]}\n{text}")
        return
    adapter, runs, found, start = engine.Adapter(args.adapter, args.pack, paired=True), 0, 0, time.time()
    print(f"{len(todo)} cards, {done} of them done before", flush=True)
    with open(args.out, "a") as out:
        for at, row in enumerate(todo[done:], done + 1):
            for treatment in TREATMENTS:
                text = script(head, ids, row, treatment) if not only or treatment[0] in only else None
                if text is None:
                    continue
                said = {}
                for boundary in reversed(engine.BOUNDARIES):    # the player view first
                    if boundary == engine.BOUNDARIES[0] and not said:
                        break
                    code, payload = adapter.run(text, boundary)
                    runs += 1
                    message = engine.diagnostic(payload) if code else ""
                    if code and (code == 4 or FAULT.search(message)):
                        said[boundary] = f"{code} {message[:400]}"
                if said:
                    found += 1
                    out.write(json.dumps({"card": row["name"], "oracle_id": row["oracle_id"], "treatment": treatment[0], **said, "script": text}, ensure_ascii=False) + "\n")
                    print(f"{row['name']} | {treatment[0]} | " + " | ".join(f"{b}: {said.get(b, 'ok')[:140]}" for b in engine.BOUNDARIES), flush=True)
            if at % 50 == 0 or at == len(todo):
                out.write(json.dumps({"at": at, "runs": runs, "seconds": round(time.time() - start)}) + "\n")
                out.flush()
    adapter.close()
    print(f"done: {len(todo)} cards, {runs} runs, {round(time.time() - start)} s, {found} findings", flush=True)


if __name__ == "__main__":
    main()
