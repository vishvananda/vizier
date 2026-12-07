"""Logical executor placements: the Mac (`local`), the staging host (`ralph`) and alpha (2026-09-30)."""

import json
from pathlib import Path
import tempfile
import unittest

import card_agent_profiles as profiles


class PlacementTests(unittest.TestCase):
    def bindings(self, placement):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / 'bindings.json'
        path.write_text(json.dumps({'contract': profiles.BINDING_CONTRACT, 'bindings': {
            'opus-packet-review': {'backend': 'codex', 'model': 'gpt-6.1-sol', 'reasoning_effort': 'high',
                                   'placement': placement}}}))
        return {profiles.BINDINGS_ENV: str(path)}

    def test_alpha_is_a_host_its_services_declare(self):
        self.assertEqual(profiles.logical_host({profiles.HOST_ENV: 'alpha'}), 'alpha')
        with self.assertRaisesRegex(ValueError, 'unknown card-agent host placement'):
            profiles.logical_host({profiles.HOST_ENV: 'beta'})

    def test_a_role_placed_on_alpha_resolves_there_and_nowhere_else(self):
        profile = profiles.resolve('opus-packet-review', environ=self.bindings('alpha'))
        self.assertEqual((profile.placement, profile.model), ('alpha', 'gpt-6.1-sol'))
        self.assertNotEqual(profile.placement, profiles.logical_host({profiles.HOST_ENV: 'ralph'}))
        with self.assertRaisesRegex(ValueError, 'invalid card-agent execution binding'):
            profiles.resolve('opus-packet-review', environ=self.bindings('beta'))


if __name__ == '__main__':
    unittest.main()
