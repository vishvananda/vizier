#!/usr/bin/env python3
"""Every card of a pack, manifested: a face-down permanent is a 2/2 creature without text, name, colors and mana cost (708.2a).

    hidden.py --adapter BINARY --pack PACK.vzc --cards PACK.jsonl --out OUT.jsonl [--only TEXT] [--games NAME,NAME] [--view]
              [--up | --zones | --enters | --beside | --away | --back | --orb]

So the card under it must never matter. Soul Summons manifests the top card of the library; the same game runs once with a plain card there
and once with each other card, and the whole reports of the engine are compared without the lines that say which card it is.
With --up each creature card is turned face up for its mana cost (701.40b). It did not enter then, so the game must be the same as a game
where the card lies on the battlefield from the start: at once, and after an attack in the next turn of its controller.
With --zones a copy of each card lies in the hand, graveyard, exile and library of both players during a long game with many events: spells,
tokens, counters, life, draws, damage, deaths, an Aura, an Equipment, attacks. Its abilities do not work there (113.6), but for those that say so.
With --enters each creature card is cast beside Humility and each nonbasic land is played beside Blood Moon. Its "enters tapped", "enters with"
and "as this enters" do not apply there and its triggers do not trigger (614.12), so it enters like a card without text.
With --beside each creature card lies on the battlefield beside Humility from the start, in the same games as the manifested cards.
With --away Oubliette phases each creature card out, and the game goes on as if it were not there (702.26b). With --back Oubliette leaves and
the creature phases in tapped; that is no entering (702.26d), so the game must be the same as one where the card lay there tapped from the start.
With --orb each creature card with an ability for "enters" is cast beside Torpor Orb or a card like it, and nothing may trigger.
The games run on the engine alone; with --view they run through the view of the players too, which takes four times as long.
A difference is only a candidate: "put into a graveyard from anywhere" looks at the card in the graveyard (603.6c)."""
import argparse
import json
from pathlib import Path
import re
import time

import changed
from changed import engine, text_of

PLAIN, OTHER, SPELL = "Grizzly Bears", "Forest", "Soul Summons"
HEAD = ('compliance = 5;\nid = "hidden.card";\ncase = "A manifested card is a 2/2 creature without text";\nrules = "mcr-2026-08-07";\n'
        'oracle = "oracle-2026-08-22";\ndefaults = isolated_action_v3;\ntags = ["fault"];\ncovers = ["708.2a"];\n\n')


def play(adapter, script, boundary):
    code, payload = adapter.run(script, boundary)
    return code, (engine.diagnostic(payload)[:160] if code else payload.decode())


def values(text):
    return dict(re.findall(r"(?m)^([\w.$]+) = (.*);$", text))


BOUNDARIES = [engine.BOUNDARIES[0]]


