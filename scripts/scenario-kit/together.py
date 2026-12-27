#!/usr/bin/env python3
"""Two permanents enter at the same moment, and each asks its own question. All pairs of the cards below are played.

    together.py --adapter FILE --pack PACK --cards CARDS.jsonl --out OUT.jsonl [--event creature|other|land] [--name REGEX]

creature  Twilight's Call returns both from the graveyards: once both belong to A, once the second one belongs to B.
other     Open the Vaults does the same with artifacts and enchantments.
land      Splendid Reclamation returns two lands of A.

The lists have one card for each kind of question: a creature type, a color, a player, a name, a creature, a form, a copy, cards to sacrifice,
to exile or to reveal. First each card is returned alone. A pair is a fault only if both cards are right alone.
The questions are answered with the first two answers that the native boundary takes. The view of a player runs after each answer, too.
Each line of OUT.jsonl is a pair that stops, with the answers so far and the message. "no answer" means that the list of answers has none for
this card (a card name, a target), so read the message before you call it a fault.
PACK, CARDS.jsonl and the adapter are the same as for sweep.py. The three spells, Grizzly Bears, Hill Giant and Forest must be in the pack.
"""
import argparse
from collections import Counter
import json
import re
import time

import changed
from changed import engine
from ways import STOPS, Table

SPELL = {"creature": "Twilight's Call", "other": "Open the Vaults", "land": "Splendid Reclamation"}
CARDS = {
    "creature": ("Grizzly Bears", "Bloodspore Thrinax", "Fanatic of Xenagos", "Plague Engineer", "Voice of All", "Stuffy Doll", "Shapeshifter",
                 "Realmwright", "Dauntless Bodyguard", "Serra's Emissary", "Primal Clay", "Phenomenon Investigators", "Lavabrink Venturer",
                 "Kilnmouth Dragon", "Rescuer Sphinx", "Sutured Ghoul", "Living Lore", "Mimeoplasm, Revered One", "Frankenstein's Monster",
                 "Dracoplasm", "Shimatsu the Bloodcloaked", "Wood Elemental", "Nameless Race", "Clone", "Phantasmal Image", "Arsenal Thresher",
                 "Dragon's Disciple", "Anointed Peacekeeper", "Ixidron", "Thief of Blood", "Famished Worldsire", "Callidus Assassin"),
    "other": ("Door of Destinies", "Copy Enchantment", "Sculpting Steel", "Mirrormade", "Estrid's Invocation", "Sewer Nemesis",
              "Phyrexian Metamorph", "Cursed Mirror", "Teferi's Moat", "Paradise Plume", "Vanquisher's Banner", "Citadel Siege", "Frontier Siege",
              "Outpost Siege", "Utopia Sprawl", "The Eldest Reborn", "The Elder Dragon War", "Love Song of Night and Day", "Prismatic Circle",
              "Obelisk of Urd", "Icon of Ancestry"),
    "land": ("Forest", "Multiversal Passage", "Cavern of Souls", "Unclaimed Territory", "Vesuva", "Steam Vents", "Thriving Isle",
             "Uncharted Haven", "Secluded Courtyard", "Clifftop Retreat", "Port Town", "Echoing Deeps", "Sheltered Valley", "Lotus Vale",
             "Scorched Ruins", "Lotus Field", "Karoo", "Copperline Gorge", "Glacial Fortress", "Three Tree City")}
ANSWERS = ("1", "[]", "true", "Goblin", "red", '"Goblin"', "forest", "[$g1]", "$g1", "B", "0", "false", "2", "ordered [1, 2]", "[$g1, $g2]", "A", "3")
PASS = "A pass priority; B pass priority;"
BAD = (*STOPS, "PlayerView", "unsupported")


def bad(said):
    return any(s in said for s in BAD)


class Game:
    def __init__(self, table, cards):
        self.table, self.cards, self.stops, self.ends = table, cards, [], 0

    def view(self, actions):
        code, payload = self.table.adapter.run(self.table.script(self.cards, actions), "player-view")
        return None if code == 0 else engine.diagnostic(payload)

    def end(self, actions, said=None):
        self.ends += 1
        if said:
            self.stops.append((actions[1:], said))
        return True

    def play(self, actions, depth=5):
        """Follows two answers of each question to the end. False: the last action was not a possible answer."""
        said, state = self.table.run(self.cards, actions)
        if said and bad(said):
            return self.end(actions, said)
        if said and "no following" not in said:
            return False
        seen = self.view(actions)
        if seen and "no following" not in seen:
            return self.end(actions, "view: " + seen)
        if said is None:
            if re.search(r"(?m)^stack\.objects = \[\];", state):
                return self.end(actions)
            more, _ = self.table.run(self.cards, [*actions, PASS])
            if "decision_pending" not in (more or ""):
                return self.play([*actions, PASS], depth) if more is None else self.end(actions, "after: " + more)
        if depth == 0 or self.ends > 7:
            return True
        for source in ("$x", "$y", "$w"):
            took = 0
            for line in (f"{who} choose for {source} choice 0 = {value};" for who in "AB" for value in ANSWERS):
                took += self.play([*actions, line], depth - 1)
                if took == 2:
                    break
            if took:
                return True
        return self.end(actions, "no answer: " + str(said))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("adapter", "pack", "cards", "out"):
        p.add_argument(f"--{name}", required=True)
    p.add_argument("--event", choices=tuple(CARDS), default="creature")
    p.add_argument("--name", default="", help="only pairs with a card whose name fits")
    args = p.parse_args()
    pack = changed.Pack([args.cards])
    table, start, count, kinds = Table(engine.Adapter(args.adapter, args.pack, paired=True), pack), time.time(), 0, Counter()
    names, types = [n for n in CARDS[args.event] if n in pack.names], {r["name"]: r["type_line"] for r in pack.rows.values()}
    rest = [(SPELL[args.event], "$w", "A", "hand"), ("Grizzly Bears", "$g1", "A", "battlefield"), ("Hill Giant", "$g2", "A", "battlefield"),
            ("Forest", "$f1", "A", "battlefield"), ("Forest", "$f2", "A", "battlefield")]

    def game(*cards):
        g = Game(table, [(n, v, side, "graveyard") for n, v, side in cards] + rest)
        g.play(["A cast $w;"])
        return g.stops

    alone = {n: game((n, "$x", "A")) for n in names}
    print("alone with a stop:", {n: s[0][1][:80] for n, s in alone.items() if s} or "none", flush=True)
    with open(args.out, "w") as out:
        for i, first in enumerate(names):
            for second in names[i:]:
                if not (re.search(args.name, first) or re.search(args.name, second)):
                    continue
                for side in "A" if args.event == "land" else "AB":
                    if first == second and side == "A" and "Legendary" in types[first]:
                        continue
                    count += 1
                    if stops := game((first, "$x", "A"), (second, "$y", side)):
                        kinds[re.sub(r"EntityId \{[^}]*\}|\d+", "#", stops[0][1])[:110]] += 1
                        out.write(json.dumps({"first": first, "second": second, "side": side, "alone": bool(alone[first] or alone[second]), "stops": stops[:3]}) + "\n")
                        out.flush()
    for kind, n in kinds.most_common():
        print(f"{n:5} {kind}")
    print(f"done: {count} pairs of {len(names)} cards, {sum(kinds.values())} stop, {time.time() - start:.0f} s")


if __name__ == "__main__":
    main()
