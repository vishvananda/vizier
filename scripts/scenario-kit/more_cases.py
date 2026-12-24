"""more_cases.py TREE FILE...: add extra cases of landed cards to their support records.

A wave lists such cases in `more-cases.txt`, a `# Name ORACLE_ID` line and then
one case ID on each line. `land.py` does not read that file, because it takes
the files of a returned card away. This script only writes the records. Run the
corpus afterwards: it proves the cases and refuses a case without a record.
"""

import json
from pathlib import Path
import re
import sys

HEAD = re.compile(r"^# .* ([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})$")


def listed(text):
    """The case IDs of each Oracle ID, in the order of the file."""
    cards, card = {}, None
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        found = HEAD.match(line)
        if found:
            card = cards.setdefault(found[1], [])
        elif card is None or not line.startswith("set."):
            raise ValueError(f"line {number} is no case of a card: {line!r}")
        else:
            card.append(line.strip())
    return cards


def add(tree, card, cases):
    """Add the cases to the record of the card in the set that owns each."""
    written = 0
    for case in cases:
        _, code, name = case.split(".", 2)
        if not (tree / "compliance/cases/sets" / code / f"{name}.mtg").is_file():
            raise ValueError(f"{case} has no file")
        path = tree / "fixtures/card-support" / code / "cards" / card[:2] / f"{card}.json"
        record = json.loads(path.read_text())
        if record["verification_status"] != "verified":
            raise ValueError(f"{record['name']} is not verified")
        if case not in record["set_cases"]:
            record["set_cases"] = sorted([*record["set_cases"], case])
            path.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n")
            written += 1
    return written


def main():
    tree = Path(sys.argv[1]).resolve()
    count = sum(add(tree, card, cases) for name in sys.argv[2:]
                for card, cases in listed(Path(name).read_text()).items())
    print(f"{count} cases added")


if __name__ == "__main__":
    main()
