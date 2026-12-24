"""The migration lane's planner turns the template-unit report into card-less Sol packets, one subject at a time."""

from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_contract as contract
import card_agent_migration_planner as planner
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_driver as driver
import card_agent_optimistic_release as release
import card_agent_optimistic_resources as resources
import card_agent_provenance as provenance
import card_agent_repair_watch as repair_watch

MANA = '{M}: Add {M} or {M}.'
CYCLING = 'Cycling {M}'


def git(root, *arguments):
    return subprocess.run(('git', '-c', 'user.name=T', '-c', 'user.email=t@example.test', *arguments), cwd=root,
                          check=True, capture_output=True, text=True).stdout.strip()


def card(name, index, code='RTR'):
    return {'name': name, 'oracle_id': f'00000000-0000-4000-8000-{index:012d}', 'set': code}


def unit(text, *cards, cases=()):
    return {'unit': text, 'completes_hand_cased': len(cards), 'completes_corpus': len(cards), 'printed_by': 9,
            'exemplars': [c['name'] for c in cards], 'exemplar_cards': list(cards),
            'exemplar_cases': list(cases)}


class PlannerTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.home = Path(temporary.name)
        repo = self.home / 'repo'
        repo.mkdir()
        git(repo, 'init', '-q')
        (repo / 'README').write_text('x\n')
        git(repo, 'add', '-A')
        git(repo, 'commit', '-qm', 'base')
        self.base = git(repo, 'rev-parse', 'HEAD')
        self.database = self.home / 'staging.sqlite'
        staging.initialize(self.database, repo, self.base)
        self.intake = self.home / 'intake'
        self.intake.mkdir()
        self.manifests = self.home / 'manifests'
        self.root = self.home / 'checkout'
        (self.root / 'policy').mkdir(parents=True)
        (self.root / planner.PRIORITY).write_text(json.dumps({'schema': 1, 'template-unit': [MANA]}))
        self.guildgate = card('Azorius Guildgate', 1)
        self.report([unit(CYCLING, card('Barkhide Mauler', 2, 'AKH'), cases=['compliance/cases/sets/AKH/barkhide-mauler.mtg']),
                     unit(MANA, self.guildgate, cases=['compliance/cases/sets/RTR/azorius-guildgate.mtg'])])

    def report(self, units):
        (self.intake / planner.REPORT).write_text(json.dumps({'base': self.base, 'cards': 2, 'units': units}))

    def tick(self, slots=1, legacy=None):
        return planner.tick(self.database, self.intake, {'template-unit': slots}, manifests=self.manifests,
                            root=self.root, legacy=legacy)

    def packets(self):
        with closing(staging.connect(self.database)) as db:
            return {row[0]: (row[1], json.loads(row[2])) for row in db.execute('SELECT id, status, job FROM packets')}

    def test_the_priority_unit_becomes_one_card_less_sol_packet_reserving_its_subject(self):
        report = self.tick()
        self.assertEqual((report['status'], report['unit']), ('admitted', MANA))
        status, job = self.packets()[report['job_id']]
        contract.parse_job(job)
        subject = contract.migration_subject('template-unit', MANA)
        self.assertEqual((status, job['job_kind'], job['set_code'], job['cards'], job['execution_profile']),
                         ('queued', 'migration', 'XMG', [], 'sol-foundation-edit'))
        self.assertEqual(job['migration']['exemplars'], [self.guildgate])
        self.assertEqual(job['claims']['semantic'], [f'migration:template-unit:{subject}'])
        self.assertEqual(job['path_grant']['required'], [planner.REGISTRY])
        with closing(staging.connect(self.database)) as db:
            self.assertEqual([tuple(row) for row in db.execute('SELECT key FROM reservations')],
                             [(f'migration:template-unit:{subject}',)])
        self.assertEqual(provenance.prompt_kind(job), 'migration')
        self.assertEqual(dispatch.workload_class(json.dumps(job), 'implement'), 'migration')

    def test_one_packet_per_kind_and_a_subject_is_not_replanned_from_the_same_report(self):
        first = self.tick()
        held = self.tick()
        self.assertEqual(held['status'], 'held')
        self.assertIn('at max_migrations 1', held['reason'])
        release.release_queued(self.database, first['job_id'], approved_by='operator', reason='pulled')
        second = self.tick()   # the released subject waits for a newer report; the next unit is planned
        self.assertEqual(second['unit'], CYCLING)
        release.release_queued(self.database, second['job_id'], approved_by='operator', reason='pulled')
        self.assertIn('no template-unit unit is free', self.tick()['reason'])
        self.report([unit(MANA, self.guildgate)])   # a newer report that still ranks it re-qualifies it
        self.assertEqual(self.tick()['unit'], MANA)

    def test_a_published_subject_is_never_planned_again_but_an_operator_released_one_is(self):
        """2026-10-16: migration-template-unit-682e7f1cfcd3 published, and the next base's report still listed
        its unit, so the planner admitted the same subject again (40ce3a505); its acceptance could never pass."""
        first = self.tick()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (first['job_id'],))   # published
            db.execute('DELETE FROM reservations')
        self.report([unit(MANA, self.guildgate, cases=['compliance/cases/sets/RTR/azorius-guildgate.mtg'])])
        self.assertIn('no template-unit unit is free', self.tick()['reason'])
        with closing(staging.connect(self.database)) as db, db:   # an operator's release makes it plannable
            staging.record(db, 'packet-released-queued', {'job_id': first['job_id']})
        self.assertEqual(self.tick()['unit'], MANA)

    def test_a_landed_subject_published_and_is_never_planned_again(self):
        """A packet an operator landed on main outside staging published (card_agent_optimistic_release_landed)."""
        first = self.tick()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='released' WHERE id=?", (first['job_id'],))
            db.execute('DELETE FROM reservations')
            staging.record(db, release.LANDED_EVENT, {'job_id': first['job_id']})
        self.report([unit(MANA, self.guildgate, cases=['compliance/cases/sets/RTR/azorius-guildgate.mtg'])])
        self.assertIn('no template-unit unit is free', self.tick()['reason'])

    def test_a_base_that_advances_after_the_read_holds_and_the_next_tick_waits_for_its_report(self):
        """2026-10-16 12:42 UTC: staging's base advanced in the tick the planner admitted from the previous base's
        report; admission refused it ("admission paused or wrong pinned base") and the driver's operation failed."""
        real = planner.staging.admit_in_transaction

        def advance_then_admit(db, job):
            db.execute("UPDATE staging_config SET base=?", ('f' * 40,))
            return real(db, job)

        with mock.patch.object(planner.staging, 'admit_in_transaction', side_effect=advance_then_admit):
            held = self.tick()
        self.assertEqual((held['status'], held['reason']), ('held', planner.MOVED))
        self.assertEqual(self.packets(), {})
        with closing(staging.connect(self.database)) as db, db:   # the advance itself, which the refusal undid
            db.execute("UPDATE staging_config SET base=?", ('f' * 40,))
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()):
            self.assertIn('not the staging base', self.tick()['reason'])

    def test_off_paused_and_missing_reports_admit_nothing(self):
        self.assertIn('off', planner.tick(self.database, self.intake, {'template-unit': 0},
                                          manifests=self.manifests, root=self.root)['reason'])
        (self.intake / planner.REPORT).unlink()
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()) as spawn:
            held = self.tick()
        self.assertIn('no template-units.json', held['reason'])
        self.assertEqual((held['refresh'], spawn.call_count), ('started', 1))
        self.report([unit(MANA, self.guildgate)])
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        self.assertEqual(self.tick()['reason'], 'staging is paused')
        self.assertEqual(self.packets(), {})

    def test_a_report_of_another_base_is_refused_and_one_bounded_refresh_of_this_base_runs(self):
        self.report([unit(MANA, self.guildgate)])
        value = json.loads((self.intake / planner.REPORT).read_text())
        (self.intake / planner.REPORT).write_text(json.dumps({**value, 'base': 'e' * 40}))
        with mock.patch.object(planner, '_spawn', return_value=os.getpid()) as spawn:
            first, second = self.tick(), self.tick()
        self.assertIn('not the staging base', first['reason'])
        self.assertEqual((first['refresh'], second['refresh'], spawn.call_count), ('started', 'running', 1))
        argv = spawn.call_args.args[0]
        self.assertEqual(argv[:2], ['timeout', str(planner.REFRESH_SECONDS)])
        self.assertEqual(argv[argv.index('--base') + 1], self.base)
        self.assertEqual(argv[argv.index('--snapshots') + 1], str(self.root / planner.SNAPSHOTS))
        self.assertEqual(self.packets(), {})

    def test_a_dead_refresh_is_recorded_and_its_base_retried_only_after_the_wait(self):
        dead = 2 ** 22 + 12345   # beyond any live pid here
        spawn = mock.Mock(return_value=dead)
        self.assertEqual(planner.refresh(self.intake, '/repo', self.base, '/snap', now=100, spawn=spawn)['refresh'],
                         'started')
        later = planner.refresh(self.intake, '/repo', self.base, '/snap', now=200, spawn=spawn)
        self.assertEqual(later['refresh'], 'failed')
        self.assertIn('died', planner.refresh_status(self.intake)['error'])
        self.assertEqual(spawn.call_count, 1)
        again = planner.refresh(self.intake, '/repo', self.base, '/snap', now=200 + planner.RETRY_SECONDS, spawn=spawn)
        self.assertEqual((again['refresh'], spawn.call_count), ('started', 2))

    def test_a_refresh_writes_the_report_of_the_base_from_that_tree(self):
        source = self.home / 'source'
        (source / 'scripts').mkdir(parents=True)
        (source / 'scripts/migration-reports.py').write_text(
            'import json, subprocess, sys\nfrom pathlib import Path\n'
            'output = Path(sys.argv[sys.argv.index("--output") + 1]); output.mkdir(parents=True)\n'
            'assert Path("research/snapshots/oracle-cards.jsonl.gz").is_file()\n'
            'base = subprocess.check_output(("git", "rev-parse", "HEAD"), text=True).strip()\n'
            '(output / "template-units.json").write_text(json.dumps({"base": base, "units": []}))\n'
            'compared = "--no-compile" not in sys.argv\n'
            '(output / "text-forms.json").write_text(json.dumps({"base": base, "forms": {}, "compared": compared}))\n'
            '(output / "definitions.json").write_text(json.dumps({"base": base, "groups": []}))\n')
        (source / 'scripts/migration-template-convert.py').write_text(
            'import json, subprocess, sys\nfrom pathlib import Path\n'
            'base = subprocess.check_output(("git", "rev-parse", "HEAD"), text=True).strip()\n'
            'Path(sys.argv[sys.argv.index("--output") + 1]).write_text(json.dumps({"base": base, "cards": []}))\n')
        (source / '.gitignore').write_text('research/snapshots/*.gz\n')
        git(source, 'init', '-q')
        git(source, 'add', '-A')
        git(source, 'commit', '-qm', 'reports')
        base = git(source, 'rev-parse', 'HEAD')
        snapshots = self.home / 'snapshots'
        snapshots.mkdir()
        (snapshots / 'oracle-cards.jsonl.gz').write_bytes(b'x')
        intake = self.home / 'fresh'
        intake.mkdir()
        self.assertEqual(planner.run_refresh(intake, source, base, snapshots), 0)
        self.assertEqual(json.loads((intake / planner.REPORT).read_text())['base'], base)
        self.assertEqual(json.loads((intake / planner.PLAN).read_text()), {'base': base, 'cards': []})
        self.assertFalse(json.loads((intake / planner.FORMS).read_text())['compared'])
        self.assertEqual(json.loads((intake / planner.DEFINITIONS).read_text()), {'base': base, 'groups': []})
        self.assertEqual(planner.run_refresh(intake, source, base, snapshots, compile=True), 0)
        self.assertTrue(json.loads((intake / planner.FORMS).read_text())['compared'])
        self.assertEqual(planner.refresh_status(intake)['state'], 'done')
        # A landed base reachable only from a batch's integration ref, as the staging repository holds it.
        git(source, 'commit', '-q', '--allow-empty', '-m', 'landed')
        landed = git(source, 'rev-parse', 'HEAD')
        git(source, 'update-ref', 'refs/vizier/integration/batch/target', landed)
        git(source, 'reset', '-q', '--hard', base)
        self.assertEqual(planner.run_refresh(intake, source, landed, snapshots), 0)
        self.assertEqual(json.loads((intake / planner.REPORT).read_text())['base'], landed)
        # A base the staging repository holds under no ref at all, only as an object advance-base resolved.
        git(source, 'commit', '-q', '--allow-empty', '-m', 'unreferenced')
        unreferenced = git(source, 'rev-parse', 'HEAD')
        git(source, 'reset', '-q', '--hard', base)
        self.assertEqual(planner.run_refresh(intake, source, unreferenced, snapshots), 0)
        landed = unreferenced
        self.assertEqual(planner.run_refresh(intake, source, 'f' * 40, snapshots), 1)
        self.assertEqual(planner.refresh_status(intake)['state'], 'failed')
        self.assertEqual(json.loads((intake / planner.REPORT).read_text())['base'], landed)   # the old one stays

    def test_a_full_consolidation_backlog_holds_every_kind_instead_of_failing_the_driver(self):
        """2026-10-16: with 57 reviewed packets staging refused admission ("consolidation backlog capacity
        reached"), the planner raised, the driver reported a failed operation and the supervisor opened an
        incident."""
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET capacity=0')
        held = self.tick()
        self.assertEqual(held['status'], 'held')
        # Each kind is held by its own integration lane; a template unit joins model batches.
        self.assertIn('template-unit: consolidation backlog capacity reached (model lane 0 of 0)', held['reason'])
        self.assertEqual(self.packets(), {})
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET capacity=50')
        # The backlog filling between the planner's read and its writer is a hold too, named lane or not.
        for refusal in (planner.CAPACITY, planner.CAPACITY + ' (model lane 50 of 50)'):
            with mock.patch.object(planner.staging, 'admit_in_transaction', side_effect=ValueError(refusal)):
                raced = self.tick()
            self.assertEqual((raced['status'], raced['reason']), ('held', refusal))
        # So is staging pausing or advancing its base (a publication) between the read and the writer.
        with mock.patch.object(planner.staging, 'admit_in_transaction', side_effect=ValueError(planner.MOVED)):
            moved = self.tick()
        self.assertEqual((moved['status'], moved['reason']), ('held', planner.MOVED))
        with mock.patch.object(planner.staging, 'admit_in_transaction', side_effect=ValueError('other refusal')):
            with self.assertRaisesRegex(ValueError, 'other refusal'):
                self.tick()

    def test_admission_bounds_the_packets_lane_and_not_the_other_lanes_count(self):
        rider = {'job_id': 'corpus-ev-' + 'a' * 32, 'job_kind': 'parsed-consumer', 'cards': []}
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET capacity=1')
            db.execute("INSERT INTO packets VALUES(?,?,?,'reviewed',NULL,NULL)",
                       (rider['job_id'], json.dumps(rider), staging.digest(rider)))
        # The retained rider counts toward the cases-only lane, so the model lane's bound of one is free.
        self.assertEqual(self.tick()['status'], 'admitted')
        job = planner.build_job(self.base, 'template-unit', unit(CYCLING, card('Barkhide Mauler', 2, 'AKH')),
                                {}, '/m.json', 'd' * 64)
        with self.assertRaisesRegex(ValueError, r'consolidation backlog capacity reached \(model lane 1 of 1\)'):
            staging.admit(self.database, job)
        self.assertEqual(planner.LANE, {kind: staging.lane({'job_kind': 'migration', 'migration': {'kind': kind}})
                                        for kind in planner.LANE})

    def test_a_unit_waits_while_an_in_flight_packet_changes_an_exemplar(self):
        """Only an exemplar is held: everything else the integrator merges (integrate, don't lock)."""
        other = {**planner.build_job(self.base, 'template-unit', unit(CYCLING, card('Barkhide Mauler', 2, 'AKH')),
                                     {}, '/m.json', 'd' * 64)}
        flying = [(other, {'changed_paths': ['fixtures/card-support/RTR/cards/00/'
                                             '00000000-0000-4000-8000-000000000001.json']})]
        self.assertIn('support record', planner.overlap(unit(MANA, self.guildgate), flying))
        flying = [({'job_id': 'p', 'cards': [{'oracle_id': self.guildgate['oracle_id']}]}, None)]
        self.assertIn('holds an exemplar', planner.overlap(unit(MANA, self.guildgate), flying))
        self.assertIsNone(planner.overlap(unit(MANA, self.guildgate), [({'job_id': 'q', 'cards': []},
                                                                         {'changed_paths': ['scripts/x.py']})]))

    def test_an_admitted_packet_carries_its_dispatch_approval_while_its_manifest_is_unchanged(self):
        identity = self.tick()['job_id']
        path = Path(self.packets()[identity][1]['migration']['manifest'])
        manifest = json.loads(path.read_text())
        with closing(staging.connect(self.database)) as db:
            binding = dispatch.approved(db, identity)
        self.assertEqual((binding['job_id'], binding['approval'], binding['role']),
                         (identity, manifest['digest'], 'implement'))
        path.write_text(json.dumps({**manifest, 'unit': {}}))
        with closing(staging.connect(self.database)) as db:
            with self.assertRaisesRegex(ValueError, 'manifest changed'):
                dispatch.approved(db, identity)

    def test_a_packet_is_fenced_card_less_and_released_without_a_legacy_reservation(self):
        legacy = self.home / 'queue.sqlite'
        legacy.write_bytes(b'')
        identity = self.tick(legacy=legacy)['job_id']
        with closing(staging.connect(self.database)) as db:
            jobs, fences = resources.scope(db, 'editor', identity)
        self.assertEqual(([job['job_id'] for job in jobs], fences[0]['cards'], fences[0]['cardless']),
                         ([identity], [], True))
        cutover.require(None, fences[0])
        with self.assertRaisesRegex(ValueError, 'card-less'):
            cutover.require(None, {**fences[0], 'cards': ['x']})
        release.release_queued(self.database, identity, approved_by='operator', reason='pulled')
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM reservations').fetchone()[0], 0)

    def test_the_driver_and_its_repair_mirror_accept_only_a_bounded_planned_setting(self):
        config = {'database': '/d', 'legacy': '/l', 'worktree': '/w', 'executor_commit': 'a' * 40, 'state_dir': '/s',
                  'owner_prefix': 'optimistic-canary-x', 'max_workers': 2, 'interval_seconds': 30}
        good = {'intake': '/i', 'max_migrations': {'template-unit': 1, 'text-form': 0, 'definition': 0}}
        driver.configuration({**config, 'migration': good})
        self.assertTrue(repair_watch.migration_setting_ok(good))
        for bad in ({'intake': 'i', 'max_migrations': {'template-unit': 1}},
                    {'intake': '/i', 'max_migrations': {'template-unit': 9}},
                    {'intake': '/i', 'max_migrations': {'definition': 5}},
                    # The lowering reset retires the owners these kinds move.
                    {'intake': '/i', 'max_migrations': {'definition': 1}},
                    {'intake': '/i', 'max_migrations': {'text-form': 1}},
                    {'intake': '/i', 'max_migrations': {'other': 0}}, {'intake': '/i'}):
            with self.assertRaises(ValueError):
                driver.configuration({**config, 'migration': bad})
            self.assertFalse(repair_watch.migration_setting_ok(bad))

    def test_migrations_take_their_own_slot_inside_the_editor_pool(self):
        self.assertEqual(dispatch.class_limits(6, 2)['migration'], dispatch.MIGRATION_SLOTS)
        self.assertEqual(dispatch.class_limits(1, 1)['migration'], 0)