class Table:
    """The start of the games, and the games: lists of actions that a walk with the plain card has found."""

    BEGIN = ()

    def __init__(self, adapter, pack, only):
        self.adapter, self.pack, self.games = adapter, pack, {}
        for name, build in (("murder", self.murder), ("shock", self.shock), ("block", self.block), ("fight", self.fight), ("turns", self.turns)):
            if not only or name in only:
                self.games[name] = build()

    def card(self, name, variable, player, zone="battlefield"):
        there = f"controller = {player}; zone = battlefield; controlled_since = before_current_turn;" if zone == "battlefield" else f"zone = {zone};"
        return f'  card oracle "{self.pack.names[name]}" as {variable} {{ owner = {player}; {there} }}\n'

    def library(self, player, top=None):
        cards = " ".join(f'card oracle "{self.pack.names[OTHER]}" as $l{player.lower()}{i};' for i in range(6))
        return f"  zone {player}.library bottom_to_top {{ {cards}{f' card oracle {chr(34)}{top}{chr(34)} as $x;' if top else ''} }}\n"

    def state(self, top, mana_a="", extra=""):
        return (HEAD + "state {\n  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }\n"
                f"  mana A = {{ white: 1, colorless: 1{mana_a} }};\n  mana B = {{ black: 2, red: 1, colorless: 1 }};\n" + self.library("A", top) + self.library("B")
                + self.card(SPELL if SPELL in self.pack.names else OTHER, "$summons", "A", "hand") + self.card(PLAIN, "$bears", "B") + self.card("Shock", "$shock", "B", "hand") + self.card("Murder", "$murder", "B", "hand") + extra + "}\n\n")

    def script(self, top, actions, **more):
        return self.state(top, **more) + "actions {\n  A cast $summons;\n" + "".join(f"  {line}\n" for line in actions) + "}\n"

    def walk(self, until, attacks=()):
        """Pass, and declare what attacks says for a turn (or nothing), until the values fit."""
        actions = list(self.BEGIN)
        for _ in range(80):
            code, text = play(self.adapter, self.script(self.pack.names[PLAIN], actions), BOUNDARIES[0])
            assert not code, (text, actions)
            now = values(text)
            if until(now):
                return actions
            active, number = now["turn.active_player"], int(now["turn.number"])
            other = "B" if active == "A" else "A"
            if now["priority.available"] == "true":
                actions.append(f"{now['priority.holder']} pass priority;")
            elif now["turn.step"] == "declare_attackers":
                actions.append(f"{active} attack [{dict(attacks).get(number, ('',))[0]}] at {other} hold;")
            else:
                assert now["turn.step"] == "declare_blockers", now
                actions.append(f"{other} block [{dict(attacks)[number][1]}];")
        raise AssertionError("the walk does not end")

    def murder(self):
        return ["A pass priority;", "B cast $murder targeting $x;"]

    def shock(self):
        return ["A pass priority;", "B cast $shock targeting $x;"]

    def block(self):
        return self.walk(lambda now: now["turn.number"] == "3" and now["turn.phase"] == "postcombat_main", {3: ("$bears", "$x -> $bears")}.items())

    def fight(self):
        return self.walk(lambda now: now["turn.number"] == "4" and now["turn.phase"] == "postcombat_main", {4: ("$x", "$bears -> $x")}.items())

    def turns(self):
        """An attack without a block, and on to the next turn of A: untap step, upkeep, draw step."""
        return self.walk(lambda now: now["turn.number"] == "6" and now["turn.phase"] == "precombat_main", {4: ("$x", "")}.items())


def plain_lines(text, more=""):
    """The report without the lines that say which card $x is. Elsewhere than on the battlefield it is that card again."""
    here = "$x.zone = battlefield;" in text
    hide = re.compile(rf"\$x\.(definition|unlimited_copies|can_be_commander{more})\b" if here else r"\$x\.(?!zone|owner|controller|tapped|role)\w+")
    return [line for line in text.split("\n") if not hide.match(line)]


COST = re.compile(r"\{(\d+|[WUBRGC])\}")
KIND = {"W": "white", "U": "blue", "B": "black", "R": "red", "G": "green", "C": "colorless"}


def cost_of(row):
    """The mana for the mana cost of a creature card, or None when it is not a plain one."""
    face = (row.get("card_faces") or [row])[0]
    cost = face.get("mana_cost") or ""
    if "Creature" not in (face.get("type_line") or row["type_line"]).split(" // ")[0] or not cost or COST.sub("", cost):
        return None
    amounts = {"white": 1, "colorless": 1}
    for part in COST.findall(cost):
        kind = KIND.get(part, "colorless")
        amounts[kind] = amounts.get(kind, 0) + (int(part) if part.isdigit() else 1)
    return ", ".join(f"{kind}: {n}" for kind, n in amounts.items() if n)


