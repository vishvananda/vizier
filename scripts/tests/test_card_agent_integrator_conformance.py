"""Narrow runs the compliance cases through the adapter the gate runs them with, budgets included."""

import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_conformance as conformance
import compliance_budget_remeasure as budget

CARGO = '''#!/bin/sh
echo "$@" >> "$CONFORMANCE_CALLS"
target=${CARGO_TARGET_DIR:-$PWD/target}
profile=debug
case " $* " in *" --release "*) profile=release;; *" --profile fast "*) profile=fast;; esac
mkdir -p "$target/$profile"
cat > "$target/$profile/vizier-compliance-adapter" <<'ADAPTER'
#!/bin/sh
[ "$1" = --oracle-pack ] && [ "$3" = check-published-pack ] || exit 1
echo "check-published-pack $2" >> "$CONFORMANCE_CALLS"
[ "$(cat "$2")" = 'published pack' ]
ADAPTER
chmod +x "$target/$profile/vizier-compliance-adapter"
'''
# The tree's own runner, stood in: `--list` prints the suite, a run prints the gate's FAIL blocks for the
# cases `compliance/failing.txt` names and records each case's CPU measurement as the real runner does, over
# the limit for the cases `compliance/slow.txt` names and, for those `compliance/slow-once.txt` names, only the
# first time a boundary measures them.
RUN = '''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
root = Path(__file__).resolve().parents[1]
Path(os.environ['CONFORMANCE_CALLS']).open('a').write('run.py ' + ' '.join(sys.argv[1:]) + '\\n')
ids = (root / 'compliance/ids.txt').read_text().split()
if '--list' in sys.argv:
    print('\\n'.join(ids))
    sys.exit(0)
if '--case' in sys.argv:
    idx = sys.argv.index('--adapter-arg=--oracle-pack') + 1
    prepared = Path(sys.argv[idx].removeprefix('--adapter-arg='))
    assert prepared.read_text() == 'published pack'
selected = [sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == '--case'] or ids
failing = (root / 'compliance/failing.txt').read_text().split()
slow = (root / 'compliance/slow.txt').read_text().split()
boundary = 'player-view' if '--adapter-arg=--player-view' in sys.argv else 'native'
for case in (root / 'compliance/slow-once.txt').read_text().split():
    marker = root / f'compliance/measured.{case}.{boundary}'
    if case in selected and not marker.exists():
        marker.write_text('')
        slow.append(case)
for case in selected:
    if case in failing:
        print(f'FAIL /derived/compliance/cases/{case.replace(".", "/")}.mtg')
        print('     expected life 20, observed 19')
        print('     Adapter RESULT diagnostic: cannot_pay')
print(f'{len(selected) - len(set(selected) & set(failing))} passed; {len(set(selected) & set(failing))} failed')
if 'VIZIER_TIMING_FILE' in os.environ:
    with open(os.environ['VIZIER_TIMING_FILE'], 'a') as out:
        for case in selected:
            out.write(json.dumps({'name': f'compliance-case:{case}', 'kind': 'compliance-case', 'clock': 'process-cpu',
                                  'boundary': boundary, 'passed': case not in failing,
                                  'elapsed_seconds': 3.1 if case in slow else 0.5, 'wall_seconds': 0.6,
                                  'limit_seconds': 2}) + '\\n')
sys.exit(1 if set(selected) & set(failing) else 0)
'''
PREPARE = '''#!/usr/bin/env python3
import sys
from pathlib import Path
Path(sys.argv[sys.argv.index('--output-root') + 1], 'compliance').mkdir(parents=True)
'''
CONFORMANCE_SH = '''#!/bin/sh
echo "run-conformance.sh $@" >> "$CONFORMANCE_CALLS"
exec python3 "$(dirname "$0")/../compliance/run.py" --root x test all --adapter "$1" --transport batch
'''


class ConformanceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name).resolve()
        self.root = self.home / 'worktree'
        for path, text in {'fixtures/cardpacks/supported-playtest.vzc': 'published pack', 'Cargo.toml': '', 'Cargo.lock': '', 'crates/lib.rs': '', '.gitignore': 'target/\n',
                           'compliance/run.py': RUN, 'compliance/ids.txt': 'foundation.turn.a\nfoundation.turn.b\nset.LEA.c\n',
                           'compliance/failing.txt': '', 'compliance/slow.txt': '', 'compliance/slow-once.txt': '',
                           'scripts/prepare-compliance-corpus.py': PREPARE, 'scripts/run-conformance.sh': CONFORMANCE_SH}.items():
            self.write(path, text)
        self.write_case('compliance/cases/foundation/07-turn/a.mtg', 'foundation.turn.a')
        tools = self.home / 'bin'
        tools.mkdir()
        (tools / 'cargo').write_text(CARGO)
        (tools / 'cargo').chmod(0o755)
        self.calls = self.home / 'calls.txt'
        self.environment = {**os.environ, 'PATH': f"{tools}{os.pathsep}{os.environ['PATH']}",
                            'CONFORMANCE_CALLS': str(self.calls)}
        for key in ('CARGO_TARGET_DIR', 'VIZIER_CARD_BUILD_JOBS', 'VIZIER_TIMING_FILE'):
            self.environment.pop(key, None)
        # The host's own load never holds a test: a quiet host unless a test says otherwise.
        load = mock.patch.object(budget, 'load_average', return_value=1.0)
        load.start()
        self.addCleanup(load.stop)
        self.git('init', '-q')
        self.base = self.commit()

    def write(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
        if path.endswith(('.py', '.sh')):
            target.chmod(0o755)

    def write_case(self, path, case_id):
        self.write(path, f'compliance = 3;\nid = "{case_id}";\ncase = "x";\n')
        self.write(str(Path(path).with_suffix('.check')), 'ok\n')

    def git(self, *arguments):
        return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments),
                              cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self):
        self.git('add', '-A')
        self.git('commit', '-qm', 'change', '--allow-empty')
        return self.git('rev-parse', 'HEAD')

    def recorded(self):
        return self.calls.read_text() if self.calls.exists() else ''

    def test_changed_and_declared_cases_run_through_the_lanes_adapter_and_failures_name_the_case(self):
        self.write_case('compliance/cases/foundation/07-turn/a.mtg', 'foundation.turn.a')   # changed
        self.write_case('compliance/cases/foundation/07-turn/b.mtg', 'foundation.turn.b')   # added
        self.write('compliance/failing.txt', 'foundation.turn.a\n')
        self.write('compliance/slow.txt', 'foundation.turn.b\n')
        (self.root / 'compliance/cases/foundation/07-turn/a.mtg').write_text('compliance = 3;\nid = "foundation.turn.a";\ncase = "y";\n')
        self.commit()
        request = {'manifest': {'packets': [{'job': {
            'cards': [{'oracle_id': 'o', 'case_id': 'set.LEA.c'}],
            'evidence': {'set_cases': ['set.LEA.c'], 'foundation_cases': ['foundation.turn.d']}}}]}}
        found, summary = conformance.check_changed(self.root, self.base, request, self.home / 'changed.log',
                                                   environment=self.environment)
        calls = self.recorded()
        self.assertIn('build --locked --manifest-path', calls)
        self.assertIn('--release -p vizier-compliance --features oracle-grammar --bin vizier-compliance-adapter', calls)
        self.assertIn('--transport batch --jobs 4 --case foundation.turn.a --case foundation.turn.b --case set.LEA.c', calls)
        self.assertIn(str(self.root / 'target/release/vizier-compliance-adapter'), calls)
        # The gate runs every case through both boundaries (batch c5a3cbb0, 2026-10-05): so does narrow.
        self.assertIn('--adapter-arg=--player-view --transport batch --jobs 4 --case foundation.turn.a', calls)
        # A case over its budget in every measurement: each boundary re-measures it twice at one job.
        self.assertEqual(calls.count('--transport batch --jobs 1 --case foundation.turn.b\n'), 4)
        self.assertEqual(calls.count('--adapter-arg=--player-view --transport batch --jobs 1 --case foundation.turn.b\n'), 2)
        self.assertEqual(calls.count('run.py'), 7)   # --list, native and PlayerView, each re-measured twice
        self.assertEqual(calls.count('check-published-pack '), 1)
        self.assertEqual((summary['lane'], summary['cases']), ('release', 4))
        messages = [item['message'] for item in found]
        self.assertTrue(all(item['check'] == 'conformance' for item in found), found)
        self.assertEqual(len(messages), 5, messages)
        self.assertIn('foundation.turn.d is not in the compliance corpus the gate runs', messages[0])
        self.assertTrue(messages[1].startswith('compliance/cases/foundation/turn/a.mtg: expected life 20'), messages[1])
        self.assertIn('Adapter RESULT diagnostic: cannot_pay', messages[1])
        self.assertIn('compliance-case:foundation.turn.b took 3.100s CPU; limit is 2.000s; over it in each of 3 '
                      'measurement(s) (3.100s at load 1.0, 3.100s at load 1.0, 3.100s at load 1.0)', messages[2])
        self.assertIn('the gate refuses a case over its CPU budget', messages[2])
        self.assertEqual(found[1]['path'], 'compliance/cases/foundation/turn/a.mtg')
        self.assertTrue(messages[3].startswith('PlayerView boundary (--player-view): compliance/cases/foundation/turn/a.mtg'), messages[3])
        self.assertEqual((found[3]['boundary'], found[3]['path']), ('player-view', 'compliance/cases/foundation/turn/a.mtg'))
        self.assertIn('PlayerView boundary (--player-view): compliance-case:foundation.turn.b took', messages[4])
        self.assertFalse(list((self.root / 'target/conformance-corpus').iterdir()))   # the derived corpus is removed

    def test_a_case_over_budget_once_passes_on_re_measure_through_its_own_boundary(self):
        """Batch 16c32c0137 (2026-10-18) failed narrow on a 2 s case measured at 8.295 s under load 85."""
        self.write_case('compliance/cases/foundation/07-turn/b.mtg', 'foundation.turn.b')
        self.write('compliance/slow-once.txt', 'foundation.turn.b\n')
        self.commit()
        found, _ = conformance.check_changed(self.root, self.base, None, self.home / 'changed.log',
                                             environment=self.environment)
        self.assertEqual(found, [])
        calls = self.recorded()
        self.assertEqual(calls.count('run.py'), 5)   # --list, native and PlayerView, each re-measured once
        self.assertIn(' --transport batch --jobs 1 --case foundation.turn.b\n', calls)
        self.assertIn('--adapter-arg=--player-view --transport batch --jobs 1 --case foundation.turn.b\n', calls)
        log = (self.home / 'changed.log').read_text()
        for boundary in ('native', 'player-view'):
            self.assertIn(f're-measured compliance-case:foundation.turn.b ({boundary}): 3.100 s CPU at load 1.0, '
                          '0.500 s CPU at load 1.0; limit 2.000 s; passes on re-measure', log)
        record, = [json.loads(line) for line in (self.home / 'changed.player-view.measurements.jsonl').read_text()
                   .splitlines() if 'turn.b' in line]
        self.assertEqual((record['elapsed_seconds'], record['limit_seconds'], record['boundary']), (0.5, 2, 'player-view'))
        self.assertEqual([row['elapsed_seconds'] for row in record['remeasure']['measurements']], [3.1, 0.5])

    def test_more_than_forty_cases_over_budget_are_refused_without_re_measuring(self):
        cases = [f'set.LEA.c{index:02}' for index in range(budget.MAX_CASES + 1)]
        self.write('compliance/ids.txt', '\n'.join(cases) + '\n')
        self.write('compliance/slow.txt', '\n'.join(cases) + '\n')
        self.commit()
        request = {'manifest': {'packets': [{'job': {'evidence': {'set_cases': cases}}}]}}
        found, _ = conformance.check_changed(self.root, self.base, request, self.home / 'changed.log',
                                             environment=self.environment)
        self.assertNotIn('--jobs 1', self.recorded())
        self.assertEqual(self.recorded().count('run.py'), 3)
        self.assertEqual(len(found), 2 * len(cases))
        for item in found:
            self.assertIn('limit is 2.000s; not re-measured: 41 cases were over their CPU budget in this run, more '
                          'than the 40 a re-measure retries, and a broad regression is not load noise', item['message'])
        self.assertIn('PlayerView boundary (--player-view): compliance-case:set.LEA.c00 took 3.100s', found[len(cases)]['message'])

    def test_a_batch_that_changes_and_declares_no_case_only_warms_the_adapter(self):
        self.write('crates/lib.rs', '// engine\n')
        self.commit()
        found, summary = conformance.check_changed(self.root, self.base, None, self.home / 'changed.log',
                                                   environment=self.environment)
        self.assertEqual((found, summary['cases']), ([], 0))
        self.assertIn('--release', self.recorded())
        self.assertNotIn('run.py', self.recorded())

    def test_the_whole_corpus_runs_as_the_gate_runs_it_and_the_native_lane_uses_the_fast_adapter(self):
        self.write('compliance/failing.txt', 'set.LEA.c\n')
        self.commit()
        found, summary = conformance.check_all(self.root, self.base, self.home / 'all.log', environment=self.environment)
        self.assertIn('run-conformance.sh fast-prebuilt --player-view', self.recorded())   # both boundaries, as the gate
        self.assertEqual(summary['lane'], 'release')
        self.assertEqual([item['path'] for item in found], ['compliance/cases/set/LEA/c.mtg'])
        self.assertIn('cannot_pay', found[0]['message'])
        self.calls.unlink()
        with mock.patch('card_agent_validation_scope.supported', return_value=True), \
                mock.patch('card_agent_validation_scope.describe', return_value={'mode': 'native'}):
            self.assertEqual(conformance.lane(self.root, self.base), 'fast')
            found, summary = conformance.check_all(self.root, self.base, self.home / 'native.log',
                                                   environment=self.environment)
        self.assertIn('--profile fast -p vizier-compliance', self.recorded())
        self.assertIn('run-conformance.sh fast-optimized-prebuilt --player-view', self.recorded())
        self.assertEqual(summary['lane'], 'fast')

    def test_a_failed_adapter_build_is_the_one_finding_and_runs_nothing(self):
        (self.home / 'bin/cargo').write_text('#!/bin/sh\necho "error: could not compile" ; exit 101\n')
        found, _ = conformance.check_changed(self.root, self.base, None, self.home / 'changed.log',
                                             environment=self.environment)
        self.assertEqual(len(found), 1)
        self.assertIn('the release compliance adapter did not build, so no case ran: error: could not compile',
                      found[0]['message'])
        self.assertFalse(self.calls.exists())


