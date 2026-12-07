from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "sync-protocol-transcript.py"
SPEC = importlib.util.spec_from_file_location("vizier_protocol_transcript_sync", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
sync = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = sync
SPEC.loader.exec_module(sync)


class ProtocolTranscriptSyncTests(unittest.TestCase):
    def test_render_updates_only_mtg_snapshot_versions(self) -> None:
        source = """schema_version: 1
messages {
  mtg_snapshot {
    snapshot {
      schema_version: 15
    }
  }
}
"""

        rendered, count = sync.render_transcript(source, 16)

        self.assertEqual(count, 1)
        self.assertTrue(rendered.startswith("schema_version: 1\n"))
        self.assertIn("      schema_version: 16\n", rendered)

    def test_render_rejects_a_transcript_without_snapshot_versions(self) -> None:
        with self.assertRaisesRegex(ValueError, "no MTG snapshot"):
            sync.render_transcript("messages { closed {} }\n", 16)

    def test_current_version_requires_client_and_wire_agreement(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.rs"
            wire = root / "wire.rs"
            client.write_text(
                "pub const MTG_SCHEMA_VERSION: u32 = 16;\n",
                encoding="utf-8",
            )
            wire.write_text(
                "pub const MTG_WIRE_SCHEMA_VERSION: u32 = 18;\n",
                encoding="utf-8",
            )

            with self.assertRaisesRegex(ValueError, "constants disagree"):
                sync.current_schema_version(client, wire)

    def test_the_checked_tree_keeps_its_public_schema_synchronized(self) -> None:
        """The real tree, not a fixture, must satisfy the checker.

        The wire adapters stamp every projection with MTG_WIRE_SCHEMA_VERSION and
        the public client rejects any snapshot whose schema is not
        MTG_SCHEMA_VERSION. Those constants live in crates that deliberately do
        not depend on each other, so no Rust test can compare them and
        scripts/verify.py does not run update-publication-artifacts.sh, which is
        the only other place they meet. A codec bump that skipped that script
        published wire 39 against client 38 to main and blocked every staging
        integration batch until the tree was re-recorded.
        """
        version = sync.current_schema_version()
        source = sync.TRANSCRIPT.read_text(encoding="utf-8")

        rendered, count = sync.render_transcript(source, version)

        self.assertGreater(count, 0)
        self.assertEqual(rendered, source)


if __name__ == "__main__":
    unittest.main()
