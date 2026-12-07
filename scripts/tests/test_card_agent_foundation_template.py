"""A keyword family foundation adds its class template; a family no template expresses needs none."""

import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_contract as contract
import card_agent_foundation_family as foundation_family
import card_agent_foundation_template as foundation_template
import card_agent_optimistic_capability as capability
import card_agent_proven_features as proven_features
import card_agent_tools as tools
import registry_fixture
from test_card_agent_store import parsed_job

ROOT = Path(__file__).resolve().parents[2]
REGISTRY = ROOT / 'policy/proven-features.json'


def family_foundation(families, cards=None, code='DRK'):
    return capability.foundation_packet('a' * 40, cards or parsed_job()['cards'], sorted(families))


def exemplar(set_code, name):
    """A real card as the planner puts it in a packet."""
    import card_class_cases as classes
    row = classes.candidate(ROOT, set_code, name)
    return capability.coordinator.card_packet(set_code, {'blockers': []}, row)


# The classification the three tuples in card_agent_foundation_template.py held before the registry carried it
# (2026-09-24): every family keeps it, from its registry entry or, for a name no entry registers yet,
# UNMIGRATED.
PREVIOUS = {
    **{name: 'shape' for name in (
        'activated-pump', 'activated-regenerate', 'activated-tap-target', 'activated-tap-mana', 'spell-pump-target',
        'spell-damage-any-target', 'land-enters-tapped', 'enters-gain-life', 'enters-draw', 'dies-draw',
        'enters-pump-target', 'enters-damage')},
    **{name: 'keyword' for name in (
        'banding', 'deathtouch', 'defender', 'double-strike', 'fear', 'first-strike', 'flash', 'flying', 'haste',
        'indestructible', 'landwalk', 'lifelink', 'menace', 'rampage', 'reach', 'snow-subtype-landwalk',
        'supertype-landwalk', 'trample', 'vigilance')},
}
PREVIOUS_REASONS = {
    'bands-with-other': 'its quality is printed text, not a keyword the class matches',
    'cumulative-upkeep': 'its cost is a printed parameter of about twenty forms',
    'end-of-combat': 'a delayed trigger in a spell or ability, not a keyword',
    'enters-tapped': 'a replacement effect, not a keyword',
    'enters-tapped-variant': 'a global replacement effect, not a keyword',
    'enters-tapped-conditional-compound': 'a conditional or compound replacement effect, not a keyword',
    'enters-tapped-controlled-trigger': 'a tapped-entry triggered ability, not a creature keyword',
    'enters-tapped-other-permanents': 'a replacement effect on selected permanents, not a keyword',
    'enters-damage-each-opponent': 'an entering-damage trigger whose recipient the enters-damage shape lacks',
    'enters-damage-each-other-creature': 'an entering-damage trigger whose recipient the enters-damage shape lacks',
    'enters-damage-land': 'a land\'s entering-damage trigger; the enters-damage shape covers creatures',
    'enters-damage-target-opponent': 'an entering-damage trigger whose recipient the enters-damage shape lacks',
    'enters-damage-target-player-or-planeswalker': 'an entering-damage trigger whose recipient the enters-damage '
                                                   'shape lacks',
    'legend-rule': 'a supertype rule; the class cites its proof without a per-card case',
    'next-upkeep-draw': 'a delayed draw in a spell or ability, not a keyword',
    'poison-counters': 'a counter and a loss condition, not a keyword',
    'protection': 'its quality is a printed parameter compiled as an ability outside the class shape',
    'regenerate': 'an activated ability with a cost, not a keyword',
    'snow': 'a supertype and mana rule; the class excludes snow creatures',
    'trample-over-planeswalkers': 'a trample variant the source lists only as trample',
    'world-rule': 'a supertype rule for world enchantments, not a creature keyword',
    # Registered unbuilt on 2026-09-25, classified in their own entries.
    'hybrid-mana': 'a cost paid as the spell is cast; no creature class template checks how a mana cost is paid',
    'phyrexian-mana': 'a cost paid as the spell is cast; no creature class template checks how a mana cost is paid',
    'connive': 'a draw-then-discard continuation that remembers its creature, not a keyword a creature class template can verify',
    'proliferate': 'a resolution choice over permanents and players, not a keyword a creature class template can verify',
    'start-your-engines': "a player's speed and its source-less increase trigger, not a keyword a creature class "
                          'template can verify',
    # Registered unbuilt and held on 2026-09-25 so gap discovery folds into them.
    'planeswalker-card-type': 'planeswalker abilities differ card by card; no class template expresses a card type',
    'layout-saga': 'the saga layout frames other abilities; no class template expresses a card layout',
    # Registered unbuilt on 2026-09-27: partner held until commander is in scope, and the layouts that carry a
    # face choice through a zone change, claiming the serialized boundaries.
    'partner': 'a commander deck-construction keyword that functions before the game; no class template expresses '
               'a pregame rule',
    'choose-a-background': 'a commander deck-construction keyword that functions before the game; no class '
                           'template expresses a pregame rule',
    'doctor-s-companion': 'a commander deck-construction keyword that functions before the game; no class '
                          'template expresses a pregame rule',
    'friends-forever': 'a commander deck-construction keyword that functions before the game; no class '
                       'template expresses a pregame rule',
    'layout-split': 'the split layout frames two halves of one card; no class template expresses a card layout',
    'layout-transform': 'the transform layout frames the abilities of two faces; no class template expresses a card '
                        'layout',
    'layout-modal-dfc': 'the modal double-faced layout frames the abilities of two faces; no class template expresses '
                        'a card layout',
    'layout-adventure': 'the adventure layout frames a spell and a permanent on one card; no class template expresses '
                        'a card layout',
}


