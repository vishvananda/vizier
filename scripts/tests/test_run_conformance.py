from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import textwrap
import time
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "run-conformance.sh"
REMEASURE = SCRIPT.with_name("compliance_budget_remeasure.py")


def environment(**values: str) -> dict[str, str]:
    """This process's environment without a measurement file a caller (the gate) may have set, plus `values`."""
    return {**{key: value for key, value in os.environ.items() if key != "VIZIER_TIMING_FILE"}, **values}


class ConformanceCorpusTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (self.root / "scripts").mkdir()
        (self.root / "compliance").mkdir()
        (self.root / "target/release").mkdir(parents=True)
        shutil.copy2(SCRIPT, self.root / "scripts/run-conformance.sh")
        shutil.copy2(REMEASURE, self.root / "scripts/compliance_budget_remeasure.py")
        (self.root / "fixtures/cardpacks").mkdir(parents=True)
        self.write("fixtures/cardpacks/supported-playtest.vzc", "published")
        self.write("scripts/prepare-compliance-corpus.py", '''
            import json, os, pathlib, runpy, subprocess, sys
            args = sys.argv[1:]
            root = pathlib.Path(args[args.index("--output-root") + 1])
            corpus = root / "compliance"
            corpus.mkdir()
            cases = [args[i + 1] for i, arg in enumerate(args) if arg == "--pending-set-case"]
            (corpus / "pending.json").write_text(json.dumps(cases))
            status = int(os.environ.get("PREPARE_EXIT", "0"))
            if status or "--run" not in args:
                sys.exit(status)
            script = pathlib.Path(__file__).resolve().parents[1] / "compliance/run.py"
            pending = [value for case in cases for value in ("--pending-set-case", case)]
            sys.argv = [str(script), "--root", str(corpus), *pending, *args[args.index("--run") + 1:]]
            runpy.run_path(str(script), run_name="__main__")
        ''')
        self.write("compliance/run.py", '''
            import json, os, pathlib, sys
            args = sys.argv[1:]
            root = pathlib.Path(args[args.index("--root") + 1])
            cases = [args[i + 1] for i, arg in enumerate(args) if arg == "--pending-set-case"]
            def verify():
                assert json.loads((root / "pending.json").read_text()) == cases
                pack_arg = args[args.index("--adapter-arg=--oracle-pack") + 1]
                pack = pathlib.Path(pack_arg.removeprefix("--adapter-arg="))
                assert pack.parent == root.parent and pack.read_text() == "published"
            verify()
            marker = pathlib.Path(os.environ["READY_MARKER"])
            pending = marker.with_suffix(".pending")
            pending.write_text(str(root))
            pending.replace(marker)
            if os.environ.get("WAIT_FOR_INPUT"):
                assert sys.stdin.readline().strip() == "continue"
            verify()
            print(json.dumps({"root": str(root), "cases": cases, "args": args}))
            sys.exit(int(os.environ.get("CONSUMER_EXIT", "0")))
        ''')
        adapter = self.write("target/release/vizier-compliance-adapter", '''
            #!/usr/bin/env bash
            if [[ "$1" == --oracle-pack && "$3" == check-published-pack ]]; then
              [[ -z "${PACK_CHECK_EXIT:-}" ]] || exit "$PACK_CHECK_EXIT"
              [[ $(cat "$2") == published ]] || exit 21
            else
              [[ "$1" == capabilities ]]
            fi
        ''')
        adapter.chmod(0o755)

    def write(self, relative: str, source: str) -> Path:
        path = self.root / relative
        path.write_text(textwrap.dedent(source).lstrip())
        return path

    def command(self, *cases: str) -> list[str]:
        args = ["bash", str(self.root / "scripts/run-conformance.sh"), "fast-prebuilt"]
        for case in cases:
            args.extend(("--pending-set-case", case))
        return args

    def start(self, name: str, *cases: str) -> tuple[subprocess.Popen, Path]:
        marker = self.root / name
        process = subprocess.Popen(
            self.command(*cases), stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            env=environment(READY_MARKER=str(marker), WAIT_FOR_INPUT="1"),
        )
        self.addCleanup(self.stop, process)
        deadline = time.monotonic() + 15
        while not marker.exists():
            if process.poll() is not None or time.monotonic() >= deadline:
                self.fail(f"consumer did not become ready: {process.poll()}")
            time.sleep(0.01)
        return process, Path(marker.read_text()).parent

    @staticmethod
    def stop(process: subprocess.Popen) -> None:
        if process.poll() is None:
            process.kill()
        process.communicate(timeout=5)

    def finish(self, process: subprocess.Popen, expected: list[str]) -> None:
        stdout, stderr = process.communicate("continue\n", timeout=15)
        self.assertEqual(process.returncode, 0, stderr)
        result = json.loads(stdout)
        self.assertEqual(result["cases"], expected)
        self.assertIn("batch", result["args"])

    def test_overlapping_consumers_keep_private_pending_membership(self) -> None:
        first_cases = ["set.ICE.first", "set.LEG.second"]
        first, first_root = self.start("first-ready", *first_cases)
        second, second_root = self.start("second-ready")
        self.assertNotEqual(first_root, second_root)
        self.assertTrue(first_root.is_dir())
        self.assertTrue(second_root.is_dir())
        self.finish(first, first_cases)
        self.assertFalse(first_root.exists())
        self.assertTrue(second_root.is_dir())
        self.finish(second, [])
        self.assertFalse(second_root.exists())

    def test_native_and_player_view_share_one_corpus_and_executable(self) -> None:
        result = subprocess.run(self.command('set.ICE.focused') + ['--player-view'],
            capture_output=True, text=True, timeout=15,
            env=environment(READY_MARKER=str(self.root / 'paired-ready')))
        self.assertEqual(result.returncode, 0, result.stderr)
        invocation, = map(json.loads, result.stdout.splitlines())
        args = invocation['args']
        self.assertEqual(invocation['cases'], ['set.ICE.focused'])
        self.assertEqual(args[args.index('--adapter') + 1], str(self.root / 'target/release/vizier-compliance-adapter'))
        self.assertNotIn('--legal-only', args)
        self.assertEqual(args[args.index('--also-player-view-report') + 1],
                         str(self.root / 'target/verify/conformance-player-view.json'))
        self.assertFalse(Path(invocation['root']).exists())

    def test_oracle_pack_uses_a_private_checked_snapshot_for_both_boundaries(self) -> None:
        pack = self.write('published test.vzc', 'published')
        marker = self.root / 'oracle-ready'
        process = subprocess.Popen(self.command('set.ICE.focused') + [
            '--player-view', '--oracle-pack', str(pack)], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            env=environment(READY_MARKER=str(marker), WAIT_FOR_INPUT='1'))
        self.addCleanup(self.stop, process)
        deadline = time.monotonic() + 15
        while not marker.exists():
            if process.poll() is not None or time.monotonic() >= deadline:
                self.fail(f'Oracle consumer did not become ready: {process.poll()}')
            time.sleep(0.01)
        pack.write_text('rebuilt while running')
        stdout, stderr = process.communicate('continue\n', timeout=15)
        self.assertEqual(process.returncode, 0, stderr)
        invocation = json.loads(stdout)
        self.assertIn('--also-player-view-report', invocation['args'])
        self.assertEqual(invocation['cases'], ['set.ICE.focused'])
        self.assertFalse(Path(invocation['root']).parent.exists())
        self.assertEqual(pack.read_text(), 'rebuilt while running')

    def test_oracle_pack_refusal_stops_before_corpus_execution(self) -> None:
        pack = self.write('legacy.vzc', 'legacy')
        marker = self.root / 'oracle-refused'
        result = subprocess.run(self.command() + ['--oracle-pack', str(pack)],
            capture_output=True, text=True, timeout=15, env=environment(READY_MARKER=str(marker)))
        self.assertEqual(result.returncode, 21)
        self.assertFalse(marker.exists())
        self.assertEqual(list((self.root / 'target/conformance-corpus').iterdir()), [])

    def test_a_case_over_its_budget_is_re_measured_through_the_same_corpus_base_and_boundaries(self) -> None:
        self.verify_remeasurement()

    def test_oracle_pack_budget_remeasurement_uses_the_same_published_snapshot(self) -> None:
        self.verify_remeasurement(oracle_pack=self.write('published.vzc', 'published'), oracle_ids=True)

    def verify_remeasurement(self, oracle_pack: Path | None = None, oracle_ids: bool = False) -> None:
        """Batch 16c32c0137 (2026-10-18) was refused for a 2 s case measured at 8.295 s under load 85."""
        self.write("compliance/run.py", '''
            import json, os, pathlib, sys
            args = sys.argv[1:]
            root = pathlib.Path(args[args.index("--root") + 1])
            pending = [args[i + 1] for i, arg in enumerate(args) if arg == "--pending-set-case"]
            assert json.loads((root / "pending.json").read_text()) == pending
            pack_arg = args[args.index("--adapter-arg=--oracle-pack") + 1]
            pack = pathlib.Path(pack_arg.removeprefix("--adapter-arg="))
            assert pack.parent == root.parent and pack.read_text() == "published"
            with open(os.environ["CALLS"], "a") as calls:
                calls.write(json.dumps(args) + "\\n")
            selected = [args[i + 1] for i, arg in enumerate(args) if arg == "--case"]
            # The whole run: a loaded host; the re-measure: the case's usual cost.
            cases = {"set.PLC.heroes_remembered": (8.295, 1.0), "set.PLC.quick": (1.0, 1.0)}
            remeasured = {"set.PLC.heroes_remembered": (2.2, 1.1)}
            with open(os.environ["VIZIER_TIMING_FILE"], "a") as out:
                for index, boundary in enumerate(("native", "player-view")):
                    for case in selected or cases:
                        elapsed = (remeasured if selected else cases)[case][index]
                        out.write(json.dumps({"name": f"compliance-case:{case}", "kind": "compliance-case",
                                              "boundary": boundary, "passed": True, "clock": "process-cpu",
                                              "elapsed_seconds": elapsed, "wall_seconds": elapsed,
                                              "limit_seconds": 6.0, "target_seconds": 2.0}) + "\\n")
        ''')
        # The host's own load never holds a test: the re-measure's load reader sees a quiet host.
        quiet = self.root / "quiet-host"
        quiet.mkdir()
        (quiet / "sitecustomize.py").write_text("import os\nos.getloadavg = lambda: (0.5, 0.5, 0.5)\n")
        measurements, calls = self.root / "measurements.jsonl", self.root / "calls.jsonl"
        earlier = ('{"name": "compliance-case:set.PLC.earlier", "kind": "compliance-case", "elapsed_seconds": 9.0, '
                   '"limit_seconds": 6.0}\n')
        measurements.write_text(earlier)
        options = ["--oracle-pack", str(oracle_pack)] if oracle_pack else []
        if oracle_ids:
            options.append("--oracle-ids")
        result = subprocess.run(self.command("set.ICE.pending") + ["--player-view", *options], capture_output=True, text=True,
                                timeout=30, env=environment(VIZIER_TIMING_FILE=str(measurements), CALLS=str(calls),
                                                            PYTHONPATH=str(quiet)))
        self.assertEqual(result.returncode, 0, result.stderr)
        run, remeasure = map(json.loads, calls.read_text().splitlines())
        adapter = str(self.root / "target/release/vizier-compliance-adapter")
        self.assertEqual(run[run.index("--adapter") + 1], adapter)
        self.assertIn("--also-player-view-report", run)
        self.assertEqual(remeasure[remeasure.index("--adapter") + 1], adapter)
        self.assertEqual(remeasure[remeasure.index("--transport") + 1], "batch")
        self.assertEqual(remeasure[remeasure.index("--jobs") + 1], "1")
        self.assertEqual(remeasure[remeasure.index("--root") + 1], run[run.index("--root") + 1])
        self.assertIn("--also-player-view-report", remeasure)   # both boundaries, paired as the run was
        self.assertEqual("--oracle-ids" in run, oracle_ids)
        self.assertEqual("--oracle-ids" in remeasure, oracle_ids)
        adapter_args = [arg for arg in run if arg.startswith("--adapter-arg=")]
        self.assertEqual([arg for arg in remeasure if arg.startswith("--adapter-arg=")], adapter_args)
        self.assertEqual(len(adapter_args), 2)
        self.assertEqual([remeasure[i + 1] for i, arg in enumerate(remeasure) if arg == "--case"],
                         ["set.PLC.heroes_remembered"])
        lines = measurements.read_text().splitlines(keepends=True)
        self.assertEqual(lines[0], earlier)   # an earlier stage's measurement is not this run's to re-measure
        records = [json.loads(line) for line in lines[1:]]
        self.assertEqual([(row["name"].split(".")[-1], row["boundary"], row["elapsed_seconds"]) for row in records], [
            ("heroes_remembered", "native", 2.2), ("quick", "native", 1.0),
            ("heroes_remembered", "player-view", 1.0), ("quick", "player-view", 1.0)])
        self.assertEqual([row["elapsed_seconds"] for row in records[0]["remeasure"]["measurements"]], [8.295, 2.2])
        self.assertIn("re-measured compliance-case:set.PLC.heroes_remembered (native): 8.295 s CPU at load 0.5, "
                      "2.200 s CPU at load 0.5; limit 6.000 s; passes on re-measure", result.stdout)

    def test_player_view_cannot_be_silently_ignored_by_the_framework_lane(self) -> None:
        result = subprocess.run(['bash', str(self.root / 'scripts/run-conformance.sh'),
            'framework', '--player-view'], capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 2)
        self.assertIn('requires the native production adapter', result.stderr)
        self.assertFalse((self.root / 'target/conformance-corpus').exists())

    def test_failures_preserve_status_and_remove_only_the_owned_corpus(self) -> None:
        unrelated = self.root / "target/conformance-corpus/retained"
        unrelated.mkdir(parents=True)
        for variable, code in (("PREPARE_EXIT", 17), ("PACK_CHECK_EXIT", 19), ("CONSUMER_EXIT", 23)):
            with self.subTest(stage=variable):
                result = subprocess.run(
                    self.command(), capture_output=True, text=True, timeout=15,
                    env=environment(**{variable: str(code), "READY_MARKER": str(self.root / "failure-ready")}),
                )
                self.assertEqual(result.returncode, code, result.stderr)
                self.assertEqual(list(unrelated.parent.iterdir()), [unrelated])


if __name__ == "__main__":
    unittest.main()
