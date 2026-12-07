from pathlib import Path
import unittest

from mtg_compliance.check_format import deserialize_check
from mtg_compliance.expectation import compare_case_result


ROOT = Path(__file__).resolve().parents[2]
OBSERVATION = (ROOT / "spec" / "vectors" / "valid" / "observation.mtgobs").read_bytes()
LEGAL = deserialize_check(b"legal; A.life = 20; stack.objects = [];", "expected.check")


class ExpectationTests(unittest.TestCase):
    def test_partial_assertions_match(self) -> None:
        self.assertEqual(compare_case_result(LEGAL, 0, OBSERVATION), [])

    def test_changed_fact_fails(self) -> None:
        observation = OBSERVATION.replace(b"A.life = 20;", b"A.life = 18;")
        failures = compare_case_result(LEGAL, 0, observation)
        self.assertEqual(len(failures), 1)
        self.assertIn("value=18", failures[0].message)

    def test_incomplete_observation_fails_before_matching(self) -> None:
        observation = OBSERVATION.replace(b"A.life = 20;\n", b"")
        failures = compare_case_result(LEGAL, 0, observation)
        self.assertIn("complete observation omitted", failures[0].message)

    def test_illegal_result_ignores_output(self) -> None:
        expected = deserialize_check(b"illegal;", "expected.check")
        self.assertEqual(compare_case_result(expected, 1, b"any diagnostic"), [])

    def test_wrong_result_category_fails(self) -> None:
        failures = compare_case_result(LEGAL, 3, b"unsupported")
        self.assertIn("category 3", failures[0].message)

    def test_ordered_upcoming_turn_players_match(self) -> None:
        expected = deserialize_check(
            b"legal; turn.upcoming_players = [B, A];",
            "expected.check",
        )
        observation = OBSERVATION.replace(
            b"turn.upcoming_players = [];",
            b"turn.upcoming_players = [B, A];",
        )
        self.assertEqual(compare_case_result(expected, 0, observation), [])


if __name__ == "__main__":
    unittest.main()
