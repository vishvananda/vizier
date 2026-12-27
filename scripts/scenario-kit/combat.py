#!/usr/bin/env python3
"""Random ordinary combats against a small model of the combat rules. The model does not know the engine.

    combat.py --adapter FILE --pack PACK --cards CARDS.jsonl --out OUT.jsonl [--seeds FIRST-LAST] [--players 2|3] [--turns N]
    combat.py --kit KIT --out OUT.jsonl ...

Each seed is one small game: plain creatures with keyword counters, planeswalkers, and instants for one mana. The players attack,
block, cast their spells in each step, assign the damage and go on to the next turns; with three players somebody may concede.
All choices are random and legal. The model says what must come out (rules 506 to 511, 702, 704 and 800.4), and the engine runs the
same script on both boundaries. PACK, CARDS.jsonl and the adapter are the same as for sweep.py; the plain creatures come from the
card list, and spells or planeswalkers that are not in it are left out.

Each line of OUT.jsonl that has "seed" is a difference: the failures and the script with its facts, which is a case that somebody
can make smaller. The other lines ("at") say how far the run is: a second start with the same arguments goes on there. `--print`
shows the scripts of the seeds. One process needs about a tenth of a second for a seed.

**Take a large pack**, best the published one. The engine keeps some records of a combat only when a card of the pack asks for them:
a fault with an attacked planeswalker showed itself with 7,000 cards in the pack, and never with 80.

A difference may be an error of the model. Read the rule before you call it a fault. "notes" in a line of OUT.jsonl names what was
special in that game.
"""
import argparse
import itertools
import json
from pathlib import Path
import random
import re
import sys
import time

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
RUNNER = HERE.parents[1] / "compliance/runner"
if RUNNER.is_dir():                                     # in the repository; a kit has its own copy, which engine.py finds
    sys.path.insert(0, str(RUNNER))
import engine  # noqa: E402
import sweep  # noqa: E402

KEYWORDS = ["flying", "reach", "first strike", "double strike", "trample", "deathtouch", "lifelink", "vigilance", "indestructible", "menace"]
WALKERS = ["Jace Beleren", "Liliana of the Veil", "Chandra, Flamecaller", "Domri Rade"]
LANDS = {"white": "Plains", "blue": "Island", "black": "Swamp", "red": "Mountain", "green": "Forest"}
# name: (color, what it may target, power, toughness and keyword until end of turn)
SPELLS = {
    "Shock": ("red", "any"), "Lightning Bolt": ("red", "any"), "Unsummon": ("blue", "creature"), "Cloudshift": ("white", "own creature"),
    "Swords to Plowshares": ("white", "creature"), "Fog": ("green", None),
    "Giant Growth": ("green", "creature", 3, 3, None), "Disfigure": ("black", "creature", -2, -2, None),
    "Kindled Fury": ("red", "creature", 1, 0, "first strike"), "Interjection": ("white", "creature", 2, 2, "first strike"),
    "Raking Claws": ("red", "creature", 0, 0, "double strike"), "Massive Might": ("green", "creature", 2, 2, "trample"),
    "Jump": ("blue", "creature", 0, 0, "flying"),
}


class Thing:
    """A creature or a planeswalker."""

    def __init__(self, name, card, owner, power=0, toughness=0, keywords=(), loyalty=None):
        self.name, self.card, self.owner, self.controller = name, card, owner, owner
        self.base, self.keywords, self.loyalty = (power, toughness), set(keywords), loyalty
        self.zone, self.tapped, self.since = "battlefield", False, 0
        self.counters = set(keywords)
        self.clean()
        self.leave_combat()

    def clean(self):
        """What ends in the cleanup step."""
        self.damage, self.deadly, self.pump, self.gained = 0, False, [0, 0], set()

    def leave_combat(self):
        self.attacks, self.blocked, self.blocks = None, False, None

    def has(self, keyword):
        return keyword in self.counters or keyword in self.gained

    @property
    def power(self):
        return self.base[0] + self.pump[0]

    @property
    def toughness(self):
        return self.base[1] + self.pump[1]

    @property
    def here(self):
        return self.zone == "battlefield"