def registry(change=None):
    """A fixture where Shadow is absent, so tests explicitly add its proof and classification."""
    value = registry_fixture.value(source=REGISTRY)
    value['features'] = [entry for entry in value['features'] if entry['name'] != 'shadow']
    if change:
        change(value['features'])
    return value


def named(features, name):
    return next(entry for entry in features if entry['name'] == name)


class ClassificationTests(unittest.TestCase):
    def test_every_family_the_registry_or_planner_names_declares_its_kind(self):
        entries = proven_features.features()
        self.assertLessEqual(set(capability.FAMILIES), {entry['name'] for entry in entries})
        self.assertTrue(all(entry.get('template') in proven_features.TEMPLATE_KINDS for entry in entries))
        # Every registered shape is one the class generator defines, and every shape family is registered as one.
        import card_class_shapes as shapes
        shaped = {entry['name'] for entry in entries if entry['template'] == 'shape'}
        self.assertEqual({entry['shape'] for entry in entries if entry.get('shape')}, shaped)
        self.assertLessEqual(shaped, set(shapes.SHAPES))
        for name in ('world-rule', 'next-upkeep-draw', 'bands-with-other'):
            self.assertFalse(foundation_template.expressible(name))
        for name in ('lifelink', 'deathtouch', 'flash', 'first-strike', 'trample', 'activated-pump'):
            self.assertTrue(foundation_template.expressible(name))
        with self.assertRaisesRegex(ValueError, 'classify fixture-unclassified'):
            foundation_template.expressible('fixture-unclassified')

    def test_the_migration_keeps_every_family_classification(self):
        entries = {entry['name']: entry for entry in proven_features.features()}
        previous = {**PREVIOUS, **{name: 'none' for name in PREVIOUS_REASONS}}
        trusted = foundation_template.trusted()
        for name in set(entries) - set(previous):
            with self.subTest(new_family=name):
                self.assertEqual(entries[name]['template'], trusted[name])
        for name, kind in previous.items():
            with self.subTest(family=name):
                if name in entries:
                    self.assertEqual(entries[name]['template'], kind)
                    if kind == 'none':
                        self.assertTrue(entries[name].get('template_reason', '').strip())
                    else:
                        self.assertNotIn('template_reason', entries[name])
                    self.assertNotIn(name, foundation_template.UNMIGRATED)
                else:
                    self.assertEqual(foundation_template.UNMIGRATED[name], kind)
                self.assertEqual(foundation_template.trusted()[name], kind)

    def test_every_substitutable_family_is_one_a_template_expresses(self):
        for entry in proven_features.features():
            if entry.get('substitutable'):
                self.assertTrue(foundation_template.expressible(entry['name']), entry['name'])

    def test_an_entry_without_a_declaration_takes_trusted_toolings(self):
        # A candidate on a base older than the field declares nothing; trusted tooling's registry answers for
        # its names, and UNMIGRATED for those an in-flight foundation registers.
        self.assertEqual(foundation_template.classification([{'name': 'flying'}, {'name': 'world-rule'},
                                                             {'name': 'enters-damage-land'}, {'name': 'fixture-unclassified'}]),
                         {'flying': 'keyword', 'world-rule': 'none', 'enters-damage-land': 'none', 'fixture-unclassified': None})
        self.assertEqual(foundation_template.classification([{'name': 'flying', 'template': 'none'}]),
                         {'flying': 'none'})

    def test_every_family_at_the_candidate_is_classified(self):
        variants = ['enters-damage-land', 'enters-damage-each-opponent', 'enters-damage-target-opponent',
                    'enters-damage-target-player-or-planeswalker', 'enters-damage-each-other-creature',
                    'snow-subtype-landwalk', 'enters-tapped-controlled-trigger']
        with patch.object(foundation_family, 'committed_entries', return_value=[{'name': name} for name in variants]):
            foundation_template.committed_classification('/repo', 'candidate')
        declared = [{'name': 'fixture-unclassified', 'template': 'none', 'template_reason': 'a copy trigger, not a keyword'}]
        with patch.object(foundation_family, 'committed_entries', return_value=declared):
            foundation_template.committed_classification('/repo', 'candidate')
        with patch.object(foundation_family, 'committed_entries', return_value=[{'name': 'fixture-unclassified'}]), \
                self.assertRaisesRegex(ValueError, 'does not classify.*classify fixture-unclassified.*"template"'):
            foundation_template.committed_classification('/repo', 'candidate')
        self.assertEqual(foundation_template.claims(['snow-subtype-landwalk', 'enters-damage-land'],
                                                    [{'name': name} for name in variants]),
                         ['template:snow-subtype-landwalk'])


