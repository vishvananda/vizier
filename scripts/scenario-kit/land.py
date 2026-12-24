#!/usr/bin/env python3
"""land.py TREE WAVE --adapter A --pack P [--jobs N] [--keep] -- take the accepted cards of one wave into a landing tree. No Cargo.

TREE     the landing tree. The case files go to TREE/compliance/cases/sets, the support records are promoted there
WAVE     a directory with `wave.jsonl` and `cases/` or `root/compliance/cases/`, as `scn collect` writes it. The files of a wave
         that came with a merged branch are in TREE already, so `cases/` may be absent
--adapter, --pack   the adapter built from TREE, and a pack of TREE's cards that holds the cards of the wave
--keep   change nothing: run the cases and print the result

Each case runs on both boundaries. A card with a failed case loses all files of this wave and stays unverified: it is returned.
A returned card never stops the others. A card keeps the foundation cases of its record: the corpus run of the landing proves them.
A wave may hold a card that has landed before, with its old and its new cases. If one fails, the card keeps its record and the files
that the record names, and loses only the new files.
A new card has no foundation case yet, and the verified gate of the corpus wants one: run cite.py after this step.
WAVE/landed.json holds the result, and the last lines are for the commit message.
The reports of the runner name files of this computer, so they stay in TREE/target/scenario-landing and are not committed.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True


def run(tree, cases, options, folder):
    """{case id: None or the first reason of a failure}. A case that the runner does not report counts as failed."""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "packet.jsonl").write_text(json.dumps({"id": "wave", "kind": "packet", "cases": cases}) + "\n")
    for name in ("native.json", "player-view.json"):
        (folder / name).unlink(missing_ok=True)
    done = subprocess.run([sys.executable, str(tree / "scripts/run-compliance-packet.py"), "wave", "--root", str(tree), "--manifest", str(folder / "packet.jsonl"),
                           "--adapter", str(options.adapter), "--oracle-pack", str(options.pack), "--jobs", str(options.jobs), "--reports", str(folder)],
                          capture_output=True, text=True)
    result, reports = {}, [folder / "native.json", folder / "player-view.json"]
    if not all(p.exists() for p in reports):
        if len(cases) > 1:    # one case that cannot be read stops the runner: look at each half alone
            half = len(cases) // 2
            return {**run(tree, cases[:half], options, folder), **run(tree, cases[half:], options, folder)}
        return {cases[0][0]: ((done.stdout + done.stderr).strip().splitlines() or ["no report"])[-1][:300]}
    for path in reports:
        rows = {r["id"]: r for r in json.loads(path.read_text())["cases"]}
        for case, _ in cases:
            row = rows.get(case)
            bad = "not run" if row is None else None if row.get("passed") is True and row.get("failures") == [] else str((row.get("failures") or ["failed"])[0])
            result[case] = result.get(case) or (bad and f"{path.stem}: {bad[:300]}")
    return result


def record(tree, card):
    """The support record of a card."""
    import card_set
    import card_support
    return json.loads(card_support.shard_path(card["oracle_id"], card_set.set_context(card["set"], tree).cards).read_text())


def kept(tree, card):
    """The cases that the card's record names already. A promotion replaces both lists, so the landing names them again."""
    old = record(tree, card)
    return [case for key in ("foundation_cases", "set_cases") for case in old.get(key) or [] if case not in card["cases"]]


def named(tree, card):
    """The set cases that the record of a landed card names. Their files stay, also when the card is returned."""
    try:
        return set(record(tree, card).get("set_cases") or [])
    except (OSError, ValueError, KeyError):
        return set()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("tree", type=Path)
    parser.add_argument("wave", type=Path)
    parser.add_argument("--adapter", type=Path, required=True)
    parser.add_argument("--pack", type=Path, required=True)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--keep", action="store_true")
    options = parser.parse_args()
    tree, wave = options.tree.resolve(), options.wave.resolve()
    sys.path.insert(0, str(tree / "scripts"))
    import card_promotion

    cards = [json.loads(line) for line in open(wave / "wave.jsonl")]
    source = next((p for p in (wave / "root/compliance/cases", wave / "cases") if p.is_dir()), None)
    returned, listed, placed = {}, [], []
    for card in cards:
        wanted = []
        for case in card["cases"]:
            name = case.split(".", 2)[2]
            relative = Path("compliance/cases/sets") / card["set"] / f"{name}.mtg"
            wanted.append((case, relative))
        if source is not None:
            pairs = [(source.parent.parent / r.with_suffix(e) if source.parent.name == "compliance" else source / r.relative_to("compliance/cases").with_suffix(e),
                      tree / r.with_suffix(e)) for _, r in wanted for e in (".mtg", ".check")]
            taken = [t for f, t in pairs if t.exists() and t.read_bytes() != f.read_bytes()]
            if taken:
                returned[card["oracle_id"]] = f"another case has the file name {taken[0].relative_to(tree)}"
                continue
            for f, t in pairs:
                if not t.exists():
                    t.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(f, t)
                    placed.append(t)
        listed += [[case, str(relative)] for case, relative in wanted]
    result = run(tree, listed, options, tree / "target/scenario-landing" / wave.name)
    passed = {case for case, reason in result.items() if reason is None}
    promoted = []
    for card in cards:
        if card["oracle_id"] in returned:
            continue
        failed = [(case, result[case]) for case in card["cases"] if result[case] is not None]
        if failed:
            returned[card["oracle_id"]] = f"{failed[0][0]}: {failed[0][1]}"
        elif not options.keep:
            try:
                # The promotion keeps the cases of other printings by itself, and takes new ones of one set.
                old = [case for case in kept(tree, card) if case.startswith(("foundation.", f"set.{card['set']}."))]
                cases = (*card["cases"], *old)
                card_promotion.promote(card["set"], [card_promotion.Promotion(card["oracle_id"], cases)], passed | set(old), root=tree)
            except (OSError, ValueError, KeyError) as error:
                returned[card["oracle_id"]] = f"promotion refused: {error}"
        if card["oracle_id"] not in returned:
            promoted.append(card)
    for card in cards:
        if card["oracle_id"] in returned and "file name" not in returned[card["oracle_id"]] and not options.keep:
            for case in set(card["cases"]) - named(tree, card):
                path = tree / "compliance/cases/sets" / card["set"] / f"{case.split('.', 2)[2]}.mtg"
                path.unlink(missing_ok=True)
                path.with_suffix(".check").unlink(missing_ok=True)
    if options.keep:
        for path in placed:
            path.unlink()
    (wave / "landed.json").write_text(json.dumps({"promoted": [c["oracle_id"] for c in promoted], "returned": returned}, indent=1) + "\n")
    print(f"{len(cards)} cards, {len(listed)} cases: {len(promoted)} {'pass' if options.keep else 'promoted'}, {len(returned)} returned")
    for card in cards:
        if card["oracle_id"] in returned:
            print(f"- {card['name']} ({card['oracle_id'][:8]}): {returned[card['oracle_id']]}")


if __name__ == "__main__":
    main()