class Over(Exception):
    """Only one player is left."""


class Game:
    def __init__(self, rng, creatures, walkers, spells, players, turns):
        self.rng, self.players, self.turns = rng, "ABC"[:players], turns
        self.life = {p: rng.randint(9, 20) for p in self.players}
        self.start_life = dict(self.life)
        self.left, self.active, self.turn = {}, "A", 3
        self.things, self.hands, self.lines, self.fog, self.notes = [], {p: [] for p in self.players}, [], False, set()
        for p in self.players:
            for i in range(rng.choice([1, 2, 2, 3, 3, 4]) if p == "A" else rng.choice([0, 1, 2, 2, 3])):
                card, power, toughness = rng.choice(creatures)
                count = rng.choice([0, 0, 1, 1, 1, 2, 2, 3])
                self.things.append(Thing(f"${p.lower()}{i + 1}", card, p, power, toughness, rng.sample(KEYWORDS, count)))
            for i, card in enumerate(rng.sample(walkers, min(len(walkers), rng.choice([0, 0, 1, 1, 2])))):
                self.things.append(Thing(f"$w{p.lower()}{i + 1}", card, p, loyalty=rng.randint(1, 7)))
            for i in range(rng.choice([0, 1, 1, 2, 3])):
                card = rng.choice(spells)
                if card != "Fog" or not any(c == "Fog" for hand in self.hands.values() for _, c in hand):    # two Fogs ask which one prevents the damage
                    self.hands[p].append((f"$s{p.lower()}{i + 1}", card))
        self.start = [(t.name, t.card, t.owner, sorted(t.counters), t.loyalty) for t in self.things]
        self.cards = {p: list(hand) for p, hand in self.hands.items()}
        self.graves = {}                                # where each spell card has gone
        self.where = "main"

    # --- the table ---

    @property
    def playing(self):
        """The players who are in the game, in turn order from the active player on."""
        i = self.players.index(self.active)
        return [p for p in self.players[i:] + self.players[:i] if p not in self.left]

    def creatures(self, player=None):
        return [t for t in self.things if t.here and t.loyalty is None and player in (None, t.controller)]

    def attackers(self):
        return [t for t in self.creatures() if t.attacks]

    def defender(self, attacker):
        """The defending player for this attacker (508.5)."""
        return attacker.attacks if isinstance(attacker.attacks, str) else attacker.attacks.controller

    def say(self, line):
        self.lines.append(line)

    def pass_all(self, first=None):
        """Everybody passes, from this player on."""
        order = self.playing
        i = order.index(first or order[0])
        self.say(" ".join(f"{p} pass priority;" for p in order[i:] + order[:i]))

    # --- what happens to things ---

    def move(self, thing, zone):
        if thing.name in self.deserted:
            self.notes.add("the attacked planeswalker leaves after one of its attackers, or with it")
        self.gone_from_combat(thing)
        thing.zone = zone
        thing.leave_combat()

    def gone_from_combat(self, thing):
        if isinstance(thing.attacks, Thing):
            self.deserted.add(thing.attacks.name)

    deserted = frozenset()

    def hit(self, source, target, amount):
        """Damage. The source is a creature or None for a spell."""
        if amount <= 0:
            return
        if isinstance(target, str):
            if target not in self.left:
                self.life[target] -= amount
        elif target.loyalty is not None:
            target.loyalty = max(0, target.loyalty - amount)
        else:
            target.damage += amount
            target.deadly |= bool(source and source.has("deathtouch"))
        if source and source.has("lifelink"):
            self.life[source.controller] += amount

    def state_based(self):
        """Rule 704.5, again and again until nothing happens."""
        while True:
            losers = [p for p in self.playing if self.life[p] <= 0]
            dying = [t for t in self.things if t.here and (
                t.loyalty == 0 if t.loyalty is not None else
                t.toughness <= 0 or not t.has("indestructible") and (t.damage >= t.toughness or t.deadly))]
            for t in self.things:
                t.deadly = False
            if not losers and not dying:
                return
            for t in dying:                             # they leave at the same time
                self.gone_from_combat(t)
            for t in dying:
                self.move(t, f"{t.owner}.graveyard")
            for p in losers:
                self.leave(p)

    def leave(self, player, how="lost"):
        """Rule 800.4a. No thing is under the control of a player who does not own it."""
        self.left[player] = how
        for t in self.things:
            if t.owner == player:
                if t.here:
                    self.move(t, None)
                t.zone = None
        self.graves = {name: zone for name, zone in self.graves.items() if not zone.startswith(player)}
        self.hands[player] = []
        if len(self.players) - len(self.left) == 1:
            raise Over

    # --- spells ---

    def spells(self, chance):
        """Some players cast spells with an empty stack, one after the other. The active player has priority before and after."""
        while self.rng.random() < chance:
            # Directly after a block a concession would let the script run on through the combat.
            if len(self.playing) == 3 and self.rng.random() < 0.06 and isinstance(self.lines[-1], str):
                who = self.rng.choice(self.playing[1:])
                self.say(f"{who} concede;")
                self.leave(who, "conceded")
                continue
            able = [(p, s) for p in self.playing for s in self.hands[p]]
            if not able:
                return
            player, (name, card) = self.rng.choice(able)
            kind = SPELLS[card][1]
            targets = {"any": self.creatures() + [t for t in self.things if t.here and t.loyalty is not None] + self.playing,
                       "creature": self.creatures(), "own creature": self.creatures(player), None: [None]}[kind]
            if not targets:
                continue
            target = self.rng.choice(targets)
            order = self.playing
            for p in order[:order.index(player)]:
                self.say(f"{p} pass priority;")
            self.hands[player].remove((name, card))
            word = target if isinstance(target, str) else target and target.name
            self.say(f"{player} cast {name}{f' targeting {word}' if word else ''} hold;")
            self.pass_all(player)
            self.graves[name] = f"{player}.graveyard"
            self.resolve(card, player, target)
            self.state_based()

    def resolve(self, card, player, target):
        if card in ("Shock", "Lightning Bolt"):
            self.hit(None, target, 2 if card == "Shock" else 3)
        elif card == "Unsummon":
            self.move(target, f"{target.owner}.hand")
        elif card == "Swords to Plowshares":
            self.life[target.controller] += max(0, target.power)
            self.move(target, "exile")
        elif card == "Cloudshift":                      # a new object without counters
            self.move(target, "battlefield")
            target.clean()
            target.counters, target.tapped, target.since = set(), False, self.turn
        elif card == "Fog":
            self.fog = True
        else:
            power, toughness, keyword = SPELLS[card][2:]
            target.pump = [target.pump[0] + power, target.pump[1] + toughness]
            target.gained |= {keyword} - {None}

    # --- the combat phase ---

    def combat(self):
        me, rng = self.active, self.rng
        self.deserted = set()
        others = [p for p in self.playing if p != me]
        goals = others + [t for t in self.things if t.here and t.loyalty is not None and t.controller in others]
        able = [t for t in self.creatures(me) if not t.tapped and t.since < self.turn]
        chosen = [t for t in able if rng.random() < 0.75]
        first = others[0]
        words = []
        for t in chosen:
            t.attacks = rng.choice(goals)
            t.tapped = not t.has("vigilance")
            goal = t.attacks if isinstance(t.attacks, str) else t.attacks.name
            words.append(t.name if goal == first else f"{t.name} -> {goal}")
        if not chosen:                                  # the blockers and damage steps are left out (508.8)
            self.say(f"{me} attack [] at {first};")
            self.where = "main"
            return
        self.say(f"{me} attack [{', '.join(words)}] at {first} hold;")
        asked = [p for p in others if any(self.defender(t) == p for t in chosen)]
        self.spells(0.35)
        self.pass_all()
        self.block(asked)
        self.spells(0.35)
        self.pass_all()
        self.damage()

    def block(self, asked):
        blocks = {p: [] for p in self.playing}
        for p in [q for q in asked if q not in self.left]:
            mine = [t for t in self.attackers() if self.defender(t) == p]
            for b in self.creatures(p):
                can = [a for a in mine if not b.tapped and (not a.has("flying") or b.has("flying") or b.has("reach"))]
                if can and self.rng.random() < 0.7:
                    b.blocks = self.rng.choice(can)
            for a in mine:                              # one creature alone cannot block an attacker with menace (702.111b)
                on = [b for b in self.creatures(p) if b.blocks is a]
                if a.has("menace") and len(on) == 1:
                    on[0].blocks = None
            for b in self.creatures(p):
                if b.blocks:
                    b.blocks.blocked = True
                    blocks[p].append(f"{b.name} -> {b.blocks.name}")
        # The script language wants a line for some of the players who do not block, and for others not. When nobody can block, the
        # player view may want the line of a player who has left the game.
        blocks = {p: blocks.get(p, []) for p in self.players}
        others = [p for p in self.players if p != self.active]
        ways = [[p for p in self.playing[1:] if p in asked or blocks[p]]]
        ways += [[p for p, on in zip(others, some) if on or blocks[p]] for some in itertools.product((True, False), repeat=len(others))]
        self.lines.append(["\n  ".join(f"{p} block [{', '.join(blocks[p])}];" for p in way) for way in ways])

    def lethal(self, attacker, blocker):
        """Lethal damage for trample (702.19b, 702.2c)."""
        rest = max(0, blocker.toughness - blocker.damage)
        return min(1, rest) if attacker.has("deathtouch") else rest

    def damage(self):
        def fast(t):
            return t.has("first strike") or t.has("double strike")
        fighting = [t for t in self.creatures() if t.attacks or t.blocks]
        early = [t for t in fighting if fast(t)]
        asked = False
        for step in ([1, 2] if early else [2]):
            now = [t for t in self.creatures() if (t.attacks or t.blocks) and (
                t in early if step == 1 else t not in early or t.has("double strike"))]
            asked = self.deal(now) or step == 2 and asked   # after an assignment the script runs on by itself
            self.where = "main" if asked else "damage"
            self.state_based()
            if step == 1:
                if not asked:
                    self.spells(0.35)
                    self.pass_all()

    def deal(self, sources):
        """One combat damage step (510). True when a player had to divide damage."""
        dealt, questions = [], []
        for t in sources:
            if t.power <= 0:
                continue
            if t.blocks:
                if t.blocks.here and t.blocks.attacks:
                    dealt.append((t, t.blocks, t.power))
                continue
            goal = t.attacks if (t.attacks in self.playing if isinstance(t.attacks, str) else t.attacks.here and t.attacks is not None) else None
            on = [b for b in self.creatures() if b.blocks is t]
            if not t.blocked:
                if goal:
                    dealt.append((t, goal, t.power))
                continue
            least = {b.name: self.lethal(t, b) for b in on}
            over = t.power - sum(least.values()) if t.has("trample") and goal else 0
            if not on:
                if t.has("trample") and goal:           # nobody is left to assign damage to (702.19e)
                    dealt.append((t, goal, t.power))
                continue
            if len(on) == 1 and over <= 0:
                dealt.append((t, on[0], t.power))
                if t.has("trample") and not goal and t.power > least[on[0].name]:      # one answer is legal, and the engine asks
                    questions.append(f"{t.controller} assign combat_damage from {t.name} = [{on[0].name}: {t.power}];")
                continue
            share = {b.name: 0 for b in on}
            rest = t.power
            names = [b.name for b in on]
            if over > 0:
                share.update(least)
                rest = over
                names.append("goal")
                share["goal"] = 0
            for _ in range(rest):
                share[self.rng.choice(names)] += 1
            if over > 0 and self.rng.random() < 0.5:    # as much as possible goes through
                share = {**least, "goal": over}
            word = goal if isinstance(goal, str) else goal and goal.name
            questions.append(f"{t.controller} assign combat_damage from {t.name} = [" + ", ".join(f"{word if n == 'goal' else n}: {k}" for n, k in share.items()) + "];")
            for b in on:
                dealt.append((t, b, share[b.name]))
            if share.get("goal"):
                dealt.append((t, goal, share["goal"]))
        if questions:
            self.lines.append(["\n  ".join(order) for order in itertools.permutations(questions[:4])])
        if not self.fog:
            for source, target, amount in dealt:
                self.hit(source, target, amount)
        return bool(questions)

    # --- the turns ---

    def next_turn(self):
        for _ in range({"damage": 2, "main": 0}[self.where] + 2):       # end of combat, second main phase; end step, upkeep
            self.pass_all()
        self.active, self.fog = self.playing[1], False
        self.turn += 1
        for t in self.things:
            t.leave_combat()
            t.clean()
            if t.controller == self.active:
                t.tapped = False
        self.pass_all()                                 # upkeep
        self.pass_all()                                 # draw step
        self.where = "main"

    def play(self):
        try:
            for i in range(self.turns):
                if i:
                    self.next_turn()
                self.combat()
        except Over:
            self.notes.add("over")
        return self

    # --- the texts ---

    def state(self, ids):
        order = self.players[1:] + self.players[0]
        text = f"state {{\n  turn {{ number = 3; active = A; phase = precombat_main; step = none; upcoming = [{', '.join(order)}]; }}\n"
        text += "".join(f"  player {p} {{ life = {self.start_life[p]}; }}\n" for p in self.players) + "".join(f"  mana {p} = {{}};\n" for p in self.players)
        for name, card, owner, counters, loyalty in self.start:
            more = [f'"{k}": 1' for k in counters] + ([f'"loyalty": {loyalty}'] if loyalty else [])
            text += sweep.card(ids[card], name, owner, "battlefield", f" counters = {{{', '.join(more)}}};" if more else "")
        for p in self.players:
            for name, card in self.cards[p]:
                text += sweep.card(ids[card], name, p, "hand")
                text += sweep.card(ids[LANDS[SPELLS[card][0]]], f"$l{name[1:]}", p, "battlefield")
                if card == "Raking Claws":              # one more mana of any color: an automatic payment may take the land of another spell
                    for color in sorted({SPELLS[c][0] for _, c in self.cards[p]}):
                        text += sweep.card(ids[LANDS[color]], f"$k{name[1:]}{color}", p, "battlefield")
            text += f"  zone {p}.library bottom_to_top {{ " + " ".join(f'card oracle "{ids["Forest"]}" as $d{p.lower()}{i};' for i in range(self.turns + 2)) + " }\n"
        return text + "}\n"

    def scripts(self, head, ids):
        """The same game in each way in which the script language may want the blocks and assignments."""
        ways = [line if isinstance(line, list) else [line] for line in self.lines]
        for pick in itertools.islice(itertools.product(*(list(dict.fromkeys(w)) for w in ways)), 32):
            yield head + self.state(ids) + "\nactions {\n  " + "\n  ".join(line for line in pick if line) + "\n}\n"

    def check(self):
        facts = [f"{p}.participation = {self.left[p]};" if p in self.left else f"{p}.life = {self.life[p]};" for p in self.players]
        if "over" in self.notes:
            return "legal;\n" + "\n".join(facts) + "\n"
        for t in self.things:
            if t.zone is None:
                continue
            facts.append(f"{t.name}.zone = {t.zone};")
            if t.here and t.loyalty is not None:
                facts.append(f'{t.name}.counter["loyalty"] = {t.loyalty};')
            elif t.here:
                facts += [f"{t.name}.tapped = {str(t.tapped).lower()};", f"{t.name}.damage = {t.damage};", f"{t.name}.power = {t.power};", f"{t.name}.toughness = {t.toughness};"]
        facts += [f"{name}.zone = {zone};" for name, zone in self.graves.items()]
        return "legal;\n" + "\n".join(facts) + "\n"