class PlannerTests(unittest.TestCase):
    def test_a_keyword_family_claims_its_template_and_the_class_generator(self):
        job = contract.parse_job(family_foundation(['lifelink']))
        self.assertEqual(job['claims']['semantic'], ['feature:lifelink', 'template:lifelink'])
        self.assertLessEqual(set(foundation_template.PATHS), set(job['path_grant']['exact']))
        self.assertNotIn('scripts/card_class_cases.py', job['path_grant']['required'])
        self.assertIn('"lifelink" is a keyword a class template can express', job['contract_spec'])
        self.assertIn('template-check', job['contract_spec'])
        self.assertIn('"template": "keyword", "shape" or "none"', job['contract_spec'])
        entries = proven_features.features()
        self.assertEqual(foundation_template.template_families(job, entries, entries), ['lifelink'])

    def test_a_family_no_template_expresses_claims_none(self):
        entries = proven_features.features()
        for families in (['world-rule'], ['next-upkeep-draw'], ['bands-with-other']):
            job = contract.parse_job(family_foundation(families))
            with self.subTest(families=families):
                self.assertEqual(job['claims']['semantic'], ['feature:' + families[0]])
                self.assertFalse(set(foundation_template.PATHS) & set(job['path_grant']['exact']))
                self.assertNotIn('class template can express', job['contract_spec'])
                self.assertEqual(foundation_template.template_families(job, entries, entries), [])
        job = contract.parse_job(family_foundation(['lifelink', 'world-rule']))
        self.assertEqual(foundation_template.template_families(job, entries, entries), ['lifelink'])

    def test_a_typed_ir_family_foundation_declares_the_roundtrip_guard_and_validates(self):
        """On 2026-10-06 the saga and planeswalker families claimed typed-ir and every campaign tick failed."""
        registry = registry_fixture.value(unbuilt=('layout-saga', 'planeswalker-card-type'))
        # State the planning contract before these foundations were built. A completed
        # foundation may register additional boundaries that this scheduling fixture
        # does not exercise.
        named(registry['features'], 'layout-saga')['boundaries'] = [
            'artifact-codec', 'rules-text-decoder', 'rules-text-renderer', 'semantic-hash',
            'snapshot-codec', 'typed-ir', 'version-migration',
        ]
        named(registry['features'], 'planeswalker-card-type')['boundaries'] = [
            'artifact-codec', 'rules-text-decoder', 'rules-text-renderer', 'semantic-hash',
            'snapshot-codec', 'state-schema', 'typed-ir', 'version-migration',
        ]
        policy = capability.FamilyPolicy.from_entries(proven_features.decode(registry))
        for family in ('layout-saga', 'planeswalker-card-type'):
            with self.subTest(family=family):
                job = contract.parse_job(capability.foundation_packet('a' * 40, parsed_job()['cards'], [family], policy))
                self.assertIn('typed-ir', job['claims']['serialized_boundaries'])
                self.assertEqual(job['evidence']['roundtrip_tests'], [capability.TYPED_IR_ROUNDTRIP_GUARD])
        job = family_foundation(['lifelink'])
        self.assertEqual(job['evidence']['roundtrip_tests'], [])

    def test_the_claim_follows_the_registry_at_plan_time(self):
        # The accepted base's registry decides, not code: a base declaring world-rule a keyword claims its template.
        def keyword(features):
            entry = named(features, 'world-rule')
            entry.update(template='keyword', keywords=['world'])
            for key in ('template_reason', 'text_patterns'):
                entry.pop(key, None)
        policy = capability.FamilyPolicy.from_entries(proven_features.decode(registry(keyword)))
        job = capability.foundation_packet('a' * 40, parsed_job()['cards'], ['world-rule'], policy)
        self.assertEqual(job['claims']['semantic'], ['feature:world-rule', 'template:world-rule'])
        # A family nothing classifies yet claims nothing; its editor declares it.
        def undeclared(features):
            for key in ('template', 'template_reason'):
                named(features, 'world-rule').pop(key)
        entries = proven_features.decode(registry(undeclared))
        with patch.object(foundation_template, 'trusted', return_value={}):
            policy = capability.FamilyPolicy.from_entries(entries)
            job = capability.foundation_packet('a' * 40, parsed_job()['cards'], ['world-rule'], policy)
        self.assertEqual(job['claims']['semantic'], ['feature:world-rule'])

    def test_a_template_claim_names_a_templated_family_the_packet_builds(self):
        entries = proven_features.features()
        job = family_foundation(['lifelink'])
        for semantic in (['feature:lifelink', 'template:deathtouch'], ['feature:world-rule', 'template:world-rule']):
            value = copy.deepcopy(job)
            value['claims']['semantic'] = semantic
            with self.subTest(semantic=semantic), self.assertRaisesRegex(ValueError, 'template claim'):
                foundation_template.template_families(value, entries, entries)
        # The registry's declaration, not the claim, decides: a keyword family the packet builds needs its
        # template even when its assignment predates the claim.
        value = copy.deepcopy(job)
        value['claims']['semantic'] = ['feature:lifelink']
        self.assertEqual(foundation_template.template_families(value, entries, entries), ['lifelink'])