class Up(Table):
    """A manifested card is turned up; the other game has it on the battlefield, and Soul Summons in the graveyard."""

    def __init__(self, adapter, pack):
        self.adapter, self.pack, self.later, self.noise = adapter, pack, [], {}
        self.later = self.walk(lambda now: now["turn.number"] == "6" and now["turn.phase"] == "precombat_main", {4: ("$x", "")}.items())
        for key in ("now", "later"):
            for boundary in BOUNDARIES:
                a, b = self.pair(pack.get(PLAIN), key, boundary)
                assert not a[0] and not b[0], (a, b)
                a, b = (set(x[1].split("\n")) for x in (a, b))
                self.noise[key, boundary] = {line.split(" = ")[0] for line in a ^ b}

    def fits(self, row):
        return cost_of(row) and not re.search(r"[Mm]orph|Disguise", text_of(row))

    def script(self, top, actions, real=False):
        row = self.pack.get(top)
        mana = cost_of(row)
        text = self.state(top).replace("mana A = { white: 1, colorless: 1 }", f"mana A = {{ {mana} }}")
        if not real:
            return text + "actions {\n  A cast $summons;\n  A activate $x ability printed 1;\n" + "".join(f"  {line}\n" for line in actions) + "}\n"
        text = text.replace(f' card oracle "{top}" as $x;', "").replace("owner = A; zone = hand; }", "owner = A; zone = graveyard; }").replace(f"mana A = {{ {mana} }}", "mana A = {}")
        at = text.index('  card oracle "' + self.pack.names["Shock"])
        text = text[:at] + f'  card oracle "{top}" as $x {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}\n' + text[at:]
        return text + "actions {\n" + ("".join(f"  {line}\n" for line in actions) or "  A pass priority;\n") + "}\n"

    def pair(self, row, key, boundary):
        actions = self.later if key == "later" else ["A pass priority;"]
        return [play(self.adapter, self.script(row["oracle_id"], actions, real), boundary) for real in (False, True)]

    def difference(self, row):
        """The first difference of a card, as (game, boundary, lines of the turned card, lines of the other)."""
        for key in ("now", "later"):
            for boundary in BOUNDARIES:
                a, b = self.pair(row, key, boundary)
                if a[0] and b[0]:
                    continue                            # both stop at the same question
                if a[0] or b[0]:
                    return key, boundary, *([x[1]] if x[0] else ["runs"] for x in (a, b))
                a, b = ({line for line in x[1].split("\n") if not line.startswith("$fixture_") and line.split(" = ")[0] not in self.noise[key, boundary]} for x in (a, b))
                if a != b:
                    return key, boundary, sorted(a - b)[:14], sorted(b - a)[:14]
        return None


class Back(Up):
    """The creature phases out with Oubliette and in again, tapped; the other game has it tapped on the battlefield from the start."""

    def fits(self, row):
        return "Creature" in row["type_line"].split(" // ")[0] and not row.get("card_faces")

    def script(self, top, actions, real=False):
        zone = "graveyard" if real else "hand"
        text = self.state(top).replace(f' card oracle "{top}" as $x;', "").replace("mana A = { white: 1, colorless: 1 }", "mana A = {}" if real else "mana A = { white: 1, black: 2, colorless: 2 }")
        at = text.index('  card oracle "' + self.pack.names["Shock"])
        text = (text[:at] + self.card("Oubliette", "$oubliette", "A", zone) + self.card("Disenchant", "$disenchant", "A", zone)
                + f'  card oracle "{top}" as $x {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn;{" tapped = true;" if real else ""} }}\n' + text[at:])
        first = "" if real else "  A cast $oubliette;\n  A choose for $oubliette choice 0 = $x;\n  A pass priority;\n  B pass priority;\n  A cast $disenchant targeting $oubliette;\n"
        return text + "actions {\n" + first + "".join(f"  {line}\n" for line in actions) + "}\n"


