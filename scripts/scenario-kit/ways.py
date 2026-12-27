#!/usr/bin/env python3
"""The same event in several ways: a creature enters, or a creature dies. Beside a card that looks at the event the result must be the same.

    ways.py --adapter FILE --pack PACK --cards CARDS.jsonl --out OUT.jsonl --event enter|die|humility [--name REGEX]

enter     Hill Giant is cast, copied as a token, copied by Clone, returned from the graveyard or flickered, beside each card that changes how
          permanents enter ("Creatures your opponents control enter tapped"). A card with "nontoken" or "cast" in its text may see the way.
humility  Each creature that enters tapped or with counters does so in the same ways beside Humility. It has no such ability there (614.12),
          so it must be an untapped 1/1 without counters.
die       Grizzly Bears is destroyed, burned, or gets -2/-2, beside each card that looks at a creature that dies. A card that reads the
          power or toughness sees 0 after -2/-2.

The questions are answered with the first answer that the engine takes, the same in each way. The state after the event is compared:
zones, power, toughness, counters, tapped, controller, name, the life of both players and the cards that they drew.
Each line of OUT.jsonl is a difference, or a stop of the engine, with both states and the actions. Read the text of the card before you call it a fault.
PACK, CARDS.jsonl and the adapter are the same as for sweep.py. The spells must be in the pack: Cackling Counterpart, Rite of Replication, Clone,
Zombify, Cloudshift, Murder, Flame Slash, Disfigure. A way whose spell is missing is left out.
"""
import argparse
from collections import defaultdict
import json
import re
import time

import changed
from changed import engine, text_of

HEAD = ('compliance = 5;\nid = "ways.card";\ncase = "The same event in another way";\nrules = "mcr-2026-08-07";\noracle = "oracle-2026-08-22";\n'
        'defaults = isolated_action_v3;\ntags = ["fault"];\ncovers = ["614.12"];\n\n')
MANA = "white: 5, blue: 5, black: 5, red: 5, green: 5, colorless: 9"
# the name of the way: the spell, the zone in which the creature starts, the action, the variable of the creature at the end
ENTER = {"cast": (None, "hand", "A cast $x;", "$x"),
         "token": ("Cackling Counterpart", "battlefield", "A cast $w targeting $x;", "$created_token_1"),
         "tokens": ("Rite of Replication", "battlefield", "A cast $w targeting $x;", "$created_token_1"),
         "clone": ("Clone", "battlefield", "A cast $w; A choose for $w choice 0 = $x;", "$w"),
         "return": ("Zombify", "graveyard", "A cast $w targeting $x;", "$x"),
         "flicker": ("Cloudshift", "battlefield", "A cast $w targeting $x;", "$x")}
DIE = {"destroy": ("Murder", "battlefield", "A cast $w targeting $x;", "$x"),
       "damage": ("Flame Slash", "battlefield", "A cast $w targeting $x;", "$x"),
       "minus": ("Disfigure", "battlefield", "A cast $w targeting $x;", "$x")}
ANSWERS = ("ordered [1, 2]", "true", "1", "[$t]", "$t", "B", "A", "2", "[1]", "[1, 2]", "[$x]", "$x", "red", '"Goblin"', "false", "[]")
FACTS = {"zone", "power", "toughness", "tapped", "counter", "controller", "name", "subtypes"}
STOPS = ("engine fault", "nconsisten", "PlayerView export", "ncomplete")
MODIFIER = re.compile(r"\b(creatures?|permanents?|tokens?|each|another|other|they|it|cards?|spells?)\b[^.\n]{0,70}\b(would enter|enters?)\b[^.\n]{0,20}\b(tapped|untapped|with|as|under|instead)", re.I)
SELF = re.compile(r"\benters (the battlefield )?(tapped )?with [^.]*counters?|enters tapped", re.I)
DYING = re.compile(r"\b(dies|die)\b|graveyards? from the battlefield|leaves? the battlefield|graveyard from anywhere", re.I)