class RequirementTests(unittest.TestCase):
    def entries(self, change=None):
        value = json.loads(REGISTRY.read_text())
        if change:
            change(next(entry for entry in value['features'] if entry['name'] == 'trample'))
        return proven_features.decode(value)

    def test_a_keyword_family_needs_a_template_with_checked_keywords(self):
        self.assertEqual(foundation_template.required(self.entries(), ['trample', 'world-rule']),
                         {'trample': ['foundation.combat.trample_reaches_player_after_blocker_leaves']})

        def plain(entry):
            for key in ('subject', 'subject_contract', 'player_damage'):
                entry.pop(key)
            entry['substitutable'] = False

        def unchecked(entry):
            entry['subject_contract'].pop('compatible_keywords')
        for change in (plain, unchecked):
            with self.subTest(change=change.__name__), self.assertRaisesRegex(ValueError, 'add a class template'):
                foundation_template.required(self.entries(change), ['trample'])
        self.assertEqual(foundation_template.required(self.entries(plain), ['world-rule']), {})


def git(repo, *arguments):
    return subprocess.run(('git', *arguments), cwd=repo, check=True, text=True, stdout=subprocess.PIPE).stdout.strip()


class Candidate:
    """A repository whose base commit holds the shipped registry, and a candidate commit on it."""

    def __init__(self, directory):
        self.repo = Path(directory)
        (self.repo / 'policy').mkdir()
        (self.repo / 'policy/proven-features.json').write_text(json.dumps(registry()))
        self.base = self.commit('base')

    def commit(self, message):
        git(self.repo, 'init', '-q')
        git(self.repo, 'add', '--all')
        git(self.repo, '-c', 'user.name=T', '-c', 'user.email=t@example.invalid', 'commit', '-qm', message)
        return git(self.repo, 'rev-parse', 'HEAD')

    def candidate(self, change):
        value = registry(change)
        (self.repo / 'policy/proven-features.json').write_text(json.dumps(value, indent=1))
        return self.commit('candidate')

    def job(self, families):
        return {**contract.parse_job(family_foundation(families)), 'base_ref': self.base}