class Zones(Table):
    """A copy of the card in eight places where its abilities do nothing."""

    PLACES = [(player, zone) for player in "AB" for zone in ("hand", "graveyard", "exile", "library")]
    CARDS = [("Forest", "$land", "A", "hand"), ("Memnite", "$memnite", "A", "hand"), ("Raise the Alarm", "$alarm", "A", "hand"), ("Giant Growth", "$growth", "A", "hand"),
             ("Whitesun's Passage", "$passage", "A", "hand"), ("Divination", "$divination", "A", "hand"), ("Pacifism", "$pacifism", "A", "hand"), ("Incremental Growth", "$counters", "A", "hand"),
             ("Bonesplitter", "$axe", "A", "hand"), ("Seal of Fire", "$seal", "A", "battlefield"), ("Hill Giant", "$giant", "A", "battlefield"), ("Wind Drake", "$drake", "A", "battlefield"),
             ("Grizzly Bears", "$bears", "B", "battlefield"), ("Craw Wurm", "$wurm", "B", "battlefield"), ("Goblin Piker", "$piker", "B", "battlefield"), ("Storm Crow", "$crow", "A", "battlefield"), ("Shock", "$shock", "B", "hand"), ("Unsummon", "$unsummon", "B", "hand"), ("Mountain", "$mountain", "B", "hand")]
    FIRST = ["A play $land;", "A cast $memnite;", "A cast $alarm;", "A cast $growth targeting $giant;", "A cast $passage;", "A cast $divination;", "A cast $pacifism targeting $wurm;",
             "A cast $counters choosing { target_group 1 = [$giant]; target_group 2 = [$drake]; target_group 3 = [$memnite]; };", "A cast $axe;", "A activate $axe ability printed 2 targeting $drake;",
             "A activate $seal ability printed 1 targeting B;", "A pass priority;", "B cast $shock targeting $crow;", "A pass priority;", "B cast $unsummon targeting $memnite;", "A cast $memnite;"]

    def __init__(self, adapter, pack):
        self.adapter, self.pack = adapter, pack
        self.actions = self.FIRST + self.walk(lambda now: now["turn.number"] == "5" and now["turn.phase"] == "precombat_main", {2: ("$drake, $giant", "$bears -> $giant"), 3: ("$piker", ""), 4: ("$drake", "")}.items())
        self.want = {(n, boundary): self.lines([pack.names[PLAIN]] * n, boundary)[1] for n in (1, 4) for boundary in BOUNDARIES}

    def script(self, top, actions, places=None):
        """top is a list of cards; an Oracle ID alone, from the walk, is a list of one."""
        top = [top] if isinstance(top, str) else top
        if len(actions) < len(self.FIRST) or actions[:len(self.FIRST)] != self.FIRST:
            actions = self.FIRST + actions
        text = (HEAD + "state {\n  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }\n"
                "  mana A = { white: 6, blue: 3, green: 6, red: 3, colorless: 12 };\n  mana B = { red: 1, blue: 1 };\n")
        text += "".join(self.library(player).replace("{ ", "{ $" + player + "x ", 1) for player in "AB")
        for i, (player, zone) in enumerate(self.PLACES):
            cards = [card if places is None or i in places else self.pack.names[PLAIN] for card in top]
            if zone == "library":
                text = text.replace(f"${player}x", " ".join(f'card oracle "{card}" as $x{i}{k};' for k, card in enumerate(cards)))
            else:
                text += "".join(f'  card oracle "{card}" as $x{i}{k} {{ owner = {player}; zone = {zone}; }}\n' for k, card in enumerate(cards))
        return text + "".join(self.card(*card) for card in self.CARDS) + "}\n\nactions {\n" + "".join(f"  {line}\n" for line in actions) + "}\n"

    def lines(self, top, boundary, places=None):
        code, text = play(self.adapter, self.script(top, self.actions, places), boundary)
        return code, [text] if code else [line for line in text.split("\n") if not re.match(r"\$x\d+\.(?!zone|tapped|controller)", line) and not line.startswith("$fixture_")]

    def difference(self, row):
        for boundary in BOUNDARIES:
            code, lines = self.lines([row["oracle_id"]], boundary)
            if lines != self.want[1, boundary]:
                where = [self.PLACES[i] for i in range(8) if self.lines([row["oracle_id"]], boundary, {i})[1] != self.want[1, boundary]]
                return " ".join(f"{player}.{zone}" for player, zone in where) or "together", boundary, sorted(set(lines) - set(self.want[1, boundary]))[:14], sorted(set(self.want[1, boundary]) - set(lines))[:14]
        return None

    def differences(self, rows):
        """(card, difference) for a group of cards in one game; when that game differs, each card for itself."""
        if len(rows) == 4 and all(self.lines([row["oracle_id"] for row in rows], boundary)[1] == self.want[4, boundary] for boundary in BOUNDARIES):
            return []
        return [(row, said) for row in rows if (said := self.difference(row))]


