from pathlib import Path
import subprocess
import tempfile
import unittest

import card_agent_epoch_rebase as replay
from card_agent_semantic_gate import git


class PublicationRebaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        git(self.repo, 'init', '-q')
        git(self.repo, 'config', 'user.name', 'Test')
        git(self.repo, 'config', 'user.email', 'test@example.invalid')
        self.put('engine.txt', 'base\n')
        self.put('fixtures/cardpacks/supported-playtest.manifest.json', '{"base":true}\n')
        self.base = self.commit('Base')
        git(self.repo, 'checkout', '-b', 'candidate')
        self.put('engine.txt', 'candidate\n')
        self.source = self.commit('Source semantics')
        self.tree = git(self.repo, 'rev-parse', 'HEAD^{tree}')
        self.put('fixtures/cardpacks/supported-playtest.manifest.json', '{"candidate":true}\n')
        self.target = self.commit('Generated publication')
        git(self.repo, 'checkout', '-b', 'upstream', self.base)
        self.put('fixtures/cardpacks/supported-playtest.manifest.json', '{"upstream":true}\n')
        self.upstream = self.commit('New publication')
        git(self.repo, 'checkout', 'candidate')

    def put(self, path, text):
        p = self.repo / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def commit(self, message):
        git(self.repo, 'add', '.')
        git(self.repo, 'commit', '-qm', message)
        return git(self.repo, 'rev-parse', 'HEAD')

    def run_rebase(self):
        with (self.repo / '.git' / 'rebase-test.log').open('w') as log:
            return replay.rebase(self.repo, self.base, self.upstream, 'candidate', self.tree, log)

    def test_generated_conflict_preserves_source_and_original_history(self):
        result = self.run_rebase()
        self.assertEqual(result['strategy'], 'regenerate-publication-tail')
        self.assertEqual(result['omitted'][0]['commit'], self.target)
        self.assertEqual((self.repo / 'engine.txt').read_text(), 'candidate\n')
        self.assertEqual((self.repo / 'fixtures/cardpacks/supported-playtest.manifest.json').read_text(), '{"upstream":true}\n')
        self.assertEqual(git(self.repo, 'rev-parse', 'HEAD^'), self.upstream)
        self.assertEqual(git(self.repo, 'show', self.target + ':fixtures/cardpacks/supported-playtest.manifest.json'), '{"candidate":true}')
        self.assertEqual(git(self.repo, 'status', '--porcelain'), '')

    def test_source_conflict_is_not_discarded(self):
        git(self.repo, 'checkout', 'upstream')
        self.put('engine.txt', 'upstream semantics\n')
        self.upstream = self.commit('Changed semantics')
        git(self.repo, 'checkout', 'candidate')
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_rebase()
        self.assertEqual(git(self.repo, 'rev-parse', 'REBASE_HEAD'), self.source)
        self.assertIn('engine.txt', git(self.repo, 'diff', '--name-only', '--diff-filter=U'))

    def test_non_generated_tail_cannot_be_omitted(self):
        self.put('engine.txt', 'post-publication semantic correction\n')
        self.commit('Correction')
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_rebase()
        self.assertIn('fixtures/cardpacks/supported-playtest.manifest.json', git(self.repo, 'diff', '--name-only', '--diff-filter=U'))

    def test_missing_candidate_tree_fails_closed_on_conflict(self):
        self.tree = '0' * 40
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_rebase()

    def test_ordinary_nonconflicting_rebase_keeps_publication(self):
        self.upstream = self.base
        result = self.run_rebase()
        self.assertEqual(result['strategy'], 'ordinary')
        self.assertEqual(git(self.repo, 'rev-parse', 'HEAD'), self.target)


if __name__ == '__main__':
    unittest.main()