# A runner that re-measures from a plan: for each `--case`, the next planned measurement of each boundary it runs
# (both, native first, with `--paired`; `--no-boundary` writes them as a runner from before 2026-10-18 did).
PLANNED_RUNNER = """
import json, os, sys
from pathlib import Path
plan_path = Path(os.environ['REMEASURE_PLAN'])
plan = json.loads(plan_path.read_text())
Path(os.environ['REMEASURE_CALLS']).open('a').write(' '.join(sys.argv[1:]) + '\\n')
cases = [sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == '--case']
with open(os.environ['VIZIER_TIMING_FILE'], 'a') as out:
    for boundary in (('native', 'player-view') if '--paired' in sys.argv else ('native',)):
        for case in cases:
            elapsed, passed, clock = plan[f'{case}|{boundary}'].pop(0)
            record = {'name': f'compliance-case:{case}', 'kind': 'compliance-case', 'clock': clock, 'passed': passed,
                      'elapsed_seconds': elapsed, 'wall_seconds': elapsed + 1, 'limit_seconds': 6.0, 'target_seconds': 2.0}
            if '--no-boundary' in sys.argv:
                del record['passed']
            else:
                record['boundary'] = boundary
            out.write(json.dumps(record) + '\\n')
plan_path.write_text(json.dumps(plan))
print('re-measured', len(cases), 'case(s)')
"""