class Beside(Table):
    """Each creature card on the battlefield beside Humility: a 1/1 without text."""

    BEGIN = ("A pass priority;",)                       # a script needs an action

    def script(self, top, actions, **more):
        text = self.state(top, **more).replace(f' card oracle "{top}" as $x;', "").replace("mana A = { white: 1, colorless: 1 }", "mana A = {}")
        at = text.index('  card oracle "' + self.pack.names["Shock"])
        text = (text[:at] + self.card("Humility", "$text", "B") + f'  card oracle "{top}" as $x {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}\n' + text[at:])
        return text + "actions {\n" + "".join(f"  {line}\n" for line in actions) + "}\n"


class Away(Beside):
    """Oubliette phases the creature out, and two turns with some events follow."""

    MORE = [("Oubliette", "$oubliette", "A", "hand"), ("Raise the Alarm", "$alarm", "A", "hand"), ("Giant Growth", "$growth", "A", "hand"), ("Divination", "$divination", "A", "hand"), ("Hill Giant", "$giant", "A", "battlefield")]
    BEGIN = ("A cast $oubliette;", "A choose for $oubliette choice 0 = $x;", "A pass priority;", "B pass priority;", "A cast $alarm;", "A cast $divination;", "A cast $growth targeting $giant;")

    def __init__(self, adapter, pack, only):
        self.adapter, self.pack = adapter, pack
        self.games = {"away": self.walk(lambda now: now["turn.number"] == "4" and now["turn.phase"] == "precombat_main", {2: ("$giant", "$bears -> $giant"), 3: ("", "")}.items())}

    def script(self, top, actions, **more):
        text = self.state(top).replace(f' card oracle "{top}" as $x;', "").replace("mana A = { white: 1, colorless: 1 }", "mana A = { white: 1, blue: 1, black: 2, green: 1, colorless: 4 }")
        at = text.index('  card oracle "' + self.pack.names["Shock"])
        text = text[:at] + "".join(self.card(*card) for card in self.MORE) + f'  card oracle "{top}" as $x {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}\n' + text[at:]
        return text + "actions {\n" + "".join(f"  {line}\n" for line in actions) + "}\n"