class ContractTests(unittest.TestCase):
    def job(self):
        return planner.build_job('a' * 40, 'template-unit', unit(MANA, card('Azorius Guildgate', 1)), {},
                                 '/state/migration/m.json', 'c' * 64)

    def test_a_migration_assigns_no_card_and_names_exactly_its_unit(self):
        contract.parse_job(self.job())
        for change in (lambda j: j.update(cards=[{}]), lambda j: j['claims'].update(serialized_boundaries=['codec']),
                       lambda j: j.update(execution_profile='luna-edit'), lambda j: j.update(set_code='XDS'),
                       lambda j: j['migration'].update(subject='0' * 12), lambda j: j['migration'].update(kind='x'),
                       lambda j: j['migration'].update(base='c' * 40), lambda j: j['claims'].update(semantic=['x']),
                       lambda j: j['migration'].update(exemplars=[]), lambda j: j['path_grant'].pop('roots'),
                       lambda j: j['migration'].update(exemplar_cases=['policy/x.json']),
                       lambda j: j.pop('migration')):
            job = self.job()
            change(job)
            with self.assertRaises((ValueError, KeyError)):
                contract.parse_job(job)

    def test_a_migration_editor_binds_its_marker_into_the_draft_and_model_group_proof(self):
        """The model-group proof binds the job through draft.job_binding, which keeps only known job keys: without
        the migration marker the stripped job fails parse_job, and every migration editor with a fleet
        reservation parked before its runner started (2026-10-15, "migration job has invalid keys")."""
        import card_agent_draft as draft
        binding = draft.job_binding(self.job())
        changed = self.job()
        changed['migration']['report_digest'] = 'd' * 64
        self.assertNotEqual(draft.job_binding(changed)['job_digest'], binding['job_digest'])

    def test_only_a_migration_carries_the_marker_and_cardless_kinds_reserve_their_marker(self):
        with self.assertRaisesRegex(ValueError, 'migration marker belongs'):
            contract.parse_job({**self.job(), 'job_kind': 'typed-foundation'})
        job = self.job()
        self.assertEqual(contract.exclusive_keys(job), [f"migration:template-unit:{job['migration']['subject']}"])
        self.assertTrue(contract.cardless(job))


if __name__ == '__main__':
    unittest.main()
