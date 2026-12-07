"""An unverified draft candidate may omit the cases the reviewer must finish.

The `needs_review` handoff packages the editor's granted files as an explicitly
unverified draft candidate and queues it for review. The reviewed-packet flow
says that draft "grants no check credit and may omit required card cases. The
reviewer must finish those cases" -- but the seed check required them anyway, so
the one packet shape this path exists to serve could never enter review.

Packet ice-cap-31785874 failed both its review attempts that way on 2026-09-19,
with `seed candidate exceeds the packet grant` when nothing exceeded anything:
41 changed paths, all inside the grant, 256 allowed, and the eight required
`.mtg`/`.check` files simply not written yet. One message covered four unrelated
conditions, so the error said the opposite of the truth -- too few paths, not
too many.

The completeness rule still holds where it belongs: `audit` refuses a result
whose changed paths omit an assigned case source.
"""

from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_contract as contract


RUNNER = Path(__file__).resolve().parents[1] / "card-agent-runner.py"


class SeedCandidateGrantTests(unittest.TestCase):
    """The check is inline in an entry point, so assert on its exact source."""

    def setUp(self):
        source = RUNNER.read_text()
        start = source.index('grant = job["path_grant"]')
        self.block = source[start:source.index("patch = subprocess.run(", start)]

    def test_only_an_unverified_draft_may_omit_required_paths(self):
        self.assertIn('missing and candidate["verification"] != "unverified"', self.block)
        self.assertIn("seed candidate omits required paths", self.block)

    def test_an_out_of_grant_path_is_still_refused_and_named(self):
        self.assertIn("grant_allows(grant, path)", self.block)
        self.assertIn("seed candidate exceeds the packet grant", self.block)
        self.assertIn('", ".join(outside[:20])', self.block)

    def test_the_file_limit_is_still_enforced_separately(self):
        self.assertIn('len(changed) > grant["max_changed_files"]', self.block)
        self.assertIn("over its", self.block)

    def test_an_empty_candidate_is_still_refused(self):
        self.assertIn("if not changed:", self.block)
        self.assertIn("seed candidate changes nothing", self.block)

    def test_each_condition_now_has_its_own_message(self):
        messages = set(re.findall(r'raise ValueError\(\s*f?"([^"]+)', self.block))
        self.assertGreaterEqual(len(messages), 4, messages)

    def test_the_unverified_exemption_does_not_widen_the_grant(self):
        # The exemption is about completeness only; every path still has to be
        # inside the grant, which is what the real candidate satisfied.
        grant = {"exact": ["compliance/cases/sets/ICE/battle-cry.mtg"],
                 "roots": ["compliance/", "crates/", "fixtures/", "web/"]}
        self.assertTrue(contract.grant_allows(grant, "crates/vizier-content-magic-compiler/src/compiler.rs"))
        self.assertFalse(contract.grant_allows(grant, "policy/card-scale-architecture.json"))


class AuditStillRequiresTheCasesTests(unittest.TestCase):
    def test_audit_refuses_a_result_missing_its_assigned_cases(self):
        source = (RUNNER.parent / "card_agent_tools.py").read_text()
        start = source.index("def audit_job(")
        block = source[start:start + 2000]
        self.assertIn("assigned case sources are missing", block)
        self.assertIn("missing = [path for path in required if path not in changed]", block)

    def test_the_receipt_is_compared_with_a_moves_source_listed(self):
        source = RUNNER.read_text()
        start = source.index('raise ValueError("seed candidate tree changed")')
        block = source[start:source.index("seed candidate changed-path receipt differs", start)]
        self.assertIn('"diff", "--no-renames", "--name-only"', block)
        # A receipt recorded before that names a move by its destination only; the grant still sees both.
        self.assertIn('"diff", "--find-renames", "--name-only"', block)
        self.assertIn('candidate["changed_paths"] not in (changed, renamed)', block)


if __name__ == "__main__":
    unittest.main()
