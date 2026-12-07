from __future__ import annotations

import importlib.util
from pathlib import Path
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts" / "check-runtime-catalog-scans.py"
SPEC = importlib.util.spec_from_file_location("runtime_catalog_scans", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
catalog_scans = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(catalog_scans)


class RuntimeCatalogScanTests(unittest.TestCase):
    def test_direct_catalog_iteration_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "scan.rs").write_text(
                "fn scan(catalog: &Catalog) { catalog.abilities.iter().count(); }\n",
                encoding="utf-8",
            )
            self.assertEqual(len(catalog_scans.violations(root)), 1)

    def test_indexed_catalog_access_is_allowed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "lookup.rs").write_text(
                "fn get(catalog: &Catalog, id: Id) { catalog.ability(id); }\n",
                encoding="utf-8",
            )
            self.assertEqual(catalog_scans.violations(root), [])


if __name__ == "__main__":
    unittest.main()
