from __future__ import annotations

from pathlib import Path
import tempfile
import unittest

from scripts import card_evidence


HASH = "a" * 64
FIRST = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
SECOND = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"


class CardEvidenceTests(unittest.TestCase):
    def aggregate(self, path: Path, records: dict[str, list[str]]) -> None:
        path.write_bytes(card_evidence.assemble_bytes(records))

    def test_aggregate_is_canonical_by_oracle_identity(self) -> None:
        forward = card_evidence.assemble_bytes({
            SECOND: [f"{SECOND}|-|-|import|{HASH}"],
            FIRST: [f"{FIRST}|-|-|import|{HASH}"],
        })
        backward = card_evidence.assemble_bytes({
            FIRST: [f"{FIRST}|-|-|import|{HASH}"],
            SECOND: [f"{SECOND}|-|-|import|{HASH}"],
        })
        self.assertEqual(forward, backward)
        self.assertLess(forward.find(b"aaaaaaaa"), forward.find(b"bbbbbbbb"))

    def test_rows_merge_by_key_in_the_generators_order(self) -> None:
        header = card_evidence.HEADER + "\n"
        base = header + f"{FIRST}|-|-|import|{HASH}\n"
        ours = base + f"{SECOND}|0|1|resolve|{HASH}\n"
        theirs = base + f"{SECOND}|0|0|resolve|{HASH}\n{SECOND}|-|-|import|{HASH}\n"
        records, from_theirs = card_evidence.merge_rows(ours, base, theirs, "x")
        self.assertEqual(from_theirs, 2)
        self.assertEqual(card_evidence.assemble_bytes(records).decode(), header
                         + f"{FIRST}|-|-|import|{HASH}\n{SECOND}|-|-|import|{HASH}\n"
                         + f"{SECOND}|0|0|resolve|{HASH}\n{SECOND}|0|1|resolve|{HASH}\n")
        # One side removing a row removes it; one side changing a hash changes it; both changing it differently is a clash.
        removed = card_evidence.merge_rows(ours, base, header, "x")[0]
        self.assertEqual(sorted(removed), [SECOND])
        changed = card_evidence.merge_rows(base.replace(HASH, "0" * 64), base, theirs, "x")[0]
        self.assertEqual(changed[FIRST], [f"{FIRST}|-|-|import|{'0' * 64}"])
        with self.assertRaisesRegex(ValueError, "differs between"):
            card_evidence.merge_rows(base.replace(HASH, "0" * 64), base, base.replace(HASH, "1" * 64), "x")
        with self.assertRaisesRegex(ValueError, "wrong evidence header"):
            card_evidence.merge_rows(ours, base, "row\n", "x")

    def test_selected_update_accepts_assigned_change(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            current = root / "current.evidence"
            fresh = root / "fresh.evidence"
            self.aggregate(current, {
                FIRST: [f"{FIRST}|-|-|import|{'0' * 64}"],
                SECOND: [f"{SECOND}|-|-|import|{'0' * 64}"],
            })
            self.aggregate(fresh, {
                FIRST: [f"{FIRST}|-|-|import|{HASH}"],
                SECOND: [f"{SECOND}|-|-|import|{'0' * 64}"],
            })

            card_evidence.update_selected(fresh, [FIRST], current)

            self.assertEqual(current.read_bytes(), fresh.read_bytes())
            # Replaying the same update leaves the file itself untouched.
            before = current.stat()
            card_evidence.update_selected(fresh, [FIRST], current)
            after = current.stat()
            self.assertEqual((before.st_ino, before.st_mtime_ns), (after.st_ino, after.st_mtime_ns))
            self.assertEqual(sorted(path.name for path in root.iterdir()), ["current.evidence", "fresh.evidence"])

    def test_selected_update_rejects_unassigned_drift(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            current = root / "current.evidence"
            fresh = root / "fresh.evidence"
            self.aggregate(current, {
                FIRST: [f"{FIRST}|-|-|import|{'0' * 64}"],
                SECOND: [f"{SECOND}|-|-|import|{'0' * 64}"],
            })
            self.aggregate(fresh, {
                FIRST: [f"{FIRST}|-|-|import|{HASH}"],
                SECOND: [f"{SECOND}|-|-|import|{'b' * 64}"],
            })

            with self.assertRaisesRegex(ValueError, "unassigned"):
                card_evidence.update_selected(fresh, [FIRST], current)

    def test_independent_worker_updates_merge_against_an_advanced_aggregate(self) -> None:
        parent = {
            FIRST: [f"{FIRST}|-|-|import|{'0' * 64}"],
            SECOND: [f"{SECOND}|-|-|import|{'0' * 64}"],
        }
        first = {**parent, FIRST: [f"{FIRST}|-|-|import|{'1' * 64}"]}
        second = {**parent, SECOND: [f"{SECOND}|-|-|import|{'2' * 64}"]}

        forward = card_evidence.merge_selected(parent, parent, first, [FIRST])
        forward = card_evidence.merge_selected(forward, parent, second, [SECOND])
        reverse = card_evidence.merge_selected(parent, parent, second, [SECOND])
        reverse = card_evidence.merge_selected(reverse, parent, first, [FIRST])

        self.assertEqual(forward, reverse)
        self.assertEqual(card_evidence.assemble_bytes(forward), card_evidence.assemble_bytes(reverse))

    def test_a_meld_card_publishes_with_its_verified_partner_and_nothing_else(self) -> None:
        """Midnight Scavengers' promotion moved Graf Rats' meld receipts (corpus-ev-17f9a497, 2026-10-17)."""
        import json
        third = "cccccccc-cccc-cccc-cccc-cccccccccccc"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            catalog = root / "fixtures/cards/sets/EMN/candidates.jsonl"
            catalog.parent.mkdir(parents=True)
            parts = [{"component": "meld_part", "name": "Midnight Scavengers"},
                     {"component": "meld_part", "name": "Graf Rats"},
                     {"component": "meld_result", "name": "Chittering Host"}]
            catalog.write_text("".join(json.dumps(row) + "\n" for row in (
                {"oracle_id": FIRST, "name": "Midnight Scavengers", "layout": "meld", "all_parts": parts},
                {"oracle_id": SECOND, "name": "Graf Rats", "layout": "meld", "all_parts": parts},
                {"oracle_id": third, "name": "Grizzly Bears", "layout": "normal"})))
            shard = root / "fixtures/card-support/EMN/cards" / SECOND[:2] / f"{SECOND}.json"
            shard.parent.mkdir(parents=True)
            # A pending partner has no evidence to rewrite: Brisela's Bruna (corpus-ev-3b2c714a, 2026-10-17).
            self.assertEqual(card_evidence.meld_closure("EMN", [FIRST], root), [FIRST])
            shard.write_text(json.dumps({"oracle_id": SECOND, "verification_status": "pending"}))
            self.assertEqual(card_evidence.meld_closure("EMN", [FIRST], root), [FIRST])
            shard.write_text(json.dumps({"oracle_id": SECOND, "verification_status": "verified"}))
            closure = card_evidence.meld_closure("EMN", [FIRST], root)
            self.assertEqual(closure, [FIRST, SECOND])
            self.assertEqual(card_evidence.meld_closure("EMN", [third], root), [third])
            self.assertEqual(card_evidence.meld_closure("ZZZ", [FIRST], root), [FIRST])
        parent = {SECOND: [f"{SECOND}|-|-|import|{HASH}"], third: [f"{third}|-|-|import|{HASH}"]}
        incoming = {FIRST: [f"{FIRST}|-|-|import|{HASH}"], SECOND: [f"{SECOND}|-|-|import|{'b' * 64}"],
                    third: [f"{third}|-|-|import|{HASH}"]}
        with self.assertRaisesRegex(ValueError, "unassigned Oracle identity"):
            card_evidence.merge_selected(parent, parent, incoming, [FIRST])
        merged = card_evidence.merge_selected(parent, parent, incoming, closure)
        self.assertEqual(merged[SECOND], incoming[SECOND])
        drift = {**incoming, third: [f"{third}|-|-|import|{'c' * 64}"]}
        with self.assertRaisesRegex(ValueError, "unassigned Oracle identity"):
            card_evidence.merge_selected(parent, parent, drift, closure)

    def test_worker_merge_rejects_unassigned_drift(self) -> None:
        parent = {FIRST: [f"{FIRST}|-|-|import|{'0' * 64}"]}
        incoming = {FIRST: [f"{FIRST}|-|-|import|{'1' * 64}"]}
        with self.assertRaisesRegex(ValueError, "unassigned"):
            card_evidence.merge_selected({}, parent, incoming, [SECOND])

    def test_cardpack_updates_aggregate_before_full_comparison(self) -> None:
        script = (Path(__file__).resolve().parents[1] / "check-card-agent-cardpack.sh").read_text()
        self.assertLess(script.index('update-selected "$generated/fresh.evidence"'),
                        script.index('check "$generated/fresh.evidence"'))


if __name__ == "__main__":
    unittest.main()
