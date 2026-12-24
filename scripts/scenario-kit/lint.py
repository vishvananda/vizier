"""Lint rules for a card's cases and its proof row. Each finding is (rule, message)."""
from hashlib import sha256
import json
import re

import engine as E

IDENTITY = re.compile(r"\.(?:definition|name|colors|supertypes|card_types|subtypes|keywords|abilities|owner|role|face|"
                      r"face_down|orientation|components|unlimited_copies|can_be_commander|identity_epoch|order|visibility)$")
RULE = re.compile(r"\d{3}(?:\.\d+[a-z]?)?")


def rule_exists(kit, number):
    text = kit["rules"]
    return bool(re.search(r"(?m)^%s[. ]" % re.escape(number), text))


def free_mana(case, raw):
    """Players who cast or activate without a `mana` line: the engine then pays for them"""
    payers = {E.words(a)[0] for a in E.actions(case.input_document) if len(a.head) > 1 and E.words(a)[1] in ("cast", "activate", "begin_cast")}
    return sorted(payers - set(re.findall(r"\bmana\s+([A-Z]\w*)\s*=", raw)))


def lint_case(kit, card, case, path):
    raw = path.read_text()
    out = []
    say = lambda rule, text: out.append((rule, f"{case.case_id}: {text}"))  # noqa: E731
    oid, code, slug = card["oracle_id"], card["set"], card["slug"]
    if not re.search(r"^\s*compliance\s*=\s*5\s*;", raw, re.M):
        say("L1-version", "use `compliance = 5;` and Oracle IDs")
    if f'oracle "{oid}"' not in raw:
        say("L1-identity", "the script does not name the card by its Oracle ID")
    if lost := sorted(set(re.findall(r'oracle "([0-9a-f-]{36})"', raw)) - kit["names"].keys()):
        say("L1-card", f"this kit does not have the card {', '.join(lost)}. `scn like` also shows such cards. Take one from `scn helper`")
    if case.case_id != f"set.{code}.{path.stem}" or path.parent.name != code or not (path.stem == slug or path.stem.startswith(slug + "-")):
        say("L2-name", f"the file is cases/sets/{code}/{slug}[-WHAT].mtg and the id is set.{code}.<file name>")
    if kit["taken"].get(case.case_id, sha256(case.source).hexdigest()) != sha256(case.source).hexdigest():
        say("L2-taken", "the corpus has another case with this id or file name")    # the same text is a landed card that gets one more case
    if f"set:{code}" not in case.tags:
        say("L2-tag", f'tags must have "set:{code}"')
    covers = case.input_document.header.get("covers", ())
    wrong = [str(n) for n in covers if not rule_exists(kit, str(n))]
    if wrong or not covers:
        say("L3-covers", f"no such rule: {', '.join(wrong)}" if wrong else "covers is empty")
    acts = E.actions(case.input_document)
    for player in free_mana(case, raw):
        say("L4-mana", f"player {player} casts or activates, but `mana {player} = {{ ... }};` is missing. Without it the mana is free")
    expected = case.expected_document
    names = [E.fact_name(p) for p in expected.final_assertions]
    if expected.result is E.ExpectedResult.ILLEGAL:
        if names:
            say("L5-illegal", "an illegal case has no facts")
    elif not [n for n in names if not IDENTITY.search(n)]:
        say("L5-facts", "the .check has no fact about the game, only about identity")
    if not acts:
        say("L5-actions", "the script has no action")
    return out


def lint_proof(kit, card, row, cases):
    out = []
    if row is None:
        return [("L6-proof", "no row in proof.jsonl")]
    if len((row.get("ast") or "").split()) < 5:
        out.append(("L6-ast", "`ast` must say in one sentence that you compared the AST with the printed text"))
    listed, pairs = row.get("cases") or {}, row.get("partner") or {}
    if not isinstance(listed, dict) or not isinstance(pairs, dict) or not all(isinstance(v, str) for v in (*listed.values(), *pairs.values())):
        return out + [("L6-form", 'the row has another form: `"cases": {"set.X.name": "one sentence with a rule number"}, "partner": {"set.X.illegal-case": "set.X.legal-case"}`, two maps beside each other with plain texts')]
    if set(listed) != set(cases):
        out.append(("L6-cases", f"`cases` lists {sorted(listed)}, the files are {sorted(cases)}"))
    for name, text in listed.items():
        numbers = RULE.findall(text or "")
        if not any(rule_exists(kit, n) for n in numbers if "." in n):
            out.append(("L6-rule", f"{name}: say what the case proves and cite a rule number"))
    for name, case in cases.items():
        if case.expected_document.result is E.ExpectedResult.ILLEGAL:
            partner = pairs.get(name)
            if partner not in cases or cases[partner].expected_document.result is E.ExpectedResult.ILLEGAL:
                out.append(("L7-partner", f"{name}: `partner` must name a legal case of this card"))
                continue
            size = distance(case.input_document, cases[partner].input_document)
            if size > 3:
                out.append(("L7-partner", f"{name}: differs from {partner} in {size} statements. Change one fact only (3 statements at most)"))
    return out


def distance(a, b):
    """Statements of state and actions that are in one script and not in the other."""
    import collections
    count = lambda d: collections.Counter(E.text_of(c) for s in d.statements if s.children is not None for c in s.children)  # noqa: E731
    x, y = count(a), count(b)
    return max(sum((x - y).values()), sum((y - x).values()))


def read_proof(path):
    rows = {}
    if path.exists():
        for n, line in enumerate(path.read_text().splitlines(), 1):
            if line.strip():
                try:
                    row = json.loads(line)
                except json.JSONDecodeError as error:
                    raise SystemExit(f"proof.jsonl line {n}: {error}")
                rows[row.get("card")] = row
    return rows
