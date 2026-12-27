#!/usr/bin/env python3
"""Random games with real cards: what stops the engine, or only the view of a player?

    mix.py --adapter FILE --pack PACK --cards CARDS.jsonl --out OUT.jsonl [--seeds FIRST-LAST] [--print]

Each seed is one short game of two players. Random permanents lie on both sides, random cards are in the hands, graveyards and libraries, and
both players have much mana. A casts three to five spells or activates abilities, B sometimes answers with an instant, and some games go on
with an attack and the next turn. A question is answered by trying random answers until the engine takes one. So each game is a legal one, and
the engine must be able to go on. At the end the game runs once more through the views of the players.
The tool finds only stops: an engine fault, a view that stops where the engine goes on, or two boundaries with different results.
It cannot see a wrong result of a rule. Each stop is made smaller: cards and actions are removed as long as the same message comes.

Each line of OUT.jsonl that has "seed" is a stop with its script. The other lines ("at") say how far the run is: a second start goes on there.
A stop can come from an answer that no player could give (the engine looks at some answers late). Read the case before you call it a fault.
One process plays a game in two or three seconds. Long games cost much more, because each try plays the game again from its start.
"""
import argparse
import json
from pathlib import Path
import random
import re
import sys
import time

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
RUNNER = HERE.parents[1] / "compliance/runner"
if RUNNER.is_dir():
    sys.path.insert(0, str(RUNNER))
import engine  # noqa: E402

HEAD = ('compliance = 5;\nid = "mix.game";\ncase = "A random game";\nrules = "mcr-2026-08-07";\noracle = "oracle-2026-08-22";\n'
        'defaults = isolated_action_v3;\ntags = ["fault"];\ncovers = ["117.1"];\n\n')
BASICS = ("Plains", "Island", "Swamp", "Mountain", "Forest")
COLORS = "white: {0}, blue: {0}, black: {0}, red: {0}, green: {0}, colorless: {0}"
ASKS = re.compile(r"(?:opened|suspended for) (?:an? )?([a-z -]+?) with no following")
OTHER = {"A": "B", "B": "A"}


def front(row):
    return (row.get("card_faces") or [row])[0] | {"type_line": row["type_line"].split(" // ")[0]}


def text_of(row):
    return front(row).get("oracle_text") or row.get("oracle_text") or ""


class Game:
    """The cards of the state and the actions so far."""

    def __init__(self, ids, cards, actions, mana=12):
        self.ids, self.cards, self.actions, self.mana = ids, cards, actions, mana

    def script(self, extra=()):
        lines = ["state {", "  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }"]
        lines += [f"  mana {p} = {{ {COLORS.format(self.mana)} }};" if self.mana else f"  mana {p} = {{}};" for p in "AB"]
        for p in "AB":
            pile = [c for c in self.cards if c[2] == p and c[3] == "library"]
            if pile:
                lines.append(f"  zone {p}.library bottom_to_top {{ " + " ".join(f'card oracle "{self.ids[n]}" as {v};' for n, v, *_ in pile) + " }")
        for name, var, player, zone, more in self.cards:
            if zone == "library":
                continue
            place = f"controller = {player}; zone = battlefield; controlled_since = before_current_turn;" if zone == "battlefield" else f"zone = {zone};"
            lines.append(f'  card oracle "{self.ids[name]}" as {var} {{ owner = {player}; {place}{more} }}')
        return HEAD + "\n".join(lines) + "\n}\n\nactions {\n" + "".join(f"  {a}\n" for a in [*self.actions, *extra]) + "}\n"


class Player:
    """Plays one game. `run` gives (kind, message): ok, asks, refused or stop."""

    def __init__(self, adapter):
        self.adapter, self.runs = adapter, 0

    def once(self, script, boundary):
        self.runs += 1
        code, payload = self.adapter.run(script, boundary)
        if code == 0:
            return "ok", payload
        said = engine.diagnostic(payload)
        if "turn advance reached" in said:  # the script asks for an attack or a block where none can be
            return "refused", said
        if code == 4 and "adapter" not in said[:7] or "PlayerView" in said or "nconsisten" in said or "ncomplete" in said:
            return "stop", said
        if m := ASKS.search(said):
            return "asks", m[1]
        return "refused", said

    def native(self, script):
        return self.once(script, "native")

    def view(self, script, kind=None, said=None):
        """What the view of a player says where the engine goes on, or None if both agree."""
        if kind is None:
            kind, said = self.once(script, "native")
        seen, text = self.once(script, "player-view")
        if kind in ("ok", "asks") and seen != kind:
            return f"view: {text if isinstance(text, str) else seen}"
        if kind == "ok" and said != text:
            return "view: another result"
        return None


