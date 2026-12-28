#!/usr/bin/env python3
"""mkkit.py KIT TREE REVIEW.tsv TASKS.json [CASES.jsonl] [--from TASK] -- build a scenario kit from a finished lowering batch. No Cargo.

KIT          name of the new directory in SCN_HOME/kit, for example K02
TREE         the lowering tree with built tools in target/fast
REVIEW.tsv   card-review.tsv of the same batch (names, sets, catalog hashes)
TASKS.json   {"T001": ["ORACLE_ID", ...], ...}. The group "TEST" holds verified cards for the tests and the examples.
             The cards of all existing tasks and the TEST group of an older file are added, so that `scn renew` can run them
CASES.jsonl  optional cache of the set cases, rows {"id", "mtg", "check"}
--from       leave out the older tasks with a lower number, for example B440. They keep their own kit. The pack has a limit of 8 MiB
SCN_HOME is target/oracle-batches/scenarios of this checkout, or the environment variable of that name. Copy host.example.json to
SCN_HOME/kit/host.json before the first kit. "jobs" in it limits the processes at the same time, 4 by default.
"tmp" names a folder for temporary files, for a host whose /tmp is a RAM disk; without it the host keeps its default. The tool files and the
examples are copied from this directory.
"""
import collections
import csv
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
TOOLS = Path(__file__).resolve().parent    # the tool files, in the repository
MAIN = TOOLS.parents[1]                    # the checkout: sources, records, snapshots
HOME = Path(os.environ.get("SCN_HOME") or MAIN / "target/oracle-batches/scenarios")    # kits, tasks and results, not in Git
HERE = HOME / "kit"
HOST = json.loads((HERE / "host.json").read_text())    # what differs between hosts: see host.example.json
if HOST.get("tmp"):
    os.environ.setdefault("TMPDIR", os.path.expanduser(HOST["tmp"]))
SOURCES = Path(os.path.expanduser(HOST["sources"])) if HOST.get("sources") else MAIN / "target/oracle-batches/grammar-0250/ordinary-sources.jsonl"
GIVES = {r"\bsuspected\b": r"\b[Ss]uspect\b", r"\bfreerunning\b": r"(?m)^Freerunning", r"\bgoaded\b": r"\b[Gg]oad\b", r"\bmonstrous\b": r"\b[Mm]onstrosity",
         r"\brenowned\b": r"(?m)^Renown", r"\bexerted\b": r"\bexert this", r"turned face up": r"(?m)^(?:Morph|Megamorph|Disguise)\b", r"\bforetold\b": r"(?m)^Foretell",
         r"\b[Pp]lott(?:ed|ing)\b": r"(?m)^Plot\b", r"\bsaddled\b": r"(?m)^Saddle\b", r"\bexplores\b": r"\bexplores\b", r"\bspell was warped\b": r"(?m)^Warp\b", r"\bbecomes prepared\b": r"\benters prepared\b",
         r"abilities of cards in your graveyard cost": r"(?m)^\{[12]\}, Exile this card from your graveyard"}    # a word that a card asks for: what a card that gives it prints
CANTRIP = Path(os.path.expanduser(HOST.get("cantrip") or "/nonexistent"))
TOOL = ("scn", "twin.py", "engine.py", "lint.py", "test_scn.py", "answer-forms.md")
HELPERS = 400
POWER_NINE = ("Ancestral Recall", "Black Lotus", "Mox Emerald", "Mox Jet", "Mox Pearl", "Mox Ruby", "Mox Sapphire", "Time Walk", "Timetwister")


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def file_name(name):
    """The corpus writes an apostrophe as a hyphen."""
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def slug(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower().replace("'", "").replace("’", "")).strip("-")