SHADOW = {'name': 'shadow', 'description': 'shadow (CR 702.28)', 'template': 'keyword', 'keywords': ['Shadow'],
          'proof': ['foundation.combat.trample_reaches_player_after_blocker_leaves'], 'substitutable': True,
          'subject': 'shade', 'subject_contract': {'role': 'attacker', 'compatible_keywords': []}}


class GateTests(unittest.TestCase):
    """The gate enforces what the candidate's registry declares for the families the packet builds or adds."""

    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix='template-registry-fixture-')
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / 'proven-features.json'
        path.write_text(json.dumps(registry()))
        patcher = patch.object(proven_features, 'POLICY', path)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_worktree_and_commit_read_the_same_registry(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            job = repo.job(['trample'])
            expected = {'trample': ['foundation.combat.trample_reaches_player_after_blocker_leaves']}
            self.assertEqual(foundation_template.worktree_templates(repo.repo, job), expected)
            self.assertEqual(foundation_template.committed_templates(repo.repo, repo.base, job), expected)
            value = registry(lambda features: named(features, 'trample')['subject_contract'].pop('compatible_keywords'))
            (repo.repo / 'policy/proven-features.json').write_text(json.dumps(value))
            with self.assertRaisesRegex(ValueError, 'add a class template for trample'):
                foundation_template.worktree_templates(repo.repo, job)
            self.assertEqual(foundation_template.worktree_templates(repo.repo, parsed_job()), {})

    def test_a_packet_may_add_a_family_it_declares_untemplated(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            split = {'name': 'next-upkeep-draw-each-player', 'description': 'each player draws at the next upkeep',
                     'template': 'none', 'template_reason': 'a delayed draw in a spell, not a keyword',
                     'text_patterns': ['each player draws a card at the beginning of the next'], 'proof': []}
            commit = repo.candidate(lambda features: features.append(split))
            job = repo.job(['next-upkeep-draw'])
            self.assertEqual(foundation_template.committed_templates(repo.repo, commit, job), {})
            foundation_template.committed_classification(repo.repo, commit)

    def test_a_packet_may_add_a_keyword_family_with_its_template(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            commit = repo.candidate(lambda features: features.append(copy.deepcopy(SHADOW)))
            job = repo.job(['world-rule'])
            self.assertEqual(foundation_template.committed_templates(repo.repo, commit, job),
                             {'shadow': SHADOW['proof']})
            # Added unproven, a keyword family waits for its own foundation to add the template.
            commit = repo.candidate(lambda features: features.append(
                {key: value for key, value in SHADOW.items()
                 if key not in ('subject', 'subject_contract', 'substitutable')} | {'proof': []}))
            self.assertEqual(foundation_template.committed_templates(repo.repo, commit, job), {})

    def test_it_refuses_a_family_with_no_declaration(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            bare = {key: value for key, value in SHADOW.items() if key != 'template'}
            commit = repo.candidate(lambda features: features.append(bare))
            for check in (lambda: foundation_template.committed_classification(repo.repo, commit),
                          lambda: foundation_template.committed_templates(repo.repo, commit, repo.job(['world-rule']))):
                with self.assertRaisesRegex(ValueError, 'classify shadow in policy/proven-features.json'):
                    check()

    def test_it_refuses_a_keyword_or_shape_family_without_its_template(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            untemplated = {key: value for key, value in SHADOW.items()
                           if key not in ('subject', 'subject_contract', 'substitutable')}
            commit = repo.candidate(lambda features: features.append(untemplated))
            with self.assertRaisesRegex(ValueError, 'add a class template for shadow'):
                foundation_template.committed_templates(repo.repo, commit, repo.job(['world-rule']))
            # A shape family's template must be a shape the class generator defines.
            shaped = {**{key: value for key, value in SHADOW.items() if key not in ('keywords', 'subject_contract')},
                      'name': 'enters-shadow', 'shape': 'enters-shadow', 'template': 'shape',
                      'text_patterns': ['when this creature enters, it gains shadow'],
                      'subject_contract': {'role': 'source', 'compatible_keywords': []}}
            commit = repo.candidate(lambda features: features.append(shaped))
            with self.assertRaisesRegex(ValueError, 'add a class template for enters-shadow'):
                foundation_template.committed_templates(repo.repo, commit, repo.job(['world-rule']))
            # A built keyword family's template is required whatever its assignment claimed.
            def plain(features):
                entry = named(features, 'trample')
                for key in ('subject', 'subject_contract', 'player_damage'):
                    entry.pop(key)
                entry['substitutable'] = False
            commit = repo.candidate(plain)
            job = repo.job(['trample'])
            job['claims']['semantic'] = ['feature:trample']
            with self.assertRaisesRegex(ValueError, 'add a class template for trample'):
                foundation_template.committed_templates(repo.repo, commit, job)

    def test_new_shape_uses_the_candidate_generator_and_exact_committed_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)
            shaped = {**{key: value for key, value in SHADOW.items() if key not in ('keywords', 'subject_contract')},
                      'name': 'candidate-shape', 'shape': 'candidate-shape', 'template': 'shape',
                      'subject_contract': {'role': 'source', 'compatible_keywords': []}}
            candidate = repo.candidate(lambda features: features.append(shaped))
            job = repo.job(['world-rule'])
            with self.assertRaisesRegex(ValueError, 'add a class template for candidate-shape'):
                foundation_template.committed_templates(repo.repo, candidate, job)
            scripts = repo.repo / 'scripts'
            scripts.mkdir()
            generator = scripts / 'card_class_shapes.py'
            generator.write_text('from types import SimpleNamespace\n'
                                 'SHAPES = {"candidate-shape": SimpleNamespace(kinds={"land"})}\n')
            candidate = repo.commit('add shape generator')
            expected = {'candidate-shape': SHADOW['proof']}
            self.assertEqual(foundation_template.worktree_templates(repo.repo, job), expected)
            self.assertEqual(foundation_template.committed_templates(repo.repo, candidate, job), expected)
            generator.write_text('SHAPES = {}\n')
            with self.assertRaisesRegex(ValueError, 'add a class template for candidate-shape'):
                foundation_template.worktree_templates(repo.repo, job)
            self.assertEqual(foundation_template.committed_templates(repo.repo, candidate, job), expected)
            removed = repo.commit('remove shape generator')
            with self.assertRaisesRegex(ValueError, 'add a class template for candidate-shape'):
                foundation_template.committed_templates(repo.repo, removed, job)

            generator.write_text('from types import SimpleNamespace\n'
                                 'SHAPES = {"candidate-shape": SimpleNamespace(kinds={"creature"})}\n')
            creature = repo.commit('declare creature shape')
            with self.assertRaisesRegex(ValueError, 'declare "composition": "executed"'):
                foundation_template.committed_templates(repo.repo, creature, job)

    def test_reclassifying_a_built_family_is_in_scope(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Candidate(directory)

            def opt_out(features):
                entry = named(features, 'double-strike')
                entry.update(template='none', template_reason='declared untemplated')
                entry['substitutable'] = False
                for key in proven_features.ENTRY_TEMPLATE_KEYS:
                    entry.pop(key, None)
            commit = repo.candidate(opt_out)
            entries = foundation_family.committed_entries(repo.repo, commit)
            base = foundation_family.committed_entries(repo.repo, repo.base)
            job = repo.job(['world-rule'])
            self.assertEqual(foundation_template.scope(entries, base, job), ['double-strike', 'world-rule'])
            # A template claim cannot be honored for a family its registry declares none.
            job = repo.job(['double-strike'])
            with self.assertRaisesRegex(ValueError, 'template claim'):
                foundation_template.committed_templates(repo.repo, commit, job)


@patch.object(foundation_template, '_base_entries', lambda repo, job: proven_features.features())
@patch.object(foundation_template, 'composed_cards', lambda root, job: [])
class ExitCheckTests(unittest.TestCase):
    def test_the_family_templates_and_covered_exemplars_run_together(self):
        cards = [exemplar('10E', 'Youthful Knight'), exemplar('10E', 'Severed Legion')]
        job = contract.parse_job(family_foundation(['first-strike'], cards, '10E'))
        verdicts = {'templates': {}, 'mutants': {}, 'generated': {}, 'evidence': {}}
        with patch('card_class_mutation.execute', return_value=verdicts) as execute:
            foundation_template.exit_check(ROOT, job, '/adapter')
        root, adapter, selected, generated = execute.call_args.args
        self.assertEqual((root, adapter, execute.call_args.kwargs['pending']), (ROOT, Path('/adapter'), ()))
        self.assertEqual([(t.keyword, t.case_id) for t in selected],
                         [('first strike', 'foundation.combat.first_strike_blocker_survives_lethal_attacker')])
        # The registry's compatibility claims that touch the family run too: the family's template with each
        # keyword it claims, and every other template that claims the family's keyword.
        compatible = execute.call_args.kwargs['compatible']
        self.assertEqual({c.keyword for c in compatible if c.template.keyword == 'first strike'},
                         set(proven_features.substitutable()['first strike'][0].contract.compatible_keywords))
        self.assertEqual({c.keyword for c in compatible if c.template.keyword != 'first strike'}, {'first strike'})
        # Each exemplar the class covers runs its template cases; its characteristics case is its own pair.
        self.assertEqual(sorted(generated), ['set.10E.severed-legion.fear', 'set.10E.youthful-knight.first-strike'])
        failing = {**verdicts, 'mutants': {'foundation.class_mutation.x': 'the mutant still passes'}}
        with patch('card_class_mutation.execute', return_value=failing), \
                self.assertRaisesRegex(ValueError, 'still passes'):
            foundation_template.exit_check(ROOT, job, '/adapter')

    def test_a_family_without_a_template_claim_runs_nothing(self):
        job = contract.parse_job(family_foundation(['world-rule']))
        with patch('card_class_mutation.execute') as execute:
            self.assertEqual(foundation_template.exit_check(ROOT, job, '/adapter'), {})
        execute.assert_not_called()


class ToolTests(unittest.TestCase):
    def test_check_runs_the_template_exit_condition_inside_its_case_run(self):
        job = contract.parse_job(family_foundation(['trample']))
        calls = []
        with patch.object(tools.foundation_family, 'worktree_proof', return_value={'trample': ['c']}), \
                patch.object(tools.foundation_template, 'worktree_templates', return_value={'trample': ['c']}), \
                patch.object(tools.foundation_template, 'exit_check',
                             side_effect=lambda root, job, adapter, pending: calls.append((adapter, pending))), \
                patch.object(tools, 'claim_agent_check'), \
                patch.object(tools, 'changed_paths', return_value=[]), \
                patch.object(tools, 'check_implementation_job',
                             side_effect=lambda root, job, registered, after_cases: after_cases(
                                 '/built', ['set.DRK.card'])):
            tools.check_job_locked(ROOT, job, [])
        # The packet's own unindexed cases are declared to the disposable corpus as its check declares them.
        self.assertEqual(calls, [('/built', ['set.DRK.card'])])

    def test_check_refuses_a_missing_template_before_spending_a_check(self):
        job = contract.parse_job(family_foundation(['trample']))
        with patch.object(tools.foundation_family, 'worktree_proof', return_value={'trample': ['c']}), \
                patch.object(tools.foundation_template, 'worktree_templates',
                             side_effect=ValueError('add a class template for trample')), \
                patch.object(tools, 'claim_agent_check') as spent, \
                self.assertRaisesRegex(ValueError, 'add a class template'):
            tools.check_job_locked(ROOT, job, [])
        spent.assert_not_called()

    def test_template_check_is_a_listed_command_for_family_foundations(self):
        with patch('builtins.print') as printed:
            tools.print_help()
        self.assertIn('template-check', printed.call_args.args[0])
        with self.assertRaisesRegex(ValueError, 'family foundation'):
            tools.template_check_job(ROOT, parsed_job(), [])


if __name__ == '__main__':
    unittest.main()