def plain_creatures(rows):
    """One creature without rules text for each power and toughness."""
    found = {}
    for row in sorted(rows, key=lambda r: r["name"]):
        if re.match("(Artifact )?Creature", row["type_line"]) and not sweep.rules_text(row) and str(row["power"]).isdigit() and str(row["toughness"]).isdigit() and int(row["toughness"]):
            found.setdefault((int(row["power"]), int(row["toughness"])), row["name"])
    return [(name, *size) for size, name in sorted(found.items()) if max(size) <= 7]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--kit", type=Path)
    parser.add_argument("--adapter", type=Path)
    parser.add_argument("--pack", type=Path)
    parser.add_argument("--cards", type=Path, nargs="+")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--seeds", default="1-1000")
    parser.add_argument("--players", type=int, choices=(2, 3), default=2)
    parser.add_argument("--turns", type=int, default=2)
    parser.add_argument("--print", action="store_true", help="print the scripts and run nothing")
    args = parser.parse_args()
    if args.kit:
        args.adapter = args.adapter or args.kit / "bin/vizier-compliance-adapter"
        args.pack = args.pack or args.kit / "wave.vzc"
        args.cards = args.cards or [args.kit / "wave.jsonl"]
    if not (args.cards and (args.print or args.adapter and args.pack and args.out)):
        parser.error("give --kit, or --adapter, --pack and --cards; and --out")
    rows = [row for path in args.cards for row in map(json.loads, open(path))]
    ids = {}
    for row in rows:
        ids.setdefault(row["name"], row["oracle_id"])
    creatures, walkers, spells = plain_creatures(rows), [n for n in WALKERS if n in ids], [n for n in SPELLS if n in ids]
    missing = sorted((set(WALKERS) | set(SPELLS)) - set(ids))
    if missing:
        print("not in the pack:", ", ".join(missing), flush=True)
    if not creatures or any(n not in ids for n in LANDS.values()):
        parser.error("the pack has no plain creature or not all basic lands")
    # A pack knows the rule of a keyword counter only when one of its cards names that counter.
    for keyword in list(KEYWORDS):
        if not any(re.search(rf"\b{keyword}\b.*counter|counter.*\b{keyword}\b", row.get("oracle_text") or "", re.I) for row in rows):
            KEYWORDS.remove(keyword)
            print("no card names this counter:", keyword, flush=True)
    head = sweep.HEAD.format(**sweep.releases(args.kit or HERE)).replace("sweep", "combat")

    def game(seed):
        return Game(random.Random(f"{args.players} {args.turns} {seed}"), creatures, walkers, spells, args.players, args.turns).play()

    first, last = map(int, args.seeds.split("-"))
    if args.print:
        for seed in range(first, last + 1):
            one = game(seed)
            print(f"// seed {seed}\n{next(one.scripts(head, ids))}\n{one.check()}")
        return
    done = max((json.loads(line)["at"] for line in open(args.out) if '"at"' in line), default=first - 1) if args.out.exists() else first - 1
    adapter, found, start = engine.Adapter(args.adapter, args.pack, paired=True), 0, time.time()
    with open(args.out, "a") as out:
        for seed in range(done + 1, last + 1):
            one = game(seed)
            check, best = one.check(), None
            for script in one.scripts(head, ids):
                said = {}
                for boundary in engine.BOUNDARIES:
                    code, payload = adapter.run(script, boundary)
                    if failed := engine.judge(check, code, payload):
                        said[boundary] = [f"{code} {engine.diagnostic(payload)}" if code else "", *failed][:6]
                if not said:
                    best = None
                    break
                if best is None or all(said[b][0].startswith(("1 ", "2 ")) is False for b in said):
                    best = {**said, "script": script}
            if best:
                found += 1
                out.write(json.dumps({"seed": seed, "players": args.players, "turns": args.turns, "notes": sorted(one.notes), **best, "check": check}, ensure_ascii=False) + "\n")
            if seed % 100 == 0 or seed == last:
                out.write(json.dumps({"at": seed, "differences": found, "seconds": round(time.time() - start)}) + "\n")
                out.flush()
    adapter.close()
    print(f"done: seeds {args.seeds}, {found} differences, {round(time.time() - start)} s", flush=True)


if __name__ == "__main__":
    main()