def main():
    first = ""
    if "--from" in sys.argv:
        at = sys.argv.index("--from")
        first = sys.argv[at + 1]
        del sys.argv[at:at + 2]
    kit, tree, review, tasks = HERE / sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]), json.loads(Path(sys.argv[4]).read_text())
    for name, path in [(p.parent.name, p) for p in sorted((HERE.parent / "task").glob("*/task.json"))]:
        if first and (name[0], int(name[1:])) < (first[0], int(first[1:])):
            continue
        tasks.setdefault(name, json.loads(path.read_text())["cards"])
    # A task file of mktasks.py has no TEST group: the newest file that has one gives it.
    for path in sorted(HERE.glob("*-tasks.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        if not tasks.get("TEST"):
            tasks["TEST"] = json.loads(path.read_text()).get("TEST", [])
    kit.mkdir(exist_ok=True)
    for path in kit.rglob("*"):    # a kit that an earlier run left holds read-only copies
        if not path.is_symlink():
            path.chmod(path.stat().st_mode | 0o200)
    for name in TOOL:
        shutil.copy2(TOOLS / name, kit / name)
    shutil.copytree(TOOLS / "examples", kit / "examples", dirs_exist_ok=True)
    root = kit / "root"
    for part in ("compliance/runner/mtg_compliance", "compliance/spec", "compliance/catalog", "compliance/suites"):
        shutil.copytree(tree / part, root / part, dirs_exist_ok=True, ignore=shutil.ignore_patterns("__pycache__", "sets"))
    (root / "scripts").mkdir(exist_ok=True)
    for part in ("compliance/corpus.conf", "scripts/run-compliance-packet.py", "scripts/supported_pack.py"):
        if (tree / part).exists():                                         # an older base has no scripts/supported_pack.py
            shutil.copy2(tree / part, root / part)
    (kit / "bin").mkdir(exist_ok=True)
    clone = "-c" if sys.platform == "darwin" else "--reflink=auto"         # share the blocks of a large file
    subprocess.run(["cp", clone, str(tree / "target/fast/vizier-compliance-adapter"), str(kit / "bin/")], check=True)
    shutil.copy2(MAIN / "research/snapshots/magic-comprehensive-rules-2026-08-07.txt", kit / "rules.txt")

    sys.path.insert(0, str(kit))
    import twin
    verified = {r["oracle_id"]: r for r in map(json.loads, open(tree / "fixtures/cards/supported-playtest.jsonl"))}
    wanted = {o: t for t, ids in tasks.items() for o in ids}
    sources = {}
    with open(SOURCES) as f:
        for r in map(json.loads, f):
            sources[r["oracle_id"]] = r
    names = {o: r["name"] for o, r in {**sources, **verified}.items()}
    listed = {r["oracle_id"]: r for r in csv.DictReader(open(review), delimiter="\t")}
    # One card that the compiler refuses stops the whole pack. A card of an earlier task that is neither ready nor verified on this base stays out, and `scn renew` names it.
    for o in [o for o in wanted if o not in listed and o not in verified]:
        print(f"left out, not ready on this base: {o} {names.get(o)} ({wanted.pop(o)})")

    # helper cards: the verified cards that the existing scripts name most often beside their subject
    by_name = {r["name"]: o for o, r in verified.items()}
    use, taken, scripts = collections.Counter(), [], collections.defaultdict(list)
    for r in map(json.loads, open(sys.argv[5]) if len(sys.argv) > 5 else case_texts(tree)):
        for name in sorted({r["id"], r.get("file", r["id"])}):    # an old case can have a file name that differs from its id
            taken.append(name + " " + hashlib.sha256(r["mtg"].encode()).hexdigest())
        subject = by_name.get((re.search(r'(?m)^\s*card (?:"([^"]+)"|oracle "([^"]+)")', r["mtg"]) or [None, None])[1])
        slugs_in = r["id"].split(".", 2)[-1].replace("_", "-")
        for n in re.findall(r'"([^"\n]+)"', r["mtg"]):
            if n in by_name and slugs_in.startswith(slug(n)):
                subject = by_name[n]
        if subject and "compliance = 4" not in r["mtg"]:
            scripts[subject].append(r)
        for n in {by_name[n] for n in re.findall(r'"([^"\n]+)"', r["mtg"]) if n in by_name} | \
                 (set(re.findall(r'oracle\s+"([0-9a-f-]{36})"', r["mtg"])) & verified.keys()):
            use[n] += 1
    basics = {o for n, o in by_name.items() if n in ("Plains", "Island", "Swamp", "Mountain", "Forest")}
    helpers = [o for o, _ in use.most_common(HELPERS)]
    # for each word that the wave's cards print and that is a subtype or type, the two simplest verified cards
    simple = sorted((o for o, r in verified.items() if r.get("layout") in ("normal", "saga", "class")), key=lambda o: len(verified[o].get("oracle_text") or ""))
    words = {w for o in wanted for w in re.findall(r"[A-Z][a-z]+", json.dumps(sources[o]))}
    count = collections.Counter()
    extra = []
    for o in simple:
        kinds = [w for w in verified[o]["type_line"].replace(" — ", " ").split() if w in words]
        shape = "multicolored " * (len(verified[o].get("colors") or []) > 1) + verified[o]["type_line"].split(" — ")[0]
        if any(count[w] < 2 for w in kinds) or count[shape] < 3:
            count.update(kinds + [shape])
            extra.append(o)
    extra += [by_name[n] for o in tasks.get("TEST", ()) for c in scripts[o] for n in re.findall(r'"([^"\n]+)"', c["mtg"]) if n in by_name]
    named = [set(re.findall(r'"([0-9a-f-]{36})"', p.read_text())) for p in (HERE.parent / "task").rglob("*.mtg")]
    written = {o for ids in named if ids & wanted.keys() for o in ids} & verified.keys()    # what the older scripts of the kit's cards name
    # "Partner with NAME" searches for that card, so the kit needs it, verified or not (rule 702.124j)
    by_print = {names[o]: o for o in sorted(sources, key=lambda o: o in listed or o in verified)}    # a token can have the name of a card and an ID of its own
    named = {n for o in wanted for n in re.findall(r"(?m)^Partner with ([^\n(]+?)(?: \(|$)", sources[o].get("oracle_text") or "")}
    partners = [by_print[n] for n in sorted(named) if by_print.get(n) in listed or by_print.get(n) in verified]
    # A subtype that a card prints ("if you control a Teferi planeswalker") and that no verified card has: the two simplest admitted cards with it.
    prints = {o: "\n".join(f.get("oracle_text") or "" for f in sources[o].get("card_faces") or [sources[o]]) for o in wanted}
    asked = {w for text in prints.values() for w in re.findall(r"[A-Z][a-z]+", text)}
    have = {w for r in verified.values() for w in r["type_line"].partition(" — ")[2].split()}
    count = collections.Counter()
    for o in sorted((o for o in listed if o in sources and sources[o].get("layout") == "normal"), key=lambda o: (len(sources[o].get("oracle_text") or ""), o)):
        missing = [w for w in sources[o]["type_line"].partition(" — ")[2].split() if w in asked - have and count[w] < 2]
        if missing:
            count.update(missing)
            partners.append(o)
    # "a card named NAME", "creatures named NAME and NAME"
    for text in {text for text in prints.values() if " named " in text}:
        rest = re.findall(r" named ([^.\n]+)", text)
        partners += [o for n, o in by_print.items() if (f" named {n}" in text or any(f"{w}{n}" in part for part in rest for w in (" and ", " or ", ", "))) and (o in listed or o in verified)]
    # "Conjure the Power Nine": the pack needs these nine cards
    if any("the Power Nine" in text for text in prints.values()):
        partners += [o for o in map(by_print.get, POWER_NINE) if o in listed or o in verified]
    # "Create a Black Lotus token": the token is a copy of a card, so the pack needs that card
    def token_cards(text):
        found = re.findall(r"\b[Cc]reates? (?:(?:[a-z]+|X) ){1,3}([A-Z][^.\n]*?) tokens?\b", text)    # any count: "ten", "that many tapped"
        return [o for o in map(by_print.get, found) if o in listed or o in verified]
    for text in prints.values():
        partners += token_cards(text)
    helpers = list(dict.fromkeys([*helpers, *basics, *extra, *sorted(written), *partners]))
    # A keyword that a card of the wave prints ("target creature with horsemanship", "if it has toxic"), or the card type battle, and that no helper has: the two
    # simplest cards with it, verified ones first. The card data name the keywords, so a new keyword needs no list here.
    rows = {o: [r for r in (verified.get(o), sources.get(o)) if r] for o in {*verified, *(o for o in listed if o in sources)}}
    text_of = lambda o: "\n".join(f.get("oracle_text") or "" for r in rows.get(o, [sources[o]])[:1] for f in r.get("card_faces") or [r])
    whole = {o for o in rows if not re.search(r" named |the Power Nine", text_of(o))}    # "conjure a card named X" compiles only with X in the kit
    abilities = lambda o: {k.lower() for r in rows.get(o) or [sources[o]] for k in r.get("keywords") or ()} | {"battle" for r in rows.get(o, ())[:1] if r["type_line"].startswith("Battle")}
    held = {k for o in helpers for k in abilities(o)}
    printed = " / ".join(re.sub(r"\([^()]*\)", "", prints[o]).lower() for o in wanted if o in prints)
    for word in sorted({k for o in rows for k in abilities(o)} - held):
        if re.search(r"\b%s\b" % re.escape(word), printed):
            fits = [o for o in whole if word in abilities(o) and (rows[o][0].get("layout") == "normal" or word == "battle")]
            helpers += sorted(fits, key=lambda o: (o not in verified, o in wanted, len(json.dumps(rows[o][0])), o))[:2]
    # A word that a card of the wave prints and no helper has ("suspected", "devotion"): the two verified cards with the shortest text that have it.
    def words_of(row):
        faces = row.get("card_faces") or [row]
        text = " ".join(f"{f.get('oracle_text') or ''} {f.get('type_line') or ''}" for f in faces)
        return set(re.findall(r"[a-z]{4,}", re.sub(r"\([^()]*\)", "", text).lower()))

    lacking = {w for o in wanted for w in words_of(sources[o])} - {w for o in helpers for w in words_of(verified.get(o) or sources[o])}
    count = collections.Counter()
    for o in simple:
        if o in whole and (found := {w for w in words_of(verified[o]) & lacking if count[w] < 2}):
            count.update(found)
            helpers.append(o)
    # A state that a card asks for ("if it was suspected") needs a card that gives it ("suspect it"): the two simplest ones, if no helper does that.
    for asked, gives in GIVES.items():
        if any(re.search(asked, prints[o]) for o in wanted if o in prints) and not any(re.search(gives, text_of(o)) for o in helpers):
            fits = [o for o in whole if rows[o][0].get("layout") in ("normal", "prepare") and re.search(gives, text_of(o))]
            helpers += sorted(fits, key=lambda o: (o not in verified, len(text_of(o)), o))[:2]
    # "Artifacts, legendaries, and Sagas are historic": a Saga, a ready one if no verified one was taken above.
    kind = lambda o: (verified.get(o) or sources[o]).get("type_line") or ""
    if any(re.search(r"historic|Sagas?\b", prints[o]) for o in wanted) and not any("Saga" in kind(h) for h in helpers):
        sagas = [o for o in {*listed, *verified} if o in sources and sources[o].get("layout") == "saga" and kind(o) == "Enchantment — Saga"]
        helpers += sorted(sagas, key=lambda o: (o not in verified, len(sources[o].get("oracle_text") or ""), o))[:1]
    # "non-Vampire, non-Werewolf, non-Zombie": for each of these types a helper that has it and none of the others, a double-faced card if nothing else has it.
    front = {o: (r.get("card_faces") or [r])[0].get("type_line") or "" for o, r in verified.items()}
    order = sorted(whole & verified.keys(), key=lambda o: (verified[o].get("layout") != "normal", len(verified[o].get("oracle_text") or ""), o))
    for o in wanted:
        kinds = set(re.findall(r"\bnon-([A-Z][a-z]+)", prints[o]))
        for kind in kinds if len(kinds) > 1 else ():
            fits = lambda h: kind in front.get(h, "") and not any(other in front[h] for other in kinds - {kind})
            if not any(map(fits, helpers)):
                helpers += [h for h in order if fits(h)][:1]
    # "target Rebel permanent card with mana value 5 or less": a helper of this type above the limit, so that a case can show the refusal.
    value = lambda o: sources[o].get("cmc") if o in sources and sources[o].get("cmc") is not None else sum(
        int(x) if x.isdigit() else x != "X" for x in re.findall(r"\{([^{}]+)\}", (verified.get(o) or {}).get("mana_cost") or ""))
    for o in wanted:
        for word, most in re.findall(r"\b([A-Z][a-z]+) (?:[a-z]+ )?(?:card|spell|creature|permanent)s? with mana value (\d+) or less", prints[o]):
            fits = lambda h: word in front.get(h, "") and value(h) > int(most)
            if not any(map(fits, helpers)):
                helpers += [h for h in order if fits(h)][:1]
    helpers += [o for h in helpers for o in token_cards(text_of(h))]    # a helper can make such a token too (Feroz, Ulgrotha's Warden)
    # a helper can conjure a card by its name too (Emerald Collector, Mox Emerald)
    for text in {text_of(h) for h in helpers if re.search(r"\b[Cc]onjures? [^.\n]* named ", text_of(h))}:
        helpers += [o for n, o in by_print.items() if f" named {n}" in text and (o in listed or o in verified)]
    helpers = list(dict.fromkeys(helpers))
    (kit / "taken-ids.txt").write_text("\n".join(sorted(taken)) + "\n")
    with open(kit / "wave.jsonl", "w") as f:
        for o in helpers:
            f.write(json.dumps(verified.get(o) or sources[o]) + "\n")
        for o in wanted:
            if o not in helpers:
                f.write(json.dumps(sources[o] if o not in verified else verified[o]) + "\n")
    started = time.time()
    for work in (["build-packs", "--oracle-grammar", "--published-faces", str(tree / "research/snapshots/oracle-faces.jsonl.gz"),
                  "--jobs", str(HOST.get("jobs", 4)), "wave.jsonl", "wave.evidence", "wave.vzc"],):
        subprocess.run([str(tree / "target/fast/cardpack"), *work], cwd=kit, check=True)
    with open(kit / "corpus.jsonl", "w") as f:
        rows = [(len(c["mtg"]), o, c) for o, cs in scripts.items() for c in cs]
        for _, o, c in sorted(rows, key=lambda x: (x[0], x[1], x[2]["id"])):
            r = verified[o]
            faces = r.get("card_faces") or [r]
            f.write(json.dumps({"name": r["name"], "layout": r["layout"], "type": r["type_line"], "text": "\n".join(x.get("oracle_text") or "" for x in faces), **c}) + "\n")
    with open(kit / "test-cases.jsonl", "w") as f:
        for o in tasks.get("TEST", ()):
            # The tests need the weak old case, not a better one that came later.
            for c in sorted(scripts[o], key=lambda c: not re.search(r"compliance\s*=\s*3", c["mtg"]))[:1]:
                f.write(json.dumps({"card": verified[o]["name"], **c}) + "\n")
    print(f"pack: {time.time() - started:.1f} s, {(kit / 'wave.vzc').stat().st_size} bytes")

    records = collections.defaultdict(set)
    support = MAIN / "fixtures/card-support"
    for code in os.listdir(support):
        for o in wanted:
            if (support / code / "cards" / o[:2] / f"{o}.json").exists():
                records[o].add(code)
    asts = collections.defaultdict(list)
    with gzip.open(tree / "research/snapshots/oracle-faces.jsonl.gz", "rt") as f:
        for line in f:
            o = re.search(r'"provider_id": ?"([0-9a-f-]{36})"', line)
            if o and o[1] in wanted:
                r = json.loads(line)
                asts[o[1]].append({"face": r["name"], "abilities": r["readings"][0]["card"].get("abilities") or r["readings"][0]["card"]})
    rulings = collections.defaultdict(list)
    with gzip.open(MAIN / "research/snapshots/rulings.jsonl.gz", "rt") as f:
        for r in map(json.loads, f):
            if r["oracle_id"] in wanted:
                rulings[r["oracle_id"]].append(f"{r['published_at']} {r['comment']}")
    plan = {o: [] for o in wanted}
    if CANTRIP.is_dir():
        slugs = {slug(n): o for o, name in names.items() for n in {name, *name.split(" // ")}}
        slugs.update({slug(n): o for o in wanted for n in {names[o], *names[o].split(" // ")}})      # a name can have a second Oracle ID
        for name in sorted(os.listdir(CANTRIP)):
            words = name.rsplit(".", 1)[0].split("-")
            hit = next((slugs[s] for k in range(len(words), 0, -1) if (s := "-".join(words[:k])) in slugs), None)
            if hit in plan:
                plan[hit].append(name)
    similar = find_similar(wanted, sources, verified, scripts)
    (kit / "cantrip").mkdir(exist_ok=True)
    with open(kit / "cards.jsonl", "w") as f:
        for o, task in wanted.items():
            r, row = verified.get(o) or sources[o], listed.get(o) or {"printing_set": None, "catalog_hash": "verified"}
            code = row["printing_set"] if row["printing_set"] in records[o] or not records[o] else sorted(records[o])[0]    # a card without a record: the set of the list
            for name in plan[o]:
                shutil.copy2(CANTRIP / name, kit / "cantrip" / name)
            f.write(json.dumps({"oracle_id": o, "task": task, "set": code, "slug": file_name(r["name"].split(" // ")[0]),
                                "catalog_hash": row["catalog_hash"], "source": r, "rulings": rulings[o],
                                "ast": asts[o], "cantrip": plan[o], "similar": similar[o]}) + "\n")
    with open(kit / "helpers.jsonl", "w") as f:
        for o in helpers:
            r = verified.get(o) or sources[o]
            faces = r.get("card_faces") or [r]
            shown = {**faces[0], **{k: v for k, v in r.items() if v is not None}, "oracle_text": "\n//\n".join(x.get("oracle_text") or "" for x in faces)}
            f.write(json.dumps({"oracle_id": o, "uses": use[o], **{k: shown.get(k) for k in ("name", "type_line", "mana_cost", "power", "toughness", "oracle_text")}}) + "\n")
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=tree, capture_output=True, text=True, check=True).stdout.strip()
    hashes = {str(p.relative_to(kit)): sha(p) for p in sorted(kit.rglob("*"))
              if p.is_file() and "__pycache__" not in p.parts and p.name != "KIT.json"}
    total = hashlib.sha256("".join(f"{v}  {k}\n" for k, v in hashes.items()).encode()).hexdigest()
    (kit / "KIT.json").write_text(json.dumps({"kit": kit.name, "tree": str(tree), "head": head, "review": str(review), "cards": len(wanted),
                                              "helpers": len(helpers), "jobs": HOST.get("jobs", 4), "kit_hash": total, "files": hashes}, indent=1) + "\n")
    for name, ids in tasks.items():
        if name != "TEST" and not (HERE.parent / "task" / name).exists():
            folder = HERE.parent / "task" / name
            folder.mkdir(parents=True)
            (folder / "task.json").write_text(json.dumps({"kit": kit.name, "cards": ids}) + "\n")
            (folder / "scn").write_text(f'#!/bin/sh\nexport PYTHONDONTWRITEBYTECODE=1\nexec {HOST.get("prefix", "nice -n 16")} python3 {kit}/scn --task {folder} "$@"\n')
            (folder / "scn").chmod(0o755)
    print(f"kit {kit.name}: {len(wanted)} cards, {len(helpers)} helpers, hash {total}")


def find_similar(wanted, sources, verified, scripts):
    """For each printed paragraph, one short verified case of the card with the most similar paragraph."""
    import twin

    def bag(row, para):
        text = re.sub(r"\([^()]*\)", "", twin.rename(para, row)).lower()
        return set(re.findall(r"[a-z]+|\{[^}]+\}|[+-]?\d+", text)) - {"this", "a", "the", "of", "to", "creature"}

    pool = [(twin.kind(q, r), bag(r, q), o) for o, r in verified.items() if scripts.get(o) and not r.get("card_faces")
            for q in twin.paragraphs(r)]
    out = collections.defaultdict(list)
    for o in wanted:
        row = verified.get(o) or sources[o]
        for face in row.get("card_faces") or [row]:
            face = {**row, **face}
            for para in twin.paragraphs(face):
                kind, words = twin.kind(para, face), bag(face, para)
                if kind in ("keyword", "reminder"):
                    continue
                best = sorted((-len(words & w) / len(words | w), len(scripts[v][0]["mtg"]), v) for k, w, v in pool if k == kind and v != o and w)[:1]
                for score, _, v in best:
                    case = min(scripts[v], key=lambda c: (c["check"].lstrip().startswith("illegal"), len(c["mtg"])))
                    if case["id"] not in [x["id"] for x in out[o]]:
                        out[o].append({"why": f"{verified[v]['name']}: " + (verified[v].get("oracle_text") or "").replace("\n", " / ")[:220],
                                       "score": round(-score, 2), "id": case["id"], "mtg": case["mtg"], "check": case["check"]})
    return out


def case_texts(tree):
    for path in sorted((tree / "compliance/cases/sets").rglob("*.mtg")):
        text = path.read_text()
        yield json.dumps({"id": re.search(r'\bid\s*=\s*"([^"]+)"', text)[1], "file": f"set.{path.parent.name}.{path.stem}", "mtg": text,
                          "check": path.with_suffix(".check").read_text()})


if __name__ == "__main__":
    main()
