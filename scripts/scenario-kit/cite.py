#!/usr/bin/env python3
"""cite.py TREE --passed DIR [--write] [--ask FILE [--limit N]] -- name the foundation cases that prove what a verified card does. No Cargo.

The verified gate wants a foundation case for each verified card: the shared mechanic has a proof that does not depend on this card.
A foundation case is named for a card only for an operative node (an action, change, event, keyword, cost or static rule) that both have,
only when the case passed on both boundaries, and only when a reader judged that this case proves this node (`cited-nodes.tsv`).

The step proposes the pairs of case and node that a reader has not judged yet. It proposes a pair for one of two reasons:

- reviewed use: at least three verified cards name the case, and at least nine of ten of them have the node;
- its own rules: the actions of the case name a card with the node, and the case covers the rule of that node. The rule of a keyword
  or keyword action is its own number in 701 or 702. For another node it is a rule that cases with the node cover eight times as often.

An illegal case is proposed only for the second reason, for a keyword or keyword action. For a rule that forbids something, add
the refused move to `cited-nodes.tsv` by hand after reading it. Names and texts are not compared.
A proposal is not a proof: in two blind samples 77 and 86 of 100 proposals were right. So only judged pairs are written.
The reader follows `citation-brief.md`: a case that passes with the feature ignored is `weak`, and a weak pair is not used.

--passed DIR   the folder with native.json and player.json of the corpus run of this tree
--ask FILE     write the open pairs for a reader, with the cards, state, actions and facts of each case
--write        write the choice into the support records of verified cards that name no foundation case
"""
import argparse
import collections
import gzip
import json
import math
from pathlib import Path
import re
import sys

COVERS = re.compile(r"covers = \[([^\]]*)\]")
ALIAS = re.compile(r'oracle "([0-9a-f-]{36})" as (\$\w+)')
ORACLE = re.compile(r'oracle "([0-9a-f-]{36})"')
# Nodes that say how a text is built, not what it does.
PLUMBING = {"Constant", "WithPresentation", "One", "Target", "Source", "This", "AbilityController", "AllOf", "AnyOf", "CardType", "Effect", "Object",
            "Binding", "Results", "Color", "Subtype", "Supertype", "Not", "Term", "Integer", "You", "Player", "Objects", "Players", "Controller"}


def face_down_as(profile, out):
    """Index the same FaceDownAs characteristics on entry and on a turn in place."""
    match profile:
        case {"power": {"kind": "Constant", "args": int(power)},
              "toughness": {"kind": "Constant", "args": int(toughness)},
              "artifact": bool(artifact), "creature_type": subtype} if subtype is None or isinstance(subtype, str):
            words = [f"{power}/{toughness}", subtype, "artifact" if artifact else None, "creature"]
            out.add(("face_down_as", " ".join(word for word in words if word)))


def nodes(value, parent, out):
    """(field, kind) of each node in a tree. A field that only wraps (`args`) takes the name of the field above it."""
    if isinstance(value, dict):
        kind = value.get("kind")
        args = value.get("args")
        # Only the profile is shared. Keep the two operations distinct.
        if kind == "TurnFaceDownAs" and isinstance(args, dict):
            face_down_as(args.get("as_creature"), out)
        if parent == "states" and "FaceDownAs" in value:
            face_down_as(value["FaceDownAs"], out)
        if kind == "Move" and isinstance(args, dict) and "destination" in args:    # a move is known by where it goes
            goal = args["destination"]
            out.add((parent, "Move to " + (goal if isinstance(goal, str) else goal.get("kind") or next(iter(goal)))))
        elif isinstance(kind, str) and kind not in PLUMBING:
            out.add((parent, kind))
        for key, child in value.items():
            if key == "kind" and isinstance(child, str):
                continue
            if isinstance(child, str) and child[:1].isupper() and key in ("event", "action"):
                out.add((key, child))
            if key == "mechanic" and isinstance(child, str):    # a keyword that is written as a mechanic
                out.add(("keyword", child))
            if key[:1].isupper() and key not in PLUMBING:
                out.add((parent, key))
            nodes(child, parent if key == "args" or key[:1].isupper() else key, out)
    elif isinstance(value, list):
        for child in value:
            if isinstance(child, str) and child[:1].isupper() and parent in ("parts", "keyword", "keywords", "abilities"):
                out.add((parent, child))
            nodes(child, parent, out)


OPERATIVE = {"face_down_as", "operation", "action", "changes", "event", "events", "keyword", "keywords", "parts", "abilities", "ability", "rule", "rules", "static", "effect",
             "replacement", "restriction", "condition", "trigger", "mana", "body", "instructions"}
STRUCTURE = {"CreateContinuousEffect", "GrantKeyword", "GrantAbility", "ModifyEvent", "If", "ObjectMatches", "Compare", "Add", "ZoneChange", "Each", "PayCost",
             "PaymentChosen", "ChooseOne", "PlayerAction", "Scoped", "Move", "Keyword", "Ordinary", "Any", "Rule", "Prohibit", "Mechanic", "DeckRule", "With", "Casting", "Replacement", "Cast", "Object", "Player", "Either",
             "Activated", "Triggered", "Static", "Spell", "Conditional", "Optional", "Sequence", "Mana", "Generic", "Amount", "TapSymbol"}


