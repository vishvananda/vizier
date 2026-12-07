"""A foundation's "no class template" declaration is weighed against the pending cards its family holds."""

import copy
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
import uuid

import card_agent_foundation_opt_out as opt_out
import card_agent_proven_features as proven_features
from test_card_agent_foundation_template import SHADOW, family_foundation, named, registry


def card(name, text, *, keywords=(), type_line='Creature — Spirit', layout='normal', stats=('2', '2')):
    return {'oracle_id': str(uuid.uuid5(uuid.NAMESPACE_URL, name)), 'name': name, 'layout': layout,
            'type_line': type_line, 'mana_cost': '{1}{W}', 'oracle_text': text, 'keywords': list(keywords),
            'power': stats[0], 'toughness': stats[1]}


def shade(index):
    return card(f'Shade {index}', 'Shadow', keywords=['Shadow'])


UNTEMPLATED = {**{key: value for key, value in SHADOW.items()
                  if key not in ('subject', 'subject_contract', 'substitutable')},
               'template': 'none', 'template_reason': 'declared untemplated', 'proof': []}


def entries(*extra):
    return proven_features.decode(registry(lambda features: features.extend(copy.deepcopy(list(extra)))))


class MeasureTests(unittest.TestCase):
    def test_a_family_whose_cards_are_mostly_keyword_only_fails_over_the_threshold(self):
        pool = ([shade(index) for index in range(12)]
                + [card(f'Shadow Knight {index}', 'Shadow\nWhen this creature dies, return it to its owner\'s hand.',
                        keywords=['Shadow']) for index in range(3)])
        measured = opt_out.measure(pool, entries(UNTEMPLATED), ['shadow'])
        self.assertEqual({key: measured['shadow'][key] for key in ('cards', 'coverable', 'kinds')},
                         {'cards': 15, 'coverable': 12, 'kinds': {'keyword': 12}})
        self.assertEqual(len(measured['shadow']['sample']), opt_out.SAMPLE)
        with self.assertRaisesRegex(ValueError, r'shadow holds 15 pending cards, 12 of which a class template '
                                                r'could cover \(12 keyword-only; for example Shade 0'):
            opt_out.check(measured)

    def test_the_threshold_needs_a_majority_and_a_minimum(self):
        for coverable, other, over in ((9, 0, False), (10, 10, False), (10, 9, True), (11, 10, True)):
            pool = [shade(index) for index in range(coverable)] + [
                card(f'Knight {index}', 'Shadow\nFlying', keywords=['Shadow']) for index in range(other)]
            with self.subTest(coverable=coverable, other=other):
                measured = opt_out.measure(pool, entries(UNTEMPLATED), ['shadow'])
                self.assertEqual(opt_out.over(measured['shadow']), over)
                if not over:
                    self.assertEqual(opt_out.check(measured), measured)

    def test_a_whole_text_shape_counts_and_a_card_held_by_its_type_line_does_not(self):
        gain = card('Healer', 'When this creature enters, you gain 3 life.', stats=('1', '1'))
        legend = card('Legend', 'Flying', keywords=['Flying'], type_line='Legendary Creature — Bird')
        self.assertEqual(opt_out.coverable(gain), 'enters-gain-life')
        self.assertEqual(opt_out.coverable(legend), 'keyword')
        self.assertIsNone(opt_out.coverable({**gain, 'layout': 'transform'}))
        self.assertIsNone(opt_out.coverable(card('Vanilla', '')))
        measured = opt_out.measure([gain, legend], proven_features.features(), ['enters-gain-life', 'legend-rule'])
        self.assertEqual((measured['enters-gain-life']['coverable'], measured['enters-gain-life']['kinds']),
                         (1, {'enters-gain-life': 1}))
        self.assertEqual((measured['legend-rule']['cards'], measured['legend-rule']['coverable']), (1, 0))

    def test_only_the_packets_own_none_declarations_are_weighed(self):
        base = proven_features.decode(registry())
        job = family_foundation(['world-rule'])
        self.assertEqual(opt_out.declared(base, base, job), ['world-rule'])
        self.assertEqual(opt_out.declared(entries(UNTEMPLATED), base, job), ['shadow', 'world-rule'])
        self.assertEqual(opt_out.declared(entries(UNTEMPLATED), base, family_foundation(['trample'])), ['shadow'])
        self.assertEqual(opt_out.declared(base, base, family_foundation(['trample'])), [])
        # An entry older than the field declares nothing, so trusted tooling's decision is not an opt-out.
        bare = proven_features.decode(registry(lambda features: [
            named(features, 'world-rule').pop(key) for key in ('template', 'template_reason')]))
        self.assertEqual(opt_out.declared(bare, bare, job), [])

    def test_the_guidance_tells_a_model_reviewer_what_the_native_review_would_decide(self):
        self.assertEqual(opt_out.guidance({}), '')
        measured = opt_out.measure([shade(index) for index in range(12)], entries(UNTEMPLATED), ['shadow'])
        text = opt_out.guidance(measured)
        self.assertIn('shadow holds 12 pending cards, 12 of which', text)
        self.assertIn('over the threshold', text)
        self.assertIn('Accept an over-threshold declaration only when', text)


