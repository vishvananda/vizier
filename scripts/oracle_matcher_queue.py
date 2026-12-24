"""Rank node contracts for refused cards and historical matcher admissions."""

from collections import Counter, defaultdict
from dataclasses import dataclass, field

from oracle_reset_report import write_table


# The compiler can stop at a dispatcher before it names the actual variant.
DISPATCH = {
    "Ability::Mechanic": "Mechanic",
    "Ability::Keyword": "Keyword",
    "Ability::Casting": "CastingRule",
    "Ability::DeckRule": "DeckRule",
    "Operation::Keyword": "KeywordAction",
}


def owner(form):
    return form.partition("::")[0]


def joined(values):
    return " | ".join(sorted(values))


@dataclass
class Work:
    cards: set = field(default_factory=set)
    consumers: set = field(default_factory=set)
    # Unlocated examples sort after examples with known inputs, including leaves.
    cost: tuple = (True, 0)
    example: tuple = ()

    def add(self, oid, face="", ordinal="", path="", parent=None, inputs=None):
        self.cards.add(oid)
        if parent:
            self.consumers.add(parent)
        cost = (inputs is None, len(inputs or ()))
        example = (oid, face, ordinal, path, joined(inputs or ()))
        if not self.example or (cost, example) < (self.cost, self.example):
            self.cost, self.example = cost, example

    def evidence(self, names):
        oid, face, ordinal, path, inputs = self.example
        unknown, count = self.cost
        return ("" if unknown else count, inputs, names[oid], oid, face, ordinal, path,
                " ".join(sorted(self.cards)))


def resolve(refusal, locations, children, witnessed):
    """Locate a refusal within its own printed ability, keeping ambiguous slots intact."""
    unit, path = refusal["form"], refusal["path"]
    matches = [(p, parent) for p, parent in locations[unit] if p == path]
    if not matches and len(locations[unit]) == 1:
        matches = locations[unit]
    if len(matches) != 1:
        return unit, None, None
    location, parent = matches[0]
    operands = children[unit, location]
    inputs = {f for f, _ in operands} - witnessed
    variants = [(f, p) for f, p in operands if owner(f) == DISPATCH.get(unit)]
    if len(variants) == 1:
        form, child_path = variants[0]
        inputs.discard(form)
        inputs.update(f for f, _ in children[form, child_path] if f not in witnessed)
        return form, unit, inputs
    return unit, parent, inputs


class ContractQueue:
    """Separate a set of cards needing work from global evidence of lowering."""

    def __init__(self, cards):
        self.cards = cards
        self.present = defaultdict(set)
        self.abilities = []

    def record_ability(self, oid, face, ordinal, refusals, occurrences):
        self.abilities.append((oid, face, ordinal, refusals, occurrences))

    def write(self, queue_path, forms_path, witnessed):
        forms = defaultdict(Work)
        tasks = defaultdict(Work)
        required = defaultdict(set)
        for oid, present in self.present.items():
            for form in present - witnessed:
                forms[form].cards.add(oid)
        for oid, face, ordinal, refusals, occurrences in self.abilities:
            locations = defaultdict(list)
            children = defaultdict(set)
            for form, path, parent in occurrences:
                locations[form].append((path, parent[0] if parent else None))
                if parent:
                    children[parent].add((form, path))
            for form in forms.keys() & locations.keys():
                for path, parent in locations[form]:
                    inputs = {f for f, _ in children[form, path]} - witnessed
                    forms[form].add(oid, face, ordinal, path, parent, inputs)
            for refusal in refusals:
                form, parent, inputs = resolve(refusal, locations, children, witnessed)
                key = (form, refusal["form"], refusal["capability"])
                tasks[key].add(oid, face, ordinal, refusal["path"], parent, inputs)
                required[oid].add(key)

        for oid, row in self.cards.items():
            # Only historical admissions have a matcher fallback to retire.
            if "catalog_hash" not in row:
                continue
            reason = row["lowering"].get("reason", "ability")
            if reason != "ability" or not required[oid]:
                key = ("Card", "Card", reason)
                tasks[key].add(oid)
                required[oid].add(key)
        sole = Counter(next(iter(keys)) for keys in required.values() if len(keys) == 1)
        for work in forms.values():
            if not work.example:  # Card data outside a refused printed ability.
                work.add(min(work.cards))
        names = {oid: row.get("card", {}).get("name", "") for oid, row in self.cards.items()}
        write_queue(queue_path, forms_path, tasks, forms, sole, names)
        return len(tasks), len(forms)


def write_queue(queue_path, forms_path, tasks, forms, sole, names):
    """Rank reusable contracts first. Count each card once per contract."""
    pending = Counter(owner(form) for form, _, _ in tasks)
    contracts = Counter(form for form, _, _ in tasks)

    def consumers(key):
        form, _, capability = key
        # Only general lowering of a missing variant gets credit for nested
        # uses. Slot and binding extensions get their own observed parents.
        if capability == "lowering" and form in forms:
            return forms[form].consumers
        return tasks[key].consumers

    def priority(key):
        form, _, _ = key
        work = tasks[key]
        return (-len(consumers(key)), work.cost, form not in forms, -sole[key],
                -len(work.cards), pending[owner(form)], key)

    examples = ("missing_inputs", "input_forms", "example", "oracle_id", "face", "ordinal", "path", "ids")
    ranks = Counter()
    rows = []
    for rank, key in enumerate(sorted(tasks, key=priority), 1):
        form, unit, capability = key
        work = tasks[key]
        group = owner(form)
        ranks[group] += 1
        rows.append((rank, group, ranks[group], pending[group], form, unit, capability, int(form in forms),
                     len(consumers(key)), joined(consumers(key)), sole[key], len(work.cards),
                     *work.evidence(names)))
    write_table(queue_path, (
        "rank", "owner", "owner_rank", "owner_tasks", "form", "reported_unit", "capability",
        "unwitnessed", "consumer_count", "consumer_forms", "sole_cards", "cards", *examples,
    ), rows)

    # Forms seen only under an enclosing refusal need investigation before
    # they can be assigned an independent implementation task.
    order = sorted(forms, key=lambda f: (-len(forms[f].consumers), forms[f].cost, -len(forms[f].cards), f))
    write_table(forms_path, (
        "form", "contracts", "consumer_count", "consumer_forms", "cards", *examples,
    ), ((f, contracts[f], len(forms[f].consumers), joined(forms[f].consumers),
         len(forms[f].cards), *forms[f].evidence(names)) for f in order))
