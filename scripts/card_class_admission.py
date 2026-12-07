"""Run the existing class admission owner at one exact accepted commit.

Only an owned child execution supplies decisions. This boundary accepts no
saved report and caches no proof. Callers must keep their transaction-time
base, card ownership and capacity checks after this preparation completes.

A request names printings: (set, Oracle ID) pairs, each row the exact accepted
candidate of its set. The class decision reads the card's text, keywords, type
line and stats, which every printing of one Oracle card shares, so the child
proves each Oracle ID once and renders each printing's cases for its own set.
Printings of one Oracle card that differ in anything but their printing fields
are refused rather than decided by whichever came first.

`session` opens one accepted-base checkout for several requests. A sweep over
the whole corpus paid a fresh clone, corpus preparation and an adapter rebuild
for every request, about four minutes each; the proofs themselves take seconds.
"""

from contextlib import contextmanager
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys
import tempfile

from card_agent_contract import ORACLE_ID, SET_CODE
from card_agent_process import bounded_run, git
from card_agent_publish import environment, exact_commit
from card_agent_store import canonical_digest, canonical_json
import release_binding as binding

CONTRACT = 'card-class-admission-v1'
GENERATION_CONTRACT = 'card-class-generation-v2'
MAX_CARDS = 4096
MAX_BYTES = 16 * 1024 * 1024
# What one printing of an Oracle card may change without changing what decides its class.
PRINTING_FIELDS = frozenset({'id', 'set', 'collector_number', 'original_set_codes', 'scryfall_uri', 'games'})
BOOTSTRAP = ('import pathlib,runpy,sys; '
             'sys.path.insert(0,str(pathlib.Path(sys.argv[1]).parent)); '
             'runpy.run_path(sys.argv.pop(1),run_name="__main__")')


def request(base, cards, *, generate=False):
    if not isinstance(base, str) or re.fullmatch('[0-9a-f]{40}', base) is None:
        raise ValueError('class admission needs an exact commit SHA')
    if (not isinstance(cards, list) or len(cards) > MAX_CARDS
            or any(not isinstance(card, dict) or not isinstance(card.get('oracle_id'), str)
                   or ORACLE_ID.fullmatch(card['oracle_id']) is None
                   or not isinstance(card.get('set'), str) for card in cards)):
        raise ValueError('class admission needs a bounded card batch with Oracle IDs and set codes')
    if len({(card['set'], card['oracle_id']) for card in cards}) != len(cards):
        raise ValueError('class admission requires distinct printings')
    value = {'contract': GENERATION_CONTRACT if generate else CONTRACT, 'base': base, 'cards': cards}
    if len(canonical_json(value).encode('utf-8')) > MAX_BYTES:
        raise ValueError('class admission request exceeds its byte bound')
    return value


def oracle_cards(cards: list[dict]) -> list[dict]:
    """One row per Oracle ID, in request order; its printings must agree on everything that decides a class."""
    selected, seen = [], {}
    for card in cards:
        identity = card['oracle_id']
        oracle = {key: value for key, value in card.items() if key not in PRINTING_FIELDS}
        if identity not in seen:
            seen[identity] = oracle
            selected.append(card)
        elif seen[identity] != oracle:
            raise ValueError('printings of one Oracle card differ in what decides its class')
    return selected


def reply(root: Path, value: dict) -> dict:
    from card_class_cases import admission

    if (not isinstance(value, dict) or set(value) != {'contract', 'base', 'cards'}
            or value.get('contract') not in {CONTRACT, GENERATION_CONTRACT}):
        raise ValueError('incompatible class admission request')
    generate = value['contract'] == GENERATION_CONTRACT
    request(value['base'], value['cards'], generate=generate)
    pinned_cards(root, value['cards'])
    # Only the driver's class sweep sends these requests (admit and generate): a card whose template the
    # derivation cannot read, or whose cases fail to render, is refused there, not the sweep. Class packets
    # generate through card_agent_class_execution, which stays strict: a refused card leaves its reserved
    # assignment unmatched.
    decisions = admission(root, oracle_cards(value['cards']), expected_base=value['base'], refuse_invalid=True)
    result = {'contract': value['contract'], 'base': value['base'],
              'request_digest': canonical_digest(value), 'decisions': decisions}
    if generate:
        from card_class_generation import render
        result['generated'] = render(root, value['cards'], decisions, refuse_invalid=True)
    return result


def pinned_cards(root: Path, cards: list[dict]) -> None:
    from card_set import set_context

    sources = {}
    for card in cards:
        code = card.get('set')
        if not isinstance(code, str) or SET_CODE.fullmatch(code) is None:
            raise ValueError('class admission card needs its canonical set code')
        if code not in sources:
            path = set_context(code, root).candidates
            binding.regular(root, path.relative_to(root).as_posix())
            rows = [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines() if line]
            sources[code] = {row['oracle_id']: row for row in rows}
            if len(sources[code]) != len(rows):
                raise ValueError('accepted class candidates contain duplicate Oracle IDs')
        accepted = sources[code].get(card['oracle_id'])
        if accepted is None or canonical_digest(accepted) != canonical_digest(card):
            raise ValueError('class admission input differs from accepted candidate source')