class PoolTests(unittest.TestCase):
    """The pool is read from the base's Git objects and trusted tooling's pinned Oracle snapshot."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / 'repo'
        self.cards = [shade(0), shade(1), shade(2), card('Verified', 'Flying', keywords=['Flying']),
                      card('Supported', 'Trample', keywords=['Trample'])]
        ids = [value['oracle_id'] for value in self.cards]
        sets = self.repo / 'fixtures/cards/sets'
        for code, rows in (('AAA', [(ids[0], 'parsed'), (ids[3], 'parsed'), (ids[4], 'supported')]),
                           ('BBB', [(ids[0], 'unsupported'), (ids[1], 'unsupported'), (ids[3], 'parsed')])):
            (sets / code).mkdir(parents=True)
            (sets / code / 'audit.json').write_text(json.dumps(
                {'cards': [{'oracle_id': identity, 'status': status} for identity, status in rows]}))
        shard = self.repo / 'fixtures/card-support/AAA/cards' / ids[3][:2] / (ids[3] + '.json')
        shard.parent.mkdir(parents=True)
        shard.write_text(json.dumps({'oracle_id': ids[3], 'verification_status': 'verified'}, indent=2))
        self.snapshot = self.root / 'oracle-cards.jsonl.gz'
        lines = [json.dumps(value, separators=(',', ':')) for value in self.cards]
        self.snapshot.write_bytes(gzip.compress('\n'.join(lines).encode()))
        digest = hashlib.sha256(self.snapshot.read_bytes()).hexdigest()
        (self.repo / 'research').mkdir()
        (self.repo / opt_out.MANIFEST).write_text(json.dumps({'entries': {'oracle_cards': {'sha256': digest}}}))
        for arguments in (('init', '-q'), ('add', '--all'),
                          ('-c', 'user.name=T', '-c', 'user.email=t@example.invalid', 'commit', '-qm', 'base')):
            subprocess.run(('git', *arguments), cwd=self.repo, check=True)
        self.base = subprocess.run(('git', 'rev-parse', 'HEAD'), cwd=self.repo, check=True, text=True,
                                   stdout=subprocess.PIPE).stdout.strip()

    def test_it_reads_each_pending_card_once_with_its_oracle_source(self):
        # The third shade is in no audit, the verified card is done and the supported one is not pending.
        self.assertEqual(opt_out.pending_identities(self.repo, self.base),
                         {self.cards[0]['oracle_id'], self.cards[1]['oracle_id']})
        opt_out._POOLS.clear()
        self.addCleanup(opt_out._POOLS.clear)
        pool = opt_out.pending_pool(self.repo, self.base, self.snapshot)
        self.assertEqual(sorted(value['name'] for value in pool), ['Shade 0', 'Shade 1'])

    def test_it_refuses_a_snapshot_the_base_does_not_pin(self):
        self.snapshot.write_bytes(gzip.compress(b''))
        with self.assertRaisesRegex(ValueError, "differs from the base's pinned Oracle snapshot"):
            opt_out.snapshot_sources(self.repo, self.base, set(), self.snapshot)
        with self.assertRaisesRegex(ValueError, 'needs research/snapshots/oracle-cards.jsonl.gz'):
            opt_out.snapshot_sources(self.repo, self.base, set(), self.root / 'absent.gz')


if __name__ == '__main__':
    unittest.main()