def clean(said):
    """The message without the numbers of the objects."""
    return re.sub(r"EntityId \{[^}]*\}|\d+", "#", said if isinstance(said, str) else "")[:230]


class Maker:
    def __init__(self, rows, rng):
        self.rng, self.rows = rng, rows
        self.land = [r for r in rows if "Land" in r["type_line"]]
        self.stay = [r for r in rows if re.search("Creature|Artifact|Enchantment", front(r)["type_line"]) and not re.search("Aura|Saga|Class|Case|Room|Siege|Background", r["type_line"]) and text_of(r)]
        self.cast = [r for r in rows if "Land" not in front(r)["type_line"] and text_of(r) and not re.search(r"\bante\b", text_of(r))]
        self.fast = [r for r in self.cast if "Instant" in front(r)["type_line"] or "Flash" in text_of(r)]

    def cards(self):
        rng, out, n = self.rng, [], 0

        def add(row, player, zone, more=""):
            nonlocal n
            n += 1
            out.append((row["name"], f"${player.lower()}{n}", player, zone, more))
        basics = {r["name"]: r for r in self.rows if r["name"] in BASICS}
        for p in "AB":
            for name in BASICS:
                if name in basics and rng.random() < .4:
                    add(basics[name], p, "battlefield")
            for row in rng.sample(self.stay, rng.randint(2, 4)):
                more = ' counters = {"+1/+1": 2};' if front(row).get("toughness") in ("0", "*") else ""
                add(row, p, "battlefield", more)
            for row in rng.sample(self.cast, 7 if p == "A" else 1) + rng.sample(self.fast, 1 if p == "A" else 4):
                add(row, p, "hand")
            for row in rng.sample(self.cast, 2) + rng.sample(self.land, 1):
                add(row, p, "graveyard")
            for row in rng.sample(self.cast, 6) + rng.sample(self.land, 2):
                add(row, p, "library")
        return out


