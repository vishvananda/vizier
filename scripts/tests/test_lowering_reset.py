"""The reset entry of the serialized boundary policy opens the Oracle lowering reset."""

import json
from pathlib import Path
import unittest

import lowering_reset

ROOT = Path(__file__).resolve().parents[2]


class LoweringResetTests(unittest.TestCase):
    def test_the_checked_in_policy_has_the_reset_open(self):
        self.assertTrue(lowering_reset.open_at(ROOT))

    def test_an_absent_entry_or_policy_is_closed(self):
        self.assertFalse(lowering_reset.parse(None))
        self.assertFalse(lowering_reset.parse(json.dumps({"schema": 1, "boundaries": {}})))

    def test_a_malformed_entry_is_refused(self):
        for reset in ({}, {"design": "d", "opened": "x"}, {"design": "d", "opened": "x", "obligation": " "}, "open"):
            with self.assertRaisesRegex(ValueError, "reset needs exactly"):
                lowering_reset.parse(json.dumps({"reset": reset}))


if __name__ == "__main__":
    unittest.main()