class Table:
    def __init__(self, adapter, pack):
        self.adapter, self.pack = adapter, pack

    def script(self, cards, actions):
        lines = ["state {", "  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }", f"  mana A = {{ {MANA} }};", "  mana B = {};"]
        forest = self.pack.names["Forest"]
        lines += [f"  zone {p}.library bottom_to_top {{ " + " ".join(f'card oracle "{forest}" as ${p.lower()}{i};' for i in range(6)) + " }" for p in "AB"]
        for name, var, player, zone in cards:
            place = f"controller = {player}; zone = battlefield; controlled_since = before_current_turn;" if zone == "battlefield" else f"zone = {zone};"
            lines.append(f'  card oracle "{self.pack.names[name]}" as {var} {{ owner = {player}; {place} }}')
        return HEAD + "\n".join(lines) + "\n}\n\nactions {\n" + "".join(f"  {a}\n" for a in actions) + "}\n"

    def run(self, cards, actions):
        code, payload = self.adapter.run(self.script(cards, actions), "native")
        return (None, payload.decode()) if code == 0 else (engine.diagnostic(payload), None)

    def play(self, cards, actions, sources):
        """Answers all questions and lets the stack resolve. Gives the actions, the message of a stop or None, and the state."""
        for _ in range(12):
            said, state = self.run(cards, actions)
            if said is None:
                passes = "A pass priority; B pass priority;"
                more, _ = self.run(cards, [*actions, passes])
                if "decision_pending" not in (more or ""):
                    if re.search(r"(?m)^stack\.objects = \[\];", state):
                        return actions, None, state
                    if more and "no following" not in more:
                        return actions, more, None
                    actions = [*actions, passes]
                    continue
            elif "no following" not in said:
                return actions, said, None
            line = self.answer(cards, actions, sources)
            if line is None:
                return actions, "no answer", None
            actions = [*actions, line]
        return actions, "too long", None

    def answer(self, cards, actions, sources):
        for source in sources:
            for player in "AB":
                for value in ANSWERS:
                    line = f"{player} choose for {source} choice 0 = {value};"
                    said, _ = self.run(cards, [*actions, line])
                    if said is None or "no following" in said or any(s in said for s in STOPS):
                        return line
                    if "decision authority" in said or said.startswith("choice source") or "authority or occurrence" in said:
                        break
        return None


def facts(state, subject=None):
    """The facts of the state that may not depend on the way. With a subject only those of this object, without its name."""
    objects, players = defaultdict(dict), []
    for line in state.split("\n"):
        line = line.strip().rstrip(";")
        if m := re.match(r"(\$\w+)\.([^ ]+) = (.*)", line):
            if re.split(r"[\[.]", m[2])[0] in FACTS:
                objects[m[1]][m[2]] = m[3]
        elif re.match(r"[AB]\.(life|cards_drawn|counter)", line):
            players.append(line)
    if subject:
        return sorted(f"{k} = {v}" for k, v in objects[subject].items()) + players
    return sorted(f"{'token' if 'created' in name else name} {sorted(v.items())}" for name, v in objects.items() if name != "$w") + players


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("adapter", "pack", "cards", "out"):
        p.add_argument(f"--{name}", required=True)
    p.add_argument("--event", required=True, choices=("enter", "die", "humility"))
    p.add_argument("--name", default="")
    args = p.parse_args()
    pack = changed.Pack([args.cards])
    table, start, tried, count = Table(engine.Adapter(args.adapter, args.pack, paired=True), pack), time.time(), 0, 0
    ways = {k: v for k, v in (DIE if args.event == "die" else ENTER).items() if v[0] is None or v[0] in pack.names}
    victim = "Grizzly Bears" if args.event == "die" else "Hill Giant"
    with open(args.out, "w") as out:
        for row in pack.rows.values():
            name, text = row["name"], text_of(row)
            if not re.search(args.name, name) or row.get("card_faces") or name == victim or re.search("Instant|Sorcery|Aura", row["type_line"]):
                continue
            lines = [x for x in text.split("\n") if not re.match(rf"(when|if|whenever)? ?(this|{re.escape(name.split(',')[0])})\b", x, re.I)]
            if args.event == "humility":
                if "Creature" not in row["type_line"] or not SELF.search(text):
                    continue
            elif not any((DYING if args.event == "die" else MODIFIER).search(x) for x in lines):
                continue
            for side in ("B",) if args.event == "humility" else "AB":
                got = {}
                for way, (spell, zone, action, end) in ways.items():
                    beside, creature = (name, victim) if args.event != "humility" else ("Humility", name)
                    owner = side if args.event == "die" else "A"
                    cards = [(beside, "$e", "A" if args.event == "die" else side, "battlefield"), (creature, "$x", owner, zone), ("Forest", "$t", "B", "battlefield")]
                    if args.event == "humility" and way == "clone" or args.event == "humility" and "{X}" in (row.get("mana_cost") or ""):
                        continue
                    actions, said, state = table.play(cards + ([(spell, "$w", "A", "hand")] if spell else []), [action], ["$w", "$x", "$e"])
                    got[way] = (actions, said, facts(state, end if args.event != "die" else None) if state else None)
                tried += 1
                base = next((v[2] for v in got.values() if v[2]), None)
                for way, (actions, said, state) in got.items():
                    if said and any(s in said for s in STOPS) or state and state != base:
                        count += 1
                        out.write(json.dumps({"card": name, "side": side, "way": way, "said": said, "actions": actions, "here": [x for x in state or [] if x not in base],
                                              "there": [x for x in base or [] if x not in (state or [])], "text": text}) + "\n")
    print(f"done: {tried} games in {len(ways)} ways, {count} differences, {time.time() - start:.0f} s")


if __name__ == "__main__":
    main()