class Trees:
    def __init__(self, tree):
        self.found = collections.defaultdict(set)
        with gzip.open(tree / "research/snapshots/oracle-faces.jsonl.gz", "rt") as lines:
            for line in lines:
                row = json.loads(line)
                for reading in row["readings"][:1]:
                    for face in reading["card"].get("faces", [reading["card"]]):
                        nodes(face.get("abilities", []), "abilities", self.found[row["identity"]["provider_id"]])
        count = collections.Counter(node for found in self.found.values() for node in found)
        self.weight = {node: math.log(len(self.found) / n) for node, n in count.items()}

    def operative(self, found):
        return {node for node in found if node[0] in OPERATIVE and node[1] not in STRUCTURE}


def covered(path):
    if not path.exists():    # an instance of a template has no file of its own
        return set()
    match = COVERS.search(path.read_text())
    return set(re.findall(r'"([^"]+)"', match[1])) if match else set()


class Citer:
    def __init__(self, tree, have, passed):
        self.tree, self.trees, self.used, self.paths = tree, Trees(tree), {}, {}
        self.verdict = {}
        for line in (Path(__file__).parent / "cited-nodes.tsv").read_text().splitlines()[1:]:
            case, node, answer = line.split("\t")[:3]
            self.verdict[case, node] = answer
        self.cases, self.by_node, self.legal, self.acting = {}, collections.defaultdict(set), {}, {}
        rules = collections.Counter()
        for path in sorted((tree / "compliance/cases/foundation").rglob("*.mtg")):
            text = path.read_text()
            case = re.search(r'^id = "([^"]+)"', text, re.M)[1]
            found = set().union(*(self.trees.found.get(i, set()) for i in set(ORACLE.findall(text)))) if ORACLE.search(text) else set()
            if case not in passed:
                continue
            self.paths[case] = path
            self.cases[case] = (found, covered(path))
            check = path.with_suffix(".check")
            self.legal[case] = check.exists() and check.read_text().lstrip().startswith("legal")
            actions = text[text.index("actions {"):] if "actions {" in text else ""
            self.acting[case] = set().union(set(), *(self.trees.found.get(i, set()) for i, name in ALIAS.findall(text) if re.search(re.escape(name) + r"\b", actions)))
            rules.update(self.cases[case][1])
            for node in self.trees.operative(found):
                self.by_node[node].add(case)
        self.typical = self._typical_rules()
        self._reviewed_use(have)
        self.rule_weight = {rule: math.log(len(self.cases) / n) + 0.1 for rule, n in rules.items()}

    def _typical_rules(self):
        """For each operative node the rules that cases with this node cover far more often than all cases do."""
        with_node, rule_count, pairs, total = collections.Counter(), collections.Counter(), collections.Counter(), 0
        for path in (self.tree / "compliance/cases").rglob("*.mtg"):
            text = path.read_text()
            rules = covered(path)
            found = self.trees.operative(set().union(set(), *(self.trees.found.get(i, set()) for i in set(ORACLE.findall(text)))))
            total += 1
            rule_count.update(rules)
            with_node.update(found)
            pairs.update((node, rule) for node in found for rule in rules)
        typical = collections.defaultdict(set)
        for (node, rule), n in pairs.items():
            if n >= 3 and n * total >= 8 * with_node[node] * rule_count[rule]:
                typical[node].add(rule)
        named = {}
        for number, name in re.findall(r"^(70[12]\.\d+)\. ([A-Z][^\n.]*)$", self._rules_text(), re.M):
            for part in name.split(" and "):
                named[re.sub(r"[^a-z]", "", part.lower())] = number
        self.named = {node: named[key] for node in with_node if (key := re.sub(r"[^a-z]", "", node[1].lower().removeprefix("grant"))) in named}
        return typical

    def _rules_text(self):
        return (self.tree / "research/snapshots/magic-comprehensive-rules-2026-08-07.txt").read_text(encoding="utf-8-sig").replace("\r", "")

    def _reviewed_use(self, have):
        """{case: nodes} from the cards that name the case already."""
        users = collections.defaultdict(list)
        for oracle, (_, _, cases, _) in have.items():
            for case in cases:
                users[case].append(self.trees.operative(self.trees.found.get(oracle, set())))
        for case, lists in users.items():
            if case in self.cases and len(lists) >= 3:
                count = collections.Counter(node for nodes_ in lists for node in nodes_)
                self.used[case] = {node for node, n in count.items() if n >= 0.9 * len(lists)}
                for node in self.used[case]:
                    self.by_node[node].add(case)

    def proves(self, case, wanted):
        """The wanted nodes that this case proves by a reader's word, and those that it may prove."""
        _, covers = self.cases[case]
        maybe = wanted & self.used.get(case, set()) if self.legal[case] else set()
        for node in wanted & self.acting[case]:
            number = self.named.get(node)
            if any(r == number or re.match(re.escape(number) + "[a-z]", r) for r in covers) if number else self.legal[case] and covers & self.typical[node]:
                maybe.add(node)
        sure = {node for node in wanted if self.verdict.get((case, label(node))) == "yes"}
        return sure, {node for node in maybe if (case, label(node)) not in self.verdict}

    def choose(self, oracle, set_cases, asked, limit=2):
        """([(case, proved nodes)], pairs to ask a reader about). A card asks for more pairs only while a node of it has no judged case."""
        found, rules = self.trees.found.get(oracle, set()), set()
        for case in set_cases:
            _, code, name = case.split(".", 2)
            rules |= covered(self.tree / f"compliance/cases/sets/{code}/{name}.mtg")
        weight, result = self.trees.weight, []
        for judged in (True, False):
            open_nodes, chosen = self.trees.operative(found) - {n for _, nodes_ in result for n in nodes_}, []
            while open_nodes and len(chosen) + len(result) < limit:
                best = None
                for case in set().union(*(self.by_node[n] for n in open_nodes)):
                    new = self.proves(case, open_nodes)[0 if judged else 1]
                    if not new:
                        continue
                    has, covers = self.cases[case]
                    score = (3 * sum(weight[n] for n in new) + sum(weight[n] for n in found & has) + 2 * sum(self.rule_weight[r] for r in rules & covers)
                             - 0.5 * sum(weight[n] for n in has - found) + 4 * sum((case, n) in asked for n in new))
                    if best is None or (score, case) > best[0]:
                        best = ((score, case), new)
                if best is None:
                    break
                chosen.append((best[0][1], best[1]))
                open_nodes -= best[1]
            if judged:
                result = chosen
            else:
                asked.update((case, node) for case, nodes_ in chosen for node in nodes_)
        return result


