import contextlib
import io
import re
import sys
import unittest
from dataclasses import replace
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

import hosted_parts
import verify


class HostedPartTests(unittest.TestCase):
    def test_the_parts_hold_each_stage_of_the_gate_once(self) -> None:
        whole = [stage.name for stage in verify.stages()]
        found = [
            stage.name
            for part in hosted_parts.PARTS
            for stage in hosted_parts.select(verify.stages(), part)
            if stage.name not in hosted_parts.SHARED
        ]
        self.assertEqual(sorted([*found, *hosted_parts.SHARED]), sorted(whole))

    def test_each_part_checks_the_tools_first(self) -> None:
        for part in hosted_parts.PARTS:
            names = [stage.name for stage in hosted_parts.select(verify.stages(), part)]
            self.assertEqual(set(names[:2]), set(hosted_parts.SHARED), part)

    def test_no_part_is_the_whole_gate(self) -> None:
        self.assertEqual(hosted_parts.select(verify.stages(), None), verify.stages())

    def test_a_new_or_a_missing_stage_is_refused(self) -> None:
        stages = verify.stages()
        for changed in ((*stages, replace(stages[0], name="new-stage")), stages[:-1]):
            with self.assertRaisesRegex(ValueError, "do not hold each stage once"):
                hosted_parts.select(changed, "checks")

    def test_the_workflow_runs_every_part(self) -> None:
        workflow = (ROOT / ".github/workflows/verify.yml").read_text()
        listed = re.search(r"^\s*part: \[([^\]]+)\]$", workflow, re.MULTILINE)
        assert listed is not None
        self.assertEqual(
            [name.strip() for name in listed[1].split(",")], list(hosted_parts.PARTS)
        )
        self.assertIn("--hosted-ci --part ${{ matrix.part }}", workflow)

    def test_a_part_is_only_for_the_hosted_gate(self) -> None:
        with contextlib.redirect_stderr(io.StringIO()) as errors:
            self.assertEqual(verify.main(["--part", "checks", "--list"]), 2)
        self.assertIn("--part needs --hosted-ci", errors.getvalue())


if __name__ == "__main__":
    unittest.main()