class Clock:
    """A monotonic clock that only `sleep` advances."""

    def __init__(self):
        self.now, self.sleeps = 1000.0, []

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.now += seconds


class RemeasureTests(unittest.TestCase):
    """The shared re-measure step `run-conformance.sh` and narrow both apply before the budget is read."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        (self.home / 'runner.py').write_text(PLANNED_RUNNER)
        self.plan, self.calls = self.home / 'plan.json', self.home / 'calls.txt'
        self.environment = {**os.environ, 'REMEASURE_PLAN': str(self.plan), 'REMEASURE_CALLS': str(self.calls)}
        self.measurements = self.home / 'measurements.jsonl'

    def record(self, case, elapsed, boundary='native', **fields):
        return {'name': f'compliance-case:{case}', 'kind': 'compliance-case', 'clock': 'process-cpu',
                'boundary': boundary, 'passed': True, 'elapsed_seconds': elapsed, 'wall_seconds': elapsed + 1,
                'limit_seconds': 6.0, 'target_seconds': 2.0, **fields}

    def remeasure(self, earlier, records, plan, *arguments, load=lambda: 2.0, clock=None):
        self.plan.write_text(json.dumps(plan))
        self.measurements.write_text(''.join(earlier) + ''.join(json.dumps(row) + '\n' for row in records))
        log, clock = io.StringIO(), clock or Clock()
        changed = budget.remeasure(self.measurements, len(earlier), (sys.executable, str(self.home / 'runner.py'),
                                   *arguments), self.environment, log, load=load, cpus=88, sleep=clock.sleep, clock=clock)
        lines = self.measurements.read_text().splitlines(keepends=True)
        return changed, lines, log.getvalue(), clock

    def test_the_load_wait_polls_every_fifteen_seconds_for_at_most_five_minutes(self):
        clock, log = Clock(), io.StringIO()
        self.assertEqual(budget.wait_for_load(log, load=lambda: 80.0, cpus=88, sleep=clock.sleep, clock=clock), 80.0)
        self.assertEqual((clock.sleeps, clock.now - 1000.0), ([15.0] * 20, 300.0))
        self.assertIn('load 80.0 was above 66.0 (0.75 x 88 CPUs); waited 300 s, load 80.0 is still above it; '
                      're-measuring regardless', log.getvalue())
        clock, loads = Clock(), iter((85.0, 70.0, 40.0))
        self.assertEqual(budget.wait_for_load(io.StringIO(), load=lambda: next(loads), cpus=88, sleep=clock.sleep,
                                              clock=clock), 40.0)
        self.assertEqual(clock.sleeps, [15.0, 15.0])
        for quiet in (66.0, None):
            clock = Clock()
            self.assertEqual(budget.wait_for_load(io.StringIO(), load=lambda: quiet, cpus=88, sleep=clock.sleep,
                                                  clock=clock), quiet)
            self.assertEqual(clock.sleeps, [])

    def test_a_loaded_host_is_waited_out_before_each_re_measure_and_the_lowest_measurement_counts(self):
        loads = iter((85.0,) + (80.0,) * 21 + (70.0, 30.0))   # after the run; twenty polls; a falling load
        earlier = ['{"name": "rust-test:x", "elapsed_seconds": 1.0}\n', 'not json\n']
        changed, lines, log, clock = self.remeasure(
            earlier, [self.record('set.PLC.heroes_remembered', 8.295), self.record('set.PLC.other', 2.1)],
            {'set.PLC.heroes_remembered|native': [[7.4, True, 'process-cpu'], [2.2, True, 'process-cpu']]},
            load=lambda: next(loads))
        self.assertEqual(lines[:2], earlier)   # what earlier stages measured stays byte for byte
        first, other = map(json.loads, lines[2:])
        self.assertEqual(other, self.record('set.PLC.other', 2.1))
        self.assertEqual((first['elapsed_seconds'], first['wall_seconds'], first['limit_seconds']), (2.2, 3.2, 6.0))
        self.assertEqual(first['remeasure'], {'measurements': [
            {'elapsed_seconds': 8.295, 'wall_seconds': 9.295, 'load_average': 85.0},
            {'elapsed_seconds': 7.4, 'wall_seconds': 8.4, 'load_average': 80.0},
            {'elapsed_seconds': 2.2, 'wall_seconds': 3.2, 'load_average': 30.0}]})
        self.assertEqual(changed, [first])
        self.assertEqual(self.calls.read_text().splitlines(), ['--jobs 1 --case set.PLC.heroes_remembered'] * 2)
        self.assertEqual(clock.sleeps, [15.0] * 20 + [15.0])   # five minutes, then one poll until the load fell
        self.assertIn('re-measured compliance-case:set.PLC.heroes_remembered (native): 8.295 s CPU at load 85.0, '
                      '7.400 s CPU at load 80.0, 2.200 s CPU at load 30.0; limit 6.000 s; passes on re-measure', log)
        self.assertIn('  re-measure | re-measured 1 case(s)', log)

    def test_a_case_over_its_limit_in_every_passing_measurement_on_its_clock_stays_over(self):
        changed, lines, log, _ = self.remeasure([], [
            self.record('set.A.slow', 6.5, 'player-view'),
            self.record('set.A.failing', 9.0, passed=False),
        ], {'set.A.slow|native': [[1.0, True, 'process-cpu']] * 2,
            'set.A.slow|player-view': [[2.0, False, 'process-cpu'], [3.0, True, 'wall']]}, '--paired')
        slow, failing = map(json.loads, lines)
        self.assertEqual(slow['elapsed_seconds'], 6.5)   # a failed run and another clock are not measurements
        self.assertEqual(slow['remeasure'], {'measurements': [{'elapsed_seconds': 6.5, 'wall_seconds': 7.5,
                                                               'load_average': 2.0}],
                                             'note': 're-measure 2 of 2 gave no passing measurement on the same clock'})
        self.assertEqual(failing, self.record('set.A.failing', 9.0, passed=False))   # it fails anyway
        self.assertIn('compliance-case:set.A.failing failed in this run; its CPU measurement is not re-measured', log)
        self.assertIn('over its limit in every measurement', log)
        self.assertEqual(self.calls.read_text().splitlines(), ['--paired --jobs 1 --case set.A.slow'] * 2)
        self.assertEqual(len(changed), 1)

    def test_a_runner_that_names_no_boundary_is_matched_by_the_order_it_writes_them(self):
        native, player_view = ({key: value for key, value in self.record('set.A.c', elapsed).items()
                                if key not in ('boundary', 'passed')} for elapsed in (1.0, 6.4))
        _, lines, _, _ = self.remeasure([], [native, player_view], {
            'set.A.c|native': [[7.0, True, 'process-cpu']], 'set.A.c|player-view': [[2.5, True, 'process-cpu']]},
            '--paired', '--no-boundary')
        self.assertEqual([json.loads(line)['elapsed_seconds'] for line in lines], [1.0, 2.5])

    def test_nothing_over_budget_runs_nothing_and_leaves_the_file_alone(self):
        changed, lines, log, _ = self.remeasure(['x\n'], [self.record('set.A.c', 6.0)], {})
        self.assertEqual((changed, log, self.calls.exists()), ([], '', False))
        self.assertEqual(lines, ['x\n', json.dumps(self.record('set.A.c', 6.0)) + '\n'])


if __name__ == '__main__':
    unittest.main()