class Play:
    def __init__(self, game, player, rows, rng):
        self.g, self.p, self.rows, self.rng = game, player, rows, rng
        self.stops = []

    def variables(self, zones=("battlefield",), player=None):
        got = [v for _, v, p, z, _ in self.g.cards if z in zones and player in (None, p)]
        if zones == ("hand",):
            got = [v for v in got if not any(f"cast {v}" in a for a in self.g.actions)]
        self.rng.shuffle(got)
        return got

    def goals(self, k):
        """Random targets: players, permanents, tokens, cards of the graveyards, spells."""
        cards = [v for _, v, _, z, _ in self.g.cards if z in ("battlefield", "graveyard", "hand") and not self.basic(v)]
        got = ["A", "B", "$created_token_1", *cards]
        self.rng.shuffle(got)
        return got[:k]

    def sorcery(self):
        """Any card of A without flash: the answer to its cast shows whether the stack is empty."""
        return next((v for n, v, p, z, _ in self.g.cards if p == "A" and z == "hand" and "Instant" not in front(self.rows[n])["type_line"]), "$a1")

    def basic(self, v):
        return next((n for n, w, *_ in self.g.cards if w == v), "") in BASICS

    def stop(self, extra, said):
        self.stops.append((Game(self.g.ids, self.g.cards, [*self.g.actions, *extra], self.g.mana), said))

    def answer(self, extra, last, look=True):
        """Answers the questions after `extra` until none is open. Gives all actions, or None if the game stops or no answer is taken."""
        for _ in range(9):
            script = self.g.script(extra)
            kind, said = self.p.native(script)
            if kind == "stop":
                self.stop(extra, clean(said))
                return None
            if kind == "refused":
                return None
            if kind == "ok":
                if not look or "decision_pending" not in str(self.p.native(self.g.script([*extra, "A activate $a1 ability printed 9;"]))[1]):
                    return extra
                said = "yes or no"          # a script may end while such a question is open
            line = self.find(extra, said, last)
            if line is None:
                return None
            extra = [*extra, line]
        return None

    def answers(self, asked):
        """Random answers to try. A number is the place in the list of the engine, so an answer can name cards that lie in the library."""
        rng = self.rng
        objects = self.goals(40)
        one = [o for o in objects if o.startswith("$")]
        counts = ["1", "2", "3", "[]", "[1]", "[2]", "[1, 2]", "[2, 3]", "[1, 2, 3]", "[1, 2, 3, 4]", "[1, 2, 3, 4, 5]", "[1, 2, 3, 4, 5, 6]", "ordered [1]", "ordered [2, 1]", "ordered [1, 2, 3]"]
        words = ["true", "false", "0", "red", "blue", '"Goblin"', "Elf", "forest", "tap", "untap", "[mode 1]", "A", "B"]
        rng.shuffle(counts)
        rng.shuffle(words)
        if asked == "targets":
            return objects + [f"[{o}]" for o in objects] + ["[]"] + [f"[{a}, {b}]" for a, b in zip(one, one[1:])]
        if "object" in asked:
            return counts + words + one[:12] + [f"[{o}]" for o in one[:12]]
        return words + counts + objects[:12]

    def find(self, extra, asked, last):
        """One line that the engine takes. The first loop finds who is asked by which object, the second one the answer."""
        sources = [s for s in dict.fromkeys([last, *self.variables(("battlefield",)), *self.variables(("hand", "graveyard", "library")), "$created_token_1"]) if not self.basic(s)]
        end = self.p.runs + 90
        for player in ("A", "B"):
            for source in sources:
                if self.p.runs > end:
                    return None
                kind, said = self.p.native(self.g.script([*extra, f"{player} choose for {source} choice 0 = 77;"]))
                if kind == "refused" and re.search("^choice source|authority or occurrence|unknown", said):
                    continue
                if kind == "refused" and "decision authority" in said:
                    break
                for value in self.answers(asked):
                    line = f"{player} choose for {source} choice 0 = {value};"
                    kind, said = self.p.native(self.g.script([*extra, line]))
                    if kind in ("ok", "asks"):
                        return line
                    if kind == "stop":
                        self.stop([*extra, line], clean(said))
                        return None
        for line in ("A payment auto;", "B payment auto;", "A payment cancel;", "B payment cancel;", "A cancel decision;", "B cancel decision;"):
            if self.p.native(self.g.script([*extra, line]))[0] in ("ok", "asks"):
                return line
        return None

    def choices(self, row, player):
        """Random additions to a cast or an activation, made from the words of the card."""
        rng, text, more = self.rng, text_of(row), []
        cost = front(row).get("mana_cost") or ""
        if "{X}" in cost or "{X}" in text.split(":")[0]:
            more.append("variable x = 2;")
        if re.search(r"[Cc]hoose (one|two|up to|one or)", text):
            more.append(f"mode_group 1 = [mode {rng.randint(1, max(1, text.count('•')))}];")
        cost_words = " ".join(re.findall(r"additional cost[^.]*\.|^[^:\n]*:", text, re.M))
        own = [v for v in self.variables(("battlefield",), player) if not self.basic(v)]
        hand = self.variables(("hand",), player)
        if "acrifice" in cost_words and own:
            more.append(f"sacrifice = {rng.choice(own)};")
        if "iscard" in cost_words and hand:
            more.append(f"discard = {rng.choice(hand)};")
        return more

    def act(self, player, verb, row):
        """Tries the action without and with targets. Each try that the engine takes is played to its end."""
        text, tries = text_of(row), []
        more = self.choices(row, player)
        plain = f" choosing {{ {' '.join(more)} }}" if more else ""
        aims = len(re.findall(r"\btarget\b|^Enchant ", text, re.M))
        if not aims or self.rng.random() < .2:
            tries.append(plain)
        for goal in self.goals(9 if aims else 0):
            if aims == 1 or self.rng.random() < .5:
                tries.append(f"{plain} targeting {goal}" if not more else f" choosing {{ {' '.join(more)} target_group 1 = [{goal}]; }}")
            else:
                tries.append(f" choosing {{ {' '.join(more)} target_group 1 = [{goal}]; target_group 2 = [{self.goals(1)[0]}]; }}")
        for t in tries:
            kind, said = self.p.native(self.g.script([f"{player} {verb}{t};"]))
            if kind == "stop":
                self.stop([f"{player} {verb}{t};"], clean(said))
                return None
            if kind != "refused":
                return t
            if re.search("unknown_ability|timing|cannot_pay|no_legal|no_priority|unavailable|not_in_hand|decision_pending", said):
                break
        return None

    def step(self, action, last, look=True):
        done = self.answer([action], last, look)
        if done:
            self.g.actions += done
        return bool(done)

    def play(self):
        rng, names = self.rng, {v: self.rows[n] for n, v, *_ in self.g.cards}
        for _ in range(rng.randint(3, 5)):
            what = rng.random()
            if what < .65:
                hand = self.variables(("hand",), "A")
                if not hand:
                    continue
                var = hand[0]
                t = self.act("A", f"cast {var}", names[var])
                if t is None:
                    continue
                fast = self.variables(("hand",), "B")
                if fast and rng.random() < .35 and " choosing" not in t:
                    if not self.step(f"A cast {var} hold{t};", var):
                        continue
                    self.step("A pass priority;", var)
                    u = self.act("B", f"cast {fast[0]}", names[fast[0]])
                    if u is None or not self.step(f"B cast {fast[0]}{u};", fast[0]):
                        self.step("B pass priority;", var)
                    if "timing" in str(self.p.native(self.g.script([f"A cast {self.sorcery()};"]))[1]):
                        self.step("A pass priority; B pass priority;", var)
                else:
                    self.step(f"A cast {var}{t};", var)
            else:
                own = [v for v in self.variables(("battlefield", "hand"), "A") if ":" in text_of(names[v]) and not self.basic(v)]
                if not own:
                    continue
                verb = f"activate {own[0]} ability printed {rng.choice((1, 1, 2, 3))}"
                t = self.act("A", verb, names[own[0]])
                if t is not None:
                    self.step(f"A {verb}{t};", own[0])
            if len(self.stops) > 3:
                return
        if rng.random() < .08:
            self.fight(names)
        if self.g.actions and (seen := self.p.view(self.g.script())):
            self.stop([], clean(seen))

    def fight(self, names):
        """An attack with some creatures, blocks, and passes until the next turn of A."""
        rng, some = self.rng, lambda p: [v for v in self.variables(("battlefield",), p) if "Creature" in front(names[v])["type_line"]]
        mine = some("A")[: rng.randint(1, 3)]
        while mine and not self.step(f"A attack [{', '.join(mine)}] at B hold;", mine[0]):
            mine.pop()
        if mine:
            self.step("A pass priority;", mine[0]) and self.step("B pass priority;", mine[0])
            theirs = some("B")
            if theirs and rng.random() < .7:
                self.step(f"B block [{theirs[0]} -> {mine[0]}];", mine[0]) or self.step("B block [];", mine[0])
        pair = "A pass priority; B pass priority;"
        for _ in range(16 if rng.random() < .3 else 5):
            if len(self.stops) > 3 or not any(self.step(x, "$a6", False) for x in (" ".join([pair] * 3), pair, "A pass priority;", "B pass priority;", "B attack [];", "B attack [] at A;", "A block [];")):
                break
        self.step("A pass priority;", "$a6") or self.step("B pass priority;", "$a6")