class Enters(Table):
    """The card enters beside an enchantment that takes its text away."""

    AROUND = [("Grizzly Bears", "$b1", "A", "battlefield"), ("Forest", "$f1", "A", "battlefield"), ("Memnite", "$b2", "B", "battlefield"), ("Hill Giant", "$g1", "A", "graveyard"), ("Shock", "$g2", "A", "graveyard"),
              ("Grizzly Bears", "$g3", "B", "graveyard"), ("Memnite", "$h1", "A", "hand"), ("Shock", "$h2", "B", "hand"), ("Hill Giant", "$e1", "B", "exile")]

    ORBS = ("Torpor Orb", "Hushbringer", "Doorkeeper Thrull", "Tocatli Honor Guard", "Elesh Norn, Mother of Machines")

    def __init__(self, adapter, pack, orb=False):
        self.adapter, self.pack, self.want, self.orb = adapter, pack, {}, None
        if orb:
            self.orb = next(name for name in self.ORBS if name in pack.names)
            self.want = {(False, boundary): self.lines(pack.get(PLAIN), boundary)[1] for boundary in BOUNDARIES}
            return
        for land, plain in ((False, PLAIN), (True, plain_nonbasic(pack))):
            for boundary in BOUNDARIES:
                if plain and ("Blood Moon" if land else "Humility") in pack.names:
                    code, self.want[land, boundary] = self.lines(pack.get(plain), boundary)
                    assert not code, self.want[land, boundary]

    def script(self, row, how=""):
        land = "Land" in row["type_line"].split()
        cards = "".join(self.card(*card) for card in self.AROUND).replace("zone = battlefield; controlled_since = before_current_turn; }", 'zone = battlefield; controlled_since = before_current_turn; counters = {"+1/+1": 1}; }', 1)
        cards += self.card(self.orb or ("Blood Moon" if land else "Humility"), "$text", "B")
        return (HEAD + "state {\n  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }\n"
                "  mana A = { white: 6, blue: 6, black: 6, red: 6, green: 6, colorless: 16 };\n  mana B = {};\n" + self.library("A") + self.library("B") + cards
                + f'  card oracle "{row["oracle_id"]}" as $x {{ owner = A; zone = hand; }}\n}}\n\nactions {{\n  A {"play" if land else "cast"} $x{how};\n  A pass priority;\n}}\n')

    def lines(self, row, boundary):
        for how in ("", " choosing { variable x = 2; }", " choosing { mode_group 1 = [mode 1]; }", " choosing { mode_group 1 = [mode 1]; variable x = 2; }"):
            code, text = play(self.adapter, self.script(row, how), boundary)
            if not code or not re.search("chosen-X|modal cast", text):
                break
        own = r"\$x\.(definition|name|colors|supertypes|card_types|subtypes|components|unlimited_copies|can_be_commander|face)\b" if not self.orb else r"\$x\.(?!zone|counter)\w+|\$\w+\.(power|toughness)\b"
        return code, [text] if code else [line for line in text.split("\n") if not re.match(own, line) and not line.startswith(("$fixture_", "A.mana"))]

    def difference(self, row):
        land = "Land" in row["type_line"].split()
        for boundary in BOUNDARIES:
            if (land, boundary) in self.want:
                want = self.want[land, boundary]
                code, lines = self.lines(row, boundary)
                if lines != want:
                    return self.orb or ("moon" if land else "humility"), boundary, sorted(set(lines) - set(want))[:14], [] if code else sorted(set(want) - set(lines))[:14]
        return None


def plain_nonbasic(pack):
    return next((r["name"] for r in pack.rows.values() if r["type_line"] == "Land" and re.fullmatch(r"\{T\}: Add [^\n]*", text_of(r))), None)


def enters(adapter, pack, args):
    table, ran, found, begun = Enters(adapter, pack, args.orb), 0, 0, time.time()
    with open(args.out, "w") as out:
        for row in pack.rows.values():
            kind = row["type_line"].split(" // ")[0].split()
            if args.only and args.only not in row["name"] or "Basic" in kind or not ("Land" in kind or "Creature" in kind) or row.get("card_faces"):
                continue
            if args.orb and ("Land" in kind or not re.search(r"When(ever)? [^.]*\benters", text_of(row))):
                continue
            ran += 1
            said = table.difference(row)
            if said:
                found += 1
                out.write(json.dumps({"card": row["name"], "type": row["type_line"], "game": said[0], "boundary": said[1], "stopped": not said[3], "real": said[2], "stand": said[3], "text": text_of(row)[:600],
                                      "script": table.script(row)}, ensure_ascii=False) + "\n")
                out.flush()
    print(f"done: {ran} cards that enter, {found} differences, {round(time.time() - begun)} s", flush=True)


def zones(adapter, pack, args):
    table, ran, found, begun = Zones(adapter, pack), 0, 0, time.time()
    print("the plain game:", [line for line in table.want[1, BOUNDARIES[0]] if re.match(r"([AB]\.(life|cards_drawn|graveyard.objects)|battlefield.objects)", line)], flush=True)
    with open(args.out, "w") as out:
        rows = [row for row in pack.rows.values() if not args.only or args.only in row["name"]]
        rows.sort(key=lambda row: bool(re.search(r"graveyard|hand\b|exile|library", text_of(row))))        # those differ often: they stand together
        for at in range(0, len(rows), 4):
            ran += len(rows[at:at + 4])
            for row, said in table.differences(rows[at:at + 4]):
                found += 1
                out.write(json.dumps({"card": row["name"], "type": row["type_line"], "game": said[0], "boundary": said[1], "stopped": False, "real": said[2], "stand": said[3], "text": text_of(row)[:600],
                                      "script": table.script([row["oracle_id"]], table.actions)}, ensure_ascii=False) + "\n")
                out.flush()
    print(f"done: {ran} cards in eight places, {found} differences, {round(time.time() - begun)} s", flush=True)


