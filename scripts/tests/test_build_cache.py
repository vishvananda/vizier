from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "check-build-cache.py"
SPEC = importlib.util.spec_from_file_location("vizier_build_cache", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
build_cache = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = build_cache
SPEC.loader.exec_module(build_cache)


class BuildCacheTests(unittest.TestCase):
    def test_prune_help_and_unknown_arguments_preserve_caches(self) -> None:
        prune_script = SCRIPT.with_name("prune-build-cache.sh")
        for arguments, expected_code in (
            (["--help"], 0),
            (["-h"], 0),
            (["--dry-run", "--json"], 0),
            (["--unexpected"], 2),
        ):
            with self.subTest(arguments=arguments), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                (root / "scripts").mkdir()
                (root / "Cargo.toml").touch()
                copied_script = root / "scripts" / prune_script.name
                shutil.copyfile(prune_script, copied_script)
                for name in ('card_agent_prune_cache.py', 'card_agent_cache_guard.py',
                             'card_agent_cache_processes.py', 'card_agent_paths.py',
                             'card_agent_process.py'):
                    shutil.copyfile(SCRIPT.with_name(name), root / 'scripts' / name)
                sentinels = []
                for relative in (*build_cache.MANAGED_CACHE_PATHS, Path("target/release")):
                    cache = root / relative
                    cache.mkdir(parents=True)
                    sentinel = cache / "keep"
                    sentinel.write_text("retained")
                    sentinels.append(sentinel)
                completed = subprocess.run(
                    ["bash", str(copied_script), *arguments],
                    capture_output=True,
                    text=True,
                    timeout=120,
                    check=False,
                )
                self.assertEqual(completed.returncode, expected_code, completed.stderr)
                if '--dry-run' in arguments:
                    self.assertEqual(Path(json.loads(completed.stdout)['root']).resolve(), root.resolve())
                for sentinel in sentinels:
                    self.assertEqual(sentinel.read_text(), "retained")

    def test_healthy_cache_and_disk_pass(self) -> None:
        self.assertEqual(
            build_cache.health_failures(10 * build_cache.GIB, 30 * build_cache.GIB, 100 * build_cache.GIB),
            [],
        )

    def test_oversized_managed_cache_fails(self) -> None:
        failures = build_cache.health_failures(
            21 * build_cache.GIB,
            30 * build_cache.GIB,
            100 * build_cache.GIB,
        )

        self.assertEqual(len(failures), 1)
        self.assertIn("managed Cargo caches", failures[0])

    def test_low_disk_requires_both_absolute_and_fractional_pressure(self) -> None:
        small_disk = build_cache.health_failures(
            1 * build_cache.GIB,
            8 * build_cache.GIB,
            32 * build_cache.GIB,
        )
        pressured_disk = build_cache.health_failures(
            1 * build_cache.GIB,
            8 * build_cache.GIB,
            400 * build_cache.GIB,
        )

        self.assertEqual(small_disk, [])
        self.assertEqual(len(pressured_disk), 1)
        self.assertIn("filesystem has", pressured_disk[0])


if __name__ == "__main__":
    unittest.main()
