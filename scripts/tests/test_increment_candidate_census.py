import importlib.util
from pathlib import Path
import shlex
import subprocess
import sys
import unittest

from test_card_scale_architecture import architecture

SCRIPTS = Path(__file__).resolve().parents[1]


class CandidateCensusTests(unittest.TestCase):
    def test_real_increment_routes_only_candidate_checks_to_deferred_census(self):
        gate = (SCRIPTS / "check-card-increment.sh").read_text()
        # Execute the real parser through its architecture invocation; no builds,
        # promotion or repository writes. Helpers before that point are inert.
        prefix = gate.split('\nif [[ $candidate_only == false ]]; then', 1)[0]
        prefix = prefix.replace(
            'repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)',
            "repository_root=" + shlex.quote(str(SCRIPTS.parent)),
        )
        helpers = '''
python3() {
  case "$1" in
    */classify-unlimited-increment.py) [[ $# == 2 ]] && return 0 || return 1 ;;
    */check-card-scale-architecture.py) printf '%s\\n' "$@"; return "${ARCHITECTURE_STATUS:-0}" ;;
    *) return 0 ;;
  esac
}
cargo() { return 0; }
'''
        for candidate in (False, True):
            for status in (0, 1):
                with self.subTest(candidate=candidate, architecture_status=status):
                    harness = helpers + f"\nARCHITECTURE_STATUS={status}\n" + prefix
                    args = ["--set-code", "DRK", "--case", "set.DRK.example"]
                    if candidate:
                        args.append("--candidate-only")
                    result = subprocess.run(["bash", "-c", harness, "increment-fixture", *args],
                                            capture_output=True, text=True, timeout=5)
                    self.assertEqual(result.returncode, status, result.stderr)
                    self.assertEqual("--defer-middle-tier-refresh" in result.stdout.splitlines(), candidate)

    def test_stale_fingerprint_defers_but_growth_and_invalid_census_still_fail(self):
        baseline = {"middle_tier": {"single_consumer_variants": [], "sibling_clusters": []}}
        actual = {"middle_tier": {"input_fingerprint": "old", "expected_input_fingerprint": "new",
                                  "errors": [], "single_consumer_variants": [], "sibling_clusters": []}}
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertEqual(architecture.architecture_failures(failures, True), [])
        self.assertEqual(architecture.architecture_failures(failures, False), [architecture.STALE_MIDDLE_TIER_FAILURE])
        actual["middle_tier"]["single_consumer_variants"] = ["EffectSpec::CardSpecificGrowth"]
        actual["middle_tier"]["errors"] = ["invalid census identity"]
        failures = architecture.middle_tier_failures(baseline, actual)
        self.assertEqual(architecture.architecture_failures(failures, True), [
            "middle-tier census: invalid census identity",
            "new single-consumer middle-tier variant EffectSpec::CardSpecificGrowth",
        ])

    def test_publication_refreshes_and_production_gate_remains_strict(self):
        spec = importlib.util.spec_from_file_location("candidate_census_verify", SCRIPTS / "verify.py")
        verify = importlib.util.module_from_spec(spec)
        sys.modules[spec.name] = verify
        spec.loader.exec_module(verify)
        stage = next(stage for stage in verify.stages() if stage.name == "card-scale-architecture")
        self.assertEqual(stage.command[-1], "check")
        self.assertNotIn("--defer-middle-tier-refresh", stage.command)
        publication = (SCRIPTS / "update-publication-artifacts.sh").read_text()
        self.assertIn('"$repository_root/scripts/check-card-scale-architecture.py" refresh-census', publication)


if __name__ == "__main__":
    unittest.main()
