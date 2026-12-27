#!/usr/bin/env python3
"""Landed cases in a changed form: the change must not matter, so a case that gives another result shows a fault.

    changed.py --adapter FILE --pack PACK --cards CARDS.jsonl --form FORM --out OUT.jsonl [--part K/N] [--name REGEX]
    changed.py --kit KIT --form FORM --out OUT.jsonl ...

PACK, CARDS.jsonl and the adapter are the same as for sweep.py: a pack of the adapter (fixtures/cardpacks/supported-playtest),
its card list (fixtures/cards/supported-playtest.jsonl) and `vizier-compliance-adapter` of the release profile. The cases come from
compliance/cases/sets, or from --cases FOLDER. A case whose cards are not all in the pack is left out.

The forms:

    swap        A and B change places.
    owner       Each nonland permanent belongs to the other player. Who controls it stays as it is.
    third       A third player sits at the table and only passes. Their turn comes after all turns of the case.
    reverse     The permanents stand in the state in the opposite order. Only timestamps may see that (613.7), and the legend rule.
    checkpoint  The game is written out and read again after each action.
    phased      The creature under test phases out and in again before the first action (Oubliette, Disenchant).
    borrowed    The permanent under test starts under B, and A takes it (Act of Treason, Confiscate).
    mirror      Mirage Mirror has become a copy of the permanent under test, and the original is gone.
    token       A token copy (Mythos of Illuna) stands in the place of the permanent under test, and the original is gone.
    tokentwice  The same with a copy of the token copy.
    made        A token copy (Rite of Replication, Mythos of Illuna) enters where the case casts its permanent. The original stands under B.
    twin        Twincast copies the spell under test, and the original is countered.
    top         The spell under test is cast from the top of the library (Future Sight).
    kess        The instant or sorcery under test is cast from the graveyard (Kess, Dissident Mage).
    karador     The creature under test is cast from the graveyard (Karador, Ghost Chieftain).
    free        The spell under test is cast without its mana cost (Omniscience).
    flash       The spell under test is cast in the end step of B (Vedalken Orrery).
    worship     The first card that A would draw is replaced (Words of Worship: A gains 5 life). Such a case has other results, so
    wilding     these four look only at whether the script still runs to its end. The others replace the draw by a token,
    war         by 2 damage to B,
    waste       and by a discard of B, who is asked in the middle of the resolution.
    idle        Words of Worship lies on the battlefield under B, and nobody uses it. Nothing may change.
    leaves      A third player, who owns nothing, concedes while the first question of the case is open. The facts stay.
    leftfirst   The control of `leaves`: the third player concedes before the first action. What fails here too is no fault of `leaves`.
    quits       The player who is asked the first question of the case concedes, and the other two (a third one is added) go on. These
    others      two look only at whether the game goes on. `others` takes the cases that have three players: the first one who is not
    others2     asked concedes, and in `others2` the second one.

The card under test is the one that gives the case its name. A form leaves out each case that it does not fit, by the zones, by the
facts and by words of the card's text; so a form that fits changes nothing that the text can see. This choice is made with regular
expressions and is not complete. **Read each difference before you call it a fault**: many come from a card that does see the
change (a count of spells, a graveyard, a player who is asked one more question). Sort them by their messages first.

Each line of OUT.jsonl that has "case" is a difference: the failures of both boundaries and the script that shows it. A case that
fails unchanged is no difference, and neither is one where the added actions are refused. Some forms try more than one script; then
each of them must fail. The other lines ("at") say how far the run is: a second start with the same arguments goes on there. One
process needs about a tenth of a second for a case. `--part 1/4` takes each fourth case; each part needs its own OUT.jsonl.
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

CARD = re.compile(r'card (?:oracle )?"([^"]*)"')
STRING = re.compile(r'"[^"]*"')
MAIN = "active = A; phase = precombat_main; step = none"
PASSES = {2: "\n  A pass priority;\n  B pass priority;", 3: "\n  A pass priority;\n  B pass priority;\n  C pass priority;"}
OTHER = {"A": "B", "B": "A"}
# What a card's text says when it counts or sees the spells that a form adds, and when it stops them.
SPELLS = re.compile(r"(first|second|third|another|each|other|a|an) (instant |sorcery |noncreature |colorless |nonartifact |historic |blue )*(and/or |or )?"
                    r"(instant |sorcery )*spells? |in (your|all|a) graveyards?|spells you.ve cast|cost \{|[Ss]torm\b|[Pp]rowess|[Mm]agecraft")
SHY = re.compile(r"[Ww]ard|[Hh]exproof|[Ss]hroud|[Pp]rotection from|becomes the target|can't be the target")
WHOLE = re.compile(r"(?m)^\s*(?:A\.)?battlefield(?:\.objects|\.count)?\s*=|battlefield (?:contains )?exactly|permanents?\.count|creatures?\.count")


def slug(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower().split(" // ")[0]).strip("-")


def text_of(row):
    return "\n".join(filter(None, [row.get("oracle_text"), *(face.get("oracle_text") for face in row.get("card_faces") or [])]))


class Unfit(Exception):
    """The form does not fit this case."""


def need(condition):
    if not condition:
        raise Unfit


class Pack:
    def __init__(self, paths):
        self.rows, self.names, self.missing = {}, {}, set()
        for path in paths:
            for row in map(json.loads, open(path)):
                self.rows.setdefault(row["oracle_id"], row)
                self.names.setdefault(row["name"], row["oracle_id"])

    def get(self, key):
        """The card with this name or this Oracle ID."""
        return self.rows.get(key) or self.rows.get(self.names.get(key))


class Case:
    """The text of a case in three parts, which the forms change."""

    def __init__(self, pack, stem, text, check):
        self.pack, self.stem, self.check = pack, stem, check
        cut = re.search(r"(?m)^actions \{", text).start()
        self.state, self.actions = text[:cut], text[cut + len("actions {"):]
        self.added = ""                                 # the actions of the form, before those of the case

    @property
    def text(self):
        return self.state + "actions {" + self.added + self.actions

    @property
    def start(self):
        """The form alone. When the engine refuses this, the form does not fit."""
        return self.state + "actions {" + self.added + "\n}\n"

    def copy(self):
        other = Case.__new__(Case)
        other.__dict__.update(self.__dict__)
        return other

    def everywhere(self, change):
        self.state, self.actions, self.check = change(self.state), change(self.actions), change(self.check)

    def cards(self):
        return [self.pack.get(key) for key in CARD.findall(self.state)]

    def add(self, line):
        end = self.state.rindex("}")
        self.state = self.state[:end].rstrip("\n") + f"\n  {line}\n" + self.state[end:]

    def add_card(self, name, variable, player, zone):
        need(re.search(r"(?m)^compliance = ([5-9]|\d\d)", self.state))   # an older case cannot name a card by its Oracle ID
        if name not in self.pack.names:
            self.pack.missing.add(name)
            raise Unfit
        there = f" controller = {player}; zone = battlefield; controlled_since = before_current_turn;" if zone == "battlefield" else f" zone = {zone};"
        self.add(f'card oracle "{self.pack.names[name]}" as {variable} {{ owner = {player};{there} }}')

    def add_mana(self, player, **more):
        pool = re.search(rf"mana {player} = \{{([^}}]*)\}};", self.state)
        amounts = {kind: int(n) for kind, n in re.findall(r"(\w+): (\d+)", pool[1])} if pool else {}
        for kind, n in more.items():
            amounts[kind] = amounts.get(kind, 0) + n
        line = f"mana {player} = {{ {', '.join(f'{k}: {n}' for k, n in amounts.items())} }};"
        if pool:
            self.state = self.state[:pool.start()] + line + self.state[pool.end():]
        else:
            self.state = re.sub(r"(turn \{[^}]*\})", lambda m: m[1] + "\n  " + line, self.state, count=1)

    @property
    def passes(self):
        """All players pass, A first."""
        return PASSES[3 if re.search(r"upcoming = \[[^\]]*C", self.state) else 2]

    def act(self, action, **mana):
        """The form lets A do this first, pays with new mana (an automatic payment could take the mana of the case), and all pass."""
        need(not any(SEES_CASTS.search(text_of(row)) for row in self.cards()))
        self.add_mana("A", **mana)
        payment = "".join(f"\n  A payment spend {kind};" * n for kind, n in mana.items())
        self.added += f"\n  A {action} hold;{payment}\n  A payment commit;{self.passes}"

    def in_main_phase(self):
        need(MAIN in self.state and "priority {" not in self.state and "variant" not in self.state)

    def in_one_turn(self):
        """For a form that ends with the turn."""
        need(not re.search(r"\bB (attack|play)\b", self.actions) and len(re.findall(r"\bA attack\b", self.actions)) < 2)
        need(not re.search(r"\bB pass priority;\s*B pass priority;", self.actions))      # B begins a round only in the turn of B

    def under_test(self, zone):
        """(match, card, variable) of the one card of A in this zone that gives the case its name."""
        place = r"\s*owner = A;\s*controller = A;\s*zone = battlefield;" if zone == "battlefield" else rf"\s*owner = A;\s*zone = {zone};"
        found = []
        for match in re.finditer(r'card (?:oracle )?"([^"]*)" as (\$\w+) \{' + place + r"([^}]*(?:\{[^}]*\})?[^}]*)\}", self.state):
            row = self.pack.get(match[1])
            if row and (self.stem == slug(row["name"]) or self.stem.startswith(slug(row["name"]) + "-")):
                found.append((match, row))
        need(len(found) == 1)
        match, row = found[0]
        need(zone != "hand" or not match[3].strip())
        return match, row, match[2]

    def replace(self, match, text):
        """Put another text in the place of a part of the state."""
        self.state = self.state[:match.start()] + text + self.state[match.end():]


def named(variable):
    return re.compile(re.escape(variable) + r"(?!\w)")


def outside_strings(change):
    def run(text):
        parts, at = [], 0
        for match in STRING.finditer(text):
            parts += [change(text[at:match.start()]), match[0]]
            at = match.end()
        return "".join(parts) + change(text[at:])
    return run


# --- the forms: each takes a case and gives the scripts of which one must have the old result --------------------------------

def swap(case):
    need(case.passes == PASSES[2])                      # the order of three players would change too
    case.everywhere(outside_strings(lambda text: re.sub(r"(?<![\w$])([AB])(?!\w)", lambda m: OTHER[m[1]], text)))
    return [case]


def owner(case):
    bad = re.compile(r"concede|\bC\b|[AB]\.\w+\.objects|owner_|commander|\.counts?\b")
    need(not bad.search(case.text) and not bad.search(case.check))
    changed = {}

    def other_owner(match):
        if "Land" in (case.pack.get(match[2]) or {}).get("type_line", "Land"):
            return match[0]
        changed[match[3]] = match[4]
        return f"{match[1]} as {match[3]} {{ owner = {OTHER[match[4]]}; controller = {match[4]}; zone = battlefield;"

    case.state = re.sub(r'(card (?:oracle )?"([^"]*)") as (\$\w+) \{\s*owner = ([AB]);\s*controller = \4;\s*zone = battlefield;', other_owner, case.state)
    need(changed)
    case.check = re.sub(r"(\$\w+)\.zone = ([AB])\.(\w+)", lambda m: f"{m[1]}.zone = {OTHER[m[2]]}.{m[3]}" if changed.get(m[1]) == m[2] else m[0], case.check)
    case.check = re.sub(r"(\$\w+)\.owner = ([AB])", lambda m: f"{m[1]}.owner = {OTHER[m[2]]}" if m[1] in changed else m[0], case.check)
    return [case]


def third(case):
    seen = re.compile(r"\b(each|all|any|other|every)\s+(other\s+)?(player|opponent)|opponents|players|\bdraft|monarch|initiative|day|night|teammate|a player"
                      r"|any number|assist|\bplayer who|next turn|upkeep|draw step|untap step|your end step", re.I)
    need("opening_hand" not in case.state and not re.search(r"\bplayer |\bC\b", STRING.sub("", case.state[case.state.index("state {"):])))
    need(not re.search(r"turn\.|active_player|result", case.check) and not any(seen.search(text_of(row)) for row in case.cards()))
    order = re.search(r"upcoming = \[([AB]), ([AB])\];", case.state)
    need(order and order[1] != order[2])
    case.replace(order, f"upcoming = [{'B, A, B, A, B, C, A' if order[1] == 'B' else 'A, B, A, B, C, A, B'}];")
    case.state = re.sub(r"(turn \{[^}]*\})", lambda m: m[1] + "".join(f"\n  player {p} {{ life = 20; }}" for p in "ABC"), case.state, count=1)
    if re.search(r"(?m)^\s*mana B =", case.state):
        case.state = re.sub(r"(?m)^(\s*mana B =[^\n]*)$", r"\1\n  mana C = {};", case.state, count=1)
    case.actions = re.sub(r"\bB pass priority;", "B pass priority; C pass priority;", case.actions)
    scripts = [case]
    # A battle asks who protects it. When it has a trigger with targets, these are asked for before or after the next passes.
    battles = [variable for key, variable in re.findall(r'card (?:oracle )?"([^"]*)" as (\$\w+)', case.state) if "Battle" in str(case.pack.get(key))]
    if battles:
        asked = case.copy()
        for variable in battles:
            asked.actions = re.sub(r"(A cast " + re.escape(variable) + r"\b[^;{]*(?:\{[^}]*\})?;)", r"\1 A choose for " + variable + " choice 0 = B;", asked.actions)
        later = asked.copy()
        later.actions = re.sub(r"(A choose for \$\w+ choice 0 = B;)(?! A pass)", r"\1" + PASSES[3], asked.actions, count=1)
        scripts += [asked, later]
    return scripts


def idle(case):
    need(not WHOLE.search(case.check) and not re.search(r"B\.(battlefield|\w*permanents)", case.check))
    case.add_card("Words of Worship", "$xidle", "B", "battlefield")
    return [case]


QUESTION = re.compile(r"\b([ABC]) choose for ")


def reverse(case):
    blocks = [m for m in re.finditer(r'card (?:oracle )?"[^"]*" as \$\w+ \{[^{}]*(?:\{[^{}]*\}[^{}]*)*\}', case.state) if "zone = battlefield" in m[0]]
    need(len(blocks) > 1 and "attached" not in case.state and len({m[0] for m in blocks}) > 1)
    text, at = [], 0
    for place, block in zip(blocks, reversed(blocks)):
        text += [case.state[at:place.start()], block[0]]
        at = place.end()
    case.state = "".join(text) + case.state[at:]
    return [case]


def seated(case):
    """The case with a third player, who owns nothing and whose turn never comes; no matter what the cards say of players."""
    need("opening_hand" not in case.state and "variant" not in case.state and "priority {" not in case.state)
    need(not re.search(r"\bC\b", STRING.sub("", case.state[case.state.index("state {"):] + case.actions)))
    order = re.search(r"upcoming = \[([AB, ]*)\];", case.state)
    need(order and {"A", "B"} == set(re.findall("[AB]", order[1])))
    case.replace(order, f"upcoming = [{order[1]}, {'B, A, B, C, A' if order[1].strip().endswith('A') else 'A, B, C, A, B'}];")
    lines = "".join(f"\n  player {p} {{ life = 20; }}" for p in "ABC" if not re.search(rf"\bplayer {p} \{{", case.state))
    case.state = re.sub(r"(turn \{[^}]*\})", lambda m: m[1] + lines, case.state, count=1)
    if re.search(r"(?m)^\s*mana [AB] =", case.state):
        case.state = re.sub(r"(turn \{[^}]*\})", r"\1\n  mana C = {};", case.state, count=1)
    return case


def question(case):
    """(the actions before the first question, the asked player, the actions from the answer on)"""
    asked = QUESTION.search(STRING.sub(lambda m: " " * len(m[0]), case.actions))
    need(asked and "concede" not in case.actions)
    return case.actions[:asked.start()], asked[1], case.actions[asked.start():]


def leaves(case):
    before, _, after = question(seated(case))
    case.actions = re.sub(r"\bB pass priority;", "B pass priority; C pass priority;", before) + "C concede;\n  " + after
    return [case]


def leftfirst(case):
    question(seated(case))
    case.actions = "\n  C concede;" + case.actions
    return [case]


def goes_on(case, before, leaver, answer=""):
    """After the concession the two others pass, in one of the two orders."""
    case.check = f"legal;\n{leaver}.participation = conceded;\n"
    first, second = (p for p in "ABC" if p != leaver)
    scripts = []
    for one, two in ((first, second), (second, first)):
        other = case.copy()
        other.actions = f"{before}{leaver} concede;\n  {answer}\n  {one} pass priority;\n  {two} pass priority;\n}}\n"
        scripts.append(other)
    return scripts


def quits(case):
    three = re.search(r"\bC\b", STRING.sub("", case.state[case.state.index("state {"):]))
    before, asked, _ = question(case if three else seated(case))
    return goes_on(case, before if three else re.sub(r"\bB pass priority;", "B pass priority; C pass priority;", before), asked)


def others(case, which=0):
    need(re.search(r"upcoming = \[[^\]]*C", case.state))
    before, asked, after = question(case)
    leaver = [p for p in "ABC" if p != asked][which]
    answer = after[:after.index(";") + 1]
    need(not re.search(rf"(?<![\w$]){leaver}(?!\w)", answer))
    return goes_on(case, before, leaver, answer)


def others2(case):
    return others(case, 1)


def checkpoint(case):
    parts, depth, at = [], 0, 0
    for match in re.finditer(r'"[^"]*"|//[^\n]*|[{};]', case.actions):
        depth += {"{": 1, "}": -1}.get(match[0], 0)
        if match[0] == ";" and depth == 0:
            parts.append(case.actions[at:match.end()])
            at = match.end()
    need(parts)
    case.actions = "\n  checkpoint;".join(parts) + "\n  checkpoint;" + case.actions[at:]
    return [case]


def phased(case):
    case.in_main_phase()
    match, row, it = case.under_test("battlefield")
    text = text_of(row)
    need("Creature" in row["type_line"].split(" // ")[0] and "tapped = true" not in match[3])
    need(not SHY.search(text) and not any(SPELLS.search(text_of(r)) or re.search(r"[Cc]onstellation|phase|[Uu]ntaps|untapped|becomes tapped|enchantment", text_of(r)) for r in case.cards()))
    need(not WHOLE.search(case.check) and "graveyard." not in case.check)
    for name, variable in (("Oubliette", "$xout"), ("Disenchant", "$xin"), ("Burst of Energy", "$xfresh")):
        case.add_card(name, variable, "A", "hand")
    case.act("cast $xout", black=2, colorless=1)
    case.added += f"\n  A choose for $xout choice 0 = {it};{case.passes}"
    case.act("cast $xin targeting $xout", white=1, colorless=1)
    case.act(f"cast $xfresh targeting {it}", white=1)   # it phases in tapped
    return [case]


def borrowed(case):
    case.in_main_phase()
    match, row, it = case.under_test("battlefield")
    text, types = text_of(row), row["type_line"]
    need(text and not SPELLS.search(text) and not SHY.search(text) and "gain control" not in text)
    need(not re.search(r"tapped = true|attached|controlled_since = current", match[3]) and not re.search("Land|Room|Battle", types) and not WHOLE.search(case.check))
    case.replace(match, match[0].replace("controller = A", "controller = B", 1))
    creature = "Creature" in types
    if creature:
        case.in_one_turn()
    else:
        case.add_card("Mass Hysteria", "$xhaste", "B", "battlefield")                      # it may become a creature
    case.add_card("Act of Treason" if creature else "Confiscate", "$xtake", "A", "hand")
    case.act(f"cast $xtake targeting {it}", **({"red": 1, "colorless": 2} if creature else {"blue": 2, "colorless": 4}))
    return [case]


# What a permanent must not say or be when something else becomes a copy of it and the original is exiled.
# A card that counts or watches spells, abilities or graveyards sees what a form does before the first action.
SEES_CASTS = re.compile(r"\bcasts\b|\byou cast\b|(was|were|been) cast|\bexpend\b|spells? you(.ve)? |spells cast this turn|becomes the target|activates? an ability|(in|from) (your|a|all|each|their|that player's) graveyards?|threshold|delirium|flashback|prowess|magecraft|storm\b|day becomes|permanents?[^.]* le(ft|aves?) the battlefield|le(ft|aves?) (your|a) graveyard|put into (your|a|their) graveyard[^.]* this turn", re.I)
NO_COPY = re.compile(r"leaves the battlefield|put into exile|[Ww]henever [^.]*cast|Partner|Choose a Background|Mutate|\bchosen\b|enters as a copy|[Ee]nters (with|tapped)|When [^.]* enters")


def stands_in(case):
    """The permanent under test, for a form that puts a copy into its place. The original goes to B as $xfirst."""
    case.in_main_phase()
    match, row, it = case.under_test("battlefield")
    text, types = text_of(row), row["type_line"]
    need(text and " // " not in row["name"] and not NO_COPY.search(text) and not SPELLS.search(text) and not SHY.search(text))
    need(not re.search("Planeswalker|Battle|Saga|Aura|Class|Case|Room", types))
    need(not re.sub(r"controlled_since = \w+;|tapped = false;", "", match[3]).strip() and not re.search(r"= " + re.escape(it) + r"\b", case.state))
    need(not WHOLE.search(case.check))
    return match, row, it


def mirror(case):
    match, row, it = stands_in(case)
    case.in_one_turn()
    case.replace(match, "")
    case.add_card("Mirage Mirror", it, "A", "battlefield")
    case.add_card(row["name"], "$xfirst", "B", "battlefield")
    case.add_card("Scour from Existence", "$xgone", "A", "hand")
    case.act(f"activate {it} ability printed 1 targeting $xfirst", colorless=2)
    case.act("cast $xgone targeting $xfirst", colorless=7)
    return [case]


def token(case):
    match, row, it = stands_in(case)
    need(not re.search(named(it).pattern + r"\.(zone = (?!battlefield)|controlled_since|name)", case.check) and "enters" not in text_of(row))
    case.replace(match, match[0].replace(it, "$xfirst", 1).replace("owner = A", "owner = B", 1).replace("controller = A", "controller = B", 1))
    count = lambda text: re.sub(r"\$created_token_(\d+)", lambda m: f"$created_token_{int(m[1]) + 1}", text)
    case.actions, case.check = (named(it).sub("$created_token_1", count(text)) for text in (case.actions, case.check))
    case.add_card("Mythos of Illuna", "$xmyth", "A", "hand")
    case.add_card("Scour from Existence", "$xgone", "A", "hand")
    need(not re.search(r"[Ss]acrifice (this|" + re.escape(row["name"].split(",")[0]) + r")|\bhaste\b|tokens? you control|enchantments? you control|noncreature|nontoken", text_of(row)))     # the script loses the name of a token that is gone
    case.add_card("Mass Hysteria", "$xhaste", "B", "battlefield")
    case.act("cast $xmyth targeting $xfirst", blue=2, colorless=2)
    case.act("cast $xgone targeting $xfirst", colorless=7)
    return [case]


def tokentwice(case):
    need("$created_token_" not in case.actions + case.check)                        # tokens are named by their place in the store, and an exiled token leaves its place
    [case] = token(case)
    need(not any("Legendary" in (row["type_line"] if row else "") for row in [case.pack.get(m[1]) for m in re.finditer(r'card (?:oracle )?"([^"]*)" as \$xfirst\b', case.state)]))
    case.add_card("Mythos of Illuna", "$xmyth2", "A", "hand")
    case.add_card("Scour from Existence", "$xgone2", "A", "hand")
    case.act("cast $xmyth2 targeting $created_token_1", blue=2, colorless=2)
    case.act("cast $xgone2 targeting $created_token_1", colorless=7)
    return [case]


def made(case, control=False):
    """With control the permanent is cast as in the case, beside the same other cards: what fails there too does not come from the token."""
    case.in_main_phase()
    match, row, it = case.under_test("hand")
    text, types = text_of(row), row["type_line"]
    need(re.search("Creature|Artifact|Enchantment|Planeswalker", types) and not re.search("Aura|Saga|Battle|Room|Class|Case|Land", types) and " // " not in row["name"])
    need(re.search(r"[Ee]nters|As .* enters", text))
    need(not re.search(r"\bcast\b|\bspent\b|[Kk]ick|\bX\b|from your hand|[Cc]onverge|[Ss]unburst|[Dd]evour|[Uu]nleash|[Ee]cho\b|nontoken|\btokens? you control|[Oo]ffspring|[Ss]quad|[Gg]ift|[Bb]argain|[Cc]ycling"
                       r"|leaves the battlefield|\bdies\b|owner's hand|[Ss]acrifice (this|it)\b", text))
    cast = re.match(r"\s*A cast " + named(it).pattern + r"( hold)?;", case.actions)
    need(cast and not case.actions[cast.end():].lstrip().startswith("A payment") and str(case.pack.names.get("Doubling Season")) not in case.state and "illegal;" not in case.check and "A.mana" not in case.check and "graveyard." not in case.check and not WHOLE.search(case.check))
    need(not re.search(named(it).pattern + r"\.(zone = (?!battlefield)|name|controlled_since|owner)", case.check) and not re.search(r"\$\w+\.tapped", case.check))
    need(not SHY.search(text))
    creature, pool = "Creature" in types, re.search(r"mana A = \{([^}]*)\}", case.state)
    need(creature or not (pool and "red" in pool[1] and "green" in pool[1]))        # with both, the token of the Mythos fights
    for name, variable, player, zone in ((row["name"], "$xfirst", "B", "battlefield"), ("Rite of Replication" if creature else "Mythos of Illuna", "$xmyth", "A", "hand")):
        case.add_card(name, variable, player, zone)
    if creature and row.get("toughness") in ("0", "*", "1+*"):                      # it must live until it is copied
        case.state = re.sub(r"(as \$xfirst \{[^}]*?)( \})", r'\1 counters = {"+1/+1": 3};\2', case.state, count=1)
    case.add_mana("A", white=3, blue=5, black=3, colorless=7)
    if control:
        return [case]
    count = lambda text: re.sub(r"\$created_token_(\d+)", lambda m: f"$created_token_{int(m[1]) + 1}", text)
    case.actions = "\n  A cast $xmyth targeting $xfirst" + (cast[1] or "") + ";" + named(it).sub("$created_token_1", count(case.actions[cast.end():]))
    case.check = named(it).sub("$created_token_1", count(case.check))
    # "As this enters, choose ..." is asked while the spell that makes the token resolves.
    scripts, parts = [case], case.actions.split("choose for $created_token_1")
    for i in range(1, min(len(parts), 5)):
        other = case.copy()
        other.actions = "".join(part + "choose for $xmyth" for part in parts[:i]) + "choose for $created_token_1".join(parts[i:])
        scripts.append(other)
    return scripts


def twin(case):
    case.in_main_phase()
    match, row, it = case.under_test("hand")
    text = text_of(row)
    need("$created_copy" not in case.text + case.check and re.search("Instant|Sorcery", row["type_line"]) and " // " not in row["name"])
    need(not re.search(r"can't be countered|[Ff]lashback|[Rr]ebound|[Bb]uyback|mana (was |from .* )?spent|[Cc]onverge|[Ss]torm|[Cc]ascade|[Rr]etrace|[Jj]ump-start|\bcast\b|graveyard"
                       r"|[Cc]ipher|spell|Epic|Paradigm|[Ss]huffle|domain|number of lands|owner's hand|Exile " + re.escape(row["name"]), text))
    need(not WHOLE.search(case.check) and not named(it).search(case.check) and not re.search(r"battlefield\.objects|hand\.(objects|count)|A\.mana", case.check))
    casts = list(re.finditer(r"\n\s*A cast " + named(it).pattern + r"[^;{]*(?:choosing \{[^}]*\})?;", case.actions))
    need(len(casts) == 1 and " hold" not in casts[0][0])
    cast = casts[0]
    before, after = case.actions[:cast.start()], named(it).sub("$created_copy_1", case.actions[cast.end():])
    need(" attack " not in before and " pass priority" not in before)
    targets = "targeting" in cast[0] or re.search(r"target_group \d+ = \[[^\]]", cast[0])
    case.add_card("Twincast", "$xtwin", "A", "hand")
    case.add_card("Counterspell", "$xno", "B", "hand")
    case.add_mana("A", blue=2)
    case.add_mana("B", blue=2)
    case.actions = (before + cast[0].replace(it, it + " hold", 1) + f"\n  A cast $xtwin hold targeting {it};{PASSES[2]}"
                    + ("\n  A cancel decision;" if targets else "") + f"\n  A pass priority;\n  B cast $xno targeting {it};" + after)
    # From some choice on, the questions belong to a delayed or reflexive trigger of the copy.
    scripts, parts = [case], case.actions.split("choose for $created_copy_1")
    for i in range(1, len(parts)):
        other = case.copy()
        other.actions = "choose for $created_copy_1".join(parts[:i]) + "".join("choose for $created_ability_1" + part for part in parts[i:])
        scripts.append(other)
    return scripts


def first_cast(case, it):
    need(re.match(r"\s*A (cast|play) " + named(it).pattern, case.actions))


def without_mode(case, row, it):
    """From another zone, a cast for the mana cost is the only one, so nobody is asked which cost it is."""
    cast = re.search(r"A cast " + named(it).pattern + r"[^;{]*\{[^}]*\}[^;]*;", case.actions)
    if not cast or "mode_group 1 = [mode 1];" not in cast[0] or not re.search(r"(?m)^(Dash|Evoke|Emerge|Mutate|Bestow|Offspring|Casualty|Blitz)\b", text_of(row)):
        return [case]
    plain = case.copy()
    plain.actions = case.actions.replace(cast[0], re.sub(r" choosing \{\s*\}", "", cast[0].replace("mode_group 1 = [mode 1];", "", 1)), 1)
    return [case, plain]


def top(case):
    case.in_main_phase()
    match, row, it = case.under_test("hand")
    first_cast(case, it)
    need(not WHOLE.search(case.check) and "A.library." not in case.check and "hand.count" not in case.check)
    need(not re.search(r"enchantments? you control|from your hand|top card of your library|[Dd]iscard this card|[Mm]iracle", text_of(row)))
    case.replace(match, "")
    line, library = f'card oracle "{row["oracle_id"]}" as {it};', re.search(r"zone A\.library bottom_to_top \{(?:[^{}]|\{[^{}]*\})*\}", case.state)
    if library:
        case.state = case.state[:library.end() - 1] + f" {line} " + case.state[library.end() - 1:]
    else:
        case.add(f"zone A.library bottom_to_top {{ {line} }}")
    case.add_card("Future Sight", "$xsight", "A", "battlefield")
    return without_mode(case, row, it)


def graveyard(case, helper, kinds, words, exiled):
    case.in_main_phase()
    match, row, it = case.under_test("hand")
    first_cast(case, it)
    need(re.search(kinds, row["type_line"].split(" // ")[0]) and not WHOLE.search(case.check))
    need(not re.search(r"graveyard|from your hand|exile|" + words, text_of(row), re.I))
    case.replace(match, match[0].replace("zone = hand", "zone = graveyard"))
    case.add_card(helper, "$xleader", "A", "battlefield")
    if exiled:
        case.check = re.sub(named(it).pattern + r"\.zone = A\.graveyard", lambda _: it + ".zone = exile", case.check)
    return without_mode(case, row, it)


def kess(case):
    return graveyard(case, "Kess, Dissident Mage", "Instant|Sorcery", "creatures? you control", True)


def karador(case):
    return graveyard(case, "Karador, Ghost Chieftain", "Creature", "you control|creatures", False)


def free(case):
    case.in_main_phase()
    match, row, it = case.under_test("hand")
    first_cast(case, it)
    need("A.mana" not in case.check and not WHOLE.search(case.check) and "payment" not in case.actions and len(re.findall(r"A cast ", case.actions)) == 1)
    need(not re.search(r"spent|[Gg]ift|More Than Meets|enchantments? you control|[Kk]icker|\bX\b|[Cc]onverge|[Ss]unburst|[Dd]elve|[Cc]onvoke|[Ii]mprovise", text_of(row)))
    cast = re.search(r"A cast " + named(it).pattern + r"[^;{]*(?:choosing \{[^}]*\})?;", case.actions)
    need(cast and "mode_group" not in cast[0] and "variable x" not in cast[0])
    without = "mode_group 1 = [mode 701600];"           # the ordinal of "without paying its mana cost"
    if "choosing {" in cast[0]:
        new = cast[0].replace("choosing {", "choosing { " + without, 1)
    else:
        target = re.search(r" targeting ([^;]*?)( hold)?;", cast[0])
        head = re.sub(r" targeting [^;]*?( hold)?;", r"\1;", cast[0])
        new = head[:-1] + " choosing { " + without + (f" target_group 1 = [{target[1]}];" if target else "") + " };"
    case.actions = case.actions.replace(cast[0], new, 1)
    case.add_card("Omniscience", "$xall", "A", "battlefield")
    return [case]


def flash(case):
    case.in_main_phase()
    _, row, it = case.under_test("hand")
    first_cast(case, it)
    need("Land" not in row["type_line"] and not WHOLE.search(case.check) and not re.search(r"turn\.|priority|controlled_since|active_player", case.check))
    need(not re.search(r"\bA (?!choose|payment|cast)|pass priority|\battack\b", case.actions) and len(re.findall(r"\bA cast ", case.actions)) == 1)
    seen = re.compile(r"your turn|each turn|main phase|combat|upkeep|opponent.s turn|next end step|the end step|active player|artifacts? you control|\bflash\b|draw step|untap step|each (other )?(player|opponent)|players|clash|assist", re.I)      # the turn order changes too
    need(not any(seen.search(text_of(r)) for r in case.cards()))
    order = re.search(r"upcoming = \[([^\]]*)\]", case.state)
    need(order[1].count(",") == 1)
    case.state = case.state.replace(MAIN, "active = B; phase = ending; step = end", 1).replace(order[0], "upcoming = [A, B]", 1)
    case.add_card("Vedalken Orrery", "$xorrery", "A", "battlefield")
    case.added = "\n  B pass priority;"
    return [case]


def replaced_draw(case, helper, target=""):
    """A replaces the first draw of the turn. The facts of the case are about the old result, so none of them stays."""
    case.in_main_phase()
    need(any(re.search(r"\b[Dd]raws?\b|[Cc]ycling|[Ii]nvestigate|[Cc]onnive|\b[Ll]earn\b|[Ee]xplore", text_of(row)) for row in case.cards()))
    case.add_card(helper, "$xwords", "A", "battlefield")
    case.act("activate $xwords ability printed 1" + target, colorless=1)
    need(not re.match(r"\s*illegal;", case.check))
    case.check = "legal;\n$xwords.zone = battlefield;\n"
    return case


def worship(case):
    return [replaced_draw(case, "Words of Worship")]


def wilding(case):
    return [replaced_draw(case, "Words of Wilding")]


def war(case):
    return [replaced_draw(case, "Words of War", " targeting B")]


def waste(case):
    case = replaced_draw(case, "Words of Waste")
    case.add_card("Mythos of Illuna", "$xlost", "B", "hand")
    case.add_card("Scour from Existence", "$xkept", "B", "hand")
    # B answers during the action in which A would draw. This is not known, so each place is tried.
    ends, depth = [], 0
    for match in re.finditer(r'"[^"]*"|//[^\n]*|[{};]', case.actions):
        depth += {"{": 1, "}": -1}.get(match[0], 0)
        if match[0] == ";" and depth == 0:
            ends.append(match.end())
    scripts = [case]
    for end in ends[:16]:
        other = case.copy()
        other.actions = case.actions[:end] + "\n  B choose for $xwords choice 0 = [$xlost];" + case.actions[end:]
        scripts.append(other)
    return scripts


FORMS = {form.__name__: form for form in (swap, owner, third, reverse, checkpoint, phased, borrowed, mirror, token, tokentwice, made, twin, top, kess, karador, free, flash,
                                          worship, wilding, war, waste, idle, leaves, leftfirst, quits, others, others2)}


def scripts(form, pack, path):
    """The scripts of a case in this form, or an empty list when the form does not fit."""
    try:
        return FORMS[form](Case(pack, path.stem, path.read_text(), path.with_suffix(".check").read_text()))
    except Unfit:
        return []


def failures(adapter, text, check, boundary):
    code, payload = adapter.run(text, boundary)
    try:
        failed = engine.judge(check, code, payload)
        return [f"{code} {engine.diagnostic(payload)}", *failed] if failed and code else failed
    except Exception as error:                          # an answer that the runner cannot read is a finding too
        return [f"{type(error).__name__}: {error}"]


def difference(adapter, path, changed):
    """What fails in the changed form, for a case that passes unchanged; None when nothing does."""
    text, check, said = path.read_text(), path.with_suffix(".check").read_text(), {}
    for script in changed:
        now = {boundary: failures(adapter, script.text, script.check, boundary) for boundary in engine.BOUNDARIES}
        if not any(now.values()):
            return None
        said = said or {**{boundary: found[:4] for boundary, found in now.items() if found}, "script": script.text}
    if any(failures(adapter, text, check, boundary) for boundary in engine.BOUNDARIES):
        return None
    if changed[0].added and all(adapter.run(script.start, engine.BOUNDARIES[0])[0] in (1, 2) for script in changed):
        return None                                     # the added actions are not legal here
    return said


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--kit", type=Path)
    parser.add_argument("--adapter", type=Path)
    parser.add_argument("--pack", type=Path)
    parser.add_argument("--cards", type=Path, nargs="+")
    parser.add_argument("--cases", type=Path, default=HERE.parents[1] / "compliance/cases/sets")
    parser.add_argument("--form", choices=FORMS, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--part", default="1/1")
    parser.add_argument("--name", default="", help="a regular expression for SET/case")
    parser.add_argument("--print", action="store_true", help="print the scripts and run nothing")
    args = parser.parse_args()
    if args.kit:
        args.adapter = args.adapter or args.kit / "bin/vizier-compliance-adapter"
        args.pack = args.pack or args.kit / "wave.vzc"
        args.cards = args.cards or [args.kit / "wave.jsonl"]
    if not (args.cards and (args.print or args.adapter and args.pack and args.out)):
        parser.error("give --kit, or --adapter, --pack and --cards; and --out")
    pack, (part, parts) = Pack(args.cards), map(int, args.part.split("/"))

    def fits(path):
        return re.search(args.name, f"{path.parent.name}/{path.stem}") and all(pack.get(key) for key in CARD.findall(path.read_text()))

    todo = [path for i, path in enumerate(p for p in sorted(args.cases.rglob("*.mtg")) if fits(p)) if i % parts == part - 1]
    if args.print:
        for path in todo:
            for script in scripts(args.form, pack, path)[:1]:
                print(f"// {path.parent.name}/{path.stem}, {args.form}\n{script.text}\n{script.check}")
        print("// not in the pack, so the form fits no case:", ", ".join(sorted(pack.missing))) if pack.missing else None
        return
    done = max((json.loads(line)["at"] for line in open(args.out) if '"at"' in line), default=0) if args.out.exists() else 0
    adapter, ran, found, start = engine.Adapter(args.adapter, args.pack, paired=True), 0, 0, time.time()
    print(f"{len(todo)} cases, {done} of them done before", flush=True)
    with open(args.out, "a") as out:
        for at, path in enumerate(todo[done:], done + 1):
            if changed := scripts(args.form, pack, path):
                ran += 1
                if said := difference(adapter, path, changed):
                    found += 1
                    out.write(json.dumps({"case": f"{path.parent.name}/{path.stem}", "form": args.form, **said}, ensure_ascii=False) + "\n")
            if at % 200 == 0 or at == len(todo):
                out.write(json.dumps({"at": at, "ran": ran, "differences": found, "seconds": round(time.time() - start)}) + "\n")
                out.flush()
    adapter.close()
    if pack.missing:
        print("not in the pack, so the form fits no case:", ", ".join(sorted(pack.missing)))
    print(f"done: {len(todo)} cases, the form fits {ran}, {found} differences, {round(time.time() - start)} s", flush=True)


if __name__ == "__main__":
    main()
