"""Preserve packet obligations while sharing actual focused-check owners."""

from contextlib import ExitStack, redirect_stdout
import copy
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

import card_agent_packet_union as union
import card_agent_optimistic_execution as execution
import card_agent_reports as reports
from test_card_agent_workflow import card_tools, implementation_job
from test_card_agent_case_evidence import HEADER


class PacketUnionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve() / 'repo'
        self.root.mkdir()
        (self.root / '.gitignore').write_text('/target\n')
        for args in (('init', '-q'), ('config', 'user.email', 'test@example.com'),
                     ('config', 'user.name', 'Test')):
            subprocess.run(('git', *args), cwd=self.root, check=True)
        environment = patch.dict(os.environ, {'VIZIER_CARD_AGENT_EXECUTOR': '1',
                                              'CARGO_TARGET_DIR': str(self.root / 'target')})
        environment.start()
        self.addCleanup(environment.stop)
        output = redirect_stdout(io.StringIO())
        output.__enter__()
        self.addCleanup(output.__exit__, None, None, None)

    def jobs(self, count=4, *, modes=None, sets=None):
        jobs = []
        for number in range(count):
            code = sets[number] if sets else 'DRK'
            kind = modes[number] if modes else 'typed-foundation'
            job = implementation_job(kind)
            name = f'Card {number}'
            oracle = f'{number + 1:08x}-1111-4111-8111-111111111111'
            case = f'set.{code}.card_{number}'
            job.update(job_id=f'packet-{number}', set_code=code, base_commit='a' * 40)
            job['cards'] = [{'oracle_id': oracle, 'name': name, 'case_id': case,
                             'case_path': f'compliance/cases/sets/{code}/card-{number}.mtg'}]
            job['evidence']['foundation_cases'] = ['foundation.effects.shared']
            job['evidence']['set_cases'] = [case, f'foundation.effects.extra_{number}']
            path = self.root / job['cards'][0]['case_path']
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(HEADER.replace('set.FEM.hymn_to_tourach', case).replace('Hymn to Tourach', name)
                            + f'state {{}} actions {{ A cast "{name}"; }}')
            jobs.append(job)
        for code in sorted({job['set_code'] for job in jobs}):
            catalog = self.root / f'fixtures/cards/sets/{code}/candidates.jsonl'
            catalog.parent.mkdir(parents=True, exist_ok=True)
            catalog.write_text(''.join(json.dumps({'oracle_id': job['cards'][0]['oracle_id'],
                                                  'name': job['cards'][0]['name']}) + '\n'
                                       for job in jobs if job['set_code'] == code))
            coverage = self.root / f'compliance/coverage/sets/{code}.conf'
            coverage.parent.mkdir(parents=True, exist_ok=True)
            coverage.write_text('set_cases=[]\n')
        for job in jobs:
            job['cohort_promotions'] = [
                {'oracle_id': sibling['cards'][0]['oracle_id'],
                 'case_ids': ['foundation.effects.shared', sibling['cards'][0]['case_id']]}
                for sibling in jobs if sibling['set_code'] == job['set_code']]
            job['cohort_pending_set_cases'] = [sibling['cards'][0]['case_id'] for sibling in jobs]
        self.commit()
        return jobs

    def shared_gate_sources(self):
        """Stand in for what needs a real tree: each gate's own pending report and the shared source checks.

        Returns the pending lists the source checks were asked for, one entry per call."""
        requested = []

        def pending(root, command, environment):
            return [command[index + 1] for index, word in enumerate(command) if word == '--pending-set-case']

        def sources(root, lists, environment, directory):
            requested.append([list(values) for values in lists])
            return {card_tools.pending_digest(values): directory / 'view' for values in lists}
        stack = ExitStack()
        self.addCleanup(stack.close)
        stack.enter_context(patch.object(card_tools, 'increment_gate_pending', side_effect=pending))
        stack.enter_context(patch.object(card_tools, 'check_increment_sources', side_effect=sources))
        return requested

    def commit(self):
        subprocess.run(('git', 'add', '.'), cwd=self.root, check=True)
        subprocess.run(('git', 'commit', '-qm', 'Fixture'), cwd=self.root, check=True)

    def test_four_packets_share_preparation_and_execute_the_union_of_original_cases(self):
        jobs = self.jobs()
        commands = []
        refreshes = []
        def refresh(root, code, *args):
            refreshes.append(code)
            return (root / f'fixtures/cards/sets/{code}/candidates.jsonl').read_bytes()
        with patch.object(card_tools, 'checked', side_effect=lambda command, *args: commands.append(command)), \
                patch.object(card_tools, 'check_candidate_architecture'), \
                patch.object(card_tools, 'check_exact_rust_tests') as rust, \
                patch.object(card_tools.canonical_sources, 'refresh', side_effect=refresh):
            value = union.execute(self.root, jobs, tools=card_tools)
        self.assertTrue(value['passed'])
        self.assertEqual(refreshes, ['DRK'])
        self.assertEqual(len(value['packets']), 4)
        self.assertEqual(len(value['groups']), 1)
        rust.assert_called_once()
        self.assertEqual(rust.call_args.args[1], sorted(card_tools.declared_rust_tests(jobs[0])))
        runs = [command for command in commands if '--adapter' in command]
        self.assertEqual(len(runs), 1)
        cases = {runs[0][index + 1] for index, word in enumerate(runs[0]) if word == '--case'}
        expected = set().union(*(set(packet['required_cases']) for packet in value['packets']))
        self.assertEqual(cases, expected)
        packs = [command for command in commands if command[0] == 'scripts/check-card-agent-cardpack.sh']
        self.assertEqual(len(packs), 1)
        self.assertEqual(set(packs[0][2:]), {job['cards'][0]['oracle_id'] for job in jobs})
        self.assertEqual(subprocess.check_output(('git', 'status', '--porcelain'), cwd=self.root), b'')

    def test_one_implementation_group_runs_the_source_checks_once_with_shared_adapters(self):
        """Implementation packets from several sets form one group, so formatting, the corpus check and the
        architecture check run once for the batch; the cases run once, over CASE_JOBS adapter processes."""
        jobs = self.jobs(3, sets=['DRK', 'FEM', 'ICE'])
        commands = []
        def refresh(root, code, *args):
            return (root / f'fixtures/cards/sets/{code}/candidates.jsonl').read_bytes()
        with patch.object(card_tools, 'checked', side_effect=lambda command, *args: commands.append(command)), \
                patch.object(card_tools, 'check_candidate_architecture') as architecture, \
                patch.object(card_tools, 'check_exact_rust_tests'), \
                patch.object(card_tools.canonical_sources, 'refresh', side_effect=refresh):
            value = union.execute(self.root, jobs, tools=card_tools)
        group, = value['groups']
        self.assertEqual(group['sets'], ['DRK', 'FEM', 'ICE'])
        formats = [command for command in commands if command[:2] == ('cargo', 'fmt')]
        corpus_checks = [command for command in commands if command[-1] == 'check']
        prepared = [command for command in commands if 'prepare-compliance-corpus.py' in str(command)]
        runs = [command for command in commands if '--adapter' in command]
        self.assertEqual((len(formats), len(corpus_checks), architecture.call_count), (1, 1, 1))
        self.assertEqual((len(prepared), len(runs)), (1, 1))
        self.assertTrue(all(run[run.index('--jobs') + 1] == str(union.CASE_JOBS) for run in runs))
        # The union's cases get the editor check's liveness timeout through the shared function.
        self.assertTrue(all(run[run.index('--timeout') + 1] == str(card_tools.DEFAULT_CASE_TIMEOUT_SECONDS)
                            for run in runs))

    def test_the_corpus_run_alone_gets_the_corpus_stage_deadline(self):
        """The native review of migration-template-unit-4e3233c1 (2026-10-29) failed when its run of all 16,940
        cases outlasted the generic 1800 s stage deadline that the editor's identical run had met. The corpus run
        has its own deadline; every other stage keeps the generic one."""
        jobs = self.jobs(3, sets=['DRK', 'FEM', 'ICE'])
        deadlines = []
        def refresh(root, code, *args):
            return (root / f'fixtures/cards/sets/{code}/candidates.jsonl').read_bytes()
        def checked(command, *args):
            deadlines.append((command, getattr(card_tools._DEADLINE, 'seconds', None)))
        with patch.object(card_tools, 'checked', side_effect=checked), \
                patch.object(card_tools, 'check_candidate_architecture'), \
                patch.object(card_tools, 'check_exact_rust_tests'), \
                patch.object(card_tools.canonical_sources, 'refresh', side_effect=refresh):
            union.execute(self.root, jobs, tools=card_tools)
        runs = [seconds for command, seconds in deadlines if '--adapter' in command]
        self.assertEqual(runs, [card_tools.CORPUS_STAGE_SECONDS])
        self.assertTrue(all(seconds is None for command, seconds in deadlines if '--adapter' not in command))
        self.assertIsNone(getattr(card_tools._DEADLINE, 'seconds', None))

    def test_a_stage_deadline_reaches_the_bounded_run_and_never_shortens_the_configured_one(self):
        timeouts = []
        def bounded(command, **kwargs):
            timeouts.append(kwargs.get('timeout'))
            return subprocess.CompletedProcess(command, 0)
        with patch.object(card_tools, 'bounded_run', side_effect=bounded):
            card_tools.checked(('true',), self.root)
            with card_tools.stage_deadline(card_tools.CORPUS_STAGE_SECONDS):
                card_tools.checked(('true',), self.root)
            with patch.dict(os.environ, {'VIZIER_CARD_STAGE_SECONDS': '7200'}), card_tools.stage_deadline(60):
                card_tools.checked(('true',), self.root)
        self.assertEqual(timeouts, [None, card_tools.CORPUS_STAGE_SECONDS, 7200])

    def test_invalid_last_packet_fails_before_any_expensive_execution(self):
        jobs = self.jobs()
        case = self.root / jobs[-1]['cards'][0]['case_path']
        case.write_text(case.read_text().replace('A cast "Card 3"', 'A cast "Wrong Card"'))
        self.commit()
        with patch.object(card_tools, 'checked') as checked, patch.object(card_tools, 'check_exact_rust_tests') as rust:
            with self.assertRaisesRegex(ValueError, 'instantiate the catalog card'):
                union.execute(self.root, jobs, tools=card_tools)
        checked.assert_not_called()
        rust.assert_not_called()

    def test_parsed_union_keeps_required_negative_cases_separate_from_promotion_links(self):
        jobs = self.jobs(modes=['parsed-consumer'] * 4)
        self.shared_gate_sources()
        commands = []
        with patch.object(card_tools, 'checked', side_effect=lambda command, *args: commands.append(command)), \
                patch.object(card_tools, 'check_exact_rust_tests') as rust:
            result = union.execute(self.root, jobs, tools=card_tools)
        self.assertEqual(len(result['groups']), 1)
        rust.assert_called_once()
        increments = [command for command in commands if command[0] == str(card_tools.INCREMENT_GATE)]
        self.assertEqual(len(increments), 1)
        command = increments[0]
        declared = {command[index + 1] for index, word in enumerate(command) if word == '--case'}
        self.assertEqual(declared, set().union(*(set(card_tools.declared_cases(job)) for job in jobs)))
        self.assertTrue({f'foundation.effects.extra_{number}' for number in range(4)}.issubset(declared))

    def test_execution_failure_prevents_promotion_and_report_credit(self):
        jobs = self.jobs()
        with patch.object(card_tools, 'checked') as checked, \
                patch.object(card_tools, 'check_candidate_architecture'), \
                patch.object(card_tools, 'check_exact_rust_tests', side_effect=ValueError('declared test failed')):
            with self.assertRaisesRegex(ValueError, 'declared test failed'):
                union.execute(self.root, jobs, tools=card_tools)
        self.assertFalse(any('scripts/card_promotion.py' in call.args[0] for call in checked.call_args_list))

    def test_parsed_contracts_keep_one_group_per_set_and_implementation_shares_one(self):
        """Implementation packets' cards may come from several sets; their check promotes each set it touches."""
        jobs = self.jobs(modes=['typed-foundation', 'parsed-consumer'] * 2, sets=['DRK', 'DRK', 'FEM', 'FEM'])
        self.shared_gate_sources()
        commands = []
        with patch.object(card_tools, 'check_implementation_obligations') as implementation, \
                patch.object(card_tools, 'checked', side_effect=lambda command, *args: commands.append(command)), \
                patch.object(card_tools, 'check_exact_rust_tests'), \
                patch.dict(os.environ, {union.WORKERS_VARIABLE: '1'}):
            value = union.execute(self.root, jobs, tools=card_tools)
        self.assertEqual([(group['mode'], group['sets']) for group in value['groups']],
                         [('implementation', ['DRK', 'FEM']), ('parsed', ['DRK']), ('parsed', ['FEM'])])
        gates = [command for command in commands if command[0] == str(card_tools.INCREMENT_GATE)]
        self.assertEqual([command[command.index('--set-code') + 1] for command in gates], ['DRK', 'FEM'])
        for command in gates:
            code = command[command.index('--set-code') + 1]
            self.assertEqual({command[index + 1].split('=')[0] for index, word in enumerate(command)
                              if word == '--promote'},
                             {job['cards'][0]['oracle_id'] for job in jobs if job['set_code'] == code})
        call, = implementation.call_args_list   # this fixture's cohort promotions name every card of each set
        self.assertEqual({row[0] for row in call.args[2]}, {job['cards'][0]['oracle_id'] for job in jobs})

    def test_a_packet_spanning_sets_promotes_and_packs_each_set_once(self):
        drk, fem = self.jobs(2, sets=['DRK', 'FEM'])
        job = copy.deepcopy(drk)
        for member, code in ((drk, 'DRK'), (fem, 'FEM')):
            member['cards'][0]['source'] = {'set': code}
        job['cards'] = drk['cards'] + fem['cards']
        job['evidence']['set_cases'] = drk['evidence']['set_cases'] + fem['evidence']['set_cases']
        job['cohort_promotions'] = [
            {'oracle_id': card['oracle_id'], 'case_ids': ['foundation.effects.shared', card['case_id']]}
            for card in job['cards']]
        job['cohort_pending_set_cases'] = [card['case_id'] for card in job['cards']]
        commands, refreshes = [], []

        def refresh(root, code, *args):
            refreshes.append(code)
            return (root / f'fixtures/cards/sets/{code}/candidates.jsonl').read_bytes()
        with patch.object(card_tools, 'checked', side_effect=lambda command, *args: commands.append(command)), \
                patch.object(card_tools, 'check_candidate_architecture'), \
                patch.object(card_tools, 'check_exact_rust_tests'), \
                patch.object(card_tools.canonical_sources, 'refresh', side_effect=refresh):
            value = union.execute(self.root, [job], tools=card_tools)
        group, = value['groups']
        self.assertEqual((group['set_code'], group['sets']), ('DRK', ['DRK', 'FEM']))
        self.assertEqual(sorted(refreshes), ['DRK', 'FEM'])
        runs = [command for command in commands if '--adapter' in command]
        self.assertEqual(len(runs), 1)
        self.assertTrue({card['case_id'] for card in job['cards']} <= set(runs[0]))
        promotions = {command[command.index('--set-code') + 1]: command for command in commands
                      if 'scripts/card_promotion.py' in command}
        packs = {command[1]: command[2:] for command in commands
                 if command[0] == 'scripts/check-card-agent-cardpack.sh'}
        for card, code in zip(job['cards'], ('DRK', 'FEM')):
            self.assertIn(f"{card['oracle_id']}=foundation.effects.shared,{card['case_id']}", promotions[code])
            self.assertEqual(packs[code], (card['oracle_id'],))
        union.require_group_coverage(value)
        # A card-less job shares a group without a card to place its set there; its cases still must be covered.
        fix = {**value['packets'][0], 'job_id': 'discovery-fix', 'set_code': 'XDS', 'cards': [],
               'required_cases': [], 'rust_tests': []}
        joined = {**value, 'packets': value['packets'] + [fix], 'groups': [
            {**group, 'jobs': group['jobs'] + ['discovery-fix']} for group in value['groups']]}
        union.require_group_coverage(joined)
        fix['required_cases'] = ['foundation.effects.unrun']
        with self.assertRaisesRegex(ValueError, 'omitted required case coverage'):
            union.require_group_coverage(joined)
        # A report from before groups had `sets` names one set per group, and still checks.
        union.require_group_coverage({**value, 'groups': [
            {key: item for key, item in group.items() if key != 'sets'} for group in value['groups']]})

    def parsed_run(self, jobs, workers, *, delays=None, fail=()):
        """Run the union with each gate run replaced by a timed stand-in that prints, as the gate does.

        `delays` holds each set's run time, `fail` the sets whose run fails. Returns the report or the
        raised error, the executed commands, the printed output, the most runs at once and the most
        runs of one set at once."""
        self.shared_gate_sources()
        commands, lock = [], threading.Lock()
        active, peak, by_set, set_peak = [0], [0], {}, [0]

        def gate(command, *args):
            command = list(command)
            code = command[command.index('--set-code') + 1] if '--set-code' in command else command[1]
            with lock:
                active[0] += 1
                by_set[code] = by_set.get(code, 0) + 1
                peak[0], set_peak[0] = max(peak[0], active[0]), max(set_peak[0], by_set[code])
            try:
                time.sleep((delays or {}).get(code, 0))
                card_tools.say(f'{code} focused increment gate passed')
                if '--derived-root' in command:   # a fresh directory per union
                    command[command.index('--derived-root') + 1] = 'VIEW'
                with lock:
                    commands.append(command)
                if code in fail:
                    raise subprocess.CalledProcessError(1, command)
            finally:
                with lock:
                    active[0] -= 1
                    by_set[code] -= 1
        output, result = io.StringIO(), None
        # The check lock's wait time is the only line that may differ between two runs.
        with patch.object(card_tools, 'checked', side_effect=gate), \
                patch.object(card_tools, 'check_exact_rust_tests'), \
                patch.dict(os.environ, {union.WORKERS_VARIABLE: str(workers)}), redirect_stdout(output):
            try:
                result = union.execute(self.root, jobs, tools=card_tools)
            except subprocess.CalledProcessError as error:
                result = error
        printed = '\n'.join(line for line in output.getvalue().splitlines() if not line.startswith('check lock'))
        return result, commands, printed, peak[0], set_peak[0]

    def test_a_conversion_checks_its_printings_sets_not_the_migration_set(self):
        """Batch 2b23a297 (2026-10-15): the Anaba Bodyguard conversion's epoch job had an empty cohort list, so the
        union ran its cases under XMG and asked for fixtures/card-support/XMG/collection.json."""
        import card_agent_migration_conversion as conversion
        import card_agent_migration_planner as planner
        from test_card_agent_migration_conversion import plan_row, sha
        rows = []
        for code in ('10E', '6ED'):
            path = f'compliance/cases/sets/{code}/anaba-bodyguard'
            rows.append(plan_row(set=code, name='Anaba Bodyguard', hand_cases=['set.10E.anaba-bodyguard'], outputs={
                'case_ids': [f'set.{code}.anaba-bodyguard', f'set.{code}.anaba-bodyguard.first-strike'],
                'foundation_cases': ['foundation.combat.first_strike'],
                'files': {f'{path}.mtg': sha(code), f'{path}.check': sha(code)},
                'instances': {f'set.{code}.anaba-bodyguard.first-strike':
                              {'template': 'foundation.combat.first_strike', 'bindings': {}}},
                'deleted': [], 'instance_only': True}))
        job = planner.conversion_job('a' * 40, planner.conversions({'cards': rows})[0], '/m.json', 'c' * 64)
        job['cohort_promotions'] = []   # what the epoch build gives a card-less job
        with patch.object(card_tools, 'check_assigned_cases'), patch.object(conversion, 'check_outputs'), \
                patch.object(card_tools, 'case_is_indexed', return_value=True):
            value = union.plan(self.root, [job], card_tools)
            group, = value['groups']
            self.assertEqual(len(group['promotions']), 2)
            runs = card_tools.parsed_gate_runs(self.root, group['set_code'], group['promotions'], group['cases'],
                                               group['pending'])
        self.assertEqual([code for code, _, _ in runs], ['10E', '6ED'])
        for code, _, command in runs:
            cases = [command[index + 1] for index, word in enumerate(command) if word == '--case']
            self.assertIn(f'set.{code}.anaba-bodyguard.first-strike', cases)
            self.assertIn('foundation.combat.first_strike', cases)
        union.require_group_coverage(value)

    def test_a_selection_with_nothing_to_promote_or_require_runs_no_gate(self):
        """migration-text-form-bbe13c15 (2026-10-16) assigns no card and no case; its parsed check ran the gate
        under XMG with an empty selection, which the gate refuses at its argument guard."""
        self.assertEqual(card_tools.parsed_gate_runs(self.root, 'XMG', [], [], []), [])
        runs = card_tools.parsed_gate_runs(self.root, 'XDS', [], ['foundation.discovery.abc'], [])
        self.assertEqual([(code, members) for code, members, _ in runs], [('XDS', [])])
        self.assertIn('foundation.discovery.abc', runs[0][2])

    def test_parallel_parsed_groups_report_and_print_what_the_serial_union_does(self):
        """Later groups finish first here; the report, the commands and the printed order do not change."""
        jobs = self.jobs(5, modes=['parsed-consumer'] * 5, sets=['DRK', 'DRK', 'FEM', 'ICE', 'LEG'])
        delays = {'DRK': 0.3, 'FEM': 0.2, 'ICE': 0.1, 'LEG': 0}
        serial = self.parsed_run(jobs, 1, delays=delays)
        parallel = self.parsed_run(jobs, 4, delays=delays)
        self.assertTrue(serial[0]['passed'])
        self.assertEqual(parallel[0], serial[0])
        self.assertEqual(sorted(parallel[1]), sorted(serial[1]))
        self.assertEqual(parallel[2], serial[2])
        printed = [line for line in parallel[2].splitlines() if not line.startswith('Packet union plan')]
        self.assertEqual(printed, [
            'Checking packet union: packet-0, packet-1', 'DRK focused increment gate passed',
            'Checking packet union: packet-2', 'FEM focused increment gate passed',
            'Checking packet union: packet-3', 'ICE focused increment gate passed',
            'Checking packet union: packet-4', 'LEG focused increment gate passed'])
        self.assertEqual(serial[3], 1)
        self.assertIn(parallel[3], (2, 3, 4))
        # Every run reads the view its own pending cases were checked for.
        for command in parallel[1]:
            digest = command[command.index('--source-checks-passed') + 1]
            pending = [command[index + 1] for index, word in enumerate(command) if word == '--pending-set-case']
            self.assertEqual(digest, card_tools.pending_digest(pending))
        self.assertEqual(json.dumps(parallel[0], sort_keys=True), json.dumps(serial[0], sort_keys=True))

    def test_the_earliest_failing_group_is_reported_and_no_later_group_starts(self):
        jobs = self.jobs(4, modes=['parsed-consumer'] * 4, sets=['DRK', 'FEM', 'ICE', 'LEG'])
        delays = {'DRK': 0.3, 'FEM': 0.05, 'ICE': 0.01, 'LEG': 0}
        serial = self.parsed_run(jobs, 1, delays=delays, fail={'FEM', 'ICE'})
        parallel = self.parsed_run(jobs, 2, delays=delays, fail={'FEM', 'ICE'})
        for error, commands, output, *_ in (serial, parallel):
            self.assertIsInstance(error, subprocess.CalledProcessError)
            self.assertEqual(error.cmd, serial[0].cmd)
            self.assertEqual(error.cmd[error.cmd.index('--set-code') + 1], 'FEM')
            # The earlier group still finished; nothing after the failure started.
            self.assertEqual(sorted(command[command.index('--set-code') + 1] for command in commands),
                             ['DRK', 'FEM'])
            self.assertEqual(output, serial[2])
        # A later group that is already running when an earlier one fails is still not the one reported.
        wide = self.parsed_run(jobs, 4, delays=delays, fail={'FEM', 'ICE'})
        self.assertEqual(wide[0].cmd, serial[0].cmd)

    def test_the_pool_bound_is_honoured(self):
        jobs = self.jobs(6, modes=['parsed-consumer'] * 6, sets=['DRK', 'FEM', 'ICE', 'LEG', 'MIR', 'VIS'])
        result, commands, _, peak, _ = self.parsed_run(jobs, 2, delays=dict.fromkeys(
            ('DRK', 'FEM', 'ICE', 'LEG', 'MIR', 'VIS'), 0.1))
        self.assertTrue(result['passed'])
        self.assertEqual((len(commands), peak), (6, 2))

    def test_groups_that_write_the_same_set_never_run_at_once(self):
        """A packet whose cards span DRK and FEM runs a FEM gate too; it never overlaps the FEM group."""
        drk, fem, ice = self.jobs(3, modes=['parsed-consumer'] * 3, sets=['DRK', 'FEM', 'ICE'])
        spanning = copy.deepcopy(drk)
        extra = {**copy.deepcopy(fem['cards'][0]), 'oracle_id': 'aaaaaaaa-1111-4111-8111-111111111111',
                 'source': {'set': 'FEM'}}
        spanning['cards'] = drk['cards'] + [extra]
        spanning['cohort_promotions'] = [
            {'oracle_id': card['oracle_id'], 'case_ids': ['foundation.effects.shared', card['case_id']]}
            for card in spanning['cards']]
        with patch.object(card_tools, 'check_assigned_cases'):
            result, commands, _, peak, set_peak = self.parsed_run(
                [spanning, fem, ice], 3, delays={'DRK': 0.2, 'FEM': 0.2, 'ICE': 0.3})
        self.assertTrue(result['passed'])
        self.assertEqual(sorted(command[command.index('--set-code') + 1] for command in commands),
                         ['DRK', 'FEM', 'FEM', 'ICE'])
        self.assertEqual((peak, set_peak), (2, 1))

    def test_a_stop_request_starts_no_further_group_or_command(self):
        started, stop = [], {}

        def task(index):
            started.append(index)
            stop['request'] = {'signal': 'SIGTERM'}
            time.sleep(0.05)
        with patch.object(card_tools, 'stop_requested', side_effect=lambda: stop.get('request')):
            with self.assertRaisesRegex(subprocess.CalledProcessError, 'stop was requested before every check'):
                card_tools.run_ordered([({f'S{index}'}, lambda index=index: task(index)) for index in range(5)], 2)
            with self.assertRaisesRegex(subprocess.CalledProcessError, 'before this command started'):
                card_tools.checked(('true',), self.root)
        # Either worker may observe the stop before the scheduler starts its
        # peer; a requested stop must never launch a later task.
        self.assertTrue(started)
        self.assertEqual(sorted(started), list(range(len(started))))
        self.assertLessEqual(len(started), 2)

    def test_worker_count_defaults_to_a_quarter_of_the_host_and_refuses_bad_overrides(self):
        with patch.object(os, 'cpu_count', return_value=32):
            self.assertEqual(union.workers({}), 8)
        with patch.object(os, 'cpu_count', return_value=12):
            self.assertEqual(union.workers({}), 3)
        with patch.object(os, 'cpu_count', return_value=2):
            self.assertEqual(union.workers({}), 1)
        self.assertEqual(union.workers({union.WORKERS_VARIABLE: '3'}), 3)
        for value in ('0', '33', '-1', 'eight', ''):
            with self.subTest(value=value), self.assertRaisesRegex(ValueError, union.WORKERS_VARIABLE):
                union.workers({union.WORKERS_VARIABLE: value})

    def test_a_systemic_source_checks_each_group_serially_as_before(self):
        jobs = self.jobs(2, modes=['parsed-consumer'] * 2, sets=['DRK', 'FEM'])
        with patch.object(card_tools, 'increment_gate_pending', return_value=[]), \
                patch.object(card_tools, 'check_increment_sources', return_value=None), \
                patch.object(card_tools, 'check_parsed_obligations') as parsed:
            value = union.execute(self.root, jobs, tools=card_tools)
        self.assertTrue(value['passed'])
        self.assertEqual([call.args[1] for call in parsed.call_args_list], ['DRK', 'FEM'])

    def test_an_implementation_group_refreshes_promotes_and_packs_its_sets_as_the_serial_check_does(self):
        jobs = self.jobs(3, sets=['DRK', 'FEM', 'ICE'])
        runs = {}
        for workers in (1, 4):
            commands, output = [], io.StringIO()

            def refresh(root, code, *args):
                time.sleep({'DRK': 0.2, 'FEM': 0.1}.get(code, 0))
                card_tools.say(f'refreshed {code}')
                return (root / f'fixtures/cards/sets/{code}/candidates.jsonl').read_bytes()

            def run(command, *args):
                time.sleep(0.2 if 'DRK' in command else 0)
                card_tools.say(' '.join(command[:4]))
                commands.append(tuple(command))
            with patch.object(card_tools, 'checked', side_effect=run), \
                    patch.object(card_tools, 'check_candidate_architecture'), \
                    patch.object(card_tools, 'check_exact_rust_tests'), \
                    patch.object(card_tools.canonical_sources, 'refresh', side_effect=refresh), \
                    patch.dict(os.environ, {union.WORKERS_VARIABLE: str(workers)}), redirect_stdout(output):
                value = union.execute(self.root, jobs, tools=card_tools)
            printed = [line for line in output.getvalue().splitlines() if not line.startswith('check lock')]
            runs[workers] = value, sorted(commands), printed
        self.assertEqual(runs[4][:2], runs[1][:2])
        # The sets refresh before any is prepared, so only those lines move; each group keeps its order.
        self.assertEqual(sorted(runs[4][2]), sorted(runs[1][2]))
        self.assertEqual([line for line in runs[4][2] if not line.startswith(('refreshed', 'Prepared'))],
                         [line for line in runs[1][2] if not line.startswith(('refreshed', 'Prepared'))])
        self.assertEqual([line for line in runs[4][2] if line.startswith('refreshed')],
                         ['refreshed DRK', 'refreshed FEM', 'refreshed ICE'])
        self.assertEqual(subprocess.check_output(('git', 'status', '--porcelain'), cwd=self.root), b'')

    def test_derived_set_coverage_uses_committed_card_support_records(self):
        jobs = self.jobs(1)
        job = jobs[0]
        card = job['cards'][0]
        support = self.root / 'fixtures/card-support/DRK/cards' / card['oracle_id'][:2] / (
            card['oracle_id'] + '.json')
        support.parent.mkdir(parents=True)
        support.write_text(json.dumps({
            'schema': 2,
            'name': card['name'],
            'oracle_id': card['oracle_id'],
            'collector_numbers': ['1'],
            'import_status': 'compiled',
            'verification_status': 'verified',
            'foundation_cases': [],
            'set_cases': [card['case_id']],
        }))
        (self.root / 'compliance/coverage/sets/DRK.conf').unlink()
        self.commit()

        self.assertTrue(card_tools.case_is_indexed(self.root, 'DRK', card['case_id']))
        self.assertFalse(card_tools.case_is_indexed(self.root, 'DRK', 'set.DRK.not_indexed'))
        with patch.object(card_tools, 'check_implementation_obligations'):
            value = union.execute(self.root, jobs, tools=card_tools)
        self.assertEqual(value['groups'][0]['pending'], [])

    def test_source_changes_stop_before_later_groups_and_untrusted_callers_cannot_run(self):
        jobs = self.jobs(2, sets=['DRK', 'FEM'])
        with patch.object(card_tools, 'check_implementation_obligations',
                          side_effect=lambda *args, **kwargs: (self.root / 'changed').write_text('unexpected')) as action:
            with self.assertRaisesRegex(ValueError, 'clean committed'):
                union.execute(self.root, jobs, tools=card_tools)
        self.assertEqual(action.call_count, 1)
        with patch.dict(os.environ, {'VIZIER_CARD_AGENT_EXECUTOR': '0'}), self.assertRaisesRegex(ValueError, 'trusted'):
            union.execute(self.root, jobs, tools=card_tools)

    def test_report_refuses_lost_cases_rust_tests_packets_or_source_binding(self):
        jobs = self.jobs()
        manifest = {'target': 'a' * 40, 'packets': [{'job': job} for job in jobs]}
        with patch.object(card_tools, 'check_implementation_obligations'):
            result = union.execute(self.root, jobs, tools=card_tools)
        result.update(contract=union.CONTRACT, manifest_digest=union.staging.digest(manifest))
        path = self.root.parent / 'report.json'
        def check(value):
            path.write_text(json.dumps(value))
            return union.require_report(reports.describe(path), manifest,
                                        result['source']['commit'], result['source']['tree'])
        self.assertTrue(check(result)['passed'])
        mutations = [
            lambda value: value['packets'].pop(),
            lambda value: value['groups'][0]['cases'].remove('foundation.effects.extra_3'),
            lambda value: value['groups'][0]['rust_tests'].clear(),
            lambda value: value['groups'][0]['jobs'].append('packet-0'),
            lambda value: value.update(groups=None),
            lambda value: value['source'].update(commit='b' * 40),
        ]
        for mutate in mutations:
            changed = copy.deepcopy(result)
            mutate(changed)
            with self.assertRaises(ValueError):
                check(changed)

    def test_command_digest_cannot_be_used_with_changed_jobs(self):
        jobs = self.jobs()
        directory = self.root.parent / 'evidence'
        command = union.command({'packets': jobs}, jobs, directory)
        path = Path(command[command.index('--jobs') + 1])
        path.write_text(path.read_text().replace('packet-3', 'packet-x'))
        with patch.object(union, 'execute') as execute, self.assertRaisesRegex(ValueError, 'digest changed'):
            union.main(list(command[2:]))
        execute.assert_not_called()

    def test_executor_selects_one_bound_union_command_only_for_matching_tooling(self):
        jobs = self.jobs()
        manifest = {'target': 'a' * 40, 'packets': [{'job': job} for job in jobs]}
        import card_agent_validation_scope as scope
        directory = self.root.parent / 'evidence'
        with patch.object(scope, 'supported', return_value=True):
            commands = execution.validation_commands(manifest, self.root, directory)
        self.assertEqual(len(commands), 4)
        self.assertEqual(Path(commands[0][1]).name, 'card_agent_packet_union.py')
        encoded = json.loads(Path(commands[0][3]).read_text())
        self.assertEqual([job['job_id'] for job in encoded['jobs']], [job['job_id'] for job in jobs])
        with patch.object(scope, 'supported', return_value=False):
            legacy = execution.validation_commands(manifest, self.root, directory)
        self.assertEqual(len(legacy), len(jobs) + 3)

if __name__ == '__main__':
    unittest.main()
