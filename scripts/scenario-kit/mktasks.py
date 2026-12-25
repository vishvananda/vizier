#!/usr/bin/env python3
"""mktasks.py KIT TREE REVIEW.tsv CARDS [--first N] [--weak old-weak.jsonl [--levels L,L]] [--any] -- choose the next cards of this host and cut tasks.

KIT      name of the coming kit, for example K02. Writes KIT-tasks.json for mkkit.py
TREE     the lowering tree of the batch (support records, verified cards, cases)
REVIEW   card-review.tsv of the batch: admitted cards that are not verified
CARDS    how many cards, for example 360. A task has 12 cards of one kind
--first  number of the first task. The default is the next free number
--weak   take the weak old cards of this file in place of new cards
--levels which levels of that file. The default is card,refusal-only; the others are part and refusal-unclear
--any    take also cards without a support record, for a list that names them on purpose

host.json says which half of the Oracle IDs this host owns and the letter of its tasks. A card that is in a task of this folder is not
taken again. Order: mechanics without a scenario first, then cards that share a shape, then the rest.
"""
import argparse
import collections
import csv
import json
import os
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
MAIN = Path(__file__).resolve().parents[2]
HERE = Path(os.environ.get("SCN_HOME") or MAIN / "target/oracle-batches/scenarios") / "kit"
HOST = json.loads((HERE / "host.json").read_text())
SOURCES = Path(os.path.expanduser(HOST["sources"])) if HOST.get("sources") else MAIN / "target/oracle-batches/grammar-0250/ordinary-sources.jsonl"
SIZE = 12
KEYWORDS = {"flying", "vigilance", "trample", "haste", "reach", "deathtouch", "lifelink", "menace", "defender", "flash", "first strike", "double strike", "hexproof", "indestructible"}


def texts(row):
    return [f.get("oracle_text") or "" for f in row.get("card_faces") or [row]]


def paragraphs(row):
    return [re.sub(r"\([^()]*\)", "", p).strip() for t in texts(row) for p in t.split("\n") if re.sub(r"\([^()]*\)", "", p).strip()]


def shape(para, name):
    """The paragraph without names, numbers, colors and counts: cards with the same shape need the same kind of script."""
    text = para.replace(name, "~").replace(name.split(",")[0], "~").lower()
    text = re.sub(r"\{[^}]*\}", "{}", text)
    text = re.sub(r"\b(white|blue|black|red|green)\b", "COLOR", text)
    return re.sub(r"\b(\d+|x|one|two|three|four|five|six|seven)\b|[+-]\d+/[+-]\d+", "N", text)


def kind(row):
    if row.get("card_faces"):
        return "faces"
    paras, line = paragraphs(row), row["type_line"]
    if any("•" in p for p in paras):
        return "modal"
    if "Instant" in line or "Sorcery" in line:
        return "spell-target" if "target" in " ".join(paras) else "spell"
    if "Aura" in line or "Equipment" in line or "Vehicle" in line:
        return "attached"
    if "Planeswalker" in line or "Saga" in line or "Class" in line or "Battle" in line:
        return "chapters"
    kinds = collections.Counter("trigger" if re.match(r"(?i)(.* — )?(when|whenever|at) ", p) else "activated" if re.search(r"^[^\"]*(\{[^}]*\}|sacrifice[^.]*|tap [^.]*|discard[^.]*): ", p, re.I)
                                else "keyword" if all(w.strip().lower() in KEYWORDS for w in p.split(",")) else "static" for p in paras)
    real = [k for k in ("trigger", "activated", "static") if kinds[k]]
    return ("+".join(real) or "keyword") + ("" if sum(kinds.values()) == 1 else "-2" if sum(kinds.values()) == 2 else "-3")


def mechanics(row):
    """Named keywords of the card, and the ability words."""
    return {k.lower() for k in row.get("keywords") or ()} - KEYWORDS


