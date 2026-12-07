"""Accepted-base transport tests; foundation execution has its own owner tests."""

import copy
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_class_admission as boundary
import card_class_cases as classes

OID = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'
CARDS = [{'oracle_id': OID, 'set': 'TST', 'name': 'Subject', 'oracle_text': 'Rampage 1'}]
REPRINT = {**CARDS[0], 'set': 'ICE', 'collector_number': '7'}
BASE = 'a' * 40

# A tiny committed reader isolates transport/source selection from Cargo. The
# real reply owner and existing compiled/foundation admission have separate tests.
READER = '''import hashlib,json,pathlib,sys
assert sys.argv[1:] == ['admit']
value=json.load(sys.stdin)
policy=json.loads(pathlib.Path('policy/proven-features.json').read_text())
encoded=json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()
print(json.dumps({'contract':'card-class-admission-v1','base':value['base'],
 'request_digest':hashlib.sha256(encoded).hexdigest(),
 'decisions':{card['oracle_id']:policy['allow'] for card in value['cards']}}))
'''


class RequestTests(unittest.TestCase):
    def test_request_is_bounded_and_rejects_ambiguous_identities(self):
        self.assertEqual(boundary.request(BASE, CARDS)['cards'], CARDS)
        # A reprint is another printing of the same Oracle card; one request takes every printing once.
        self.assertEqual(len(boundary.request(BASE, [*CARDS, REPRINT])['cards']), 2)
        for base, cards in [('HEAD', CARDS), (None, CARDS), (BASE, {}), (BASE, [1]),
                            (BASE, [{}]), (BASE, [{'oracle_id': True}]), (BASE, CARDS * 2),
                            (BASE, [{'oracle_id': OID}]), (BASE, [*CARDS, REPRINT, REPRINT])]:
            with self.assertRaises(ValueError):
                boundary.request(base, cards)
        with patch.object(boundary, 'MAX_CARDS', 0), self.assertRaises(ValueError):
            boundary.request(BASE, CARDS)
        with patch.object(boundary, 'MAX_BYTES', 10), self.assertRaises(ValueError):
            boundary.request(BASE, CARDS)

    def test_reply_uses_the_existing_admission_owner_with_the_exact_base(self):
        value = boundary.request(BASE, CARDS)
        with patch.object(classes, 'admission', return_value={OID: False}) as admission, \
             patch.object(boundary, 'pinned_cards') as pinned:
            reply = boundary.reply(Path('/accepted'), value)
        pinned.assert_called_once_with(Path('/accepted'), CARDS)
        admission.assert_called_once_with(Path('/accepted'), CARDS, expected_base=BASE, refuse_invalid=True)
        self.assertEqual(boundary._decisions(reply, value), {OID: False})
        for invalid in [[], {**value, 'contract': 'old'}, {**value, 'proof': 'passed'}, {'base': BASE}]:
            with self.assertRaises(ValueError):
                boundary.reply(Path('/accepted'), invalid)

    def test_reply_proves_each_oracle_card_once_and_renders_each_printing(self):
        value = boundary.request(BASE, [*CARDS, REPRINT], generate=True)
        with patch.object(classes, 'admission', return_value={OID: True}) as admission, \
             patch.object(boundary, 'pinned_cards') as pinned, \
             patch('card_class_generation.render', return_value={'TST': {}, 'ICE': {}}) as render:
            reply = boundary.reply(Path('/accepted'), value)
        pinned.assert_called_once_with(Path('/accepted'), [*CARDS, REPRINT])
        admission.assert_called_once_with(Path('/accepted'), CARDS, expected_base=BASE, refuse_invalid=True)
        render.assert_called_once_with(Path('/accepted'), [*CARDS, REPRINT], {OID: True}, refuse_invalid=True)
        self.assertEqual(reply['decisions'], {OID: True})
        # Printings that differ in what decides the class are not one Oracle card to prove once.
        for changed in ({'oracle_text': 'Rampage 2'}, {'power': '3'}, {'keywords': ['Flying']}, {'name': 'Other'}):
            with patch.object(classes, 'admission') as admission, patch.object(boundary, 'pinned_cards'), \
                 self.assertRaisesRegex(ValueError, 'printings of one Oracle card differ'):
                boundary.reply(Path('/accepted'), boundary.request(BASE, [*CARDS, {**REPRINT, **changed}]))
            admission.assert_not_called()
        self.assertEqual(boundary.oracle_cards([*CARDS, REPRINT, {**CARDS[0], 'oracle_id': 'b' * 8 + OID[8:]}]),
                         [CARDS[0], {**CARDS[0], 'oracle_id': 'b' * 8 + OID[8:]}])

    def test_reply_requires_the_exact_candidate_from_the_accepted_set(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'fixtures/cards/sets/TST/candidates.jsonl'
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(CARDS[0]) + '\n')
            boundary.pinned_cards(root, CARDS)
            for mutation in ({'oracle_text': 'Rampage 2'}, {'set': '../TST'}, {'name': 'Different'},
                             {'set': 'tst'}, {'extra': 'unaccepted source'}):
                cards = [{**CARDS[0], **mutation}]
                with patch.object(classes, 'admission') as admission, self.assertRaises(ValueError):
                    boundary.reply(root, boundary.request(BASE, cards))
                admission.assert_not_called()
            path.write_text(json.dumps({**CARDS[0], 'metadata_count': 1}) + '\n')
            with self.assertRaisesRegex(ValueError, 'differs from accepted'):
                boundary.pinned_cards(root, [{**CARDS[0], 'metadata_count': True}])
            path.write_text((json.dumps(CARDS[0]) + '\n') * 2)
            with self.assertRaisesRegex(ValueError, 'duplicate Oracle'):
                boundary.pinned_cards(root, CARDS)

    def test_original_set_reuses_the_existing_candidate_path_owner(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'fixtures/cards/unlimited-candidates.jsonl'
            path.parent.mkdir(parents=True)
            cards = [{**CARDS[0], 'set': '2ED'}]
            path.write_text(json.dumps(cards[0]) + '\n')
            boundary.pinned_cards(root, cards)

    def test_wrong_base_rejects_before_compiling_or_executing_foundations(self):
        with patch.object(classes.release_binding, 'source', return_value={'commit': 'b' * 40}), \
             patch.object(classes, 'compiled_coverage') as compile_, \
             patch.object(classes.foundation_proof, 'admit') as proof:
            for cards in (CARDS, []):
                with self.assertRaisesRegex(ValueError, 'exact accepted base'):
                    classes.admission(Path('/accepted'), cards, expected_base=BASE)
            compile_.assert_not_called()
            proof.assert_not_called()

    def test_response_must_bind_the_entire_request_and_exact_boolean_decisions(self):
        value = boundary.request(BASE, CARDS)
        valid = {'contract': boundary.CONTRACT, 'base': BASE,
                 'request_digest': boundary.canonical_digest(value), 'decisions': {OID: True}}
        self.assertEqual(boundary._decisions(valid, value), {OID: True})
        for invalid in [[], {**valid, 'extra': True}, {**valid, 'contract': 'old'},
                        {**valid, 'base': 'b' * 40}, {**valid, 'request_digest': 'wrong'},
                        {**valid, 'decisions': {}}, {**valid, 'decisions': {OID: 1}},
                        {**valid, 'decisions': {OID: None}},
                        {**valid, 'decisions': {OID: True, 'unexpected': False}}]:
            with self.assertRaisesRegex(ValueError, 'mismatched or incomplete'):
                boundary._decisions(invalid, value)
        changed = copy.deepcopy(value)
        changed['cards'][0]['oracle_text'] = 'Rampage 2'
        with self.assertRaises(ValueError):
            boundary._decisions(valid, changed)


class AcceptedCheckoutTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.git('init', '--quiet')
        self.git('config', 'user.name', 'Admission tests')
        self.git('config', 'user.email', 'admission@example.invalid')
        self.put('.gitignore', 'target/\n')
        self.put('policy/proven-features.json', '{"allow": false}\n')
        self.put('scripts/card_class_cases.py', READER)
        self.put('scripts/card_class_admission.py', '# Boundary exists on this accepted base.\n')
        self.base = self.commit()

    def git(self, *args):
        return subprocess.check_output(('git', *args), cwd=self.root, text=True).strip()

    def put(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def commit(self):
        self.git('add', '.')
        self.git('commit', '--quiet', '-m', 'Set accepted policy')
        return self.git('rev-parse', 'HEAD')

    def test_accepted_policy_and_reader_ignore_newer_dirty_running_checkout(self):
        self.put('policy/proven-features.json', '{"allow": true}\n')
        newer = self.commit()
        reader = self.put('scripts/card_class_cases.py', 'raise RuntimeError("wrong checkout reader")\n')
        original = (self.git('status', '--porcelain'), self.git('worktree', 'list', '--porcelain'), reader.read_bytes())
        self.assertEqual(boundary.at_commit(self.root, self.base, CARDS), {OID: False})
        self.assertEqual(boundary.at_commit(self.root, newer, CARDS), {OID: True})
        self.assertEqual(self.git('rev-parse', 'HEAD'), newer)
        self.assertEqual(original, (self.git('status', '--porcelain'),
                                   self.git('worktree', 'list', '--porcelain'), reader.read_bytes()))

    def test_clean_current_base_still_uses_a_fresh_owned_checkout_each_time(self):
        with patch.object(boundary, 'bounded_run', wraps=boundary.bounded_run) as run:
            for _ in range(2):
                self.assertEqual(boundary.at_commit(self.root, self.base, CARDS), {OID: False})
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            self.assertNotEqual(call.kwargs['cwd'], self.root)
            self.assertFalse(call.kwargs['cwd'].exists())
            self.assertEqual(call.kwargs['env']['CARGO_TARGET_DIR'], str(self.root / 'target'))
            self.assertIn('-I', call.args[0])
            self.assertIn('-B', call.args[0])
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_ambient_pythonpath_cannot_replace_the_accepted_reader_imports(self):
        self.put('scripts/policy_marker.py', 'assert True\n')
        self.put('scripts/card_class_cases.py', 'import policy_marker\n' + READER)
        base = self.commit()
        poison = self.put('target/poison/policy_marker.py', 'raise RuntimeError("ambient import")\n').parent
        with patch.dict(os.environ, {'PYTHONPATH': str(poison)}):
            self.assertEqual(boundary.at_commit(self.root, base, CARDS), {OID: False})

    def test_ignored_python_module_cannot_shadow_accepted_imports(self):
        self.put('scripts/card_class_cases.py', 'import decimal\n' + READER)
        self.put('.gitignore', 'target/\nscripts/decimal.py\n')
        base = self.commit()
        self.put('scripts/decimal.py', 'raise RuntimeError("ignored coordinator module")\n')
        self.assertEqual(self.git('status', '--porcelain'), '')
        self.assertEqual(boundary.at_commit(self.root, base, CARDS), {OID: False})

    def test_hidden_coordinator_source_edits_cannot_replace_the_accepted_reader(self):
        name = 'scripts/card_class_cases.py'
        self.git('update-index', '--assume-unchanged', name)
        self.put(name, 'raise RuntimeError("uncommitted reader")\n')
        self.assertEqual(self.git('status', '--porcelain'), '')
        self.assertEqual(boundary.at_commit(self.root, self.base, CARDS), {OID: False})
        self.assertEqual((self.root / name).read_text(), 'raise RuntimeError("uncommitted reader")\n')

    def test_child_failure_cleans_private_clone_without_changing_checkout(self):
        self.put('scripts/card_class_cases.py', 'raise SystemExit(23)\n')
        broken = self.commit()
        self.put('policy/proven-features.json', '{"allow": true}\n')
        current = self.commit()
        roots = []
        real = boundary.bounded_run

        def observed(*args, **kwargs):
            roots.append(kwargs['cwd'])
            return real(*args, **kwargs)

        with patch.object(boundary, 'bounded_run', side_effect=observed):
            with self.assertRaises(subprocess.CalledProcessError) as error:
                boundary.at_commit(self.root, broken, CARDS)
        self.assertEqual(error.exception.returncode, 23)
        self.assertEqual(len(roots), 1)
        self.assertFalse(roots[0].exists())
        self.assertEqual(self.git('rev-parse', 'HEAD'), current)
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_reader_modifying_source_cannot_return_a_passing_decision(self):
        self.put('scripts/card_class_cases.py', READER + '\npathlib.Path("untracked").write_text("changed")\n')
        base = self.commit()
        with self.assertRaisesRegex(ValueError, 'clean committed source'):
            boundary.at_commit(self.root, base, CARDS)

    def test_absent_boundary_on_old_base_does_not_use_current_checkout_code(self):
        self.git('rm', '--quiet', 'scripts/card_class_admission.py')
        base = self.commit()
        with patch.object(boundary, 'bounded_run') as run, self.assertRaises(FileNotFoundError):
            boundary.at_commit(self.root, base, CARDS)
        run.assert_not_called()

    def test_generation_uses_only_the_tracked_accepted_reader(self):
        reader = READER.replace("'contract':'card-class-admission-v1'", "'contract':value['contract']")
        reader = reader.replace("'decisions':", "'generated':{}, 'decisions':")
        self.put('scripts/card_class_cases.py', reader)
        self.put('scripts/card_class_generation.py', '# Accepted generation boundary.\n')
        base = self.commit()
        self.put('scripts/card_class_cases.py', 'raise RuntimeError("wrong reader")\n')
        expected = boundary.request(base, CARDS, generate=True)
        result = boundary.generate_at_commit(self.root, base, CARDS)
        self.assertEqual(result, {'contract': boundary.GENERATION_CONTRACT, 'base': base,
                                 'request_digest': boundary.canonical_digest(expected),
                                 'decisions': {OID: False}, 'generated': {}})
        self.assertIn('wrong reader', (self.root / 'scripts/card_class_cases.py').read_text())

    def test_a_session_serves_several_requests_from_one_checkout(self):
        roots = []
        real = boundary.bounded_run

        def observed(*args, **kwargs):
            roots.append(kwargs['cwd'])
            return real(*args, **kwargs)

        with patch.object(boundary, 'bounded_run', side_effect=observed), \
                patch.object(boundary, '_checkout', wraps=boundary._checkout) as checkout, \
                patch.object(boundary.binding, 'source', wraps=boundary.binding.source) as bound:
            with boundary.session(self.root, self.base) as run:
                first = run.admit(CARDS)
                second = run.admit([REPRINT])
        self.assertEqual((first, second), ({OID: False}, {OID: False}))
        self.assertEqual(checkout.call_count, 1)
        self.assertEqual(len(set(roots)), 1)
        self.assertFalse(roots[0].exists())
        self.assertEqual(bound.call_count, 2)   # bound once before the first request and once at the close
        self.assertEqual(self.git('status', '--porcelain'), '')

    def test_a_session_whose_source_changed_refuses_every_reply(self):
        with patch.object(boundary.binding, 'source', side_effect=[{'commit': self.base}, {'commit': 'x'}]):
            with self.assertRaisesRegex(ValueError, 'source changed'):
                with boundary.session(self.root, self.base) as run:
                    self.assertEqual(run.admit(CARDS), {OID: False})

    def test_generation_requires_its_module_on_the_accepted_base(self):
        self.put('scripts/card_class_generation.py', '# Only in the running checkout.\n')
        with patch.object(boundary, 'bounded_run') as run, self.assertRaises(FileNotFoundError):
            boundary.generate_at_commit(self.root, self.base, CARDS)
        run.assert_not_called()


if __name__ == '__main__':
    unittest.main()
