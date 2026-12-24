from __future__ import annotations

import hashlib
import importlib.util
from pathlib import Path
import shlex
import sys
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "classify-unlimited-increment.py"
SPEC = importlib.util.spec_from_file_location("vizier_increment_scope", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
scope = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = scope
SPEC.loader.exec_module(scope)


class IncrementScopeTests(unittest.TestCase):
    def test_systemic_promotion_rejects_before_checks_or_shard_writes(self) -> None:
        gate_path = SCRIPT.parent / "check-card-increment.sh"
        result = subprocess.run(
            (str(gate_path), "--systemic", "--set-code", "ARN", "--promote",
             "b18b9869-8490-4875-a5bb-484c3299f2c5=set.ARN.jihad"),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=5,
        )
        self.assertEqual(result.returncode, 2, result.stdout)
        self.assertIn("no shards were changed", result.stdout)
        self.assertIn("candidate architecture gate", result.stdout)
        source = gate_path.read_text()
        preflight = source.index("Systemic promotion needs")
        self.assertLess(source.index('elif scope='), preflight)
        for operation in ("scripts/check-build-cache.py", "cargo fmt", "scripts/card_promotion.py"):
            self.assertLess(preflight, source.index(operation))

    def test_card_gate_selects_all_filters_from_one_corpus_load(self) -> None:
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        selection = gate.split("\npassed_cases=()\n", 1)[1].split("\ntiming_directory=", 1)[0]
        self.assertEqual(selection.count('"${compliance_command[@]}"'), 1)
        self.assertIn('select all "${selection_arguments[@]}"', selection)
        self.assertIn('--filter "$case_filter"', selection)
        self.assertIn('--case "$promotion_case"', selection)
        self.assertIn('--case "$required_case"', selection)

    def test_required_cases_are_exact_and_do_not_become_promotion_links(self) -> None:
        # The framework lane validates the full corpus. Two cases exercise the
        # actual runner CLI here without regenerating the coverage indexes.
        foundation = "foundation.combat.bear_damages_player"
        second = "foundation.mana.activated_random_discard_cost"
        directory = self.enterContext(tempfile.TemporaryDirectory())
        corpus = Path(directory) / "compliance"
        for relative in ("cases", "coverage", "spec/vectors/valid", "spec/vectors/invalid"):
            (corpus / relative).mkdir(parents=True)
        empty_rule_index = hashlib.sha256(b"\n").hexdigest()
        rules = (
            'rules_release = "test-rules"\n'
            'rules_sha256 = "test-hash"\n'
            'rule_count = 0\n'
            f'rule_index_sha256 = "{empty_rule_index}"\n'
        )
        (corpus / "corpus.conf").write_text(
            rules + 'grammar_version = 3\noracle_release = "test-oracle"\n'
            'default_profile = "isolated_action_v3"\nsuites = ["comprehensive.conf"]\n'
            '[paths]\ncomprehensive_coverage = "coverage/rules.conf"\n'
            'set_coverage = "coverage/sets.conf"\n'
            '[limits]\ninput_bytes = 1024\nstatements = 16\nnested_blocks = 4\nlist_items = 16\n',
            encoding="utf-8",
        )
        (corpus / "coverage/rules.conf").write_text(rules, encoding="utf-8")
        (corpus / "coverage/sets.conf").write_text("sets = []\n", encoding="utf-8")
        (corpus / "comprehensive.conf").write_text(
            'name = "comprehensive"\nkind = "comprehensive"\nselect = { all = true }\n',
            encoding="utf-8",
        )
        for number, case_id in enumerate((foundation, second)):
            (corpus / f"cases/{number}.mtg").write_text(
                f'compliance = 3;\nid = "{case_id}";\ncase = "Selection fixture";\n'
                'rules = "test-rules";\noracle = "test-oracle";\n'
                'defaults = isolated_action_v3;\nstate {}\nactions {}\n',
                encoding="utf-8",
            )
            (corpus / f"cases/{number}.check").write_text("legal;\nA.life = 20;\n", encoding="utf-8")
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text()
        prefix = gate.split('\nif [[ $systemic == true ]]', 1)[0]
        prefix = prefix.replace(
            'repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)',
            "repository_root=/unused/trusted/executor",
        )
        shared_output = 'derived_root=$(python3 "$repository_root/scripts/prepare-compliance-corpus.py" --print-output-root)'
        self.assertEqual(prefix.count(shared_output), 1)
        prefix = prefix.replace(shared_output, f"derived_root={shlex.quote(directory)}")
        selection = gate.split("\npassed_cases=()\n", 1)[1].split("\ntiming_directory=", 1)[0]
        selection = 'passed_cases=()\n' + selection
        harness = prefix + '\n' + selection + '\nprintf "%s\\n" "${passed_cases[@]}"\n'
        args = ["--repository-root", str(SCRIPT.parent.parent), "--candidate-only",
                "--set-code", "FEM", "--case", foundation]
        result = subprocess.run(
            ["bash", "-c", harness, "selection-test", *args, "--case", second],
            capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(set(result.stdout.splitlines()), {foundation, second})
        for missing in ("bear_damages_player", "foundation.combat.*", "foundation.absent"):
            with self.subTest(missing=missing):
                result = subprocess.run(
                    ["bash", "-c", harness, "selection-test", *args, "--case", missing],
                    capture_output=True, text=True, timeout=10,
                )
                self.assertNotEqual(result.returncode, 0, result.stdout)
                self.assertIn("not in suite", result.stderr)
        result = subprocess.run(
            ["bash", "-c", harness, "selection-test", *args, "--case"],
            capture_output=True, text=True, timeout=5,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("requires an exact CASE_ID", result.stderr)

    def test_promotion_refreshes_evidence_from_verified_records_not_membership(self) -> None:
        # Class packets (2026-09-24, 5DN/5ED/6ED) promoted cards the supported
        # membership did not list yet; the membership-selected sync dropped
        # their rows and every one failed "evidence omits assigned Oracle
        # identity". Run the gate's real promotion and closing checks on stubs.
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        tail = "if [[ ${#promotion_specs[@]} != 0 ]]; then\n  promotion_command=("
        section = tail + gate.split(tail, 1)[1].split('\ngit -C "$repository_root" diff --check HEAD', 1)[0]
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (root / "scripts").mkdir()
        for name in ("card_promotion.py", "check-card-agent-cardpack.sh",
                     "update-card-set-playtest.sh", "update-vertical-slice.sh"):
            stub = root / "scripts" / name
            stub.write_text('#!/bin/sh\necho "' + name + ' $*" >> "$CALLS"\n')
            stub.chmod(0o755)
        (root / "bin").mkdir()
        (root / "bin" / "python3").write_text('#!/bin/sh\nexec "$@"\n')
        (root / "bin" / "python3").chmod(0o755)

        def run(promotions):
            calls = root / "calls.txt"
            calls.unlink(missing_ok=True)
            harness = ("systemic=false\nset_code=5DN\npassed_cases=(set.5DN.tyrranax)\n"
                       f"repository_root={shlex.quote(str(root))}\n"
                       f"promotion_specs=({' '.join(promotions)})\n" + section + "\n")
            result = subprocess.run(
                ["bash", "-euo", "pipefail", "-c", harness],
                env={"PATH": f"{root / 'bin'}:/usr/bin:/bin", "CALLS": str(calls)},
                capture_output=True, text=True, timeout=10,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            return calls.read_text().splitlines()

        identity = "28ecc209-d78b-4b37-8411-fb8079f6e088"
        self.assertEqual(run([f"{identity}=set.5DN.tyrranax"]), [
            f"card_promotion.py --set-code 5DN --passed-case set.5DN.tyrranax --promote {identity}=set.5DN.tyrranax",
            f"check-card-agent-cardpack.sh 5DN {identity}",
            "update-vertical-slice.sh --check",
        ])
        self.assertEqual(run([]), ["update-vertical-slice.sh --check", "update-card-set-playtest.sh --check 5DN"])

    def test_a_promoted_case_a_support_record_already_cites_is_not_pending(self) -> None:
        # Batch 0c44f207's packet union (2026-09-24) replayed the 5DN class promotion on a merged tree whose
        # record already cited set.5DN.tyrranax; marking it pending made the index generator raise KeyError.
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        block = "promotion_case_ids=()\n" + gate.split("\npromotion_case_ids=()\n", 1)[1].split("\nderived_root=", 1)[0]
        cited, uncited = "set.2ED.animate_wall_attacks", "set.2ED.not_yet_cited"
        harness = (f"repository_root={shlex.quote(str(SCRIPT.parent.parent))}\nset_code=2ED\n"
                   "additional_pending_set_cases=(set.2ED.caller_declared)\n"
                   f"promotion_specs=(c7a6a165-b709-46e0-ae42-6f69a17c0621=foundation.x,{cited},{uncited})\n"
                   + block + '\nprintf "%s\\n" "${pending_set_cases[@]}"\n')
        result = subprocess.run(["bash", "-euo", "pipefail", "-c", harness],
                                capture_output=True, text=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ["set.2ED.caller_declared", uncited])

    def test_packet_union_runs_read_its_prepared_corpus_and_skip_only_the_shared_source_checks(self) -> None:
        # A packet union (2026-09-25) asks every run for its pending cases, checks the clean source once
        # per distinct list and then runs the groups against that read-only corpus view. Execute the real
        # parser, pending computation and source-check section with every other command stubbed.
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        prefix = gate.split('\nif [[ $candidate_only == false ]]; then', 1)[0]
        prefix = prefix.replace(
            'repository_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)',
            "repository_root=" + shlex.quote(str(SCRIPT.parent.parent)),
        )
        helpers = """
python3() {
  case "$1" in
    -|-c) command python3 "$@" ;;
    */prepare-compliance-corpus.py) [[ $2 == --print-output-root ]] && echo /default/derived || echo "RAN $*" ;;
    */classify-unlimited-increment.py) echo "RAN $*"; [[ $# == 2 ]] && return 0 || return 1 ;;
    *) echo "RAN $*" ;;
  esac
}
cargo() { echo "RAN cargo $*"; }
"""
        view = self.enterContext(tempfile.TemporaryDirectory())
        promoted = "c7a6a165-b709-46e0-ae42-6f69a17c0621=foundation.x,set.2ED.animate_wall_attacks,set.2ED.not_yet_cited"
        base = ["--candidate-only", "--set-code", "2ED", "--pending-set-case", "set.2ED.caller_declared",
                "--promote", promoted]

        def run(*extra):
            return subprocess.run(["bash", "-c", helpers + prefix, "increment-fixture", *extra, *base],
                                  capture_output=True, text=True, timeout=60)

        listed = run("--print-pending")
        self.assertEqual(listed.returncode, 0, listed.stderr)
        self.assertEqual(listed.stdout.splitlines(), ["set.2ED.caller_declared", "set.2ED.not_yet_cited"])
        digest = hashlib.sha256("".join(case + "\n" for case in sorted(listed.stdout.split())).encode()).hexdigest()
        reused = run("--derived-root", view, "--source-checks-passed", digest)
        self.assertEqual(reused.returncode, 0, reused.stderr)
        self.assertNotIn("RAN", reused.stdout)
        self.assertIn("the packet union classified this clean source", reused.stdout)
        full = run("--derived-root", view)
        self.assertEqual(full.returncode, 0, full.stderr)
        # Without the digest the run checks its own source; the corpus it prepares is the view it was given.
        for command in ("classify-unlimited-increment.py", "check-build-cache.py", "cargo fmt",
                        f"/{Path(view).name}/compliance --pending-set-case", "check-card-scale-architecture.py"):
            self.assertIn(command, full.stdout)
        other = run("--derived-root", view, "--source-checks-passed", "0" * 64)
        self.assertEqual(other.returncode, 2)
        self.assertIn("other pending set cases", other.stderr)
        self.assertNotIn("RAN", other.stdout)
        unbound = run("--source-checks-passed", digest)
        self.assertEqual(unbound.returncode, 2)
        self.assertIn("requires --derived-root", unbound.stderr)

    def test_card_gate_runs_each_case_with_the_liveness_timeout_the_knob_names(self) -> None:
        # Three conversion packets' native reviews (2026-10-17) failed "adapter timed out during batch
        # execution" at load 90 to 120 on alpha with the runner's 30 s default, each spending an attempt.
        # Execute the gate's real knob block and case run with the runner stubbed.
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        knob = "case_timeout_seconds=" + gate.split("\ncase_timeout_seconds=", 1)[1].split(
            '\ncd "$repository_root"', 1)[0]
        run = "timing_directory=" + gate.split("\ntiming_directory=", 1)[1].split(
            "\nif [[ ${#promotion_specs[@]} != 0 ]]; then\n  python3 - ", 1)[0]
        harness = ("set -euo pipefail\n" + knob + "\nrepository_root=$1\nadapter=$repository_root/adapter\n"
                   "compliance_command=(echo RUNNER)\npassed_cases=(set.FEM.a foundation.b)\n" + run + "\n")

        def execute(environment):
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                pack = root / "fixtures/cardpacks/supported-playtest/core.bin"
                pack.parent.mkdir(parents=True)
                pack.write_bytes(b"published pack")
                adapter = root / "adapter"
                adapter.write_text(
                    '#!/bin/sh\n[ "$1" = --oracle-pack ] && [ "$3" = check-published-pack ] && '
                    '[ "$(cat "$2/core.bin")" = "published pack" ]\n'
                )
                adapter.chmod(0o755)
                return subprocess.run(["bash", "-c", harness, "test", directory],
                                      env={"PATH": "/usr/bin:/bin", **environment},
                                      capture_output=True, text=True, timeout=10)

        result = execute({})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("RUNNER test all --adapter ", result.stdout)
        self.assertIn(" --adapter-arg=--oracle-pack --adapter-arg=", result.stdout)
        self.assertIn(" --transport batch --jobs 4 --timeout 180 --case set.FEM.a "
                      "--case foundation.b --json-report ", result.stdout)
        result = execute({"VIZIER_CARD_CASE_TIMEOUT_SECONDS": "45"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(" --jobs 4 --timeout 45 --case ", result.stdout)
        result = execute({"VIZIER_CARD_CASE_TIMEOUT_SECONDS": ""})   # empty is unset: the default
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(" --jobs 4 --timeout 180 --case ", result.stdout)
        for value in ("0", "7201", "soon", "1.5"):
            with self.subTest(value=value):
                result = execute({"VIZIER_CARD_CASE_TIMEOUT_SECONDS": value})
                self.assertEqual(result.returncode, 2, result.stdout)
                self.assertIn("VIZIER_CARD_CASE_TIMEOUT_SECONDS must be from 1 through 7200", result.stderr)
                self.assertNotIn("RUNNER", result.stdout)

    def test_card_gate_runs_runtime_content_and_offline_compiler_tests(self) -> None:
        gate = (SCRIPT.parent / "check-card-increment.sh").read_text(encoding="utf-8")
        for name in ("packages", "test_packages"):
            body = gate.split(f"\n{name}=(\n", 1)[1].split("\n)", 1)[0]
            with self.subTest(package_list=name):
                self.assertIn("  -p vizier-content-magic\n", body + "\n")
                self.assertIn("  -p vizier-content-magic-compiler\n", body + "\n")
                self.assertIn("  -p vizier-compliance\n", body + "\n")

    def test_public_and_persisted_contracts_are_systemic(self) -> None:
        cases = {
            "proto/vizier/mtg/v2/boundary.proto": "Protobuf contract",
            "policy/card-scale-architecture.json": "card-scale architecture baseline",
            "policy/card-scale-behavior.json": "card-scale behavior baseline",
            "policy/compatibility-versions.json": "compatibility boundary ownership",
            "policy/required-tests.json": "required Rust test selection",
            "scripts/check-card-scale-architecture.py": "card-scale architecture gate",
            "scripts/card_support.py": "card-support shard contract",
            "scripts/card_evidence.py": "aggregate card-evidence contract",
            "fixtures/card-support/2ED/collection.json": (
                "card-support collection contract"
            ),
            "crates/vizier-magic-wire/src/wire/checkpoint.rs": (
                "checkpoint or public wire contract"
            ),
            "crates/vizier-magic/src/game/in_flight.rs": (
                "persisted command or state contract"
            ),
            "scripts/build-client-wasm.sh": "client WASM build",
        }

        for path, expected in cases.items():
            with self.subTest(path=path):
                self.assertEqual(scope.reason_for_path(path), expected)

    def test_ordinary_card_inputs_do_not_force_systemic_scope(self) -> None:
        for path in (
            "crates/vizier-content-magic-compiler/src/compiler_prevention.rs",
            "compliance/cases/sets/2ED/example.mtg",
            "fixtures/cards/unlimited-audit.json",
            "fixtures/card-support/2ED/cards/17/card.json",
            "fixtures/cardpacks/unlimited-playtest.evidence",
            "fixtures/card-support/ARN/cards/17/card.json",
            "fixtures/cardpacks/sets/ATQ-playtest.evidence",
        ):
            with self.subTest(path=path):
                self.assertIsNone(scope.reason_for_path(path))

    def test_classification_keeps_only_systemic_paths(self) -> None:
        self.assertEqual(
            scope.classify_paths(
                (
                    "design/unlimited/plan.md",
                    "crates/vizier-client-core/src/kernel.rs",
                )
            ),
            (
                (
                    "crates/vizier-client-core/src/kernel.rs",
                    "client kernel contract",
                ),
            ),
        )

    def test_card_worker_cannot_refresh_aggregate_outputs(self) -> None:
        failures = scope.card_worker_output_failures(
            (
                "fixtures/card-support/2ED/cards/17/card.json",
                "compliance/cases/sets/2ED/card.mtg",
                "fixtures/cards/unlimited-playtest.jsonl",
                "fixtures/cardpacks/unlimited-playtest.vzc",
                "fixtures/cardpacks/supported-playtest/evidence.bin",
            )
        )
        self.assertEqual(
            failures,
            (
                (
                    "fixtures/cards/unlimited-playtest.jsonl",
                    "aggregate playtest source",
                ),
                (
                    "fixtures/cardpacks/unlimited-playtest.vzc",
                    "published cardpack",
                ),
                ("fixtures/cardpacks/supported-playtest/evidence.bin", "published supported cardpack"),
            ),
        )

    def test_only_an_open_grant_may_edit_central_source_owners(self) -> None:
        paths = (
            "compliance/cases/sets/ICE/green-scarab.mtg",
            "crates/vizier-rules/src/model.rs",
            "crates/vizier-content-magic-compiler/src/authoring.rs",
            "fixtures/cardpacks/supported-playtest/evidence.bin",
        )
        self.assertEqual(
            scope.card_worker_output_failures(paths),
            (
                ("crates/vizier-rules/src/model.rs", "central rules IR"),
                ("crates/vizier-content-magic-compiler/src/authoring.rs", "central compiler model"),
                ("fixtures/cardpacks/supported-playtest/evidence.bin", "published supported cardpack"),
            ),
        )
        # Generated outputs stay forbidden: integration regenerates them.
        self.assertEqual(
            scope.card_worker_output_failures(paths, open_grant=True),
            (("fixtures/cardpacks/supported-playtest/evidence.bin", "published supported cardpack"),),
        )

    def test_non_card_change_does_not_use_card_worker_policy(self) -> None:
        self.assertEqual(
            scope.card_worker_output_failures(
                ("fixtures/cardpacks/unlimited-playtest.vzc",)
            ),
            (),
        )

    def test_new_set_worker_cannot_refresh_its_aggregate_outputs(self) -> None:
        failures = scope.card_worker_output_failures(
            (
                "fixtures/card-support/ARN/cards/17/card.json",
                "fixtures/cards/sets/ARN/audit.json",
                "fixtures/cardpacks/sets/ARN-playtest.vzc",
                "fixtures/cardpacks/sets/ARN-playtest.evidence",
                "design/early-expansions/ARN-tracker.md",
            )
        )
        self.assertEqual(
            failures,
            (
                ("fixtures/cards/sets/ARN/audit.json", "generated compiler audit"),
                ("fixtures/cardpacks/sets/ARN-playtest.vzc", "set publication artifact"),
                ("design/early-expansions/ARN-tracker.md", "generated tracker"),
            ),
        )


if __name__ == "__main__":
    unittest.main()