def serve(root: Path) -> int:
    encoded = sys.stdin.buffer.read(MAX_BYTES + 1)
    if len(encoded) > MAX_BYTES:
        raise ValueError('class admission request exceeds its byte bound')
    response = canonical_json(reply(root, json.loads(encoded)))
    if len(response.encode('utf-8')) > MAX_BYTES:
        raise ValueError('class admission response exceeds its byte bound')
    print(response)
    return 0


@contextmanager
def _checkout(repo: Path, base: str, env: dict):
    # Even a Git-clean coordinator can contain ignored Python modules or
    # bytecode that shadow accepted imports. Execute only a fresh tracked tree.
    exact_commit(repo, base)
    with tempfile.TemporaryDirectory(prefix='vizier-class-admission-') as directory:
        root = Path(directory) / 'source'
        git(repo, 'clone', '--quiet', '--no-checkout', '--shared', '--', str(repo), str(root),
            env=env, config=('core.hooksPath=/dev/null', 'protocol.ext.allow=never'))
        git(root, 'checkout', '--quiet', '--detach', base, env=env,
            config=('core.hooksPath=/dev/null',))
        yield root


def _decisions(value, expected):
    identities = {card['oracle_id'] for card in expected['cards']}
    generate = expected['contract'] == GENERATION_CONTRACT
    keys = {'contract', 'base', 'request_digest', 'decisions'} | ({'generated'} if generate else set())
    if (not isinstance(value, dict)
            or set(value) != keys
            or value['contract'] != expected['contract'] or value['base'] != expected['base']
            or value['request_digest'] != canonical_digest(expected)
            or not isinstance(value['decisions'], dict) or set(value['decisions']) != identities
            or any(type(admitted) is not bool for admitted in value['decisions'].values())):
        raise ValueError('class admission child returned mismatched or incomplete decisions')
    if generate:
        from card_class_generation import validate
        validate(value['generated'], expected['cards'], value['decisions'])
        return value
    return value['decisions']


@dataclass(frozen=True)
class Checkout:
    """One accepted-base checkout answering requests; use a reply only after its session closed cleanly."""

    base: str
    root: Path
    program: Path
    env: dict

    def admit(self, cards: list[dict]) -> dict[str, bool]:
        return self.execute(request(self.base, cards))

    def generate(self, cards: list[dict]) -> dict:
        binding.regular(self.root, 'scripts/card_class_generation.py')
        return self.execute(request(self.base, cards, generate=True))

    def execute(self, value: dict):
        with tempfile.TemporaryFile() as source, tempfile.TemporaryFile() as output:
            source.write(canonical_json(value).encode('utf-8'))
            source.seek(0)
            bounded_run((sys.executable, '-I', '-B', '-c', BOOTSTRAP, str(self.program), 'admit'),
                        cwd=self.root, env=self.env, stdin=source, stdout=output, check=True)
            output.seek(0)
            encoded = output.read(MAX_BYTES + 1)
            if len(encoded) > MAX_BYTES:
                raise ValueError('class admission response exceeds its byte bound')
            return _decisions(json.loads(encoded), value)


@contextmanager
def session(repo: Path, base: str):
    """A fresh checkout of `base` serving several requests; never load a pass record.

    The checkout's source is bound before the first request and checked again
    when the session closes, so a caller takes the replies only after the
    `with` block ends without error. The child itself binds its source around
    every proof as well.
    """
    repo = repo.resolve(strict=True)
    env = environment()
    # Cargo validates its artifacts for the selected source. Sharing the target
    # directory avoids a new dependency build in every disposable checkout;
    # the foundation owner still checks its built adapter before/after proof.
    env['CARGO_TARGET_DIR'] = str(repo / 'target')
    with _checkout(repo, base, env) as root:
        before = binding.source(root)
        if before['commit'] != base:
            raise ValueError('class admission checkout changed its accepted base')
        program = binding.regular(root, 'scripts/card_class_cases.py')
        binding.regular(root, 'scripts/card_class_admission.py')
        yield Checkout(base, root, program, env)
        if binding.source(root) != before:
            raise ValueError('class admission source changed during execution')


def at_commit(repo: Path, base: str, cards: list[dict]) -> dict[str, bool]:
    """Execute afresh before coordinator transactions; never load a pass record."""
    with session(Path(repo), base) as checkout:
        decisions = checkout.admit(cards)
    return decisions


def generate_at_commit(repo: Path, base: str, cards: list[dict]) -> dict:
    """Render through the freshly proved accepted owner, without writing cases."""
    with session(Path(repo), base) as checkout:
        result = checkout.generate(cards)
    return result
