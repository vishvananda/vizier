#!/usr/bin/env python3
"""Tests of the tool: accepted examples, old cases with known results, and one rejection for each rule. About two minutes."""
import contextlib
import io
import importlib.machinery
import importlib.util
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

KIT = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(KIT))
import engine  # noqa: E402  also sets TMPDIR of this host

CARDS = {r["source"]["name"]: r for r in map(json.loads, open(KIT / "cards.jsonl"))}
IDS = {r["name"]: r["oracle_id"] for r in map(json.loads, open(KIT / "wave.jsonl"))}
RAGER, BLAST = CARDS["Tibalt's Rager"], CARDS["Sandblast"]
EXAMPLES = KIT / "examples"
results = []


def label(stem):
    return hashlib.sha256(stem.encode()).hexdigest()[:5]


class Box:
    """A task directory of its own, with the examples or with the old case of one card."""

    def __init__(self, base, name, *cards):
        self.dir = base / "task" / name
        self.dir.mkdir(parents=True)
        (self.dir / "task.json").write_text(json.dumps({"cards": [CARDS[c]["oracle_id"] for c in cards]}))
        self.base = base

    def example(self):
        shutil.copytree(EXAMPLES / "cases", self.dir / "cases")
        shutil.copy2(EXAMPLES / "proof.jsonl", self.dir / "proof.jsonl")
        return self

    def old(self, name):
        """The set case of a verified card, with Oracle IDs, version 5 and a valid proof row."""
        card = CARDS[name]
        rows = [json.loads(x) for x in open(KIT / "test-cases.jsonl")]
        row = next(r for r in rows if r["card"] == name)
        text = re.sub(r"compliance\s*=\s*3", "compliance = 5", row["mtg"])
        text = re.sub(r'(card|cast)\s+"([^"]+)"', lambda m: f'{m[1]} oracle "{IDS[m[2]]}"', text)
        stem = card["slug"] + "-old"
        text = re.sub(r'\bid\s*=\s*"[^"]+"', f'id = "set.{card["set"]}.{stem}"', text, count=1)
        text = re.sub(r"\btags\s*=\s*\[", f'tags = ["set:{card["set"]}", ', text, count=1)
        self.write(card, stem, text, row["check"])
        self.proof({"card": card["oracle_id"], "ast": "The abilities are as printed on the card.", "cases": {f"set.{card['set']}.{stem}": "603.2: the old case of the card."}})
        return self

    def write(self, card, stem, mtg, check):
        folder = self.dir / "cases/sets" / card["set"]
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"{stem}.mtg").write_text(mtg)
        (folder / f"{stem}.check").write_text(check)

    def proof(self, *rows):
        (self.dir / "proof.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))

    def edit(self, name, old, new, count=1):
        path = next(self.dir.rglob(name))
        text = path.read_text()
        assert old in text, f"{name}: {old!r} is not in the file"
        path.write_text(text.replace(old, new, count))

    def scn(self, *args, kit=KIT):
        run = subprocess.run([sys.executable, str(kit / "scn"), "--task", str(self.dir), *args], capture_output=True, text=True,
                             env={**os.environ, "SCN_HOME": str(self.base), "PYTHONDONTWRITEBYTECODE": "1"})
        return run.stdout + run.stderr


    def script(self, card, stem, body, check, header=""):
        """A case from its state and actions. `NAME` in angle brackets becomes an Oracle ID."""
        c = CARDS[card]
        head = (f'compliance = 5;\nid = "set.{c["set"]}.{stem}";\ncase = "a test";\nrules = "mcr-2026-08-07";\noracle = "oracle-2026-08-22";\n'
                f'defaults = isolated_action_v3;\ntags = ["set:{c["set"]}"];\ncovers = ["508.1c"];\n\n')
        self.write(c, stem, head + re.sub(r"<([^<>]+)>", lambda m: f'oracle "{IDS[m[1]]}"', body), check)
        return f"set.{c['set']}.{stem}"

    def read(self, card):
        """The second reader predicts each case of a card correctly and approves."""
        c, folder = CARDS[card], self.dir / "answers"
        folder.mkdir(exist_ok=True)
        paths = sorted((self.dir / "cases/sets" / c["set"]).glob(c["slug"] + "*.check"), key=lambda p: hashlib.sha256(p.stem.encode()).hexdigest()[:16])
        for path in paths:
            shutil.copy2(path, folder / f"{c['slug']}.{label(path.stem)}.check")


def other_kit(base, name, change="", hashes=None):
    """A kit with another hash and the same adapter and pack. `change` is code for engine.py, `hashes` has new catalog hashes."""
    kit = base / "kit" / name
    kit.mkdir(parents=True)
    for p in KIT.iterdir():
        if p.suffix == ".py" or p.name == "scn":
            shutil.copy2(p, kit / p.name)
        elif p.name not in ("KIT.json", "cards.jsonl", "__pycache__"):
            (kit / p.name).symlink_to(p)
    with open(kit / "engine.py", "a") as f:
        f.write(change)
    data = json.loads((KIT / "KIT.json").read_text())
    (kit / "KIT.json").write_text(json.dumps({**data, "kit": name, "kit_hash": hashlib.sha256(name.encode()).hexdigest()}))
    with open(kit / "cards.jsonl", "w") as f:
        for r in map(json.loads, open(KIT / "cards.jsonl")):
            f.write(json.dumps({**r, "catalog_hash": (hashes or {}).get(r["source"]["name"], r["catalog_hash"])}) + "\n")
    return kit


CHOICE = "set.ARN.cuombajj_witches"


def wrong_engine(old, new):
    return f"""
_run = Adapter.run
def _changed(self, source, boundary=None):
    code, payload = _run(self, source, boundary)
    return code, payload.replace({old.encode()!r}, {new.encode()!r})
Adapter.run = _changed
"""


def expect(rule, what, output, *wanted, absent=()):
    good = all(w in output for w in wanted) and not any(a in output for a in absent)
    results.append(good)
    print(f"{'ok  ' if good else 'FAIL'} {rule:<12} {what}")
    if not good:
        print("     wanted " + repr(wanted) + " absent " + repr(absent) + "\n     " + output.strip().replace("\n", "\n     ")[:1800])


def main():
    with tempfile.TemporaryDirectory(prefix="scn-test-") as temp:
        temp, count = Path(temp), iter(range(1000))
        new = lambda *cards: Box(temp / f"b{next(count)}", "T900", *cards)  # noqa: E731
        both = ("Tibalt's Rager", "Sandblast")
        E1, E2, ILL = "tibalt-s-rager-example", "sandblast-example", "sandblast-example-idle"

        box = new(*both).example()
        expect("accept", "a permanent with a trigger and an activated ability", box.scn("check", "tibalt"), "CHECK PASSED")
        expect("accept", "a spell with a target and a refused target", box.scn("check", "sandblast"), "CHECK PASSED")
        expect("accept", "`check` without a name takes every card of the task", box.scn("check"), "Sandblast", "Tibalt's Rager", "CHECK PASSED", absent=("NOT READY",))
        expect("accept", "a refused case says what the engine refuses", box.scn("run", ILL), "refused: ")
        expect("accept", "`rule words TEXT` looks for the text", box.scn("rule", "words", "Exhaust"), "702.177", absent=("not found",))

        expect("C1-blank", "Goldmeadow Dodger: the old case passes without the card's text", new("Goldmeadow Dodger").old("Goldmeadow Dodger").scn("check", "goldmeadow"), "C1-blank", "C2-point")
        expect("C1-blank", "Triton Fortune Hunter: the spell of the old case draws the card itself", new("Triton Fortune Hunter").old("Triton Fortune Hunter").scn("check", "triton"), "C2-point")
        expect("C2-point", "Captain of the Watch: vigilance is never used", new("Captain of the Watch").old("Captain of the Watch").scn("check", "captain"), "C2-point", "p1: no case fails", absent=("p2: no", "p3: no", "C1-blank"))
        expect("C2-amount", "Faerie Duelist: the size of the reduction is not seen", new("Faerie Duelist").old("Faerie Duelist").scn("check", "faerie"), "C2-amount")
        expect("C2-point", "Seal of Doom: the old case is good, its open target limit is only a report", new("Seal of Doom").old("Seal of Doom").scn("check", "seal"), "not proved (not required): p1:limit:target-kind", absent=("C1-", "C2-"))
        box = new(*both).example()
        rows = [json.loads(x) for x in (EXAMPLES / "proof.jsonl").read_text().splitlines()]
        box.proof({**rows[0], "skip": {"p2:effects": "a key that no point of the card has"}}, *rows[1:])
        expect("L8-skip", "a skip for a point that the card does not have", box.scn("check", "tibalt"), "L8-skip", "It has p1", absent=("CHECK PASSED",))
        box.proof({**rows[0], "skip": {"p2:effect": "a reason that nobody needs, because a case proves it"}}, *rows[1:])
        expect("L8-skip", "a skip that is not needed is only a report", box.scn("check", "tibalt"), "the skip of p2:effect is not needed", "CHECK PASSED")
        box.proof({**rows[0], "skip": {"p2:limit:another": "a point that only an older kit asked for this card"}}, *rows[1:])
        expect("L8-skip", "a skip for a point of an older kit is only a report", box.scn("check", "tibalt"), "this kit does not ask for it", "CHECK PASSED")
        box = new("Captain of the Watch").old("Captain of the Watch")
        path = next(box.dir.rglob("*.check"))
        path.write_text("\n".join(x for x in path.read_text().splitlines() if not re.match(r"\s*\$(?:captain|ready|enemy)\.(?:power|toughness)", x)) + "\n")
        expect("C2-limit", "Captain of the Watch: nothing shows what `other` and `you control` leave out", box.scn("check", "captain"), "C2-limit")
        expect("accept", "Kithkin Healer: the old case proves the ability", new("Kithkin Healer").old("Kithkin Healer").scn("check", "kithkin"), absent=("C1-", "C2-", "R1-"))

        box = new(*both).example()
        box.edit(E1 + ".check", "$rager.zone = A.graveyard;\n$bolt.zone = B.graveyard;\n$mountain.tapped = true;\nB.life = 16;", "$mountain.tapped = true;")
        expect("C3-action", "facts that do not need the card's action", box.scn("check", "tibalt"), "C3-action")
        box = new(*both).example()
        box.edit(E1 + ".mtg", "  A activate $rager ability printed 2;\n  A attack", "  A activate $rager ability printed 2;\n  A activate $rager ability printed 2;\n  A attack")
        box.edit(E1 + ".mtg", "red: 1, colorless: 1", "red: 2, colorless: 2")
        box.edit(E1 + ".check", "B.life = 16;", "$bolt.zone = B.graveyard;" if False else "B.lands_played = 0;")
        expect("C3-action", "one of two activations changes nothing", box.scn("check", "tibalt"), "C3-action")
        box = new(*both).example()
        box.edit(ILL + ".mtg", "A attack [$attacker] at B hold;", "A attack [$plains_1] at B hold;")
        expect("C4-refusal", "an illegal case that stops before its last action", box.scn("check", "sandblast"), "C4-refusal")
        box = new(*both).example()
        box.edit(ILL + ".mtg", "  B cast $sandblast targeting $idle;", "  B cast $sandblast targeting $attacker hold;\n  B payment activate $plains_1;\n  B payment activate $plains_2;\n  B payment commit;")
        expect("C4-refusal", "only the commit of a payment by hand is refused", box.scn("check", "sandblast"), "sandblast", absent=("C4-refusal",))
        box = new(*both).example()
        path = next(box.dir.rglob(ILL + ".mtg"))
        text = re.sub(r"phase = \w+; step = \w+;", "phase = beginning; step = upkeep;", path.read_text(), count=1)
        path.write_text(re.sub(r"actions \{.*\}", "actions {\n  A pass priority;\n  B pass priority;\n  B cast $sandblast targeting $idle;\n}", text, flags=re.S))
        expect("C4-refusal", "a player has lost at the draw before the refused action", box.scn("check", "sandblast"), "has lost the game")
        box = new(*both).example()
        box.edit(ILL + ".mtg", "B cast $sandblast targeting $idle;", "B cast $sandblast targeting $attacker;")
        box.edit(ILL + ".mtg", '  card oracle "bc71ebf6-2056-41f7-be35-b2e5c34afa99" as $plains_3 { owner = B; controller = B; zone = battlefield; }\n', "")
        expect("C5-payment", "an illegal case that is refused only because the mana is missing", box.scn("check", "sandblast"), "C5-payment")
        box = new(*both).example()
        box.edit(E1 + ".mtg", "red: 1, colorless: 1", "red: 1, colorless: 3")
        expect("C6-spare", "a script with two spare mana does not prove the cost", box.scn("check", "tibalt"), "C6-spare")

        def unpaid(reason):
            box = new(*both).example()
            box.edit(ILL + ".mtg", "B cast $sandblast targeting $idle;", "B cast $sandblast targeting $attacker;")
            text = next(box.dir.rglob(ILL + ".mtg"))
            text.write_text("".join(x for x in text.read_text().splitlines(True) if "$plains_3 {" not in x))
            box.edit("proof.jsonl", "115.1a, 601.2c: a creature that does not attack or block is not a legal target, so the cast is refused.", reason)
            return box.scn("check", "sandblast")

        expect("C5-payment", "a refusal that only comes from missing mana", unpaid("608.2b: the cast is refused."), "C5-payment")
        expect("C5-payment", "the payment is the point of the case", unpaid("118.3: B has two lands and cannot pay three mana."), absent=("C5-payment",))
        expect("C5-payment", "a limit of the ability is named: the reader gets a line", unpaid("602.5b: the limit refuses it."), "The reader must check that the player can pay", absent=("C5-payment",))

        box = new(*both).example()
        box.edit(E1 + ".mtg", "compliance = 5;", "compliance = 3;")
        path = next(box.dir.rglob(E1 + ".mtg"))
        back = {v: k for k, v in IDS.items()}
        path.write_text(re.sub(r'oracle "([0-9a-f-]{36})"', lambda m: json.dumps(back[m[1]]), path.read_text()))
        expect("L1", "names in place of Oracle IDs", box.scn("check", "tibalt"), "L1-version", "L1-identity")
        box = new(*both).example()
        path = next(box.dir.rglob(E1 + ".mtg"))
        other = next(o for o in re.findall(r'oracle "([0-9a-f-]{36})"', path.read_text()) if o != IDS["Tibalt's Rager"])
        path.write_text(path.read_text().replace(other, "00000000-0000-4000-8000-000000000000"))
        expect("L1-card", "a card that the kit does not have", box.scn("check", "tibalt"), "L1-card", "00000000-0000-4000-8000-000000000000", absent=("Traceback",))
        box = new(*both).example()
        box.edit(E1 + ".mtg", "set.JMP.tibalt-s-rager-example", "set.JMP.other-name")
        expect("L2-name", "id and file name differ", box.scn("check", "tibalt"), "L2-name")
        expect("L2-name", "a run with the id of another file", box.scn("run", "tibalt"), "Nothing was run", absent=("PASS",))
        box = new("Kithkin Healer").old("Kithkin Healer")
        code, folder = CARDS["Kithkin Healer"]["set"], next(box.dir.rglob("*.mtg")).parent
        for end in (".mtg", ".check"):
            (folder / f"kithkin-healer-old{end}").rename(folder / f"kithkin-healer{end}")
        box.edit("kithkin-healer.mtg", "kithkin-healer-old", "kithkin-healer")
        expect("L2-taken", "a case id that the corpus has", box.scn("check", "kithkin"), "L2-taken")
        known = next(l for l in (KIT / "taken-ids.txt").read_text().splitlines() if l.startswith(f"set.{code}.kithkin-healer "))
        source = next(folder.glob("kithkin-healer.mtg"))
        row = next(r for r in map(json.loads, open(KIT / "test-cases.jsonl")) if r["card"] == "Kithkin Healer")
        source.write_text(row["mtg"])
        expect("L2-taken", "a landed card gets one more case: its old case is no finding", hashlib.sha256(source.read_bytes()).hexdigest() + "\n" + box.scn("check", "kithkin"), known.split()[1], absent=("L2-taken",))
        box = new(*both).example()
        box.edit(E1 + ".mtg", '"set:JMP"', '"set:LRW"')
        expect("L2-tag", "a wrong set tag", box.scn("check", "tibalt"), "L2-tag")
        box = new(*both).example()
        box.edit(E1 + ".mtg", '"602.2b"', '"999.9"')
        expect("L3-covers", "a rule number that does not exist", box.scn("check", "tibalt"), "L3-covers", "999.9")
        box = new(*both).example()
        box.edit(E1 + ".mtg", "  mana A = { red: 1, colorless: 1 };\n", "")
        expect("L4-mana", "free mana", box.scn("check", "tibalt"), "L4-mana", "player A")
        box = new(*both).example()
        box.edit(ILL + ".check", "illegal;", "illegal;\nB.life = 20;")
        expect("L5-illegal", "facts in an illegal case", box.scn("check", "sandblast"), "sandblast-example-idle", absent=("CHECK PASSED",))
        box = new(*both).example()
        path = next(box.dir.rglob(E1 + ".check"))
        path.write_text('legal;\n$rager.name = "Tibalt\'s Rager";\n')
        expect("L5-facts", "only facts about identity", box.scn("check", "tibalt"), "L5-facts")
        box = new(*both).example()
        box.edit(E1 + ".mtg", "  A pass priority;\n  B pass priority;\n}", "  A pass priority;\n  B pass priority;\n  checkpoint;\n}")
        expect("loader", "a checkpoint in a set case", box.scn("run", "tibalt"), "runner directive")

        box = new(*both).example()
        box.proof()
        expect("L6-proof", "no proof row", box.scn("check", "tibalt"), "L6-proof")
        box = new(*both).example()
        row = json.loads((EXAMPLES / "proof.jsonl").read_text().splitlines()[0])
        box.proof({**row, "ast": "ok", "cases": {"set.JMP.tibalt-s-rager-example": "it works"}})
        expect("L6", "a proof row without content", box.scn("check", "tibalt"), "L6-ast", "L6-rule")
        box = new(*both).example()
        blast = json.loads((EXAMPLES / "proof.jsonl").read_text().splitlines()[1])
        box.proof({**blast, "partner": {}})
        expect("L7-partner", "a refusal without a legal partner", box.scn("check", "sandblast"), "L7-partner")
        box = new(*both).example()
        box.proof({**blast, "cases": {**blast["cases"], "partner": blast["partner"]}, "partner": {}})
        expect("L6-form", "a partner map in the wrong place is a finding and no crash", box.scn("check", "sandblast"), "L6-form", absent=("Traceback",))
        box = new(*both).example()
        box.edit(ILL + ".mtg", "  mana B = {};\n", "  mana B = { white: 1 };\n")
        for n in "12":
            box.edit(ILL + ".mtg", f"as $plains_{n} {{ owner = B; controller = B; zone = battlefield; }}", f"as $plains_{n} {{ owner = B; zone = hand; }}")
        expect("L7-partner", "a partner that differs in four statements", box.scn("check", "sandblast"), "L7-partner", "4 statements")
        box = new(*both).example()
        for end in (".mtg", ".check"):
            next(box.dir.rglob(E2 + end)).unlink()
            next(box.dir.rglob(E2 + "-blocker" + end)).unlink()
        expect("L7-legal", "only a refused case", box.scn("check", "sandblast"), "L7-legal")

        expect("run", "the first letters of a case name are enough", new(*both).example().scn("run", ILL[:-2]), ILL, "PASS", absent=(E2 + "-blocker",))
        box = new(*both).example()
        box.edit(E1 + ".check", "B.life = 16;", "B.life = 13;")
        out = box.scn("run", E1)
        expect("hidden", "a wrong fact is named and its value is not shown", out, "DIFFERS in B.life", absent=("16", "observed"))
        expect("R1-run", "a case that fails cannot pass the check", box.scn("check", "tibalt"), "R1-run")
        box.edit(E1 + ".check", "B.life = 13;", "B.life = 16;")
        expect("freeze", "a changed value without a reason", box.scn("run", E1), "changed after the first run", absent=("PASS",))
        expect("freeze", "a changed value with a rule that does not exist", box.scn("run", E1, "--why", "999.9 I read it again"), "changed after the first run")
        expect("freeze", "a changed value with a rule is logged", box.scn("run", E1, "--why", "120.3a the pump adds two, so three damage and one damage"), "is logged", "PASS")
        box.scn("check", "tibalt")
        answers = box.dir / "answers"
        answers.mkdir()
        (answers / f"tibalt-s-rager.{label(E1)}.check").write_text(next(box.dir.rglob(E1 + ".check")).read_text())
        expect("reader", "the review is closed before the answer", box.scn("review", "tibalt"), "answer first")
        expect("reader", "the same prediction agrees", box.scn("answer", "tibalt"), "AGREES")
        expect("reader", "the review shows the change", box.scn("review", "tibalt"), "changed after a run", "B.life")
        box.scn("verdict", "tibalt", "ok", "The case proves both abilities of the card.")
        expect("reader", "a changed value that the reader predicts is accepted", box.scn("status"), "accepted", "predicted by the reader", absent=("for the lead",))

        box = new(*both).example()
        box.scn("run", E1)
        box.edit(E1 + ".check", "$mountain.tapped = true;\n", "")
        expect("freeze", "a removed fact with a rule is logged", box.scn("run", E1, "--why", "601.2h the land is not the point of this case"), "is logged", "PASS")
        box.scn("check", "tibalt")
        answers = box.dir / "answers"
        answers.mkdir()
        (answers / f"tibalt-s-rager.{label(E1)}.check").write_text(next(box.dir.rglob(E1 + ".check")).read_text())
        box.scn("answer", "tibalt")
        box.scn("verdict", "tibalt", "ok", "The case proves both abilities of the card.")
        expect("lead", "a card that lost a fact goes to the lead", box.scn("status"), "for the lead", "facts removed")
        expect("lead", "the lead can accept it with a reason", box.scn("accept", "tibalt", "The land of the opponent proves nothing for this card.") + box.scn("status"), "accepted")

        box.scn("check", "sandblast")
        numbered = box.scn("ask", "sandblast")
        names = [label(s) for s in (E2, ILL, E2 + "-blocker")]
        expect("blind", "the reader's text does not show which case is illegal", numbered, *(f"case {n}" for n in names), absent=("illegal target", "115.1a", "example-idle", "answered before"))
        for n in names:
            (answers / f"sandblast.{n}.check").write_text("illegal;\n")
        expect("reader", "a wrong prediction is named without the value", box.scn("answer", "sandblast"), "DISAGREES in legal or illegal", "AGREES")
        expect("reader", "a case that has an answer is marked", box.scn("ask", "sandblast"), f"case {names[0]} (answered before")
        (answers / f"sandblast.{names[1]}.check").replace(box.dir / "moved.check")
        expect("reader", "a case with an answer needs no file again", box.scn("answer", "sandblast"), f"case {names[1]}: AGREES (answered before", absent=("is missing",))
        (box.dir / "moved.check").replace(answers / f"sandblast.{names[1]}.check")
        expect("lead", "a disagreement goes to the lead", box.scn("status"), "for the lead")
        out = box.scn("collect")
        expect("collect", "the accepted card runs in the project's own runner", out, "exit 0", "1 accepted")

        box = new(*both).example()
        box.scn("run", E1)
        expect("park", "a case that passes", box.scn("park", E1, "--kind", "engine", "--rule", "120.3a", "--note", "this case passes and nothing is wrong"), "nothing to park")
        box.edit(E1 + ".mtg", "A choose for $rager choice 0 = B;", "A choose for $rager choice 0 = $nobody;")
        box.scn("run", E1)
        expect("park", "a setup error", box.scn("park", E1, "--kind", "engine", "--rule", "120.3a", "--note", "the engine does not know the alias of my script"), "Repair the script")
        box = new(*both).example()
        box.edit(E1 + ".check", "B.life = 16;", "B.life = 15;")
        box.scn("run", E1)
        expect("park", "a rule that does not exist", box.scn("park", E1, "--kind", "engine", "--rule", "999.9", "--note", "the life total is not what the rules say"), "--rule must be")
        expect("park", "a fact that differs gets a group", box.scn("park", E1, "--kind", "engine", "--rule", "120.3a", "--note", "the life total is not what the rules say"), "parked as engine/both/life")
        expect("park", "the card is parked", box.scn("status"), "parked")
        expect("collect", "the group is in the parked directory", box.scn("collect") + str(list((box.base / "parked").glob("*"))), "engine__both__life.json")

        # two triggers at the same time: the engine waits for their order, and the script ends before both
        pair = new("Goldmeadow Dodger")
        two = ('state {\n  mana A = { white: 1 };\n  player A { life = 20; }\n  player B { life = 20; }\n  card <Goldmeadow Dodger> as $dodger { owner = A; zone = hand; }\n'
               '  card <Soul Warden> as $one { owner = A; controller = A; zone = battlefield; }\n  card <Soul Warden> as $two { owner = A; controller = A; zone = battlefield; }\n}\n'
               'actions {\n  A cast $dodger hold;\n  A pass priority;\n  B pass priority;\n%s}\n')
        end = "  A choose for $one choice 0 = ordered [1, 2];\n" + "  A pass priority;\n  B pass priority;\n" * 2
        name, note = "goldmeadow-dodger-two", ("--rule", "603.3b", "--note", "both creatures trigger and the engine forgets the life")
        pair.script("Goldmeadow Dodger", name, two % "", "legal;\nA.life = 22;\n")
        expect("waiting", "an open order of two triggers is named", pair.scn("run", name), "DIFFERS in A.life", "the engine waits for an answer")
        expect("waiting", "it is no engine fault", pair.scn("park", name, "--kind", "engine", *note), "Give the answer and the passes", absent=("parked as",))
        pair.script("Goldmeadow Dodger", name, two % end, "legal;\nA.life = 22;\n")
        expect("waiting", "with the order and the passes it runs", pair.scn("run", name), "PASS", absent=("DIFFERS", "waits for an answer"))
        expect("waiting", "a complete script gets no note", pair.scn("run", name), "PASS", absent=("ends at a question",))
        pair.script("Goldmeadow Dodger", name, two % "", "legal;\nA.life = 20;\n")
        expect("waiting", "a passing case that ends at a question gets a note", pair.scn("run", name, "--why", "603.3b: a test of the tool"), "PASS", "ends at a question that no line answers")
        pair.script("Goldmeadow Dodger", name, two % end, "legal;\nA.life = 23;\n")
        expect("waiting", "a real difference stays a difference", pair.scn("run", name, "--why", "119.3: a test of the tool"), "DIFFERS in A.life", absent=("waits for an answer",))
        # an activation cost that takes an object
        rivulet = new("Ipnu Rivulet")
        desert = ('state {\n  mana A = { blue: 1, colorless: 1 };\n  player A { life = 20; }\n  player B { life = 20; }\n  card <Ipnu Rivulet> as $card { owner = A; controller = A; zone = battlefield; }\n'
                  '  zone B.library bottom_to_top { %s }\n}\nactions {\n  A activate $card ability printed 3 targeting B%s;\n}\n')
        deck, mill = " ".join(f"card <Plains> as $l{k};" for k in range(5)), "legal;\n$card.zone = A.graveyard;\n$l4.zone = B.graveyard;\n$l0.zone = B.library;\n"
        rivulet.script("Ipnu Rivulet", "ipnu-rivulet-cost", desert % (deck, ""), mill)
        expect("cost", "a cost that names no object is explained", rivulet.scn("run", "ipnu-rivulet-cost"), "cannot_pay", "Sacrifice a Desert", "sacrifice = $x")
        rivulet.script("Ipnu Rivulet", "ipnu-rivulet-cost", desert % (deck, " choosing { sacrifice = $card; }"), mill)
        expect("cost", "with the object it runs", rivulet.scn("run", "ipnu-rivulet-cost"), "PASS", absent=("cannot_pay", "names no object"))
        # mana of the state block is gone after an attack
        late = ('state {\n  mana A = %s;\n  player A { life = 20; }\n  player B { life = 20; }\n  card <Goldmeadow Dodger> as $dodger { owner = A; zone = hand; }\n%s}\n'
                'actions {\n%s  A cast $dodger;\n}\n')
        name, plains = "goldmeadow-dodger-late", "  card <Plains> as $land { owner = A; controller = A; zone = battlefield; }\n"
        attack, fact = "  A attack [] at B;\n", "legal;\n$dodger.zone = battlefield;\n"
        pair.script("Goldmeadow Dodger", name, late % ("{ white: 1 }", "", attack), fact)
        expect("mana", "mana that an attack emptied is named", pair.scn("run", name), "cannot_pay", "the mana of the state block is gone")
        pair.script("Goldmeadow Dodger", name, late % ("{}", "", attack), fact)
        expect("mana", "without mana in the state block there is no hint", pair.scn("run", name), "cannot_pay", absent=("the mana of the state block is gone",))
        pair.script("Goldmeadow Dodger", name, late % ("{ blue: 1 }", "", ""), fact)
        expect("mana", "without an attack there is no hint", pair.scn("run", name), "cannot_pay", absent=("the mana of the state block is gone",))
        pair.script("Goldmeadow Dodger", name, late % ("{}", plains, attack), fact)
        expect("mana", "a land pays after the attack", pair.scn("run", name), "PASS", absent=("cannot_pay",))
        pair.script("Goldmeadow Dodger", name, (late % ("{}", plains, "")).replace("  mana A = {};\n", ""), fact)
        expect("mana", "a missing mana line is named by a run that passes", pair.scn("run", name), "PASS", "$default_mana_source_A_1")
        pair.script("Goldmeadow Dodger", name, late % ("{}", plains, ""), fact)
        expect("mana", "with the line there is no such hint", pair.scn("run", name), "PASS", absent=("$default_mana_source",))
        expect("collect", "a part of the tasks does not empty the group files", box.scn("collect", "T000") + str(list((box.base / "parked").glob("*"))), "engine__both__life.json")
        expect("unpark", "a reason is necessary", box.scn("unpark", E1, "repaired"), "full sentence")
        expect("unpark", "a case that is not parked", box.scn("unpark", E2, "The script had a wrong form and is repaired."), "is not parked")
        box.edit(E1 + ".check", "B.life = 15;", "B.life = 16;")
        box.scn("run", E1, "--why", "120.3a the pump adds two, so three damage and one damage")
        expect("unpark", "a repaired case with a finished check goes to the reader", box.scn("check", "tibalt") + box.scn("unpark", f"set.JMP.{E1}", "The script had a wrong form and is repaired."), "CHECK PASSED", "waits for the reader")
        expect("unpark", "collect does not list the case", box.scn("collect") + str(list((box.base / "parked").glob("*"))), "waits for the reader", absent=("engine/both/life", "engine__both__life"))
        box.edit(E1 + ".mtg", "A choose for $rager choice 0 = B;", "A choose for $rager choice 0 = $nobody;")
        box.scn("run", E1)
        expect("unpark", "the case can be parked again", box.scn("park", E1, "--kind", "harness", "--rule", "120.3a", "--note", "the script language cannot name this target at all") + box.scn("status") + box.scn("collect"), "parked as harness/both/", "parked   1  harness", absent=("engine/both/life",))
        box.edit("runs.jsonl", '"e":"run"', '"e":"rum"')
        expect("log", "an edited run log", box.scn("status"), "edited by hand")

        # a card whose text is only a restriction
        graves = "".join(f"  card <Grizzly Bears> as $g{n} {{ owner = A; zone = graveyard; }}\n" for n in range(6))
        attack = """state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  card <Deep-Sea Terror> as $card { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
%s  card <Lightning Bolt> as $seventh { owner = %s; zone = graveyard; }
}

actions {
  A attack [$card] at B;
}
"""
        def terror(partner):
            box = new("Deep-Sea Terror")
            good = box.script("Deep-Sea Terror", "deep-sea-terror-kit-test-seven", attack % (graves, "A"), "legal;\nB.life = 14;\n")
            bad = box.script("Deep-Sea Terror", "deep-sea-terror-kit-test-six", attack % (graves, "B"), "illegal;\n")
            box.proof({"card": IDS["Deep-Sea Terror"], "ast": "One static restriction as it is printed.", "cases": {good: "508.1c: seven cards.", bad: "508.1c: six cards."}, "partner": {bad: good} if partner else {}})
            return box.scn("check", "deep-sea")
        expect("C1-partner", "Deep-Sea Terror: the refused attack and its legal partner prove the text", terror(True), "CHECK PASSED", "It is the legal partner of", absent=("C1-", "C4-"))
        expect("C1-partner", "the same cases without the link stay a finding", terror(False), "C1-blank", "L7-partner")
        block = """state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  card <Dawnfeather Eagle> as $eagle { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
  card <%s> as $blocker { owner = B; controller = B; zone = battlefield; }
}

actions {
  A attack [$eagle] at B hold;
  A pass priority;
  B pass priority;
  B block [$blocker -> $eagle];
}
"""
        box = new("Dawnfeather Eagle")
        good = box.script("Dawnfeather Eagle", "dawnfeather-eagle-kit-test", block % "Wind Drake", "legal;\nB.life = 20;\n$blocker.zone = B.graveyard;\n")
        bad = box.script("Dawnfeather Eagle", "dawnfeather-eagle-kit-test-ground", block % "Grizzly Bears", "illegal;\n")
        eagle = {"card": IDS["Dawnfeather Eagle"], "ast": "Flying and a trigger as they are printed.", "cases": {good: "702.9b: a flying blocker.", bad: "702.9b: a ground blocker."}, "partner": {bad: good}}
        box.proof(eagle)
        said = box.scn("check", "dawnfeather")
        expect("C1-partner", "a partner does not help while another ability is not proved", said, "C1-blank", "does not prove p2", "C2-point")
        keys = re.search(r"does not prove ([^\n]+)", said)[1].split(", ")
        box.proof({**eagle, "skip": {k: "a reason that the reader has to agree to" for k in keys}})
        expect("C1-partner", "a skipped point does not count against the partner", box.scn("check", "dawnfeather"), "CHECK PASSED", "It is the legal partner of", "skipped by the writer", absent=("C1-", "C2-"))
        name, slug = "Resolute Archangel", "resolute-archangel-kit-test"      # the card itself has landed, so its plain case id is taken
        box = new(name)
        fly = block.replace("Dawnfeather Eagle", name)
        good = box.script(name, slug + "-air", fly % "Wind Drake", "legal;\nB.life = 20;\n$blocker.zone = B.graveyard;\n")
        bad = box.script(name, slug + "-ground", fly % "Grizzly Bears", "illegal;\n")
        main = box.script(name, slug, """state {
  player A { life = 10; }
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  mana A = { white: 2, colorless: 5 };
  card <Resolute Archangel> as $card { owner = A; zone = hand; }
}

actions {
  A cast $card;
}
""", "legal;\nA.life = 20;\n$card.zone = battlefield;\n")
        box.proof({"card": IDS[name], "ast": "Flying and a trigger with a condition as they are printed.", "cases": {main: "603.4: the life total becomes 20.", good: "702.9b: a flying blocker.", bad: "702.9b: a ground blocker."}, "partner": {bad: good}})
        expect("C1-partner", "a point without an answer does not block a legal partner", box.scn("check", "resolute"), "CHECK PASSED", "no answer for p2:limit:trigger-if", "It is the legal partner of", absent=("C1-blank",))

        # what `scn park` accepts as `harness`
        box = new(*both).example()
        note = ("--rule", "120.3a", "--note", "no script can say this in the present language")
        box.edit(E1 + ".mtg", "A choose for $rager choice 0 = B;", "A choose for $rager choice 0 = $nobody;")
        box.scn("run", E1)
        expect("park", "a setup error: other kinds name the right one", box.scn("park", E1, "--kind", "unsure", *note), "--kind harness", absent=("parked as",))
        expect("park", "a setup error as harness", box.scn("park", E1, "--kind", "harness", *note) + box.scn("status"), "parked as harness/both/", "set.JMP." + E1)
        box = new(*both).example()
        box.edit(E1 + ".mtg", "  A choose for $rager choice 0 = B;", "  checkpoint;\n  A choose for $rager choice 0 = B;")
        expect("park", "a script that the loader refuses, as harness", box.scn("park", E1, "--kind", "harness", *note) + box.scn("status") + box.scn("collect"), "parked as harness/both/", "1 parked")
        box = new(*both).example()
        box.scn("run", E1)
        expect("park", "a passing case without a check", box.scn("park", E1, "--kind", "harness", *note), "Run `scn check` first")
        box.scn("check", "tibalt")
        expect("park", "a passing case with a good check", box.scn("park", E1, "--kind", "harness", *note), "this case passes", absent=("parked as",))
        box.edit(E1 + ".check", "$rager.zone = A.graveyard;\n$bolt.zone = B.graveyard;\n$mountain.tapped = true;\nB.life = 16;", "$mountain.tapped = true;")
        box.scn("run", E1, "--why", "120.3a these facts are not necessary here")
        box.scn("check", "tibalt")
        expect("park", "a passing case whose check has a finding", box.scn("park", E1, "--kind", "harness", *note) + box.scn("status"), "parked as harness/both/check-C", "1 parked")

        # texts of `trace`, `run` and `like`
        box = new(*both).example()
        expect("trace", "the start is not an error", box.scn("trace", E1), "0. start", absent=("SETUP", "REFUSED"))
        for row, what in (("set.FEM.vodalian-mage", "payment"), (CHOICE, "choice")):          # old cases with a payment and with a choice
            old = next((r for r in map(json.loads, open(KIT / "corpus.jsonl")) if r["id"] == row), None)
            if old and set(re.findall(r'(?:card|cast)\s+"([^"]+)"', old["mtg"])) <= IDS.keys():
                box = new("Tibalt's Rager")
                text = re.sub(r'(card|cast)\s+"([^"]+)"', lambda m: f"{m[1]} <{m[2]}>", old["mtg"][old["mtg"].index("state {"):])
                box.script("Tibalt's Rager", "tibalt-s-rager-wait", text, old["check"])
                expect("trace", f"an action that waits for a {what}", box.scn("trace", "tibalt-s-rager-wait"), f"waits for a {what}", absent=("REFUSED", "SETUP"))
                if what == "choice":
                    path = next(box.dir.rglob("*.mtg"))
                    path.write_text(path.read_text().rstrip()[:-1] + "  B play $nothing;\n}\n")
                    expect("run", "names the action that fails and not the waiting one", box.scn("run", "tibalt-s-rager-wait"), "`B play $nothing`")
        expect("like", "all words: only cases with all of them", box.scn("like", "flashback", "token"), "===", absent=("No script has all words", "has:"))
        expect("like", "no case has all words: the most words first", box.scn("like", "flashback", "adventure", "soulbond", "token"), "No script has all words", "has: ")

        # counters: 0 and absent
        box = new(*both).example()
        box.edit(E2 + ".check", "$idle.damage = 0;", '$idle.damage = 0;\n$idle.counter["+1/+1"] = absent;')
        box.scn("check", "sandblast")
        box.read("Sandblast")
        for path in (box.dir / "answers").iterdir():
            path.write_text(path.read_text().replace("= absent;", "= 0;"))
        expect("reader", "a predicted counter of 0 agrees with absent", box.scn("answer", "sandblast"), "AGREES", absent=("DISAGREES",))
        for path in (box.dir / "answers").iterdir():
            path.write_text(path.read_text().replace('"] = 0;', '"] = 1;'))
        expect("reader", "a predicted counter of 1 does not", box.scn("answer", "sandblast"), "DISAGREES in $idle.counter")

        # a new kit
        box = new(*both).example()
        same = {"Sandblast": "h1", "Tibalt's Rager": "h1"}
        old, now = other_kit(box.base, "K0A", wrong_engine("B.life = 16", "B.life = 17"), same), other_kit(box.base, "K0N", "", same)
        box.scn("run", E1, kit=old)
        box.scn("park", E1, "--kind", "engine", *note, kit=old)
        box.scn("check", "sandblast", kit=old)
        box.read("Sandblast")
        box.scn("answer", "sandblast", kit=old)
        box.scn("verdict", "sandblast", "ok", "The cases prove the target and the amount.", kit=old)
        expect("renew", "before it, a check of another kit does not count", box.scn("status", kit=old) + box.scn("status", kit=now), "Sandblast                            accepted", "Sandblast                            not checked")
        out = box.scn("renew", kit=now)
        expect("renew", "the parked case that passes now is named, the check is carried over", out, f"PASSES NOW: T900 set.JMP.{E1}", "1  parked cases that pass now", "1  checks carried over", absent=("FAILS",))
        expect("renew", "the accepted card stays accepted, the parked card stays parked", box.scn("status", kit=now), "1 parked, 1 accepted")
        expect("renew", "the lead releases the case, and it goes to the reader", box.scn("unpark", f"set.JMP.{E1}", "The new kit has the repair of the engine.", kit=now), "waits for the reader")
        expect("renew", "a second time carries nothing", box.scn("renew", kit=now), "checks that are valid for this kit already", absent=("carried over", "PASSES NOW"))
        out = box.scn("renew", kit=other_kit(box.base, "K0B", hashes={**same, "Sandblast": "h2"}))
        expect("renew", "a new catalog hash needs a new check", out, "new program (accepted): Sandblast", "the check is not carried over")
        last = other_kit(box.base, "K0C", wrong_engine("$attacker.damage = 5", "$attacker.damage = 4"), same)
        expect("renew", "an accepted case that fails is named", box.scn("renew", kit=last) + box.scn("status", kit=last), f"FAILS NOW (accepted): Sandblast, set.FRF.{E2}: $attacker.damage", "Sandblast                            not checked")

        # the limit of a condition that holds "as long as" something is true
        sys.path.insert(0, str(KIT))
        import twin
        while_ = lambda text: " / ".join(new for name, new in twin.limits(text) if name == "while")  # noqa: E731
        expect("while", "a condition in front", while_("As long as you control another Dinosaur, this creature has trample."), "This creature has trample.")
        expect("while", "a condition behind", while_("Enchanted creature gets +1/+1 as long as it's red."), "Enchanted creature gets +1/+1.")
        expect("while", "a duration is no condition", while_("Gain control of target creature for as long as you control this artifact.") or "none", "none")
        keys = lambda text: ";".join(["", *(v["key"] for v in twin.variants({"type_line": "Sorcery", "oracle_text": text, "name": "X"})), ""])  # noqa: E731
        expect("effect", "a spell with one trigger has no other effect", keys("Whenever you cast a creature spell this turn, draw a card."), ";p1:effect;", absent=(";effect;",))
        expect("effect", "a spell with an effect", keys("Draw two cards."), ";effect;")
        copy = lambda text: twin.definition({"type_line": "Artifact Creature — Golem", "mana_cost": "{4}", "name": "X", "colors": ["B", "G", "R", "U", "W"], "oracle_text": "X is all colors."}, text)  # noqa: E731
        expect("colors", "the copy without \"is all colors\" has the colors of its mana cost", copy(""), "colors = []")
        expect("colors", "the full copy keeps all colors", copy("X is all colors."), "colors = [black, green, red, blue, white]")
        # the limits that the briefs ask for and that only the reader could check before
        def limit(name, text):
            return " / ".join(left for key, left in (*twin.limits(text), *twin.steps(text)) if key == name) or "none"
        for name, text, left in (
                ("turn", "During your turn, this creature has first strike.", "This creature has first strike."),
                ("spell-kind", "Noncreature spells you cast cost {1} less to cast.", "Spells you cast cost {1} less to cast."),
                ("scope-kind", "Other artifact creatures you control have hexproof.", "Other creatures you control have hexproof."),
                ("scope-kind", "Zombies you control get +1/+0.", "Creatures you control get +1/+0."),
                ("another", "Whenever this creature or another Ally you control enters, draw a card.", "none"),
                ("another", "Whenever Garna or another creature you control dies, draw a card.", "none"),
                ("another", "Whenever another creature you control dies, draw a card.", "Whenever a creature you control dies, draw a card."),
                ("another", "Whenever you sacrifice another permanent, draw a card.", "Whenever you sacrifice a permanent, draw a card."),
                ("scope-kind", "All creatures have haste.", "none"),
                ("scope-kind", "When this enchantment enters, creatures you control get +2/+1 until end of turn.", "none"),
                ("scope-with", "Attacking creatures with flying get -2/-2 until end of turn.", "Attacking creatures get -2/-2 until end of turn."),
                ("scope-with", "Each creature you control with a counter on it has trample.", "Each creature you control has trample."),
                ("scope-with", "Each creature you control with a counter on it can't be blocked by more than one creature.", "Each creature you control can't be blocked by more than one creature."),
                ("scope-with", "Creatures with power 4 or greater can't attack.", "Creatures can't attack."),
                ("scope-with", "Destroy each creature with flying.", "Destroy each creature."),
                ("scope-with", "It deals 2 damage to each attacking creature without flying.", "It deals 2 damage to each attacking creature."),
                ("scope-with", "Earthquake deals X damage to each creature without flying and each player.", "Earthquake deals X damage to each creature and each player."),
                ("scope-with", "Destroy target creature with flying.", "none"),
                ("scope-with", "Creatures with flying your opponents control get -1/-0.", "Creatures your opponents control get -1/-0."),
                ("token-ability", "When this creature dies, create a 1/1 white Spirit creature token with flying.", "When this creature dies, create a 1/1 white Spirit creature token."),
                ("token-first", "Create two 1/1 red Insect creature tokens with flying and haste.", "Create two 1/1 red Insect creature tokens with haste."),
                ("token-second", "Create two 1/1 red Insect creature tokens with flying and haste.", "Create two 1/1 red Insect creature tokens with flying."),
                ("event-player", "Whenever a creature you control dies, draw a card.", "Whenever a creature dies, draw a card."),
                ("event-player", "Whenever Arahbo or another nontoken Cat you control enters, create a token.", "Whenever Arahbo or another nontoken Cat enters, create a token."),
                ("event-player", "Whenever a creature an opponent controls dies, draw a card.", "Whenever a creature dies, draw a card."),
                ("event-attacker", "Whenever this creature attacks, creatures you control get +1/+1 until end of turn.", "none"),
                ("event-kind", "Whenever you cast a historic spell, draw a card.", "Whenever you cast a spell, draw a card."),
                ("event-kind", "Whenever you cast an instant or sorcery spell with mana value 5 or greater, draw a card.", "Whenever you cast a spell with mana value 5 or greater, draw a card."),
                ("event-kind", "Whenever another nontoken Bird you control enters, create a 1/1 blue Fish creature token.", "Whenever another nontoken creature you control enters, create a 1/1 blue Fish creature token."),
                ("event-kind", "Landfall — Whenever a land you control enters, draw a card.", "Landfall — Whenever a permanent you control enters, draw a card."),
                ("event-kind", "Whenever an artifact creature you control attacks, draw a card.", "Whenever a creature you control attacks, draw a card."),
                ("event-kind", "Whenever one or more Heroes you control deal damage to a player, draw a card.", "Whenever one or more creatures you control deal damage to a player, draw a card."),
                ("event-kind", "Whenever one or more other nontoken artifacts you control enter, draw a card.", "Whenever one or more other nontoken permanents you control enter, draw a card."),
                ("event-kind", "Whenever one or more creatures you control attack, draw a card.", "none"),
                ("event-kind", "Whenever another creature you control enters, draw a card.", "none"),
                ("event-kind", "Whenever you cast a spell, draw a card.", "none"),
                ("event-attacker", "Whenever a creature attacks you or a planeswalker you control, draw a card.", "none"),
                ("event-player", "Whenever this creature becomes the target of a spell or ability an opponent controls, draw a card.", "Whenever this creature becomes the target of a spell or ability, draw a card."),
                ("event-player", "Whenever you tap one or more untapped creatures your opponents control, draw a card.", "Whenever you tap one or more untapped creatures, draw a card."),
                ("event-player", "Whenever you cast a spell that targets a creature you control, draw a card.", "Whenever you cast a spell that targets a creature, draw a card."),
                ("alone", "Whenever a Samurai or Warrior you control attacks alone, draw a card.", "Whenever a Samurai or Warrior you control attacks, draw a card."),
                ("alone", "Whenever this creature attacks or blocks alone, draw a card.", "Whenever this creature attacks or blocks, draw a card."),
                ("leaves", "When this creature leaves the battlefield, draw a card.", "When this creature dies, draw a card."),
                ("leaves", "When this creature enters, exile target creature until this creature leaves the battlefield.", "none"),
                ("scope-all", "Sacrifice a creature: All creatures gain trample until end of turn.", "Sacrifice a creature: Creatures you control gain trample until end of turn."),
                ("scope-all", "All Sliver creatures have haste.", "Sliver creatures you control have haste."),
                ("scope-all", "Creatures you control have haste.", "none"),
                ("nontoken", "Whenever a nontoken creature you control attacks, draw a card.", "Whenever a creature you control attacks, draw a card."),
                ("token-scope", "Creature tokens you control have flying.", "Creatures you control have flying."),
                ("token-scope", "Sacrifice King Darien: Creature tokens you control gain hexproof and indestructible until end of turn.", "Sacrifice King Darien: Creatures you control gain hexproof and indestructible until end of turn."),
                ("token-scope", "Each creature token you control gets +1/+1.", "Each creature you control gets +1/+1."),
                ("token-scope", "Whenever a creature token you control dies, draw a card.", "none"),
                ("effect-if", "{1}{R}: If Kellan is a Scout, it becomes a Human Faerie Detective.", "{1}{R}: It becomes a Human Faerie Detective."),
                ("effect-if", "Draw a card. If you control a Forest, you gain 2 life.", "Draw a card. You gain 2 life."),
                ("effect-if", "If a creature would die, exile it instead.", "none"),
                ("nontoken", "Nontoken artifacts you control have hexproof.", "Artifacts you control have hexproof."),
                ("nontoken", "When this creature enters, create a Food token for each nontoken creature you control.", "When this creature enters, create a Food token for each creature you control."),
                ("nontoken", "When this creature enters, each player sacrifices a nontoken creature of their choice.", "When this creature enters, each player sacrifices a creature of their choice."),
                ("nontoken", "Exile another target nonland, nontoken permanent.", "none"),
                ("nontoken", "You may sacrifice a nontoken red creature rather than pay this spell's mana cost.", "none"),
                ("scope-object", "Prevent all combat damage that would be dealt to attacking creatures you control.", "Prevent all combat damage that would be dealt to attacking creatures."),
                ("scope-object", "When this creature enters, put a +1/+1 counter on each other Goblin you control.", "When this creature enters, put a +1/+1 counter on each other Goblin."),
                ("scope-object", "Put a +1/+1 counter on target creature you control.", "none"),
                ("own-choice", "When this creature enters, return a creature you control to its owner's hand.", "When this creature enters, return a creature to its owner's hand."),
                ("own-choice", "When this land enters, sacrifice it unless you return an untapped Plains you control to its owner's hand.", "When this land enters, sacrifice it unless you return an untapped Plains to its owner's hand."),
                ("own-choice", "Return target creature you control to its owner's hand.", "none"),
                ("event-kind", "Whenever a Samurai or Warrior you control attacks alone, draw a card.", "Whenever a creature you control attacks alone, draw a card."),
                ("event-kind", "Whenever a Kraken, Leviathan, Octopus, or Serpent you control deals combat damage to a player, draw a card.", "Whenever a creature you control deals combat damage to a player, draw a card."),
                ("event-kind", "Whenever an artifact or enchantment is put into your graveyard from the battlefield, you gain 1 life.", "Whenever a permanent is put into your graveyard from the battlefield, you gain 1 life."),
                ("event-kind", "Whenever an Aura you control enters, draw a card.", "Whenever a permanent you control enters, draw a card."),
                ("event-kind", "Whenever another Dwarf or Equipment you control enters, draw a card.", "Whenever another permanent you control enters, draw a card."),
                ("event-kind", "Whenever you discard one or more artifact cards, create a Treasure token.", "Whenever you discard one or more cards, create a Treasure token."),
                ("event-kind", "Whenever you discard a card, draw a card.", "none"),
                ("event-kind", "Whenever you sacrifice another creature or artifact, draw a card.", "Whenever you sacrifice another permanent, draw a card."),
                ("event-kind", "Whenever you sacrifice a Blood token, draw a card.", "Whenever you sacrifice a permanent, draw a card."),
                ("event-kind", "Whenever you sacrifice a permanent, draw a card.", "none"),
                ("event-kind", "Whenever a player draws a land card, that player discards a card.", "Whenever a player draws a card, that player discards a card."),
                ("event-kind", "Whenever a creature token leaves the battlefield, draw a card.", "Whenever a token leaves the battlefield, draw a card."),
                ("event-kind", "Whenever a legendary creature you control attacks, draw a card.", "Whenever a creature you control attacks, draw a card."),
                ("event-kind", "Whenever another nontoken creature you control dies, draw a card.", "none"),
                ("event-with", "Whenever a creature with a bounty counter on it dies, draw a card.", "Whenever a creature dies, draw a card."),
                ("event-with", "Whenever a creature you control with power 4 or greater enters, draw a card.", "Whenever a creature you control enters, draw a card."),
                ("event-with", "Whenever a creature you control deals combat damage to a player, draw a card.", "none"),
                ("event-with", "Whenever you cast a spell with {X} in its mana cost, draw a card.", "Whenever you cast a spell, draw a card."),
                ("event-with", "Whenever you cast a creature spell with mana value 5 or greater, draw a card.", "Whenever you cast a creature spell, draw a card."),
                ("event-with", "Whenever you cast a spell, draw a card.", "none"),
                ("event-with", "Whenever you cast a spell that targets this creature, draw a card.", "Whenever you cast a spell, draw a card."),
                ("your-next", "When this creature enters, draw a card at the beginning of your next upkeep.", "When this creature enters, draw a card at the beginning of the next upkeep."),
                ("your-next", "Draw a card at the beginning of the next turn's upkeep.", "none"),
                ("count-owner", "This creature gets +1/+1 for each other Elf you control.", "This creature gets +1/+1 for each other Elf on the battlefield."),
                ("count-owner", "When this creature enters, it deals X damage to any target, where X is the number of Dragons you control.", "When this creature enters, it deals X damage to any target, where X is the number of Dragons on the battlefield."),
                ("count-owner", "Remove two +1/+1 counters from among artifacts you control: Draw a card.", "none"),
                ("count-owner", "Draw a card for each opponent.", "none"),
                ("event-zone", "Whenever one or more cards leave your graveyard, draw a card.", "Whenever one or more cards leave a graveyard, draw a card."),
                ("event-zone", "Whenever a creature dies, return this card from your graveyard to your hand.", "none"),
                ("cost-tap", "{2}, {T}, Sacrifice an artifact or creature: Draw a card.", "{2}, Sacrifice an artifact or creature: Draw a card."),
                ("cost-tap", "{T}, Pay 1 life: Draw a card.", "Pay 1 life: Draw a card."),
                ("cost-tap", "{T}: Draw a card.", "{0}: Draw a card."),
                ("cost-tap", "{T}: Add {G}.", "none"),
                ("cost-tap", "{1}, {T}, Sacrifice this artifact: Draw a card.", "none"),
                ("cost-tap", "{T}: Return this creature and another target creature to their owners' hands.", "none"),
                ("cost-tap", "{2}: Draw a card.", "none"),
                ("other", "When this creature enters, return up to one other target creature to its owner's hand.", "When this creature enters, return up to one target creature to its owner's hand."),
                ("other", "{T}: Untap two other target legendary creatures.", "{T}: Untap two target legendary creatures."),
                ("another", "Whenever this creature or another Goblin you control dies, draw a card.", "none"),
                ("another", "Whenever another Goblin you control dies, draw a card.", "Whenever a Goblin you control dies, draw a card."),
                ("event-kind", "Whenever a token you control enters, draw a card.", "Whenever a permanent you control enters, draw a card."),
                ("event-kind", "Whenever one or more tokens you control enter, draw a card.", "Whenever one or more permanents you control enter, draw a card."),
                ("event-kind", "Whenever one or more nontoken creatures you control enter, draw a card.", "none"),
                ("x-toughness", "This creature gets +X/+X until end of turn, where X is the number of creatures you control.", "This creature gets +X/+0 until end of turn, where X is the number of creatures you control."),
                ("x-power", "Target creature gets -X/-X until end of turn.", "Target creature gets -0/-X until end of turn."),
                ("x-toughness", "Target creature gets +X/+0 until end of turn.", "none"),
                ("scope-kind", "Untapped Dragons you control have hexproof.", "Untapped creatures you control have hexproof."),
                ("cond-kind", "When this creature enters, you lose 2 life unless you control another Pirate.", "When this creature enters, you lose 2 life unless you control another permanent."),
                ("cond-kind", "This land enters tapped unless you control two or more basic lands.", "This land enters tapped unless you control two or more lands."),
                ("cond-kind", "At the beginning of the end step, if you control no artifacts, sacrifice this land.", "At the beginning of the end step, if you control no permanents, sacrifice this land."),
                ("cond-kind", "This creature can't attack unless defending player controls an Island.", "This creature can't attack unless defending player controls a permanent."),
                ("cond-kind", "Gain control of target artifact for as long as you control this creature.", "none"),
                ("cond-kind", "If you control another creature, draw a card.", "none"),
                ("own-choice", "You may return two Islands you control to their owner's hand rather than pay this spell's mana cost.", "none"),
                ("own-choice", "As an additional cost to cast this spell, return a land you control to its owner's hand.", "none"),
                ("own-choice", "Return a land you control to its owner's hand: Draw a card.", "none"),
                ("scope-object", "This creature deals damage to target player equal to the number of creatures you control.", "none"),
                ("mana-R", "{T}, Sacrifice another Goblin: Add {B}{R}.", "{T}, Sacrifice another Goblin: Add {B}{G}."),
                ("mana-C", "{T}: Add {C}.", "{T}: Add {G}."),
                ("mana-G", "{T}: Add {G}{G}.", "{T}: Add {G}{U}."),
                ("mana-C", "({T}: Add {C}.)", "none"),
                ("alone", "Exalted (Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.)", "none"),
                ("or-first", "When this creature enters, return a blue or black creature you control to its owner's hand.", "When this creature enters, return a black creature you control to its owner's hand."),
                ("or-second", "When this creature enters, return a blue or black creature you control to its owner's hand.", "When this creature enters, return a blue creature you control to its owner's hand."),
                ("or-second", "Search your library for a creature or basic land card, reveal it, put it into your hand, then shuffle.", "Search your library for a creature card, reveal it, put it into your hand, then shuffle."),
                ("or-first", "Destroy target artifact creature or black creature.", "Destroy target black creature."),
                ("or-second", "Whenever a creature attacks you or a planeswalker you control, draw a card.", "Whenever a creature attacks you, draw a card."),
                ("or-first", "Whenever this creature deals combat damage to a player or planeswalker, draw a card.", "Whenever this creature deals combat damage to a planeswalker, draw a card."),
                ("or-first", "If a red source you control would deal damage to a permanent or player, it deals that much damage plus 1 to that permanent or player instead.", "If a red source you control would deal damage to a player, it deals that much damage plus 1 to that permanent or player instead."),
                ("token-first", "Create a 1/1 white Bird creature token with flying.", "none"),
                ("unless", "This land enters tapped unless you control an Island.", "This land enters tapped."),
                ("trigger-if", "When this creature enters, if it was kicked, draw a card.", "When this creature enters, draw a card."),
                ("activate-limit", "{T}: Draw a card. Activate only once each turn.", "{T}: Draw a card."),
                ("activate-limit", "{T}: Draw a card. Activate only as a sorcery.", "none"),
                ("for-each", "You gain 2 life for each Gate you control.", "You gain 2 life."),
                ("x-one", "Enchanted creature gets +X/+X, where X is the number of creature cards in all graveyards.", "Enchanted creature gets +1/+1."),
                ("or-first", "This creature can't attack or block unless you control seven or more lands.", "This creature can't block unless you control seven or more lands."),
                ("or-second", "This creature can't attack or block unless you control seven or more lands.", "This creature can't attack unless you control seven or more lands."),
                ("or-second", "This creature can't attack or block alone.", "none"),
                ("or2-first", "Whenever a Wolf or Werewolf you control becomes the target of an instant or sorcery spell, scry 1.", "Whenever a Wolf or Werewolf you control becomes the target of a sorcery spell, scry 1."),
                ("or2-second", "Whenever a Wolf or Werewolf you control becomes the target of an instant or sorcery spell, scry 1.", "Whenever a Wolf or Werewolf you control becomes the target of an instant spell, scry 1."),
                ("or2-first", "Whenever you cast an instant or sorcery spell, scry 1.", "none"),
                ("or-first", "Whenever this creature enters or attacks, scry 1.", "Whenever this creature attacks, scry 1."),
                ("or-first", "Whenever you cycle or discard a card, scry 1.", "none"),
                ("or-second", "Whenever this creature blocks or becomes blocked by a creature, scry 1.", "Whenever this creature blocks a creature, scry 1."),
                ("you-control", "Each creature you control with a counter on it has trample.", "Each creature with a counter on it has trample."),
                ("you-control", "Creatures you control can't be blocked this turn.", "Creatures can't be blocked this turn."),
                ("you-control", "Creatures you control get +1/+1.", "Creatures get +1/+1."),
                ("you-control", "When this creature enters, Vehicles you control become artifact creatures until end of turn.", "When this creature enters, Vehicles become artifact creatures until end of turn."),
                ("you-control", "{1}{W}: Another target Vehicle you control becomes an artifact creature until end of turn.", "none"),
                ("you-control", "{2}, {T}: Target Mount you control becomes saddled until end of turn.", "none"),
                ("you-control", "Whenever a creature you control becomes blocked, this enchantment deals 1 damage to any target.", "none"),
                ("you-control", "Up to one target creature you control can't be blocked this turn.", "none"),
                ("step-except", "{1}: This creature becomes a copy of target creature, except it's 7/5 and it has this ability.", "{1}: This creature becomes a copy of target creature, except it's 7/5 and it has reach."),
                ("step-except", "This creature becomes a copy of target creature, except it's 1/4 and has \"This creature can't be blocked.\"", "This creature becomes a copy of target creature, except it's 1/4 and has reach."),
                ("or-second", "Exile up to one target artifact, non-Aura enchantment, or land.", "Exile up to one target artifact or land."),
                ("or-second", "This creature deals 1 damage to target player or planeswalker.", "This creature deals 1 damage to target player."),
                ("later", "Exile target creature. At the beginning of the next end step, return that card to the battlefield under its owner's control.", "Exile target creature. Return that card to the battlefield under its owner's control."),
                ("later", "Exile target creature. Return that card to the battlefield under its owner's control at the beginning of the next end step.", "Exile target creature. Return that card to the battlefield under its owner's control."),
                ("later", "Draw a card at the beginning of the next turn's upkeep.", "Draw a card."),
                ("later", "At the beginning of your upkeep, scry 1.", "none"),
                ("alone", "Whenever a creature you control attacks alone, scry 1.", "Whenever a creature you control attacks, scry 1."),
                ("alone", "This creature can't attack or block alone.", "none"),
                ("or-second", "Target attacking Wolf or Werewolf gains indestructible until end of turn.", "Target attacking Wolf gains indestructible until end of turn."),
                ("or-first", "Whenever this creature becomes the target of a spell or ability an opponent controls, draw a card.", "Whenever this creature becomes the target of an ability an opponent controls, draw a card."),
                ("or-second", "Whenever this creature becomes the target of a spell or ability an opponent controls, draw a card.", "Whenever this creature becomes the target of a spell an opponent controls, draw a card."),
                ("effect-if", "Whenever this creature attacks, you may pay {1}{U}. When you do, tap target creature an opponent controls.", "Whenever this creature attacks, you may pay {1}{U}. Tap target creature an opponent controls."),
                ("event-kind", "Whenever another nontoken creature you control dies, scry 1.", "none"),
                ("nontoken", "Whenever another nontoken creature you control dies, scry 1.", "Whenever another creature you control dies, scry 1."),
                ("event-kind", "Whenever an artifact you control enters, scry 1.", "Whenever a permanent you control enters, scry 1."),
                ("event-kind", "Whenever another Zombie dies, scry 1.", "Whenever another creature dies, scry 1."),
                ("event-kind", "Whenever you cast an instant or sorcery spell, scry 1.", "Whenever you cast a spell, scry 1."),
                ("event-kind", "Whenever a creature you control attacks, scry 1.", "none"),
                ("event-with", "Whenever another creature you control with power 2 or less enters, scry 1.", "Whenever another creature you control enters, scry 1."),
                ("event-player", "Whenever a creature you control with power 4 or greater enters, scry 1.", "Whenever a creature with power 4 or greater enters, scry 1."),
                ("event-player", "Whenever a creature you control attacks, scry 1.", "none"),
                ("cost-tap", "{2}, {T}, Discard a card: Draw two cards.", "{2}, Discard a card: Draw two cards."),
                ("cost-tap", "{T}: Scry 1.", "{0}: Scry 1."),
                ("cost-tap", "Mantle — {1}, {T}: Add {G}{G}.", "Mantle — {1}: Add {G}{G}."),
                ("cost-tap", "{T}, Sacrifice this artifact: Draw a card.", "none"),
                ("cost-tap", "{T}, Sacrifice two lands and this artifact: Draw a card.", "none"),
                ("cost-tap", "{3}, {T} or {G}, {T}: Scry 1.", "none"),
                ("cost-tap", "{3}, {T}: Tap target creature, then return this artifact to its owner's hand.", "none"),
                ("event-attacker", "Whenever a creature you control attacks, scry 1.", "Whenever a creature attacks, scry 1."),
                ("event-kind", "−8: You get an emblem with \"Whenever you cast an instant or sorcery spell, draw two cards.\"", "−8: You get an emblem with \"Whenever you cast a spell, draw two cards.\""),
                ("event-player", "When this creature enters, until end of turn, whenever a creature an opponent controls dies, scry 1.", "When this creature enters, until end of turn, whenever a creature dies, scry 1."),
                ("event-player", "Whenever chaos ensues, Dragons you control gain haste until end of turn.", "none"),
                ("event-attacker", "Whenever this creature attacks while you control a creature with power 4 or greater, scry 1.", "none"),
                ("nontoken", "Whenever you sacrifice a nontoken permanent, scry 1.", "Whenever you sacrifice a permanent, scry 1."),
                ("event-kind", "Whenever an enchanted creature dies, scry 1.", "Whenever a creature dies, scry 1."),
                ("event-kind", "Whenever enchanted creature dies, scry 1.", "none"),
                ("event-kind", "Whenever an Aura or Equipment you control enters, scry 1.", "Whenever a permanent you control enters, scry 1."),
                ("event-attacker", "Whenever this creature attacks while you control an artifact, scry 1.", "none"),
                ("one-earlier", "Whenever an opponent casts their second spell each turn, scry 1.", "Whenever an opponent casts their first spell each turn, scry 1."),
                ("trigger-if", "At the beginning of your upkeep, if you control a nonblack, nonland permanent, scry 1.", "At the beginning of your upkeep, scry 1."),
                ("or-second", "Whenever you cycle or discard a card, scry 1.", "Whenever you cycle a card, scry 1."),
                ("or-second", "Destroy target artifact, creature, or enchantment.", "Destroy target artifact or enchantment."),
                ("or-first", "This creature deals 1 damage to target attacking or blocking creature.", "This creature deals 1 damage to target blocking creature."),
                ("step-keyword", "Target creature gets +1/+1 and gains trample until end of turn. (It can deal excess damage.)", "Target creature gets +1/+1 until end of turn."),
                ("step-keyword", "{2}{U}: Until end of turn, target noncreature artifact you control becomes an artifact creature and gains flying.", "{2}{U}: Until end of turn, target noncreature artifact you control becomes an artifact creature."),
                ("step-and", "{2}{U}: Until end of turn, target noncreature artifact you control becomes an artifact creature and gains flying.", "none"),
                ("step-sentence2", "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn.", "Gain control of target creature until end of turn. Untap that creature."),
                ("step-first", "Target creature gains deathtouch and indestructible until end of turn.", "Target creature gains indestructible until end of turn."),
                ("step-and", "Sacrifice this creature: You gain 3 life and draw a card.", "Sacrifice this creature: You gain 3 life."),
                ("step-sentence1", "Destroy target creature. Scry 1. (Look at the top card of your library.)", "Destroy target creature."),
                ("step-sentence1", "Destroy target creature. Destroy target land.", "none"),
                ("step-later1", "Return all creatures to their owners' hands. You have no maximum hand size for the rest of the game.", "Return all creatures to their owners' hands."),
                ("step-later1", "Destroy target creature. It can't be regenerated.", "Destroy target creature."),
                ("step-later2", "Exile target creature. Return it at the beginning of the next end step. If that player doesn't, they lose 5 life.", "Exile target creature. Return it at the beginning of the next end step."),
                ("step-later1", "Destroy target creature. Scry 1.", "none"),
                ("step-later1", "Look at the top four cards of your library. You may reveal a creature card from among them and put it into your hand. Put the rest on the bottom of your library in any order.", "none"),
                ("step-later1", "{T}: Untap target land. Activate only as a sorcery.", "none"),
                ("step-list1", "When this creature enters, draw a card, then discard a card.", "When this creature enters, discard a card."),
                ("scope-player", "Your opponents can't cast spells during your turn.", "Players can't cast spells during your turn."),
                ("scope-player", "At the beginning of each opponent's upkeep, this artifact deals 1 damage to that player.", "At the beginning of each player's upkeep, this artifact deals 1 damage to that player."),
                ("scope-player", "When this creature enters, target creature an opponent controls can't block this turn.", "none"),
                ("or-third", "Destroy target artifact, creature, or enchantment.", "Destroy target artifact or creature."),
                ("or-second", "Whenever you cast an artifact or instant spell, scry 1.", "Whenever you cast an artifact spell, scry 1.")):
            got = limit(name, text)
            expect(name, text[:60], got if got == left else f"WRONG: {got}", left, absent=("WRONG",))
        walker = {"name": "Ajani Vengeant", "type_line": "Legendary Planeswalker — Ajani"}
        expect("copy", "a planeswalker names itself with its subtype", twin.rename("−2: Ajani deals 3 damage. Put a counter on each Ajani you control.", walker), "ZqAjani Vengeant deals", "each Ajani you")
        expect("copy", "a longer name of another card stays", twin.rename("Kookus fights a creature named Keeper of Kookus or a creature named Kookus.", {"name": "Kookus", "type_line": "Creature"}), "ZqKookus fights", "named Keeper of Kookus", "named ZqKookus")
        expect("copy", "also with a counter, its loyalty and an earlier entry", twin.rename("Put a loyalty counter on Ajani.\nX is Ajani's loyalty.\nIf Ajani entered this turn, draw an Ajani card.", walker),
               "counter on ZqAjani Vengeant.", "is ZqAjani Vengeant's loyalty", "If ZqAjani Vengeant entered", "an Ajani card", absent=("ZqZq",))
        kirk = {"name": "Captain James T. Kirk", "type_line": "Legendary Creature — Human Officer"}
        expect("copy", "a name without its middle is written in full", twin.rename("When Captain Kirk enters, Captain James T. Kirk deals 1 damage to each other Captain you control.", kirk),
               "When ZqCaptain James T. Kirk enters, ZqCaptain James T. Kirk deals", absent=("ZqZq", "Kirk Kirk"))
        cult = {"name": "Dragon Cultist", "type_line": "Legendary Enchantment — Background"}
        expect("copy", "a creature type that is a word of the name stays", twin.rename("Dragon enters. Create a 4/4 red Dragon creature token with flying.", cult), "ZqDragon enters", "red Dragon creature token")
        expect("copy", "Compleated becomes a keyword that needs no Phyrexian mana", twin.rename("Compleated ({G/W/P} can be paid with {G}, {W}, or 2 life.)\n+1: Put a card exiled with Ajani into your hand.", walker),
               "Vigilance", "exiled with ZqAjani Vengeant into", absent=("Compleated",))
        bard = {"name": "The Wandering Minstrel", "type_line": "Legendary Creature — Human Bard"}
        expect("copy", "the title of an ability stays", twin.rename("The Minstrel's Ballad — At the beginning of combat on your turn, draw a card.", bard), "The Minstrel's Ballad — At", absent=("Zq",))
        keep = {"name": "Rohgahh of Kher Keep", "type_line": "Legendary Creature — Kobold"}
        expect("copy", "a part of the name of another card stays", twin.rename("Creatures you control named Kobolds of Kher Keep get +2/+2.", keep), "named Kobolds of Kher Keep get", absent=("Zq",))
        king = {"name": "King Darien XLVIII", "type_line": "Legendary Creature — Human Soldier"}
        expect("copy", "a name with a number is written in full", twin.rename("Put a counter on King Darien.\nSacrifice King Darien XLVIII: Draw a card.", king), "on ZqKing Darien XLVIII.", "Sacrifice ZqKing Darien XLVIII:", absent=("XLVIII XLVIII",))
        expect("copy", "the copy has no hybrid cost, so its explanation goes", twin.rename("({U/R} can be paid with either {U} or {R}.)\nDraw a card.", {"name": "X", "type_line": "Instant"}), "Draw a card.", absent=("can be paid",))
        expect("copy", "a hybrid cost becomes each plain cost", " ".join(twin.plain_costs({"mana_cost": "{X}{G/U}{G/U}"})), "{G}{G}{X} {U}{U}{X} {G}{U}{X}")
        expect("copy", "five symbols such as {2/W} can be paid with one mana of each color", " ".join(twin.plain_costs({"mana_cost": "{2/W}{2/U}{2/B}{2/R}{2/G}"})), "{B}{G}{R}{U}{W}")
        expect("targets", "one more target than the printed number", " / ".join(left for key, left in twin.amounts("Tap up to two target creatures.") if key == "targets"), "Tap up to three target creatures.")
        expect("prevent", "a shield that prevents one more damage", " / ".join(left for key, left in twin.amounts("{R}: Prevent the next 1 damage that would be dealt to this creature this turn.") if key == "prevent"),
               "Prevent the next 2 damage")
        for key, name, text, left in (
                ("search-kind", "a search without the kind of the card", "Search your library for a basic land card, reveal it, put it into your hand, then shuffle.", "Search your library for a card, reveal it, put it into your hand, then shuffle."),
                ("search-basic", "a search without the word basic", "Search your library for a basic Island card, put it onto the battlefield, then shuffle.", "Search your library for an Island card, put it onto the battlefield, then shuffle."),
                ("search-kind", "a search for up to two cards of a kind", "Search your library for up to two basic land cards, reveal them, put them into your hand, then shuffle.", "Search your library for up to two cards, reveal them, put them into your hand, then shuffle."),
                ("search-kind", "a search for any card has no kind", "Search your library for a card, put it into your hand, then shuffle.", "none")):
            expect(key, name, " / ".join(new for found, new in twin.searches(text) if found == key) or "none", left)

        # the folder for temporary files comes from host.json, unless TMPDIR is set
        settings, keep = temp / "host.json", os.environ.pop("TMPDIR", None)
        for name, text, had, wanted in (("the host names a folder", {"tmp": str(temp / "short")}, None, str(temp / "short")), ("the host names none", {}, None, "None"),
                                        ("a TMPDIR that is set stays", {"tmp": str(temp / "short")}, str(temp), str(temp))):
            settings.write_text(json.dumps(text))
            os.environ.pop("TMPDIR", None)
            if had:
                os.environ["TMPDIR"] = had
            engine.temporary_files(settings)
            found = str(os.environ.get("TMPDIR"))
            expect("tmp", name, found if found == wanted else f"WRONG: {found}", wanted, absent=("WRONG",))
        os.environ.pop("TMPDIR", None)
        if keep:
            os.environ["TMPDIR"] = keep

        # words without an answer of the engine: the facts must show them
        loader = importlib.machinery.SourceFileLoader("scn_module", str(KIT / "scn"))
        tool = importlib.util.module_from_spec(importlib.util.spec_from_loader("scn_module", loader))
        loader.exec_module(tool)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            tool.helper(["Elf"])
        expect("helper", "a creature type comes before a part of a word", str(bool(re.search(r"— [\w ]*\bElf\b", out.getvalue().split(":")[0]))), "True")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            tool.form(["C6-spare", "land"])
        expect("form", "a finding and a word find an entry", str("C6-spare" in out.getvalue()), "True")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            tool.form(["no such words at all"])
        expect("form", "words that no entry has", out.getvalue()[:12], "no form has ")
        expect("form", "the nearest entry has the words of the card", str("Panoptic Mirror" in (tool.near("{X}, {T}: You may exile an instant or sorcery card with mana value X from your hand.") or [""])[0]), "True")
        expect("form", "a card without a special wording gets no entry", str(len(tool.near("Flying"))), "0")
        old, points = {"p2:limit:trigger-owner": "why", "p1:limit:tap-cost": "why"}, ["p1:limit:cost-tap", "p2:limit:event-attacker", "p2:limit:event-kind"]
        expect("L8-skip", "a skip of an older kit takes the present names", " ".join(sorted(tool.renamed(old, points))), "p1:limit:cost-tap p2:limit:event-attacker")
        expect("L8-skip", "an old name without a point stays, and the check reports it", " ".join(tool.renamed(old, ["p2:limit:event-kind"])), "p2:limit:trigger-owner p1:limit:tap-cost")
        expect("numbers", "a reminder paragraph has no number", " / ".join(a for a, _ in tool.numbered_text(["({T}: Add {U}.)", "This land enters tapped.", "{U}, {T}: Draw a card."])), "reminder  / printed 1 / printed 2")
        from mtg_compliance.messages import TypedValue
        row = lambda kind, ordered, *names: TypedValue("list", (tuple(TypedValue(kind, n) for n in names), ordered))
        for what, a, b, wanted in (
                ("the library in another order", row("object", True, "x", "y"), row("object", True, "y", "x"), "False"),
                ("the library in the same order", row("object", True, "x", "y"), row("object", True, "x", "y"), "True"),
                ("the battlefield in another order", row("object", False, "x", "y"), row("object", False, "y", "x"), "True"),
                ("subtypes in another order", row("string", True, "Elf", "Druid"), row("string", True, "Druid", "Elf"), "True"),
                ("another subtype", row("string", True, "Elf", "Druid"), row("string", True, "Elf", "Bard"), "False")):
            expect("order", what, str(tool.E_equal(a, b)), wanted)
        look = {"name": "X", "type_line": "Sorcery", "oracle_text": "Look at the top two cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order."}
        pile = 'state {\n zone A.library bottom_to_top { card oracle "1" as $third; card oracle "2" as $second; card oracle "3" as $first; }\n}\nactions {\n A cast $card;\n}'
        join = {"name": "Y", "type_line": "Creature", "oracle_text": "Whenever this creature attacks, create a 1/1 white Soldier creature token that's tapped and attacking."}
        thopter = {"name": "Z", "type_line": "Instant", "oracle_text": "Create two 1/1 colorless Thopter artifact creature tokens with flying."}
        fight = "actions {\n A attack [$card] at B hold;\n}"
        for what, row, script, facts, wanted in (
                ("the rest may still be on top", look, pile, "$first.zone = A.hand;\n$second.zone = A.library;", "C7-bottom"),
                ("a card from below was drawn", look, pile, "$first.zone = A.hand;\n$third.zone = A.hand;", "none"),
                ("the order of the library is stated", look, pile, "A.library.objects = [$second, $third];", "none"),
                ("a reminder text says bottom", {**look, "oracle_text": "Draw a card. (Put the rest on the bottom of your library.)"}, pile, "$first.zone = A.hand;", "none"),
                ("only the declared attacker is tapped", join, fight, "$card.tapped = true;", "C8-tapped"),
                ("the token is tapped", join, fight, "$card.tapped = true;\n$created_token_1.tapped = true;\n$created_token_1.colors = [white];\n$created_token_1.subtypes = [\"Soldier\"];", "none"),
                ("no fact says what the token is", thopter, fight, "$created_token_1.power = 1;", "C9-token"),
                ("the color of the token is missing", thopter, fight, "$created_token_1.card_types = [\"Artifact\", \"Creature\"];\n$created_token_1.subtypes = [\"Thopter\"];", "C9-token"),
                ("all of the token is stated", thopter, fight, "$created_token_1.colors = [];\n$created_token_1.card_types = [\"Artifact\", \"Creature\"];\n$created_token_1.subtypes = [\"Thopter\"];", "none"),
                ("a token with changeling", {**thopter, "oracle_text": "Create a 1/1 colorless Shapeshifter creature token with changeling."}, fight, "$created_token_1.colors = [];", "none")):
            expect("silent", what, " ".join(c for c, _ in tool.silent(row, [(script, facts)])) or "none", wanted, absent=() if wanted != "none" else ("C7", "C8", "C9"))

        # two agents in one task
        box = new(*both).example()
        runs = [subprocess.Popen([sys.executable, str(KIT / "scn"), "--task", str(box.dir), "run", x], stdout=subprocess.DEVNULL) for x in (E1, E2, ILL, E1)]
        for r in runs:
            r.wait()
        rows = (box.dir / "runs.jsonl").read_text().splitlines()
        expect("log", "four runs at the same time keep the log whole", box.scn("status") + f"{sum('"e":"run"' in x for x in rows)} runs", "T900:", "4 runs", absent=("edited by hand",))
    print(f"{sum(results)} of {len(results)} tests passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