def label(node):
    return f"{node[0]}:{node[1]}"


def ask(citer, pairs, target, tree):
    names = {}
    for path in (tree / "fixtures/cards").rglob("*.jsonl"):
        for line in path.read_text().splitlines():
            row = json.loads(line)
            if "oracle_id" in row:
                names[row["oracle_id"]] = (row.get("name"), row.get("type_line"), row.get("oracle_text") or " // ".join(f.get("oracle_text") or "" for f in row.get("card_faces") or []))
    with target.open("w") as out:
        for index, (case, node) in enumerate(pairs, 1):
            path = citer.paths[case]
            text = path.read_text()
            body = text[text.index("state {"):] if "state {" in text else text
            out.write(f"\n## {index}. feature `{label(node)}` case `{case}`\n")
            for oracle in dict.fromkeys(ORACLE.findall(body)):
                name, kind, words = names.get(oracle, ("?", "", ""))
                body = body.replace(f'card oracle "{oracle}"', f"<{name}>")
                if "Basic Land" not in (kind or ""):
                    out.write(f"- {name} ({kind}): {words!r}\n")
            out.write(f"```\n{body.strip()}\n---\n{path.with_suffix('.check').read_text().strip()}\n```\n")


def records(tree):
    for path in sorted((tree / "fixtures/card-support").glob("*/cards/*/*.json")):
        record = json.loads(path.read_text())
        if record.get("verification_status") == "verified":
            yield path, record


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("tree", type=Path)
    parser.add_argument("--passed", type=Path, required=True)
    parser.add_argument("--ask", type=Path)
    parser.add_argument("--limit", type=int, default=110)
    parser.add_argument("--write", action="store_true")
    options = parser.parse_args()
    have, need = {}, {}
    for path, record in records(options.tree):
        side = have if record.get("foundation_cases") else need
        entry = side.setdefault(record["oracle_id"], [record["name"], set(), set(), []])
        entry[1].update(record["set_cases"])
        entry[2].update(record.get("foundation_cases", []))
        entry[3].append(path)
    passed = None
    for side in ("native", "player"):
        rows = json.loads((options.passed / f"{side}.json").read_text())["cases"]
        good = {row["id"] for row in rows if row.get("passed")}
        passed = good if passed is None else passed & good
    citer, asked, without = Citer(options.tree.resolve(), have, passed), set(), []
    for oracle, (name, cases, _, paths) in sorted(need.items(), key=lambda e: e[1][0]):
        chosen = citer.choose(oracle, cases, asked)
        if not chosen:
            without.append(name)
        elif options.write:
            for path in paths:
                record = json.loads(path.read_text())
                record["foundation_cases"] = sorted(case for case, _ in chosen)
                path.write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n")
    print(f"{len(need)} cards without a foundation case, {len(need) - len(without)} of them have a judged one, {len(asked)} pairs are open")
    print("no judged case:", "; ".join(without[:20]), "..." if len(without) > 20 else "")
    if options.ask:
        ask(citer, sorted(asked, key=lambda p: (p[0], label(p[1])))[: options.limit], options.ask, options.tree)


if __name__ == "__main__":
    main()