def smaller(game, said, player):
    """Removes actions and cards as long as the same message comes."""
    def same(g):
        kind, text = player.native(g.script())
        if kind == "stop":
            return clean(text) == said
        if said.startswith("view") and kind in ("ok", "asks"):
            return clean(player.view(g.script()) or "") == said
        return False
    if not same(game):
        return None
    changed = True
    while changed:
        changed = False
        for part in ("actions", "cards"):
            items = getattr(game, part)
            for i in reversed(range(len(items))):
                if part == "cards" and any(re.search(re.escape(items[i][1]) + r"\b", a) for a in game.actions):
                    continue
                less = Game(game.ids, game.cards, game.actions, game.mana)
                setattr(less, part, items[:i] + items[i + 1:])
                if less.actions and same(less):
                    game, items, changed = less, getattr(less, part), True
    return game


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--adapter", required=True)
    p.add_argument("--pack", required=True)
    p.add_argument("--cards", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--seeds", default="1-1000")
    p.add_argument("--print", action="store_true")
    args = p.parse_args()
    rows = [json.loads(x) for x in open(args.cards)]
    table, ids = {r["name"]: r for r in rows}, {r["name"]: r["oracle_id"] for r in rows}
    out, first, last = Path(args.out), *map(int, args.seeds.split("-"))
    if out.exists():
        first = max([first, *(r["at"] + 1 for r in map(json.loads, open(out)) if "at" in r)])
    player, seen, start, count, taken = Player(engine.Adapter(args.adapter, args.pack, paired=True)), set(), time.time(), 0, 0
    with open(out, "a") as file:
        for seed in range(first, last + 1):
            rng = random.Random(seed)
            play = Play(Game(ids, Maker(rows, rng).cards(), []), player, table, rng)
            play.play()
            taken += len(play.g.actions)
            if args.print:
                print(play.g.script(), len(play.stops))
            for game, said in play.stops:
                least = smaller(game, said, player)
                if least is None:
                    file.write(json.dumps({"seed": seed, "said": said, "lost": True}) + "\n")
                    continue
                names = sorted({n for n, *_ in least.cards})
                key = (said, *names)
                if key not in seen:
                    seen.add(key)
                    count += 1
                    file.write(json.dumps({"seed": seed, "said": said, "cards": names, "actions": least.actions, "script": least.script()}) + "\n")
            file.write(json.dumps({"at": seed}) + "\n")
            file.flush()
    print(f"done: seeds {first} to {last}, {taken} actions, {count} stops, {player.runs} runs, {time.time() - start:.0f} s")


if __name__ == "__main__":
    main()
