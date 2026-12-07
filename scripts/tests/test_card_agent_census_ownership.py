"""The stale-census debt line must not send a card editor out of its grant.

`check-card-scale-architecture.py check` reports a stale middle-tier census by
telling the reader to run `refresh-census`. That regenerates
`policy/card-scale-middle-tier-census.json`, which no card path grant covers, so
a card editor that follows it spends an attempt and is then rejected by the
authority audit. Alone the line is deferred and never reaches a reader; reported
alongside other architecture debt it does. On 2026-09-19 packet review
ice-cap-ad473fc1 followed it and returned `needs_foundation` asking for a grant
on that generated census, when its real blocker was seven card-shaped debts
inside its own grant.
"""

from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

from test_card_agent_tools_help import tools


OTHER_DEBT = "architecture debt: new middle-tier sibling cluster ActionKind::prefix:Draw"


class CensusOwnershipTests(unittest.TestCase):
    def run_check(self, returncode, stderr):
        completed = subprocess.CompletedProcess(("check",), returncode, "growth\n", stderr)
        with patch.object(tools.check_status, "note_stage"), \
                patch.object(tools.subprocess, "run", return_value=completed), \
                patch.object(tools, "write_bounded"), \
                patch("sys.stderr", new_callable=lambda: __import__("io").StringIO()) as err, \
                patch("sys.stdout", new_callable=lambda: __import__("io").StringIO()) as out:
            raised = None
            try:
                tools.check_candidate_architecture(Path("/work"))
            except subprocess.CalledProcessError as error:
                raised = error
            return raised, out.getvalue(), err.getvalue()

    def test_census_alone_is_still_deferred_silently(self):
        raised, out, err = self.run_check(1, tools.STALE_MIDDLE_TIER_FAILURE + "\n")
        self.assertIsNone(raised)
        self.assertIn("Deferred generated middle-tier census refresh", out)
        self.assertNotIn("Do not run refresh-census", err)

    def test_a_folded_variant_beside_the_stale_census_is_deferred_with_it(self):
        """The first definition fold (2026-10-17) removed EffectSpec::EntersChooseCharacteristics; the census, stale,
        still named it, and the check stopped the packet after its paired proof had passed."""
        unknown = (tools.UNKNOWN_CENSUS_VARIANT + "effect_spec variant EntersChooseCharacteristics")
        raised, out, _err = self.run_check(1, unknown + "\n" + tools.STALE_MIDDLE_TIER_FAILURE + "\n")
        self.assertIsNone(raised)
        self.assertIn("Deferred generated middle-tier census refresh", out)
        raised, _out, _err = self.run_check(1, unknown + "\n")   # a current census naming an unknown variant fails
        self.assertIsNotNone(raised)

    def test_census_beside_other_debt_names_its_owner(self):
        stderr = tools.STALE_MIDDLE_TIER_FAILURE + "\n" + OTHER_DEBT + "\n"
        raised, _out, err = self.run_check(1, stderr)
        self.assertIsNotNone(raised)
        self.assertIn("refreshed at publication", err)
        self.assertIn("Do not run refresh-census", err)

    def test_other_debt_alone_gets_no_census_note(self):
        raised, _out, err = self.run_check(1, OTHER_DEBT + "\n")
        self.assertIsNotNone(raised)
        self.assertNotIn("Do not run refresh-census", err)

    def test_a_passing_check_says_nothing(self):
        raised, _out, err = self.run_check(0, "")
        self.assertIsNone(raised)
        self.assertNotIn("Do not run refresh-census", err)

    def test_the_census_really_is_outside_every_open_grant_root(self):
        import card_agent_contract as contract

        census = "policy/card-scale-middle-tier-census.json"
        self.assertFalse(
            any(census.startswith(root) for root in contract.OPEN_GRANT_ROOTS),
            "the census would be in grant; this note would then be wrong",
        )


if __name__ == "__main__":
    unittest.main()
