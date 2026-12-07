"""A case the batch changed that the compliance adapter cannot parse fails the preflight first, in seconds."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_case_parse as case_parse
import card_agent_integrator_preflight as preflight
from card_agent_paths import ROOT

CASE = '''compliance = 3;
id = "foundation.turn.next_upkeep_draw_from_entry";
case = "A generic creature's entry trigger schedules one next-upkeep draw";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:7", "creature", "delayed-trigger", "draw", "enters", "upkeep"];
covers = ["121.1", "503.1", "603.1", "603.7", "608.2c"];

definitions {
  card @creature {
    name = "Generic Delayed Draw Creature";
    types = [creature];
    power = 1;
    toughness = 1;
    abilities { trigger source_enters schedule_draw_next_upkeep; }
  }
}

state {
  turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }
  priority { holder = A; started_with = A; passed = []; }
  card @creature as $creature { owner = A; zone = hand; }
  card "Mountain" as $draw_card { owner = A; zone = library; }
}

actions {
  A cast $creature;
  A pass priority;
  B pass priority;
  A pass priority;
  B pass priority;
  B pass priority;
  A pass priority;
}
'''
CHECK = '''legal;
A.cards_drawn = 1;
$draw_card.zone = A.hand;
$creature.zone = battlefield;
turn.active_player = B;
turn.step = upkeep;
stack.objects = [];
'''
UNSUPPORTED_DRAW = 'trigger source_enters draw 1;'
# What the adapter's `expand` prints for UNSUPPORTED_DRAW in this case (crates/vizier-compliance/src/parse),
# exit 2; the stand-in adapter below repeats it so these tests need no Rust build.
ADAPTER_MESSAGE = '<stdin>:16:17: trigger requires a supported typed event, filter, and effect'
ADAPTER = f'''#!/usr/bin/env python3
import sys
assert sys.argv[1:] == ['expand'], sys.argv
source = sys.stdin.read()
if {UNSUPPORTED_DRAW!r} in source:
    sys.stdout.write({ADAPTER_MESSAGE!r})
    sys.exit(2)
sys.stdout.write('expanded\\n')
'''
CARGO = '''#!/bin/sh
echo "$@" >> "$CASE_PARSE_CARGO_CALLS"
target=${CARGO_TARGET_DIR:-$PWD/target}
mkdir -p "$target/debug"
cp "$CASE_PARSE_ADAPTER" "$target/debug/vizier-compliance-adapter"
chmod +x "$target/debug/vizier-compliance-adapter"
'''


class CaseParseTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name).resolve()
        self.root = self.home / 'worktree'
        self.evidence = self.home / 'preflight'
        shutil.copytree(ROOT / 'compliance/runner/mtg_compliance', self.root / 'compliance/runner/mtg_compliance',
                        ignore=shutil.ignore_patterns('__pycache__'))
        (self.root / 'Cargo.toml').write_text('')
        (self.root / 'Cargo.lock').write_text('')
        (self.root / 'crates').mkdir()
        (self.root / 'crates/lib.rs').write_text('')
        (self.root / 'scripts').mkdir()
        (self.root / 'scripts/run-rust-tests.py').write_text('import sys\nsys.exit(0)\n')
        (self.root / '.gitignore').write_text('target/\n__pycache__/\n')
        tools = self.home / 'bin'
        tools.mkdir()
        (tools / 'cargo').write_text(CARGO)
        (tools / 'cargo').chmod(0o755)
        (self.home / 'adapter').write_text(ADAPTER)
        self.calls = self.home / 'cargo-calls.txt'
        self.environment = {**os.environ, 'PATH': f"{tools}{os.pathsep}{os.environ['PATH']}",
                            'CASE_PARSE_CARGO_CALLS': str(self.calls), 'CASE_PARSE_ADAPTER': str(self.home / 'adapter')}
        self.environment.pop('CARGO_TARGET_DIR', None)
        self.environment.pop('VIZIER_CARD_BUILD_JOBS', None)
        # An unchanged case elsewhere in the tree that no longer parses: the batch's scope is its own changes.
        self.write_case('compliance/cases/foundation/99-other/old-broken.mtg', 'foundation.other.old_broken',
                        broken=True)
        self.git('init', '-q')
        self.commit()
        self.base = self.git('rev-parse', 'HEAD')

    def git(self, *arguments):
        return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments),
                              cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self):
        self.git('add', '-A')
        self.git('commit', '-qm', 'change', '--allow-empty')

    def write_case(self, path, case_id, *, broken=False):
        """Write a fixture whose legacy draw trigger can be refused by the adapter."""
        source = CASE.replace('foundation.turn.next_upkeep_draw_from_entry', case_id)
        if broken:
            source = source.replace('trigger source_enters schedule_draw_next_upkeep;', UNSUPPORTED_DRAW)
            self.assertIn(UNSUPPORTED_DRAW, source)
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(source)
        target.with_suffix('.check').write_text(CHECK)

    def parse(self):
        return case_parse.check(self.root, self.base, self.home / 'case-parse.log', environment=self.environment)

    def narrow(self):
        """The gate's own narrow stages are stubbed to pass, and the case runs that follow a passing parse are
        another module's (test_card_agent_integrator_conformance); case-parse is the only stage that can fail."""
        ran = ([], {'lane': 'release', 'cases': 0, 'log': str(self.evidence / 'stub.log')})
        with mock.patch.object(preflight, 'NARROW_STAGES', (('lint', ('true',)),)), \
                mock.patch.object(preflight.conformance, 'check_changed', return_value=ran), \
                mock.patch.object(preflight.conformance, 'check_all', return_value=ran):
            return preflight.narrow(self.root, self.evidence, environment=self.environment, base=self.base)

    def test_a_changed_case_the_adapter_refuses_fails_with_its_message_and_narrow_records_no_pass(self):
        self.write_case('compliance/cases/foundation/07-turn/draw-on-entry.mtg', 'foundation.turn.draw_on_entry',
                        broken=True)
        self.commit()
        found, summary = self.parse()
        self.assertEqual(found, [{'check': 'case-parse', 'path': 'compliance/cases/foundation/07-turn/draw-on-entry.mtg',
                                  'message': 'compliance/cases/foundation/07-turn/draw-on-entry.mtg'
                                             + ADAPTER_MESSAGE.removeprefix('<stdin>')}])
        self.assertEqual(summary['cases'], 1)
        self.assertIn('-p vizier-compliance --bin vizier-compliance-adapter', self.calls.read_text())
        result = self.narrow()
        self.assertEqual(result['status'], 'failed')
        self.assertEqual(result['failures'][0], found[0])      # the first stage's finding leads the report
        self.assertIn(str(self.evidence / 'narrow-case-parse.log'), result['logs'])
        self.assertIn('adapter FAILED', (self.evidence / 'narrow-case-parse.log').read_text())
        self.assertFalse((self.evidence / preflight.NARROW_RECORD).exists())

    def test_a_valid_changed_case_passes_and_an_unchanged_broken_one_is_not_parsed(self):
        self.write_case('compliance/cases/foundation/07-turn/draw-on-entry.mtg', 'foundation.turn.draw_on_entry')
        self.commit()
        found, summary = self.parse()
        self.assertEqual((found, summary['cases']), ([], 1))
        log = (self.home / 'case-parse.log').read_text()
        self.assertIn('adapter ok compliance/cases/foundation/07-turn/draw-on-entry.mtg', log)
        self.assertNotIn('old-broken', log)
        result = self.narrow()
        self.assertEqual((result['status'], result['case_parse']['cases']), ('passed', 1))
        self.assertTrue((self.evidence / preflight.NARROW_RECORD).is_file())

    def test_a_changed_check_parses_its_pair_and_the_runner_refuses_before_the_adapter_runs(self):
        check = self.root / 'compliance/cases/foundation/99-other/old-broken.check'
        check.write_text(check.read_text() + 'this is not an expectation\n')
        self.commit()
        found, _ = self.parse()
        self.assertEqual([item['path'] for item in found], ['compliance/cases/foundation/99-other/old-broken.mtg'])
        self.assertIn('old-broken.check', found[0]['message'])
        self.assertFalse(self.calls.exists())                 # nothing left for the adapter, so nothing is built

    def test_a_batch_that_changes_no_case_builds_nothing(self):
        (self.root / 'crates/lib.rs').write_text('// changed\n')
        self.commit()
        self.assertEqual(self.parse()[0], [])
        self.assertFalse(self.calls.exists())

    def test_the_full_gate_parses_the_changed_cases_after_the_report_and_before_anything_else(self):
        self.write_case('compliance/cases/foundation/07-turn/draw-on-entry.mtg', 'foundation.turn.draw_on_entry',
                        broken=True)
        self.commit()
        request = {'batch': 'b1', 'round': 1, 'head': self.base, 'target': self.base, 'manifest_digest': 'd'}
        with mock.patch.dict(os.environ, {key: self.environment[key] for key in
                                          ('PATH', 'CASE_PARSE_CARGO_CALLS', 'CASE_PARSE_ADAPTER')}), \
                mock.patch.object(preflight, 'check_report', return_value={}) as checked, \
                mock.patch.object(preflight, 'admit_build', side_effect=AssertionError('build admission ran')):
            result = preflight.full({}, request, self.root, {}, self.evidence)
        self.assertEqual(result['status'], 'failed', result)
        checked.assert_called_once()                          # the report check reads Git only, so it goes first
        self.assertEqual([item['check'] for item in result['failures']], ['case-parse'])
        self.assertIn('draw-on-entry.mtg:16:17: trigger requires a supported typed event', result['failures'][0]['message'])
        self.assertIn('Nothing past the report check ran', result['next_action'])
        spans = [json.loads(line) for line in (Path(result['directory']) / 'timeline.jsonl').read_text().splitlines()]
        self.assertEqual([(span['name'], span['event']) for span in spans][1:5],
                         [('report-and-baseline', 'started'), ('report-and-baseline', 'finished'),
                          ('case-parse', 'started'), ('case-parse', 'finished')])
        self.assertEqual(spans[4]['status'], 'failed')
        # Once the case parses, the gate goes on to its resource and build admission.
        self.write_case('compliance/cases/foundation/07-turn/draw-on-entry.mtg', 'foundation.turn.draw_on_entry')
        self.commit()
        with mock.patch.dict(os.environ, {key: self.environment[key] for key in
                                          ('PATH', 'CASE_PARSE_CARGO_CALLS', 'CASE_PARSE_ADAPTER')}), \
                mock.patch.object(preflight, 'check_report', return_value={}), \
                mock.patch('card_agent_integrator_lease.require_parent', side_effect=ValueError('resource reached')):
            result = preflight.full({}, {**request, 'integration_resource': {'held_by': 'b1'}}, self.root, {},
                                    self.evidence)
        self.assertEqual(result['failures'][0]['message'], 'resource reached')
        self.assertEqual(result['case_parse']['cases'], 1)


if __name__ == '__main__':
    unittest.main()
