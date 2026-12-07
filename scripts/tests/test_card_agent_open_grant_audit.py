"""An open-grant packet implements its own foundation; a card-local job does not.

Optimistic packets hold the engine, compiler, fixture, compliance and web roots
up front so one reviewer turn can analyze and implement the foundation its cards
need. The card-worker output list fences a *closed* card-local grant out of the
shared owners it cannot reconcile, so the audit must not apply it to a packet
whose grant already covers them.
"""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from test_card_agent_tools_help import tools


CARD_CASE = "compliance/cases/sets/ICE/green-scarab.mtg"
CENTRAL_IR = "crates/vizier-rules/src/model.rs"


def job(**overrides):
    value = {
        "contract": tools.contract.JOB_CONTRACT,
        "job_kind": "parsed-consumer",
        "base_commit": "b" * 40,
        "cards": [],
        "allowed_paths": [CARD_CASE],
        "allowed_roots": ["compliance/", "crates/"],
        "path_grant": {"exact": [CARD_CASE], "required": [CARD_CASE],
                       "max_changed_files": 256, "roots": ["compliance/", "crates/"]},
        "claims": {"semantic": [], "source_domains": [], "serialized_boundaries": []},
    }
    value.update(overrides)
    return value


class OpenGrantAuditTests(unittest.TestCase):
    def audit(self, assignment, changed):
        commands = []

        def record(command, root, *arguments, **keywords):
            commands.append(tuple(command))

        # A real directory that is not a repository: the serialized-boundary obligations read the base
        # tree with `git show`, which answers "no such file" for the fake base commit instead of failing.
        with tempfile.TemporaryDirectory() as root, \
                patch.object(tools, "require_check_finished"), \
                patch.object(tools, "run", return_value=type("R", (), {"stdout": "b" * 40})()), \
                patch.object(tools, "changed_paths", return_value=changed), \
                patch.object(tools, "check_changed_design_documents"), \
                patch.object(tools, "check_characterization_sources"), \
                patch.object(tools, "check_whitespace"), \
                patch.object(tools, "checked", side_effect=record):
            tools.audit_job(Path(root), assignment, [])
        return commands

    GENERATED = "compliance/coverage/comprehensive.conf"

    def test_open_grant_packet_may_implement_central_rules_ir(self):
        self.audit(job(), [CARD_CASE, CENTRAL_IR])
        # Generated and published outputs stay fenced for an open grant too.
        with self.assertRaisesRegex(ValueError, "must not edit compliance/coverage/comprehensive.conf: generated rule coverage"):
            self.audit(job(), [CARD_CASE, CENTRAL_IR, self.GENERATED])

    def test_a_refreshed_census_is_refused_with_the_way_back(self):
        """Two reviewers obeyed `refresh-census`, met a bare refusal and returned needs_foundation."""
        census = "policy/card-scale-middle-tier-census.json"
        with self.assertRaisesRegex(ValueError, "paths exceed the job grant: " + census
                                    + r"\nPublication generates " + census + ".*Restore it.*not a needs_foundation"):
            self.audit(job(), [CARD_CASE, census])
        with self.assertRaises(ValueError) as refused:
            self.audit(job(), [CARD_CASE, "design/rules.md"])
        self.assertEqual(str(refused.exception), "paths exceed the job grant: design/rules.md")

    def test_card_local_grant_keeps_the_worker_output_fence(self):
        closed = job(allowed_roots=[],
                     path_grant={"exact": [CARD_CASE, CENTRAL_IR], "required": [CARD_CASE],
                                 "max_changed_files": 8},
                     allowed_paths=[CARD_CASE, CENTRAL_IR])
        self.audit(closed, [CARD_CASE])
        with self.assertRaisesRegex(ValueError, "must not edit " + CENTRAL_IR + ": central rules IR"):
            self.audit(closed, [CARD_CASE, CENTRAL_IR])

    def test_the_policy_is_this_runtimes_and_never_the_candidates_copy(self):
        """A packet's base can predate a policy flag or rule; its copy is not consulted."""
        commands = self.audit(job(), [CARD_CASE, CENTRAL_IR])
        self.assertEqual([command for command in commands if "classify-unlimited-increment.py" in " ".join(command)], [])

    def test_the_fenced_path_is_the_one_this_packet_needed(self):
        import importlib.util

        path = Path(tools.__file__).resolve().parent / "classify-unlimited-increment.py"
        spec = importlib.util.spec_from_file_location("classify_unlimited_fixture", path)
        scope = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scope)
        self.assertEqual(
            scope.card_worker_output_failures((CARD_CASE, CENTRAL_IR)),
            ((CENTRAL_IR, "central rules IR"),),
        )


if __name__ == "__main__":
    unittest.main()
