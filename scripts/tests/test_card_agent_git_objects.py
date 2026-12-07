"""Batched proof reads preserve exact paths, modes and complete object bytes."""

import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_git_objects as objects


class GitObjectTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.git('init', '-q')
        self.git('config', 'user.name', 'Test')
        self.git('config', 'user.email', 'test@example.invalid')
        self.contents = {'plain': b'first\n', 'binary': b'\x00\n\xffbody\n', 'empty': b'',
                         'with\ttab\nand newline': b'escaped filename\n', 'literal*': b'literal star\n',
                         'literal-more': b'not selected by the literal star\n', 'alias': b'first\n'}
        for name, content in self.contents.items():
            (self.root / name).write_bytes(content)
        (self.root / 'link').symlink_to('plain')
        (self.root / 'program').write_text('#!/bin/sh\nexit 0\n')
        (self.root / 'program').chmod(0o755)
        self.git('add', '.')
        self.git('commit', '-qm', 'Known objects')
        self.head = self.git('rev-parse', 'HEAD').decode().strip()

    def git(self, *args):
        return subprocess.check_output(('git', *args), cwd=self.root, stderr=subprocess.PIPE)

    def test_all_bytes_and_literal_names_are_read_with_two_git_processes(self):
        actual = objects.bounded_run
        with patch.object(objects, 'bounded_run', wraps=actual) as commands:
            result = objects.regular_many(self.root, self.head, self.contents)
        self.assertEqual(result, self.contents)
        self.assertEqual(commands.call_count, 2)
        self.assertEqual(objects.regular_many(self.root, self.head, ['literal*']), {'literal*': self.contents['literal*']})
        self.assertEqual(objects.regular_many(self.root, self.head, ['plain', 'plain']), {'plain': b'first\n'})

    def test_empty_selection_launches_no_process(self):
        with patch.object(objects, 'bounded_run') as command:
            self.assertEqual(objects.regular_many(self.root, self.head, []), {})
        command.assert_not_called()

    def test_missing_symlink_directory_and_executable_modes_remain_rejected(self):
        for name in ('absent', 'link', '.', 'program'):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, 'existing regular file'):
                objects.regular_many(self.root, self.head, [name])
        self.assertEqual(objects.regular_many(self.root, self.head, ['program'], executable=True),
                         {'program': (self.root / 'program').read_bytes()})
        with self.assertRaisesRegex(ValueError, 'existing regular file'):
            objects.regular_many(self.root, self.head, ['link'], executable=True)

    def test_committed_content_does_not_follow_working_file_replacement(self):
        (self.root / 'plain').write_bytes(b'changed\n')
        os.utime(self.root / 'plain', (1, 1))
        self.assertEqual(objects.regular_many(self.root, self.head, ['plain']), {'plain': b'first\n'})

    def test_missing_blob_is_not_accepted_from_its_tree_entry(self):
        identity = self.git('rev-parse', self.head + ':plain').decode().strip()
        (self.root / '.git/objects' / identity[:2] / identity[2:]).unlink()
        with self.assertRaisesRegex(ValueError, 'missing or malformed'):
            objects.regular_many(self.root, self.head, ['plain'])

    def test_truncated_reordered_corrupt_and_extra_object_responses_are_rejected(self):
        content = b'complete\x00payload\n'
        identity = hashlib.sha1(b'blob ' + str(len(content)).encode() + b'\0' + content).hexdigest()
        header = identity.encode() + b' blob ' + str(len(content)).encode() + b'\n'
        value = header + content + b'\n'
        self.assertEqual(objects.decode_blobs(value, [identity]), {identity: content})
        bad = [value[:-2], value + b'extra', value.replace(b'complete', b'corrupt!'),
               value.replace(b'blob', b'tree', 1), value.replace(identity.encode(), b'0' * 40, 1),
               identity.encode() + b' missing\n', identity.encode() + b' blob -1\n',
               identity.encode() + b' blob 99999999999999999999999999999999999999999999999\n']
        for response in bad:
            with self.subTest(response=response[:50]), self.assertRaises(ValueError):
                objects.decode_blobs(response, [identity])


if __name__ == '__main__':
    unittest.main()