def turn_up(adapter, pack, args):
    table, ran, found, begun = (Back if args.back else Up)(adapter, pack), 0, 0, time.time()
    print("not compared:", sorted(name for name in table.noise["now", BOUNDARIES[0]] if not name.startswith("$fixture_")), flush=True)
    with open(args.out, "w") as out:
        for row in pack.rows.values():
            if args.only and args.only not in row["name"] or not table.fits(row):
                continue
            ran += 1
            said = table.difference(row)
            if said:
                found += 1
                out.write(json.dumps({"card": row["name"], "type": row["type_line"], "game": said[0], "boundary": said[1], "stopped": False, "real": said[2], "stand": said[3], "text": text_of(row)[:400],
                                      "script": table.script(row["oracle_id"], table.later if said[0] == "later" else ["A pass priority;"])}, ensure_ascii=False) + "\n")
                out.flush()
    print(f"done: {ran} creature cards {"phased in" if args.back else "turned up"}, {found} differences, {round(time.time() - begun)} s", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--adapter", type=Path, required=True)
    parser.add_argument("--pack", type=Path, required=True)
    parser.add_argument("--cards", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--only", help="part of the name of the cards")
    parser.add_argument("--games", help="murder,shock,block,fight,turns")
    parser.add_argument("--up", action="store_true")
    parser.add_argument("--zones", action="store_true")
    parser.add_argument("--enters", action="store_true")
    parser.add_argument("--beside", action="store_true")
    parser.add_argument("--away", action="store_true")
    parser.add_argument("--orb", action="store_true")
    parser.add_argument("--back", action="store_true")
    parser.add_argument("--view", action="store_true")
    args = parser.parse_args()
    if args.view:
        BOUNDARIES.append(engine.BOUNDARIES[1])
    pack, begun, ran, found = changed.Pack([args.cards]), time.time(), 0, 0
    adapter = engine.Adapter(args.adapter, args.pack, paired=True)
    if args.up or args.back or args.zones or args.enters or args.orb:
        (turn_up if args.up or args.back else zones if args.zones else enters)(adapter, pack, args)
        return adapter.close()
    table = (Beside if args.beside else Away if args.away else Table)(adapter, pack, args.games and args.games.split(","))
    more = "|name|colors|supertypes|card_types|subtypes|components|face" if args.beside else r"|(?!phased_out|zone|controller|tapped)\w+" if args.away else ""
    want = {}
    for name, actions in table.games.items():
        for boundary in BOUNDARIES:
            code, text = play(adapter, table.script(pack.names[PLAIN], actions), boundary)
            assert not code, (name, text)
            want[name, boundary] = plain_lines(text, more)
    with open(args.out, "w") as out:
        for row in pack.rows.values():
            if args.only and args.only not in row["name"] or row["layout"] in ("token", "emblem") if "layout" in row else False:
                continue
            if (args.beside or args.away) and ("Creature" not in row["type_line"].split(" // ")[0] or row.get("card_faces")):
                continue
            for name, actions in table.games.items():
                for boundary in BOUNDARIES:
                    script = table.script(row["oracle_id"], actions)
                    code, text = play(adapter, script, boundary)
                    ran += 1
                    lines = [text] if code else plain_lines(text, more)
                    if lines == want[name, boundary]:
                        continue
                    found += 1
                    real, plain = (sorted(set(x) - set(y))[:14] for x, y in ((lines, want[name, boundary]), (want[name, boundary], lines)))
                    out.write(json.dumps({"card": row["name"], "type": row["type_line"], "game": name, "boundary": boundary, "stopped": bool(code), "real": real, "stand": [] if code else plain,
                                          "text": text_of(row)[:400], "script": script}, ensure_ascii=False) + "\n")
                    out.flush()
                    break
    adapter.close()
    print(f"done: {len(pack.rows)} cards, {ran} games, {found} differences, {round(time.time() - begun)} s", flush=True)


if __name__ == "__main__":
    main()