def main():
    a = argparse.ArgumentParser()
    a.add_argument("kit"), a.add_argument("tree", type=Path), a.add_argument("review", type=Path), a.add_argument("cards", type=int)
    a.add_argument("--first", type=int), a.add_argument("--weak", type=Path), a.add_argument("--levels", default="card,refusal-only")
    a.add_argument("--any", action="store_true")
    a = a.parse_args()
    half, letter = set(HOST["half"]), HOST["task_prefix"]
    sources = {r["oracle_id"]: r for r in map(json.loads, open(SOURCES))}
    verified = {r["oracle_id"]: r for r in map(json.loads, open(a.tree / "fixtures/cards/supported-playtest.jsonl"))}
    used, last = set(), 0
    for path in [*(HERE.parent / "task").glob("*/task.json"), *HERE.glob("*-tasks.json")]:
        data = json.loads(path.read_text())
        for name, ids in ({path.parent.name: data["cards"]} if "cards" in data else data).items():
            used |= set(ids)
            if re.fullmatch(letter + r"\d+", name):
                last = max(last, int(name[1:]))
    records = {p[:-5] for _, _, files in os.walk(a.tree / "fixtures/card-support") for p in files if p.endswith(".json")}
    if a.weak:
        pool = [r["card"] for r in map(json.loads, open(a.weak)) if r["level"] in a.levels.split(",")]
        rows = {o: verified[o] for o in pool if o in verified}
    else:
        rows = {r["oracle_id"]: sources[r["oracle_id"]] for r in csv.DictReader(open(a.review), delimiter="\t") if r["oracle_id"] not in verified}
    ready = {o: r for o, r in rows.items() if o[0] in half and o not in used and (a.any or o in records)}
    known = collections.Counter(m for r in verified.values() for m in mechanics(r))
    new = {o: min((known[m] for m in mechanics(r)), default=99) for o, r in ready.items()}
    shapes = collections.Counter(tuple(sorted(shape(p, r["name"]) for p in paragraphs(r))) for r in ready.values())
    group = {o: shapes[tuple(sorted(shape(p, r["name"]) for p in paragraphs(r)))] for o, r in ready.items()}

    def order(o):
        r = ready[o]
        return (0 if new[o] < 3 else 1 if group[o] > 2 else 2, -group[o], sorted(mechanics(r))[:1], sorted(shape(p, r["name"]) for p in paragraphs(r))[:1], o)

    kinds = collections.defaultdict(list)
    for o in sorted(ready, key=order)[:a.cards]:
        kinds[kind(ready[o])].append(o)
    tasks, rest = [], []
    for k, ids in sorted(kinds.items()):
        ids.sort(key=lambda o: (sorted(mechanics(ready[o]))[:1], sorted(shape(p, ready[o]["name"]) for p in paragraphs(ready[o]))[:1], o))
        full = len(ids) - len(ids) % SIZE
        tasks += [(k, ids[i:i + SIZE]) for i in range(0, full, SIZE)]
        rest += ids[full:]
    tasks += [("mixed", rest[i:i + SIZE]) for i in range(0, len(rest), SIZE)]
    first = a.first or last + 1
    out = {f"{letter}{first + i:03}": ids for i, (_, ids) in enumerate(tasks)}
    target = HERE / f"{a.kit}-tasks.json"
    if target.exists():
        raise SystemExit(f"{target} exists")
    target.write_text(json.dumps(out, indent=1) + "\n")
    print(f"host {HOST['name']}: {len(ready)} cards ready, {sum(v < 3 for v in new.values())} with a mechanic that fewer than 3 verified cards have, "
          f"{sum(v > 2 for v in group.values())} in groups of one shape")
    for name, (k, ids) in zip(out, tasks):
        print(f"  {name} {k:<22} " + "; ".join(ready[o]["name"] for o in ids[:4]) + (" ..." if len(ids) > 4 else ""))
    print(f"wrote {target}")


if __name__ == "__main__":
    main()
